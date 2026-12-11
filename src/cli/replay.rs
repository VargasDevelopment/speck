//! Frame-counted keyboard runs for the unpaced PPM presenter.
use std::fs::{self, File};
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::Command;

use crate::keyboard::KEYS;
use crate::runtime_sources::ScratchDir;

pub(super) struct Tape {
    frames: u32,
    runs: Vec<u8>,
}

impl Tape {
    pub(super) fn read(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut tape = Self {
            frames: 0,
            runs: Vec::new(),
        };
        for (i, line) in io::BufReader::new(file).lines().enumerate() {
            line.map_err(|e| e.to_string())
                .and_then(|s| tape.push(&s))
                .map_err(|e| format!("{}:{}: {e}", path.display(), i + 1))?;
        }
        if tape.frames == 0 {
            return Err(format!("{}: no replay frames", path.display()));
        }
        Ok(tape)
    }

    fn push(&mut self, line: &str) -> Result<(), String> {
        let mut fields = line
            .split('#')
            .next()
            .unwrap_or_default()
            .split_whitespace();
        let Some(count) = fields.next() else {
            return Ok(());
        };
        let frames = count
            .parse::<u32>()
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| format!("expected a positive frame count, found `{count}`"))?;
        let mut keys = [0u8; KEYS.len()];
        for name in fields {
            let info = KEYS
                .iter()
                .find(|k| k.name == name)
                .ok_or_else(|| format!("unknown key `{name}`"))?;
            keys[info.key as usize] = 1;
        }
        self.frames = self
            .frames
            .checked_add(frames)
            .filter(|&total| total <= 216_000)
            .ok_or("replay exceeds one hour (216000 frames)")?;
        self.runs.extend(frames.to_ne_bytes());
        self.runs.extend(keys);
        Ok(())
    }

    pub(super) fn run(&self, executable: &Path) -> Result<(), String> {
        let build_dir = executable.parent().expect("build directory");
        let scratch = ScratchDir::create(build_dir, "replay")?;
        let path = scratch.directory.join("keys");
        let frame_dir = scratch.directory.join("build");
        // A failed replay must leave the last successful frame intact.
        let play = || -> io::Result<_> {
            fs::create_dir(&frame_dir)?;
            let mut file = File::create(&path)?;
            file.write_all(&self.frames.to_ne_bytes())?;
            file.write_all(&self.runs)?;
            drop(file);
            Command::new(executable)
                .current_dir(&scratch.directory)
                .env("SPECK_SAVE_DIR", scratch.directory.join("saves"))
                .stdin(File::open(&path)?)
                .status()
        };
        let status = play().map_err(|e| format!("could not run replay: {e}"))?;
        if !status.success() {
            return Err(format!("replay exited with {status}"));
        }
        fs::rename(frame_dir.join("frame.ppm"), build_dir.join("frame.ppm")).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                "replay ended before drawing a frame".to_owned()
            } else {
                format!("could not publish replay frame: {error}")
            }
        })
    }
}

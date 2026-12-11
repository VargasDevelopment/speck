//! Frame-counted keyboard runs for the unpaced PPM presenter.
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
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

    pub(super) fn run(&self, executable: &Path, capture: &Capture) -> Result<(), String> {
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
            let mut command = Command::new(executable);
            command
                .current_dir(&scratch.directory)
                .env("SPECK_SAVE_DIR", scratch.directory.join("saves"))
                .stdin(File::open(&path)?);
            // Inherited values must not turn an ordinary replay into a capture.
            for (variable, output) in [
                ("SPECK_CAPTURE_VIDEO", &capture.video),
                ("SPECK_CAPTURE_AUDIO", &capture.audio),
            ] {
                match output {
                    Some(output) => command.env(variable, output),
                    None => command.env_remove(variable),
                };
            }
            command.status()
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

/// Optional raw streams of every replayed frame, written by the game process.
#[derive(Default)]
pub(super) struct Capture {
    pub(super) video: Option<PathBuf>,
    pub(super) audio: Option<PathBuf>,
}

impl Capture {
    pub(super) fn parse(args: &[OsString]) -> Result<Self, String> {
        let mut capture = Self::default();
        let mut args = args.iter();
        while let Some(flag) = args.next() {
            let flag = flag.to_string_lossy();
            let output = match flag.as_ref() {
                "--video" => &mut capture.video,
                "--audio" => &mut capture.audio,
                _ => return Err(format!("unknown replay option `{flag}`")),
            };
            let path = args
                .next()
                .filter(|value| *value != "--audio" && *value != "--video")
                .ok_or_else(|| format!("`{flag}` expects an output path"))?;
            // The game runs in a scratch directory, so relative paths resolve here.
            let path = std::path::absolute(path).map_err(|e| format!("`{flag}`: {e}"))?;
            if output.replace(path).is_some() {
                return Err(format!("`{flag}` was given more than once"));
            }
        }
        if capture.video.is_some() && capture.video == capture.audio {
            return Err("video and audio need different output paths".to_owned());
        }
        Ok(capture)
    }
}

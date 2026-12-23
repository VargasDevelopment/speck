//! Frame-counted input runs for the unpaced PPM presenter.
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::builtins::MOUSE_BUTTONS;
use crate::keyboard::KEYS;
use crate::runtime_sources::ScratchDir;

const BUTTONS: [&str; 16] = [
    "PAD_A",
    "PAD_B",
    "PAD_X",
    "PAD_Y",
    "PAD_L1",
    "PAD_R1",
    "PAD_L2",
    "PAD_R2",
    "PAD_UP",
    "PAD_DOWN",
    "PAD_LEFT",
    "PAD_RIGHT",
    "PAD_START",
    "PAD_SELECT",
    "PAD_L3",
    "PAD_R3",
];
const AXES: [&str; 6] = ["PAD_LX", "PAD_LY", "PAD_RX", "PAD_RY", "PAD_LT", "PAD_RT"];

#[derive(Default)]
pub(super) struct Tape {
    saves: [Option<i32>; 16],
    shots: Vec<(u32, String)>,
    pad: bool,
    pointer: [f32; 2],
    frames: u32,
    runs: Vec<u8>,
}

impl Tape {
    pub(super) fn read(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut tape = Self::default();
        for (i, line) in io::BufReader::new(file).lines().enumerate() {
            line.map_err(|e| e.to_string())
                .and_then(|s| tape.push(&s))
                .map_err(|e| format!("{}:{}: {e}", path.display(), i + 1))?;
        }
        if tape.frames == 0 {
            return Err(format!("{}: no replay frames", path.display()));
        }
        if tape.shot_pending() {
            return Err(format!("{}: shot needs a following frame", path.display()));
        }
        Ok(tape)
    }

    fn shot_pending(&self) -> bool {
        self.shots
            .last()
            .is_some_and(|(frame, _)| *frame == self.frames)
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
        if count == "save" {
            if self.frames != 0 {
                return Err("save must precede the first frame".into());
            }
            let slot = fields
                .next()
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|&v| v < 16)
                .ok_or("expected save slot 0..15")?;
            let value = fields
                .next()
                .and_then(|v| v.parse().ok())
                .ok_or("expected i32 save value")?;
            if fields.next().is_some() {
                return Err("expected save SLOT VALUE".into());
            }
            self.saves[slot] = Some(value);
            return Ok(());
        }
        if count == "shot" {
            let name = fields.next().ok_or("expected shot NAME")?;
            if fields.next().is_some()
                || name.len() > 240
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
            {
                return Err("expected shot name using letters, digits, _ or -".into());
            }
            self.shots.push((self.frames, name.to_owned()));
            return Ok(());
        }
        let frames = count
            .parse::<u32>()
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| format!("expected a positive frame count, found `{count}`"))?;
        let mut keys = [0u8; KEYS.len()];
        let mut buttons = 0u16;
        let mut axes = [0f32; 6];
        let mut mouse = 0u8;
        for name in fields {
            if let Some(&(_, button)) = MOUSE_BUTTONS.iter().find(|&&(b, _)| b == name) {
                mouse |= 1 << button;
                continue;
            }
            if let Some((axis @ ("MOUSE_X" | "MOUSE_Y"), value)) = name.split_once('=') {
                let index = if axis == "MOUSE_X" { 0 } else { 1 };
                self.pointer[index] = value
                    .parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| format!("expected finite mouse coordinate, found `{name}`"))?;
                continue;
            }
            if let Some(index) = BUTTONS.iter().position(|&b| b == name) {
                self.pad = true;
                buttons |= 1 << index;
                continue;
            }
            if let Some((axis, value)) = name.split_once('=')
                && let Some(index) = AXES.iter().position(|&a| a == axis)
            {
                self.pad = true;
                axes[index] = value
                    .parse::<f32>()
                    .ok()
                    .filter(|v| (-1.0..=1.0).contains(v))
                    .ok_or_else(|| format!("expected axis in -1..1, found `{name}`"))?;
                continue;
            }
            let info = KEYS
                .iter()
                .find(|k| k.name == name)
                .ok_or_else(|| format!("unknown key `{name}`"))?;
            keys[info.key as usize] = 1;
        }
        let shot = self.shot_pending();
        self.frames = self
            .frames
            .checked_add(frames)
            .filter(|&total| total <= 216_000)
            .ok_or("replay exceeds one hour (216000 frames)")?;
        self.runs.extend(frames.to_ne_bytes());
        self.runs.extend(keys);
        self.runs.extend(buttons.to_ne_bytes());
        for axis in axes {
            self.runs.extend(axis.to_ne_bytes());
        }
        for coordinate in self.pointer {
            self.runs.extend(coordinate.to_ne_bytes());
        }
        self.runs.push(mouse);
        self.runs.push(u8::from(shot));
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
            file.write_all(&[u8::from(self.pad)])?;
            for value in self.saves {
                file.write_all(&[u8::from(value.is_some())])?;
                if let Some(value) = value {
                    file.write_all(&value.to_ne_bytes())?;
                }
            }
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
        for (frame, name) in &self.shots {
            let raw = frame_dir.join(format!("{frame}.rgb"));
            // quit() can end the replay before the requested frame.
            if !raw.try_exists().map_err(|e| e.to_string())? {
                continue;
            }
            let output = build_dir.join("shots");
            let temp = frame_dir.join("shot.png");
            fs::create_dir_all(&output)
                .and_then(|()| encode_shot(&raw, &temp))
                .and_then(|()| fs::rename(&temp, output.join(format!("{name}.png"))))
                .map_err(|e| format!("could not publish shot {name}: {e}"))?;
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

fn encode_shot(raw: &Path, output: &Path) -> io::Result<()> {
    let bytes = fs::read(raw)?;
    let (header, rgb) = bytes
        .split_at_checked(8)
        .ok_or(io::ErrorKind::UnexpectedEof)?;
    let width = u32::from_ne_bytes(header[..4].try_into().unwrap());
    let height = u32::from_ne_bytes(header[4..].try_into().unwrap());
    let mut encoder = png::Encoder::new(io::BufWriter::new(File::create(output)?), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(io::Error::other)?;
    writer.write_image_data(rgb).map_err(io::Error::other)?;
    writer.finish().map_err(io::Error::other)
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

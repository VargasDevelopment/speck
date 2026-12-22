use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

// These inputs travel with the compiler that selected them, including headers
// and both supported hosts' presenters. They are never read from its build tree.
const FILES: &[(&str, &[u8])] = &[
    ("gfx.h", include_bytes!("../runtime/crumb/gfx.h")),
    (
        "gfx_internal.h",
        include_bytes!("../runtime/crumb/gfx_internal.h"),
    ),
    ("gfx_cpu.c", include_bytes!("../runtime/crumb/gfx_cpu.c")),
    (
        "gfx_metal.m",
        include_bytes!("../runtime/crumb/gfx_metal.m"),
    ),
    (
        "audio_mix.h",
        include_bytes!("../runtime/crumb/audio_mix.h"),
    ),
    (
        "present_pad.m",
        include_bytes!("../runtime/crumb/present_pad.m"),
    ),
    ("crumb.c", include_bytes!("../runtime/crumb/crumb.c")),
    ("crumb.h", include_bytes!("../runtime/crumb/crumb.h")),
    ("keys.def", include_bytes!("../runtime/crumb/keys.def")),
    (
        "crumb_internal.h",
        include_bytes!("../runtime/crumb/crumb_internal.h"),
    ),
    ("audio.c", include_bytes!("../runtime/crumb/audio.c")),
    (
        "audio_internal.h",
        include_bytes!("../runtime/crumb/audio_internal.h"),
    ),
    (
        "audio_macos.c",
        include_bytes!("../runtime/crumb/audio_macos.c"),
    ),
    (
        "audio_null.c",
        include_bytes!("../runtime/crumb/audio_null.c"),
    ),
    ("input.c", include_bytes!("../runtime/crumb/input.c")),
    ("storage.c", include_bytes!("../runtime/crumb/storage.c")),
    ("storage.h", include_bytes!("../runtime/crumb/storage.h")),
    (
        "framebuffer.c",
        include_bytes!("../runtime/crumb/framebuffer.c"),
    ),
    (
        "present_ppm.c",
        include_bytes!("../runtime/crumb/present_ppm.c"),
    ),
    (
        "present_stream.c",
        include_bytes!("../runtime/crumb/present_stream.c"),
    ),
    (
        "present_cocoa.m",
        include_bytes!("../runtime/crumb/present_cocoa.m"),
    ),
    (
        "platform/posix_main.c",
        include_bytes!("../runtime/crumb/platform/posix_main.c"),
    ),
];

pub(crate) struct ScratchDir {
    pub(crate) directory: PathBuf,
}

impl ScratchDir {
    pub(crate) fn create(build_dir: &Path, prefix: &str) -> Result<Self, String> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        loop {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let directory = build_dir.join(format!(".{prefix}-{}-{id}", std::process::id()));
            match fs::DirBuilder::new().mode(0o700).create(&directory) {
                Ok(()) => return Ok(Self { directory }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!(
                        "could not create temporary directory `{}`: {error}",
                        directory.display()
                    ));
                }
            }
        }
    }

    pub(crate) fn materialize(build_dir: &Path) -> Result<Self, String> {
        let sources = Self::create(build_dir, "crumb-sources")?;
        for (name, contents) in FILES {
            let path = sources.directory.join(name);
            fs::create_dir_all(path.parent().expect("runtime file has a parent"))
                .and_then(|()| fs::write(&path, contents))
                .map_err(|error| {
                    format!("could not materialize runtime source `{name}`: {error}")
                })?;
        }
        Ok(sources)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

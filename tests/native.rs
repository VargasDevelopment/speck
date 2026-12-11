#![cfg(all(target_os = "macos", target_arch = "aarch64"))]

pub mod support;

use std::path::Path;
use std::process::Command;
use std::time::Duration;

#[test]
fn native_command_builds_runs_and_stops_after_its_frame_limit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let directory = support::workspace();
    let work = directory.path();
    let output = support::run_with_timeout(
        Command::new(env!("CARGO_BIN_EXE_speck"))
            .current_dir(work)
            .args(["run", "--frames", "3"])
            .arg(root.join("examples/moving_rectangle.spk")),
        Duration::from_secs(15),
    );
    assert!(
        output.status.success(),
        "native command failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Native game: build/moving_rectangle_native"));
    assert!(stdout.contains("Frame limit: 3"));
    assert!(stdout.contains("stopped cleanly after 3 frames"));
    assert!(work.join("build/moving_rectangle_native").is_file());
}

#[test]
fn standalone_build_runs_as_a_bundle_without_development_paths() {
    let work = support::workspace();
    let path = work.path();
    std::fs::write(
        path.join("pond.spk"),
        r#"game "Water 🐸"
let data: [i32; 7] = [..]
let n: i32 = 0
start { print_i32(42) }
update(dt: f32) { n += 1 if n == 2 { quit() } }
draw { print_i32(data[n]) }
"#,
    )
    .unwrap();
    let build = support::run(
        Command::new(env!("CARGO_BIN_EXE_speck"))
            .current_dir(path)
            .args(["build", "pond.spk", "--native"]),
    );
    support::assert_success("standalone native build", &build);
    assert!(
        !std::fs::read_to_string(path.join("build/pond_native.ll"))
            .unwrap()
            .contains("@crumb_source_location")
    );
    let bundle = path.join("Pond.app/Contents");
    std::fs::create_dir_all(bundle.join("MacOS")).unwrap();
    std::fs::write(
        bundle.join("Info.plist"),
        r#"<?xml version="1.0"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>Pond</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIdentifier</key><string>org.speck.pondtest</string>
</dict></plist>"#,
    )
    .unwrap();
    let exe = bundle.join("MacOS/Pond");
    std::fs::copy(path.join("build/pond_native"), &exe).unwrap();
    let output = support::run(
        Command::new(exe)
            .current_dir(path)
            .env("SPECK_FRAME_LIMIT", "3"),
    );
    support::assert_success("bundled game", &output);
    assert_eq!(output.stdout, b"42\n0\n0\n");
}

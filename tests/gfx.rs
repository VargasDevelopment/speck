pub mod support;

use std::process::Command;

#[test]
fn draw_order_blends_feedback_and_sampling() {
    let dir = support::workspace();
    let exe = dir.path().join("gfx");
    let mut compile = support::environment().clang_command();
    compile.current_dir(env!("CARGO_MANIFEST_DIR")).args([
        "-std=c11",
        "-O2",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-DCRUMB_GFX",
        "-Iruntime/crumb",
        "tests/crumb_gfx.c",
        "runtime/crumb/gfx_cpu.c",
        "runtime/crumb/framebuffer.c",
    ]);
    if cfg!(target_os = "macos") {
        compile.args([
            "-DCRUMB_METAL",
            "-fobjc-arc",
            "runtime/crumb/gfx_metal.m",
            "-framework",
            "Metal",
            "-framework",
            "QuartzCore",
            "-framework",
            "Foundation",
        ]);
    } else {
        compile.args(["-lm", "-pthread"]);
    }
    support::assert_success(
        "compile renderer fixture",
        &support::run(compile.arg("-o").arg(&exe)),
    );
    for gpu in 0..=u8::from(cfg!(target_os = "macos")) {
        let output = support::run(Command::new(&exe).env("SPECK_GPU", gpu.to_string()));
        support::assert_success("render", &output);
        assert!(String::from_utf8_lossy(&output.stderr).contains("samples its own target"));
    }
}

#[test]
fn tape_seeds_start_tracks_pad_edges_and_captures_first_frame_of_run() {
    let dir = support::workspace();
    let root = dir.path();
    std::fs::write(
        root.join("test.spk"),
        r#"game "Pad" resolution(1,1)
let n: i32 = 0
start {
    print_i32(load_i32(15, 0))
    if pad_connected() { print_i32(123) }
    master_volume(1.0,0.0)
}
update(dt: f32) {
    n+=1
    if pad_pressed(PAD_A) { print_i32(n) }
    if pad_released(PAD_A) { print_i32(n) }
    if pad_axis(PAD_LX) > 0.7 && key_down(KEY_W) { print_i32(88) }
}
draw { clear_rgb(n,0,0) }
"#,
    )
    .unwrap();
    let replay = || {
        support::run(
            Command::new(env!("CARGO_BIN_EXE_speck"))
                .current_dir(root)
                .args(["replay", "test.spk", "tape", "--audio", "test.pcm"]),
        )
    };
    for bad in [
        "1\nsave 1 2",
        "save 16 2\n1",
        "1 PAD_LT=NaN",
        "1 PAD_RY=-2",
        "shot ../bad\n1",
        "1\nshot x",
    ] {
        std::fs::write(root.join("tape"), bad).unwrap();
        assert_eq!(replay().status.code(), Some(2), "{bad}");
    }
    std::fs::write(
        root.join("tape"),
        "save 15 -42\n1\nshot fire\n2 KEY_W PAD_A PAD_LX=0.8\n1",
    )
    .unwrap();
    let out = replay();
    support::assert_success("replay pad", &out);
    assert!(out.stdout.starts_with(b"-42\n123\n2\n88\n88\n4\n"));
    assert_eq!(
        std::fs::metadata(root.join("test.pcm")).unwrap().len(),
        4 * 3200
    );
    let shot = std::fs::read(root.join("build/shots/fire.png")).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(shot))
        .read_info()
        .unwrap();
    let mut pixel = [0; 3];
    reader.next_frame(&mut pixel).unwrap();
    assert_eq!(pixel, [2, 0, 0]);
}

#[cfg(target_os = "macos")]
#[test]
fn extended_gamepad_maps_axes_buttons_and_disconnects() {
    let dir = support::workspace();
    let exe = dir.path().join("pad");
    let compile = support::run(
        support::environment()
            .clang_command()
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-Iruntime/crumb",
                "-DCRUMB_PADS",
                "-fobjc-arc",
                "tests/crumb_pad.m",
                "runtime/crumb/input.c",
                "-framework",
                "Foundation",
                "-framework",
                "GameController",
                "-framework",
                "CoreHaptics",
                "-o",
            ])
            .arg(&exe),
    );
    support::assert_success("compile pad fixture", &compile);
    support::assert_success("sample virtual pad", &support::run(&mut Command::new(exe)));
}

pub mod support;

use std::fs;
use std::process::Command;

#[test]
fn replay_delivers_edges_between_chords_and_captures_the_quitting_frame_in_isolation() {
    let work = support::workspace();
    let player_saves = work.path().join("player");
    fs::write(
        work.path().join("keys"),
        "# one continuous hold\n2 KEY_A\n2 KEY_A KEY_W\n1\n5 KEY_ENTER\n",
    )
    .unwrap();
    fs::write(
        work.path().join("test.spk"),
        r#"game "Replay" resolution(1, 1)
let frame: i32 = 0
let held: i32 = 0
start { if save_i32(0, 7) { print_i32(load_i32(0, 0)) } }
update(dt: f32) {
    frame += 1
    if key_pressed(KEY_A) { print_i32(frame) }
    if key_down(KEY_A) && key_down(KEY_W) { held += 1 }
    if key_released(KEY_W) && key_released(KEY_A) { print_i32(frame) }
    if key_pressed(KEY_ENTER) { quit() }
}
draw { clear_rgb(frame, held, 255) }
"#,
    )
    .unwrap();
    let output = support::run(
        Command::new(env!("CARGO_BIN_EXE_speck"))
            .current_dir(work.path())
            .env("SPECK_SAVE_DIR", &player_saves)
            .env("SPECK_CAPTURE_VIDEO", work.path().join("stray.rgb"))
            .args(["replay", "test.spk", "keys"]),
    );
    support::assert_success("replay", &output);
    assert!(!work.path().join("stray.rgb").exists());
    assert!(output.stdout.starts_with(b"7\n1\n5\n"));
    assert_eq!(
        fs::read(work.path().join("build/frame.ppm")).unwrap(),
        b"P6\n1 1\n255\n\x06\x02\xff"
    );
    assert!(!player_saves.exists());
    assert!(!work.path().join("build/test").exists());
    assert!(fs::read_dir(work.path().join("build")).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".replay-")
    }));
}

#[test]
fn mouse_replay_keeps_position_and_delivers_one_press_per_hold() {
    let work = support::workspace();
    fs::write(
        work.path().join("keys"),
        "1
2 MOUSE_X=2.5 MOUSE_Y=-1 MOUSE_LEFT
1 MOUSE_LEFT MOUSE_RIGHT MOUSE_Y=3
1 MOUSE_MIDDLE
1
",
    )
    .unwrap();
    fs::write(
        work.path().join("test.spk"),
        r#"game "Mouse" resolution(1, 1)
start { show_cursor(false) }
update(dt: f32) {}
draw {
    let buttons: i32 = 0
    if mouse_down(MOUSE_LEFT) { buttons += 1 }
    if mouse_pressed(MOUSE_LEFT) { buttons += 2 }
    if mouse_pressed(MOUSE_RIGHT) { buttons += 4 }
    if mouse_pressed(MOUSE_MIDDLE) { buttons += 8 }
    if pad_connected() { buttons += 16 }
    clear_rgb(i32(mouse_x() * 2.0), i32(mouse_y()) + 1, buttons)
}
"#,
    )
    .unwrap();
    for _ in 0..2 {
        let output = support::run(
            Command::new(env!("CARGO_BIN_EXE_speck"))
                .current_dir(work.path())
                .args(["replay", "test.spk", "keys", "--video", "frames"]),
        );
        support::assert_success("mouse replay", &output);
        assert_eq!(
            fs::read(work.path().join("frames")).unwrap(),
            [0, 1, 0, 5, 0, 3, 5, 0, 1, 5, 4, 5, 5, 4, 8, 5, 4, 0]
        );
    }
}

#[test]
fn replay_rejects_invalid_scripts_before_building() {
    let work = support::workspace();
    for (script, reason) in [
        ("# empty", "no replay frames"),
        ("1\n0 KEY_A", "keys:2:"),
        ("1 KEY_LT", "unknown key"),
        ("1 MOUSE_X=NaN", "finite mouse coordinate"),
        ("1 MOUSE_Y=1e99", "finite mouse coordinate"),
        ("216000\n1", "exceeds"),
    ] {
        fs::write(work.path().join("keys"), script).unwrap();
        let output = support::run(
            Command::new(env!("CARGO_BIN_EXE_speck"))
                .current_dir(work.path())
                .args(["replay", "missing.spk", "keys"]),
        );
        assert_eq!(output.status.code(), Some(2));
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains(reason), "{error}");
    }
    fs::write(work.path().join("keys"), "1").unwrap();
    for (options, reason) in [
        (&["--video"][..], "expects an output path"),
        (&["--video", "a", "--video", "b"], "more than once"),
        (&["--video", "--audio"], "expects an output path"),
        (&["--video", "a", "--audio", "a"], "different output paths"),
        (&["--frames", "1"], "unknown replay option"),
    ] {
        let output = support::run(
            Command::new(env!("CARGO_BIN_EXE_speck"))
                .current_dir(work.path())
                .args(["replay", "missing.spk", "keys"])
                .args(options),
        );
        assert_eq!(output.status.code(), Some(2));
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(error.contains(reason), "{error}");
    }
    assert!(!work.path().join("build").exists());
}

#[test]
fn capture_streams_every_frame_with_the_mixer_in_step() {
    let work = support::workspace();
    fs::write(work.path().join("keys"), "3\n").unwrap();
    fs::write(
        work.path().join("test.spk"),
        r#"game "Capture" resolution(2, 1)
let frame: i32 = 0
start {}
update(dt: f32) {
    frame += 1
    if frame == 2 { noise(0.5, 1.0) }
}
draw { clear_rgb(frame, 0, 9) }
"#,
    )
    .unwrap();
    let output = support::run(
        Command::new(env!("CARGO_BIN_EXE_speck"))
            .current_dir(work.path())
            .args(["replay", "test.spk", "keys"])
            .args(["--video", "video.rgb", "--audio", "audio.pcm"]),
    );
    support::assert_success("capture", &output);

    let video = fs::read(work.path().join("video.rgb")).unwrap();
    let frames: Vec<u8> = (1..=3).flat_map(|n| [n, 0, 9, n, 0, 9]).collect();
    assert_eq!(video, frames);
    assert_eq!(
        fs::read(work.path().join("build/frame.ppm")).unwrap(),
        b"P6\n2 1\n255\n\x03\x00\x09\x03\x00\x09"
    );
    // One 1/60 s chunk of 48 kHz s16le PCM per frame; noise starts on frame two.
    let audio = fs::read(work.path().join("audio.pcm")).unwrap();
    let chunks: Vec<_> = audio.chunks(1600).collect();
    assert_eq!((audio.len(), chunks.len()), (4800, 3));
    assert!(chunks[0].iter().all(|&byte| byte == 0));
    assert!(chunks[1].iter().any(|&byte| byte != 0));
}

#[test]
fn a_game_that_quits_in_start_has_no_frame_to_publish() {
    let work = support::workspace();
    fs::write(work.path().join("keys"), "2 KEY_ENTER\n").unwrap();
    fs::write(
        work.path().join("test.spk"),
        "game \"No frame\" start { quit() } update(dt: f32) {} draw {}",
    )
    .unwrap();
    let build = work.path().join("build");
    fs::create_dir(&build).unwrap();
    fs::write(build.join("frame.ppm"), b"prior capture").unwrap();

    let output = support::run(
        Command::new(env!("CARGO_BIN_EXE_speck"))
            .current_dir(work.path())
            .args(["replay", "test.spk", "keys"]),
    );

    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("replay ended before drawing a frame")
    );
    assert_eq!(fs::read(build.join("frame.ppm")).unwrap(), b"prior capture");
}

#[test]
fn programs_built_side_by_side_keep_their_own_runtime() {
    let work = support::workspace();
    fs::write(work.path().join("keys"), "1\n").unwrap();
    let plain = "draw { clear_rgb(9, 0, 0) }";
    let drawn = "shader fill(p: vec2) -> vec4 { return vec4(p, 0.0, 1.0) } draw { fill(SCREEN, vec4(0.0, 0.0, 8.0, 8.0), 0) }";
    let programs = [plain, drawn, plain, drawn, plain, drawn];
    std::thread::scope(|scope| {
        for (i, draw) in programs.into_iter().enumerate() {
            let directory = work.path();
            scope.spawn(move || {
                let name = format!("test{i}.spk");
                fs::write(
                    directory.join(&name),
                    format!(
                        "game \"Side {i}\" resolution(8, 8) start {{}} update(dt: f32) {{}} {draw}"
                    ),
                )
                .unwrap();
                let output = support::run(
                    Command::new(env!("CARGO_BIN_EXE_speck"))
                        .current_dir(directory)
                        .args(["replay", &name, "keys"]),
                );
                support::assert_success(&name, &output);
            });
        }
    });
}

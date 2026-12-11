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
            .args(["replay", "test.spk", "keys"]),
    );
    support::assert_success("replay", &output);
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
fn replay_rejects_invalid_scripts_before_building() {
    let work = support::workspace();
    for (script, reason) in [
        ("# empty", "no replay frames"),
        ("1\n0 KEY_A", "keys:2:"),
        ("1 KEY_LT", "unknown key"),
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
    assert!(!work.path().join("build").exists());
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

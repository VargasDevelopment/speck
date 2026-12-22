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

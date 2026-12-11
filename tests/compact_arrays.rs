pub mod support;

use std::fs;
use std::process::Command;

#[test]
fn compact_literals_share_normal_array_semantics_and_native_storage() {
    let work = support::workspace();
    let source = work.path().join("compact.spk");
    fs::write(
        work.path().join("items.spk"),
        r#"
struct Item { alive: bool pos: [f32; 2] }
const CAP: i32 = LABEL[0] - 0x40
const LABEL: [i32; 4] = "B🐸"
let items: [Item; CAP] = [..]
"#,
    )
    .unwrap();
    fs::write(
        &source,
        r#"game "Compact" resolution(1,1)
import "items.spk" as it
const EMPTY: [it::Item; 2] = [..]
const FLAG: bool = EMPTY[1].alive
const SIGNED: [f32; 2] = [0.0, -0.0]
fn buffer() -> [i32; 3] { return "OK" }
fn show(a: [i32; 2]) -> void { print_i32(a[0] + a[1]) }
start {
    let grid: [[i32; 2]; 3] = ["HI", [..], ""]
    if !FLAG && it::items[0].pos[1] == 0.0 { print_i32(it::LABEL[1]) }
    it::items[0].pos[1] = 10.0
    it::items = [..]
    print_i32(i32(it::items[0].pos[1]))
    show("A")
    show(grid[0])
    grid[0] = [..]
    show(grid[0])
    print_i32(buffer()[2])
    print_i32(-0x80000000)
    let n: f32 = sqrt(-1.0)
    if !(n <= 0.0 || n > 0.0) { print_i32(i32(sqrt(81.0))) }
    let index: i32 = 1
    if 1.0 / SIGNED[index] < 0.0 && 1.0 / sqrt(SIGNED[index]) < 0.0 { print_i32(10) }
}
update(dt: f32) {}
draw {
    clear_rgb(0, 0, 0)
    blend_rect(0, 0, 1, 1, 255, 1, 0, 128)
    if read_rgb(0, 0) != 0x800100 || read_rgb(1, 0) != 0 { print_i32(-1) }
}
"#,
    )
    .unwrap();
    let exe = support::build_in(work.path(), &source);
    let ir = fs::read_to_string(work.path().join("build/compact.ll")).unwrap();
    assert!(
        ir.lines()
            .any(|l| l.contains("internal global [2 x") && l.ends_with("zeroinitializer"))
    );
    let output = support::run(Command::new(exe).current_dir(work.path()));
    support::assert_success("compact arrays", &output);
    assert_eq!(
        output.stdout,
        b"128056\n0\n65\n145\n0\n0\n-2147483648\n9\n10\n"
    );
    assert_eq!(
        fs::read(work.path().join("build/frame.ppm")).unwrap(),
        b"P6\n1 1\n255\n\x80\x01\x00"
    );
}

#[test]
fn shorthand_does_not_weaken_lengths_or_materialize_unbounded_values() {
    for (decl, reason) in [
        ("let n: i32 = [..]", "requires an array type"),
        ("let n: [bool; 2] = \"X\"", "requires an `i32` array"),
        ("let n: [i32; 2] = \"🐸🐸🐸\"", "exceeding array length"),
        ("let n: [i32; 3] = []", "found 0 elements"),
        ("let n: [[bool; 65536]; 65536] = [..]", "exceeds limit"),
        ("let n: i32 = 0x", "hexadecimal"),
        ("let n: i32 = 0xFFg", "hexadecimal"),
        ("let n: i32 = 0x80000000", "does not fit"),
        ("fn bad() -> f32 { return sqrt(9) }", "f32"),
    ] {
        let input = format!(r#"game "Bad" {decl} start {{}} update(dt: f32) {{}} draw {{}}"#);
        let errors = speck::analyze(&input).unwrap_err();
        assert!(
            errors.iter().any(|e| e.message.contains(reason)),
            "{decl}: {errors:?}"
        );
    }
}

#[test]
fn compact_arrays_count_aggregate_levels_and_values_behind_named_types() {
    for depth in [128, 129] {
        let mut source = String::from("game \"Compact depth\"\n");
        source.push_str("struct Record1 {}\n");
        for level in 2..depth {
            source.push_str(&format!(
                "struct Record{level} {{ child: Record{} }}\n",
                level - 1
            ));
        }
        source.push_str(&format!(
            "const BUFFER: [Record{}; 1] = [..]\nstart {{}} update(dt: f32) {{}} draw {{}}",
            depth - 1
        ));
        let result = speck::compile_to_llvm(&source);
        if depth == 128 {
            assert!(result.unwrap().contains("zeroinitializer"));
        } else {
            assert!(
                result
                    .unwrap_err()
                    .iter()
                    .any(|error| { error.message.contains("nesting exceeds limit of 128") })
            );
        }
    }
    let too_wide = r#"game "Compact width"
struct Row { data: [i32; 256] }
let rows: [Row; 256] = [..]
start {} update(dt: f32) {} draw {}"#;
    assert!(speck::analyze(too_wide).unwrap_err().iter().any(|error| {
        error
            .message
            .contains("compact array literal exceeds limit of 65536 values")
    }));
}

pub mod support;
use std::{fs, process::Command};

#[test]
fn vectors_and_loop_control() {
    let work = support::workspace();
    let path = work.path().join("vectors.spk");
    fs::write(
        &path,
        r#"game "Vectors"
struct Point { pos: vec3 }
const V: vec4 = vec4(-vec3(2.0) + 3.0, 4.0)
let a: [Point; 2] = [..]
fn triple(x: vec3) -> vec3 { return 3.0 * x }
start {
    for i in 0..10 {
        if i == 0 { continue } else if i > 1 { break }
        a[i].pos = triple(V.abg)
        while true { a[i].pos.y += 1.0 break }
    }
    print_i32(i32(dot(a[1].pos,vec3(1.0))))
    print_i32(i32(length(vec2(3.0,4.0)) + normalize(vec2(0.0)).x))
    print_i32(i32(cross(vec3(1.0,0.0,0.0),vec3(0.0,1.0,0.0)).b))
    print_i32(i32(mod(-0.5,2.0) * 10.0))
    print_i32(clamp(abs(-20),0,8))
    print_i32(i32(mix(vec3(2.0), 4.0, smoothstep(0.0,1.0,0.5)).zy.x))
}
update(dt: f32) {} draw {}"#,
    )
    .unwrap();
    let exe = support::build_in(work.path(), &path);
    let output = support::run(Command::new(exe).current_dir(work.path()));
    support::assert_success("vector math", &output);
    assert_eq!(output.stdout, b"19\n5\n1\n15\n8\n3\n");
}

#[test]
fn module_math_shadowing_is_local() {
    let work = support::workspace();
    let path = work.path().join("shadow.spk");
    fs::write(
        work.path().join("helper.spk"),
        "fn sin(x: i32) -> i32 {return abs(x)}",
    )
    .unwrap();
    fs::write(
        &path,
        r#"game "Shadow"
import "helper.spk" as h
fn abs(x: bool) -> bool {return x}
start { if abs(true) { print_i32(h::sin(-4) + i32(sin(0.0))) } }
update(dt: f32) {} draw {}"#,
    )
    .unwrap();
    let exe = support::build_in(work.path(), &path);
    let output = support::run(Command::new(exe).current_dir(work.path()));
    assert_eq!(output.stdout, b"4\n");
}

#[test]
fn rejects_invalid_components_shapes_and_loop_exits() {
    for body in [
        "break",
        "continue",
        "let a:vec2=vec2(0.0) a.xy=vec2(1.0)",
        "vec2(1.0).z",
        "vec3(vec2(1.0))",
        "vec4(1)",
        "vec2(0.0)==vec2(0.0)",
        "vec2(0.0)+vec3(0.0)",
    ] {
        let src = format!("game \"Invalid\" start{{{body}}}update(dt:f32){{}}draw{{}}");
        assert!(speck::analyze(&src).is_err(), "accepted {body}");
    }
}

pub mod support;
use std::{fs, process::Command};

#[test]
fn rejects_invalid_signatures_and_transitive_effects() {
    for (declarations, expected) in [
        ("shader x() -> vec4 {return vec4(0.0)}", "vec2"),
        ("shader x(p:vec2) -> vec3 {return vec3(0.0)}", "vec4"),
        (
            "shader x(p:vec2,values:[i32;2]) -> vec4 {return vec4(p,p)}",
            "scalars or vectors",
        ),
        (
            "shader x(p:vec2,a:vec4,b:vec4,c:vec4,d:vec4,e:vec4,f:vec4,g:vec4,h:vec4,i:bool) -> vec4 {return a}",
            "32 scalars",
        ),
        (
            "let xs:[vec2;2]=[..] fn f()->void {xs[0].y += 1.0} shader x(p:vec2)->vec4{f() return vec4(p,p)}",
            "write a global",
        ),
        (
            "fn f()->void{print_i32(0)} shader x(p:vec2)->vec4{f() return vec4(p,p)}",
            "effectful",
        ),
        (
            "fn f()->f32{return g()} fn g()->f32{return f()} shader x(p:vec2)->vec4{return vec4(f())}",
            "recursion",
        ),
        (
            "fn f()->vec4{return texel(SCREEN,0,0)}",
            "only allowed in shader",
        ),
        (
            "shader x(p:vec2)->vec4{x(SCREEN,vec4(0.0),0) return vec4(p,p)}",
            "recurse",
        ),
    ] {
        let src = format!("game \"Bad\" {declarations} start{{}}update(dt:f32){{}}draw{{}}");
        let errors = speck::analyze(&src).unwrap_err();
        assert!(
            errors.iter().any(|d| d.message.contains(expected)),
            "{declarations}: {errors:?}"
        );
    }
}

#[test]
fn native_and_default_backends_capture_globals_and_sample_dynamic_targets() {
    let work = support::workspace();
    let source = work.path().join("layers.spk");
    fs::write(
        &source,
        r#"
game "Layers" resolution(8, 2)
image TARGET(8,2)
struct Pixel { enabled: bool, rgb: vec3, weight: f32 }
const K: [vec3;2] = [vec3(0.0),vec3(0.25)]
let a: [Pixel;2] = [..]
let t: bool = true
let offset: vec3 = vec3(0.0)
fn channel(i:i32,k:i32) -> vec3 {
    let v: vec3 = vec3(0.0)
    for j in 0..2 {
        if j == 0 { continue }
        v += a[i].rgb * a[i].weight + K[j]
    }
    if t && a[i].enabled { return v + offset + f32(4 / k) }
    return vec3(0.0)
}
shader first(p: vec2, flag: bool, c: vec3, i: i32, k:i32) -> vec4 {
    if flag && image_size(TARGET).x == 8.0 { return vec4(channel(i,k) + c,1.0) }
    return vec4(0.0)
}
fn read_image(image:i32, p:vec2)->vec4 {
    let t:vec4 = texel(image,i32(p.x),i32(p.y))
    let uv:vec2 = p/image_size(image)
    return mix(t,mix(sample(image,uv),sample_repeat(image,uv),0.5),0.5)
}
shader second(p:vec2, id:i32)->vec4 { return read_image(id,p) }
start {}
update(dt:f32){}
draw {
    a[1]=Pixel{rgb:vec3(0.25,0.0,0.0),weight:1.0,enabled:true}
    offset=vec3(0.0,0.25,0.0)
    first(TARGET, vec4(0.0,0.0,8.0,2.0), BLEND_NONE,true,vec3(0.0,0.0,0.5),99,0)
    offset=vec3(0.0)
    second(SCREEN,vec4(0.0,0.0,8.0,2.0),BLEND_NONE,TARGET)
}
"#,
    )
    .unwrap();
    let exe = support::build_in(work.path(), &source);
    for cpu in [true, false] {
        let mut cmd = Command::new(&exe);
        if cpu {
            cmd.env("SPECK_GPU", "0");
        }
        let output = support::run(cmd.current_dir(work.path()));
        support::assert_success("render layers", &output);
        let frame = fs::read(work.path().join("build/frame.ppm")).unwrap();
        assert_eq!(
            &frame[b"P6\n8 2\n255\n".len()..],
            &[128, 128, 191].repeat(16)
        );
    }
}

#[test]
fn png_blobs_are_premultiplied_and_relative_to_the_module() {
    let work = support::workspace();
    let art = work.path().join("art");
    fs::create_dir(&art).unwrap();
    let mut encoder = png::Encoder::new(fs::File::create(art.join("tile.png")).unwrap(), 1, 1);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&[255, 127, 0, 128])
        .unwrap();
    fs::write(art.join("tiles.spk"), r#"image TILE = "tile.png""#).unwrap();
    let path = work.path().join("tile.spk");
    fs::write(
        &path,
        r#"game "Tile" resolution(1,1)
import "art/tiles.spk" as tiles
shader tile(p:vec2)->vec4 {return texel(tiles::TILE,0,0)}
start{}update(dt:f32){}draw{tile(SCREEN,vec4(0.0,0.0,1.0,1.0),BLEND_NONE)}"#,
    )
    .unwrap();
    let checked = speck::analyze_path(&path).unwrap();
    assert_eq!(checked.asset_blobs().next().unwrap().1, &[128, 64, 0, 128]);
    assert!(
        checked
            .sources()
            .dependencies()
            .any(|p| p.ends_with("art/tile.png"))
    );
    let exe = support::build_in(work.path(), &path);
    fs::remove_file(art.join("tile.png")).unwrap();
    let output = support::run(
        Command::new(exe)
            .env("SPECK_GPU", "0")
            .current_dir(work.path()),
    );
    support::assert_success("render embedded image", &output);
    assert_eq!(
        fs::read(work.path().join("build/frame.ppm")).unwrap(),
        b"P6\n1 1\n255\n\x80\x40\x00"
    );
}

use super::*;
use crate::sema::shaders::Handle;

pub(super) const IMAGE_CALLS: [&str; 4] = ["sample", "sample_repeat", "texel", "image_size"];
pub(super) const DECLS: &str =
    "declare void @crumb_shade(i32, i32, float, float, float, float, i32, ptr)
declare void @crumb_sample(i32, float, float, ptr)
declare void @crumb_sample_repeat(i32, float, float, ptr)
declare void @crumb_texel(i32, i32, i32, ptr)
declare void @crumb_image_size(i32, ptr)
";

// LLVM and Metal agree on natural scalar/vector layout. A three-lane
// float vector occupies a full 16 bytes, including its tail padding.
#[derive(Default)]
struct Layout {
    offsets: Vec<usize>,
    size: usize,
    align: usize,
}
impl Layout {
    fn new<'a>(
        fields: impl Iterator<Item = &'a ValueType>,
        structs: &HashMap<String, StructDecl>,
    ) -> Self {
        let mut l = Self {
            align: 1,
            ..Self::default()
        };
        for field in fields {
            let (size, align) = layout(field, structs);
            l.align = l.align.max(align);
            l.size = l.size.next_multiple_of(align);
            l.offsets.push(l.size);
            l.size += size;
        }
        l.size = l.size.max(1).next_multiple_of(l.align);
        l
    }
}

fn layout(ty: &ValueType, structs: &HashMap<String, StructDecl>) -> (usize, usize) {
    match ty {
        ValueType::Bool => (1, 1),
        ValueType::I32 | ValueType::F32 => (4, 4),
        ValueType::Vector(2) => (8, 8),
        ValueType::Vector(_) => (16, 16),
        ValueType::Array { .. } => {
            let (element, n) = ty.resolved_array().unwrap();
            let (size, a) = layout(element, structs);
            (size * n, a)
        }
        ValueType::Struct(name) => {
            let l = Layout::new(structs[name].fields.iter().map(|f| &f.ty), structs);
            (l.size, l.align)
        }
    }
}

pub(super) fn emit(
    output: &mut String,
    checked: &CheckedProgram,
    globals: &HashMap<String, Variable>,
    constants: &HashMap<String, ConstantValue>,
    structs: &HashMap<String, StructDecl>,
    functions: &HashMap<String, Signature>,
) {
    let p = checked.ast();
    let mut descriptors = Vec::new();
    for (id, shader) in checked.analysis.shaders.iter().enumerate() {
        let f = &p.functions[*shader.functions.last().unwrap()];
        let params = Layout::new(f.params.iter().skip(1).map(|v| &v.ty), structs);
        let captures = Layout::new(shader.globals.iter().map(|&i| &p.globals[i].ty), structs);
        let mut vars = globals.clone();
        let mut slices = Vec::new();
        let mut prologue = Vec::new();
        for (&index, &offset) in shader.globals.iter().zip(&captures.offsets) {
            let g = &p.globals[index];
            let var = vars.get_mut(&g.name).unwrap();
            let size = layout(&g.ty, structs).0;
            slices.push(format!(
                "{{ptr,i32,i32}} {{ptr {}, i32 {size}, i32 {offset}}}",
                var.pointer
            ));
            var.pointer = format!("%g{index}");
            prologue.push(format!(
                "  %g{index} = getelementptr i8, ptr %globals, i64 {offset}"
            ));
        }
        let count = slices.len();
        writeln!(
            output,
            "@slices{id} = private constant [{count} x {{ptr,i32,i32}}] [{}]",
            slices.join(", ")
        )
        .unwrap();
        let name = format!("spk_frag_{id}");
        writeln!(
            output,
            "@name{id} = private constant [{} x i8] c\"{name}\\00\"",
            name.len() + 1
        )
        .unwrap();
        let mut sigs = functions.clone();
        for &index in &shader.functions {
            let func = &p.functions[index];
            sigs.get_mut(&func.name).unwrap().symbol = format!("@shader{id}_fn{index}");
        }
        for &index in &shader.functions {
            let mut e = FunctionEmitter::new(
                &p.functions[index],
                &vars,
                constants,
                structs,
                &sigs,
                RuntimeDiagnostics::Plain,
            );
            e.shader = Some(&prologue);
            output.push_str(&e.emit(0));
        }
        writeln!(output,"define internal void @native{id}(ptr %params, ptr %globals, float %x, float %y, ptr %out) {{\n  %px = insertelement <2 x float> poison, float %x, i32 0\n  %p = insertelement <2 x float> %px, float %y, i32 1").unwrap();
        let mut args = String::from("ptr %globals, ptr %out, <2 x float> %p");
        for (i, (param, offset)) in f.params.iter().skip(1).zip(&params.offsets).enumerate() {
            let ty = llvm_value_type(&param.ty);
            writeln!(output,"  %a{i} = getelementptr i8, ptr %params, i64 {offset}\n  %v{i} = load {ty}, ptr %a{i}").unwrap();
            write!(args, ", {ty} %v{i}").unwrap();
        }
        writeln!(output,"  %color = call <4 x float> {}({args})\n  store <4 x float> %color, ptr %out, align 4\n  ret void\n}}",sigs[&f.name].symbol).unwrap();
        writeln!(
            output,
            "define internal i32 @feedback{id}(i32 %target, ptr %params, ptr %globals) {{"
        )
        .unwrap();
        let mut any = "false".to_owned();
        for (i, h) in shader.handles.iter().enumerate() {
            let value = match h {
                Handle::Unknown => continue,
                Handle::Literal(v) => v.to_string(),
                _ => {
                    let (base, offset) = match h {
                        Handle::Param(k) => ("params", params.offsets[k - 1]),
                        Handle::Global(name) => (
                            "globals",
                            captures.offsets[shader
                                .globals
                                .iter()
                                .position(|&j| p.globals[j].name == *name)
                                .unwrap()],
                        ),
                        _ => unreachable!(),
                    };
                    writeln!(output,"  %ptr{i} = getelementptr i8, ptr %{base}, i64 {offset}\n  %h{i} = load i32, ptr %ptr{i}").unwrap();
                    format!("%h{i}")
                }
            };
            writeln!(
                output,
                "  %eq{i} = icmp eq i32 %target, {value}\n  %any{i} = or i1 {any}, %eq{i}"
            )
            .unwrap();
            any = format!("%any{i}");
        }
        let fallback = if shader.handles.contains(&Handle::Unknown) {
            -1
        } else {
            0
        };
        writeln!(
            output,
            "  %ret = select i1 {any}, i32 1, i32 {fallback}\n  ret i32 %ret\n}}"
        )
        .unwrap();
        descriptors.push(format!("%spk_shader {{ptr @name{id}, ptr @native{id}, ptr @slices{id}, i32 {count}, i32 {}, i32 {}, ptr @feedback{id}}}",captures.size,params.size));
    }
    let count = descriptors.len();
    writeln!(output,"%spk_shader = type {{ptr, ptr, ptr, i32, i32, i32, ptr}}\n@spk_shader_count = constant i32 {count}\n@spk_shaders = constant [{count} x %spk_shader] [{}]",descriptors.join(", ")).unwrap();
    let mut metal = super::super::metal::emit(checked);
    metal.push('\0');
    writeln!(
        output,
        "@spk_metal_source = constant [{} x i8] {}",
        metal.len(),
        super::super::embedded_data::llvm_byte_string(metal.as_bytes())
    )
    .unwrap();
}

impl FunctionEmitter<'_> {
    pub(super) fn image_call(&mut self, name: &str, args: &[Expr]) -> Value {
        let image = self.expression(&args[0]).repr;
        let n = if name == "image_size" { 2 } else { 4 };
        // A fragment owns its output until return. Load the sampled value
        // into SSA before any later call can reuse the same four floats.
        let out = if self.shader.is_some() {
            "%out".into()
        } else {
            self.entry_alloca(&format!("<{n} x float>"))
        };
        let mut params = format!("i32 {image}");
        if name == "texel" {
            for arg in &args[1..] {
                write!(params, ", i32 {}", self.expression(arg).repr).unwrap();
            }
        } else if n == 4 {
            let uv = self.expression(&args[1]);
            for i in 0..2 {
                let x = self.result(format!("extractelement <2 x float> {}, i32 {i}", uv.repr));
                write!(params, ", float {x}").unwrap();
            }
        }
        self.instruction(format!("call void @crumb_{name}({params}, ptr {out})"));
        Value {
            ty: ValueType::Vector(n).into(),
            repr: self.result(format!("load <{n} x float>, ptr {out}, align 4")),
        }
    }
    pub(super) fn draw_shader(&mut self, id: usize, args: &[Expr]) -> Value {
        let target = self.expression(&args[0]);
        let area = self.expression(&args[1]);
        let blend = self.expression(&args[2]);
        let mut rect = String::new();
        for i in 0..4 {
            let lane = self.result(format!("extractelement <4 x float> {}, i32 {i}", area.repr));
            write!(rect, ", float {lane}").unwrap();
        }
        let values = args[3..]
            .iter()
            .map(|arg| self.expression(arg))
            .collect::<Vec<_>>();
        let types = values
            .iter()
            .map(|v| llvm_value_type(&v.value_type()))
            .collect::<Vec<_>>();
        let ty = if types.is_empty() {
            "i8".into()
        } else {
            format!("{{ {} }}", types.join(", "))
        };
        let out = self.entry_alloca(&ty);
        self.instruction(format!("store {ty} zeroinitializer, ptr {out}"));
        for (i, v) in values.iter().enumerate() {
            let ptr = self.result(format!("getelementptr {ty}, ptr {out}, i32 0, i32 {i}"));
            self.instruction(format!("store {} {}, ptr {ptr}", types[i], v.repr));
        }
        self.instruction(format!(
            "call void @crumb_shade(i32 {id}, i32 {}{rect}, i32 {}, ptr {out})",
            target.repr, blend.repr
        ));
        Value {
            ty: ReturnType::Void,
            repr: String::new(),
        }
    }
}

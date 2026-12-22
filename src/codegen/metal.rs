//! Metal uses the type checker's resolved expression types and call graph.
//! Each fragment gets its own helper specializations and capture layout.
use crate::{CheckedProgram, ast::*, builtins, sema::shaders::Facts};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

const PREAMBLE: &str = r#"#include <metal_stdlib>
using namespace metal;
using SpkImages = array<texture2d<float>,96>;
inline int spk_div(int a,int b) { return b==0 || (a==INT_MIN && b==-1) ? 0 : a/b; }
inline int spk_rem(int a,int b) { return b==0 || (a==INT_MIN && b==-1) ? 0 : a%b; }
inline int spk_int(float a) {
    if ((as_type<uint>(a)&0x7fffffffu)>0x7f800000u) return 0;
    return a>=2147483648.0f ? INT_MAX : a<=-2147483648.0f ? INT_MIN : int(a);
}
template<typename T> inline T spk_mod(T x,T y) { return x-y*floor(x/y); }
template<typename T> inline T spk_normalize(T v) {
    float d=length(v);
    return d==0.0f ? T(0.0f) : v/d;
}
inline float4 spk_sample(SpkImages img,int i,float2 uv) {
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    return i<0 || i>=spk_count ? float4(0) : img[i].sample(s,uv,level(0.0f));
}
inline float4 spk_sample_repeat(SpkImages img,int i,float2 uv) {
    constexpr sampler s(filter::linear,address::repeat);
    return i<0 || i>=spk_count ? float4(0) : img[i].sample(s,uv,level(0.0f));
}
inline float4 spk_texel(SpkImages img,int i,int x,int y) {
    if(i<0 || i>=spk_count || x<0 || y<0 || uint(x)>=img[i].get_width() || uint(y)>=img[i].get_height()) return float4(0);
    return img[i].read(uint2(x,y));
}
"#;

fn ident(s: &str) -> String {
    // Hex-encode imported paths so punctuation and keywords cannot alias.
    if s.contains("::") {
        format!(
            "m{}",
            s.bytes().map(|x| format!("{x:02x}")).collect::<String>()
        )
    } else {
        format!("v_{s}")
    }
}
fn ty(t: &ValueType) -> String {
    match t {
        ValueType::I32 => "int".into(),
        ValueType::F32 => "float".into(),
        ValueType::Bool => "bool".into(),
        ValueType::Vector(n) => format!("float{n}"),
        ValueType::Struct(s) => format!("S{}", ident(s)),
        ValueType::Array { .. } => {
            let (e, n) = t.resolved_array().unwrap();
            format!("array<{}, {n}>", ty(e))
        }
    }
}
fn literal(c: &ConstantValue) -> String {
    match c {
        ConstantValue::I32(v) => v.to_string(),
        ConstantValue::F32(v) => format!("{v:?}f"),
        ConstantValue::Bool(v) => v.to_string(),
        ConstantValue::Vector(v) => format!(
            "float{}({})",
            v.len(),
            v.iter()
                .map(|f| format!("{f:?}f"))
                .collect::<Vec<_>>()
                .join(",")
        ),
        ConstantValue::Array { elements, .. } => format!(
            "{}{{{}}}",
            ty(&c.ty()),
            elements.iter().map(literal).collect::<Vec<_>>().join(",")
        ),
        ConstantValue::Struct { fields, .. } => format!(
            "{}{{{}}}",
            ty(&c.ty()),
            fields
                .iter()
                .map(|(_, v)| literal(v))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

fn declare(t: &ValueType, p: &Program, seen: &mut HashSet<String>, out: &mut String) {
    match t {
        ValueType::Struct(name) if seen.insert(name.clone()) => {
            let s = p.structs.iter().find(|s| s.name == *name).unwrap();
            for f in &s.fields {
                declare(&f.ty, p, seen, out);
            }
            writeln!(out, "struct {} {{", ty(t)).unwrap();
            for f in &s.fields {
                writeln!(out, "  {} {};", ty(&f.ty), ident(&f.name)).unwrap();
            }
            out.push_str("};\n");
        }
        ValueType::Array { element, .. } => declare(element, p, seen, out),
        _ => {}
    }
}

pub(super) fn emit(checked: &CheckedProgram) -> String {
    let analysis = &checked.analysis;
    if analysis.shaders.is_empty() {
        return String::new();
    }
    let p = checked.ast();
    let mut out = PREAMBLE.replace("spk_count", &p.images.len().to_string());
    // The active render target is unbound in the texture array.
    out.push_str("inline float2 spk_image_size(SpkImages, int i) { switch(i) {\n");
    writeln!(
        out,
        "case -1: return float2({},{});",
        p.resolution.width(),
        p.resolution.height()
    )
    .unwrap();
    for (i, image) in p.images.iter().enumerate() {
        writeln!(
            out,
            "case {i}: return float2({},{});",
            image.width, image.height
        )
        .unwrap();
    }
    out.push_str("default: return float2(0); } }\n");
    let mut seen = HashSet::new();
    let mut used = HashSet::new();
    for shader in &analysis.shaders {
        for &i in &shader.functions {
            let facts = &analysis.facts[i];
            used.extend(facts.constants.iter().cloned());
            let mut types = facts.types.iter().collect::<Vec<_>>();
            types.sort_by_key(|(span, _)| (span.start, span.end));
            for t in types
                .into_iter()
                .map(|(_, t)| t)
                .chain(p.functions[i].params.iter().map(|a| &a.ty))
            {
                declare(t, p, &mut seen, &mut out);
            }
        }
    }
    for c in builtins::constants(p.resolution) {
        if used.contains(c.name) {
            writeln!(
                out,
                "constant int C{} = {};",
                ident(c.name),
                literal(&c.value)
            )
            .unwrap();
        }
    }
    for c in &p.constants {
        if used.contains(&c.name) {
            writeln!(
                out,
                "constant {} C{} = {};",
                ty(&c.ty),
                ident(&c.name),
                literal(c.value.as_ref().unwrap())
            )
            .unwrap();
        }
    }
    for (id, shader) in analysis.shaders.iter().enumerate() {
        let root = &p.functions[*shader.functions.last().unwrap()];
        writeln!(out, "struct P{id} {{").unwrap();
        for a in root.params.iter().skip(1) {
            writeln!(out, "  {} {};", ty(&a.ty), ident(&a.name)).unwrap();
        }
        writeln!(out, "}};\nstruct G{id} {{").unwrap();
        for &i in &shader.globals {
            let g = &p.globals[i];
            writeln!(out, "  {} {};", ty(&g.ty), ident(&g.name)).unwrap();
        }
        out.push_str("};\n");
        for &i in &shader.functions {
            let f = &p.functions[i];
            let ret = f.return_type.value_type().map_or("void".into(), ty);
            write!(
                out,
                "inline {ret} f{id}_{}(constant G{id} &g, SpkImages img",
                ident(&f.name)
            )
            .unwrap();
            let mut locals = HashMap::new();
            for a in &f.params {
                write!(out, ", {} {}", ty(&a.ty), ident(&a.name)).unwrap();
                locals.insert(a.name.clone(), ident(&a.name));
            }
            out.push_str(") ");
            let writer = Writer {
                p,
                id,
                facts: &analysis.facts[i],
            };
            writer.block(&f.body, &locals, &mut out);
        }
        write!(out,"fragment float4 spk_frag_{id}(float4 pos [[position]], constant P{id} &params [[buffer(0)]], constant G{id} &g [[buffer(1)]], SpkImages img [[texture(0)]]) {{\n  return f{id}_{}(g,img,pos.xy",ident(&root.name)).unwrap();
        for a in root.params.iter().skip(1) {
            write!(out, ",params.{}", ident(&a.name)).unwrap();
        }
        out.push_str(");\n}\n");
    }
    out
}

type Locals = HashMap<String, String>;
struct Writer<'a> {
    p: &'a Program,
    id: usize,
    facts: &'a Facts,
}
impl Writer<'_> {
    fn block(&self, body: &Block, parent: &Locals, out: &mut String) {
        let mut locals = parent.clone();
        out.push_str("{\n");
        for stmt in body {
            let expr = |e: &Expr| self.expr(e, &locals);
            let key = stmt.span.start;
            match &stmt.kind {
                StmtKind::Let { name, ty: t, init } => {
                    writeln!(out, "{} l{key} = {};", ty(t), expr(init)).unwrap();
                    locals.insert(name.clone(), format!("l{key}"));
                }
                StmtKind::Assign { target, op, value } => {
                    let x = expr(target);
                    let y = expr(value);
                    if matches!(op, AssignOp::Divide | AssignOp::Remainder)
                        && self.facts.types[&target.span] == ValueType::I32
                    {
                        let f = if *op == AssignOp::Divide {
                            "spk_div"
                        } else {
                            "spk_rem"
                        };
                        writeln!(out, "{x} = {f}({x},{y});").unwrap();
                    } else {
                        let op = match op {
                            AssignOp::Set => "=",
                            AssignOp::Add => "+=",
                            AssignOp::Subtract => "-=",
                            AssignOp::Multiply => "*=",
                            AssignOp::Divide => "/=",
                            AssignOp::Remainder => "%=",
                        };
                        writeln!(out, "{x} {op} {y};").unwrap();
                    }
                }
                StmtKind::Expr(e) => writeln!(out, "{};", expr(e)).unwrap(),
                StmtKind::If {
                    condition,
                    then_block,
                    else_block,
                } => {
                    write!(out, "if ({}) ", expr(condition)).unwrap();
                    self.block(then_block, &locals, out);
                    if let Some(b) = else_block {
                        out.push_str("else ");
                        self.block(b, &locals, out);
                    }
                }
                StmtKind::While { condition, body } => {
                    write!(out, "while ({}) ", expr(condition)).unwrap();
                    self.block(body, &locals, out);
                }
                StmtKind::For {
                    name,
                    lower,
                    upper,
                    body,
                    ..
                } => {
                    write!(
                        out,
                        "for (int i{key}={}, end{key}={}; i{key}<end{key}; ++i{key}) ",
                        expr(lower),
                        expr(upper)
                    )
                    .unwrap();
                    let mut inner = locals.clone();
                    inner.insert(name.clone(), format!("i{key}"));
                    self.block(body, &inner, out);
                }
                StmtKind::Break => out.push_str("break;\n"),
                StmtKind::Continue => out.push_str("continue;\n"),
                StmtKind::Return(value) => writeln!(
                    out,
                    "return {};",
                    value.as_ref().map(expr).unwrap_or_default()
                )
                .unwrap(),
            }
        }
        out.push_str("}\n");
    }

    fn expr(&self, e: &Expr, locals: &Locals) -> String {
        let expr = |e: &Expr| self.expr(e, locals);
        let list = |args: &[Expr]| args.iter().map(expr).collect::<Vec<_>>().join(",");
        let types = &self.facts.types;
        match &e.kind {
            ExprKind::I32(v) => v.to_string(),
            ExprKind::F32(v) => format!("{v:?}f"),
            ExprKind::Bool(v) => v.to_string(),
            ExprKind::Variable(name) => {
                if !self.facts.external.contains(&e.span) {
                    return locals[name].clone();
                }
                if self.facts.globals.contains(name) {
                    format!("g.{}", ident(name))
                } else {
                    format!("C{}", ident(name))
                }
            }
            ExprKind::ArrayLiteral(values) => {
                format!("{}{{{}}}", ty(&types[&e.span]), list(values))
            }
            ExprKind::ArraySeed(seed) => {
                let init = match seed {
                    ArraySeed::Zero => String::new(),
                    ArraySeed::Text(s) => s
                        .chars()
                        .map(|c| (c as u32).to_string())
                        .collect::<Vec<_>>()
                        .join(","),
                };
                format!("{}{{{init}}}", ty(&types[&e.span]))
            }
            ExprKind::StructLiteral { name, fields } => {
                let s = self.p.structs.iter().find(|s| s.name == *name).unwrap();
                let args = s
                    .fields
                    .iter()
                    .map(|f| expr(&fields.iter().find(|a| a.name == f.name).unwrap().value))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("S{}{{{args}}}", ident(name))
            }
            ExprKind::Field { base, name, .. } => {
                let field = if let ValueType::Vector(n) = types[&base.span] {
                    swizzle(n, name)
                        .unwrap()
                        .iter()
                        .map(|i| b"xyzw"[*i] as char)
                        .collect()
                } else {
                    ident(name)
                };
                format!("({}).{field}", expr(base))
            }
            ExprKind::Index { base, index } => {
                let (_, n) = types[&base.span].resolved_array().unwrap();
                format!("({})[clamp({},0,{})]", expr(base), expr(index), n - 1)
            }
            ExprKind::Unary { op, operand } => {
                let op = if *op == UnaryOp::Not { "!" } else { "-" };
                format!("({op}({}))", expr(operand))
            }
            ExprKind::Binary { left, op, right } => {
                use BinaryOp::*;
                let (a, b) = (expr(left), expr(right));
                if matches!(op, Divide | Remainder) && types[&left.span] == ValueType::I32 {
                    let f = if *op == Divide { "spk_div" } else { "spk_rem" };
                    return format!("{f}({a},{b})");
                }
                let op = match op {
                    Add => "+",
                    Subtract => "-",
                    Multiply => "*",
                    Divide => "/",
                    Remainder => "%",
                    Equal => "==",
                    NotEqual => "!=",
                    Less => "<",
                    LessEqual => "<=",
                    Greater => ">",
                    GreaterEqual => ">=",
                    LogicalAnd => "&&",
                    LogicalOr => "||",
                };
                format!("({a} {op} {b})")
            }
            ExprKind::Conversion { target, args } => {
                let cast = if *target == ValueType::I32 && types[&args[0].span] == ValueType::F32 {
                    "spk_int".into()
                } else {
                    ty(target)
                };
                format!("{cast}({})", list(args))
            }
            ExprKind::Call { name, args } => {
                if self.p.functions.iter().any(|f| f.name == *name) {
                    let comma = if args.is_empty() { "" } else { "," };
                    return format!("f{}_{}(g,img{comma}{})", self.id, ident(name), list(args));
                }
                if matches!(
                    name.as_str(),
                    "image_size" | "sample" | "sample_repeat" | "texel"
                ) {
                    return format!("spk_{name}(img,{})", list(args));
                }
                let shape = args
                    .iter()
                    .map(|a| &types[&a.span])
                    .find(|t| matches!(t, ValueType::Vector(_)));
                let values = args
                    .iter()
                    .map(|arg| {
                        let v = expr(arg);
                        if let Some(t) = shape
                            && types[&arg.span] == ValueType::F32
                        {
                            format!("{}({v})", ty(t))
                        } else {
                            v
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(",");
                match name.as_str() {
                    "length" if shape.is_none() => format!("abs({values})"),
                    "normalize" if shape.is_none() => format!("sign({values})"),
                    "distance" if shape.is_none() => {
                        format!("abs({} - {})", expr(&args[0]), expr(&args[1]))
                    }
                    "dot" if shape.is_none() => {
                        format!("({} * {})", expr(&args[0]), expr(&args[1]))
                    }
                    "mod" | "normalize" => format!("spk_{name}({values})"),
                    "abs" if types[&e.span] == ValueType::I32 => format!("int(abs({values}))"),
                    _ => format!("metal::{name}({values})"),
                }
            }
        }
    }
}

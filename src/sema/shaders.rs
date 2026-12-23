//! Summaries from type checking drive both backends. Check shader effects
//! transitively without imposing shader semantics on ordinary helper calls.
use super::*;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub(crate) enum Handle {
    Literal(i32),
    Global(String),
    Param(usize),
    Unknown,
}

#[derive(Default, Debug)]
pub(crate) struct Facts {
    pub types: HashMap<Span, ValueType>,
    pub globals: HashSet<String>,
    pub external: HashSet<Span>,
    pub constants: HashSet<String>,
    pub calls: Vec<(String, Span, Vec<Handle>)>,
    pub params: Vec<String>,
    pub assigned: HashSet<String>,
    pub writes: Vec<Diagnostic>,
    pub bounds: Vec<Diagnostic>,
}

#[derive(Default, Debug)]
pub(crate) struct Shader {
    pub functions: Vec<usize>,
    pub globals: Vec<usize>,
    pub handles: BTreeSet<Handle>,
}

#[derive(Default, Debug)]
pub(crate) struct Analysis {
    pub facts: Vec<Facts>,
    pub shaders: Vec<Shader>,
    pub stereo: bool,
    pub ordinary: HashSet<usize>,
}

impl FunctionChecker<'_> {
    pub(super) fn handle(&self, e: &Expr) -> Handle {
        match &e.kind {
            ExprKind::I32(n) => Handle::Literal(*n as i32),
            ExprKind::Variable(name) => {
                if let Some(scope) = self.scopes.iter().rposition(|s| s.contains_key(name)) {
                    if scope == 0
                        && let Some(i) = self.facts.params.iter().position(|p| p == name)
                    {
                        return Handle::Param(i);
                    }
                } else if self.globals.contains_key(name) {
                    return Handle::Global(name.clone());
                } else if let Some(ConstantValue::I32(n)) = self.constant_values.get(name) {
                    return Handle::Literal(*n);
                }
                Handle::Unknown
            }
            _ => Handle::Unknown,
        }
    }
}

pub(super) fn signature(f: &Function, diagnostics: &mut Vec<Diagnostic>) -> Signature {
    let mut count = 0;
    if f.params.first().map(|p| &p.ty) != Some(&ValueType::Vector(2))
        || f.return_type != ValueType::Vector(4).into()
    {
        diagnostics.push(Diagnostic::new(
            "shader requires a vec2 first parameter and vec4 return type",
            f.span,
        ));
    }
    let mut params = vec![ValueType::I32, ValueType::Vector(4), ValueType::I32];
    for param in f.params.iter().skip(1) {
        count += match param.ty {
            ValueType::Vector(n) => n,
            ValueType::I32 | ValueType::Bool | ValueType::F32 => 1,
            _ => {
                diagnostics.push(Diagnostic::new(
                    "shader parameters must be scalars or vectors",
                    param.span,
                ));
                0
            }
        };
        params.push(param.ty.clone());
    }
    if count > 32 {
        diagnostics.push(Diagnostic::new(
            "shader parameters exceed 32 scalars",
            f.span,
        ))
    }
    Signature {
        params,
        return_type: ReturnType::Void,
    }
}

pub(super) fn analyze(p: &Program, facts: Vec<Facts>, errors: &mut Vec<Diagnostic>) -> Analysis {
    let mut out = Analysis {
        stereo: p.sounds.iter().any(|s| s.channels == 2),
        ..Default::default()
    };
    let indices = p
        .functions
        .iter()
        .enumerate()
        .map(|(i, f)| (f.name.as_str(), i))
        .collect::<HashMap<_, _>>();
    let mut pending = Vec::new();
    let mut shader_code = HashSet::new();
    for (root, f) in p.functions.iter().enumerate() {
        out.stereo |= facts[root].calls.iter().any(|(n, ..)| {
            !indices.contains_key(n.as_str())
                && matches!(
                    n.as_str(),
                    "play"
                        | "channel_play"
                        | "channel_stop"
                        | "channel_volume"
                        | "channel_lowpass"
                        | "channel_position"
                        | "master_volume"
                )
        });
        if f.kind != FunctionKind::Shader {
            if f.kind != FunctionKind::Named {
                pending.push(root)
            }
            continue;
        }
        let mut shader = Shader::default();
        let mut visiting = HashSet::new();
        let mut summaries: HashMap<usize, BTreeSet<Handle>> = HashMap::new();
        let mut stack = vec![(root, false)];
        let mut globals = HashSet::new();
        while let Some((i, finish)) = stack.pop() {
            if summaries.contains_key(&i) {
                continue;
            }
            let info = &facts[i];
            if !finish {
                if !visiting.insert(i) {
                    errors.push(Diagnostic::new(
                        "recursion is forbidden in shaders",
                        p.functions[i].span,
                    ));
                    continue;
                }
                stack.push((i, true));
                for (name, span, _) in &info.calls {
                    if let Some(&callee) = indices.get(name.as_str()) {
                        if p.functions[callee].kind == FunctionKind::Shader {
                            errors.push(Diagnostic::new(
                                "a shader cannot draw another shader or recurse",
                                *span,
                            ))
                        } else {
                            stack.push((callee, false))
                        }
                    } else if !matches!(
                        name.as_str(),
                        "sample" | "sample_repeat" | "texel" | "image_size"
                    ) {
                        errors.push(Diagnostic::new(
                            format!("shader cannot call effectful builtin `{name}`"),
                            *span,
                        ));
                    }
                }
                continue;
            }
            visiting.remove(&i);
            errors.extend(info.writes.iter().cloned());
            shader_code.insert(i);
            shader.functions.push(i);
            globals.extend(info.globals.iter().cloned());
            let mut handles = BTreeSet::new();
            for (name, _, args) in &info.calls {
                if matches!(name.as_str(), "sample" | "sample_repeat" | "texel") {
                    if let Some(arg) = args.first() {
                        handles.insert(arg.clone());
                    }
                } else if let Some(summary) =
                    indices.get(name.as_str()).and_then(|id| summaries.get(id))
                {
                    for h in summary {
                        handles.insert(match h {
                            Handle::Param(k) => args.get(*k).cloned().unwrap_or(Handle::Unknown),
                            _ => h.clone(),
                        });
                    }
                }
            }
            handles = handles
                .into_iter()
                .map(|h| match h {
                    Handle::Param(k) if info.assigned.contains(&info.params[k]) => Handle::Unknown,
                    _ => h,
                })
                .collect();
            summaries.insert(i, handles);
        }
        shader.handles = summaries.remove(&root).unwrap_or_default();
        shader.globals = p
            .globals
            .iter()
            .enumerate()
            .filter(|(_, g)| globals.contains(&g.name))
            .map(|(i, _)| i)
            .collect();
        out.shaders.push(shader);
    }
    pending.extend((0..facts.len()).filter(|i| !shader_code.contains(i)));
    while let Some(i) = pending.pop() {
        if !out.ordinary.insert(i) {
            continue;
        }
        for (name, _, _) in &facts[i].calls {
            if let Some(&j) = indices.get(name.as_str())
                && p.functions[j].kind == FunctionKind::Named
            {
                pending.push(j)
            }
        }
    }
    for (i, info) in facts.iter().enumerate() {
        if !shader_code.contains(&i) || out.ordinary.contains(&i) {
            errors.extend(info.bounds.iter().cloned());
            for (name, span, _) in &info.calls {
                if matches!(name.as_str(), "sample" | "sample_repeat" | "texel") {
                    errors.push(Diagnostic::new(
                        "sampling is only allowed in shader code",
                        *span,
                    ))
                }
            }
            out.ordinary.insert(i);
        }
    }
    out.facts = facts;
    out
}

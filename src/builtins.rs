use crate::ast::{ConstantValue, ReturnType, ValueType};

pub struct BuiltinFunction {
    pub name: &'static str,
    pub params: &'static [ValueType],
    pub return_type: ReturnType,
    pub llvm_symbol: &'static str,
}

#[derive(Clone)]
pub struct PredefinedConstant {
    pub name: &'static str,
    pub value: ConstantValue,
}

pub const FUNCTIONS: &[BuiltinFunction] = &[
    BuiltinFunction {
        name: "load_i32",
        params: &[ValueType::I32, ValueType::I32],
        return_type: ReturnType::Value(ValueType::I32),
        llvm_symbol: "@crumb_load_i32",
    },
    BuiltinFunction {
        name: "save_i32",
        params: &[ValueType::I32, ValueType::I32],
        return_type: ReturnType::Value(ValueType::Bool),
        llvm_symbol: "@crumb_save_i32",
    },
    BuiltinFunction {
        name: "tone",
        params: &[ValueType::F32, ValueType::F32, ValueType::F32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_tone",
    },
    BuiltinFunction {
        name: "noise",
        params: &[ValueType::F32, ValueType::F32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_noise",
    },
    BuiltinFunction {
        name: "sound_play",
        params: &[ValueType::I32, ValueType::F32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_sound_play",
    },
    BuiltinFunction {
        name: "sound_pause",
        params: &[],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_sound_pause",
    },
    BuiltinFunction {
        name: "sound_resume",
        params: &[],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_sound_resume",
    },
    BuiltinFunction {
        name: "sound_stop",
        params: &[],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_sound_stop",
    },
    BuiltinFunction {
        name: "sound_position",
        params: &[],
        return_type: ReturnType::Value(ValueType::F32),
        llvm_symbol: "@crumb_sound_position",
    },
    BuiltinFunction {
        name: "sound_seek",
        params: &[ValueType::F32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_sound_seek",
    },
    BuiltinFunction {
        name: "print_i32",
        params: &[ValueType::I32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_print_i32",
    },
    BuiltinFunction {
        name: "debug_frame",
        params: &[ValueType::I32, ValueType::F32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_debug_frame",
    },
    BuiltinFunction {
        name: "clear_rgb",
        params: &[ValueType::I32, ValueType::I32, ValueType::I32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_clear_rgb",
    },
    BuiltinFunction {
        name: "fill_rect",
        params: &[const { ValueType::I32 }; 7],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_fill_rect",
    },
    BuiltinFunction {
        name: "blend_rect",
        params: &[const { ValueType::I32 }; 8],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_blend_rect",
    },
    BuiltinFunction {
        name: "read_rgb",
        params: &[ValueType::I32, ValueType::I32],
        return_type: ReturnType::Value(ValueType::I32),
        llvm_symbol: "@crumb_read_rgb",
    },
    BuiltinFunction {
        name: "key_down",
        params: &[ValueType::I32],
        return_type: ReturnType::Value(ValueType::Bool),
        llvm_symbol: "@crumb_key_down",
    },
    BuiltinFunction {
        name: "key_pressed",
        params: &[ValueType::I32],
        return_type: ReturnType::Value(ValueType::Bool),
        llvm_symbol: "@crumb_key_pressed",
    },
    BuiltinFunction {
        name: "key_released",
        params: &[ValueType::I32],
        return_type: ReturnType::Value(ValueType::Bool),
        llvm_symbol: "@crumb_key_released",
    },
    BuiltinFunction {
        name: "quit",
        params: &[],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_request_quit",
    },
];

/// All predefined values for one game's logical framebuffer.
pub fn constants(
    resolution: crate::resolution::Resolution,
) -> impl Iterator<Item = PredefinedConstant> {
    crate::keyboard::KEYS
        .iter()
        .map(|info| PredefinedConstant {
            name: info.name,
            value: ConstantValue::I32(info.key as i32),
        })
        .chain([
            PredefinedConstant {
                name: "FRAMEBUFFER_WIDTH",
                value: ConstantValue::I32(i32::from(resolution.width())),
            },
            PredefinedConstant {
                name: "FRAMEBUFFER_HEIGHT",
                value: ConstantValue::I32(i32::from(resolution.height())),
            },
        ])
}

pub fn is_predefined_constant(name: &str) -> bool {
    constants(crate::resolution::Resolution::DEFAULT).any(|constant| constant.name == name)
}

pub(crate) fn float_shape(args: &[ValueType]) -> Option<ValueType> {
    let mut result = ValueType::F32;
    for arg in args {
        if *arg == ValueType::F32 {
            continue;
        }
        if !matches!(arg, ValueType::Vector(_)) || (result != ValueType::F32 && result != *arg) {
            return None;
        }
        result = arg.clone();
    }
    Some(result)
}

pub(crate) fn math_arity(name: &str) -> Option<usize> {
    Some(match name {
        "abs" | "floor" | "ceil" | "fract" | "sin" | "cos" | "tan" | "exp" | "exp2" | "log"
        | "sqrt" | "sign" | "saturate" | "length" | "normalize" => 1,
        "min" | "max" | "pow" | "mod" | "step" | "dot" | "distance" | "cross" | "atan2" => 2,
        "mix" | "clamp" | "smoothstep" => 3,
        _ => return None,
    })
}

pub(crate) fn math_type(name: &str, args: &[ValueType]) -> Option<ValueType> {
    if math_arity(name)? != args.len() {
        return None;
    }
    if matches!(name, "abs" | "min" | "max" | "clamp") && args.iter().all(|t| *t == ValueType::I32)
    {
        return Some(ValueType::I32);
    }
    let ty = float_shape(args)?;
    match name {
        "cross" if args != [ValueType::Vector(3), ValueType::Vector(3)] => None,
        "dot" | "distance" if args[0] != args[1] => None,
        "dot" | "distance" | "length" => Some(ValueType::F32),
        _ => Some(ty),
    }
}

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
        name: "image_size",
        params: &[ValueType::I32],
        return_type: ReturnType::Value(ValueType::Vector(2)),
        llvm_symbol: "@crumb_image_size",
    },
    BuiltinFunction {
        name: "sample",
        params: &[ValueType::I32, ValueType::Vector(2)],
        return_type: ReturnType::Value(ValueType::Vector(4)),
        llvm_symbol: "@crumb_sample",
    },
    BuiltinFunction {
        name: "sample_repeat",
        params: &[ValueType::I32, ValueType::Vector(2)],
        return_type: ReturnType::Value(ValueType::Vector(4)),
        llvm_symbol: "@crumb_sample_repeat",
    },
    BuiltinFunction {
        name: "texel",
        params: &[ValueType::I32, ValueType::I32, ValueType::I32],
        return_type: ReturnType::Value(ValueType::Vector(4)),
        llvm_symbol: "@crumb_texel",
    },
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
        name: "mouse_x",
        params: &[],
        return_type: ReturnType::Value(ValueType::F32),
        llvm_symbol: "@crumb_mouse_x",
    },
    BuiltinFunction {
        name: "mouse_y",
        params: &[],
        return_type: ReturnType::Value(ValueType::F32),
        llvm_symbol: "@crumb_mouse_y",
    },
    BuiltinFunction {
        name: "mouse_down",
        params: &[ValueType::I32],
        return_type: ReturnType::Value(ValueType::Bool),
        llvm_symbol: "@crumb_mouse_down",
    },
    BuiltinFunction {
        name: "mouse_pressed",
        params: &[ValueType::I32],
        return_type: ReturnType::Value(ValueType::Bool),
        llvm_symbol: "@crumb_mouse_pressed",
    },
    BuiltinFunction {
        name: "show_cursor",
        params: &[ValueType::Bool],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_show_cursor",
    },
    BuiltinFunction {
        name: "quit",
        params: &[],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_request_quit",
    },
    BuiltinFunction {
        name: "pad_down",
        params: &[ValueType::I32],
        return_type: ReturnType::Value(ValueType::Bool),
        llvm_symbol: "@crumb_pad_down",
    },
    BuiltinFunction {
        name: "pad_pressed",
        params: &[ValueType::I32],
        return_type: ReturnType::Value(ValueType::Bool),
        llvm_symbol: "@crumb_pad_pressed",
    },
    BuiltinFunction {
        name: "pad_released",
        params: &[ValueType::I32],
        return_type: ReturnType::Value(ValueType::Bool),
        llvm_symbol: "@crumb_pad_released",
    },
    BuiltinFunction {
        name: "pad_connected",
        params: &[],
        return_type: ReturnType::Value(ValueType::Bool),
        llvm_symbol: "@crumb_pad_connected",
    },
    BuiltinFunction {
        name: "pad_axis",
        params: &[ValueType::I32],
        return_type: ReturnType::Value(ValueType::F32),
        llvm_symbol: "@crumb_pad_axis",
    },
    BuiltinFunction {
        name: "rumble",
        params: &[ValueType::F32, ValueType::F32, ValueType::F32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_rumble",
    },
    BuiltinFunction {
        name: "play",
        params: &[
            ValueType::I32,
            ValueType::F32,
            ValueType::F32,
            ValueType::F32,
        ],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_play",
    },
    BuiltinFunction {
        name: "channel_play",
        params: &[
            ValueType::I32,
            ValueType::I32,
            ValueType::F32,
            ValueType::Bool,
        ],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_channel_play",
    },
    BuiltinFunction {
        name: "channel_stop",
        params: &[ValueType::I32, ValueType::F32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_channel_stop",
    },
    BuiltinFunction {
        name: "channel_volume",
        params: &[ValueType::I32, ValueType::F32, ValueType::F32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_channel_volume",
    },
    BuiltinFunction {
        name: "channel_lowpass",
        params: &[ValueType::I32, ValueType::F32, ValueType::F32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_channel_lowpass",
    },
    BuiltinFunction {
        name: "channel_position",
        params: &[ValueType::I32],
        return_type: ReturnType::Value(ValueType::F32),
        llvm_symbol: "@crumb_channel_position",
    },
    BuiltinFunction {
        name: "master_volume",
        params: &[ValueType::F32, ValueType::F32],
        return_type: ReturnType::Void,
        llvm_symbol: "@crumb_master_volume",
    },
];

pub(crate) const MOUSE_BUTTONS: [(&str, i32); 3] =
    [("MOUSE_LEFT", 0), ("MOUSE_RIGHT", 1), ("MOUSE_MIDDLE", 2)];

const ENGINE_CONSTANTS: &[(&str, i32)] = &[
    ("SCREEN", -1),
    ("BLEND_NONE", 0),
    ("BLEND_OVER", 1),
    ("BLEND_ADD", 2),
    ("BLEND_MULTIPLY", 3),
    ("PAD_A", 0),
    ("PAD_B", 1),
    ("PAD_X", 2),
    ("PAD_Y", 3),
    ("PAD_L1", 4),
    ("PAD_R1", 5),
    ("PAD_L2", 6),
    ("PAD_R2", 7),
    ("PAD_UP", 8),
    ("PAD_DOWN", 9),
    ("PAD_LEFT", 10),
    ("PAD_RIGHT", 11),
    ("PAD_START", 12),
    ("PAD_SELECT", 13),
    ("PAD_L3", 14),
    ("PAD_R3", 15),
    ("PAD_LX", 0),
    ("PAD_LY", 1),
    ("PAD_RX", 2),
    ("PAD_RY", 3),
    ("PAD_LT", 4),
    ("PAD_RT", 5),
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
        .chain(
            ENGINE_CONSTANTS
                .iter()
                .chain(&MOUSE_BUTTONS)
                .map(|&(name, n)| PredefinedConstant {
                    name,
                    value: ConstantValue::I32(n),
                }),
        )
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

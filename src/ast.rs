use crate::diagnostic::Span;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ValueType {
    I32,
    F32,
    Vector(usize),
    Bool,
    Struct(String),
    Array {
        element: Box<ValueType>,
        length: ArrayLength,
    },
}

pub(crate) fn swizzle(width: usize, name: &str) -> Option<Vec<usize>> {
    if !(1..=4).contains(&name.len()) {
        return None;
    }
    name.chars()
        .map(|c| {
            "xyzw"
                .find(c)
                .or_else(|| "rgba".find(c))
                .filter(|i| *i < width)
        })
        .collect()
}

impl ValueType {
    pub(crate) fn vector(name: &str) -> Option<Self> {
        match name {
            "vec2" => Some(Self::Vector(2)),
            "vec3" => Some(Self::Vector(3)),
            "vec4" => Some(Self::Vector(4)),
            _ => None,
        }
    }
    pub(crate) fn width(&self) -> Option<usize> {
        match self {
            Self::Vector(n) => Some(*n),
            Self::F32 => Some(1),
            _ => None,
        }
    }
    pub fn name(&self) -> String {
        match self {
            Self::I32 => "i32".into(),
            Self::Vector(n) => format!("vec{n}"),
            Self::F32 => "f32".into(),
            Self::Bool => "bool".into(),
            Self::Struct(name) => name.clone(),
            Self::Array { element, length } => {
                format!("[{}; {}]", element.name(), length.display())
            }
        }
    }

    pub const fn is_numeric(&self) -> bool {
        matches!(self, Self::I32 | Self::F32)
    }

    pub fn resolved_array(&self) -> Option<(&ValueType, usize)> {
        match self {
            Self::Array {
                element,
                length: ArrayLength::Resolved(length),
            } => Some((element, *length)),
            _ => None,
        }
    }

    pub fn has_invalid_array_length(&self) -> bool {
        match self {
            Self::Array { element, length } => {
                matches!(length, ArrayLength::Invalid) || element.has_invalid_array_length()
            }
            Self::I32 | Self::F32 | Self::Vector(_) | Self::Bool | Self::Struct(_) => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ArrayLength {
    Literal { value: i64, span: Span },
    Constant { name: String, span: Span },
    Resolved(usize),
    Invalid,
}

impl ArrayLength {
    pub fn span(&self) -> Option<Span> {
        match self {
            Self::Literal { span, .. } | Self::Constant { span, .. } => Some(*span),
            Self::Resolved(_) | Self::Invalid => None,
        }
    }

    pub fn display(&self) -> String {
        match self {
            Self::Literal { value, .. } => value.to_string(),
            Self::Constant { name, .. } => name.clone(),
            Self::Resolved(value) => value.to_string(),
            Self::Invalid => "<invalid>".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReturnType {
    Value(ValueType),
    Void,
}

impl ReturnType {
    pub fn name(&self) -> String {
        match self {
            Self::Value(ty) => ty.name(),
            Self::Void => "void".into(),
        }
    }

    pub fn value_type(&self) -> Option<&ValueType> {
        match self {
            Self::Value(ty) => Some(ty),
            Self::Void => None,
        }
    }
}

impl From<ValueType> for ReturnType {
    fn from(value: ValueType) -> Self {
        Self::Value(value)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ConstantValue {
    I32(i32),
    F32(f32),
    Vector(Vec<f32>),
    Bool(bool),
    Struct {
        name: String,
        fields: Vec<(String, ConstantValue)>,
    },
    Array {
        element_type: Box<ValueType>,
        elements: Vec<ConstantValue>,
    },
}

impl ConstantValue {
    pub fn ty(&self) -> ValueType {
        match self {
            Self::I32(_) => ValueType::I32,
            Self::Vector(v) => ValueType::Vector(v.len()),
            Self::F32(_) => ValueType::F32,
            Self::Bool(_) => ValueType::Bool,
            Self::Struct { name, .. } => ValueType::Struct(name.clone()),
            Self::Array {
                element_type,
                elements,
            } => ValueType::Array {
                element: element_type.clone(),
                length: ArrayLength::Resolved(elements.len()),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub resolution: crate::resolution::Resolution,
    pub title: String,
    pub title_span: Span,
    pub structs: Vec<StructDecl>,
    pub images: Vec<ImageAsset>,
    pub sounds: Vec<SoundAsset>,
    pub constants: Vec<Constant>,
    pub globals: Vec<Global>,
    pub functions: Vec<Function>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImageAsset {
    pub name: String,
    pub path: Option<String>,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundAsset {
    pub channels: u16,
    pub name: String,
    pub path: String,
    pub handle: i32,
    pub pcm: Vec<u8>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StructDecl {
    pub name: String,
    pub fields: Vec<StructField>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StructField {
    pub name: String,
    pub ty: ValueType,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constant {
    pub name: String,
    pub ty: ValueType,
    pub init: Expr,
    pub value: Option<ConstantValue>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Global {
    pub name: String,
    pub ty: ValueType,
    pub init: Expr,
    pub value: Option<ConstantValue>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FunctionKind {
    Shader,
    Named,
    Start,
    Update,
    Draw,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    pub kind: FunctionKind,
    pub params: Vec<Param>,
    pub return_type: ReturnType,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: ValueType,
    pub span: Span,
}

pub type Block = Vec<Stmt>;

#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    Let {
        name: String,
        ty: ValueType,
        init: Expr,
    },
    Assign {
        target: Expr,
        op: AssignOp,
        value: Expr,
    },
    Expr(Expr),
    If {
        condition: Expr,
        then_block: Block,
        else_block: Option<Block>,
    },
    While {
        condition: Expr,
        body: Block,
    },
    For {
        name: String,
        name_span: Span,
        lower: Expr,
        upper: Expr,
        body: Block,
    },
    Break,
    Continue,
    Return(Option<Expr>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    I32(i64),
    F32(f32),
    Bool(bool),
    ArrayLiteral(Vec<Expr>),
    ArraySeed(ArraySeed),
    StructLiteral {
        name: String,
        fields: Vec<FieldInitializer>,
    },
    Variable(String),
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Field {
        base: Box<Expr>,
        name: String,
        name_span: Span,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        left: Box<Expr>,
        op: BinaryOp,
        right: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
    },
    Conversion {
        target: ValueType,
        args: Vec<Expr>,
    },
}

/// Compact literals whose capacity comes from the surrounding array type.
#[derive(Clone, Debug, PartialEq)]
pub enum ArraySeed {
    Zero,
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldInitializer {
    pub name: String,
    pub value: Expr,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOp {
    Set,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    LogicalAnd,
    LogicalOr,
}

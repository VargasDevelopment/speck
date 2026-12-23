use std::collections::HashSet;
use std::mem::discriminant;

use crate::ast::{
    ArrayLength, AssignOp, Block, Constant, Expr, Function, FunctionKind, Global, Param, Program,
    ReturnType, SoundAsset, Stmt, StmtKind, StructDecl, StructField, ValueType,
};
use crate::diagnostic::{Diagnostic, Span};
use crate::lexer::{Token, TokenKind};
use crate::resolution::{MAX_DIMENSION, Resolution};

mod expression;
mod limits;

pub fn parse(tokens: Vec<Token>) -> Result<Program, Vec<Diagnostic>> {
    if let Some(import) = import_headers(&tokens)?.first() {
        return Err(vec![Diagnostic::new(
            "imports require a file path; use file-based analysis",
            import.span,
        )]);
    }
    parse_file(tokens, true, HashSet::new())
}

#[derive(Clone, Debug)]
pub(crate) struct Import {
    pub path: String,
    pub alias: String,
    pub span: Span,
}

pub(crate) fn parse_file(
    tokens: Vec<Token>,
    root: bool,
    imported_structs: HashSet<String>,
) -> Result<Program, Vec<Diagnostic>> {
    let mut parser = Parser::new(tokens);
    parser.struct_names.extend(imported_structs);
    parser.run(root).map_err(|error| vec![error])
}

/// Read only top-level import headers before parsing expressions. Imported
/// struct kinds are needed to distinguish `alias::Empty {}` from `if alias::FLAG {}`.
pub(crate) fn import_headers(tokens: &[Token]) -> Result<Vec<Import>, Vec<Diagnostic>> {
    let mut parser = Parser::new(tokens.to_vec());
    let mut depth = 0usize;
    let mut imports = Vec::new();
    while !parser.at(&TokenKind::Eof) {
        if depth == 0 && parser.at(&TokenKind::Import) {
            imports.push(parser.parse_import().map_err(|error| vec![error])?);
        } else {
            match parser.advance().kind {
                TokenKind::LeftBrace => depth += 1,
                TokenKind::RightBrace => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    Ok(imports)
}

pub(crate) fn declared_struct_names(tokens: &[Token]) -> HashSet<String> {
    tokens
        .windows(2)
        .filter_map(|window| {
            if matches!(window[0].kind, TokenKind::Struct)
                && let TokenKind::Identifier(name) = &window[1].kind
            {
                Some(name.clone())
            } else {
                None
            }
        })
        .collect()
}

struct Parser {
    tokens: Vec<Token>,
    cursor: usize,
    nesting: usize,
    struct_names: HashSet<String>,
    value_scopes: Vec<HashSet<String>>,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        let struct_names = declared_struct_names(&tokens);
        Self {
            tokens,
            cursor: 0,
            nesting: 0,
            struct_names,
            value_scopes: Vec::new(),
        }
    }

    fn run(mut self, root: bool) -> Result<Program, Diagnostic> {
        let (title, title_span, resolution) = if root {
            self.expect(&TokenKind::Game, "expected `game` at the start of the file")?;
            let title_token = self.advance();
            let TokenKind::String(title) = title_token.kind else {
                return Err(Diagnostic::new(
                    "expected a quoted game title after `game`",
                    title_token.span,
                ));
            };
            let resolution = if self.at_resolution() {
                self.parse_resolution()?
            } else {
                Resolution::DEFAULT
            };
            self.take(&TokenKind::Semicolon);
            (title, title_token.span, resolution)
        } else {
            (String::new(), self.current().span, Resolution::DEFAULT)
        };
        let mut structs = Vec::new();
        let mut images = Vec::new();
        let mut sounds = Vec::new();
        let mut constants = Vec::new();
        let mut globals = Vec::new();
        let mut functions = Vec::new();
        while !self.at(&TokenKind::Eof) {
            if self.at_resolution() {
                return Err(self.error_here(if root {
                    "resolution may be declared only once, immediately after the game title"
                } else {
                    "imported files cannot declare resolution; set it in the game header"
                }));
            }
            if !root
                && matches!(
                    self.current().kind,
                    TokenKind::Game | TokenKind::Start | TokenKind::Update | TokenKind::Draw
                )
            {
                return Err(self.error_here(
                    "imported files cannot declare `game`, `start`, `update`, or `draw`",
                ));
            }
            if self.at(&TokenKind::Import) {
                self.parse_import()?;
            } else if self.at(&TokenKind::Struct) {
                structs.push(self.parse_struct()?);
            } else if matches!(&self.current().kind,TokenKind::Identifier(n) if n=="image") {
                images.push(self.parse_image()?);
            } else if self.at_sound_declaration() {
                sounds.push(self.parse_sound()?);
            } else if self.at(&TokenKind::Const) {
                constants.push(self.parse_constant()?);
            } else if self.at(&TokenKind::Let) {
                globals.push(self.parse_global()?);
            } else if self.at(&TokenKind::Start) {
                functions.push(self.parse_start()?);
            } else if self.at(&TokenKind::Update) {
                functions.push(self.parse_update()?);
            } else if self.at(&TokenKind::Draw) {
                functions.push(self.parse_draw()?);
            } else if matches!(&self.current().kind,TokenKind::Identifier(n) if n=="shader") {
                let mut f = self.parse_named_function()?;
                f.kind = FunctionKind::Shader;
                functions.push(f);
            } else if self.at(&TokenKind::Fn) {
                functions.push(self.parse_named_function()?);
            } else {
                return Err(self.error_here(
                    "expected a top-level `struct`, `sound`, `const`, `let`, `fn`, `start`, `update`, or `draw` declaration",
                ));
            }
        }

        Ok(Program {
            resolution,
            title,
            title_span,
            structs,
            sounds,
            images,
            constants,
            globals,
            functions,
        })
    }

    fn parse_image(&mut self) -> Result<crate::ast::ImageAsset, Diagnostic> {
        let start = self.advance().span;
        let (name, _) = self.identifier("expected image name")?;
        let (path, width, height, end) = if self.take(&TokenKind::Equal) {
            let token = self.advance();
            let TokenKind::String(path) = token.kind else {
                return Err(Diagnostic::new("expected a quoted PNG path", token.span));
            };
            (Some(path), 0, 0, token.span)
        } else {
            self.expect(
                &TokenKind::LeftParen,
                "expected `(` or `=` after image name",
            )?;
            let size = |p: &mut Self| {
                let token = p.advance();
                match token.kind {
                    TokenKind::Integer(n @ 1..=8192) => Ok(n as u32),
                    _ => Err(Diagnostic::new(
                        "image dimensions must be integers from 1 to 8192",
                        token.span,
                    )),
                }
            };
            let w = size(self)?;
            self.expect(&TokenKind::Comma, "expected comma between image dimensions")?;
            let h = size(self)?;
            (
                None,
                w,
                h,
                self.expect(
                    &TokenKind::RightParen,
                    "expected `)` after image dimensions",
                )?
                .span,
            )
        };
        self.optional_semicolon();
        Ok(crate::ast::ImageAsset {
            name,
            path,
            width,
            height,
            rgba: Vec::new(),
            span: start.merge(end),
        })
    }

    fn parse_sound(&mut self) -> Result<SoundAsset, Diagnostic> {
        let start = self.advance().span;
        let (name, _) = self.identifier("expected a sound name")?;
        self.expect(&TokenKind::Equal, "expected `=` before sound asset path")?;
        let path_token = self.advance();
        let TokenKind::String(path) = path_token.kind else {
            return Err(Diagnostic::new(
                "expected a quoted WAV file path after `=`",
                path_token.span,
            ));
        };
        let end = self.optional_semicolon().unwrap_or(path_token.span);
        Ok(SoundAsset {
            name,
            path,
            handle: 0,
            channels: 1,
            pcm: Vec::new(),
            span: start.merge(end),
        })
    }

    fn at_sound_declaration(&self) -> bool {
        matches!(&self.current().kind, TokenKind::Identifier(name) if name == "sound")
    }

    fn at_resolution(&self) -> bool {
        matches!(&self.current().kind, TokenKind::Identifier(name) if name == "resolution")
    }

    fn parse_resolution(&mut self) -> Result<Resolution, Diagnostic> {
        let start = self.advance().span;
        self.expect(&TokenKind::LeftParen, "expected `(` after `resolution`")?;
        let width = self.resolution_dimension("width")?;
        self.expect(
            &TokenKind::Comma,
            "expected `,` between resolution dimensions",
        )?;
        let height = self.resolution_dimension("height")?;
        let end = self
            .expect(
                &TokenKind::RightParen,
                "expected `)` after resolution dimensions",
            )?
            .span;
        Resolution::new(width, height).map_err(|message| Diagnostic::new(message, start.merge(end)))
    }

    fn resolution_dimension(&mut self, name: &str) -> Result<u16, Diagnostic> {
        let token = self.advance();
        let TokenKind::Integer(value) = token.kind else {
            return Err(Diagnostic::new(
                format!(
                    "resolution {name} must be a positive integer literal between 1 and {MAX_DIMENSION}"
                ),
                token.span,
            ));
        };
        if !(1..=i64::from(MAX_DIMENSION)).contains(&value) {
            return Err(Diagnostic::new(
                format!("resolution {name} must be between 1 and {MAX_DIMENSION}, found {value}"),
                token.span,
            ));
        }
        Ok(value as u16)
    }

    fn parse_import(&mut self) -> Result<Import, Diagnostic> {
        let start = self.expect(&TokenKind::Import, "expected `import`")?.span;
        let path_token = self.advance();
        let TokenKind::String(path) = path_token.kind else {
            return Err(Diagnostic::new(
                "expected a quoted file path after `import`",
                path_token.span,
            ));
        };
        self.expect(&TokenKind::As, "expected `as` after import path")?;
        let (alias, end) = self.identifier("expected an import alias after `as`")?;
        self.take(&TokenKind::Semicolon);
        Ok(Import {
            path,
            alias,
            span: start.merge(end),
        })
    }

    fn qualified_name(&mut self, name: String, start: Span) -> Result<(String, Span), Diagnostic> {
        if self.take(&TokenKind::ColonColon) {
            let (member, end) = self.identifier("expected a declaration name after `::`")?;
            if self.at(&TokenKind::ColonColon) {
                return Err(self.error_here("qualified names use one import alias and one declaration; imports are not reexported"));
            }
            Ok((format!("{name}::{member}"), start.merge(end)))
        } else {
            Ok((name, start))
        }
    }

    fn parse_struct(&mut self) -> Result<StructDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Struct, "expected `struct`")?.span;
        let (name, _) = self.identifier("expected a struct name")?;
        self.expect(&TokenKind::LeftBrace, "expected `{` after the struct name")?;
        let mut fields = Vec::new();
        while !self.at(&TokenKind::RightBrace) && !self.at(&TokenKind::Eof) {
            let (field_name, field_span) = self.identifier("expected a field name")?;
            self.expect(&TokenKind::Colon, "expected `:` after field name")?;
            let ty = self.parse_value_type()?;
            fields.push(StructField {
                name: field_name,
                ty,
                span: field_span,
            });
            self.take(&TokenKind::Comma);
        }
        let end = self
            .expect(&TokenKind::RightBrace, "expected `}` after struct fields")?
            .span;
        Ok(StructDecl {
            name,
            fields,
            span: start.merge(end),
        })
    }

    fn parse_constant(&mut self) -> Result<Constant, Diagnostic> {
        let start = self.expect(&TokenKind::Const, "expected `const`")?.span;
        let (name, _) = self.identifier("expected a constant name")?;
        self.expect(&TokenKind::Colon, "expected `:` after constant name")?;
        let ty = self.parse_value_type()?;
        self.expect(
            &TokenKind::Equal,
            "expected `=` before constant initializer",
        )?;
        let init = self.expression()?;
        let end = self.optional_semicolon().unwrap_or(init.span);
        Ok(Constant {
            name,
            ty,
            init,
            value: None,
            span: start.merge(end),
        })
    }

    fn parse_global(&mut self) -> Result<Global, Diagnostic> {
        let start = self.expect(&TokenKind::Let, "expected `let`")?.span;
        let (name, _) = self.identifier("expected a global variable name")?;
        self.expect(&TokenKind::Colon, "expected `:` after variable name")?;
        let ty = self.parse_value_type()?;
        self.expect(&TokenKind::Equal, "expected `=` before global initializer")?;
        let init = self.expression()?;
        let end = self.optional_semicolon().unwrap_or(init.span);
        Ok(Global {
            name,
            ty,
            init,
            value: None,
            span: start.merge(end),
        })
    }

    fn parse_start(&mut self) -> Result<Function, Diagnostic> {
        let start = self.expect(&TokenKind::Start, "expected `start`")?.span;
        let (body, end) = self.block_with_bindings(Vec::new())?;
        Ok(Function {
            name: "start".into(),
            kind: FunctionKind::Start,
            params: Vec::new(),
            return_type: ReturnType::Void,
            body,
            span: start.merge(end),
        })
    }

    fn parse_update(&mut self) -> Result<Function, Diagnostic> {
        let start = self.expect(&TokenKind::Update, "expected `update`")?.span;
        self.expect(&TokenKind::LeftParen, "expected `(` after `update`")?;
        let (name, name_span) = self.identifier("expected the frame-delta parameter name")?;
        self.expect(
            &TokenKind::Colon,
            "expected `:` after the frame-delta parameter name",
        )?;
        let ty = self.parse_value_type()?;
        self.expect(
            &TokenKind::RightParen,
            "expected `)` after the frame-delta parameter",
        )?;
        let (body, end) = self.block_with_bindings(vec![name.clone()])?;
        Ok(Function {
            name: "update".into(),
            kind: FunctionKind::Update,
            params: vec![Param {
                name,
                ty,
                span: name_span,
            }],
            return_type: ReturnType::Void,
            body,
            span: start.merge(end),
        })
    }

    fn parse_draw(&mut self) -> Result<Function, Diagnostic> {
        let start = self.expect(&TokenKind::Draw, "expected `draw`")?.span;
        let (body, end) = self.block_with_bindings(Vec::new())?;
        Ok(Function {
            name: "draw".into(),
            kind: FunctionKind::Draw,
            params: Vec::new(),
            return_type: ReturnType::Void,
            body,
            span: start.merge(end),
        })
    }

    fn parse_named_function(&mut self) -> Result<Function, Diagnostic> {
        let start = self.advance().span;
        let (name, _) = self.identifier("expected a function name")?;
        self.expect(&TokenKind::LeftParen, "expected `(` after function name")?;
        let mut params = Vec::new();
        if !self.at(&TokenKind::RightParen) {
            loop {
                let (param_name, span) = self.identifier("expected a parameter name")?;
                self.expect(&TokenKind::Colon, "expected `:` after parameter name")?;
                let ty = self.parse_value_type()?;
                params.push(Param {
                    name: param_name,
                    ty,
                    span,
                });
                if !self.take(&TokenKind::Comma) {
                    break;
                }
            }
        }
        self.expect(&TokenKind::RightParen, "expected `)` after parameters")?;
        self.expect(
            &TokenKind::Arrow,
            "expected `->` and a return type after parameters",
        )?;
        let return_type = self.parse_return_type()?;
        let parameter_names = params.iter().map(|param| param.name.clone()).collect();
        let (body, end) = self.block_with_bindings(parameter_names)?;
        Ok(Function {
            name,
            kind: FunctionKind::Named,
            params,
            return_type,
            body,
            span: start.merge(end),
        })
    }

    fn parse_value_type(&mut self) -> Result<ValueType, Diagnostic> {
        self.nested(Self::value_type)
    }

    fn value_type(&mut self) -> Result<ValueType, Diagnostic> {
        let token = self.advance();
        match token.kind {
            TokenKind::I32 => Ok(ValueType::I32),
            TokenKind::F32 => Ok(ValueType::F32),
            TokenKind::Bool => Ok(ValueType::Bool),
            TokenKind::Identifier(name) if ValueType::vector(&name).is_some() => {
                Ok(ValueType::vector(&name).unwrap())
            }
            TokenKind::Identifier(name) => self
                .qualified_name(name, token.span)
                .map(|(name, _)| ValueType::Struct(name)),
            TokenKind::LeftBracket => {
                let element = self.parse_value_type()?;
                self.expect(
                    &TokenKind::Semicolon,
                    "expected `;` between the array element type and length",
                )?;
                let length = if self.take(&TokenKind::Minus) {
                    let token = self.advance();
                    let TokenKind::Integer(value) = token.kind else {
                        return Err(Diagnostic::new(
                            "expected an integer literal after `-` in array length",
                            token.span,
                        ));
                    };
                    ArrayLength::Literal {
                        value: -value,
                        span: token.span,
                    }
                } else {
                    let token = self.advance();
                    match token.kind {
                        TokenKind::Integer(value) => ArrayLength::Literal {
                            value,
                            span: token.span,
                        },
                        TokenKind::Identifier(name) => {
                            let (name, span) = self.qualified_name(name, token.span)?;
                            ArrayLength::Constant { name, span }
                        }
                        _ => {
                            return Err(Diagnostic::new(
                                "array length must be a positive integer literal or an `i32` constant",
                                token.span,
                            ));
                        }
                    }
                };
                self.expect(&TokenKind::RightBracket, "expected `]` after array type")?;
                Ok(ValueType::Array {
                    element: Box::new(element),
                    length,
                })
            }
            TokenKind::Void => Err(Diagnostic::new(
                "`void` is only valid as a function return type",
                token.span,
            )),
            _ => Err(Diagnostic::new(
                "expected a scalar, struct, or fixed array type",
                token.span,
            )),
        }
    }

    fn parse_return_type(&mut self) -> Result<ReturnType, Diagnostic> {
        if self.take(&TokenKind::Void) {
            Ok(ReturnType::Void)
        } else {
            self.parse_value_type().map(ReturnType::Value)
        }
    }

    fn block_with_bindings(&mut self, bindings: Vec<String>) -> Result<(Block, Span), Diagnostic> {
        self.value_scopes.push(bindings.into_iter().collect());
        let result = self.block();
        self.value_scopes.pop();
        result
    }

    fn block(&mut self) -> Result<(Block, Span), Diagnostic> {
        self.nested(Self::block_contents)
    }

    fn block_contents(&mut self) -> Result<(Block, Span), Diagnostic> {
        self.expect(&TokenKind::LeftBrace, "expected `{` to begin block")?;
        self.value_scopes.push(HashSet::new());
        let mut statements = Vec::new();
        while !self.at(&TokenKind::RightBrace) && !self.at(&TokenKind::Eof) {
            statements.push(self.statement()?);
        }
        let end = self
            .expect(&TokenKind::RightBrace, "expected `}` to close block")?
            .span;
        self.value_scopes.pop();
        Ok((statements, end))
    }

    fn statement(&mut self) -> Result<Stmt, Diagnostic> {
        if self.at(&TokenKind::Break) || self.at(&TokenKind::Continue) {
            let token = self.advance();
            self.optional_semicolon();
            return Ok(Stmt {
                kind: if token.kind == TokenKind::Break {
                    StmtKind::Break
                } else {
                    StmtKind::Continue
                },
                span: token.span,
            });
        }
        if self.at(&TokenKind::Let) {
            return self.let_statement();
        }
        if self.at(&TokenKind::If) {
            return self.if_statement();
        }
        if self.at(&TokenKind::While) {
            return self.while_statement();
        }
        if self.at(&TokenKind::For) {
            return self.for_statement();
        }
        if self.at(&TokenKind::Return) {
            return self.return_statement();
        }
        let expression = self.expression()?;
        if self.at_assignment_operator() {
            return self.assignment_statement(expression);
        }
        let end = self.optional_semicolon().unwrap_or(expression.span);
        let span = expression.span.merge(end);
        Ok(Stmt {
            kind: StmtKind::Expr(expression),
            span,
        })
    }

    fn let_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Let, "expected `let`")?.span;
        let (name, _) = self.identifier("expected a local variable name")?;
        self.expect(&TokenKind::Colon, "expected `:` after variable name")?;
        let ty = self.parse_value_type()?;
        self.expect(&TokenKind::Equal, "expected `=` before initializer")?;
        let init = self.expression()?;
        let end = self.optional_semicolon().unwrap_or(init.span);
        self.value_scopes
            .last_mut()
            .expect("local declarations are parsed inside a block")
            .insert(name.clone());
        Ok(Stmt {
            kind: StmtKind::Let { name, ty, init },
            span: start.merge(end),
        })
    }

    fn assignment_statement(&mut self, target: Expr) -> Result<Stmt, Diagnostic> {
        let start = target.span;
        let token = self.advance();
        let op = match token.kind {
            TokenKind::Equal => AssignOp::Set,
            TokenKind::PlusEqual => AssignOp::Add,
            TokenKind::MinusEqual => AssignOp::Subtract,
            TokenKind::StarEqual => AssignOp::Multiply,
            TokenKind::SlashEqual => AssignOp::Divide,
            TokenKind::PercentEqual => AssignOp::Remainder,
            _ => {
                return Err(Diagnostic::new(
                    "expected an assignment operator",
                    token.span,
                ));
            }
        };
        let value = self.expression()?;
        let end = self.optional_semicolon().unwrap_or(value.span);
        Ok(Stmt {
            kind: StmtKind::Assign { target, op, value },
            span: start.merge(end),
        })
    }

    fn if_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::If, "expected `if`")?.span;
        let condition = self.expression()?;
        let (then_block, then_end) = self.block()?;
        let (else_block, end) = if self.take(&TokenKind::Else) {
            if self.at(&TokenKind::If) {
                let nested = self.nested(Self::if_statement)?;
                let end = nested.span;
                (Some(vec![nested]), end)
            } else {
                let (block, block_end) = self.block()?;
                (Some(block), block_end)
            }
        } else {
            (None, then_end)
        };
        Ok(Stmt {
            kind: StmtKind::If {
                condition,
                then_block,
                else_block,
            },
            span: start.merge(end),
        })
    }

    fn while_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::While, "expected `while`")?.span;
        let condition = self.expression()?;
        let (body, end) = self.block()?;
        Ok(Stmt {
            kind: StmtKind::While { condition, body },
            span: start.merge(end),
        })
    }

    fn for_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::For, "expected `for`")?.span;
        let (name, name_span) = self.identifier("expected a loop variable after `for`")?;
        self.expect(&TokenKind::In, "expected `in` after loop variable")?;
        let lower = self.expression()?;
        self.expect(&TokenKind::DotDot, "expected `..` between range bounds")?;
        let upper = self.expression()?;
        let (body, end) = self.block_with_bindings(vec![name.clone()])?;
        Ok(Stmt {
            kind: StmtKind::For {
                name,
                name_span,
                lower,
                upper,
                body,
            },
            span: start.merge(end),
        })
    }

    fn return_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Return, "expected `return`")?.span;
        let value = if self.at(&TokenKind::RightBrace) || self.at(&TokenKind::Semicolon) {
            None
        } else {
            Some(self.expression()?)
        };
        let value_end = value.as_ref().map(|expression| expression.span);
        let end = self.optional_semicolon().or(value_end).unwrap_or(start);
        Ok(Stmt {
            kind: StmtKind::Return(value),
            span: start.merge(end),
        })
    }

    fn nested<T>(
        &mut self,
        parse: fn(&mut Self) -> Result<T, Diagnostic>,
    ) -> Result<T, Diagnostic> {
        if self.nesting == limits::MAX_NESTING {
            return Err(limits::exceeded(self.current().span));
        }
        self.nesting += 1;
        let result = parse(self);
        self.nesting -= 1;
        result
    }

    fn identifier(&mut self, message: &str) -> Result<(String, Span), Diagnostic> {
        let token = self.advance();
        if let TokenKind::Identifier(name) = token.kind {
            Ok((name, token.span))
        } else {
            Err(Diagnostic::new(message, token.span))
        }
    }

    fn optional_semicolon(&mut self) -> Option<Span> {
        if self.at(&TokenKind::Semicolon) {
            Some(self.advance().span)
        } else {
            None
        }
    }

    fn expect(&mut self, kind: &TokenKind, message: &str) -> Result<Token, Diagnostic> {
        if self.at(kind) {
            Ok(self.advance())
        } else {
            Err(self.error_here(message))
        }
    }

    fn take(&mut self, kind: &TokenKind) -> bool {
        if self.at(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn at(&self, kind: &TokenKind) -> bool {
        discriminant(&self.current().kind) == discriminant(kind)
    }

    fn at_assignment_operator(&self) -> bool {
        matches!(
            self.current().kind,
            TokenKind::Equal
                | TokenKind::PlusEqual
                | TokenKind::MinusEqual
                | TokenKind::StarEqual
                | TokenKind::SlashEqual
                | TokenKind::PercentEqual
        )
    }

    fn current(&self) -> &Token {
        &self.tokens[self.cursor]
    }

    fn advance(&mut self) -> Token {
        let token = self.current().clone();
        if !matches!(token.kind, TokenKind::Eof) {
            self.cursor += 1;
        }
        token
    }

    fn error_here(&self, message: &str) -> Diagnostic {
        Diagnostic::new(message, self.current().span)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{BinaryOp, ExprKind};
    use crate::lexer;

    fn parse_source(source: &str) -> Program {
        parse(lexer::lex(source).expect("lexing should pass")).expect("parsing should pass")
    }

    #[test]
    fn multiplication_binds_more_tightly_than_addition() {
        let program = parse_source(
            "game \"Precedence\"\nlet result: i32 = 1 + 2 * 3\nstart {}\nupdate(dt: f32) {}\ndraw {}",
        );
        let ExprKind::Binary { op, right, .. } = &program.globals[0].init.kind else {
            panic!("expected a binary expression");
        };
        assert_eq!(*op, BinaryOp::Add);
        assert!(matches!(
            right.kind,
            ExprKind::Binary {
                op: BinaryOp::Multiply,
                ..
            }
        ));
    }

    #[test]
    fn parses_functions_control_flow_and_calls() {
        let program = parse_source(
            r#"game "Flow"
fn choose(value: i32) -> i32 {
    if value > 0 { return value } else { return 0 }
}
start { let x: i32 = 2; while x > 0 { x = x - 1 } print_i32(choose(x)) }
update(dt: f32) {}
draw {}
"#,
        );
        assert_eq!(program.functions.len(), 4);
        assert_eq!(program.functions[0].name, "choose");
        assert!(matches!(
            program.functions[0].body[0].kind,
            StmtKind::If { .. }
        ));
    }

    #[test]
    fn parses_array_types_literals_indexing_and_indexed_assignment() {
        let program = parse_source(
            r#"game "Arrays"
const COUNT: i32 = 3
let values: [i32; COUNT] = [1, 2, 3]
start { let value: i32 = values[1] values[2] += value }
update(dt: f32) {}
draw {}
"#,
        );
        assert!(matches!(
            program.globals[0].ty,
            ValueType::Array {
                length: ArrayLength::Constant { .. },
                ..
            }
        ));
        assert!(matches!(
            program.globals[0].init.kind,
            ExprKind::ArrayLiteral(_)
        ));
        assert!(matches!(
            program.functions[0].body[1].kind,
            StmtKind::Assign {
                target: Expr {
                    kind: ExprKind::Index { .. },
                    ..
                },
                op: AssignOp::Add,
                ..
            }
        ));
    }

    #[test]
    fn parses_struct_declarations_literals_fields_and_field_assignment() {
        let program = parse_source(
            r#"game "Structs"
struct Point { x: i32, y: i32 }
let point: Point = Point { y: 2, x: 1 }
start { let x: i32 = point.x point.y += x }
update(dt: f32) {}
draw {}
"#,
        );
        assert_eq!(program.structs[0].name, "Point");
        assert_eq!(program.structs[0].fields.len(), 2);
        assert!(matches!(
            program.globals[0].init.kind,
            ExprKind::StructLiteral { .. }
        ));
        assert!(matches!(
            program.functions[0].body[1].kind,
            StmtKind::Assign {
                target: Expr {
                    kind: ExprKind::Field { .. },
                    ..
                },
                op: AssignOp::Add,
                ..
            }
        ));
    }

    #[test]
    fn parses_range_for_as_a_statement() {
        let program = parse_source(
            r#"game "Range"
start {
    for i in 1..4 {
        print_i32(i)
    }
}
update(dt: f32) {}
draw {}
"#,
        );
        let StmtKind::For {
            name, lower, upper, ..
        } = &program.functions[0].body[0].kind
        else {
            panic!("expected a range-based for statement");
        };
        assert_eq!(name, "i");
        assert!(matches!(lower.kind, ExprKind::I32(1)));
        assert!(matches!(upper.kind, ExprKind::I32(4)));
    }

    #[test]
    fn reports_missing_block_close() {
        let tokens = lexer::lex("game \"Oops\"\nstart {").expect("lexing should pass");
        let errors = parse(tokens).expect_err("parsing should fail");
        assert!(errors[0].message.contains("expected `}`"));
    }

    #[test]
    fn parses_constants_void_conversions_and_compound_assignments() {
        let program = parse_source(
            r#"game "Syntax"
const LIMIT: i32 = 10
let x: f32 = f32(LIMIT)
fn effect() -> void { return }
start { x += 1.0 x -= 1.0 x *= 2.0 x /= 2.0 x %= 2.0 effect() }
update(dt: f32) {}
draw {}
"#,
        );
        assert_eq!(program.constants.len(), 1);
        assert_eq!(program.functions[0].return_type, ReturnType::Void);
        assert!(matches!(
            program.globals[0].init.kind,
            ExprKind::Conversion {
                target: ValueType::F32,
                ..
            }
        ));
        let operators = program.functions[1]
            .body
            .iter()
            .filter_map(|statement| match statement.kind {
                StmtKind::Assign { op, .. } => Some(op),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            operators,
            vec![
                AssignOp::Add,
                AssignOp::Subtract,
                AssignOp::Multiply,
                AssignOp::Divide,
                AssignOp::Remainder,
            ]
        );
    }

    #[test]
    fn boolean_composition_has_the_documented_precedence() {
        let program = parse_source(
            "game \"Booleans\"\nconst VALUE: bool = false || true && 1 == 1\nstart {}\nupdate(dt: f32) {}\ndraw {}",
        );
        let ExprKind::Binary { op, right, .. } = &program.constants[0].init.kind else {
            panic!("expected logical-or expression");
        };
        assert_eq!(*op, BinaryOp::LogicalOr);
        let ExprKind::Binary {
            op: right_op,
            right: equality,
            ..
        } = &right.kind
        else {
            panic!("expected logical-and expression");
        };
        assert_eq!(*right_op, BinaryOp::LogicalAnd);
        assert!(matches!(
            equality.kind,
            ExprKind::Binary {
                op: BinaryOp::Equal,
                ..
            }
        ));
    }

    #[test]
    fn rejects_void_in_value_type_positions() {
        for source in [
            "game \"Bad\"\nlet value: void = 1\nstart {}\nupdate(dt: f32) {}\ndraw {}",
            "game \"Bad\"\nconst VALUE: void = 1\nstart {}\nupdate(dt: f32) {}\ndraw {}",
            "game \"Bad\"\nfn bad(value: void) -> void {}\nstart {}\nupdate(dt: f32) {}\ndraw {}",
            "game \"Bad\"\nstart { let value: void = 1 }\nupdate(dt: f32) {}\ndraw {}",
        ] {
            let tokens = lexer::lex(source).expect("lexing should pass");
            let errors = parse(tokens).expect_err("void value type should fail");
            assert!(
                errors[0]
                    .message
                    .contains("only valid as a function return type")
            );
        }
    }
}

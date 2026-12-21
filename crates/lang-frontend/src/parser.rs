//! Recursive-descent parser for backslash v0.1.

use crate::ast::{
    AssignStmt, AwaitStmt, Block, BlockSearchTarget, CallArg, CallArgValue, CallStmt, CompareOp,
    Condition, ConstDecl, ConstExpr, EnumDecl, EnumVariantDecl, ExecuteClause, ExecuteStmt,
    ExportDecl, FnDecl, HookBinding, HookBlockFilter, HookDecl, HookDimensionFilter,
    HookTextFilter, IfStmt, ImplDecl, IntExpr, IntOp, LetStmt, LetTextStmt, Name, NbtEntry,
    NbtExpr, Param, ParamType, Path, PredicateExpr, ProcStmt, Program, RawBlock, RawBlockItem,
    RawCommand, RawCommandPart, ReturnStmt, SelectExpr, SelectorOperand, SelectorValue, SpawnStmt,
    StatHookSpec, StateDecl, Stmt, StructDecl, StructFieldDecl, StructFieldInit, TargetBlockTarget,
    TextExpr, TextOperand, TraitAssociatedTypeDecl, TraitDecl, TypeParamDecl, TypeRef, UseDecl,
    ValueExpr, ValueType, WhileStmt,
};
use crate::diagnostic::{Diagnostic, codes};
use crate::lexer::{
    Keyword, RawBlockItemToken, RawCommandPartToken, Token, TokenKind, lex_expression_fragment,
};
use crate::span::Span;

/// Result of parsing one token stream.
#[derive(Clone, Debug, Default)]
pub struct ParseOutput {
    /// The partially recovered syntax tree.
    pub program: Program,
    /// Syntax errors in source order.
    pub diagnostics: Vec<Diagnostic>,
}

/// Parses a complete token stream, which must end with an EOF token.
#[must_use]
pub fn parse(tokens: &[Token]) -> ParseOutput {
    let mut parser = Parser::new(tokens, false);
    let program = parser.parse_program();
    ParseOutput {
        program,
        diagnostics: parser.diagnostics,
    }
}

/// Parses a complete token stream with top-level module items enabled.
#[must_use]
pub fn parse_module(tokens: &[Token]) -> ParseOutput {
    let mut parser = Parser::new(tokens, true);
    let program = parser.parse_program();
    ParseOutput {
        program,
        diagnostics: parser.diagnostics,
    }
}

struct Parser<'tokens> {
    tokens: &'tokens [Token],
    position: usize,
    diagnostics: Vec<Diagnostic>,
    module_items: bool,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum NbtNumericKind {
    Byte,
    Short,
    Int,
    Long,
    Float,
    Double,
}

impl NbtNumericKind {
    const fn name(self) -> &'static str {
        match self {
            Self::Byte => "byte",
            Self::Short => "short",
            Self::Int => "int",
            Self::Long => "long",
            Self::Float => "float",
            Self::Double => "double",
        }
    }

    fn integer_range(self) -> Option<(i128, i128)> {
        match self {
            Self::Byte => Some((i128::from(i8::MIN), i128::from(i8::MAX))),
            Self::Short => Some((i128::from(i16::MIN), i128::from(i16::MAX))),
            Self::Int => Some((i128::from(i32::MIN), i128::from(i32::MAX))),
            Self::Long => Some((i128::from(i64::MIN), i128::from(i64::MAX))),
            Self::Float | Self::Double => None,
        }
    }
}

fn split_nbt_number(raw: &str) -> (&str, NbtNumericKind) {
    let Some(last) = raw.chars().last() else {
        return (raw, NbtNumericKind::Double);
    };
    let kind = match last {
        'b' | 'B' => Some(NbtNumericKind::Byte),
        's' | 'S' => Some(NbtNumericKind::Short),
        'l' | 'L' => Some(NbtNumericKind::Long),
        'f' | 'F' => Some(NbtNumericKind::Float),
        'd' | 'D' => Some(NbtNumericKind::Double),
        _ => None,
    };
    kind.map_or((raw, NbtNumericKind::Double), |kind| {
        (&raw[..raw.len() - last.len_utf8()], kind)
    })
}

impl<'tokens> Parser<'tokens> {
    const fn new(tokens: &'tokens [Token], module_items: bool) -> Self {
        Self {
            tokens,
            position: 0,
            diagnostics: Vec::new(),
            module_items,
        }
    }

    // WORKAROUND: `map_or_else` unifies the fallback token's `'static`
    // lifetime with the borrowed-token lifetime; the explicit branch keeps
    // the borrow tied to `self`.
    #[allow(clippy::option_if_let_else)]
    fn current(&self) -> &Token {
        if let Some(token) = self.tokens.get(self.position) {
            token
        } else {
            Self::fallback_token()
        }
    }

    fn fallback_token() -> &'static Token {
        static FALLBACK: std::sync::LazyLock<Token> = std::sync::LazyLock::new(|| Token {
            kind: TokenKind::Eof,
            span: Span::default(),
        });
        &FALLBACK
    }

    fn previous_span(&self) -> Span {
        self.position
            .checked_sub(1)
            .and_then(|index| self.tokens.get(index))
            .map_or_else(|| self.current().span, |token| token.span)
    }

    fn at_eof(&self) -> bool {
        matches!(self.current().kind, TokenKind::Eof)
    }

    fn bump(&mut self) -> Token {
        let token = self.current().clone();
        if !self.at_eof() {
            self.position += 1;
        }
        token
    }

    fn check_keyword(&self, keyword: Keyword) -> bool {
        matches!(self.current().kind, TokenKind::Keyword(found) if found == keyword)
    }

    fn check_contextual_word(&self, word: &str) -> bool {
        matches!(&self.current().kind, TokenKind::Identifier(text) if text == word)
    }

    fn eat_contextual_word(&mut self, word: &str) -> bool {
        if self.check_contextual_word(word) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn check_kind(&self, kind: &TokenKind) -> bool {
        &self.current().kind == kind
    }

    fn eat_kind(&mut self, kind: &TokenKind) -> bool {
        if self.check_kind(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn error(&mut self, code: &'static str, span: Span, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(code, "syntax", span, message));
    }

    fn expect_kind(&mut self, kind: &TokenKind, description: &str) -> bool {
        if self.eat_kind(kind) {
            return true;
        }
        let span = self.current().span;
        self.error(codes::SYNTAX, span, format!("expected {description}"));
        false
    }

    fn expect_semicolon(&mut self, context: &str) -> bool {
        self.expect_kind(&TokenKind::Semicolon, &format!("`;` {context}"))
    }

    fn expect_name(&mut self, role: &str) -> Option<Name> {
        if let TokenKind::Identifier(text) = &self.current().kind {
            let name = Name {
                text: text.clone(),
                span: self.current().span,
            };
            self.bump();
            return Some(name);
        }
        let span = self.current().span;
        self.error(codes::SYNTAX, span, format!("expected {role}"));
        None
    }

    fn integer_literal(&mut self, value: u64, span: Span) -> i32 {
        i32::try_from(value).unwrap_or_else(|_| {
            self.error(
                codes::INVALID_INTEGER,
                span,
                "integer literal must be in 0..=2147483647",
            );
            0
        })
    }

    fn parse_program(&mut self) -> Program {
        let mut program = Program::default();
        if self.check_keyword(Keyword::Namespace) {
            program.namespace = self.parse_namespace();
        } else {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected a `namespace` declaration at the start of the file",
            );
        }
        loop {
            if self.check_keyword(Keyword::Use) {
                if let Some(declaration) = self.parse_use() {
                    program.uses.push(declaration);
                }
            } else if self.module_items && self.check_export_start() {
                if let Some(declaration) = self.parse_export() {
                    program.exports.push(declaration);
                }
            } else {
                break;
            }
        }
        loop {
            if self.check_keyword(Keyword::Const) {
                if let Some(declaration) = self.parse_const_declaration() {
                    program.constants.push(declaration);
                }
            } else if self.module_items && self.check_export_start() {
                if let Some(declaration) = self.parse_export() {
                    program.exports.push(declaration);
                }
            } else if self.check_keyword(Keyword::Pub)
                || self.check_keyword(Keyword::Fn)
                || self.check_keyword(Keyword::Async)
            {
                if let Some(declaration) = self.parse_function() {
                    program.functions.push(declaration);
                }
            } else if self.check_keyword(Keyword::Hook) {
                if let Some(declaration) = self.parse_hook() {
                    program.hooks.push(declaration);
                }
            } else if self.check_keyword(Keyword::Enum) {
                if let Some(declaration) = self.parse_enum() {
                    program.enums.push(declaration);
                }
            } else if self.check_keyword(Keyword::Struct) {
                if let Some(declaration) = self.parse_struct() {
                    program.structs.push(declaration);
                }
            } else if self.check_keyword(Keyword::Trait) {
                if let Some(declaration) = self.parse_trait() {
                    program.traits.push(declaration);
                }
            } else if self.check_keyword(Keyword::Impl) {
                if let Some(declaration) = self.parse_impl() {
                    program.impls.push(declaration);
                }
            } else {
                break;
            }
        }
        if !self.at_eof() {
            let span = self.current().span;
            let expected = if self.module_items {
                "`namespace`, `use`, `export`, `const`, `fn`, `pub fn`, `hook`, `enum`, `struct`, `trait`, or `impl`"
            } else {
                "`namespace`, `use`, `const`, `fn`, `pub fn`, `hook`, `enum`, `struct`, `trait`, or `impl`"
            };
            self.error(
                codes::SYNTAX,
                span,
                format!("unexpected token at top level; expected {expected}"),
            );
        }
        program
    }

    fn parse_namespace(&mut self) -> Option<Name> {
        self.bump();
        let name = self.expect_name("a namespace name after `namespace`");
        self.expect_semicolon("after the namespace declaration");
        name
    }

    fn parse_use(&mut self) -> Option<UseDecl> {
        let start = self.current().span;
        self.bump();
        let path = self.parse_path("a module path after `use`")?;
        let end_before_semicolon = self.previous_span();
        self.expect_semicolon("after the `use` declaration");
        Some(UseDecl {
            span: start.join(end_before_semicolon),
            path,
        })
    }

    fn check_export_start(&self) -> bool {
        matches!(
            &self.current().kind,
            TokenKind::Identifier(text) if text == "export"
        )
    }

    fn parse_export(&mut self) -> Option<ExportDecl> {
        let start = self.current().span;
        self.bump();
        let name = self.expect_name("a name after `export`")?;
        let end = self.previous_span();
        self.expect_semicolon("after the export name");
        Some(ExportDecl {
            name,
            span: start.join(end),
        })
    }

    fn parse_const_declaration(&mut self) -> Option<ConstDecl> {
        let start = self.current().span;
        self.bump();
        let name = self.expect_name("a constant name after `const`")?;
        let ty = if self.eat_kind(&TokenKind::Colon) {
            let Some(ty) = self.parse_type_ref("a type after `:`") else {
                self.skip_to_statement_end();
                return None;
            };
            Some(ty)
        } else {
            None
        };
        if !self.expect_kind(&TokenKind::Equal, "`=` after the constant name") {
            self.skip_to_statement_end();
            return None;
        }
        let value = if ty.is_some() {
            let Some(value) = self.parse_value_expr() else {
                self.skip_to_statement_end();
                return None;
            };
            Self::const_expr_from_value(value)
        } else if self.is_text_literal_start() {
            let Some(value) = self.parse_text_expr() else {
                self.skip_to_statement_end();
                return None;
            };
            ConstExpr::Text(value)
        } else if self.is_nbt_literal_start() {
            let Some(value) = self.parse_nbt_value() else {
                self.skip_to_statement_end();
                return None;
            };
            ConstExpr::Nbt(value)
        } else if self.is_select_call_start()
            || matches!(self.current().kind, TokenKind::Selector(_))
        {
            let Some(selector) = self.parse_const_selector() else {
                self.skip_to_statement_end();
                return None;
            };
            ConstExpr::Selector(selector)
        } else {
            let Some(value) = self.parse_value_expr() else {
                self.skip_to_statement_end();
                return None;
            };
            Self::const_expr_from_value(value)
        };
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the constant declaration");
        Some(ConstDecl {
            name,
            ty,
            value,
            span: start.join(before_semicolon),
        })
    }

    fn const_expr_from_value(value: ValueExpr) -> ConstExpr {
        match value {
            ValueExpr::Int(expression) => ConstExpr::Int(expression),
            ValueExpr::Bool(condition) => ConstExpr::Bool(condition),
        }
    }

    fn parse_const_selector(&mut self) -> Option<SelectorValue> {
        if self.is_select_call_start() {
            return self
                .parse_select_call()
                .map(|select| SelectorValue::Select(Box::new(select)));
        }
        if let TokenKind::Selector(value) = &self.current().kind {
            let value = value.clone();
            let span = self.current().span;
            self.bump();
            Some(SelectorValue::Literal { value, span })
        } else {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected a selector literal or `select(...)`",
            );
            None
        }
    }

    fn is_nbt_literal_start(&self) -> bool {
        matches!(
            self.current().kind,
            TokenKind::LBrace
                | TokenKind::LBracket
                | TokenKind::NbtNumber(_)
                | TokenKind::NbtText(_)
        ) || (matches!(self.current().kind, TokenKind::Minus)
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::NbtNumber(_),
                    ..
                })
            ))
    }

    #[allow(clippy::too_many_lines)]
    fn parse_nbt_value(&mut self) -> Option<NbtExpr> {
        match &self.current().kind {
            TokenKind::LBrace => self.parse_nbt_compound(),
            TokenKind::LBracket => self.parse_nbt_list(),
            TokenKind::Text(text) | TokenKind::NbtText(text) => {
                let value = text.clone();
                let span = self.current().span;
                self.bump();
                Some(NbtExpr::String { value, span })
            }
            TokenKind::Integer(_) | TokenKind::Minus | TokenKind::NbtNumber(_) => {
                self.parse_nbt_number(None)
            }
            TokenKind::Identifier(_) => {
                let path = self.parse_path("an NBT constant")?;
                Some(NbtExpr::Reference(path))
            }
            TokenKind::Keyword(Keyword::True | Keyword::False) => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "NBT has no boolean tag; use `1b` or `0b`",
                );
                None
            }
            _ => {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "expected an NBT value");
                None
            }
        }
    }

    fn parse_nbt_compound(&mut self) -> Option<NbtExpr> {
        let start = self.current().span;
        self.bump();
        let mut entries = Vec::new();
        if self.eat_kind(&TokenKind::RBrace) {
            let span = start.join(self.previous_span());
            return Some(NbtExpr::Compound { entries, span });
        }
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed NBT compound");
                return None;
            }
            let key_token = self.current().clone();
            let key = match &key_token.kind {
                TokenKind::Identifier(text) | TokenKind::Text(text) | TokenKind::NbtText(text) => {
                    text.clone()
                }
                _ => {
                    self.error(
                        codes::SYNTAX,
                        key_token.span,
                        "expected an NBT compound key",
                    );
                    return None;
                }
            };
            self.bump();
            if !self.expect_kind(&TokenKind::Colon, "`:` after an NBT compound key") {
                return None;
            }
            let value = self.parse_nbt_value()?;
            entries.push(NbtEntry {
                key,
                key_span: key_token.span,
                value,
            });
            if self.eat_kind(&TokenKind::Comma) {
                if self.eat_kind(&TokenKind::RBrace) {
                    let span = start.join(self.previous_span());
                    return Some(NbtExpr::Compound { entries, span });
                }
                continue;
            }
            if self.eat_kind(&TokenKind::RBrace) {
                let span = start.join(self.previous_span());
                return Some(NbtExpr::Compound { entries, span });
            }
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `,` or `}` in an NBT compound",
            );
            return None;
        }
    }

    fn parse_nbt_list(&mut self) -> Option<NbtExpr> {
        let start = self.current().span;
        self.bump();
        let array_kind = match &self.current().kind {
            TokenKind::Identifier(name)
                if matches!(name.as_str(), "B" | "I" | "L")
                    && matches!(
                        self.tokens.get(self.position + 1),
                        Some(Token {
                            kind: TokenKind::Semicolon,
                            ..
                        })
                    ) =>
            {
                Some(match name.as_str() {
                    "B" => NbtNumericKind::Byte,
                    "I" => NbtNumericKind::Int,
                    "L" => NbtNumericKind::Long,
                    _ => return None,
                })
            }
            _ => None,
        };
        if array_kind.is_some() {
            self.bump();
            self.bump();
        }
        let mut values = Vec::new();
        if !self.eat_kind(&TokenKind::RBracket) {
            loop {
                if self.at_eof() {
                    let span = self.current().span;
                    self.error(codes::SYNTAX, span, "unclosed NBT list");
                    return None;
                }
                let value = match array_kind {
                    Some(kind) => self.parse_nbt_number(Some(kind))?,
                    None => self.parse_nbt_value()?,
                };
                values.push(value);
                if self.eat_kind(&TokenKind::Comma) {
                    if self.eat_kind(&TokenKind::RBracket) {
                        break;
                    }
                    continue;
                }
                if self.eat_kind(&TokenKind::RBracket) {
                    break;
                }
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "expected `,` or `]` in an NBT list");
                return None;
            }
        }
        let span = start.join(self.previous_span());
        Some(match array_kind {
            Some(NbtNumericKind::Byte) => NbtExpr::ByteArray { values, span },
            Some(NbtNumericKind::Int) => NbtExpr::IntArray { values, span },
            Some(NbtNumericKind::Long) => NbtExpr::LongArray { values, span },
            Some(NbtNumericKind::Short | NbtNumericKind::Float | NbtNumericKind::Double) | None => {
                NbtExpr::List { values, span }
            }
        })
    }

    fn parse_nbt_number(&mut self, expected: Option<NbtNumericKind>) -> Option<NbtExpr> {
        let start = self.current().span;
        let negative = self.eat_kind(&TokenKind::Minus);
        let token = self.current().clone();
        let span = if negative {
            start.join(token.span)
        } else {
            token.span
        };
        match token.kind {
            TokenKind::Integer(magnitude) => {
                self.bump();
                let signed = if negative {
                    -i128::from(magnitude)
                } else {
                    i128::from(magnitude)
                };
                self.nbt_integer(expected.unwrap_or(NbtNumericKind::Int), signed, span)
            }
            TokenKind::NbtNumber(raw) => {
                self.bump();
                self.nbt_number_text(&raw, negative, expected, span)
            }
            _ => {
                self.error(codes::SYNTAX, token.span, "expected an NBT number");
                None
            }
        }
    }

    fn nbt_integer(&mut self, kind: NbtNumericKind, value: i128, span: Span) -> Option<NbtExpr> {
        let Some((low, high)) = kind.integer_range() else {
            self.error(codes::SYNTAX, span, "expected an integer NBT literal");
            return None;
        };
        if value < low || value > high {
            self.error(
                codes::INVALID_INTEGER,
                span,
                format!("NBT {} literal is outside {low}..={high}", kind.name()),
            );
            return None;
        }
        let value = match kind {
            NbtNumericKind::Byte => NbtExpr::Byte {
                value: i8::try_from(value).ok()?,
                span,
            },
            NbtNumericKind::Short => NbtExpr::Short {
                value: i16::try_from(value).ok()?,
                span,
            },
            NbtNumericKind::Int => NbtExpr::Int {
                value: i32::try_from(value).ok()?,
                span,
            },
            NbtNumericKind::Long => NbtExpr::Long {
                value: i64::try_from(value).ok()?,
                span,
            },
            NbtNumericKind::Float | NbtNumericKind::Double => return None,
        };
        Some(value)
    }

    #[allow(clippy::too_many_lines)]
    fn nbt_number_text(
        &mut self,
        raw: &str,
        negative: bool,
        expected: Option<NbtNumericKind>,
        span: Span,
    ) -> Option<NbtExpr> {
        let (digits, kind) = split_nbt_number(raw);
        if let Some(expected) = expected
            && expected != kind
        {
            let message = format!(
                "NBT {} array elements must be {} literals",
                expected.name(),
                expected.name()
            );
            self.error(codes::SYNTAX, span, message);
            return None;
        }
        match kind {
            NbtNumericKind::Byte
            | NbtNumericKind::Short
            | NbtNumericKind::Int
            | NbtNumericKind::Long => {
                if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                    self.error(
                        codes::SYNTAX,
                        span,
                        format!("invalid NBT {} literal", kind.name()),
                    );
                    return None;
                }
                let Ok(magnitude) = digits.parse::<i128>() else {
                    self.error(
                        codes::INVALID_INTEGER,
                        span,
                        format!("NBT {} literal is too large", kind.name()),
                    );
                    return None;
                };
                let value = if negative { -magnitude } else { magnitude };
                self.nbt_integer(kind, value, span)
            }
            NbtNumericKind::Float | NbtNumericKind::Double => {
                let text = if negative {
                    format!("-{digits}")
                } else {
                    digits.to_owned()
                };
                match kind {
                    NbtNumericKind::Float => {
                        let Ok(value) = text.parse::<f32>() else {
                            self.error(codes::SYNTAX, span, "invalid NBT float literal");
                            return None;
                        };
                        if !value.is_finite() {
                            self.error(codes::SYNTAX, span, "NBT float literal must be finite");
                            return None;
                        }
                        Some(NbtExpr::Float { value, span })
                    }
                    NbtNumericKind::Double => {
                        let Ok(value) = text.parse::<f64>() else {
                            self.error(codes::SYNTAX, span, "invalid NBT double literal");
                            return None;
                        };
                        if !value.is_finite() {
                            self.error(codes::SYNTAX, span, "NBT double literal must be finite");
                            return None;
                        }
                        Some(NbtExpr::Double { value, span })
                    }
                    NbtNumericKind::Byte
                    | NbtNumericKind::Short
                    | NbtNumericKind::Int
                    | NbtNumericKind::Long => None,
                }
            }
        }
    }

    fn parse_block_nbt_matches(&mut self, callee: &Path) -> Option<IntExpr> {
        let nbt = self.parse_nbt_value()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after block_nbt_matches pattern") {
            return None;
        }
        Some(IntExpr::BlockNbtMatches {
            nbt,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn expect_path_segment(&mut self, role: &str) -> Option<Name> {
        if self.check_keyword(Keyword::Spawn) {
            let name = Name {
                text: "spawn".to_owned(),
                span: self.current().span,
            };
            self.bump();
            return Some(name);
        }
        self.expect_name(role)
    }

    fn parse_path(&mut self, role: &str) -> Option<Path> {
        let first = self.expect_name(role)?;
        Some(self.finish_path(first))
    }

    fn parse_value_path(&mut self, role: &str) -> Option<Path> {
        let first = if self.check_keyword(Keyword::SelfValue) {
            let name = Name {
                text: "self".to_owned(),
                span: self.current().span,
            };
            self.bump();
            name
        } else {
            self.expect_name(role)?
        };
        Some(self.finish_path(first))
    }

    fn finish_path(&mut self, first: Name) -> Path {
        let start = first.span;
        let mut end = first.span;
        let mut segments = vec![first];
        while self.check_kind(&TokenKind::Dot) {
            let dot_span = self.current().span;
            self.bump();
            let Some(segment) = self.expect_path_segment("an identifier after `.`") else {
                self.error(codes::SYNTAX, dot_span, "a path segment must follow `.`");
                break;
            };
            end = segment.span;
            segments.push(segment);
        }
        Path {
            segments,
            span: start.join(end),
        }
    }

    fn parse_function(&mut self) -> Option<FnDecl> {
        self.parse_function_decl(false, false)
    }

    #[allow(clippy::too_many_lines)]
    fn parse_function_decl(
        &mut self,
        allow_receiver: bool,
        allow_signature_only: bool,
    ) -> Option<FnDecl> {
        let start = self.current().span;
        let public = if self.check_keyword(Keyword::Pub) {
            self.bump();
            if !self.check_keyword(Keyword::Fn) && !self.check_keyword(Keyword::Async) {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "expected `fn` after `pub`");
                self.synchronize_to_block_or_item();
            }
            true
        } else {
            false
        };
        let is_async = if self.check_keyword(Keyword::Async) {
            self.bump();
            true
        } else {
            false
        };
        if !self.check_keyword(Keyword::Fn) {
            if is_async {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected `fn` after `async`; hooks and other items cannot be declared `async`",
                );
            }
            return None;
        }
        self.bump();
        let name = self.expect_name("a function name after `fn`")?;
        let type_params = self.parse_type_params();
        self.expect_kind(&TokenKind::LParen, "`(` after the function name");
        let mut receiver = None;
        if allow_receiver && self.check_keyword(Keyword::SelfValue) {
            let receiver_span = self.current().span;
            self.bump();
            receiver = Some(receiver_span);
            if self.check_kind(&TokenKind::Colon) {
                self.error(
                    codes::SYNTAX,
                    receiver_span,
                    "methods take `self` by value; write `self` without a type annotation",
                );
                self.skip_to_closing_paren();
            } else if self.eat_kind(&TokenKind::Comma) && self.check_kind(&TokenKind::RParen) {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "expected a parameter after `,`");
            }
        }
        let mut params = Vec::new();
        if !self.check_kind(&TokenKind::RParen) {
            loop {
                if self.check_keyword(Keyword::SelfValue) {
                    let span = self.current().span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "`self` must be the first parameter of a method and takes no type annotation",
                    );
                    self.skip_to_closing_paren();
                    break;
                }
                let Some(parameter_name) = self.expect_name("a parameter name") else {
                    self.skip_to_closing_paren();
                    break;
                };
                if !self.expect_kind(&TokenKind::Colon, "`:` after the parameter name") {
                    self.skip_to_closing_paren();
                    break;
                }
                let Some((ty, ty_span)) = self.parse_parameter_type("a parameter type") else {
                    self.skip_to_closing_paren();
                    break;
                };
                params.push(Param {
                    span: parameter_name.span.join(ty_span),
                    name: parameter_name,
                    ty,
                });
                if self.eat_kind(&TokenKind::Comma) {
                    if self.check_kind(&TokenKind::RParen) {
                        let span = self.current().span;
                        self.error(codes::SYNTAX, span, "expected a parameter after `,`");
                        break;
                    }
                    continue;
                }
                break;
            }
        }
        self.expect_kind(&TokenKind::RParen, "`)` after the parameter list");
        let return_type = if self.eat_kind(&TokenKind::Arrow) {
            let Some((ty, _)) = self.parse_return_type("a return type after `->`") else {
                self.synchronize_to_block_or_item();
                return None;
            };
            ty
        } else {
            ValueType::Void
        };
        if allow_signature_only && self.check_kind(&TokenKind::Semicolon) {
            let end = self.current().span;
            self.bump();
            return Some(FnDecl {
                public,
                is_async,
                receiver,
                type_params,
                name,
                params,
                return_type,
                body: Block {
                    statements: Vec::new(),
                    span: Span::point(end.start),
                },
                has_body: false,
                span: start.join(end),
            });
        }
        if !self.check_kind(&TokenKind::LBrace) {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `{` to start the function body",
            );
            self.synchronize_to_block_or_item();
            if !self.check_kind(&TokenKind::LBrace) {
                return None;
            }
        }
        let body = self.parse_block();
        let end = self.previous_span();
        Some(FnDecl {
            public,
            is_async,
            receiver,
            type_params,
            name,
            params,
            return_type,
            body,
            has_body: true,
            span: start.join(end),
        })
    }

    #[allow(clippy::too_many_lines)]
    fn parse_trait(&mut self) -> Option<TraitDecl> {
        let start = self.current().span;
        self.bump();
        let name = self.expect_name("a trait name after `trait`")?;
        let type_params = self.parse_type_params();
        let mut supertraits = Vec::new();
        if self.eat_kind(&TokenKind::Colon) {
            loop {
                let supertrait = self.parse_type_ref("a supertrait after `:`")?;
                supertraits.push(supertrait);
                if !self.eat_kind(&TokenKind::Plus) {
                    break;
                }
            }
        }
        if !self.expect_kind(&TokenKind::LBrace, "`{` after the trait header") {
            self.synchronize_to_block_or_item();
            return None;
        }
        let mut associated_types = Vec::new();
        let mut methods = Vec::new();
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed trait; expected `}`");
                break;
            }
            if self.eat_kind(&TokenKind::RBrace) {
                break;
            }
            if self.check_keyword(Keyword::Pub) {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "trait methods cannot be `pub`; `pub` only marks top-level Minecraft functions",
                );
                self.bump();
                if !self.check_keyword(Keyword::Fn) && !self.check_keyword(Keyword::Async) {
                    let span = self.current().span;
                    self.error(codes::SYNTAX, span, "expected `fn` after `pub`");
                    self.skip_to_impl_end();
                    break;
                }
            }
            if self.eat_contextual_word("type") {
                let Some(associated_name) = self.expect_name("an associated type name") else {
                    self.skip_to_impl_end();
                    break;
                };
                if self.check_kind(&TokenKind::Lt) {
                    let span = self.current().span;
                    self.error(
                        codes::UNSUPPORTED,
                        span,
                        "generic associated types are not supported",
                    );
                    self.skip_to_impl_end();
                    break;
                }
                let start_span = associated_name.span;
                if !self.expect_semicolon("after the associated type declaration") {
                    self.skip_to_impl_end();
                    break;
                }
                let end = self.previous_span();
                associated_types.push(TraitAssociatedTypeDecl {
                    name: associated_name,
                    span: start_span.join(end),
                });
                continue;
            }
            if !self.check_keyword(Keyword::Fn) && !self.check_keyword(Keyword::Async) {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected `fn`, `type`, or `}` in trait block",
                );
                self.skip_to_impl_end();
                break;
            }
            if let Some(method) = self.parse_function_decl(true, true) {
                methods.push(method);
            } else {
                self.skip_to_impl_end();
                break;
            }
        }
        let end = self.previous_span();
        Some(TraitDecl {
            type_params,
            name,
            supertraits,
            associated_types,
            methods,
            span: start.join(end),
        })
    }

    #[allow(clippy::too_many_lines)]
    fn parse_impl(&mut self) -> Option<ImplDecl> {
        let start = self.current().span;
        self.bump();
        let type_params = self.parse_type_params();
        let first_path = self.parse_path("a trait or type name after `impl`")?;
        let first_args = if self.check_kind(&TokenKind::Lt) {
            self.parse_type_arguments()?
        } else {
            Vec::new()
        };
        let (trait_ref, target, target_args) = if self.check_keyword(Keyword::For) {
            self.bump();
            let trait_ref = if first_args.is_empty() {
                TypeRef::Named(first_path)
            } else {
                TypeRef::Generic {
                    path: first_path,
                    args: first_args,
                }
            };
            let target = self.parse_path("a type name after `for`")?;
            let target_args = if self.check_kind(&TokenKind::Lt) {
                self.parse_type_arguments()?
            } else {
                Vec::new()
            };
            (Some(trait_ref), target, target_args)
        } else {
            (None, first_path, first_args)
        };
        if !self.expect_kind(&TokenKind::LBrace, "`{` after the impl type") {
            self.synchronize_to_block_or_item();
            return None;
        }
        let mut associated_types = Vec::new();
        let mut methods = Vec::new();
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed impl; expected `}`");
                break;
            }
            if self.eat_kind(&TokenKind::RBrace) {
                break;
            }
            if self.check_keyword(Keyword::Pub) {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "impl methods cannot be `pub`; `pub` only marks top-level Minecraft functions",
                );
                self.bump();
                if !self.check_keyword(Keyword::Fn) && !self.check_keyword(Keyword::Async) {
                    let span = self.current().span;
                    self.error(codes::SYNTAX, span, "expected `fn` after `pub`");
                    self.skip_to_impl_end();
                    break;
                }
            }
            if self.eat_contextual_word("type") {
                let Some(associated_name) = self.expect_name("an associated type name") else {
                    self.skip_to_impl_end();
                    break;
                };
                if self.check_kind(&TokenKind::Lt) {
                    let span = self.current().span;
                    self.error(
                        codes::UNSUPPORTED,
                        span,
                        "generic associated types are not supported",
                    );
                    self.skip_to_impl_end();
                    break;
                }
                if !self.expect_kind(&TokenKind::Equal, "`=` after the associated type name") {
                    self.skip_to_impl_end();
                    break;
                }
                let Some(ty) = self.parse_type_ref("an associated type after `=`") else {
                    self.skip_to_impl_end();
                    break;
                };
                let end = self.previous_span();
                if !self.expect_semicolon("after the associated type definition") {
                    self.skip_to_impl_end();
                    break;
                }
                associated_types.push(crate::ast::AssociatedTypeImplDecl {
                    name: associated_name.clone(),
                    ty,
                    span: associated_name.span.join(end),
                });
                continue;
            }
            if !self.check_keyword(Keyword::Fn) && !self.check_keyword(Keyword::Async) {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected `fn`, `type`, or `}` in impl block",
                );
                self.skip_to_impl_end();
                break;
            }
            if let Some(method) = self.parse_function_decl(true, false) {
                methods.push(method);
            } else {
                self.skip_to_impl_end();
                break;
            }
        }
        let end = self.previous_span();
        Some(ImplDecl {
            type_params,
            trait_ref,
            target,
            target_args,
            associated_types,
            methods,
            span: start.join(end),
        })
    }

    fn skip_to_impl_end(&mut self) {
        let mut depth = 1_usize;
        while !self.at_eof() {
            match self.current().kind {
                TokenKind::LBrace => {
                    depth += 1;
                    self.bump();
                }
                TokenKind::RBrace => {
                    depth -= 1;
                    self.bump();
                    if depth == 0 {
                        return;
                    }
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn parse_enum(&mut self) -> Option<EnumDecl> {
        let start = self.current().span;
        self.bump();
        let name = self.expect_name("an enum name after `enum`")?;
        let type_params = self.parse_type_params();
        if !self.expect_kind(&TokenKind::LBrace, "`{` after the enum name") {
            self.synchronize_to_block_or_item();
            return None;
        }
        let mut variants = Vec::new();
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed enum; expected `}`");
                break;
            }
            if self.eat_kind(&TokenKind::RBrace) {
                break;
            }
            let Some(variant_name) = self.expect_name("an enum variant name") else {
                self.skip_to_enum_end();
                break;
            };
            let variant_span = variant_name.span;
            let mut end = variant_span;
            let discriminant = if self.eat_kind(&TokenKind::Equal) {
                if let Some(expression) = self.parse_int_expr() {
                    end = expression.span();
                    Some(expression)
                } else {
                    self.skip_to_enum_end();
                    break;
                }
            } else {
                None
            };
            variants.push(EnumVariantDecl {
                name: variant_name,
                discriminant,
                span: variant_span.join(end),
            });
            if self.eat_kind(&TokenKind::Comma) {
                continue;
            }
            if self.eat_kind(&TokenKind::RBrace) {
                break;
            }
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `,` or `}` after the enum variant",
            );
            self.skip_to_enum_end();
            break;
        }
        let end = self.previous_span();
        Some(EnumDecl {
            type_params,
            name,
            variants,
            span: start.join(end),
        })
    }

    fn skip_to_enum_end(&mut self) {
        while !self.at_eof() {
            if self.eat_kind(&TokenKind::RBrace) {
                return;
            }
            self.bump();
        }
    }

    fn parse_struct(&mut self) -> Option<StructDecl> {
        let start = self.current().span;
        self.bump();
        let name = self.expect_name("a struct name after `struct`")?;
        let type_params = self.parse_type_params();
        if !self.expect_kind(&TokenKind::LBrace, "`{` after the struct name") {
            self.synchronize_to_block_or_item();
            return None;
        }
        let mut fields = Vec::new();
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed struct; expected `}`");
                break;
            }
            if self.eat_kind(&TokenKind::RBrace) {
                break;
            }
            let Some(field_name) = self.expect_name("a struct field name") else {
                self.skip_to_enum_end();
                break;
            };
            if !self.expect_kind(&TokenKind::Colon, "`:` after the struct field name") {
                self.skip_to_enum_end();
                break;
            }
            let Some(ty) = self.parse_type_ref("a struct field type after `:`") else {
                self.skip_to_enum_end();
                break;
            };
            let end = self.previous_span();
            let field_span = field_name.span.join(end);
            fields.push(StructFieldDecl {
                name: field_name,
                ty,
                span: field_span,
            });
            if self.eat_kind(&TokenKind::Comma) {
                continue;
            }
            if self.eat_kind(&TokenKind::RBrace) {
                break;
            }
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `,` or `}` after the struct field",
            );
            self.skip_to_enum_end();
            break;
        }
        let end = self.previous_span();
        Some(StructDecl {
            type_params,
            name,
            fields,
            span: start.join(end),
        })
    }

    fn parse_hook(&mut self) -> Option<HookDecl> {
        let start = self.current().span;
        self.bump();
        let before = if self.check_keyword(Keyword::Before) {
            self.bump();
            true
        } else {
            false
        };
        let event = self.parse_path("a hook event after `hook`")?;
        let mut bindings = Vec::new();
        let mut period = None;
        let mut block_filter = None;
        let mut dimension_filter = None;
        let mut stat_spec = None;
        if event.joined() == "stat" {
            let (spec, binding) = self.parse_stat_hook_arguments()?;
            bindings.push(binding);
            stat_spec = Some(spec);
        } else if self.eat_kind(&TokenKind::LParen) {
            let period_start = matches!(
                &self.current().kind,
                TokenKind::Identifier(name) if name == "period"
            ) && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::Equal,
                    ..
                })
            );
            if event.joined() == "tick" && period_start {
                self.bump();
                self.bump();
                let Some(expression) = self.parse_int_expr() else {
                    self.skip_to_closing_paren();
                    return None;
                };
                period = Some(expression);
                self.expect_kind(&TokenKind::RParen, "`)` after the tick period");
            } else {
                (block_filter, dimension_filter) = self.parse_hook_filters()?;
                bindings = self.parse_hook_bindings()?;
            }
        }
        self.parse_hook_return_type(before)?;
        let body = self.parse_block();
        let end = self.previous_span();
        Some(HookDecl {
            before,
            event,
            bindings,
            period,
            block_filter,
            dimension_filter,
            stat: stat_spec,
            body,
            span: start.join(end),
        })
    }

    fn parse_hook_filters(
        &mut self,
    ) -> Option<(Option<HookBlockFilter>, Option<HookDimensionFilter>)> {
        let mut block_filter = None;
        let mut from = None;
        let mut to = None;
        loop {
            let named_filter = matches!(
                &self.current().kind,
                TokenKind::Identifier(name) if name == "from" || name == "to"
            ) && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::Equal,
                    ..
                })
            );
            if named_filter {
                let name = match &self.current().kind {
                    TokenKind::Identifier(name) => name.clone(),
                    _ => return None,
                };
                let name_span = self.current().span;
                self.bump();
                self.bump();
                let (value, value_span) = if let TokenKind::Text(value) = &self.current().kind {
                    let value = value.clone();
                    let span = self.current().span;
                    self.bump();
                    (value, span)
                } else {
                    let span = self.current().span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "expected a dimension id string after a hook dimension filter",
                    );
                    self.skip_to_closing_paren();
                    return None;
                };
                let filter = HookTextFilter {
                    value,
                    span: value_span,
                };
                let target = if name == "from" { &mut from } else { &mut to };
                if target.replace(filter).is_some() {
                    self.error(
                        codes::SYNTAX,
                        name_span,
                        format!("duplicate hook dimension filter `{name}`"),
                    );
                    return None;
                }
            } else if let TokenKind::Text(block) = &self.current().kind {
                if block_filter.is_some() {
                    let span = self.current().span;
                    self.error(codes::SYNTAX, span, "duplicate hook block filter");
                    return None;
                }
                let block = block.clone();
                let span = self.current().span;
                self.bump();
                block_filter = Some(HookBlockFilter { block, span });
            } else {
                break;
            }
            if !self.eat_kind(&TokenKind::Comma) {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "expected `,` after the hook filter");
                self.skip_to_closing_paren();
                return None;
            }
            if self.check_kind(&TokenKind::RParen) {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a hook payload binding after the hook filters",
                );
                return None;
            }
        }
        let dimension_filter = if from.is_some() || to.is_some() {
            Some(HookDimensionFilter { from, to })
        } else {
            None
        };
        Some((block_filter, dimension_filter))
    }

    fn parse_hook_bindings(&mut self) -> Option<Vec<HookBinding>> {
        let mut bindings = Vec::new();
        if !self.check_kind(&TokenKind::RParen) {
            loop {
                let span = self.current().span;
                if let TokenKind::Identifier(name) = &self.current().kind {
                    let name = (name != "_").then(|| Name {
                        text: name.clone(),
                        span,
                    });
                    self.bump();
                    bindings.push(HookBinding { name, span });
                } else {
                    self.error(
                        codes::SYNTAX,
                        span,
                        "expected a hook payload binding or `_`",
                    );
                    self.skip_to_closing_paren();
                    return None;
                }
                if self.eat_kind(&TokenKind::Comma) {
                    if self.check_kind(&TokenKind::RParen) {
                        let span = self.current().span;
                        self.error(codes::SYNTAX, span, "expected a hook binding after `,`");
                        return None;
                    }
                    continue;
                }
                break;
            }
        }
        self.expect_kind(&TokenKind::RParen, "`)` after the hook bindings");
        Some(bindings)
    }

    fn parse_stat_hook_arguments(&mut self) -> Option<(StatHookSpec, HookBinding)> {
        if !self.expect_kind(&TokenKind::LParen, "`(` after hook stat") {
            return None;
        }
        let (id, id_span) = if let TokenKind::Text(text) = &self.current().kind {
            let id = text.clone();
            let span = self.current().span;
            self.bump();
            (id, span)
        } else {
            let span = self.current().span;
            self.error(codes::SYNTAX, span, "expected a statistic id string");
            self.skip_to_closing_paren();
            return None;
        };
        if !self.expect_kind(&TokenKind::Comma, "`,` after the statistic id") {
            self.skip_to_closing_paren();
            return None;
        }
        let reaches = matches!(
            &self.current().kind,
            TokenKind::Identifier(name) if name == "reaches"
        );
        if !reaches {
            let span = self.current().span;
            self.error(codes::SYNTAX, span, "expected `reaches = <threshold>`");
            self.skip_to_closing_paren();
            return None;
        }
        self.bump();
        if !self.expect_kind(&TokenKind::Equal, "`=` after `reaches`") {
            self.skip_to_closing_paren();
            return None;
        }
        let Some(threshold) = self.parse_int_expr() else {
            self.skip_to_closing_paren();
            return None;
        };
        if !self.expect_kind(&TokenKind::Comma, "`,` after the statistic threshold") {
            self.skip_to_closing_paren();
            return None;
        }
        let Some(rearm) = self.parse_stat_hook_rearm() else {
            self.skip_to_closing_paren();
            return None;
        };
        let binding_span = self.current().span;
        if let TokenKind::Identifier(name) = &self.current().kind {
            let name = (name != "_").then(|| Name {
                text: name.clone(),
                span: binding_span,
            });
            self.bump();
            let binding = HookBinding {
                name,
                span: binding_span,
            };
            if !self.expect_kind(&TokenKind::RParen, "`)` after hook stat arguments") {
                self.skip_to_closing_paren();
                return None;
            }
            Some((
                StatHookSpec {
                    id,
                    id_span,
                    threshold,
                    rearm,
                },
                binding,
            ))
        } else {
            self.error(
                codes::SYNTAX,
                binding_span,
                "expected a hook payload binding or `_`",
            );
            self.skip_to_closing_paren();
            None
        }
    }

    fn parse_stat_hook_rearm(&mut self) -> Option<bool> {
        let rearm_option = matches!(
            &self.current().kind,
            TokenKind::Identifier(name) if name == "rearm"
        ) && matches!(
            self.tokens.get(self.position + 1),
            Some(Token {
                kind: TokenKind::Equal,
                ..
            })
        );
        if !rearm_option {
            return Some(false);
        }
        self.bump();
        self.bump();
        let value_span = self.current().span;
        let rearm = if self.check_keyword(Keyword::True) {
            self.bump();
            true
        } else if self.check_keyword(Keyword::False) {
            self.bump();
            false
        } else {
            self.error(
                codes::SYNTAX,
                value_span,
                "expected `true` or `false` after `rearm =`",
            );
            return None;
        };
        if !self.expect_kind(&TokenKind::Comma, "`,` after the `rearm` option") {
            return None;
        }
        Some(rearm)
    }

    fn parse_hook_return_type(&mut self, before: bool) -> Option<()> {
        if before {
            self.expect_kind(
                &TokenKind::Arrow,
                "`-> Bool` after a `hook before` signature",
            );
            let Some(return_type) = self.expect_name("`Bool` after `->` in a before hook") else {
                self.synchronize_to_block_or_item();
                return None;
            };
            if return_type.text != "Bool" {
                self.error(
                    codes::SYNTAX,
                    return_type.span,
                    "a `hook before` declaration must return `Bool`",
                );
                return None;
            }
            Some(())
        } else if self.check_kind(&TokenKind::Arrow) {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "only `hook before` declarations return `Bool`",
            );
            None
        } else {
            Some(())
        }
    }

    fn parse_state_declaration(&mut self) -> Option<StateDecl> {
        let start = self.current().span;
        self.bump();
        let Some(name) = self.expect_name("a state name after `state`") else {
            self.skip_statement();
            return None;
        };
        if !self.expect_kind(&TokenKind::Equal, "`=` after the state name") {
            self.skip_statement();
            return None;
        }
        let Some(value) = self.parse_int_expr() else {
            self.skip_statement();
            return None;
        };
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the state declaration");
        Some(StateDecl {
            name,
            value,
            span: start.join(before_semicolon),
        })
    }

    fn parse_parameter_type(&mut self, role: &str) -> Option<(ParamType, Span)> {
        if self.check_keyword(Keyword::Const) {
            let start = self.current().span;
            self.bump();
            let name = self.expect_name("`Int` after `const`")?;
            if name.text != "Int" {
                self.error(
                    codes::SYNTAX,
                    name.span,
                    format!(
                        "unknown compile-time parameter type `{}`; expected `const Int`",
                        name.text
                    ),
                );
                return None;
            }
            return Some((ParamType::ConstInt, start.join(name.span)));
        }
        let start = self.current().span;
        let ty = self.parse_type_ref(role)?;
        let span = start.join(self.previous_span());
        let parameter = match ty {
            TypeRef::Named(path)
                if path.segments.len() == 1 && path.segments[0].text == "Selector" =>
            {
                ParamType::Selector
            }
            TypeRef::Named(path) if path.segments.len() == 1 && path.segments[0].text == "Text" => {
                ParamType::Text
            }
            other => ParamType::Value(other),
        };
        Some((parameter, span))
    }

    fn parse_return_type(&mut self, role: &str) -> Option<(ValueType, Span)> {
        if matches!(&self.current().kind, TokenKind::Identifier(name) if name == "Void") {
            let name = self.expect_name(role)?;
            return Some((ValueType::Void, name.span));
        }
        let start = self.current().span;
        let ty = self.parse_type_ref(role)?;
        let span = start.join(self.previous_span());
        Some((ValueType::Value(ty), span))
    }

    #[allow(clippy::too_many_lines)]
    fn parse_block(&mut self) -> Block {
        let start = self.current().span;
        if !self.eat_kind(&TokenKind::LBrace) {
            let span = self.current().span;
            self.error(codes::SYNTAX, span, "expected `{` to start a block");
            return Block {
                statements: Vec::new(),
                span: Span::point(span.start),
            };
        }
        let mut statements = Vec::new();
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed block; expected `}`");
                break;
            }
            if self.eat_kind(&TokenKind::RBrace) {
                let end = self.previous_span();
                return Block {
                    statements,
                    span: start.join(end),
                };
            }
            if self.eat_kind(&TokenKind::Semicolon) {
                continue;
            }
            let statement_start = self.position;
            if self.check_keyword(Keyword::Const) {
                if let Some(declaration) = self.parse_const_declaration() {
                    statements.push(Stmt::Const(declaration));
                }
            } else if self.check_keyword(Keyword::Await) {
                if let Some(statement) = self.parse_await() {
                    statements.push(Stmt::Await(statement));
                }
            } else if self.check_keyword(Keyword::Spawn) {
                if let Some(statement) = self.parse_spawn_statement() {
                    statements.push(Stmt::Spawn(statement));
                }
            } else if self.check_keyword(Keyword::Let) {
                if let Some(statement) = self.parse_let() {
                    statements.push(statement);
                }
            } else if self.check_keyword(Keyword::If) {
                if let Some(statement) = self.parse_if() {
                    statements.push(Stmt::If(statement));
                }
            } else if self.check_keyword(Keyword::While) {
                if let Some(statement) = self.parse_while() {
                    statements.push(Stmt::While(statement));
                }
            } else if self.check_keyword(Keyword::Return) {
                if let Some(statement) = self.parse_return() {
                    statements.push(Stmt::Return(statement));
                }
            } else if self.check_keyword(Keyword::Execute) {
                if let Some(statement) = self.parse_execute() {
                    statements.push(Stmt::Execute(Box::new(statement)));
                }
            } else if self.check_keyword(Keyword::State) {
                if let Some(declaration) = self.parse_state_declaration() {
                    statements.push(Stmt::State(declaration));
                }
            } else if matches!(self.current().kind, TokenKind::RawBlock(_)) {
                if let Some(statement) = self.parse_raw_block() {
                    statements.push(Stmt::Raw(statement));
                }
            } else if matches!(self.current().kind, TokenKind::ProcBlock(_)) {
                if let Some(statement) = self.parse_proc_statement() {
                    statements.push(Stmt::Proc(statement));
                }
            } else if self.check_keyword(Keyword::Raw) {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "`raw` starts a raw block; write it as `raw { ... };`",
                );
                self.skip_statement();
            } else if self.check_keyword(Keyword::Proc) {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "`proc` starts a proc block; write it as `proc { ... };`",
                );
                self.skip_statement();
            } else if self.is_assignment_start() {
                if let Some(statement) = self.parse_assignment() {
                    statements.push(Stmt::Assign(statement));
                }
            } else if self.check_unsupported_statement() {
                let span = self.current().span;
                self.error(
                    codes::UNSUPPORTED,
                    span,
                    "this construct is not supported in v0.1",
                );
                self.skip_statement();
            } else if let Some(statement) = self.parse_call_statement() {
                statements.push(Stmt::Call(statement));
            }
            if self.position == statement_start {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "could not parse statement");
                self.skip_statement();
                if self.position == statement_start {
                    self.bump();
                }
            }
        }
        let end = self.current().span;
        Block {
            statements,
            span: start.join(end),
        }
    }

    fn parse_raw_block(&mut self) -> Option<RawBlock> {
        let Token { kind, span } = self.current().clone();
        let TokenKind::RawBlock(items) = kind else {
            return None;
        };
        self.bump();
        let mut parsed_items = Vec::new();
        let mut failed = false;
        for item in items {
            match item {
                RawBlockItemToken::Command(command) => {
                    let mut parts = Vec::new();
                    let mut command_ok = true;
                    for part in command.parts {
                        match part {
                            RawCommandPartToken::Text { value, span } => {
                                parts.push(RawCommandPart::Text { value, span });
                            }
                            RawCommandPartToken::Interpolation {
                                source,
                                span,
                                expression_span,
                            } => {
                                if let Some(argument) =
                                    self.parse_raw_interpolation(&source, expression_span)
                                {
                                    parts.push(RawCommandPart::Interpolation {
                                        argument: Box::new(argument),
                                        span,
                                    });
                                } else {
                                    command_ok = false;
                                }
                            }
                        }
                    }
                    if command_ok {
                        parsed_items.push(RawBlockItem::Command(RawCommand {
                            parts,
                            span: command.span,
                        }));
                    } else {
                        failed = true;
                    }
                }
                RawBlockItemToken::Proc { text, span } => {
                    parsed_items.push(RawBlockItem::Proc(ProcStmt { text, span }));
                }
            }
        }
        self.expect_semicolon("after the raw block");
        if failed {
            return None;
        }
        Some(RawBlock {
            items: parsed_items,
            span,
        })
    }

    fn parse_proc_statement(&mut self) -> Option<ProcStmt> {
        let Token { kind, span } = self.current().clone();
        let TokenKind::ProcBlock(text) = kind else {
            return None;
        };
        self.bump();
        self.expect_semicolon("after the proc block");
        Some(ProcStmt { text, span })
    }

    fn parse_raw_interpolation(&mut self, source: &str, expression_span: Span) -> Option<CallArg> {
        let lexed = lex_expression_fragment(source, expression_span.start);
        let mut parser = Parser::new(&lexed.tokens, false);
        let argument = parser.parse_call_argument();
        let at_eof = parser.at_eof();
        if argument.is_some() && !at_eof {
            let span = parser.current().span;
            parser.error(
                codes::SYNTAX,
                span,
                "unexpected token in raw interpolation expression",
            );
        }
        let nested_ok = lexed.diagnostics.is_empty()
            && parser.diagnostics.is_empty()
            && argument.is_some()
            && at_eof;
        self.diagnostics.extend(lexed.diagnostics);
        self.diagnostics.extend(parser.diagnostics);
        if nested_ok { argument } else { None }
    }

    fn check_unsupported_statement(&self) -> bool {
        matches!(self.current().kind, TokenKind::Keyword(Keyword::Else))
            || self.check_kind(&TokenKind::LBrace)
    }

    fn is_assignment_start(&self) -> bool {
        if !matches!(
            self.current().kind,
            TokenKind::Identifier(_) | TokenKind::Keyword(Keyword::SelfValue)
        ) {
            return false;
        }
        let mut index = self.position + 1;
        loop {
            match self.tokens.get(index).map(|token| &token.kind) {
                Some(TokenKind::Dot) => {
                    if matches!(
                        self.tokens.get(index + 1).map(|token| &token.kind),
                        Some(TokenKind::Identifier(_))
                    ) {
                        index += 2;
                    } else {
                        break;
                    }
                }
                Some(TokenKind::LBracket) => {
                    let mut depth = 1_usize;
                    index += 1;
                    while depth > 0 {
                        match self.tokens.get(index).map(|token| &token.kind) {
                            Some(TokenKind::LBracket) => {
                                depth += 1;
                                index += 1;
                            }
                            Some(TokenKind::RBracket) => {
                                depth -= 1;
                                index += 1;
                            }
                            Some(TokenKind::Eof) | None => return false,
                            Some(_) => index += 1,
                        }
                    }
                }
                _ => break,
            }
        }
        matches!(
            self.tokens.get(index),
            Some(Token {
                kind: TokenKind::Equal,
                ..
            })
        )
    }

    fn parse_let(&mut self) -> Option<Stmt> {
        let start = self.current().span;
        self.bump();
        let name = self.expect_name("a variable name after `let`")?;
        let ty = if self.eat_kind(&TokenKind::Colon) {
            Some(self.parse_type_ref("a type after `:`")?)
        } else {
            None
        };
        if !self.expect_kind(&TokenKind::Equal, "`=` after the variable name") {
            self.skip_to_statement_end();
            return None;
        }
        if ty.is_none() && self.is_text_literal_start() {
            let Some(value) = self.parse_text_expr() else {
                self.skip_to_statement_end();
                return None;
            };
            let before_semicolon = self.previous_span();
            self.expect_semicolon("after the let declaration");
            return Some(Stmt::LetText(LetTextStmt {
                name,
                value,
                span: start.join(before_semicolon),
            }));
        }
        let Some(value) = self.parse_value_expr() else {
            self.skip_to_statement_end();
            return None;
        };
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the let declaration");
        Some(Stmt::Let(LetStmt {
            name,
            ty,
            value,
            span: start.join(before_semicolon),
        }))
    }

    fn parse_assignment(&mut self) -> Option<AssignStmt> {
        let start = self.current().span;
        let target = self.parse_value_path("a variable name")?;
        let mut segments = target.segments.into_iter();
        let name = segments.next()?;
        let fields: Vec<Name> = segments.collect();
        let index = if self.check_kind(&TokenKind::LBracket) {
            self.bump();
            let Some(index) = self.parse_int_expr() else {
                self.skip_to_statement_end();
                return None;
            };
            if !self.expect_kind(&TokenKind::RBracket, "`]` after the array index") {
                self.skip_to_statement_end();
                return None;
            }
            if self.check_kind(&TokenKind::LBracket) {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "nested indexed assignments are not supported yet",
                );
                self.skip_to_statement_end();
                return None;
            }
            if self.check_kind(&TokenKind::Dot) {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "field assignment through an array element is not supported yet",
                );
                self.skip_to_statement_end();
                return None;
            }
            Some(index)
        } else {
            None
        };
        if !self.expect_kind(&TokenKind::Equal, "`=` after the variable name") {
            self.skip_to_statement_end();
            return None;
        }
        let Some(value) = self.parse_value_expr() else {
            self.skip_to_statement_end();
            return None;
        };
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the assignment");
        Some(AssignStmt {
            name,
            fields,
            index,
            value,
            span: start.join(before_semicolon),
        })
    }

    fn parse_type_params(&mut self) -> Vec<TypeParamDecl> {
        let mut params = Vec::new();
        if !self.eat_kind(&TokenKind::Lt) {
            return params;
        }
        while let Some(name) = self.expect_name("a type parameter name") {
            let start = name.span;
            let mut bounds = Vec::new();
            if self.eat_kind(&TokenKind::Colon) {
                while let Some(bound) = self.parse_type_ref("a trait bound after `:`") {
                    bounds.push(bound);
                    if !self.eat_kind(&TokenKind::Plus) {
                        break;
                    }
                }
            }
            let end = self.previous_span();
            params.push(TypeParamDecl {
                name,
                bounds,
                span: start.join(end),
            });
            if !self.eat_kind(&TokenKind::Comma) || self.check_kind(&TokenKind::Gt) {
                break;
            }
        }
        self.expect_kind(&TokenKind::Gt, "`>` after the type parameter list");
        params
    }

    fn parse_type_arguments(&mut self) -> Option<Vec<TypeRef>> {
        if !self.expect_kind(&TokenKind::Lt, "`<` before type arguments") {
            return None;
        }
        if self.check_kind(&TokenKind::Gt) {
            let span = self.current().span;
            self.error(codes::SYNTAX, span, "expected at least one type argument");
            self.bump();
            return None;
        }
        let mut arguments = Vec::new();
        loop {
            arguments.push(self.parse_type_ref("a type argument")?);
            if self.eat_kind(&TokenKind::Comma) {
                if self.check_kind(&TokenKind::Gt) {
                    break;
                }
                continue;
            }
            if self.eat_kind(&TokenKind::Gt) {
                break;
            }
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `,` or `>` after the type argument",
            );
            return None;
        }
        Some(arguments)
    }

    fn parse_turbofish(&mut self) -> Option<Vec<TypeRef>> {
        let has_turbofish = self.check_kind(&TokenKind::DoubleColon)
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::Lt,
                    ..
                })
            );
        if !has_turbofish {
            return Some(Vec::new());
        }
        self.bump();
        self.parse_type_arguments()
    }

    #[allow(clippy::too_many_lines)]
    fn parse_type_ref(&mut self, role: &str) -> Option<TypeRef> {
        if self.check_kind(&TokenKind::Lt) {
            let start = self.current().span;
            self.bump();
            let base = self.parse_type_ref("a type before `as`")?;
            if !self.eat_kind(&TokenKind::Keyword(Keyword::As)) {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected `as` in qualified type projection",
                );
                return None;
            }
            let trait_ref = self.parse_type_ref("a trait after `as`")?;
            if !self.expect_kind(&TokenKind::Gt, "`>` after the qualified type projection") {
                return None;
            }
            if !self.expect_kind(
                &TokenKind::DoubleColon,
                "`::` after the qualified type projection",
            ) {
                return None;
            }
            let name = self.expect_name("an associated type name after `::`")?;
            let span = start.join(name.span);
            return Some(TypeRef::Associated {
                base: Box::new(base),
                trait_ref: Some(Box::new(trait_ref)),
                name,
                span,
            });
        }
        let path = self.parse_path(role)?;
        let base = if self.check_kind(&TokenKind::Lt) {
            let args = self.parse_type_arguments()?;
            if path.segments.len() == 1 && path.segments[0].text == "Array" {
                if args.len() != 1 {
                    let span = path.span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "`Array<T>` expects exactly one element type argument",
                    );
                    return None;
                }
                let mut args = args;
                let inner = args.pop()?;
                TypeRef::Array(Box::new(inner))
            } else {
                TypeRef::Generic { path, args }
            }
        } else if path.segments.len() == 1 {
            match path.segments[0].text.as_str() {
                "Int" => TypeRef::Int,
                "Bool" => TypeRef::Bool,
                _ => TypeRef::Named(path),
            }
        } else {
            TypeRef::Named(path)
        };
        if self.eat_kind(&TokenKind::DoubleColon) {
            let name = self.expect_name("an associated type name after `::`")?;
            let span = self.previous_span();
            let span = match &base {
                TypeRef::Named(path) | TypeRef::Generic { path, .. } => path.span.join(name.span),
                TypeRef::Associated { span, .. } => span.join(name.span),
                TypeRef::Int | TypeRef::Bool | TypeRef::Array(_) => span,
            };
            return Some(TypeRef::Associated {
                base: Box::new(base),
                trait_ref: None,
                name,
                span,
            });
        }
        Some(base)
    }

    fn parse_value_expr(&mut self) -> Option<ValueExpr> {
        let condition = self.parse_bool_expr()?;
        if let Condition::Value {
            expression,
            span: _,
        } = condition
        {
            Some(ValueExpr::Int(expression))
        } else {
            Some(ValueExpr::Bool(condition))
        }
    }

    fn parse_if(&mut self) -> Option<IfStmt> {
        let start = self.current().span;
        self.bump();
        let Some(condition) = self.parse_condition() else {
            self.skip_statement();
            return None;
        };
        let then_branch = self.parse_block();
        let mut else_branch = None;
        if self.check_keyword(Keyword::Else) {
            self.bump();
            if self.check_keyword(Keyword::If) {
                if let Some(inner) = self.parse_if() {
                    else_branch = Some(Block {
                        span: inner.span,
                        statements: vec![Stmt::If(inner)],
                    });
                }
            } else {
                else_branch = Some(self.parse_block());
            }
        }
        let end = else_branch
            .as_ref()
            .map_or(then_branch.span, |branch| branch.span);
        Some(IfStmt {
            condition,
            then_branch,
            else_branch,
            span: start.join(end),
        })
    }

    fn parse_while(&mut self) -> Option<WhileStmt> {
        let start = self.current().span;
        self.bump();
        let Some(condition) = self.parse_condition() else {
            self.skip_statement();
            return None;
        };
        let body = self.parse_block();
        let span = start.join(body.span);
        Some(WhileStmt {
            condition,
            body,
            span,
        })
    }

    fn parse_return(&mut self) -> Option<ReturnStmt> {
        let start = self.current().span;
        self.bump();
        if self.eat_kind(&TokenKind::Semicolon) {
            return Some(ReturnStmt {
                value: None,
                span: start.join(self.previous_span()),
            });
        }
        let Some(value) = self.parse_value_expr() else {
            self.skip_to_statement_end();
            return None;
        };
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the return value");
        Some(ReturnStmt {
            value: Some(value),
            span: start.join(before_semicolon),
        })
    }

    #[allow(clippy::too_many_lines)]
    fn parse_execute(&mut self) -> Option<ExecuteStmt> {
        let start = self.current().span;
        self.bump();
        let mut clauses = Vec::new();
        let mut selector_seen = false;
        let mut position_seen = false;
        let mut at_seen = false;
        let mut dimension_seen = false;
        let mut nearest_seen = false;
        let mut each_seen = false;
        let mut target_seen = false;
        while !self.check_kind(&TokenKind::LBrace) {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "expected `{` after execute clauses");
                return None;
            }
            if self.check_keyword(Keyword::As) {
                self.bump();
                if selector_seen {
                    let span = self.current().span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "duplicate `as` clause in execute block",
                    );
                    self.skip_statement();
                    return None;
                }
                if nearest_seen {
                    let span = self.current().span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "`as` cannot be combined with `at nearest_block` in one execute block",
                    );
                    self.skip_statement();
                    return None;
                }
                let Some(operand) = self.parse_selector_operand() else {
                    self.skip_statement();
                    return None;
                };
                clauses.push(ExecuteClause::As(operand));
                selector_seen = true;
            } else if self.check_keyword(Keyword::Positioned) {
                let clause_start = self.current().span;
                self.bump();
                if position_seen {
                    let span = self.current().span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "duplicate `positioned` clause in execute block",
                    );
                    self.skip_statement();
                    return None;
                }
                if at_seen || nearest_seen || target_seen {
                    let span = self.current().span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "`at` and `positioned` cannot be combined in one execute block",
                    );
                    self.skip_statement();
                    return None;
                }
                let mut coordinates = Vec::with_capacity(3);
                for _ in 0..3 {
                    let Some(coordinate) = self.parse_coordinate() else {
                        self.skip_statement();
                        return None;
                    };
                    coordinates.push(coordinate);
                }
                let span = clause_start.join(self.previous_span());
                clauses.push(ExecuteClause::Positioned {
                    coordinates: Box::new([
                        coordinates.remove(0),
                        coordinates.remove(0),
                        coordinates.remove(0),
                    ]),
                    span,
                });
                position_seen = true;
            } else if self.check_keyword(Keyword::At) {
                let search = if self.is_nearest_block_call_start() {
                    Some("nearest_block")
                } else if self.is_each_block_call_start() {
                    Some("each_block")
                } else if self.is_target_block_call_start() {
                    Some("target_block")
                } else {
                    None
                };
                if let Some(name) = search {
                    if at_seen || nearest_seen || each_seen || target_seen {
                        let span = self.current().span;
                        self.error(
                            codes::SYNTAX,
                            span,
                            "duplicate `at` clause in execute block",
                        );
                        self.skip_statement();
                        return None;
                    }
                    if position_seen {
                        let span = self.current().span;
                        self.error(
                            codes::SYNTAX,
                            span,
                            "`at` and `positioned` cannot be combined in one execute block",
                        );
                        self.skip_statement();
                        return None;
                    }
                    if selector_seen {
                        let span = self.current().span;
                        self.error(
                            codes::SYNTAX,
                            span,
                            format!("`as` and `at {name}` cannot be combined in one execute block"),
                        );
                        self.skip_statement();
                        return None;
                    }
                    if dimension_seen {
                        let span = self.current().span;
                        self.error(
                            codes::SYNTAX,
                            span,
                            format!("`in` and `at {name}` cannot be combined in one execute block"),
                        );
                        self.skip_statement();
                        return None;
                    }
                    if name == "target_block" {
                        let Some(target) = self.parse_at_target_block_clause() else {
                            self.skip_statement();
                            return None;
                        };
                        clauses.push(ExecuteClause::AtTargetBlock(target));
                        target_seen = true;
                    } else {
                        let Some(target) = self.parse_at_block_search_clause(name) else {
                            self.skip_statement();
                            return None;
                        };
                        if name == "nearest_block" {
                            clauses.push(ExecuteClause::AtNearestBlock(target));
                            nearest_seen = true;
                        } else {
                            clauses.push(ExecuteClause::AtEachBlock(target));
                            each_seen = true;
                        }
                    }
                } else if nearest_seen || each_seen || target_seen {
                    let span = self.current().span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "duplicate `at` clause in execute block",
                    );
                    self.skip_statement();
                    return None;
                } else {
                    let _ = self.bump();
                    if at_seen {
                        let span = self.current().span;
                        self.error(
                            codes::SYNTAX,
                            span,
                            "duplicate `at` clause in execute block",
                        );
                        self.skip_statement();
                        return None;
                    }
                    if position_seen {
                        let span = self.current().span;
                        self.error(
                            codes::SYNTAX,
                            span,
                            "`at` and `positioned` cannot be combined in one execute block",
                        );
                        self.skip_statement();
                        return None;
                    }
                    let Some(operand) = self.parse_selector_operand() else {
                        self.skip_statement();
                        return None;
                    };
                    clauses.push(ExecuteClause::At(operand));
                    at_seen = true;
                }
            } else if self.check_keyword(Keyword::In) {
                self.bump();
                if dimension_seen {
                    let span = self.current().span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "duplicate `in` clause in execute block",
                    );
                    self.skip_statement();
                    return None;
                }
                let Some(operand) = self.parse_text_operand() else {
                    self.skip_statement();
                    return None;
                };
                clauses.push(ExecuteClause::In(operand));
                dimension_seen = true;
            } else {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected `as`, `positioned`, `at`, `in`, or `{` after `execute`",
                );
                self.skip_statement();
                return None;
            }
        }
        let body = self.parse_block();
        let end = self.previous_span();
        self.expect_semicolon("after the execute block");
        Some(ExecuteStmt {
            clauses,
            body,
            span: start.join(end),
        })
    }

    fn is_nearest_block_call_start(&self) -> bool {
        self.is_at_block_search_call_start("nearest_block")
    }

    fn is_each_block_call_start(&self) -> bool {
        self.is_at_block_search_call_start("each_block")
    }

    fn is_target_block_call_start(&self) -> bool {
        self.is_at_block_search_call_start("target_block")
    }

    fn is_at_block_search_call_start(&self, name: &str) -> bool {
        matches!(&self.current().kind, TokenKind::Keyword(Keyword::At))
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::Identifier(identifier),
                    ..
                }) if identifier == name
            )
            && matches!(
                self.tokens.get(self.position + 2),
                Some(Token {
                    kind: TokenKind::LParen,
                    ..
                })
            )
    }

    fn parse_at_block_search_clause(&mut self, name: &str) -> Option<BlockSearchTarget> {
        let start = self.current().span;
        self.bump();
        self.bump();
        if !self.expect_kind(&TokenKind::LParen, &format!("`(` after `{name}`")) {
            return None;
        }
        let block = self.parse_text_operand()?;
        if !self.expect_kind(&TokenKind::Comma, &format!("`,` after the {name} block id")) {
            return None;
        }
        let radius = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::RParen,
            &format!("`)` after the {name} block radius"),
        ) {
            return None;
        }
        let span = start.join(self.previous_span());
        Some(BlockSearchTarget {
            block,
            radius,
            span,
        })
    }

    fn parse_at_target_block_clause(&mut self) -> Option<TargetBlockTarget> {
        let start = self.current().span;
        self.bump();
        self.bump();
        if !self.expect_kind(&TokenKind::LParen, "`(` after `target_block`") {
            return None;
        }
        let block = self.parse_text_operand()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after the target_block block id") {
            return None;
        }
        let span = start.join(self.previous_span());
        Some(TargetBlockTarget { block, span })
    }

    fn parse_selector_operand(&mut self) -> Option<SelectorOperand> {
        if !self.check_kind(&TokenKind::LBracket) {
            return self.parse_selector_value().map(SelectorOperand::Single);
        }
        let start = self.current().span;
        self.bump();
        let mut elements = Vec::new();
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed selector list; expected `]`");
                return None;
            }
            if self.eat_kind(&TokenKind::RBracket) {
                break;
            }
            elements.push(self.parse_selector_value()?);
            if self.eat_kind(&TokenKind::Comma) {
                if self.eat_kind(&TokenKind::RBracket) {
                    break;
                }
                continue;
            }
            if self.eat_kind(&TokenKind::RBracket) {
                break;
            }
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `,` or `]` after the selector list element",
            );
            return None;
        }
        let span = start.join(self.previous_span());
        Some(SelectorOperand::List { elements, span })
    }

    fn parse_text_operand(&mut self) -> Option<TextOperand> {
        if !self.check_kind(&TokenKind::LBracket) {
            let (value, span) = self.parse_text_literal()?;
            return Some(TextOperand::Single { value, span });
        }
        let start = self.current().span;
        self.bump();
        let mut elements = Vec::new();
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed text list; expected `]`");
                return None;
            }
            if self.eat_kind(&TokenKind::RBracket) {
                break;
            }
            elements.push(self.parse_text_expr()?);
            if self.eat_kind(&TokenKind::Comma) {
                if self.eat_kind(&TokenKind::RBracket) {
                    break;
                }
                continue;
            }
            if self.eat_kind(&TokenKind::RBracket) {
                break;
            }
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `,` or `]` after the text list element",
            );
            return None;
        }
        let span = start.join(self.previous_span());
        Some(TextOperand::List { elements, span })
    }

    fn parse_selector_value(&mut self) -> Option<SelectorValue> {
        if self.is_select_call_start() {
            return self
                .parse_select_call()
                .map(|select| SelectorValue::Select(Box::new(select)));
        }
        match &self.current().kind {
            TokenKind::Selector(selector) => {
                let value = selector.clone();
                let span = self.current().span;
                self.bump();
                Some(SelectorValue::Literal { value, span })
            }
            TokenKind::Keyword(Keyword::SelfValue) => {
                let span = self.current().span;
                self.bump();
                Some(SelectorValue::Literal {
                    value: "@s".to_owned(),
                    span,
                })
            }
            TokenKind::Identifier(name) => {
                let has_dot = matches!(
                    self.tokens.get(self.position + 1),
                    Some(Token {
                        kind: TokenKind::Dot,
                        ..
                    })
                );
                if has_dot {
                    let path = self.parse_path("a selector constant")?;
                    return Some(SelectorValue::Qualified(path));
                }
                let name = Name {
                    text: name.clone(),
                    span: self.current().span,
                };
                self.bump();
                Some(SelectorValue::Binding(name))
            }
            _ => {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "expected a selector or `self`");
                None
            }
        }
    }

    fn is_select_call_start(&self) -> bool {
        matches!(&self.current().kind, TokenKind::Identifier(name) if name == "select")
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::LParen,
                    ..
                })
            )
    }

    fn parse_select_call(&mut self) -> Option<SelectExpr> {
        let start = self.current().span;
        self.bump();
        if !self.expect_kind(&TokenKind::LParen, "`(` after `select`") {
            self.skip_to_closing_paren();
            return None;
        }
        let base = match &self.current().kind {
            TokenKind::Selector(selector) => {
                let value = selector.clone();
                self.bump();
                value
            }
            TokenKind::Keyword(Keyword::SelfValue) => {
                self.bump();
                "@s".to_owned()
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "`select` expects a bare selector as its first argument",
                );
                self.skip_to_closing_paren();
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::Comma, "`,` after the select base selector") {
            self.skip_to_closing_paren();
            return None;
        }
        let Some(binder) = self.expect_name("a predicate parameter") else {
            self.skip_to_closing_paren();
            return None;
        };
        if !self.expect_kind(&TokenKind::FatArrow, "`=>` after the predicate parameter") {
            self.skip_to_closing_paren();
            return None;
        }
        let Some(predicate) = self.parse_predicate(&binder) else {
            self.skip_to_closing_paren();
            return None;
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the select predicate") {
            self.skip_to_closing_paren();
            return None;
        }
        let span = start.join(self.previous_span());
        Some(SelectExpr {
            base,
            binder,
            predicate,
            span,
        })
    }

    fn parse_predicate(&mut self, binder: &Name) -> Option<PredicateExpr> {
        let mut left = self.parse_predicate_atom(binder)?;
        loop {
            if self.eat_kind(&TokenKind::AmpAmp) {
                let right = self.parse_predicate_atom(binder)?;
                let span = predicate_span(&left).join(predicate_span(&right));
                left = PredicateExpr::And {
                    left: Box::new(left),
                    right: Box::new(right),
                    span,
                };
            } else if self.eat_kind(&TokenKind::OrOr) {
                let span = self.previous_span();
                self.error(
                    codes::SELECT_UNSUPPORTED,
                    span,
                    "`||` cannot be represented as one positive selector",
                );
                return None;
            } else {
                break;
            }
        }
        Some(left)
    }

    #[allow(clippy::too_many_lines)]
    fn parse_predicate_atom(&mut self, binder: &Name) -> Option<PredicateExpr> {
        let start = self.current().span;
        let object = self.expect_name("the predicate parameter")?;
        if object.text != binder.text {
            self.error(
                codes::SELECT_UNSUPPORTED,
                object.span,
                format!(
                    "predicate references `{}` instead of `{}`",
                    object.text, binder.text
                ),
            );
            return None;
        }
        if !self.expect_kind(&TokenKind::Dot, "`.` after the predicate parameter") {
            return None;
        }
        let field = self.expect_name("a predicate field")?;
        match field.text.as_str() {
            "entity_score" => {
                if !self.expect_kind(&TokenKind::Dot, "`.` after `entity_score`") {
                    return None;
                }
                let key = self.expect_name("an entity state key after `entity_score.`")?;
                let op = match self.current().kind {
                    TokenKind::Lt => CompareOp::Lt,
                    TokenKind::Le => CompareOp::Le,
                    TokenKind::Gt => CompareOp::Gt,
                    TokenKind::Ge => CompareOp::Ge,
                    TokenKind::EqEq => CompareOp::Eq,
                    TokenKind::NotEq => CompareOp::Ne,
                    _ => {
                        let span = self.current().span;
                        self.error(codes::SYNTAX, span, "expected a score comparison operator");
                        return None;
                    }
                };
                self.bump();
                let value = self.parse_int_expr()?;
                let span = start.join(value.span());
                Some(PredicateExpr::EntityScore {
                    key: key.text,
                    key_span: key.span,
                    op,
                    value,
                    span,
                })
            }
            "nbt" => {
                if !self.expect_kind(&TokenKind::EqEq, "`==` after `nbt`") {
                    return None;
                }
                let (value, value_span) = self.parse_text_literal()?;
                Some(PredicateExpr::NbtEq {
                    value,
                    span: start.join(value_span),
                })
            }
            "type" | "tag" | "gamemode" => {
                let negated = match self.current().kind {
                    TokenKind::EqEq => {
                        self.bump();
                        false
                    }
                    TokenKind::NotEq => {
                        self.bump();
                        true
                    }
                    _ => {
                        self.error(
                            codes::SYNTAX,
                            self.current().span,
                            "expected `==` or `!=` in the selector predicate",
                        );
                        return None;
                    }
                };
                let (value, value_span) = self.parse_text_literal()?;
                let span = start.join(value_span);
                match (field.text.as_str(), negated) {
                    ("type", false) => Some(PredicateExpr::TypeEq { value, span }),
                    ("type", true) => Some(PredicateExpr::TypeNe { value, span }),
                    ("tag", false) => Some(PredicateExpr::TagEq { value, span }),
                    ("tag", true) => Some(PredicateExpr::TagNe { value, span }),
                    ("gamemode", false) => Some(PredicateExpr::GamemodeEq { value, span }),
                    ("gamemode", true) => Some(PredicateExpr::GamemodeNe { value, span }),
                    _ => None,
                }
            }
            "scores" => {
                if !self.expect_kind(&TokenKind::Dot, "`.` after `scores`") {
                    return None;
                }
                let objective = self.parse_path("an objective name after `scores.`")?;
                let op = match self.current().kind {
                    TokenKind::Lt => CompareOp::Lt,
                    TokenKind::Le => CompareOp::Le,
                    TokenKind::Gt => CompareOp::Gt,
                    TokenKind::Ge => CompareOp::Ge,
                    TokenKind::EqEq => CompareOp::Eq,
                    TokenKind::NotEq => CompareOp::Ne,
                    _ => {
                        let span = self.current().span;
                        self.error(codes::SYNTAX, span, "expected a score comparison operator");
                        return None;
                    }
                };
                self.bump();
                let value = self.parse_int_expr()?;
                let span = start.join(value.span());
                Some(PredicateExpr::Score {
                    objective: objective.joined(),
                    objective_span: objective.span,
                    op,
                    value,
                    span,
                })
            }
            "distance" => {
                let op = match self.current().kind {
                    TokenKind::Le => CompareOp::Le,
                    TokenKind::Ge => CompareOp::Ge,
                    _ => {
                        let span = self.current().span;
                        self.error(
                            codes::SELECT_UNSUPPORTED,
                            span,
                            "`distance` currently supports only `<=` and `>=` comparisons",
                        );
                        return None;
                    }
                };
                self.bump();
                let value = self.parse_int_expr()?;
                let span = start.join(value.span());
                Some(PredicateExpr::Distance { op, value, span })
            }
            other => {
                self.error(
                    codes::SELECT_UNSUPPORTED,
                    field.span,
                    format!("predicate field `{other}` is not in the supported whitelist"),
                );
                None
            }
        }
    }

    fn is_text_literal_start(&self) -> bool {
        matches!(self.current().kind, TokenKind::Text(_) | TokenKind::Json(_))
    }

    fn parse_text_literal(&mut self) -> Option<(String, Span)> {
        if let TokenKind::Text(text) = &self.current().kind {
            let value = text.clone();
            let span = self.current().span;
            self.bump();
            Some((value, span))
        } else {
            let span = self.current().span;
            self.error(codes::SYNTAX, span, "expected a string literal");
            None
        }
    }

    fn parse_coordinate(&mut self) -> Option<IntExpr> {
        if self.check_kind(&TokenKind::LBracket) {
            return self.parse_array_literal();
        }
        let start = self.current().span;
        let negative = self.eat_kind(&TokenKind::Minus);
        let token = self.current().clone();
        let operand = match token.kind {
            TokenKind::Integer(value) => {
                self.bump();
                IntExpr::Literal {
                    value: self.integer_literal(value, token.span),
                    span: token.span,
                }
            }
            TokenKind::Identifier(_) => {
                IntExpr::Constant(self.parse_path("a coordinate constant")?)
            }
            _ => {
                self.error(
                    codes::SYNTAX,
                    token.span,
                    "expected an integer literal or constant coordinate",
                );
                return None;
            }
        };
        if negative {
            let span = start.join(operand.span());
            Some(IntExpr::Neg {
                operand: Box::new(operand),
                span,
            })
        } else {
            Some(operand)
        }
    }

    fn parse_condition(&mut self) -> Option<Condition> {
        let condition = self.parse_bool_expr()?;
        Some(condition)
    }

    fn parse_bool_expr(&mut self) -> Option<Condition> {
        let mut left = self.parse_bool_and()?;
        while self.eat_kind(&TokenKind::OrOr) {
            let right = self.parse_bool_and()?;
            let span = left.span().join(right.span());
            left = Condition::Or {
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Some(left)
    }

    fn parse_bool_and(&mut self) -> Option<Condition> {
        let mut left = self.parse_bool_not()?;
        while self.eat_kind(&TokenKind::AmpAmp) {
            let right = self.parse_bool_not()?;
            let span = left.span().join(right.span());
            left = Condition::And {
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Some(left)
    }

    fn parse_bool_not(&mut self) -> Option<Condition> {
        if self.check_kind(&TokenKind::Bang) {
            let start = self.current().span;
            self.bump();
            let operand = self.parse_bool_not()?;
            let span = start.join(operand.span());
            return Some(Condition::Not {
                operand: Box::new(operand),
                span,
            });
        }
        self.parse_bool_comparison()
    }

    fn parse_bool_comparison(&mut self) -> Option<Condition> {
        if self.check_kind(&TokenKind::LParen) {
            let saved = self.position;
            let diagnostics = self.diagnostics.len();
            let start = self.current().span;
            self.bump();
            if let Some(inner) = self.parse_bool_expr()
                && self.eat_kind(&TokenKind::RParen)
            {
                let end = self.previous_span();
                if !matches!(
                    self.current().kind,
                    TokenKind::Star | TokenKind::Slash | TokenKind::Percent
                ) {
                    self.diagnostics.truncate(diagnostics);
                    let span = start.join(end);
                    return Some(match inner {
                        Condition::Value { expression, .. } => Condition::Value {
                            expression: IntExpr::Group {
                                inner: Box::new(expression),
                                span,
                            },
                            span,
                        },
                        other => other,
                    });
                }
            }
            self.position = saved;
            self.diagnostics.truncate(diagnostics);
        }
        let left = self.parse_bool_atom()?;
        let op = match self.current().kind {
            TokenKind::Lt => CompareOp::Lt,
            TokenKind::Le => CompareOp::Le,
            TokenKind::Gt => CompareOp::Gt,
            TokenKind::Ge => CompareOp::Ge,
            TokenKind::EqEq => CompareOp::Eq,
            TokenKind::NotEq => CompareOp::Ne,
            _ => return Some(left),
        };
        self.bump();
        let right = self.parse_bool_atom()?;
        let right_expression = match right {
            Condition::Value { expression, .. } => expression,
            other => {
                self.error(
                    codes::SYNTAX,
                    other.span(),
                    "comparison operands must be scalar expressions",
                );
                return None;
            }
        };
        let left_expression = match left {
            Condition::Value { expression, .. } => expression,
            other => {
                self.error(
                    codes::SYNTAX,
                    other.span(),
                    "comparison operands must be scalar expressions",
                );
                return None;
            }
        };
        let span = left_expression.span().join(right_expression.span());
        Some(Condition::Compare {
            left: left_expression,
            op,
            right: right_expression,
            span,
        })
    }

    fn parse_bool_atom(&mut self) -> Option<Condition> {
        let expression = self.parse_int_expr()?;
        let span = expression.span();
        Some(Condition::Value { expression, span })
    }

    fn parse_await(&mut self) -> Option<AwaitStmt> {
        let start = self.current().span;
        let value = self.parse_value_expr()?;
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the `await` statement");
        if !matches!(value, ValueExpr::Int(IntExpr::Await { .. })) {
            self.error(codes::SYNTAX, start, "expected an `await` expression");
            return None;
        }
        Some(AwaitStmt {
            value,
            span: start.join(before_semicolon),
        })
    }

    fn parse_spawn_statement(&mut self) -> Option<SpawnStmt> {
        let start = self.current().span;
        let value = self.parse_value_expr()?;
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the `spawn` statement");
        let ValueExpr::Int(value) = value else {
            self.error(codes::SYNTAX, start, "expected a `spawn` expression");
            return None;
        };
        if !matches!(value, IntExpr::Spawn { .. }) {
            self.error(codes::SYNTAX, start, "expected a `spawn` expression");
            return None;
        }
        Some(SpawnStmt {
            value,
            span: start.join(before_semicolon),
        })
    }

    #[allow(clippy::too_many_lines)]
    fn parse_spawn_expression(&mut self, start: Span) -> Option<IntExpr> {
        let callee = self.parse_value_path("a function or method name after `spawn`")?;
        let type_args = self.parse_turbofish()?;
        let (associated, method_type_args, callee) = if self.eat_kind(&TokenKind::DoubleColon) {
            let name = self.expect_name("an associated function name after `::`")?;
            let method_type_args = self.parse_turbofish()?;
            let span = callee.span.join(name.span);
            let mut segments = callee.segments;
            segments.push(name);
            (true, method_type_args, Path { segments, span })
        } else {
            (false, Vec::new(), callee)
        };
        if !self.expect_kind(&TokenKind::LParen, "`(` after the spawned function") {
            return None;
        }
        let args = self.parse_call_arguments()?;
        Some(IntExpr::Spawn {
            callee,
            type_args,
            method_type_args,
            args,
            associated,
            span: start.join(self.previous_span()),
        })
    }

    #[allow(clippy::too_many_lines)]
    fn parse_call_statement(&mut self) -> Option<CallStmt> {
        let start = self.current().span;
        let Some(mut callee) = self.parse_value_path("a function name") else {
            self.skip_to_statement_end();
            return None;
        };
        let Some(type_args) = self.parse_turbofish() else {
            self.skip_to_statement_end();
            return None;
        };
        let (associated, method_type_args) = if self.eat_kind(&TokenKind::DoubleColon) {
            let Some(name) = self.expect_name("an associated function name after `::`") else {
                self.skip_to_statement_end();
                return None;
            };
            callee.span = callee.span.join(name.span);
            callee.segments.push(name);
            let Some(method_type_args) = self.parse_turbofish() else {
                self.skip_statement();
                return None;
            };
            (true, method_type_args)
        } else {
            (false, Vec::new())
        };
        if !self.expect_kind(&TokenKind::LParen, "`(` after the function name") {
            self.skip_statement();
            return None;
        }
        let mut args = Vec::new();
        loop {
            if self.check_kind(&TokenKind::RParen) {
                self.bump();
                break;
            }
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed function call; expected `)`");
                return None;
            }
            let Some(argument) = self.parse_call_argument() else {
                self.skip_to_statement_end();
                return None;
            };
            args.push(argument);
            if self.eat_kind(&TokenKind::Comma) {
                if self.check_kind(&TokenKind::RParen) {
                    let span = self.current().span;
                    self.error(codes::SYNTAX, span, "expected an argument after `,`");
                    return None;
                }
                continue;
            }
            if self.eat_kind(&TokenKind::RParen) {
                break;
            }
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `,` or `)` in the argument list",
            );
            self.skip_to_statement_end();
            return None;
        }
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the call statement");
        Some(CallStmt {
            callee,
            type_args,
            method_type_args,
            args,
            associated,
            span: start.join(before_semicolon),
        })
    }

    fn parse_call_arguments(&mut self) -> Option<Vec<CallArg>> {
        let mut args = Vec::new();
        if self.check_kind(&TokenKind::RParen) {
            self.bump();
            return Some(args);
        }
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed function call; expected `)`");
                return None;
            }
            let argument = self.parse_call_argument()?;
            args.push(argument);
            if self.eat_kind(&TokenKind::Comma) {
                if self.check_kind(&TokenKind::RParen) {
                    let span = self.current().span;
                    self.error(codes::SYNTAX, span, "expected an argument after `,`");
                    return None;
                }
                continue;
            }
            if self.eat_kind(&TokenKind::RParen) {
                return Some(args);
            }
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `,` or `)` in the argument list",
            );
            return None;
        }
    }

    fn parse_call_argument(&mut self) -> Option<CallArg> {
        let arg_span = self.current().span;
        let value = if self.is_select_call_start() {
            let select = self.parse_select_call()?;
            CallArgValue::Select(select)
        } else if self.is_nbt_literal_start() {
            let nbt = self.parse_nbt_value()?;
            CallArgValue::Nbt(nbt)
        } else {
            match &self.current().kind {
                TokenKind::Selector(selector) => {
                    let value = CallArgValue::Selector(selector.clone());
                    self.bump();
                    value
                }
                TokenKind::Text(text) | TokenKind::Json(text) => {
                    let text = text.clone();
                    self.bump();
                    let literal = TextExpr::Literal {
                        value: text.clone(),
                        span: arg_span,
                    };
                    if self.check_kind(&TokenKind::Plus) {
                        CallArgValue::TextExpr(self.finish_text_expr(literal)?)
                    } else {
                        CallArgValue::Text(text)
                    }
                }
                TokenKind::Keyword(Keyword::SelfValue) if !self.self_starts_value_expression() => {
                    self.bump();
                    CallArgValue::SelfValue
                }
                _ => {
                    if self.is_entity_nbt_text_call_start() {
                        let atom = self.parse_text_atom()?;
                        let expression = if self.check_kind(&TokenKind::Plus) {
                            self.finish_text_expr(atom)?
                        } else {
                            atom
                        };
                        CallArgValue::TextExpr(expression)
                    } else {
                        match self.parse_value_expr()? {
                            ValueExpr::Int(expression) => CallArgValue::Int(expression),
                            ValueExpr::Bool(condition) => CallArgValue::Bool(condition),
                        }
                    }
                }
            }
        };
        Some(CallArg {
            value,
            span: arg_span,
        })
    }

    fn parse_text_expr(&mut self) -> Option<TextExpr> {
        let left = self.parse_text_atom()?;
        self.finish_text_expr(left)
    }

    fn finish_text_expr(&mut self, mut left: TextExpr) -> Option<TextExpr> {
        while self.check_kind(&TokenKind::Plus) {
            self.bump();
            let right = self.parse_text_atom()?;
            let span = left.span().join(right.span());
            left = TextExpr::Concat {
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Some(left)
    }

    fn parse_text_atom(&mut self) -> Option<TextExpr> {
        let start = self.current().span;
        if let TokenKind::Text(text) | TokenKind::Json(text) = &self.current().kind {
            let value = text.clone();
            self.bump();
            return Some(TextExpr::Literal { value, span: start });
        }
        if self.is_entity_nbt_text_call_start() {
            return self.parse_entity_nbt_text();
        }
        let value = self.parse_term()?;
        let span = start.join(value.span());
        Some(TextExpr::Interpolate {
            value: Box::new(value),
            span,
        })
    }

    fn is_entity_nbt_text_call_start(&self) -> bool {
        matches!(
            &self.current().kind,
            TokenKind::Identifier(name) if name == "entity_nbt_text"
        ) && matches!(
            self.tokens.get(self.position + 1),
            Some(Token {
                kind: TokenKind::LParen,
                ..
            })
        )
    }

    fn parse_entity_nbt_text(&mut self) -> Option<TextExpr> {
        let start = self.current().span;
        self.bump();
        if !self.expect_kind(&TokenKind::LParen, "`(` after `entity_nbt_text`") {
            return None;
        }
        let (path, _path_span) = self.parse_text_literal()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after entity_nbt_text NBT path") {
            return None;
        }
        Some(TextExpr::EntityNbtText {
            path,
            span: start.join(self.previous_span()),
        })
    }

    fn parse_int_expr(&mut self) -> Option<IntExpr> {
        let mut left = self.parse_term()?;
        loop {
            let operator = match self.current().kind {
                TokenKind::Plus => IntOp::Add,
                TokenKind::Minus => IntOp::Sub,
                _ => break,
            };
            self.bump();
            let right = self.parse_term()?;
            let span = left.span().join(right.span());
            left = IntExpr::Binary {
                op: operator,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Some(left)
    }

    fn parse_term(&mut self) -> Option<IntExpr> {
        let mut left = self.parse_cast()?;
        loop {
            let operator = match self.current().kind {
                TokenKind::Star => IntOp::Mul,
                TokenKind::Slash => IntOp::Div,
                TokenKind::Percent => IntOp::Rem,
                _ => break,
            };
            self.bump();
            let right = self.parse_cast()?;
            let span = left.span().join(right.span());
            left = IntExpr::Binary {
                op: operator,
                left: Box::new(left),
                right: Box::new(right),
                span,
            };
        }
        Some(left)
    }

    fn parse_cast(&mut self) -> Option<IntExpr> {
        let mut expression = self.parse_factor()?;
        while self.check_keyword(Keyword::As) {
            self.bump();
            let ty = self.parse_type_ref("a type after `as`")?;
            let span = expression.span().join(self.previous_span());
            expression = IntExpr::Cast {
                value: Box::new(expression),
                ty,
                span,
            };
        }
        Some(expression)
    }

    #[allow(clippy::too_many_lines)]
    fn parse_factor(&mut self) -> Option<IntExpr> {
        let token = self.current().clone();
        let expression = match token.kind {
            TokenKind::Keyword(Keyword::Await) => {
                self.bump();
                let value = self.parse_factor()?;
                let span = token.span.join(value.span());
                IntExpr::Await {
                    value: Box::new(value),
                    span,
                }
            }
            TokenKind::Keyword(Keyword::Spawn) => {
                self.bump();
                self.parse_spawn_expression(token.span)?
            }
            TokenKind::Keyword(Keyword::SelfValue) => {
                self.bump();
                IntExpr::Constant(Path {
                    segments: vec![Name {
                        text: "self".to_owned(),
                        span: token.span,
                    }],
                    span: token.span,
                })
            }
            TokenKind::Integer(value) => {
                self.bump();
                IntExpr::Literal {
                    value: self.integer_literal(value, token.span),
                    span: token.span,
                }
            }
            TokenKind::Keyword(Keyword::True | Keyword::False) => {
                self.bump();
                IntExpr::BoolLiteral {
                    value: matches!(token.kind, TokenKind::Keyword(Keyword::True)),
                    span: token.span,
                }
            }
            TokenKind::Minus => {
                self.bump();
                let operand = self.parse_factor()?;
                let span = token.span.join(operand.span());
                IntExpr::Neg {
                    operand: Box::new(operand),
                    span,
                }
            }
            TokenKind::LParen => {
                self.bump();
                let inner = self.parse_int_expr()?;
                if !self.expect_kind(&TokenKind::RParen, "`)` after the expression") {
                    return None;
                }
                let span = token.span.join(self.previous_span());
                IntExpr::Group {
                    inner: Box::new(inner),
                    span,
                }
            }
            TokenKind::LBracket => self.parse_array_literal()?,
            TokenKind::Identifier(_) => {
                let callee = self.parse_path("a constant or function name")?;
                let type_args = self.parse_turbofish()?;
                if self.check_kind(&TokenKind::LBrace) && self.is_struct_literal_body() {
                    self.parse_struct_literal(callee, type_args)?
                } else if self.check_kind(&TokenKind::DoubleColon) {
                    self.bump();
                    let variant =
                        self.expect_name("an enum variant or associated function after `::`")?;
                    let method_type_args = self.parse_turbofish()?;
                    if self.eat_kind(&TokenKind::LParen) {
                        let args = self.parse_call_arguments()?;
                        let span = callee.span.join(self.previous_span());
                        IntExpr::AssociatedCall {
                            type_args,
                            method_type_args,
                            type_path: callee,
                            name: Box::new(variant),
                            args,
                            span,
                        }
                    } else if !method_type_args.is_empty() {
                        let span = callee.span.join(self.previous_span());
                        self.error(
                            codes::SYNTAX,
                            span,
                            "explicit type arguments require an associated function call",
                        );
                        return None;
                    } else {
                        let span = callee.span.join(variant.span);
                        IntExpr::EnumVariant {
                            path: callee,
                            type_args,
                            variant,
                            span,
                        }
                    }
                } else if self.check_kind(&TokenKind::LParen) {
                    if let Some((receiver, method)) = Self::method_path_parts(&callee) {
                        let args = self.parse_method_args()?;
                        let span = callee.span.join(self.previous_span());
                        IntExpr::MethodCall {
                            receiver: Box::new(IntExpr::Constant(receiver)),
                            method,
                            type_args,
                            args,
                            span,
                        }
                    } else {
                        self.bump();
                        self.parse_int_call(&callee, type_args)?
                    }
                } else {
                    if !type_args.is_empty() {
                        let span = callee.span.join(self.previous_span());
                        self.error(
                            codes::SYNTAX,
                            span,
                            "explicit type arguments require a call or struct literal",
                        );
                        return None;
                    }
                    IntExpr::Constant(callee)
                }
            }
            TokenKind::Eof => {
                self.error(codes::SYNTAX, token.span, "expected an integer expression");
                return None;
            }
            _ => {
                self.error(
                    codes::SYNTAX,
                    token.span,
                    "expected an integer literal, constant, or parenthesized expression",
                );
                return None;
            }
        };
        self.parse_postfix(expression)
    }

    fn parse_int_call(&mut self, callee: &Path, type_args: Vec<TypeRef>) -> Option<IntExpr> {
        if callee.joined() == "entity_nbt_int" {
            return self.parse_entity_nbt_int(callee);
        }
        if callee.joined() == "block_nbt_int" {
            return self.parse_block_nbt_int(callee);
        }
        if callee.joined() == "entity_score" {
            return self.parse_entity_score(callee);
        }
        if callee.joined() == "entity_count" {
            let selector = self.parse_selector_value()?;
            if !self.expect_kind(&TokenKind::RParen, "`)` after entity_count selector") {
                return None;
            }
            return Some(IntExpr::EntityCount {
                selector: Box::new(selector),
                span: callee.span.join(self.previous_span()),
            });
        }
        if callee.joined() == "block_matches" {
            let (block, _block_span) = self.parse_text_literal()?;
            if !self.expect_kind(&TokenKind::RParen, "`)` after block_matches block state") {
                return None;
            }
            return Some(IntExpr::BlockMatches {
                block,
                span: callee.span.join(self.previous_span()),
            });
        }
        if callee.joined() == "block_nbt_matches" {
            return self.parse_block_nbt_matches(callee);
        }
        if callee.joined() == "position_int" {
            let (axis, _axis_span) = self.parse_text_literal()?;
            if !self.expect_kind(&TokenKind::RParen, "`)` after position_int axis") {
                return None;
            }
            return Some(IntExpr::PositionInt {
                axis,
                span: callee.span.join(self.previous_span()),
            });
        }
        if callee.joined() == "location_score" {
            return self.parse_location_score(callee);
        }
        if callee.joined() == "global_score" {
            return self.parse_global_score(callee);
        }
        if callee.joined() == "predicate_matches" {
            return self.parse_predicate_matches(callee);
        }
        if callee.joined() == "game_time" {
            if !self.expect_kind(&TokenKind::RParen, "`)` after game_time") {
                return None;
            }
            return Some(IntExpr::GameTime {
                span: callee.span.join(self.previous_span()),
            });
        }
        if callee.joined() == "gamerule_int" {
            let (rule, _rule_span) = self.parse_text_literal()?;
            if !self.expect_kind(&TokenKind::RParen, "`)` after gamerule_int rule name") {
                return None;
            }
            return Some(IntExpr::GameRule {
                rule,
                span: callee.span.join(self.previous_span()),
            });
        }
        let args = self.parse_call_arguments()?;
        let span = callee.span.join(self.previous_span());
        Some(IntExpr::Call {
            callee: callee.clone(),
            type_args,
            args,
            span,
        })
    }

    fn self_starts_value_expression(&self) -> bool {
        matches!(
            self.tokens.get(self.position + 1).map(|token| &token.kind),
            Some(
                TokenKind::Dot
                    | TokenKind::LBracket
                    | TokenKind::Plus
                    | TokenKind::Minus
                    | TokenKind::Star
                    | TokenKind::Slash
                    | TokenKind::Percent
                    | TokenKind::Lt
                    | TokenKind::Le
                    | TokenKind::Gt
                    | TokenKind::Ge
                    | TokenKind::EqEq
                    | TokenKind::NotEq
                    | TokenKind::AmpAmp
                    | TokenKind::OrOr
                    | TokenKind::Keyword(Keyword::As)
            )
        )
    }

    fn method_path_parts(callee: &Path) -> Option<(Path, Name)> {
        if callee.segments.len() < 2 {
            return None;
        }
        let last = callee.segments.last()?.clone();
        if !matches!(last.text.as_str(), "len" | "push" | "concat" | "remove") {
            return None;
        }
        let prefix = &callee.segments[..callee.segments.len() - 1];
        let start = prefix.first()?.span;
        let end = prefix.last()?.span;
        Some((
            Path {
                segments: prefix.to_vec(),
                span: start.join(end),
            },
            last,
        ))
    }

    fn parse_method_args(&mut self) -> Option<Vec<ValueExpr>> {
        if !self.expect_kind(&TokenKind::LParen, "`(` after the method name") {
            return None;
        }
        let mut args = Vec::new();
        if self.check_kind(&TokenKind::RParen) {
            self.bump();
            return Some(args);
        }
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed method call; expected `)`");
                return None;
            }
            let argument = self.parse_value_expr()?;
            args.push(argument);
            if self.eat_kind(&TokenKind::Comma) {
                if self.check_kind(&TokenKind::RParen) {
                    let span = self.current().span;
                    self.error(codes::SYNTAX, span, "expected an argument after `,`");
                    return None;
                }
                continue;
            }
            if self.eat_kind(&TokenKind::RParen) {
                return Some(args);
            }
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `,` or `)` in the method arguments",
            );
            return None;
        }
    }

    fn parse_array_literal(&mut self) -> Option<IntExpr> {
        let start = self.current().span;
        self.bump();
        let mut elements = Vec::new();
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed array literal; expected `]`");
                return None;
            }
            if self.eat_kind(&TokenKind::RBracket) {
                break;
            }
            let value = self.parse_value_expr()?;
            elements.push(value);
            if self.eat_kind(&TokenKind::Comma) {
                if self.eat_kind(&TokenKind::RBracket) {
                    break;
                }
                continue;
            }
            if self.eat_kind(&TokenKind::RBracket) {
                break;
            }
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `,` or `]` after the array element",
            );
            return None;
        }
        let end = self.previous_span();
        Some(IntExpr::ArrayLiteral {
            elements,
            span: start.join(end),
        })
    }

    fn parse_postfix(&mut self, mut expression: IntExpr) -> Option<IntExpr> {
        loop {
            if self.check_kind(&TokenKind::LBracket) {
                self.bump();
                let index = self.parse_int_expr()?;
                if !self.expect_kind(&TokenKind::RBracket, "`]` after the array index") {
                    return None;
                }
                let span = expression.span().join(self.previous_span());
                expression = IntExpr::Index {
                    base: Box::new(expression),
                    index: Box::new(index),
                    span,
                };
                continue;
            }
            if self.check_kind(&TokenKind::Dot) {
                self.bump();
                let field = self.expect_name("a field or method name after `.`")?;
                let type_args = self.parse_turbofish()?;
                if self.check_kind(&TokenKind::LParen) {
                    let args = self.parse_method_args()?;
                    let span = expression.span().join(self.previous_span());
                    expression = IntExpr::MethodCall {
                        receiver: Box::new(expression),
                        method: field,
                        type_args,
                        args,
                        span,
                    };
                } else {
                    if !type_args.is_empty() {
                        let span = expression.span().join(self.previous_span());
                        self.error(
                            codes::SYNTAX,
                            span,
                            "explicit type arguments require a method call",
                        );
                        return None;
                    }
                    let span = expression.span().join(field.span);
                    expression = IntExpr::Field {
                        base: Box::new(expression),
                        field,
                        span,
                    };
                }
                continue;
            }
            break;
        }
        Some(expression)
    }

    fn is_struct_literal_body(&self) -> bool {
        matches!(
            self.tokens.get(self.position + 1),
            Some(Token {
                kind: TokenKind::Identifier(_),
                ..
            })
        ) && matches!(
            self.tokens.get(self.position + 2),
            Some(Token {
                kind: TokenKind::Colon,
                ..
            })
        )
    }

    fn parse_struct_literal(&mut self, path: Path, type_args: Vec<TypeRef>) -> Option<IntExpr> {
        let start = path.span;
        self.bump();
        let mut fields = Vec::new();
        loop {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "unclosed struct literal; expected `}`");
                return None;
            }
            if self.eat_kind(&TokenKind::RBrace) {
                break;
            }
            let field_name = self.expect_name("a struct field name")?;
            if !self.expect_kind(&TokenKind::Colon, "`:` after the struct field name") {
                return None;
            }
            let value = self.parse_value_expr()?;
            let end = value.span();
            fields.push(StructFieldInit {
                name: field_name.clone(),
                value,
                span: field_name.span.join(end),
            });
            if self.eat_kind(&TokenKind::Comma) {
                continue;
            }
            if self.eat_kind(&TokenKind::RBrace) {
                break;
            }
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected `,` or `}` after the struct field initializer",
            );
            return None;
        }
        let end = self.previous_span();
        Some(IntExpr::StructLiteral {
            path,
            type_args,
            fields,
            span: start.join(end),
        })
    }

    fn parse_entity_nbt_int(&mut self, callee: &Path) -> Option<IntExpr> {
        let path = if let TokenKind::Text(text) = &self.current().kind {
            let path = text.clone();
            self.bump();
            path
        } else {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected an NBT path string literal for entity_nbt_int",
            );
            return None;
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after entity_nbt_int NBT path") {
            return None;
        }
        Some(IntExpr::EntityNbtInt {
            path,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_block_nbt_int(&mut self, callee: &Path) -> Option<IntExpr> {
        let path = if let TokenKind::Text(text) = &self.current().kind {
            let path = text.clone();
            self.bump();
            path
        } else {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected an NBT path string literal for block_nbt_int",
            );
            return None;
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after block_nbt_int NBT path") {
            return None;
        }
        Some(IntExpr::BlockNbtInt {
            path,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_entity_score(&mut self, callee: &Path) -> Option<IntExpr> {
        let key = if let TokenKind::Text(text) = &self.current().kind {
            let key = text.clone();
            self.bump();
            key
        } else {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected a score key string literal for entity_score",
            );
            return None;
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after entity_score key") {
            return None;
        }
        Some(IntExpr::EntityScore {
            key,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_location_score(&mut self, callee: &Path) -> Option<IntExpr> {
        let key = if let TokenKind::Text(text) = &self.current().kind {
            let key = text.clone();
            self.bump();
            key
        } else {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected a score key string literal for location_score",
            );
            return None;
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after location_score key") {
            return None;
        }
        Some(IntExpr::LocationScore {
            key,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_global_score(&mut self, callee: &Path) -> Option<IntExpr> {
        let key = if let TokenKind::Text(text) = &self.current().kind {
            let key = text.clone();
            self.bump();
            key
        } else {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "expected a score key string literal for global_score",
            );
            return None;
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after global_score key") {
            return None;
        }
        Some(IntExpr::GlobalScore {
            key,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_predicate_matches(&mut self, callee: &Path) -> Option<IntExpr> {
        let condition = self.parse_text_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after predicate_matches predicate") {
            return None;
        }
        Some(IntExpr::PredicateMatches {
            condition,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn skip_statement(&mut self) {
        self.skip_to_statement_end();
    }

    fn skip_to_statement_end(&mut self) {
        let mut brace_depth = 0_usize;
        while !self.at_eof() {
            match self.current().kind {
                TokenKind::LBrace => {
                    brace_depth += 1;
                    self.bump();
                }
                TokenKind::RBrace => {
                    if brace_depth == 0 {
                        break;
                    }
                    brace_depth -= 1;
                    self.bump();
                }
                TokenKind::Semicolon if brace_depth == 0 => {
                    self.bump();
                    break;
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn skip_to_closing_paren(&mut self) {
        let mut depth = 0_usize;
        while !self.at_eof() {
            match self.current().kind {
                TokenKind::LParen => {
                    depth += 1;
                    self.bump();
                }
                TokenKind::RParen => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                    self.bump();
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn synchronize_to_block_or_item(&mut self) {
        while !self.at_eof() {
            if self.check_kind(&TokenKind::LBrace)
                || self.check_keyword(Keyword::Fn)
                || self.check_keyword(Keyword::Use)
                || self.check_keyword(Keyword::Namespace)
            {
                break;
            }
            self.bump();
        }
    }
}

const fn predicate_span(predicate: &PredicateExpr) -> Span {
    match predicate {
        PredicateExpr::TypeEq { span, .. }
        | PredicateExpr::TypeNe { span, .. }
        | PredicateExpr::TagEq { span, .. }
        | PredicateExpr::TagNe { span, .. }
        | PredicateExpr::GamemodeEq { span, .. }
        | PredicateExpr::GamemodeNe { span, .. }
        | PredicateExpr::Score { span, .. }
        | PredicateExpr::Distance { span, .. }
        | PredicateExpr::EntityScore { span, .. }
        | PredicateExpr::NbtEq { span, .. }
        | PredicateExpr::And { span, .. } => *span,
    }
}

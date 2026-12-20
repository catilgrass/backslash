//! Hand-written lexer for backslash v0.1.

use crate::diagnostic::{Diagnostic, codes};
use crate::span::Span;

/// Reserved words recognized by the v0.1 lexer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Keyword {
    /// `namespace`
    Namespace,
    /// `use`
    Use,
    /// `fn`
    Fn,
    /// `hook`
    Hook,
    /// `state`
    State,
    /// `before`
    Before,
    /// `pub`
    Pub,
    /// `await`
    Await,
    /// `const`
    Const,
    /// `let`
    Let,
    /// `if`
    If,
    /// `else`
    Else,
    /// `while`
    While,
    /// `return`
    Return,
    /// `execute`
    Execute,
    /// `as`
    As,
    /// `at`
    At,
    /// `in`
    In,
    /// `positioned`
    Positioned,
    /// `self`
    SelfValue,
    /// `true`
    True,
    /// `false`
    False,
}

impl Keyword {
    fn from_identifier(identifier: &str) -> Option<Self> {
        Some(match identifier {
            "namespace" => Self::Namespace,
            "use" => Self::Use,
            "fn" => Self::Fn,
            "hook" => Self::Hook,
            "state" => Self::State,
            "before" => Self::Before,
            "pub" => Self::Pub,
            "await" => Self::Await,
            "const" => Self::Const,
            "let" => Self::Let,
            "if" => Self::If,
            "else" => Self::Else,
            "while" => Self::While,
            "return" => Self::Return,
            "execute" => Self::Execute,
            "as" => Self::As,
            "at" => Self::At,
            "in" => Self::In,
            "positioned" => Self::Positioned,
            "self" => Self::SelfValue,
            "true" => Self::True,
            "false" => Self::False,
            _ => return None,
        })
    }
}

/// Lexical category and payload of a token.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TokenKind {
    /// A reserved word.
    Keyword(Keyword),
    /// A non-keyword identifier.
    Identifier(String),
    /// A non-negative integer literal magnitude.
    Integer(u64),
    /// A decoded string literal.
    Text(String),
    /// A validated JSON object or array literal, storing its raw JSON text.
    Json(String),
    /// A single-quoted NBT string literal.
    NbtText(String),
    /// A numeric literal with an NBT suffix or a floating-point form.
    NbtNumber(String),
    /// A bare selector literal such as `@a`.
    Selector(String),
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `,`
    Comma,
    /// `;`
    Semicolon,
    /// `.`
    Dot,
    /// `=`
    Equal,
    /// `:`
    Colon,
    /// `->`
    Arrow,
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `==`
    EqEq,
    /// `!=`
    NotEq,
    /// `=>`
    FatArrow,
    /// `&&`
    AmpAmp,
    /// `||`
    OrOr,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `%`
    Percent,
    /// End of input.
    Eof,
}

/// One token and its byte span in the source snapshot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Token {
    /// Lexical category and payload.
    pub kind: TokenKind,
    /// Byte span of the token.
    pub span: Span,
}

/// Result of lexing one source snapshot.
#[derive(Clone, Debug, Default)]
pub struct LexOutput {
    /// Tokens in source order, ending with [`TokenKind::Eof`].
    pub tokens: Vec<Token>,
    /// Lexical errors in source order.
    pub diagnostics: Vec<Diagnostic>,
}

/// Lexes a complete source snapshot.
#[must_use]
pub fn lex(source: &str) -> LexOutput {
    let mut lexer = Lexer::new(source);
    lexer.run();
    LexOutput {
        tokens: lexer.tokens,
        diagnostics: lexer.diagnostics,
    }
}

struct Lexer<'source> {
    source: &'source str,
    position: usize,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
}

impl<'source> Lexer<'source> {
    fn new(source: &'source str) -> Self {
        let position = if source.starts_with('\u{feff}') { 3 } else { 0 };
        Self {
            source,
            position,
            tokens: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    fn run(&mut self) {
        while self.position < self.source.len() {
            let rest = &self.source[self.position..];
            let Some(character) = rest.chars().next() else {
                break;
            };
            if character.is_whitespace() {
                self.position += character.len_utf8();
                continue;
            }
            if rest.starts_with("//") {
                self.skip_comment();
                continue;
            }
            if character == '"' {
                self.lex_string();
                continue;
            }
            if character == '\'' {
                self.lex_nbt_text();
                continue;
            }
            if character == '@' {
                self.lex_selector();
                continue;
            }
            if character.is_ascii_alphabetic() || character == '_' {
                self.lex_identifier();
                continue;
            }
            if character.is_ascii_digit() {
                self.lex_number();
                continue;
            }
            if rest.starts_with("->") {
                let start = self.position;
                self.position += 2;
                self.push(TokenKind::Arrow, Span::new(start, self.position));
                continue;
            }
            if let Some((kind, length)) = comparison(rest) {
                let start = self.position;
                self.position += length;
                self.push(kind, Span::new(start, self.position));
                continue;
            }
            if let Some(kind) = punctuation(character) {
                let start = self.position;
                self.position += 1;
                self.push(kind, Span::new(start, self.position));
                continue;
            }
            let start = self.position;
            self.position += character.len_utf8();
            self.push_error(
                codes::UNEXPECTED_CHARACTER,
                Span::new(start, self.position),
                format!("unexpected character `{character}`"),
            );
        }
        self.push(TokenKind::Eof, Span::point(self.source.len()));
    }

    fn push(&mut self, kind: TokenKind, span: Span) {
        self.tokens.push(Token { kind, span });
    }

    fn push_error(&mut self, code: &'static str, span: Span, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(code, "syntax", span, message));
    }

    const fn skip_comment(&mut self) {
        let bytes = self.source.as_bytes();
        while self.position < bytes.len() && bytes[self.position] != b'\n' {
            self.position += 1;
        }
    }

    fn lex_identifier(&mut self) {
        let bytes = self.source.as_bytes();
        let start = self.position;
        self.position += 1;
        while let Some(byte) = bytes.get(self.position).copied() {
            if byte.is_ascii_alphanumeric() || byte == b'_' {
                self.position += 1;
                continue;
            }
            if byte == b'-' {
                let next = bytes.get(self.position + 1).copied();
                let continues =
                    next.is_some_and(|value| value.is_ascii_alphanumeric() || value == b'_');
                if continues {
                    self.position += 2;
                    continue;
                }
            }
            break;
        }
        // `json` is a soft literal prefix, not a global keyword. It is
        // recognized only where a text value can start and only before an
        // object or array; NBT braces are never interpreted as JSON this way.
        if &self.source[start..self.position] == "json"
            && self.can_start_json_literal()
            && let Some(body_start) = self.json_body_start()
        {
            self.lex_json_literal(start, body_start);
            return;
        }
        let text = &self.source[start..self.position];
        let kind = Keyword::from_identifier(text).map_or_else(
            || TokenKind::Identifier(text.to_owned()),
            TokenKind::Keyword,
        );
        self.push(kind, Span::new(start, self.position));
    }

    fn can_start_json_literal(&self) -> bool {
        self.tokens.last().is_some_and(|token| {
            matches!(
                &token.kind,
                TokenKind::Equal | TokenKind::LParen | TokenKind::Comma | TokenKind::Plus
            )
        })
    }

    fn json_body_start(&self) -> Option<usize> {
        let mut index = self.position;
        loop {
            while let Some(character) = self.source[index..].chars().next() {
                if !character.is_whitespace() {
                    break;
                }
                index += character.len_utf8();
            }
            if self.source[index..].starts_with("//") {
                index += 2;
                while self
                    .source
                    .as_bytes()
                    .get(index)
                    .is_some_and(|byte| *byte != b'\n')
                {
                    index += 1;
                }
                continue;
            }
            break;
        }
        let character = self.source[index..].chars().next()?;
        matches!(character, '{' | '[').then_some(index)
    }

    fn lex_json_literal(&mut self, start: usize, body_start: usize) {
        // Find the balanced object or array while skipping string contents,
        // then validate it as strict JSON. The raw slice is retained so the
        // source formatting carries through to generated predicate files.
        let mut index = body_start;
        let mut depth = 0_usize;
        let mut in_string = false;
        let mut escaped = false;
        let mut end = None;
        while let Some(character) = self.source[index..].chars().next() {
            if in_string {
                if escaped {
                    escaped = false;
                } else {
                    match character {
                        '\\' => escaped = true,
                        '"' => in_string = false,
                        _ => {}
                    }
                }
            } else {
                match character {
                    '"' => in_string = true,
                    '{' | '[' => depth += 1,
                    '}' | ']' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            index += character.len_utf8();
                            end = Some(index);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            index += character.len_utf8();
        }
        let Some(end) = end else {
            let span = Span::new(start, index);
            self.position = index;
            self.push_error(
                codes::SYNTAX,
                span,
                "unterminated JSON literal; expected a closing `}` or `]`",
            );
            self.push(
                TokenKind::Json(self.source[body_start..index].to_owned()),
                span,
            );
            return;
        };
        self.position = end;
        let raw = &self.source[body_start..end];
        if let Err(error) = serde_json::from_str::<serde_json::Value>(raw) {
            self.push_error(
                codes::SYNTAX,
                Span::new(start, end),
                format!("invalid JSON literal: {error}"),
            );
        }
        self.push(TokenKind::Json(raw.to_owned()), Span::new(start, end));
    }

    fn lex_number(&mut self) {
        let bytes = self.source.as_bytes();
        let start = self.position;
        while bytes.get(self.position).is_some_and(u8::is_ascii_digit) {
            self.position += 1;
        }
        let fraction = self.scan_nbt_fraction();
        let exponent = self.scan_nbt_exponent();
        let suffix = self.scan_nbt_suffix();
        let text = &self.source[start..self.position];
        let span = Span::new(start, self.position);
        if fraction || exponent || suffix {
            self.push(TokenKind::NbtNumber(text.to_owned()), span);
            return;
        }
        if let Ok(value) = text.parse::<u64>() {
            self.push(TokenKind::Integer(value), span);
        } else {
            self.push_error(codes::INVALID_INTEGER, span, "integer literal is too large");
            self.push(TokenKind::Integer(0), span);
        }
    }

    fn scan_nbt_fraction(&mut self) -> bool {
        let bytes = self.source.as_bytes();
        if bytes.get(self.position) == Some(&b'.')
            && bytes.get(self.position + 1).is_some_and(u8::is_ascii_digit)
        {
            self.position += 1;
            while bytes.get(self.position).is_some_and(u8::is_ascii_digit) {
                self.position += 1;
            }
            true
        } else {
            false
        }
    }

    fn scan_nbt_exponent(&mut self) -> bool {
        let bytes = self.source.as_bytes();
        if !matches!(bytes.get(self.position).copied(), Some(b'e' | b'E')) {
            return false;
        }
        let mut end = self.position + 1;
        if matches!(bytes.get(end).copied(), Some(b'+' | b'-')) {
            end += 1;
        }
        if !bytes.get(end).is_some_and(u8::is_ascii_digit) {
            return false;
        }
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        self.position = end;
        true
    }

    fn scan_nbt_suffix(&mut self) -> bool {
        let bytes = self.source.as_bytes();
        if matches!(
            bytes.get(self.position).copied(),
            Some(b'b' | b'B' | b's' | b'S' | b'l' | b'L' | b'f' | b'F' | b'd' | b'D')
        ) {
            self.position += 1;
            true
        } else {
            false
        }
    }

    fn lex_nbt_text(&mut self) {
        let start = self.position;
        self.position += 1;
        let mut value = String::new();
        loop {
            let Some(character) = self.source[self.position..].chars().next() else {
                self.push_error(
                    codes::UNTERMINATED_STRING,
                    Span::new(start, self.position),
                    "unterminated NBT string literal",
                );
                return;
            };
            match character {
                '\'' => {
                    self.position += 1;
                    self.push(TokenKind::NbtText(value), Span::new(start, self.position));
                    return;
                }
                '\n' | '\r' => {
                    self.push_error(
                        codes::UNTERMINATED_STRING,
                        Span::new(start, self.position),
                        "unterminated NBT string literal",
                    );
                    return;
                }
                '\\' => {
                    let escape_start = self.position;
                    self.position += 1;
                    let Some(escaped) = self.source[self.position..].chars().next() else {
                        self.push_error(
                            codes::UNTERMINATED_STRING,
                            Span::new(start, self.position),
                            "unterminated NBT string literal",
                        );
                        return;
                    };
                    match escaped {
                        '\'' => {
                            value.push('\'');
                            self.position += 1;
                        }
                        '"' => {
                            value.push('"');
                            self.position += 1;
                        }
                        '\\' => {
                            value.push('\\');
                            self.position += 1;
                        }
                        '\n' | '\r' => {
                            self.push_error(
                                codes::UNTERMINATED_STRING,
                                Span::new(start, self.position),
                                "unterminated NBT string literal",
                            );
                            return;
                        }
                        other => {
                            self.position += other.len_utf8();
                            self.push_error(
                                codes::INVALID_ESCAPE,
                                Span::new(escape_start, self.position),
                                format!(
                                    "unsupported escape `\\{other}` in an NBT string; only `\\'`, `\\\"`, and `\\\\` are allowed"
                                ),
                            );
                            value.push(other);
                        }
                    }
                }
                other => {
                    value.push(other);
                    self.position += other.len_utf8();
                }
            }
        }
    }

    fn lex_string(&mut self) {
        let start = self.position;
        self.position += 1;
        let mut value = String::new();
        loop {
            let Some(character) = self.source[self.position..].chars().next() else {
                self.push_error(
                    codes::UNTERMINATED_STRING,
                    Span::new(start, self.position),
                    "unterminated string literal",
                );
                return;
            };
            match character {
                '"' => {
                    self.position += 1;
                    self.push(TokenKind::Text(value), Span::new(start, self.position));
                    return;
                }
                '\n' | '\r' => {
                    self.push_error(
                        codes::UNTERMINATED_STRING,
                        Span::new(start, self.position),
                        "unterminated string literal",
                    );
                    return;
                }
                '\\' => {
                    let escape_start = self.position;
                    self.position += 1;
                    let Some(escaped) = self.source[self.position..].chars().next() else {
                        self.push_error(
                            codes::UNTERMINATED_STRING,
                            Span::new(start, self.position),
                            "unterminated string literal",
                        );
                        return;
                    };
                    match escaped {
                        '"' => {
                            value.push('"');
                            self.position += 1;
                        }
                        '\\' => {
                            value.push('\\');
                            self.position += 1;
                        }
                        '\n' | '\r' => {
                            self.push_error(
                                codes::UNTERMINATED_STRING,
                                Span::new(start, self.position),
                                "unterminated string literal",
                            );
                            return;
                        }
                        other => {
                            self.position += other.len_utf8();
                            self.push_error(
                                codes::INVALID_ESCAPE,
                                Span::new(escape_start, self.position),
                                format!(
                                    "unsupported escape `\\{other}`; only `\\\"` and `\\\\` are allowed"
                                ),
                            );
                            value.push(other);
                        }
                    }
                }
                other => {
                    value.push(other);
                    self.position += other.len_utf8();
                }
            }
        }
    }

    fn lex_selector(&mut self) {
        let start = self.position;
        let bytes = self.source.as_bytes();
        let Some(second) = bytes.get(self.position + 1).copied() else {
            self.position += 1;
            self.push_error(
                codes::UNEXPECTED_CHARACTER,
                Span::new(start, self.position),
                "incomplete selector literal",
            );
            return;
        };
        let valid = matches!(second, b'a' | b'e' | b'p' | b'r' | b's');
        if valid {
            self.position += 2;
            let text = self.source[start..self.position].to_owned();
            self.push(TokenKind::Selector(text), Span::new(start, self.position));
            return;
        }
        let character_length = self.source[self.position + 1..]
            .chars()
            .next()
            .map_or(1, char::len_utf8);
        self.position += 1 + character_length;
        self.push_error(
            codes::UNEXPECTED_CHARACTER,
            Span::new(start, self.position),
            "invalid selector literal; v0.1 supports @a, @e, @p, @r, and @s",
        );
    }
}

const fn punctuation(character: char) -> Option<TokenKind> {
    Some(match character {
        '(' => TokenKind::LParen,
        ')' => TokenKind::RParen,
        '{' => TokenKind::LBrace,
        '}' => TokenKind::RBrace,
        '[' => TokenKind::LBracket,
        ']' => TokenKind::RBracket,
        ',' => TokenKind::Comma,
        ';' => TokenKind::Semicolon,
        '.' => TokenKind::Dot,
        '=' => TokenKind::Equal,
        ':' => TokenKind::Colon,
        '<' => TokenKind::Lt,
        '>' => TokenKind::Gt,
        '+' => TokenKind::Plus,
        '-' => TokenKind::Minus,
        '*' => TokenKind::Star,
        '/' => TokenKind::Slash,
        '%' => TokenKind::Percent,
        _ => return None,
    })
}

fn comparison(text: &str) -> Option<(TokenKind, usize)> {
    for (spelling, kind) in [
        ("<=", TokenKind::Le),
        (">=", TokenKind::Ge),
        ("==", TokenKind::EqEq),
        ("!=", TokenKind::NotEq),
        ("=>", TokenKind::FatArrow),
        ("&&", TokenKind::AmpAmp),
        ("||", TokenKind::OrOr),
    ] {
        if text.starts_with(spelling) {
            return Some((kind, spelling.len()));
        }
    }
    None
}

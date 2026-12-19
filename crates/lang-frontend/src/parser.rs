//! Recursive-descent parser for backslash v0.1.

use crate::ast::{
    AllayDuplicationCooldownExpr, AssignStmt, AwaitStmt, Block, CallArg, CallArgValue, CallStmt,
    CompareOp, Condition, ConstDecl, ExecuteStmt, FnDecl, GossipExpr, GossipKind, HookBinding,
    HookDecl, IfStmt, IntExpr, IntOp, LetStmt, LetTextStmt, Name, Param, Path, PredicateExpr,
    Program, ReturnStmt, SelectExpr, SelectorValue, StatHookSpec, StateDecl, Stmt, TextExpr,
    UseDecl, ValueType, VillagerRestocksTodayExpr, WhileStmt,
};
use crate::diagnostic::{Diagnostic, codes};
use crate::lexer::{Keyword, Token, TokenKind};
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
    let mut parser = Parser::new(tokens);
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
}

impl<'tokens> Parser<'tokens> {
    const fn new(tokens: &'tokens [Token]) -> Self {
        Self {
            tokens,
            position: 0,
            diagnostics: Vec::new(),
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
        while self.check_keyword(Keyword::Use) {
            if let Some(declaration) = self.parse_use() {
                program.uses.push(declaration);
            }
        }
        loop {
            if self.check_keyword(Keyword::Const) {
                if let Some(declaration) = self.parse_const_declaration() {
                    program.constants.push(declaration);
                }
            } else if self.check_keyword(Keyword::Pub) || self.check_keyword(Keyword::Fn) {
                if let Some(declaration) = self.parse_function() {
                    program.functions.push(declaration);
                }
            } else if self.check_keyword(Keyword::Hook) {
                if let Some(declaration) = self.parse_hook() {
                    program.hooks.push(declaration);
                }
            } else {
                break;
            }
        }
        if !self.at_eof() {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "unexpected token at top level; expected `namespace`, `use`, `const`, `fn`, `pub fn`, or `hook`",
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

    fn parse_const_declaration(&mut self) -> Option<ConstDecl> {
        let start = self.current().span;
        self.bump();
        let name = self.expect_name("a constant name after `const`")?;
        if !self.expect_kind(&TokenKind::Equal, "`=` after the constant name") {
            self.skip_to_statement_end();
            return None;
        }
        if matches!(self.current().kind, TokenKind::Text(_)) || self.is_stew_effect_call_start() {
            let span = self.current().span;
            self.error(
                codes::UNSUPPORTED,
                span,
                "string constants are not supported; use `let msg = ...;` with a compile-time value for a compile-time string binding",
            );
            self.skip_to_statement_end();
            return None;
        }
        let Some(value) = self.parse_int_expr() else {
            self.skip_to_statement_end();
            return None;
        };
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the constant declaration");
        Some(ConstDecl {
            name,
            value,
            span: start.join(before_semicolon),
        })
    }

    fn parse_path(&mut self, role: &str) -> Option<Path> {
        let first = self.expect_name(role)?;
        let start = first.span;
        let mut end = first.span;
        let mut segments = vec![first];
        while self.check_kind(&TokenKind::Dot) {
            let dot_span = self.current().span;
            self.bump();
            let Some(segment) = self.expect_name("an identifier after `.`") else {
                self.error(codes::SYNTAX, dot_span, "a path segment must follow `.`");
                break;
            };
            end = segment.span;
            segments.push(segment);
        }
        Some(Path {
            segments,
            span: start.join(end),
        })
    }

    fn parse_function(&mut self) -> Option<FnDecl> {
        let start = self.current().span;
        let public = if self.check_keyword(Keyword::Pub) {
            self.bump();
            if !self.check_keyword(Keyword::Fn) {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "expected `fn` after `pub`");
                self.synchronize_to_block_or_item();
            }
            true
        } else {
            false
        };
        if !self.check_keyword(Keyword::Fn) {
            return None;
        }
        self.bump();
        let name = self.expect_name("a function name after `fn`")?;
        self.expect_kind(&TokenKind::LParen, "`(` after the function name");
        let mut params = Vec::new();
        if !self.check_kind(&TokenKind::RParen) {
            loop {
                let Some(parameter_name) = self.expect_name("a parameter name") else {
                    self.skip_to_closing_paren();
                    break;
                };
                if !self.expect_kind(&TokenKind::Colon, "`:` after the parameter name") {
                    self.skip_to_closing_paren();
                    break;
                }
                let Some((ty, ty_span)) = self.parse_type("a parameter type") else {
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
            let Some((ty, _)) = self.parse_type("a return type after `->`") else {
                self.synchronize_to_block_or_item();
                return None;
            };
            ty
        } else {
            ValueType::Void
        };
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
            name,
            params,
            return_type,
            body,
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
                                self.error(
                                    codes::SYNTAX,
                                    span,
                                    "expected a hook binding after `,`",
                                );
                                return None;
                            }
                            continue;
                        }
                        break;
                    }
                }
                self.expect_kind(&TokenKind::RParen, "`)` after the hook bindings");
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
            stat: stat_spec,
            body,
            span: start.join(end),
        })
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

    fn parse_type(&mut self, role: &str) -> Option<(ValueType, Span)> {
        let name = self.expect_name(role)?;
        let ty = match name.text.as_str() {
            "Int" => ValueType::Int,
            "Void" => ValueType::Void,
            _ => {
                self.error(
                    codes::SYNTAX,
                    name.span,
                    format!("unknown type `{}`; expected `Int` or `Void`", name.text),
                );
                return None;
            }
        };
        Some((ty, name.span))
    }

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

    fn check_unsupported_statement(&self) -> bool {
        matches!(self.current().kind, TokenKind::Keyword(Keyword::Else))
            || self.check_kind(&TokenKind::LBrace)
    }

    fn is_assignment_start(&self) -> bool {
        matches!(self.current().kind, TokenKind::Identifier(_))
            && matches!(
                self.tokens.get(self.position + 1),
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
        if !self.expect_kind(&TokenKind::Equal, "`=` after the variable name") {
            self.skip_to_statement_end();
            return None;
        }
        if matches!(self.current().kind, TokenKind::Text(_)) || self.is_stew_effect_call_start() {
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
        let Some(value) = self.parse_int_expr() else {
            self.skip_to_statement_end();
            return None;
        };
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the let declaration");
        Some(Stmt::Let(LetStmt {
            name,
            value,
            span: start.join(before_semicolon),
        }))
    }

    fn parse_assignment(&mut self) -> Option<AssignStmt> {
        let start = self.current().span;
        let name = self.expect_name("a variable name")?;
        if !self.expect_kind(&TokenKind::Equal, "`=` after the variable name") {
            self.skip_to_statement_end();
            return None;
        }
        let Some(value) = self.parse_int_expr() else {
            self.skip_to_statement_end();
            return None;
        };
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the assignment");
        Some(AssignStmt {
            name,
            value,
            span: start.join(before_semicolon),
        })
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
                bool_value: None,
                span: start.join(self.previous_span()),
            });
        }
        let bool_value = if self.check_keyword(Keyword::True) {
            self.bump();
            Some(true)
        } else if self.check_keyword(Keyword::False) {
            self.bump();
            Some(false)
        } else {
            None
        };
        if let Some(bool_value) = bool_value {
            let before_semicolon = self.previous_span();
            self.expect_semicolon("after the return value");
            return Some(ReturnStmt {
                value: None,
                bool_value: Some(bool_value),
                span: start.join(before_semicolon),
            });
        }
        let Some(value) = self.parse_int_expr() else {
            self.skip_to_statement_end();
            return None;
        };
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the return value");
        Some(ReturnStmt {
            value: Some(value),
            bool_value: None,
            span: start.join(before_semicolon),
        })
    }

    fn parse_execute(&mut self) -> Option<ExecuteStmt> {
        let start = self.current().span;
        self.bump();
        let mut selector = None;
        let mut position = None;
        let mut at = None;
        while !self.check_kind(&TokenKind::LBrace) {
            if self.at_eof() {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "expected `{` after execute clauses");
                return None;
            }
            if self.check_keyword(Keyword::As) {
                self.bump();
                if selector.is_some() {
                    let span = self.current().span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "duplicate `as` clause in execute block",
                    );
                    self.skip_statement();
                    return None;
                }
                let Some(value) = self.parse_selector_value() else {
                    self.skip_statement();
                    return None;
                };
                selector = Some(value);
            } else if self.check_keyword(Keyword::Positioned) {
                self.bump();
                if position.is_some() {
                    let span = self.current().span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "duplicate `positioned` clause in execute block",
                    );
                    self.skip_statement();
                    return None;
                }
                if at.is_some() {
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
                position = Some([
                    coordinates.remove(0),
                    coordinates.remove(0),
                    coordinates.remove(0),
                ]);
            } else if self.check_keyword(Keyword::At) {
                if !self.parse_at_clause(&mut at, position.is_some()) {
                    self.skip_statement();
                    return None;
                }
            } else {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected `as`, `positioned`, `at`, or `{` after `execute`",
                );
                self.skip_statement();
                return None;
            }
        }
        let body = self.parse_block();
        let end = self.previous_span();
        self.expect_semicolon("after the execute block");
        Some(ExecuteStmt {
            selector,
            position,
            at,
            body,
            span: start.join(end),
        })
    }

    fn parse_at_clause(&mut self, at: &mut Option<SelectorValue>, has_position: bool) -> bool {
        self.bump();
        if at.is_some() {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "duplicate `at` clause in execute block",
            );
            return false;
        }
        if has_position {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                "`at` and `positioned` cannot be combined in one execute block",
            );
            return false;
        }
        let Some(value) = self.parse_selector_value() else {
            return false;
        };
        *at = Some(value);
        true
    }

    fn parse_selector_value(&mut self) -> Option<SelectorValue> {
        if self.is_select_call_start() {
            return self.parse_select_call().map(SelectorValue::Select);
        }
        match &self.current().kind {
            TokenKind::Selector(selector) => {
                let value = selector.clone();
                self.bump();
                Some(SelectorValue::Literal(value))
            }
            TokenKind::Keyword(Keyword::SelfValue) => {
                self.bump();
                Some(SelectorValue::Literal("@s".to_owned()))
            }
            TokenKind::Identifier(name) => {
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
            "type" | "tag" => {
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
        let start = self.current().span;
        let negative = self.eat_kind(&TokenKind::Minus);
        let token = self.current().clone();
        let operand = match token.kind {
            TokenKind::Integer(value) => {
                self.bump();
                IntExpr::Literal {
                    value,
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

    #[allow(clippy::too_many_lines)]
    fn parse_condition(&mut self) -> Option<Condition> {
        let start = self.current().span;
        if self.check_keyword(Keyword::True) {
            self.bump();
            return Some(Condition::Bool {
                value: true,
                span: start,
            });
        }
        if self.check_keyword(Keyword::False) {
            self.bump();
            return Some(Condition::Bool {
                value: false,
                span: start,
            });
        }
        if matches!(&self.current().kind, TokenKind::Identifier(name) if name == "piston_pushable")
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::LParen,
                    ..
                })
            )
        {
            return self.parse_piston_pushable_condition();
        }
        if matches!(&self.current().kind, TokenKind::Identifier(name) if name == "potion_can_be_upgraded")
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::LParen,
                    ..
                })
            )
        {
            return self.parse_potion_can_be_upgraded_condition();
        }
        if matches!(&self.current().kind, TokenKind::Identifier(name) if name == "is_treasure_enchantment")
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::LParen,
                    ..
                })
            )
        {
            return self.parse_treasure_enchantment_condition();
        }
        if matches!(&self.current().kind, TokenKind::Identifier(name) if name == "is_repair_material")
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::LParen,
                    ..
                })
            )
        {
            return self.parse_is_repair_material_condition();
        }
        if matches!(&self.current().kind, TokenKind::Identifier(name) if name == "is_arthropod")
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::LParen,
                    ..
                })
            )
        {
            return self.parse_is_arthropod_condition();
        }
        if matches!(&self.current().kind, TokenKind::Identifier(name) if name == "is_profession_workstation")
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::LParen,
                    ..
                })
            )
        {
            return self.parse_is_profession_workstation_condition();
        }
        let left = self.parse_int_expr()?;
        let op = match self.current().kind {
            TokenKind::Lt => CompareOp::Lt,
            TokenKind::Le => CompareOp::Le,
            TokenKind::Gt => CompareOp::Gt,
            TokenKind::Ge => CompareOp::Ge,
            TokenKind::EqEq => CompareOp::Eq,
            TokenKind::NotEq => CompareOp::Ne,
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a comparison operator (`<`, `<=`, `>`, `>=`, `==`, or `!=`)",
                );
                return None;
            }
        };
        self.bump();
        let right = self.parse_int_expr()?;
        let span = start.join(right.span());
        Some(Condition::Compare {
            left,
            op,
            right,
            span,
        })
    }

    fn parse_piston_pushable_condition(&mut self) -> Option<Condition> {
        let callee = self.parse_path("a condition name")?;
        if !self.expect_kind(&TokenKind::LParen, "`(` after piston_pushable") {
            return None;
        }
        let block = match &self.current().kind {
            TokenKind::Text(text) => {
                let block = text.clone();
                self.bump();
                block
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if self.eat_kind(&TokenKind::Colon) {
                    let path = self.expect_name("a block path after `:`")?;
                    format!("{namespace}:{}", path.text)
                } else {
                    namespace
                }
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a block state id such as `minecraft:piston[extended=true]` as a string, or `minecraft:stone`",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the block state id") {
            return None;
        }
        Some(Condition::PistonPushable {
            block,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_potion_can_be_upgraded_condition(&mut self) -> Option<Condition> {
        let callee = self.parse_path("a condition name")?;
        if !self.expect_kind(&TokenKind::LParen, "`(` after potion_can_be_upgraded") {
            return None;
        }
        let effect = self.parse_effect_id("potion effect id")?;
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after potion_can_be_upgraded effect id",
        ) {
            return None;
        }
        Some(Condition::PotionCanBeUpgraded {
            effect,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_treasure_enchantment_condition(&mut self) -> Option<Condition> {
        let callee = self.parse_path("a condition name")?;
        if !self.expect_kind(&TokenKind::LParen, "`(` after is_treasure_enchantment") {
            return None;
        }
        let enchantment = match &self.current().kind {
            TokenKind::Text(text) => {
                let enchantment = text.clone();
                self.bump();
                enchantment
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the enchantment namespace") {
                    return None;
                }
                let path = self.expect_name("an enchantment path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected an enchantment id such as `minecraft:mending` as a string, or a namespaced id",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after is_treasure_enchantment id") {
            return None;
        }
        Some(Condition::TreasureEnchantment {
            enchantment,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_is_repair_material_condition(&mut self) -> Option<Condition> {
        let callee = self.parse_path("a condition name")?;
        if !self.expect_kind(&TokenKind::LParen, "`(` after is_repair_material") {
            return None;
        }
        let item = self.parse_item_id_argument()?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after is_repair_material item id") {
            return None;
        }
        let material = self.parse_item_id_argument()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after is_repair_material arguments") {
            return None;
        }
        Some(Condition::IsRepairMaterial {
            item,
            material,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_is_arthropod_condition(&mut self) -> Option<Condition> {
        let callee = self.parse_path("a condition name")?;
        if !self.expect_kind(&TokenKind::LParen, "`(` after is_arthropod") {
            return None;
        }
        let entity_type = self.parse_item_id_argument()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after is_arthropod entity type") {
            return None;
        }
        Some(Condition::IsArthropod {
            entity_type,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_is_profession_workstation_condition(&mut self) -> Option<Condition> {
        let callee = self.parse_path("a condition name")?;
        if !self.expect_kind(&TokenKind::LParen, "`(` after is_profession_workstation") {
            return None;
        }
        let profession = self.parse_item_id_argument()?;
        if !self.expect_kind(
            &TokenKind::Comma,
            "`,` after is_profession_workstation profession",
        ) {
            return None;
        }
        let block = self.parse_item_id_argument()?;
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after is_profession_workstation arguments",
        ) {
            return None;
        }
        Some(Condition::IsProfessionWorkstation {
            profession,
            block,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_item_id_argument(&mut self) -> Option<String> {
        match &self.current().kind {
            TokenKind::Text(text) => {
                let item = text.clone();
                self.bump();
                Some(item)
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the item namespace") {
                    return None;
                }
                let path = self.expect_name("an item path after `:`")?;
                Some(format!("{namespace}:{}", path.text))
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected an item id such as `minecraft:stone` as a string, or a namespaced id",
                );
                None
            }
        }
    }

    fn parse_await(&mut self) -> Option<AwaitStmt> {
        let start = self.current().span;
        self.bump();
        let Some(callee) = self.parse_path("a function name after `await`") else {
            self.skip_statement();
            return None;
        };
        if !self.expect_kind(&TokenKind::LParen, "`(` after the awaited function") {
            self.skip_statement();
            return None;
        }
        let Some(ticks) = self.parse_int_expr() else {
            self.skip_to_statement_end();
            return None;
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the wait expression") {
            self.skip_to_statement_end();
            return None;
        }
        let before_semicolon = self.previous_span();
        self.expect_semicolon("after the `await` statement");
        Some(AwaitStmt {
            callee,
            ticks,
            span: start.join(before_semicolon),
        })
    }

    fn parse_call_statement(&mut self) -> Option<CallStmt> {
        let start = self.current().span;
        let Some(callee) = self.parse_path("a function name") else {
            self.skip_to_statement_end();
            return None;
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
            let arg_span = self.current().span;
            let value = if self.is_select_call_start() {
                let Some(select) = self.parse_select_call() else {
                    self.skip_to_statement_end();
                    return None;
                };
                CallArgValue::Select(select)
            } else {
                match &self.current().kind {
                    TokenKind::Selector(selector) => {
                        let value = CallArgValue::Selector(selector.clone());
                        self.bump();
                        value
                    }
                    TokenKind::Text(text) => {
                        let text = text.clone();
                        self.bump();
                        let literal = TextExpr::Literal {
                            value: text.clone(),
                            span: arg_span,
                        };
                        if self.check_kind(&TokenKind::Plus) {
                            let Some(expression) = self.finish_text_expr(literal) else {
                                self.skip_to_statement_end();
                                return None;
                            };
                            CallArgValue::TextExpr(expression)
                        } else {
                            CallArgValue::Text(text)
                        }
                    }
                    TokenKind::Keyword(Keyword::SelfValue) => {
                        self.bump();
                        CallArgValue::SelfValue
                    }
                    _ => {
                        let Some(expression) = self.parse_int_expr() else {
                            self.skip_to_statement_end();
                            return None;
                        };
                        CallArgValue::Int(expression)
                    }
                }
            };
            args.push(CallArg {
                value,
                span: arg_span,
            });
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
            args,
            span: start.join(before_semicolon),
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
        if let TokenKind::Text(text) = &self.current().kind {
            let value = text.clone();
            self.bump();
            return Some(TextExpr::Literal { value, span: start });
        }
        if self.is_stew_effect_call_start() {
            return self.parse_stew_effect_text();
        }
        let value = self.parse_term()?;
        let span = start.join(value.span());
        Some(TextExpr::Interpolate {
            value: Box::new(value),
            span,
        })
    }

    fn is_stew_effect_call_start(&self) -> bool {
        matches!(&self.current().kind, TokenKind::Identifier(name) if name == "suspicious_stew_effect")
            && matches!(
                self.tokens.get(self.position + 1),
                Some(Token {
                    kind: TokenKind::LParen,
                    ..
                })
            )
    }

    fn parse_stew_effect_text(&mut self) -> Option<TextExpr> {
        let callee = self.parse_path("a text function name")?;
        if !self.expect_kind(&TokenKind::LParen, "`(` after suspicious_stew_effect") {
            return None;
        }
        let flower = match &self.current().kind {
            TokenKind::Text(text) => {
                let flower = text.clone();
                self.bump();
                flower
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the flower namespace") {
                    return None;
                }
                let path = self.expect_name("a flower item path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a flower item id or string literal",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the flower item id") {
            return None;
        }
        Some(TextExpr::SuspiciousStewEffect {
            flower,
            span: callee.span.join(self.previous_span()),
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
        let mut left = self.parse_factor()?;
        loop {
            let operator = match self.current().kind {
                TokenKind::Star => IntOp::Mul,
                TokenKind::Slash => IntOp::Div,
                TokenKind::Percent => IntOp::Rem,
                _ => break,
            };
            self.bump();
            let right = self.parse_factor()?;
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

    // The explicit per-expression arms are kept together for readability.
    #[allow(clippy::too_many_lines)]
    fn parse_factor(&mut self) -> Option<IntExpr> {
        let token = self.current().clone();
        match token.kind {
            TokenKind::Integer(value) => {
                self.bump();
                Some(IntExpr::Literal {
                    value,
                    span: token.span,
                })
            }
            TokenKind::Minus => {
                self.bump();
                let operand = self.parse_factor()?;
                let span = token.span.join(operand.span());
                Some(IntExpr::Neg {
                    operand: Box::new(operand),
                    span,
                })
            }
            TokenKind::LParen => {
                self.bump();
                let inner = self.parse_int_expr()?;
                if !self.expect_kind(&TokenKind::RParen, "`)` after the expression") {
                    return None;
                }
                let span = token.span.join(self.previous_span());
                Some(IntExpr::Group {
                    inner: Box::new(inner),
                    span,
                })
            }
            TokenKind::Identifier(_) => {
                let callee = self.parse_path("a constant or function name")?;
                if !self.eat_kind(&TokenKind::LParen) {
                    return Some(IntExpr::Constant(callee));
                }
                if callee.joined() == "gossip" {
                    return self.parse_gossip_expression(&callee);
                }
                if callee.joined() == "allay_duplication_cooldown" {
                    return self.parse_allay_duplication_cooldown(&callee);
                }
                if callee.joined() == "villager_restocks_today" {
                    return self.parse_villager_restocks_today(&callee);
                }
                if callee.joined() == "entity_nbt_int" {
                    return self.parse_entity_nbt_int(&callee);
                }
                if callee.joined() == "vibration_frequency" {
                    return self.parse_vibration_frequency(&callee);
                }
                if callee.joined() == "enchantability" {
                    return self.parse_enchantability(&callee);
                }
                if callee.joined() == "max_durability" {
                    return self.parse_max_durability(&callee);
                }
                if callee.joined() == "fuel_burn_time" {
                    return self.parse_fuel_burn_time(&callee);
                }
                if callee.joined() == "instant_effect_delta" {
                    return self.parse_instant_effect_delta(&callee);
                }
                if callee.joined() == "compost_chance" {
                    return self.parse_compost_chance(&callee);
                }
                if callee.joined() == "weighted_plate_signal" {
                    return self.parse_weighted_plate_signal(&callee);
                }
                if callee.joined() == "required_slots" {
                    return self.parse_required_slots(&callee);
                }
                if callee.joined() == "natural_regen_interval" {
                    return self.parse_natural_regen_interval(&callee);
                }
                if callee.joined() == "fluid_tick_delay" {
                    return self.parse_fluid_tick_delay(&callee);
                }
                if callee.joined() == "llama_storage_slots" {
                    return self.parse_llama_storage_slots(&callee);
                }
                if callee.joined() == "food_nutrition" {
                    return self.parse_food_nutrition(&callee);
                }
                if callee.joined() == "max_enchantment_level" {
                    return self.parse_max_enchantment_level(&callee);
                }
                if callee.joined() == "map_scale_span" {
                    return self.parse_map_scale_span(&callee);
                }
                if callee.joined() == "blaze_powder_needed" {
                    return self.parse_blaze_powder_needed(&callee);
                }
                if callee.joined() == "nether_scaled_coordinate" {
                    return self.parse_nether_scaled_coordinate(&callee);
                }
                if callee.joined() == "brewable_potion_duration" {
                    return self.parse_brewable_potion_duration(&callee);
                }
                if callee.joined() == "max_stack_size" {
                    return self.parse_max_stack_size(&callee);
                }
                if callee.joined() == "mending_xp_cost" {
                    return self.parse_mending_xp_cost(&callee);
                }
                if callee.joined() == "tool_tier_level" {
                    return self.parse_tool_tier_level(&callee);
                }
                if callee.joined() == "moon_phase" {
                    return self.parse_moon_phase(&callee);
                }
                if callee.joined() == "totem_effect_duration" {
                    return self.parse_totem_effect_duration(&callee);
                }
                if callee.joined() == "sleepers_needed" {
                    return self.parse_sleepers_needed(&callee);
                }
                if callee.joined() == "anvil_material_repair" {
                    return self.parse_anvil_material_repair(&callee);
                }
                if callee.joined() == "xp_dropped_on_death" {
                    return self.parse_xp_dropped_on_death(&callee);
                }
                if callee.joined() == "anvil_prior_work_penalty" {
                    return self.parse_anvil_prior_work_penalty(&callee);
                }
                if callee.joined() == "grindstone_durability" {
                    return self.parse_grindstone_durability(&callee);
                }
                if callee.joined() == "enchanting_power" {
                    return self.parse_enchanting_power(&callee);
                }
                if callee.joined() == "beacon_level" {
                    return self.parse_beacon_level(&callee);
                }
                if callee.joined() == "storage_signal" {
                    return self.parse_storage_signal(&callee);
                }
                if callee.joined() == "villager_level" {
                    return self.parse_villager_level(&callee);
                }
                if callee.joined() == "effect_interval" {
                    return self.parse_effect_interval(&callee);
                }
                if callee.joined() == "total_xp_for_level" {
                    return self.parse_total_xp_for_level(&callee);
                }
                let mut args = Vec::new();
                if !self.check_kind(&TokenKind::RParen) {
                    loop {
                        let argument = self.parse_int_expr()?;
                        args.push(argument);
                        if self.eat_kind(&TokenKind::Comma) {
                            continue;
                        }
                        break;
                    }
                }
                if !self.expect_kind(&TokenKind::RParen, "`)` after the call arguments") {
                    return None;
                }
                let span = callee.span.join(self.previous_span());
                Some(IntExpr::Call { callee, args, span })
            }
            TokenKind::Eof => {
                self.error(codes::SYNTAX, token.span, "expected an integer expression");
                None
            }
            _ => {
                self.error(
                    codes::SYNTAX,
                    token.span,
                    "expected an integer literal, constant, or parenthesized expression",
                );
                None
            }
        }
    }

    fn parse_gossip_expression(&mut self, callee: &Path) -> Option<IntExpr> {
        let Some(villager) = self.parse_selector_value() else {
            self.skip_to_closing_paren();
            return None;
        };
        if !self.expect_kind(&TokenKind::Comma, "`,` after the villager selector") {
            self.skip_to_closing_paren();
            return None;
        }
        let Some(player) = self.parse_selector_value() else {
            self.skip_to_closing_paren();
            return None;
        };
        if !self.expect_kind(&TokenKind::Comma, "`,` after the player selector") {
            self.skip_to_closing_paren();
            return None;
        }
        let kind = if let TokenKind::Identifier(name) = &self.current().kind {
            let kind = match name.as_str() {
                "major_positive" => GossipKind::MajorPositive,
                "minor_positive" => GossipKind::MinorPositive,
                "minor_negative" => GossipKind::MinorNegative,
                "major_negative" => GossipKind::MajorNegative,
                "trading" => GossipKind::Trading,
                _ => {
                    let span = self.current().span;
                    self.error(
                        codes::SYNTAX,
                        span,
                        "expected a gossip kind: major_positive, minor_positive, minor_negative, major_negative, or trading",
                    );
                    self.skip_to_closing_paren();
                    return None;
                }
            };
            self.bump();
            kind
        } else {
            let span = self.current().span;
            self.error(codes::SYNTAX, span, "expected a gossip kind identifier");
            self.skip_to_closing_paren();
            return None;
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the gossip arguments") {
            return None;
        }
        let span = callee.span.join(self.previous_span());
        Some(IntExpr::Gossip(Box::new(GossipExpr {
            villager,
            player,
            kind,
            span,
        })))
    }

    fn parse_allay_duplication_cooldown(&mut self, callee: &Path) -> Option<IntExpr> {
        let Some(selector) = self.parse_selector_value() else {
            self.skip_to_closing_paren();
            return None;
        };
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after allay_duplication_cooldown selector",
        ) {
            return None;
        }
        Some(IntExpr::AllayDuplicationCooldown(Box::new(
            AllayDuplicationCooldownExpr {
                selector,
                span: callee.span.join(self.previous_span()),
            },
        )))
    }

    fn parse_villager_restocks_today(&mut self, callee: &Path) -> Option<IntExpr> {
        let Some(selector) = self.parse_selector_value() else {
            self.skip_to_closing_paren();
            return None;
        };
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after villager_restocks_today selector",
        ) {
            return None;
        }
        Some(IntExpr::VillagerRestocksToday(Box::new(
            VillagerRestocksTodayExpr {
                selector,
                span: callee.span.join(self.previous_span()),
            },
        )))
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

    fn parse_vibration_frequency(&mut self, callee: &Path) -> Option<IntExpr> {
        let event = match &self.current().kind {
            TokenKind::Text(text) => {
                let event = text.clone();
                self.bump();
                event
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the game event namespace") {
                    return None;
                }
                let path = self.expect_name("a game event path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a vanilla game event id such as `minecraft:block_destroy` or a string literal",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the game event id") {
            return None;
        }
        let span = callee.span.join(self.previous_span());
        Some(IntExpr::VibrationFrequency { event, span })
    }

    fn parse_enchantability(&mut self, callee: &Path) -> Option<IntExpr> {
        let item = match &self.current().kind {
            TokenKind::Text(text) => {
                let item = text.clone();
                self.bump();
                item
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the item namespace") {
                    return None;
                }
                let path = self.expect_name("an item path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(codes::SYNTAX, span, "expected a vanilla item id such as `minecraft:golden_helmet` or a string literal");
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the item id") {
            return None;
        }
        Some(IntExpr::Enchantability {
            item,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_max_durability(&mut self, callee: &Path) -> Option<IntExpr> {
        let item = match &self.current().kind {
            TokenKind::Text(text) => {
                let item = text.clone();
                self.bump();
                item
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the item namespace") {
                    return None;
                }
                let path = self.expect_name("an item path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a vanilla item id or string literal",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the item id") {
            return None;
        }
        Some(IntExpr::MaxDurability {
            item,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_fuel_burn_time(&mut self, callee: &Path) -> Option<IntExpr> {
        let item = match &self.current().kind {
            TokenKind::Text(text) => {
                let item = text.clone();
                self.bump();
                item
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the item namespace") {
                    return None;
                }
                let path = self.expect_name("an item path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a vanilla item id or string literal",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the item id") {
            return None;
        }
        Some(IntExpr::FuelBurnTime {
            item,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_instant_effect_delta(&mut self, callee: &Path) -> Option<IntExpr> {
        let effect = self.parse_effect_id("instant effect id")?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after the effect id") {
            return None;
        }
        let amplifier = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::Comma,
            "`,` after instant_effect_delta amplifier",
        ) {
            return None;
        }
        let undead = if self.check_keyword(Keyword::True) {
            self.bump();
            true
        } else if self.check_keyword(Keyword::False) {
            self.bump();
            false
        } else {
            let span = self.current().span;
            self.error(codes::SYNTAX, span, "expected `true` or `false`");
            return None;
        };
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after instant_effect_delta arguments",
        ) {
            return None;
        }
        Some(IntExpr::InstantEffectDelta {
            effect,
            amplifier: Box::new(amplifier),
            undead,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_compost_chance(&mut self, callee: &Path) -> Option<IntExpr> {
        let item = match &self.current().kind {
            TokenKind::Text(text) => {
                let item = text.clone();
                self.bump();
                item
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the item namespace") {
                    return None;
                }
                let path = self.expect_name("an item path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a vanilla item id or string literal",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the item id") {
            return None;
        }
        Some(IntExpr::CompostChance {
            item,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_weighted_plate_signal(&mut self, callee: &Path) -> Option<IntExpr> {
        let count = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after weighted_plate_signal count") {
            return None;
        }
        let heavy = if self.check_keyword(Keyword::True) {
            self.bump();
            true
        } else if self.check_keyword(Keyword::False) {
            self.bump();
            false
        } else {
            let span = self.current().span;
            self.error(codes::SYNTAX, span, "expected `true` or `false`");
            return None;
        };
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after weighted_plate_signal arguments",
        ) {
            return None;
        }
        Some(IntExpr::WeightedPlateSignal {
            count: Box::new(count),
            heavy,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_required_slots(&mut self, callee: &Path) -> Option<IntExpr> {
        let item = match &self.current().kind {
            TokenKind::Text(text) => {
                let item = text.clone();
                self.bump();
                item
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the item namespace") {
                    return None;
                }
                let path = self.expect_name("an item path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a vanilla item id or string literal",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::Comma, "`,` after the item id") {
            return None;
        }
        let amount = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after required_slots arguments") {
            return None;
        }
        Some(IntExpr::RequiredSlots {
            item,
            amount: Box::new(amount),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_natural_regen_interval(&mut self, callee: &Path) -> Option<IntExpr> {
        let food_level = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::Comma,
            "`,` after natural_regen_interval food_level",
        ) {
            return None;
        }
        let has_saturation = self.parse_bool_literal("has_saturation")?;
        if !self.expect_kind(
            &TokenKind::Comma,
            "`,` after natural_regen_interval has_saturation",
        ) {
            return None;
        }
        let is_hurt = self.parse_bool_literal("is_hurt")?;
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after natural_regen_interval arguments",
        ) {
            return None;
        }
        Some(IntExpr::NaturalRegenInterval {
            food_level: Box::new(food_level),
            has_saturation,
            is_hurt,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_bool_literal(&mut self, role: &str) -> Option<bool> {
        if self.check_keyword(Keyword::True) {
            self.bump();
            Some(true)
        } else if self.check_keyword(Keyword::False) {
            self.bump();
            Some(false)
        } else {
            let span = self.current().span;
            self.error(
                codes::SYNTAX,
                span,
                format!("expected `true` or `false` for {role}"),
            );
            None
        }
    }

    fn parse_fluid_tick_delay(&mut self, callee: &Path) -> Option<IntExpr> {
        let fluid = self.parse_effect_id("fluid id")?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after the fluid id") {
            return None;
        }
        let dimension = self.parse_effect_id("dimension id")?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after fluid_tick_delay arguments") {
            return None;
        }
        Some(IntExpr::FluidTickDelay {
            fluid,
            dimension,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_llama_storage_slots(&mut self, callee: &Path) -> Option<IntExpr> {
        let strength = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after llama_storage_slots strength") {
            return None;
        }
        Some(IntExpr::LlamaStorageSlots {
            strength: Box::new(strength),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_food_nutrition(&mut self, callee: &Path) -> Option<IntExpr> {
        let item = match &self.current().kind {
            TokenKind::Text(text) => {
                let item = text.clone();
                self.bump();
                item
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the item namespace") {
                    return None;
                }
                let path = self.expect_name("an item path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a vanilla item id or string literal",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the item id") {
            return None;
        }
        Some(IntExpr::FoodNutrition {
            item,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_max_enchantment_level(&mut self, callee: &Path) -> Option<IntExpr> {
        let enchantment = match &self.current().kind {
            TokenKind::Text(text) => {
                let enchantment = text.clone();
                self.bump();
                enchantment
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the enchantment namespace") {
                    return None;
                }
                let path = self.expect_name("an enchantment path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected an enchantment id or string literal",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after the enchantment id") {
            return None;
        }
        Some(IntExpr::MaxEnchantmentLevel {
            enchantment,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_map_scale_span(&mut self, callee: &Path) -> Option<IntExpr> {
        let scale = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after map_scale_span scale") {
            return None;
        }
        Some(IntExpr::MapScaleSpan {
            scale: Box::new(scale),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_blaze_powder_needed(&mut self, callee: &Path) -> Option<IntExpr> {
        let brew_rounds = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after blaze_powder_needed brew_rounds",
        ) {
            return None;
        }
        Some(IntExpr::BlazePowderNeeded {
            brew_rounds: Box::new(brew_rounds),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_nether_scaled_coordinate(&mut self, callee: &Path) -> Option<IntExpr> {
        let coordinate = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::Comma,
            "`,` after nether_scaled_coordinate coordinate",
        ) {
            return None;
        }
        let to_nether = self.parse_bool_literal("to_nether")?;
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after nether_scaled_coordinate arguments",
        ) {
            return None;
        }
        Some(IntExpr::NetherScaledCoordinate {
            coordinate: Box::new(coordinate),
            to_nether,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_brewable_potion_duration(&mut self, callee: &Path) -> Option<IntExpr> {
        let effect = self.parse_effect_id("potion effect id")?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after brewable_potion_duration id") {
            return None;
        }
        Some(IntExpr::BrewablePotionDuration {
            effect,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_max_stack_size(&mut self, callee: &Path) -> Option<IntExpr> {
        let item = match &self.current().kind {
            TokenKind::Text(text) => {
                let item = text.clone();
                self.bump();
                item
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the item namespace") {
                    return None;
                }
                let path = self.expect_name("an item path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected an item id such as `minecraft:stone` as a string, or a namespaced id",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::RParen, "`)` after max_stack_size item id") {
            return None;
        }
        Some(IntExpr::MaxStackSize {
            item,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_mending_xp_cost(&mut self, callee: &Path) -> Option<IntExpr> {
        let durability_missing = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after mending_xp_cost durability_missing",
        ) {
            return None;
        }
        Some(IntExpr::MendingXpCost {
            durability_missing: Box::new(durability_missing),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_tool_tier_level(&mut self, callee: &Path) -> Option<IntExpr> {
        let item = self.parse_item_id_argument()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after tool_tier_level item id") {
            return None;
        }
        Some(IntExpr::ToolTierLevel {
            item,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_moon_phase(&mut self, callee: &Path) -> Option<IntExpr> {
        let day_index = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after moon_phase day_index") {
            return None;
        }
        Some(IntExpr::MoonPhase {
            day_index: Box::new(day_index),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_totem_effect_duration(&mut self, callee: &Path) -> Option<IntExpr> {
        let effect = self.parse_effect_id("status effect id")?;
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after totem_effect_duration effect id",
        ) {
            return None;
        }
        Some(IntExpr::TotemEffectDuration {
            effect,
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_sleepers_needed(&mut self, callee: &Path) -> Option<IntExpr> {
        let player_count = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after sleepers_needed player_count") {
            return None;
        }
        let percentage = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after sleepers_needed arguments") {
            return None;
        }
        Some(IntExpr::SleepersNeeded {
            player_count: Box::new(player_count),
            percentage: Box::new(percentage),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_anvil_material_repair(&mut self, callee: &Path) -> Option<IntExpr> {
        let max_damage = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::Comma,
            "`,` after anvil_material_repair max_damage",
        ) {
            return None;
        }
        let damage = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after anvil_material_repair damage") {
            return None;
        }
        let materials = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after anvil_material_repair arguments",
        ) {
            return None;
        }
        Some(IntExpr::AnvilMaterialRepair {
            max_damage: Box::new(max_damage),
            damage: Box::new(damage),
            materials: Box::new(materials),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_xp_dropped_on_death(&mut self, callee: &Path) -> Option<IntExpr> {
        let level = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after xp_dropped_on_death level") {
            return None;
        }
        Some(IntExpr::XpDroppedOnDeath {
            level: Box::new(level),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_anvil_prior_work_penalty(&mut self, callee: &Path) -> Option<IntExpr> {
        let operations = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after anvil_prior_work_penalty operations",
        ) {
            return None;
        }
        Some(IntExpr::AnvilPriorWorkPenalty {
            operations: Box::new(operations),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_grindstone_durability(&mut self, callee: &Path) -> Option<IntExpr> {
        let max_damage = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after grindstone max damage") {
            return None;
        }
        let remaining_a = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after grindstone remaining_a") {
            return None;
        }
        let remaining_b = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after grindstone_durability arguments",
        ) {
            return None;
        }
        Some(IntExpr::GrindstoneDurability {
            max_damage: Box::new(max_damage),
            remaining_a: Box::new(remaining_a),
            remaining_b: Box::new(remaining_b),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_effect_id(&mut self, role: &str) -> Option<String> {
        match &self.current().kind {
            TokenKind::Text(text) => {
                let effect = text.clone();
                self.bump();
                Some(effect)
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the effect namespace") {
                    return None;
                }
                let path = self.expect_name(role)?;
                Some(format!("{namespace}:{}", path.text))
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a status effect id or string literal",
                );
                None
            }
        }
    }

    fn parse_enchanting_power(&mut self, callee: &Path) -> Option<IntExpr> {
        let x = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::Comma,
            "`,` after the enchantment table x coordinate",
        ) {
            return None;
        }
        let y = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::Comma,
            "`,` after the enchantment table y coordinate",
        ) {
            return None;
        }
        let z = self.parse_int_expr()?;
        if !self.expect_kind(
            &TokenKind::RParen,
            "`)` after the enchantment table coordinates",
        ) {
            return None;
        }
        let span = callee.span.join(self.previous_span());
        Some(IntExpr::EnchantingPower {
            x: Box::new(x),
            y: Box::new(y),
            z: Box::new(z),
            span,
        })
    }

    fn parse_beacon_level(&mut self, callee: &Path) -> Option<IntExpr> {
        let x = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after the beacon x coordinate") {
            return None;
        }
        let y = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after the beacon y coordinate") {
            return None;
        }
        let z = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after the beacon coordinates") {
            return None;
        }
        let span = callee.span.join(self.previous_span());
        Some(IntExpr::BeaconLevel {
            x: Box::new(x),
            y: Box::new(y),
            z: Box::new(z),
            span,
        })
    }

    fn parse_storage_signal(&mut self, callee: &Path) -> Option<IntExpr> {
        let x = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after the container x coordinate") {
            return None;
        }
        let y = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::Comma, "`,` after the container y coordinate") {
            return None;
        }
        let z = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after the container coordinates") {
            return None;
        }
        Some(IntExpr::StorageSignal {
            x: Box::new(x),
            y: Box::new(y),
            z: Box::new(z),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_villager_level(&mut self, callee: &Path) -> Option<IntExpr> {
        let xp = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after villager_level xp") {
            return None;
        }
        Some(IntExpr::VillagerLevel {
            xp: Box::new(xp),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_effect_interval(&mut self, callee: &Path) -> Option<IntExpr> {
        let effect = match &self.current().kind {
            TokenKind::Text(text) => {
                let effect = text.clone();
                self.bump();
                effect
            }
            TokenKind::Identifier(namespace) => {
                let namespace = namespace.clone();
                self.bump();
                if !self.expect_kind(&TokenKind::Colon, "`:` after the effect namespace") {
                    return None;
                }
                let path = self.expect_name("an effect path after `:`")?;
                format!("{namespace}:{}", path.text)
            }
            _ => {
                let span = self.current().span;
                self.error(
                    codes::SYNTAX,
                    span,
                    "expected a status effect id or string literal",
                );
                return None;
            }
        };
        if !self.expect_kind(&TokenKind::Comma, "`,` after the effect id") {
            return None;
        }
        let amplifier = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after effect_interval arguments") {
            return None;
        }
        Some(IntExpr::EffectInterval {
            effect,
            amplifier: Box::new(amplifier),
            span: callee.span.join(self.previous_span()),
        })
    }

    fn parse_total_xp_for_level(&mut self, callee: &Path) -> Option<IntExpr> {
        let level = self.parse_int_expr()?;
        if !self.expect_kind(&TokenKind::RParen, "`)` after total_xp_for_level level") {
            return None;
        }
        Some(IntExpr::TotalXpForLevel {
            level: Box::new(level),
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
        | PredicateExpr::Score { span, .. }
        | PredicateExpr::And { span, .. } => *span,
    }
}

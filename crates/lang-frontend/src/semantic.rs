//! Name resolution, type checks, and compile-time evaluation for v0.1.

use crate::ast::{
    AwaitStmt, CallArgValue, CallStmt, FnDecl, IntExpr, IntOp, Name, Path, Program, Stmt,
};
use crate::diagnostic::{Diagnostic, codes};
use crate::span::Span;
use std::collections::BTreeSet;

/// A fully checked v0.1 program.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedProgram {
    /// Validated data-pack namespace.
    pub namespace: String,
    /// Main function statements in source order.
    pub statements: Vec<AnalyzedStmt>,
}

/// A checked statement with compile-time choices resolved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalyzedStmt {
    /// `tellraw <selector> <json text>;`
    Tellraw {
        /// Selector literal without arguments.
        selector: String,
        /// Decoded plain text.
        text: String,
        /// Source span.
        span: Span,
    },
    /// Verbatim single-line Minecraft command.
    Raw {
        /// Trimmed command text.
        command: String,
        /// Source span.
        span: Span,
    },
    /// Suspend the main coroutine for a compile-time number of ticks.
    Wait {
        /// Tick count in `1..=1_000_000`.
        ticks: u32,
        /// Source span.
        span: Span,
    },
}

impl AnalyzedStmt {
    /// Returns the source span of the statement.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Tellraw { span, .. } | Self::Raw { span, .. } | Self::Wait { span, .. } => *span,
        }
    }
}

/// Result of semantic analysis.
#[derive(Clone, Debug, Default)]
pub struct AnalyzeOutput {
    /// Present only when there are no diagnostics.
    pub analyzed: Option<AnalyzedProgram>,
    /// Semantic errors in source order.
    pub diagnostics: Vec<Diagnostic>,
}

/// Checks a parsed v0.1 program.
#[must_use]
pub fn analyze(program: &Program) -> AnalyzeOutput {
    let mut analyzer = Analyzer::new();
    analyzer.run(program)
}

struct Analyzer {
    imports: BTreeSet<String>,
    diagnostics: Vec<Diagnostic>,
}

impl Analyzer {
    const fn new() -> Self {
        Self {
            imports: BTreeSet::new(),
            diagnostics: Vec::new(),
        }
    }

    fn error(
        &mut self,
        code: &'static str,
        phase: &'static str,
        span: Span,
        message: impl Into<String>,
    ) {
        self.diagnostics
            .push(Diagnostic::error(code, phase, span, message));
    }

    fn run(&mut self, program: &Program) -> AnalyzeOutput {
        let namespace = self.check_namespace(program.namespace.as_ref());
        self.collect_imports(program);
        let main = self.find_main(&program.functions, program.namespace.as_ref());
        let mut statements = Vec::new();
        if let Some(main) = main {
            for statement in &main.body.statements {
                match statement {
                    Stmt::Await(await_statement) => {
                        if let Some(checked) = self.check_await(await_statement) {
                            statements.push(checked);
                        }
                    }
                    Stmt::Call(call) => {
                        if let Some(checked) = self.check_call(call) {
                            statements.push(checked);
                        }
                    }
                }
            }
        }
        let analyzed = if self.diagnostics.is_empty() {
            namespace.map(|namespace| AnalyzedProgram {
                namespace,
                statements,
            })
        } else {
            None
        };
        AnalyzeOutput {
            analyzed,
            diagnostics: std::mem::take(&mut self.diagnostics),
        }
    }

    fn check_namespace(&mut self, declaration: Option<&Name>) -> Option<String> {
        let name = declaration?;
        let text = &name.text;
        let mut characters = text.chars();
        let valid_start = characters
            .next()
            .is_some_and(|character| character.is_ascii_lowercase() || character == '_');
        let valid_rest = characters.all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || character == '_'
                || character == '-'
        });
        let reserved =
            matches!(text.as_str(), "std" | "minecraft" | "bs") || text.starts_with("__bs");
        if !valid_start || !valid_rest || reserved {
            let message = if reserved {
                format!("namespace `{text}` is reserved")
            } else {
                format!("invalid namespace `{text}`")
            };
            let diagnostic =
                Diagnostic::error(codes::INVALID_NAMESPACE, "name", name.span, message).with_note(
                    "use lowercase ASCII letters, digits, `_`, or `-`; start with a letter or `_`",
                );
            self.diagnostics.push(diagnostic);
            return None;
        }
        Some(text.clone())
    }

    fn collect_imports(&mut self, program: &Program) {
        for declaration in &program.uses {
            let path = declaration.path.joined();
            let module = if path == "std.time" || path == "std.exe" {
                Some(path.clone())
            } else {
                None
            };
            let Some(module) = module else {
                let diagnostic = Diagnostic::error(
                    codes::UNKNOWN_IMPORT,
                    "name",
                    declaration.span,
                    format!("module `{path}` is not available in v0.1"),
                )
                .with_note("v0.1 provides `std.time` and `std.exe`");
                self.diagnostics.push(diagnostic);
                continue;
            };
            if !self.imports.insert(module.clone()) {
                self.error(
                    codes::DUPLICATE_IMPORT,
                    "name",
                    declaration.span,
                    format!("duplicate import of `{module}`"),
                );
            }
        }
    }

    fn find_main<'program>(
        &mut self,
        functions: &'program [FnDecl],
        namespace: Option<&Name>,
    ) -> Option<&'program FnDecl> {
        let mut main = None;
        for function in functions {
            if function.name.text == "main" {
                if main.is_some() {
                    self.error(
                        codes::ONLY_MAIN,
                        "name",
                        function.name.span,
                        "only one `fn main()` is allowed",
                    );
                } else {
                    main = Some(function);
                }
            } else {
                self.error(
                    codes::ONLY_MAIN,
                    "name",
                    function.name.span,
                    format!(
                        "only `fn main()` is supported in v0.1; found `{}`",
                        function.name.text
                    ),
                );
            }
        }
        if main.is_none() {
            let span = namespace.map_or_else(Span::default, |name| name.span);
            self.error(
                codes::ONLY_MAIN,
                "name",
                span,
                "missing `fn main()` entry function",
            );
        }
        main
    }

    fn check_await(&mut self, statement: &AwaitStmt) -> Option<AnalyzedStmt> {
        match self.resolve_builtin(&statement.callee) {
            Some(Builtin::Wait) => {}
            Some(Builtin::Tellraw | Builtin::Raw) => {
                self.error(
                    codes::INVALID_AWAIT,
                    "type",
                    statement.callee.span,
                    "only `wait` can be awaited in v0.1",
                );
                return None;
            }
            None => return None,
        }
        let value = self.evaluate(&statement.ticks)?;
        if !(1..=1_000_000).contains(&value) {
            self.error(
                codes::WAIT_RANGE,
                "const",
                statement.ticks.span(),
                "wait ticks must be an integer from 1 through 1,000,000",
            );
            return None;
        }
        Some(AnalyzedStmt::Wait {
            ticks: u32::try_from(value).unwrap_or(1),
            span: statement.span,
        })
    }

    fn check_call(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        let builtin = self.resolve_builtin(&statement.callee)?;
        match builtin {
            Builtin::Wait => {
                self.error(
                    codes::INVALID_CALL,
                    "type",
                    statement.callee.span,
                    "`wait` must be used as `await wait(...)`",
                );
                None
            }
            Builtin::Tellraw => self.check_tellraw(statement),
            Builtin::Raw => self.check_raw(statement),
        }
    }

    fn check_tellraw(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 2 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`tellraw` expects two arguments: a selector and a string literal",
            );
            return None;
        }
        let selector = match &statement.args[0].value {
            CallArgValue::Selector(selector) => selector.clone(),
            CallArgValue::Text(_) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    statement.args[0].span,
                    "the first argument to `tellraw` must be a selector literal",
                );
                return None;
            }
        };
        let text = match &statement.args[1].value {
            CallArgValue::Text(text) => text.clone(),
            CallArgValue::Selector(_) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    statement.args[1].span,
                    "the second argument to `tellraw` must be a string literal",
                );
                return None;
            }
        };
        Some(AnalyzedStmt::Tellraw {
            selector,
            text,
            span: statement.span,
        })
    }

    fn check_raw(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 1 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`raw` expects one string literal argument",
            );
            return None;
        }
        let CallArgValue::Text(text) = &statement.args[0].value else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                statement.args[0].span,
                "the argument to `raw` must be a string literal",
            );
            return None;
        };
        match validate_raw_command(text) {
            Ok(command) => Some(AnalyzedStmt::Raw {
                command,
                span: statement.span,
            }),
            Err(message) => {
                self.error(codes::INVALID_RAW, "type", statement.args[0].span, message);
                None
            }
        }
    }

    fn resolve_builtin(&mut self, path: &Path) -> Option<Builtin> {
        let segments: Vec<&str> = path
            .segments
            .iter()
            .map(|name| name.text.as_str())
            .collect();
        let resolved = match segments.as_slice() {
            ["tellraw"] if self.imports.contains("std.exe") => Some(Builtin::Tellraw),
            ["raw"] if self.imports.contains("std.exe") => Some(Builtin::Raw),
            ["wait"] if self.imports.contains("std.time") => Some(Builtin::Wait),
            ["std", "exe", "tellraw"] => Some(Builtin::Tellraw),
            ["std", "exe", "raw"] => Some(Builtin::Raw),
            ["std", "time", "wait"] => Some(Builtin::Wait),
            _ => None,
        };
        if resolved.is_some() {
            return resolved;
        }
        let joined = path.joined();
        if Self::builtin_is_known(path) {
            let module = match segments.as_slice() {
                ["tellraw" | "raw"] => "std.exe",
                ["wait"] => "std.time",
                _ => "the matching std module",
            };
            let diagnostic = Diagnostic::error(
                codes::UNKNOWN_CALL,
                "name",
                path.span,
                format!("`{joined}` is not available here"),
            )
            .with_note(format!(
                "import `{module}` with `use` or use the fully qualified name"
            ));
            self.diagnostics.push(diagnostic);
        } else {
            let diagnostic = Diagnostic::error(
                codes::UNKNOWN_CALL,
                "name",
                path.span,
                format!("unknown command function `{joined}`"),
            )
            .with_note("v0.1 provides `std.exe.tellraw`, `std.exe.raw`, and `std.time.wait`");
            self.diagnostics.push(diagnostic);
        }
        None
    }

    fn builtin_is_known(path: &Path) -> bool {
        let segments: Vec<&str> = path
            .segments
            .iter()
            .map(|name| name.text.as_str())
            .collect();
        matches!(
            segments.as_slice(),
            ["tellraw" | "raw" | "wait"]
                | ["std", "exe", "tellraw" | "raw"]
                | ["std", "time", "wait"]
        )
    }

    fn evaluate(&mut self, expression: &IntExpr) -> Option<i32> {
        match expression {
            IntExpr::Literal { value, .. } => Some(*value),
            IntExpr::Constant(path) => self.resolve_constant(path),
            IntExpr::Neg { operand, .. } => self.evaluate(operand).map(i32::wrapping_neg),
            IntExpr::Group { inner, .. } => self.evaluate(inner),
            IntExpr::Binary {
                op,
                left,
                right,
                span,
            } => {
                let left_value = self.evaluate(left)?;
                let right_value = self.evaluate(right)?;
                match op {
                    IntOp::Add => Some(left_value.wrapping_add(right_value)),
                    IntOp::Sub => Some(left_value.wrapping_sub(right_value)),
                    IntOp::Mul => Some(left_value.wrapping_mul(right_value)),
                    IntOp::Div => {
                        if right_value == 0 {
                            self.error(
                                codes::DIVISION_BY_ZERO,
                                "const",
                                *span,
                                "division by zero in compile-time expression",
                            );
                            None
                        } else {
                            Some(floor_division(left_value, right_value))
                        }
                    }
                    IntOp::Rem => {
                        if right_value == 0 {
                            self.error(
                                codes::DIVISION_BY_ZERO,
                                "const",
                                *span,
                                "remainder by zero in compile-time expression",
                            );
                            None
                        } else {
                            Some(floor_remainder(left_value, right_value))
                        }
                    }
                }
            }
        }
    }

    fn resolve_constant(&mut self, path: &Path) -> Option<i32> {
        let segments: Vec<&str> = path
            .segments
            .iter()
            .map(|name| name.text.as_str())
            .collect();
        let value = match segments.as_slice() {
            ["TICK"] if self.imports.contains("std.time") => Some(1),
            ["SECOND"] if self.imports.contains("std.time") => Some(20),
            ["std", "time", "TICK"] => Some(1),
            ["std", "time", "SECOND"] => Some(20),
            _ => None,
        };
        if value.is_none() {
            let joined = path.joined();
            let diagnostic = Diagnostic::error(
                codes::UNKNOWN_NAME,
                "name",
                path.span,
                format!("unknown constant `{joined}`"),
            )
            .with_note("v0.1 provides `std.time.TICK` and `std.time.SECOND`");
            self.diagnostics.push(diagnostic);
        }
        value
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Builtin {
    Tellraw,
    Raw,
    Wait,
}

fn validate_raw_command(command: &str) -> Result<String, String> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err("raw command must not be empty".to_owned());
    }
    if trimmed.starts_with('/') {
        return Err("raw command must not start with `/`".to_owned());
    }
    if trimmed.starts_with('#') {
        return Err("raw command must not be a comment".to_owned());
    }
    if trimmed
        .chars()
        .any(|character| character.is_control() && character != '\t')
    {
        return Err("raw command must not contain control characters".to_owned());
    }
    let words = command_words(trimmed)?;
    let Some(root) = words.first().map(String::as_str) else {
        return Err("raw command must contain one command".to_owned());
    };
    if matches!(root, "return" | "function") {
        return Err(
            "`return` and `function` calls are not allowed in raw command literals in v0.1"
                .to_owned(),
        );
    }
    if root == "execute" {
        validate_execute_chain(&words)?;
    }
    Ok(trimmed.to_owned())
}

/// Splits top-level command words while treating quoted text and bracketed
/// JSON/NBT/selector payloads as parts of one word. This is deliberately a
/// word scanner, not a full Brigadier command parser.
fn command_words(command: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut closing: Vec<char> = Vec::new();
    let mut characters = command.chars();
    while let Some(character) = characters.next() {
        if let Some(open) = quote {
            current.push(character);
            if character == '\\' {
                if let Some(escaped) = characters.next() {
                    current.push(escaped);
                }
            } else if character == open {
                quote = None;
            }
            continue;
        }
        match character {
            '"' | '\'' => {
                quote = Some(character);
                current.push(character);
            }
            '(' => {
                closing.push(')');
                current.push(character);
            }
            '[' => {
                closing.push(']');
                current.push(character);
            }
            '{' => {
                closing.push('}');
                current.push(character);
            }
            ')' | ']' | '}' => {
                if closing.last() != Some(&character) {
                    return Err(format!("raw command has an unmatched `{character}`"));
                }
                closing.pop();
                current.push(character);
            }
            other if other.is_whitespace() => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            other => current.push(other),
        }
    }
    if quote.is_some() {
        return Err("raw command has an unterminated quoted string".to_owned());
    }
    if !closing.is_empty() {
        return Err("raw command has an unclosed bracket or brace".to_owned());
    }
    if !current.is_empty() {
        words.push(current);
    }
    Ok(words)
}

/// Checks top-level command roots reached through `execute ... run`.
///
/// Only `execute` continues into another command. Once `run` reaches any
/// other command, its remaining words are arguments and may legitimately
/// contain the text `run`, `function`, or `return` (for example in `say`).
fn validate_execute_chain(words: &[String]) -> Result<(), String> {
    let mut search_from = 1;
    let mut reachable_command = true;
    while reachable_command {
        let Some(offset) = words[search_from..].iter().position(|word| word == "run") else {
            if search_from == 1 {
                return Err("raw command has `execute` without `run`".to_owned());
            }
            break;
        };
        let run_index = search_from + offset;
        let Some(next) = words.get(run_index + 1).map(String::as_str) else {
            return Err("raw command has `execute ... run` without a command".to_owned());
        };
        if matches!(next, "return" | "function") {
            return Err(
                "`return` and `function` calls are not allowed in raw command literals in v0.1"
                    .to_owned(),
            );
        }
        if next == "execute" {
            search_from = run_index + 2;
        } else {
            reachable_command = false;
        }
    }
    Ok(())
}

fn floor_division(left: i32, right: i32) -> i32 {
    let left = i64::from(left);
    let right = i64::from(right);
    let mut quotient = left / right;
    let remainder = left % right;
    if remainder != 0 && ((remainder < 0) != (right < 0)) {
        quotient -= 1;
    }
    i32::try_from(quotient).unwrap_or(i32::MIN)
}

fn floor_remainder(left: i32, right: i32) -> i32 {
    let left = i64::from(left);
    let right = i64::from(right);
    let mut remainder = left % right;
    if remainder != 0 && ((remainder < 0) != (right < 0)) {
        remainder += right;
    }
    i32::try_from(remainder).unwrap_or(0)
}

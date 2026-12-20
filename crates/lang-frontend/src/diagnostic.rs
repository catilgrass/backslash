//! Stable compiler diagnostics.

use crate::span::Span;
use std::fmt;

/// Stable diagnostic codes emitted by the v0.1 frontend.
pub mod codes {
    /// A character that cannot start a token.
    pub const UNEXPECTED_CHARACTER: &str = "BSL1001";
    /// A string literal reaches a line ending or the end of input.
    pub const UNTERMINATED_STRING: &str = "BSL1002";
    /// A string literal contains an unsupported escape.
    pub const INVALID_ESCAPE: &str = "BSL1003";
    /// An integer literal cannot be represented in the v0.1 grammar.
    pub const INVALID_INTEGER: &str = "BSL1004";
    /// General syntax error.
    pub const SYNTAX: &str = "BSL2001";
    /// A construct that is valid in a later language version but not v0.1.
    pub const UNSUPPORTED: &str = "BSL2002";
    /// The namespace declaration is missing or invalid.
    pub const INVALID_NAMESPACE: &str = "BSL3001";
    /// A `use` names an unknown or unavailable module.
    pub const UNKNOWN_IMPORT: &str = "BSL3002";
    /// The same module is imported more than once.
    pub const DUPLICATE_IMPORT: &str = "BSL3003";
    /// Only `fn main()` is supported in v0.1.
    pub const ONLY_MAIN: &str = "BSL3004";
    /// Two included source files declare the same namespace.
    pub const DUPLICATE_NAMESPACE: &str = "BSL3007";
    /// A function name cannot be used as a Minecraft resource path segment.
    pub const INVALID_FUNCTION_NAME: &str = "BSL3008";
    /// More than one function has the same name.
    pub const DUPLICATE_FUNCTION: &str = "BSL3009";
    /// User functions form a call cycle.
    pub const RECURSION: &str = "BSL3010";
    /// A compile-time constant collides with another declaration.
    pub const DUPLICATE_CONSTANT: &str = "BSL3011";
    /// A constant name cannot be used as an identifier.
    pub const INVALID_CONSTANT_NAME: &str = "BSL3012";
    /// A compile-time constant depends on itself.
    pub const CONSTANT_CYCLE: &str = "BSL3013";
    /// A runtime local collides with another declaration.
    pub const DUPLICATE_VARIABLE: &str = "BSL3014";
    /// An assignment targets an undeclared runtime local.
    pub const UNKNOWN_VARIABLE: &str = "BSL3015";
    /// A runtime local name is not a valid identifier.
    pub const INVALID_VARIABLE_NAME: &str = "BSL3016";
    /// A return statement does not match the function return type or context.
    pub const INVALID_RETURN: &str = "BSL3017";
    /// A pure Int function can finish without returning a value.
    pub const MISSING_RETURN: &str = "BSL3018";
    /// A pure Int function contains a command, await, or procedure call.
    pub const PURITY_VIOLATION: &str = "BSL3019";
    /// A select predicate uses a form outside the positive selector whitelist.
    pub const SELECT_UNSUPPORTED: &str = "BSL3020";
    /// A select predicate conjunction leaves no score interval.
    pub const SELECT_UNSATISFIABLE: &str = "BSL3021";
    /// A hook event or hook form is not supported by the current backend.
    pub const HOOK_UNSUPPORTED: &str = "BSL3022";
    /// A hook declaration, binding, period, or state placement is invalid.
    pub const INVALID_HOOK: &str = "BSL3023";
    /// The same name is exported more than once from one module.
    pub const DUPLICATE_EXPORT: &str = "BSL3024";
    /// Two source files declare the same module identifier.
    pub const DUPLICATE_MODULE: &str = "BSL3025";
    /// Imported names are ambiguous or collide with local declarations.
    pub const IMPORT_CONFLICT: &str = "BSL3026";
    /// A source file cannot supply a valid module identifier.
    pub const INVALID_MODULE: &str = "BSL3027";
    /// A name cannot be resolved.
    pub const UNKNOWN_NAME: &str = "BSL3005";
    /// A call names no known command function.
    pub const UNKNOWN_CALL: &str = "BSL3006";
    /// A command function receives the wrong number or kind of arguments.
    pub const INVALID_CALL: &str = "BSL3101";
    /// A command argument has the wrong type.
    pub const INVALID_ARGUMENT: &str = "BSL3102";
    /// `await` is used with a function other than `wait`.
    pub const INVALID_AWAIT: &str = "BSL3103";
    /// A raw command literal is not allowed.
    pub const INVALID_RAW: &str = "BSL3104";
    /// A compile-time integer expression divides or reduces by zero.
    pub const DIVISION_BY_ZERO: &str = "BSL3201";
    /// A wait duration is outside `1..=1_000_000`.
    pub const WAIT_RANGE: &str = "BSL3202";
}

/// Severity of a compiler diagnostic.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Severity {
    /// The program cannot be compiled.
    Error,
    /// The program compiles but deserves attention.
    Warning,
    /// Informational note.
    Info,
    /// Low-priority hint.
    Hint,
}

impl Severity {
    /// Returns the lowercase name used by machine output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Hint => "hint",
        }
    }
}

/// A source-located compiler message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    /// Stable machine-readable code.
    pub code: &'static str,
    /// Compiler phase that produced the message.
    pub phase: &'static str,
    /// Severity of the message.
    pub severity: Severity,
    /// Human-readable explanation.
    pub message: String,
    /// Primary source span, in bytes.
    pub span: Span,
    /// Additional non-located context.
    pub notes: Vec<String>,
}

impl Diagnostic {
    /// Creates an error diagnostic.
    #[must_use]
    pub fn error(
        code: &'static str,
        phase: &'static str,
        span: Span,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            phase,
            severity: Severity::Error,
            message: message.into(),
            span,
            notes: Vec::new(),
        }
    }

    /// Creates a warning diagnostic.
    #[must_use]
    pub fn warning(
        code: &'static str,
        phase: &'static str,
        span: Span,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            phase,
            severity: Severity::Warning,
            message: message.into(),
            span,
            notes: Vec::new(),
        }
    }

    /// Attaches an additional explanation.
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}[{}]: {} ({}..{})",
            self.severity.as_str(),
            self.code,
            self.message,
            self.span.start,
            self.span.end
        )
    }
}

impl std::error::Error for Diagnostic {}

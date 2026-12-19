#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! The frontend exposes both stage-level entry points and one convenience
//! [`analyze_source`] call for the compiler driver.

pub mod ast;
pub mod commands;
pub mod diagnostic;
pub mod lexer;
mod nbt;
pub mod parser;
mod piston;
pub mod semantic;
pub mod span;

pub use ast::{
    AssignStmt, AwaitStmt, Block, CallArg, CallArgValue, CallStmt, CompareOp, Condition, ConstDecl,
    ConstExpr, ExecuteStmt, FnDecl, HookBinding, HookDecl, IfStmt, IntExpr, IntOp, LetStmt,
    LetTextStmt, Name, NbtEntry, NbtExpr, Param, Path, PredicateExpr, Program, ReturnStmt,
    SelectExpr, SelectorValue, StatHookSpec, StateDecl, Stmt, TargetBlockTarget, TextExpr, UseDecl,
    ValueType, WhileStmt,
};
pub use diagnostic::{Diagnostic, Severity, codes};
pub use lexer::{Keyword, LexOutput, Token, TokenKind, lex};
pub use parser::{ParseOutput, parse};
pub use semantic::{
    AnalyzeOutput, AnalyzedCondition, AnalyzedDimensionFilter, AnalyzedFunction, AnalyzedHook,
    AnalyzedHookPayloadSlot, AnalyzedIntExpr, AnalyzedProgram, AnalyzedStatHook, AnalyzedState,
    AnalyzedStmt, AnalyzedTextPart, HookCapabilities, analyze, analyze_with_hook_capabilities,
};
pub use span::Span;

/// Result of lexing, parsing, and checking one source snapshot.
#[derive(Clone, Debug, Default)]
pub struct SourceAnalysis {
    /// A checked program, present only when there are no diagnostics.
    pub analyzed: Option<AnalyzedProgram>,
    /// All diagnostics in source order.
    pub diagnostics: Vec<Diagnostic>,
}

/// Runs all frontend stages on one immutable source snapshot.
#[must_use]
pub fn analyze_source(source: &str) -> SourceAnalysis {
    analyze_source_with_hook_capabilities(source, &HookCapabilities::only_tick())
}

/// Runs all frontend stages with a backend's supported hook event set.
#[must_use]
pub fn analyze_source_with_hook_capabilities(
    source: &str,
    capabilities: &HookCapabilities,
) -> SourceAnalysis {
    let lexed = lex(source);
    let mut parsed = parse(&lexed.tokens);
    let mut diagnostics = lexed.diagnostics;
    diagnostics.append(&mut parsed.diagnostics);
    let analyzed = if diagnostics.is_empty() {
        let semantic = analyze_with_hook_capabilities(&parsed.program, capabilities);
        diagnostics = semantic.diagnostics;
        semantic.analyzed
    } else {
        None
    };
    diagnostics.sort_by(|left, right| {
        (left.span.start, left.span.end, left.code).cmp(&(
            right.span.start,
            right.span.end,
            right.code,
        ))
    });
    SourceAnalysis {
        analyzed,
        diagnostics,
    }
}

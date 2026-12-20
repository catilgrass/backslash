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
pub use mc_profile::{BackendProfile, DEFAULT_PROFILE, ProfileId, ProfileStatus};
pub use parser::{ParseOutput, parse};
pub use semantic::{
    AnalyzeOutput, AnalyzedCondition, AnalyzedDimensionFilter, AnalyzedFunction, AnalyzedHook,
    AnalyzedHookPayloadSlot, AnalyzedIntExpr, AnalyzedProgram, AnalyzedStatHook, AnalyzedState,
    AnalyzedStmt, AnalyzedTextPart, HookCapabilities, analyze, analyze_with_hook_capabilities,
    analyze_with_profile, hook_capabilities_for_profile,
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
    analyze_source_with_semantics(source, |program| {
        analyze_with_hook_capabilities(program, capabilities)
    })
}

/// Runs all frontend stages for one backend profile.
#[must_use]
pub fn analyze_source_with_profile(source: &str, profile_id: ProfileId) -> SourceAnalysis {
    analyze_source_with_semantics(source, |program| analyze_with_profile(program, profile_id))
}

fn analyze_source_with_semantics(
    source: &str,
    analyze_program: impl FnOnce(&Program) -> AnalyzeOutput,
) -> SourceAnalysis {
    let lexed = lex(source);
    let mut parsed = parse(&lexed.tokens);
    let mut diagnostics = lexed.diagnostics;
    diagnostics.append(&mut parsed.diagnostics);
    let analyzed = if diagnostics.is_empty() {
        let semantic = analyze_program(&parsed.program);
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

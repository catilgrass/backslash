#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! The frontend exposes both stage-level entry points and one convenience
//! [`analyze_source`] call for the compiler driver.

pub mod ast;
mod block_vocabulary;
pub mod commands;
pub mod conditional;
pub mod diagnostic;
pub mod lexer;
pub mod link;
pub mod modules;
mod nbt;
pub mod parser;
pub mod semantic;
pub mod span;
mod vanilla_blocks;

pub use ast::{
    AssignStmt, AssociatedTypeImplDecl, AwaitStmt, Block, BlockSearchTarget, CallArg, CallArgValue,
    CallStmt, CompareOp, Condition, ConstDecl, ConstExpr, EnumDecl, EnumVariantDecl, ExecuteClause,
    ExecuteStmt, ExportDecl, FnDecl, HookBinding, HookDecl, IfStmt, ImplDecl, IntExpr, IntOp,
    LetStmt, LetTextStmt, Name, NbtEntry, NbtExpr, Param, ParamType, Path, PredicateExpr, ProcStmt,
    Program, RawBlock, RawBlockItem, RawCommand, RawCommandPart, ReturnStmt, SelectExpr,
    SelectorOperand, SelectorValue, SpawnStmt, StatHookSpec, StateDecl, Stmt, StructDecl,
    StructFieldDecl, StructFieldInit, TargetBlockTarget, TextExpr, TextOperand,
    TraitAssociatedTypeDecl, TraitDecl, TypeParamDecl, TypeRef, UseDecl, ValueExpr, ValueType,
    WhileStmt,
};
pub use diagnostic::{Diagnostic, Severity, codes};
pub use lexer::{Keyword, LexOutput, Token, TokenKind, lex};
pub use mc_profile::{BackendProfile, DEFAULT_PROFILE, ProfileId, ProfileStatus};
pub use parser::{ParseOutput, parse, parse_module};
pub use semantic::{
    AnalyzeOutput, AnalyzedArrayExpr, AnalyzedCompareShape, AnalyzedCondition,
    AnalyzedDimensionFilter, AnalyzedExecuteBranch, AnalyzedFunction, AnalyzedHook,
    AnalyzedHookPayloadSlot, AnalyzedIntExpr, AnalyzedNearestBlock, AnalyzedProgram,
    AnalyzedStatHook, AnalyzedState, AnalyzedStmt, AnalyzedStructExpr, AnalyzedStructField,
    AnalyzedTargetBlock, AnalyzedTextPart, AnalyzedValueExpr, CheckedType, DeclarationImports,
    HookCapabilities, analyze, analyze_linked, analyze_linked_with_profile,
    analyze_linked_with_std, analyze_linked_with_std_and_limits, analyze_with_hook_capabilities,
    analyze_with_import_plan, analyze_with_profile, analyze_with_profile_and_import_plan,
    analyze_with_profile_and_limits, hook_capabilities_for_profile, public_overload_name_for_types,
    type_identity_key,
};
pub use span::Span;

/// Prefix used for compiler-generated template specialization function names.
pub const TEMPLATE_FUNCTION_PREFIX: &str = "__bs_tpl_";

/// Default maximum number of results produced by one `execute` matrix.
pub const DEFAULT_MAX_MATRIX_EXPANSION: u32 = 4096;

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
    analyze_source_with_semantics(source, DEFAULT_PROFILE.canonical(), |program| {
        analyze_with_hook_capabilities(program, capabilities)
    })
}

/// Runs all frontend stages for one backend profile.
#[must_use]
pub fn analyze_source_with_profile(source: &str, profile_id: ProfileId) -> SourceAnalysis {
    analyze_source_with_semantics(source, profile_id.canonical(), |program| {
        analyze_with_profile(program, profile_id)
    })
}

/// Runs all frontend stages for one exact backend version.
///
/// Target-conditional compilation directives are evaluated for
/// `target_version`, which must be one of the selected profile's registered
/// version strings.
#[must_use]
pub fn analyze_source_with_target(
    source: &str,
    profile_id: ProfileId,
    target_version: &str,
) -> SourceAnalysis {
    analyze_source_with_target_and_limits(
        source,
        profile_id,
        target_version,
        DEFAULT_MAX_MATRIX_EXPANSION,
    )
}

/// Runs all frontend stages for one exact backend version and matrix limit.
#[must_use]
pub fn analyze_source_with_target_and_limits(
    source: &str,
    profile_id: ProfileId,
    target_version: &str,
    max_matrix_expansion: u32,
) -> SourceAnalysis {
    debug_assert!(
        mc_profile::profile(profile_id).supports_version(target_version),
        "target version `{target_version}` does not belong to backend profile {profile_id:?}"
    );
    analyze_source_with_semantics(source, target_version, |program| {
        analyze_with_profile_and_limits(program, profile_id, max_matrix_expansion)
    })
}

fn analyze_source_with_semantics(
    source: &str,
    target_version: &str,
    analyze_program: impl FnOnce(&Program) -> AnalyzeOutput,
) -> SourceAnalysis {
    let preprocessed = conditional::preprocess(source, target_version);
    if !preprocessed.diagnostics.is_empty() {
        let mut diagnostics = preprocessed.diagnostics;
        sort_diagnostics(&mut diagnostics);
        return SourceAnalysis {
            analyzed: None,
            diagnostics,
        };
    }
    let lexed = lex(&preprocessed.source);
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
    sort_diagnostics(&mut diagnostics);
    SourceAnalysis {
        analyzed,
        diagnostics,
    }
}

fn sort_diagnostics(diagnostics: &mut [Diagnostic]) {
    diagnostics.sort_by(|left, right| {
        (left.span.start, left.span.end, left.code).cmp(&(
            right.span.start,
            right.span.end,
            right.code,
        ))
    });
}

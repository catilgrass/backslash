#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! The analyzer is the pure compiler-session boundary. It intentionally has no
//! filesystem or terminal dependencies so the CLI and future clients can share it.

use lang_frontend::{analyze_source_with_hook_capabilities as analyze_frontend, codes};
use std::collections::BTreeMap;

pub use lang_backend::{Artifact, Pack};
pub use lang_frontend::{Diagnostic, Severity, Span};

mod document;
mod formatting;
mod selection;
mod semantic_tokens;
mod signature;

pub use document::{
    CompletionContext, DocumentAnalysis, DocumentDefinition, DocumentOccurrence, DocumentSymbol,
    DocumentSymbolKind, analyze_document, comment_folding_spans, completion_context, folding_spans,
};
pub use formatting::format_indentation;
pub use selection::selection_spans;
pub use semantic_tokens::{SemanticToken, SemanticTokenKind, semantic_tokens};
pub use signature::{DocumentSignatureHelp, signature_help};

/// Result of compiling one source snapshot.
#[derive(Clone, Debug, Default)]
pub struct CompileOutput {
    /// Diagnostics in source order.
    pub diagnostics: Vec<Diagnostic>,
    /// Complete in-memory data pack, present only when compilation succeeds.
    pub pack: Option<Pack>,
}

/// One named source snapshot.
#[derive(Clone, Debug)]
pub struct SourceFile {
    /// Display path used in diagnostics and machine output.
    pub path: String,
    /// Complete UTF-8 source text.
    pub source: String,
}

/// One diagnostic together with the source file it belongs to.
#[derive(Clone, Debug)]
pub struct SourceDiagnostic {
    /// Display path of the source file.
    pub path: String,
    /// The compiler diagnostic.
    pub diagnostic: Diagnostic,
}

/// Result of compiling one or more source snapshots into a single pack.
#[derive(Clone, Debug, Default)]
pub struct CompileFilesOutput {
    /// Diagnostics with their source file paths, in input order.
    pub diagnostics: Vec<SourceDiagnostic>,
    /// Complete pack, present only when every source compiled without errors.
    pub pack: Option<Pack>,
}

/// Returns the hook event names supported by the current 1.20.1 backend.
#[must_use]
pub fn supported_hook_events() -> Vec<String> {
    lang_backend::hook_capabilities()
        .event_names()
        .map(str::to_owned)
        .collect()
}

/// Returns the function names of the generated Minecraft command wrappers.
#[must_use]
pub fn command_wrapper_names() -> Vec<String> {
    lang_frontend::commands::wrapper_names().collect()
}

/// Compiles a complete UTF-8 source snapshot without touching the filesystem.
#[must_use]
pub fn compile(source: &str) -> CompileOutput {
    let output = compile_files(&[SourceFile {
        path: "<memory>".to_owned(),
        source: source.to_owned(),
    }]);
    CompileOutput {
        diagnostics: output
            .diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.diagnostic)
            .collect(),
        pack: output.pack,
    }
}

/// Compiles all source snapshots and merges their namespaces into one pack.
///
/// Every source snapshot must contain its own `namespace`, one `fn main()`,
/// and any number of uniquely named helper functions. Namespace collisions
/// across snapshots are rejected before backend emission.
#[must_use]
pub fn compile_files(files: &[SourceFile]) -> CompileFilesOutput {
    let mut diagnostics = Vec::new();
    let mut programs = Vec::new();
    let mut namespaces: BTreeMap<String, String> = BTreeMap::new();
    let hook_capabilities = lang_backend::hook_capabilities();

    for file in files {
        let frontend = analyze_frontend(&file.source, &hook_capabilities);
        if !frontend.diagnostics.is_empty() {
            diagnostics.extend(frontend.diagnostics.into_iter().map(|diagnostic| {
                SourceDiagnostic {
                    path: file.path.clone(),
                    diagnostic,
                }
            }));
            continue;
        }
        let Some(analyzed) = frontend.analyzed else {
            diagnostics.push(SourceDiagnostic {
                path: file.path.clone(),
                diagnostic: Diagnostic::error(
                    "BSL9001",
                    "internal",
                    Span::point(0),
                    "internal compiler error: frontend produced no program and no diagnostics",
                ),
            });
            continue;
        };
        if let Some(previous) = namespaces.get(&analyzed.namespace) {
            diagnostics.push(SourceDiagnostic {
                path: file.path.clone(),
                diagnostic: Diagnostic::error(
                    codes::DUPLICATE_NAMESPACE,
                    "name",
                    Span::point(0),
                    format!(
                        "namespace `{}` is already declared by `{previous}`",
                        analyzed.namespace
                    ),
                ),
            });
            continue;
        }
        namespaces.insert(analyzed.namespace.clone(), file.path.clone());
        let program = ir::lower(&analyzed);
        if let Err(error) = program.validate() {
            diagnostics.push(SourceDiagnostic {
                path: file.path.clone(),
                diagnostic: Diagnostic::error(
                    "BSL9001",
                    "internal",
                    Span::point(0),
                    format!("internal IR validation failed: {error}"),
                ),
            });
            continue;
        }
        programs.push(program);
    }

    let pack = if diagnostics.is_empty() {
        Some(lang_backend::emit_many(&programs))
    } else {
        None
    };
    CompileFilesOutput { diagnostics, pack }
}

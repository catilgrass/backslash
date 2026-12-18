#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! The analyzer is the pure compiler-session boundary. It intentionally has no
//! filesystem or terminal dependencies so the CLI and future clients can share it.

use lang_frontend::{Diagnostic, Span, analyze_source as analyze_frontend};

pub use lang_backend::{Artifact, Pack};

/// Result of compiling one source snapshot.
#[derive(Clone, Debug, Default)]
pub struct CompileOutput {
    /// Diagnostics in source order.
    pub diagnostics: Vec<Diagnostic>,
    /// Complete in-memory data pack, present only when compilation succeeds.
    pub pack: Option<Pack>,
}

/// Compiles a complete UTF-8 source snapshot without touching the filesystem.
#[must_use]
pub fn compile(source: &str) -> CompileOutput {
    let frontend = analyze_frontend(source);
    if !frontend.diagnostics.is_empty() {
        return CompileOutput {
            diagnostics: frontend.diagnostics,
            pack: None,
        };
    }
    let Some(analyzed) = frontend.analyzed else {
        return CompileOutput {
            diagnostics: vec![Diagnostic::error(
                "BSL9001",
                "internal",
                Span::point(0),
                "internal compiler error: frontend produced no program and no diagnostics",
            )],
            pack: None,
        };
    };
    let program = ir::lower(&analyzed);
    if let Err(error) = program.validate() {
        return CompileOutput {
            diagnostics: vec![Diagnostic::error(
                "BSL9001",
                "internal",
                Span::point(0),
                format!("internal IR validation failed: {error}"),
            )],
            pack: None,
        };
    }
    CompileOutput {
        diagnostics: Vec::new(),
        pack: Some(lang_backend::emit(&program)),
    }
}

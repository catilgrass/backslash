//! Rendered command output and machine-protocol JSON.

use lang_frontend::{Diagnostic, Severity};
use mingling::{
    Grouped,
    macros::{buffer, r_eprintln, r_println, renderer},
    res::ResExitCode,
};
use serde_json::{Map, Value, json};

use crate::exit_codes::HOST_ERROR;

/// The JSON Lines schema version emitted by this build.
pub const SCHEMA_VERSION: u32 = 1;

/// Build-specific fields included in a successful build summary.
pub struct BuildInfo {
    /// Absolute output directory reported to clients.
    pub output_root: String,
    /// Pack-relative generated artifact paths.
    pub artifacts: Vec<String>,
    /// Pack-relative path of the main function file.
    pub entry: String,
}

/// Everything one command run will print, after all work has finished.
#[derive(Default, Grouped)]
pub struct RunReport {
    /// Process exit code requested by the command.
    pub exit_code: i32,
    /// Complete lines written to standard output.
    pub stdout: Vec<String>,
    /// Complete lines written to standard error.
    pub stderr: Vec<String>,
}

impl RunReport {
    /// Creates a host-error report: exit code 2, a message on stderr, no stdout.
    pub fn host_error(message: impl Into<String>) -> Self {
        Self {
            exit_code: HOST_ERROR,
            stdout: Vec::new(),
            stderr: vec![format!("error: {}", message.into())],
        }
    }
}

/// Draws a completed command report with mingling's output buffers.
#[renderer(buffer)]
pub fn render_run_report(report: RunReport, exit_code: &mut ResExitCode) {
    for line in &report.stdout {
        r_println!("{line}");
    }
    for line in &report.stderr {
        r_eprintln!("{line}");
    }
    exit_code.exit_code = report.exit_code;
}

/// Returns `true` when any diagnostic is an error.
#[must_use]
pub fn has_errors(diagnostics: &[Diagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.severity == Severity::Error)
}

/// Converts one diagnostic into its schema-v1 JSON object.
#[must_use]
pub fn diagnostic_json(diagnostic: &Diagnostic, path: &str) -> Value {
    json!({
        "schema": SCHEMA_VERSION,
        "kind": "diagnostic",
        "severity": diagnostic.severity.as_str(),
        "code": diagnostic.code,
        "phase": diagnostic.phase,
        "message": diagnostic.message,
        "path": path,
        "span": {
            "start": diagnostic.span.start,
            "end": diagnostic.span.end,
        },
        "notes": diagnostic.notes,
    })
}

/// Converts a summary into its schema-v1 JSON object.
#[must_use]
pub fn summary_json(
    command: &str,
    ok: bool,
    diagnostics: &[Diagnostic],
    build: Option<&BuildInfo>,
) -> Value {
    let errors = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .count();
    let warnings = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Warning)
        .count();
    let mut fields = Map::new();
    fields.insert("schema".to_owned(), json!(SCHEMA_VERSION));
    fields.insert("kind".to_owned(), json!("summary"));
    fields.insert("command".to_owned(), json!(command));
    fields.insert("ok".to_owned(), json!(ok));
    fields.insert("errorCount".to_owned(), json!(errors));
    fields.insert("warningCount".to_owned(), json!(warnings));
    if let Some(build) = build {
        fields.insert("outputRoot".to_owned(), json!(build.output_root));
        fields.insert("artifacts".to_owned(), json!(build.artifacts));
        fields.insert("entry".to_owned(), json!(build.entry));
    }
    Value::Object(fields)
}

/// Computes a one-based line and scalar column for a byte offset.
#[must_use]
pub fn line_column(source: &str, offset: usize) -> (usize, usize) {
    let mut limit = offset.min(source.len());
    while limit > 0 && !source.is_char_boundary(limit) {
        limit -= 1;
    }
    let mut line = 1_usize;
    let mut column = 1_usize;
    for character in source[..limit].chars() {
        if character == '\n' {
            line += 1;
            column = 1;
        } else if character != '\r' {
            column += 1;
        }
    }
    (line, column)
}

//! File-system and session orchestration for one check or build invocation.

use bsc_analyzer::compile;
use lang_frontend::Diagnostic;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::exit_codes::{COMPILE_ERROR, HOST_ERROR, SUCCESS};
use crate::publish::publish_pack;
use crate::report::{BuildInfo, RunReport, diagnostic_json, has_errors, line_column, summary_json};

struct Input {
    path: String,
    source: String,
}

/// Runs `check` against one source argument and produces its final report.
pub fn run_check(
    source_argument: &str,
    stdin_filename: Option<&str>,
    json_output: bool,
) -> RunReport {
    let input = match validate_and_read(source_argument, stdin_filename) {
        Ok(input) => input,
        Err(message) => return RunReport::host_error(message),
    };
    let output = compile(&input.source);
    let mut report = RunReport::default();
    push_diagnostics(
        &mut report,
        &output.diagnostics,
        &input.source,
        &input.path,
        json_output,
    );
    let ok = !has_errors(&output.diagnostics);
    if json_output {
        report
            .stdout
            .push(summary_json("check", ok, &output.diagnostics, None).to_string());
    } else if ok {
        report
            .stdout
            .push(format!("Checked {}: no errors", input.path));
    }
    report.exit_code = if ok { SUCCESS } else { COMPILE_ERROR };
    report
}

/// Runs `build` against one source argument and produces its final report.
pub fn run_build(
    source_argument: &str,
    stdin_filename: Option<&str>,
    json_output: bool,
    output_argument: Option<&str>,
    current_dir: &Path,
) -> RunReport {
    let input = match validate_and_read(source_argument, stdin_filename) {
        Ok(input) => input,
        Err(message) => return RunReport::host_error(message),
    };
    let output = compile(&input.source);
    let mut report = RunReport::default();
    push_diagnostics(
        &mut report,
        &output.diagnostics,
        &input.source,
        &input.path,
        json_output,
    );
    if has_errors(&output.diagnostics) {
        if json_output {
            report
                .stdout
                .push(summary_json("build", false, &output.diagnostics, None).to_string());
        }
        report.exit_code = COMPILE_ERROR;
        return report;
    }
    let Some(pack) = output.pack else {
        return RunReport::host_error("internal compiler error: no pack was produced");
    };
    let target = output_argument.map_or_else(
        || current_dir.join("dist").join(&pack.namespace),
        PathBuf::from,
    );
    let output_root = match publish_pack(&target, &pack.namespace, &pack.files) {
        Ok(path) => path,
        Err(message) => return RunReport::host_error(message),
    };
    let info = BuildInfo {
        output_root: output_root.to_string_lossy().into_owned(),
        artifacts: pack
            .files
            .iter()
            .map(|artifact| artifact.path.clone())
            .collect(),
        entry: pack.entry.clone(),
    };
    if json_output {
        report
            .stdout
            .push(summary_json("build", true, &output.diagnostics, Some(&info)).to_string());
    } else {
        report.stdout.push(format!(
            "Built data pack for `{}` at {}",
            pack.namespace,
            output_root.display()
        ));
    }
    report.exit_code = SUCCESS;
    report
}

fn validate_and_read(source_argument: &str, stdin_filename: Option<&str>) -> Result<Input, String> {
    if source_argument.is_empty() {
        return Err("missing source path (use `-` for stdin)".to_owned());
    }
    if source_argument == "-" && stdin_filename.is_none() {
        return Err("`--stdin-filename` is required when reading from stdin".to_owned());
    }
    if source_argument != "-" && stdin_filename.is_some() {
        return Err("`--stdin-filename` is only valid with source `-`".to_owned());
    }
    if source_argument == "-" {
        let mut bytes = Vec::new();
        io::stdin()
            .read_to_end(&mut bytes)
            .map_err(|error| format!("failed to read standard input: {error}"))?;
        let source = String::from_utf8(bytes)
            .map_err(|error| format!("standard input is not valid UTF-8: {error}"))?;
        let path = stdin_filename.unwrap_or("<stdin>").to_owned();
        Ok(Input { path, source })
    } else {
        let bytes = fs::read(source_argument)
            .map_err(|error| format!("failed to read `{source_argument}`: {error}"))?;
        let source = String::from_utf8(bytes)
            .map_err(|error| format!("`{source_argument}` is not valid UTF-8: {error}"))?;
        Ok(Input {
            path: source_argument.to_owned(),
            source,
        })
    }
}

fn push_diagnostics(
    report: &mut RunReport,
    diagnostics: &[Diagnostic],
    source: &str,
    path: &str,
    json_output: bool,
) {
    if json_output {
        for diagnostic in diagnostics {
            report
                .stdout
                .push(diagnostic_json(diagnostic, path).to_string());
        }
        return;
    }
    for diagnostic in diagnostics {
        let (line, column) = line_column(source, diagnostic.span.start);
        report.stderr.push(format!(
            "{path}:{line}:{column}: {}[{}]: {}",
            diagnostic.severity.as_str(),
            diagnostic.code,
            diagnostic.message
        ));
        for note in &diagnostic.notes {
            report.stderr.push(format!("  note: {note}"));
        }
    }
}

/// Reports an argument error with a short pointer to the command help.
#[must_use]
pub fn usage_error(command: &str, message: &str) -> RunReport {
    RunReport {
        exit_code: HOST_ERROR,
        stdout: Vec::new(),
        stderr: vec![
            format!("error: {message}"),
            format!("Run `bsc {command} --help` for usage."),
        ],
    }
}

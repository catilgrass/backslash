//! The `bsc check` command: analyze one snapshot without writing files.

use mingling::{
    Grouped,
    consts::UNMATCHED,
    macros::{chain, command, help, metadata},
    metadata::Description,
    picker::EntryPicker,
    prelude::RenderResult,
    res::ResCurrentDir,
};

use crate::Next;
use crate::args::{
    ARG_MESSAGE_FORMAT, ARG_SOURCE, ARG_STDIN_FILENAME, STDIN_SENTINEL, parse_message_format,
    protect_stdin_marker, take_include_options,
};
use crate::runner::{CheckOptions, run_check, usage_error};
use crate::setups::{
    ResEmitIrEnabled, ResMaxMatrixExpansion, ResMaxRecursionDepth, ResNoStdEnabled,
    ResOptimizeEnabled, ResSelectedBackend,
};
use crate::usage;

/// Raw arguments passed after `bsc check`.
#[command(node = "check", entry = EntryCheck)]
pub fn check(args: EntryCheck, cwd: &ResCurrentDir) -> Next {
    let mut args = args;
    protect_stdin_marker(&mut args.0);
    let includes = take_include_options(&mut args.0);
    let picked = args
        .pick_or_default(ARG_SOURCE)
        .pick_or_default(ARG_STDIN_FILENAME)
        .pick_or_default(ARG_MESSAGE_FORMAT)
        .pick(&UNMATCHED)
        .to_result();
    let (source, stdin_filename, message_format, unmatched) = match picked {
        Ok(picked) => picked,
        Err(next) => return next,
    };
    let source = if source == STDIN_SENTINEL {
        "-".to_owned()
    } else {
        source
    };
    if !unmatched.is_empty() {
        let unexpected = unmatched
            .iter()
            .map(|argument| argument.raw.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        return usage_error("check", &format!("unexpected argument(s): {unexpected}")).into();
    }
    let json_output = match parse_message_format(message_format.as_deref()) {
        Ok(json) => json,
        Err(message) => return usage_error("check", &message).into(),
    };
    StateCheck {
        source,
        stdin_filename,
        json_output,
        includes,
        current_dir: cwd.to_path_buf(),
    }
    .into()
}

/// Describes the command for the top-level help.
#[metadata(EntryCheck)]
pub fn desc_check() -> Description {
    Description::from("Check a .bsl or .bslir source")
}

/// Renders `bsc check --help` from the usage-language document.
#[help]
pub fn help_check(_prev: EntryCheck) -> RenderResult {
    format!(
        "{}\n",
        usage::render("bsc", include_str!("../usage/check.help"))
    )
    .into()
}

/// Checked arguments forwarded to the compile-session runner.
#[derive(Grouped)]
pub struct StateCheck {
    /// Source path or `-`.
    source: String,
    /// Logical filename for standard-input diagnostics.
    stdin_filename: Option<String>,
    /// Whether to emit JSON Lines.
    json_output: bool,
    /// Additional BSL module files to check with the root source.
    includes: Vec<String>,
    /// Directory used for relative include paths.
    current_dir: std::path::PathBuf,
}

/// Runs the compiler and converts its result into the shared renderable report.
#[chain]
pub fn handle_check(
    state: StateCheck,
    optimize: &ResOptimizeEnabled,
    emit_ir: &ResEmitIrEnabled,
    backend: &ResSelectedBackend,
    max_recursion_depth: &ResMaxRecursionDepth,
    max_matrix_expansion: &ResMaxMatrixExpansion,
    no_std: &ResNoStdEnabled,
) -> Next {
    let StateCheck {
        source,
        stdin_filename,
        json_output,
        includes,
        current_dir,
    } = state;
    run_check(
        &source,
        stdin_filename.as_deref(),
        CheckOptions {
            json_output,
            backend: backend.explicit(),
            max_recursion_depth: max_recursion_depth.explicit(),
            max_matrix_expansion: max_matrix_expansion.explicit(),
            optimize: optimize.enabled(),
            emit_ir: emit_ir.enabled(),
            includes: &includes,
            no_std: no_std.enabled(),
            current_dir: &current_dir,
        },
    )
    .into()
}

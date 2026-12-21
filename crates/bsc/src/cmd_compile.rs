//! The hidden `__compile` command used for direct `bsc <file.bsl>` builds.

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
    ARG_MESSAGE_FORMAT, ARG_OUT, ARG_SOURCE, ARG_STDIN_FILENAME, STDIN_SENTINEL,
    parse_message_format, protect_stdin_marker, take_include_options,
};
use crate::runner::{BuildOptions, run_compile, usage_error};
use crate::setups::{
    ResEmitIrEnabled, ResMaxMatrixExpansion, ResMaxRecursionDepth, ResNoStdEnabled,
    ResOptimizeEnabled, ResSelectedBackend,
};
use crate::usage;

/// Raw arguments passed after the hidden `__compile` word.
#[command(node = "__compile", entry = EntryCompile)]
pub fn compile_command(args: EntryCompile, cwd: &ResCurrentDir) -> Next {
    let mut args = args;
    protect_stdin_marker(&mut args.0);
    let includes = take_include_options(&mut args.0);
    let picked = args
        .pick_or_default(ARG_SOURCE)
        .pick_or_default(ARG_STDIN_FILENAME)
        .pick_or_default(ARG_MESSAGE_FORMAT)
        .pick_or_default(ARG_OUT)
        .pick(&UNMATCHED)
        .to_result();
    let (source, stdin_filename, message_format, output, unmatched) = match picked {
        Ok(picked) => picked,
        Err(next) => return next,
    };
    let source = if source == STDIN_SENTINEL {
        "-".to_owned()
    } else {
        source
    };
    if source.is_empty() {
        return usage_error("__compile", "missing source path").into();
    }
    if !unmatched.is_empty() {
        let unexpected = unmatched
            .iter()
            .map(|argument| argument.raw.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        return usage_error(
            "__compile",
            &format!("unexpected argument(s): {unexpected}"),
        )
        .into();
    }
    let json_output = match parse_message_format(message_format.as_deref()) {
        Ok(json) => json,
        Err(message) => return usage_error("__compile", &message).into(),
    };
    StateCompile {
        source,
        stdin_filename,
        output,
        includes,
        json_output,
        current_dir: cwd.to_path_buf(),
    }
    .into()
}

/// Describes the hidden command for generated program metadata.
#[metadata(EntryCompile)]
pub fn desc_compile() -> Description {
    Description::from("Compile a .bsl or .bslir file")
}

/// Renders help for the hidden direct compile command.
#[help]
pub fn help_compile(_prev: EntryCompile) -> RenderResult {
    format!(
        "{}\n",
        usage::render("bsc", include_str!("../usage/compile.help"))
    )
    .into()
}

/// Checked arguments forwarded to the direct compile runner.
#[derive(Grouped)]
pub struct StateCompile {
    /// Source path or `-`.
    source: String,
    /// Logical filename for standard-input diagnostics.
    stdin_filename: Option<String>,
    /// Explicit output directory.
    output: Option<String>,
    /// Additional BSL files included in the pack.
    includes: Vec<String>,
    /// Whether to emit JSON Lines.
    json_output: bool,
    /// Directory used for relative paths and default output.
    current_dir: std::path::PathBuf,
}

/// Runs the compiler and publishes the direct output directory.
#[chain]
pub fn handle_compile(
    state: StateCompile,
    optimize: &ResOptimizeEnabled,
    emit_ir: &ResEmitIrEnabled,
    backend: &ResSelectedBackend,
    max_recursion_depth: &ResMaxRecursionDepth,
    max_matrix_expansion: &ResMaxMatrixExpansion,
    no_std: &ResNoStdEnabled,
) -> Next {
    let StateCompile {
        source,
        stdin_filename,
        output,
        includes,
        json_output,
        current_dir,
    } = state;
    run_compile(BuildOptions {
        source: Some(&source),
        stdin_filename: stdin_filename.as_deref(),
        output: output.as_deref(),
        includes: &includes,
        no_std: no_std.enabled(),
        level: None,
        backend: backend.explicit(),
        max_recursion_depth: max_recursion_depth.explicit(),
        max_matrix_expansion: max_matrix_expansion.explicit(),
        optimize: optimize.enabled(),
        emit_ir: emit_ir.enabled(),
        json_output,
        current_dir: &current_dir,
    })
    .into()
}

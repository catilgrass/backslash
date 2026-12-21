//! The `bsc build` command: compile and publish a data pack.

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
    ARG_LEVEL, ARG_MESSAGE_FORMAT, ARG_OUT, ARG_SOURCE, ARG_STDIN_FILENAME, STDIN_SENTINEL,
    parse_message_format, protect_stdin_marker, take_include_options,
};
use crate::runner::{BuildOptions, run_build, usage_error};
use crate::setups::{
    ResEmitIrEnabled, ResMaxMatrixExpansion, ResMaxRecursionDepth, ResNoStdEnabled,
    ResOptimizeEnabled, ResSelectedBackend,
};
use crate::usage;

/// Raw arguments passed after `bsc build`.
#[command(node = "build", entry = EntryBuild)]
pub fn build(args: EntryBuild, cwd: &ResCurrentDir) -> Next {
    let mut args = args;
    protect_stdin_marker(&mut args.0);
    let includes = take_include_options(&mut args.0);
    let picked = args
        .pick_or_default(ARG_SOURCE)
        .pick_or_default(ARG_STDIN_FILENAME)
        .pick_or_default(ARG_MESSAGE_FORMAT)
        .pick_or_default(ARG_OUT)
        .pick_or_default(ARG_LEVEL)
        .pick(&UNMATCHED)
        .to_result();
    let (source, stdin_filename, message_format, output, level, unmatched) = match picked {
        Ok(picked) => picked,
        Err(next) => return next,
    };
    let source = if source == STDIN_SENTINEL {
        Some("-".to_owned())
    } else if source.is_empty() {
        None
    } else {
        Some(source)
    };
    if !unmatched.is_empty() {
        let unexpected = unmatched
            .iter()
            .map(|argument| argument.raw.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        return usage_error("build", &format!("unexpected argument(s): {unexpected}")).into();
    }
    let json_output = match parse_message_format(message_format.as_deref()) {
        Ok(json) => json,
        Err(message) => return usage_error("build", &message).into(),
    };
    StateBuild {
        source,
        stdin_filename,
        output,
        includes,
        level,
        json_output,
        current_dir: cwd.to_path_buf(),
    }
    .into()
}

/// Describes the command for the top-level help.
#[metadata(EntryBuild)]
pub fn desc_build() -> Description {
    Description::from("Build a data pack or textual IR")
}

/// Renders `bsc build --help` from the usage-language document.
#[help]
pub fn help_build(_prev: EntryBuild) -> RenderResult {
    format!(
        "{}\n",
        usage::render("bsc", include_str!("../usage/build.help"))
    )
    .into()
}

/// Checked arguments forwarded to the compile-session and publication runner.
#[derive(Grouped)]
pub struct StateBuild {
    /// Source path or `-`; absent uses `backslash.json` or `src/main.bsl`/`src/lib.bsl`.
    source: Option<String>,
    /// Logical filename for standard-input diagnostics.
    stdin_filename: Option<String>,
    /// Explicit output directory, if any.
    output: Option<String>,
    /// Additional BSL files included in the pack.
    includes: Vec<String>,
    /// Save directory or `level.dat` path to install into.
    level: Option<String>,
    /// Whether to emit JSON Lines.
    json_output: bool,
    /// Directory used for relative paths and default output.
    current_dir: std::path::PathBuf,
}

/// Runs the compiler and publishes its result through the shared report.
#[chain]
pub fn handle_build(
    state: StateBuild,
    optimize: &ResOptimizeEnabled,
    emit_ir: &ResEmitIrEnabled,
    backend: &ResSelectedBackend,
    max_recursion_depth: &ResMaxRecursionDepth,
    max_matrix_expansion: &ResMaxMatrixExpansion,
    no_std: &ResNoStdEnabled,
) -> Next {
    let StateBuild {
        source,
        stdin_filename,
        output,
        includes,
        level,
        json_output,
        current_dir,
    } = state;
    run_build(BuildOptions {
        source: source.as_deref(),
        stdin_filename: stdin_filename.as_deref(),
        output: output.as_deref(),
        includes: &includes,
        no_std: no_std.enabled(),
        level: level.as_deref(),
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

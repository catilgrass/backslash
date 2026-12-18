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
    ARG_MESSAGE_FORMAT, ARG_OUT, ARG_SOURCE, ARG_STDIN_FILENAME, STDIN_SENTINEL,
    parse_message_format, protect_stdin_marker,
};
use crate::runner::{run_build, usage_error};
use crate::usage;

/// Raw arguments passed after `bsc build`.
#[command(node = "build", entry = EntryBuild)]
pub fn build(args: EntryBuild, cwd: &ResCurrentDir) -> Next {
    let mut args = args;
    protect_stdin_marker(&mut args.0);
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
        json_output,
        current_dir: cwd.to_path_buf(),
    }
    .into()
}

/// Describes the command for the top-level help.
#[metadata(EntryBuild)]
pub fn desc_build() -> Description {
    Description::from(
        "Build a Minecraft Java Edition 1.20.1 data pack from a backslash source snapshot",
    )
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
    /// Source path or `-`.
    source: String,
    /// Logical filename for standard-input diagnostics.
    stdin_filename: Option<String>,
    /// Explicit output directory, if any.
    output: Option<String>,
    /// Whether to emit JSON Lines.
    json_output: bool,
    /// Directory used for the default `dist/<namespace>/` output.
    current_dir: std::path::PathBuf,
}

/// Runs the compiler and publishes its result through the shared report.
#[chain]
pub fn handle_build(state: StateBuild) -> Next {
    let StateBuild {
        source,
        stdin_filename,
        output,
        json_output,
        current_dir,
    } = state;
    run_build(
        &source,
        stdin_filename.as_deref(),
        json_output,
        output.as_deref(),
        &current_dir,
    )
    .into()
}

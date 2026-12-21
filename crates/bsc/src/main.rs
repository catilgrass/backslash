#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! The binary is deliberately a thin mingling shell: each subcommand lives in
//! its own module, parses typed arguments, and ends in a shared renderable
//! report. File-system publication and compiler-session orchestration remain
//! ordinary functions underneath.

mod args;
mod cmd_build;
mod cmd_check;
mod cmd_compile;
mod cmd_skill;
mod diagnostics;
mod exit_codes;
mod external;
mod publish;
mod report;
mod runner;
mod setups;
mod usage;

use mingling::{
    hook::ProgramHook,
    macros::{buffer, help, r_eprintln, r_println, renderer},
    picker::{
        PickerArg,
        parselib::{ParserStyle, UNIX_STYLE},
        value::Flag,
    },
    prelude::*,
    res::ResExitCode,
    setup::{
        ExitCodeSetup,
        picker::{HelpFlagSetup, VersionSetup},
    },
};
use std::io::Write as _;

const VERSION_FLAG_ARG: PickerArg<'static, Flag> = PickerArg::new(&["version"], Some('V'), false);

fn main() {
    usage::prepare_terminal();
    ParserStyle::set_global_style(&UNIX_STYLE);
    let mut program = ThisProgram::new();
    program.with_setup(HelpFlagSetup::default());
    program.with_setup(VersionSetup::new(&VERSION_FLAG_ARG));
    program.with_setup(setups::BackendChooseSetup);
    program.with_setup(setups::MaxRecursionDepthSetup);
    program.with_setup(setups::MaxMatrixExpansionSetup);
    program.with_setup(setups::NoStdSetup);
    program.with_setup(setups::OptimizeSetup);
    program.with_setup(setups::EmitIrSetup);
    program.with_setup(setups::LogSetup);
    program.with_setup(ExitCodeSetup);
    program.with_hook(ProgramHook::<ThisProgram>::empty().on_version(|info| {
        let _ = writeln!(info.result, "bsc {}", env!("CARGO_PKG_VERSION"));
    }));
    program.with_hook(external::direct_file_hook());
    program.with_hook(external::hook());
    program.exec_and_exit();
}

/// Prints the program help, or asks a named sibling `bsc-*` program for its
/// own help.
#[help(buffer)]
pub fn help_bsc(arguments: EntryFallback, exit_code: &mut ResExitCode) {
    if !external::tell_help(&arguments.0, exit_code) {
        r_println!(
            "{}",
            usage::render("", include_str!("../usage/bsc.help")).trim_end()
        );
        exit_code.exit_code = 0;
    }
}

/// Reports a word that names neither a built-in command nor an available
/// sibling program.
#[renderer(buffer)]
pub fn render_bsc_fallback(arguments: EntryFallback, exit_code: &mut ResExitCode) {
    if arguments.0.is_empty() {
        r_println!(
            "{}",
            usage::render("", include_str!("../usage/bsc.help")).trim_end()
        );
        exit_code.exit_code = 0;
    } else {
        r_eprintln!("error: unknown command `{}`", arguments.0.join(" "));
        r_eprintln!("Run `bsc --help` for usage.");
        exit_code.exit_code = 2;
    }
}

gen_program!();

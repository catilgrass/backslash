//! Hand unmatched command words to sibling `bsc-*` programs.
//!
//! This mirrors rola's sibling-command dispatch: a word naming no built-in
//! command is looked up beside the running executable as `bsc-<word>` with the
//! platform executable suffix. Nothing is searched on `PATH`. The argument list
//! after the word is passed through unchanged, the child inherits the terminal
//! streams, and its exit code becomes this run's exit code.

use mingling::{
    config::QueryMode,
    consts::HELP_FLAG,
    hook::{ProgramControlUnit, ProgramControls, ProgramHook},
    res::ResExitCode,
};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use crate::ThisProgram;
use crate::exit_codes::HOST_ERROR;

/// What a sibling program is named with: this program's name and a hyphen.
const PREFIX: &str = "bsc-";

/// Hands a word that names no built-in command to a program beside this one.
#[must_use]
pub fn hook() -> ProgramHook<ThisProgram> {
    ProgramHook::empty().on_pre_dispatch(|info| {
        if ThisProgram::this().effective_query() == QueryMode::Usage {
            return ProgramControls::Empty;
        }
        let Some(program) = named(info.arguments) else {
            return ProgramControls::Empty;
        };
        let code = hand_over(&program, &info.arguments[1..]);
        vec![
            ProgramControlUnit::OverrideExitCode(code),
            ProgramControlUnit::Exit,
        ]
        .into()
    })
}

/// Rewrites a direct `.bsl` or `.bslir` file invocation to the hidden `__compile`
/// command.
///
/// The first non-global argument is checked before built-in command names and
/// before sibling `bsc-*` programs. A path ending in `.bsl` or `.bslir` is
/// compiled even when the file is missing, so the missing-file error comes from
/// the compiler command instead of an unknown-command report.
#[must_use]
pub fn direct_file_hook() -> ProgramHook<ThisProgram> {
    ProgramHook::empty().on_pre_dispatch(|info| {
        if info
            .arguments
            .first()
            .is_some_and(|word| is_direct_argument(word))
        {
            info.arguments.insert(0, "__compile".to_owned());
        }
    })
}

fn is_direct_argument(word: &str) -> bool {
    !word.starts_with('-')
        && Path::new(word)
            .extension()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("bsl") || extension.eq_ignore_ascii_case("bslir")
            })
}

/// Answers `bsc <word> --help` by asking a sibling program when one is named.
///
/// Returns whether the sibling answered the question.
#[must_use]
pub fn tell_help(words: &[String], exit_code: &mut ResExitCode) -> bool {
    let Some(program) = named(words) else {
        return false;
    };
    let mut arguments: Vec<String> = words.iter().skip(1).cloned().collect();
    arguments.push(help_flag());
    exit_code.exit_code = hand_over(&program, &arguments);
    true
}

fn hand_over(program: &Path, arguments: &[String]) -> i32 {
    match Command::new(program).args(arguments).status() {
        Ok(status) => status.code().unwrap_or(HOST_ERROR),
        Err(error) => {
            eprintln!(
                "error: cannot start sibling program `{}`: {error}",
                program.display()
            );
            HOST_ERROR
        }
    }
}

fn named(words: &[String]) -> Option<PathBuf> {
    let word = words.first()?;
    if !names_a_program(word) || is_builtin(word) {
        return None;
    }
    let here = std::env::current_exe().ok()?;
    let program = here.parent()?.join(program_name(word));
    program.is_file().then_some(program)
}

const fn is_builtin(word: &str) -> bool {
    matches!(
        word.as_bytes(),
        b"check" | b"build" | b"skill" | b"__compile"
    )
}

fn program_name(word: &str) -> String {
    format!("{PREFIX}{word}{}", std::env::consts::EXE_SUFFIX)
}

fn help_flag() -> String {
    HELP_FLAG
        .full
        .as_slice()
        .first()
        .map_or_else(|| "--help".to_owned(), |name| format!("--{name}"))
}

fn names_a_program(word: &str) -> bool {
    let mut parts = Path::new(word).components();
    !word.starts_with('-')
        && !word.starts_with('_')
        && matches!(parts.next(), Some(Component::Normal(_)))
        && parts.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::{help_flag, is_builtin, names_a_program, program_name};

    #[test]
    fn a_word_names_a_program_unless_it_is_a_flag_or_a_path() {
        assert!(names_a_program("init"));
        assert!(names_a_program("install-extra"));
        assert!(!names_a_program("--help"));
        assert!(!names_a_program("_internal"));
        assert!(!names_a_program("../init"));
        assert!(!names_a_program(""));
    }

    #[test]
    fn a_word_is_written_after_the_bsc_prefix() {
        let suffix = std::env::consts::EXE_SUFFIX;
        assert_eq!(program_name("init"), format!("bsc-init{suffix}"));
        assert_eq!(
            program_name("install-extra"),
            format!("bsc-install-extra{suffix}")
        );
    }

    #[test]
    fn help_uses_the_framework_flag() {
        assert_eq!(help_flag(), "--help");
    }

    #[test]
    fn built_in_commands_reach_their_own_dispatchers() {
        assert!(is_builtin("skill"));
        assert!(!is_builtin("skill-sidecar"));
    }
}

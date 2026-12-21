//! Argument definitions shared by the check and build commands.

use mingling::macros::arg;
use mingling::picker::PickerArg;

/// Positional source path, or `-` for standard input.
pub const ARG_SOURCE: PickerArg<'static, String> = arg![String];

/// Logical source path used only for diagnostics when reading standard input.
pub const ARG_STDIN_FILENAME: PickerArg<'static, Option<String>> =
    arg![stdin_filename: Option<String>];

/// Output format for diagnostics and the summary.
pub const ARG_MESSAGE_FORMAT: PickerArg<'static, Option<String>> =
    arg![message_format: Option<String>];

/// Output directory for a build, overriding `dist/<namespace>/`.
pub const ARG_OUT: PickerArg<'static, Option<String>> =
    PickerArg::new(&["out", "output"], Some('o'), false);

/// Saved world directory or `level.dat` path for direct installation.
pub const ARG_LEVEL: PickerArg<'static, Option<String>> = PickerArg::new(&["level"], None, false);

/// Internal placeholder for a source argument that was written as a lone `-`.
///
/// arg-picker 0.4's positional matcher classifies every word starting with
/// `-` as flag-like, even though its shared helper excludes the lone dash.
/// A NUL-prefixed sentinel cannot be a valid path, so it is unambiguous.
pub const STDIN_SENTINEL: &str = "\0bsc-stdin";

/// Replaces a positional lone `-` with [`STDIN_SENTINEL`] before picking.
///
/// A `-` that is the value of a known long option is left alone. The caller
/// maps the picked sentinel back to `-`.
pub fn protect_stdin_marker(arguments: &mut [String]) {
    let mut previous_was_value_option = false;
    for argument in arguments {
        if previous_was_value_option {
            previous_was_value_option = false;
            continue;
        }
        let option_with_separate_value = matches!(
            argument.as_str(),
            "--stdin-filename"
                | "--message-format"
                | "--out"
                | "--output"
                | "--include"
                | "--level"
                | "--backend"
                | "--max-recursion-depth"
                | "--max-concurrent-tasks"
                | "--max-matrix-expansion"
                | "-o"
                | "-i"
        );
        if option_with_separate_value {
            previous_was_value_option = true;
        } else if argument == "-" {
            argument.clear();
            argument.push_str(STDIN_SENTINEL);
        }
    }
}

/// Removes module include options from raw arguments and returns their values.
///
/// Supports repeated `--include <file>` and `-i <file>` options, inline
/// `--include=<file>` / `-i=<file>` forms, and multiple values after one
/// include option. Include values continue until the next flag-like token.
#[must_use]
pub fn take_include_options(arguments: &mut Vec<String>) -> Vec<String> {
    let mut includes = Vec::new();
    let mut remaining = Vec::with_capacity(arguments.len());
    let mut index = 0;
    while index < arguments.len() {
        let argument = &arguments[index];
        if argument == "--include" || argument == "-i" {
            index += 1;
            while index < arguments.len() && !is_flag_like(&arguments[index]) {
                includes.push(arguments[index].clone());
                index += 1;
            }
            continue;
        }
        if let Some(value) = argument
            .strip_prefix("--include=")
            .or_else(|| argument.strip_prefix("-i="))
        {
            includes.push(value.to_owned());
            index += 1;
            continue;
        }
        remaining.push(argument.clone());
        index += 1;
    }
    *arguments = remaining;
    includes
}

fn is_flag_like(argument: &str) -> bool {
    argument.starts_with('-') && argument != "-"
}

/// Parses the optional `--message-format` value. Absence means human output.
pub fn parse_message_format(value: Option<&str>) -> Result<bool, String> {
    match value.unwrap_or("human") {
        "human" => Ok(false),
        "json" => Ok(true),
        other => Err(format!(
            "unsupported message format `{other}`; expected `human` or `json`"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{STDIN_SENTINEL, protect_stdin_marker, take_include_options};

    #[test]
    fn a_lone_dash_is_protected_except_as_an_option_value() {
        let mut arguments = vec![
            "-".to_owned(),
            "--stdin-filename".to_owned(),
            "-".to_owned(),
            "--message-format=json".to_owned(),
        ];
        protect_stdin_marker(&mut arguments);
        assert_eq!(arguments[0], STDIN_SENTINEL);
        assert_eq!(arguments[2], "-");
    }

    #[test]
    fn repeated_include_options_are_extracted_before_picking() {
        let mut arguments: Vec<String> = [
            "main.bsl",
            "--include",
            "util.bsl",
            "-i",
            "extra.bsl",
            "--include=third.bsl",
            "--no-log",
        ]
        .into_iter()
        .map(str::to_owned)
        .collect();
        let includes = take_include_options(&mut arguments);
        assert_eq!(includes, vec!["util.bsl", "extra.bsl", "third.bsl"]);
        assert_eq!(arguments, vec!["main.bsl", "--no-log"]);
    }
}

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

/// Additional full BSL source files included in the same pack.
pub const ARG_INCLUDE: PickerArg<'static, Vec<String>> =
    PickerArg::new(&["include"], Some('i'), false);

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
    use super::{STDIN_SENTINEL, protect_stdin_marker};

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
}

//! Parsing and rendering of the checked-in usage-language help documents.

use mingling::usage_lang::{Argument, Flag, Group, GroupMode, Item, Usage, UsageLang, UsagePart};

/// The gap between an entry label and its description.
const GAP: usize = 2;
/// The prefix of every first usage row in the introduction.
const USAGE_PREFIX: &str = "Usage: ";

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const COMMAND: &str = "\x1b[1;32m";

/// Enables ANSI virtual-terminal processing when Windows needs it.
///
/// The color decision itself stays in `colored`, which follows the same
/// `CLICOLOR_FORCE`, `NO_COLOR`, `CLICOLOR`, and terminal rules as rola.
// The non-Windows body is empty, so it only looks const-shaped to Clippy.
#[cfg_attr(not(windows), allow(clippy::missing_const_for_fn))]
pub fn prepare_terminal() {
    #[cfg(windows)]
    if colored::control::set_virtual_terminal(true).is_err() {
        colored::control::set_override(false);
    }
}

/// Renders one embedded usage-language document with a program prefix on
/// every `Usage:` row.
///
/// The layout is deliberately plain: a description, aligned usage/flags/commands
/// columns, and free-form annotations without wrapping or rules. Command names
/// are bold green, flag names and section headings are bold, and arguments are
/// plain when color output is enabled. A redirected or non-color terminal gets
/// the same text with no escape sequences.
///
/// A malformed document is a build-time test failure; should one reach a
/// running binary anyway, the error is shown instead of panicking.
#[must_use]
pub fn render(command_prefix: &str, source: &str) -> String {
    render_with_color(command_prefix, source, color_enabled())
}

/// Reports whether terminal styling is enabled for this process.
#[must_use]
pub fn color_enabled() -> bool {
    colored::control::SHOULD_COLORIZE.should_colorize()
}

fn render_with_color(command_prefix: &str, source: &str, color: bool) -> String {
    match UsageLang::try_from(source) {
        Ok(document) => render_document(&document, command_prefix, Palette { styled: color }),
        Err(error) => format!("invalid usage-language document: {error}"),
    }
}

#[derive(Clone, Copy)]
struct Palette {
    styled: bool,
}

impl Palette {
    const PLAIN: Self = Self { styled: false };

    fn bold(self, text: &str) -> String {
        self.paint(text, BOLD)
    }

    fn command(self, text: &str) -> String {
        self.paint(text, COMMAND)
    }

    fn paint(self, text: &str, code: &str) -> String {
        if self.styled {
            format!("{code}{text}{RESET}")
        } else {
            text.to_owned()
        }
    }
}

fn render_document(document: &UsageLang, command_prefix: &str, palette: Palette) -> String {
    let mut label_width = 0;
    for (index, section) in document.sections.iter().enumerate() {
        let intro = index == 0 && section.title.is_none();
        for item in &section.items {
            if intro && matches!(item, Item::Usage(_) | Item::Text(_)) {
                continue;
            }
            if let Some((plain, _, _)) = entry_parts(item, palette) {
                label_width = label_width.max(plain.chars().count());
            }
        }
    }

    let mut blocks = Vec::new();
    for (index, section) in document.sections.iter().enumerate() {
        let intro = index == 0 && section.title.is_none();
        if intro && let Some(description) = intro_description(&section.items) {
            blocks.push(description.to_owned());
        }

        let mut lines = Vec::new();
        if !intro && let Some(title) = &section.title {
            lines.push(palette.bold(&format!("{}:", section_heading(title))));
        }
        append_items(
            &mut lines,
            &section.items,
            label_width,
            intro,
            command_prefix,
            palette,
        );
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        if !lines.is_empty() {
            blocks.push(lines.join("\n"));
        }
    }

    blocks.join("\n\n").trim_end().to_owned()
}

fn intro_description(items: &[Item]) -> Option<&str> {
    items.iter().find_map(|item| match item {
        Item::Usage(usage) => usage.description.as_deref().filter(|text| !text.is_empty()),
        _ => None,
    })
}

fn append_items(
    lines: &mut Vec<String>,
    items: &[Item],
    label_width: usize,
    intro: bool,
    command_prefix: &str,
    palette: Palette,
) {
    let mut usage_count = 0;
    for item in items {
        match item {
            Item::Usage(usage) if intro => {
                let leader = if usage_count == 0 {
                    USAGE_PREFIX.to_owned()
                } else {
                    " ".repeat(USAGE_PREFIX.len())
                };
                lines.push(format!(
                    "{leader}{}",
                    format_usage(command_prefix, usage, palette)
                ));
                usage_count += 1;
            }
            Item::Text(text) => lines.push(text.clone()),
            _ => {
                if let Some((plain, styled, description)) = entry_parts(item, palette) {
                    lines.push(render_entry(
                        &plain,
                        &styled,
                        description.as_deref(),
                        label_width,
                    ));
                }
            }
        }
    }
}

fn entry_parts(item: &Item, palette: Palette) -> Option<(String, String, Option<String>)> {
    match item {
        Item::Flag(entry) => Some((
            format_flag_label(&entry.flag, Palette::PLAIN),
            format_flag_label(&entry.flag, palette),
            entry.description.clone(),
        )),
        Item::Subcommand(subcommand) => Some((
            format_commands(&subcommand.names, Palette::PLAIN),
            format_commands(&subcommand.names, palette),
            subcommand.description.clone(),
        )),
        Item::Usage(usage) => Some((
            format_usage("", usage, Palette::PLAIN),
            format_usage("", usage, palette),
            usage.description.clone(),
        )),
        Item::Text(_) => None,
    }
}

fn render_entry(
    plain: &str,
    styled: &str,
    description: Option<&str>,
    label_width: usize,
) -> String {
    let Some(description) = description.filter(|text| !text.is_empty()) else {
        return format!("  {styled}");
    };
    let padding = label_width.saturating_sub(plain.chars().count()) + GAP;
    format!("  {styled}{}{description}", " ".repeat(padding))
}

fn format_commands(names: &[String], palette: Palette) -> String {
    names
        .iter()
        .map(|name| palette.command(name))
        .collect::<Vec<_>>()
        .join(" | ")
}

fn format_usage(prefix: &str, usage: &Usage, palette: Palette) -> String {
    let commands = format_commands(&usage.commands, palette);
    let mut rendered = if prefix.is_empty() {
        commands
    } else if commands.is_empty() {
        prefix.to_owned()
    } else {
        format!("{prefix} {commands}")
    };
    if !usage.parts.is_empty() {
        if !rendered.is_empty() {
            rendered.push(' ');
        }
        rendered.push_str(
            &usage
                .parts
                .iter()
                .map(|part| format_part(part, palette))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    rendered
}

fn format_part(part: &UsagePart, palette: Palette) -> String {
    match part {
        UsagePart::Argument(argument) => format_argument(argument),
        UsagePart::Flag(flag) => {
            let label = format_flag_label(flag, palette);
            if flag.required {
                label
            } else {
                format!("[{label}]")
            }
        }
        UsagePart::Group(group) => format_group(group, palette),
    }
}

fn format_group(group: &Group, palette: Palette) -> String {
    let separator = if group.mode == GroupMode::Alternatives {
        " | "
    } else {
        " "
    };
    let mut content = group
        .parts
        .iter()
        .map(|part| format_part(part, palette))
        .collect::<Vec<_>>()
        .join(separator);
    if group.multiple {
        content.push_str(" ...");
    }
    if group.required {
        format!("<{content}>")
    } else {
        format!("[{content}]")
    }
}

fn format_argument(argument: &Argument) -> String {
    let body = argument_body(argument);
    if argument.required {
        format!("<{body}>")
    } else {
        format!("[{body}]")
    }
}

fn argument_body(argument: &Argument) -> String {
    let mut body = argument.name.to_uppercase();
    if !argument.values.is_empty() {
        body.push(':');
        body.push_str(&argument.values.join("|"));
    }
    if argument.multiple {
        body.push_str(" ...");
    }
    body
}

fn format_flag_label(flag: &Flag, palette: Palette) -> String {
    let mut names = Vec::new();
    if let Some(short) = &flag.short {
        names.push(palette.bold(&format!("-{short}")));
    }
    if let Some(long) = &flag.long {
        names.push(palette.bold(&format!("--{long}")));
    }
    let mut label = names.join(", ");
    let mut params = flag
        .argument
        .as_ref()
        .map_or_else(String::new, format_argument);
    if flag.multiple {
        params.push_str(" ...");
    }
    if !params.is_empty() {
        if !label.is_empty() {
            label.push(' ');
        }
        label.push_str(&params);
    }
    label
}

fn section_heading(title: &str) -> String {
    if title.chars().any(|ch| ch.is_ascii_lowercase()) {
        return title.to_owned();
    }

    let mut characters = title.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };

    let mut heading = String::new();
    heading.extend(first.to_uppercase());
    heading.push_str(&characters.as_str().to_lowercase());
    heading
}

#[cfg(test)]
mod tests {
    use super::render_with_color;

    const HELP_DOCUMENTS: [(&str, &str, &str); 7] = [
        ("bsc", "", include_str!("../usage/bsc.help")),
        ("check", "bsc", include_str!("../usage/check.help")),
        ("build", "bsc", include_str!("../usage/build.help")),
        ("__compile", "bsc", include_str!("../usage/compile.help")),
        ("skill", "bsc", include_str!("../usage/skill.help")),
        (
            "skill install",
            "bsc skill",
            include_str!("../usage/skill-install.help"),
        ),
        (
            "skill uninstall",
            "bsc skill",
            include_str!("../usage/skill-uninstall.help"),
        ),
    ];

    fn plain(prefix: &str, source: &str) -> String {
        render_with_color(prefix, source, false)
    }

    fn strip_ansi(text: &str) -> String {
        text.replace("\x1b[1;32m", "")
            .replace("\x1b[1m", "")
            .replace("\x1b[0m", "")
    }

    fn backend_description() -> String {
        let mut profiles = Vec::new();
        for profile in mc_profile::profiles()
            .iter()
            .filter(|profile| profile.is_selectable())
        {
            let mut label = profile.versions.join("/");
            if profile.id == mc_profile::DEFAULT_PROFILE {
                label.push_str(" (default)");
            }
            match profile.status {
                mc_profile::ProfileStatus::Verified => {}
                mc_profile::ProfileStatus::Preview => label.push_str(" (preview)"),
                mc_profile::ProfileStatus::Planned => continue,
            }
            profiles.push(label);
        }
        format!("Minecraft backend version: {}", profiles.join(", "))
    }

    #[test]
    fn embedded_help_documents_are_valid_usage_language() {
        for (name, prefix, source) in HELP_DOCUMENTS {
            mingling::usage_lang::UsageLang::try_from(source)
                .unwrap_or_else(|error| panic!("{name}.help did not parse: {error}"));
            assert!(plain(prefix, source).contains("Usage: bsc"));
        }
    }

    #[test]
    fn help_documents_list_every_selectable_backend_with_its_status() {
        let expected = backend_description();
        for (name, prefix, source) in HELP_DOCUMENTS {
            if !matches!(name, "bsc" | "check" | "build" | "__compile") {
                continue;
            }
            assert!(
                plain(prefix, source).contains(&expected),
                "{name}.help does not contain backend description `{expected}`"
            );
        }
    }

    #[test]
    fn bslir_help_documents_name_the_target_requirement() {
        for (name, prefix, source) in HELP_DOCUMENTS {
            if !matches!(name, "check" | "build" | "__compile") {
                continue;
            }
            assert!(
                plain(prefix, source).contains("Version 3 `.bslir` records its target version"),
                "{name}.help does not document target-bound .bslir"
            );
        }
    }

    #[test]
    fn help_documents_document_no_std_and_source_options() {
        for (name, prefix, source) in HELP_DOCUMENTS {
            if matches!(name, "bsc" | "check" | "build" | "__compile") {
                assert!(
                    plain(prefix, source).contains("--no-std"),
                    "{name}.help does not document --no-std"
                );
            }
            if matches!(name, "check" | "build" | "__compile") {
                assert!(
                    plain(prefix, source)
                        .contains("`--include` and `--no-std` are source-linking options"),
                    "{name}.help does not document the .bslir source-option rejection"
                );
            }
        }
    }

    #[test]
    fn top_level_commands_are_entries_not_usage_lines() {
        let text = plain("", HELP_DOCUMENTS[0].2);
        assert_eq!(
            text,
            r"Build and check backslash programs for Minecraft Java Edition data packs

Usage: bsc <COMMAND> [ARGUMENTS]
       bsc <FILE> [--output <DIR>] [--include <FILE>]

Commands:
  check <SOURCE> [OPTIONS]    Check a .bsl or .bslir source
  build [SOURCE] [OPTIONS]    Build a data pack or textual IR
  skill <COMMAND>             Install or remove the bsc skill for the current user or a project

Options:
  --backend <VERSION>         Minecraft backend version: 1.20.1 (default), 1.20.2 (preview), 1.20.3/1.20.4 (preview), 1.20.5/1.20.6 (preview), 1.21/1.21.1 (preview)
  --max-recursion-depth <N>   Maximum active call-frame depth per call chain (default: 64)
  --max-concurrent-tasks <N>  Maximum concurrent active spawned tasks (default: 64)
  --max-matrix-expansion <N>  Maximum results produced by one execute matrix (default: 4096)
  --no-std                    Disable embedded and built-in standard-library APIs; supply std replacements with --include
  -O, --optimize              Enable the aggressive optimizer
  --emit-ir                   Write textual IR for build and direct compilation
  --no-log                    Disable logs
  -v, --verbose               Log at debug and trace levels
  -V, --version               Print the bsc version"
        );
    }

    #[test]
    fn flags_are_aligned_and_keep_their_descriptions() {
        let text = plain("bsc", HELP_DOCUMENTS[1].2);
        assert_eq!(
            text,
            r"Check a .bsl or .bslir source

Usage: bsc check <SOURCE> [OPTIONS]

Flags:
  --stdin-filename <PATH>     Logical path for a `-` source on standard input
  --message-format <FORMAT>   Output format: `human` or `json`
  -i, --include <FILE>        Add a BSL module file to the check
  --no-std                    Disable embedded and built-in standard-library APIs; supply std replacements with --include
  --max-recursion-depth <N>   Maximum active call-frame depth per call chain (default: 64)
  --max-concurrent-tasks <N>  Maximum concurrent active spawned tasks (default: 64)
  --max-matrix-expansion <N>  Maximum results produced by one execute matrix (default: 4096)
  --backend <VERSION>         Minecraft backend version: 1.20.1 (default), 1.20.2 (preview), 1.20.3/1.20.4 (preview), 1.20.5/1.20.6 (preview), 1.21/1.21.1 (preview)
  -O, --optimize              Enable the aggressive optimizer
  --no-log                    Disable logs
  -v, --verbose               Log at debug and trace levels
  -V, --version               Print the bsc version

Use `-` as <source> to read from standard input.
JSON mode writes JSON Lines to standard output.
Version 3 `.bslir` records its target version and compile limits; select the same backend when checking it.
`--include` and `--no-std` are source-linking options and cannot be used with `.bslir` input."
        );
    }

    #[test]
    fn color_uses_bold_weights_and_green_commands_without_changing_text() {
        let source = HELP_DOCUMENTS[0].2;
        let text = render_with_color("", source, true);
        assert!(text.contains("\x1b[1mCommands:\x1b[0m"));
        assert!(text.contains("\x1b[1;32mcheck\x1b[0m <SOURCE> [OPTIONS]"));
        assert!(text.contains("Usage: \x1b[1;32mbsc\x1b[0m <COMMAND> [ARGUMENTS]"));
        assert_eq!(strip_ansi(&text), plain("", source));
        assert!(!plain("", source).contains('\x1b'));
    }

    #[test]
    fn flag_names_are_bold_but_their_arguments_stay_plain() {
        let text = render_with_color("bsc", HELP_DOCUMENTS[1].2, true);
        assert!(text.contains("\x1b[1m--stdin-filename\x1b[0m <PATH>"));
        assert!(text.contains("\x1b[1m--message-format\x1b[0m <FORMAT>"));
        assert_eq!(strip_ansi(&text), plain("bsc", HELP_DOCUMENTS[1].2));
    }

    #[test]
    fn a_bad_document_reports_its_error_instead_of_panicking() {
        assert!(plain("", "{broken").starts_with("invalid usage-language document: "));
    }
}

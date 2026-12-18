//! Parsing and rendering of the checked-in usage-language help documents.

use mingling::usage_lang::UsageLang;

/// Renders one embedded usage-language document with a program prefix on
/// every `Usage:` row.
///
/// A malformed document is a build-time test failure; should one reach a
/// running binary anyway, the error is shown instead of panicking.
#[must_use]
pub fn render(command_prefix: &str, source: &str) -> String {
    match UsageLang::try_from(source) {
        Ok(document) => document
            .to_string()
            .lines()
            .map(|line| match line.strip_prefix("Usage: ") {
                Some(rest) if command_prefix.is_empty() => format!("Usage: {rest}"),
                Some(rest) => format!("Usage: {command_prefix} {rest}"),
                None => line.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Err(error) => format!("invalid usage-language document: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::render;
    use mingling::usage_lang::UsageLang;

    const DOCUMENTS: [(&str, &str, &str); 3] = [
        ("bsc", "", include_str!("../usage/bsc.help")),
        ("check", "bsc", include_str!("../usage/check.help")),
        ("build", "bsc", include_str!("../usage/build.help")),
    ];

    #[test]
    fn embedded_help_documents_are_valid_usage_language() {
        for (name, prefix, source) in DOCUMENTS {
            UsageLang::try_from(source)
                .unwrap_or_else(|error| panic!("{name}.help did not parse: {error}"));
            assert!(render(prefix, source).contains("Usage: bsc"));
        }
    }
}

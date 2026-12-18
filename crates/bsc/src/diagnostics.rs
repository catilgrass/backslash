//! Human diagnostic rendering through `annotate-snippets`.
//!
//! The renderer interface takes one file's source, its display path, and one
//! diagnostic. JSON output does not use this module and remains byte-spanned.

use annotate_snippets::{AnnotationKind, Level, Renderer, Snippet};
use lang_frontend::{Diagnostic, Severity};
use std::fmt::Write as _;

/// Renders one diagnostic with a source snippet and optional terminal color.
#[must_use]
pub fn render(diagnostic: &Diagnostic, path: &str, source: &str, color: bool) -> String {
    let level = match diagnostic.severity {
        Severity::Error => Level::ERROR,
        Severity::Warning => Level::WARNING,
        Severity::Info => Level::INFO,
        Severity::Hint => Level::NOTE,
    }
    .with_name(format!(
        "{}[{}]",
        diagnostic.severity.as_str(),
        diagnostic.code
    ));
    let snippet = Snippet::source(source)
        .path(path)
        .annotation(AnnotationKind::Primary.span(diagnostic.span.start..diagnostic.span.end));
    let group = level
        .primary_title(diagnostic.message.as_str())
        .element(snippet);
    let painter = if color {
        Renderer::styled()
    } else {
        Renderer::plain()
    };
    let mut text = painter.render(&[group]);
    for note in &diagnostic.notes {
        let _ = writeln!(text, "note: {note}");
    }
    text.trim_end().to_owned()
}

#[cfg(test)]
mod tests {
    use super::render;
    use lang_frontend::{Diagnostic, Span};

    #[test]
    fn renders_code_message_path_and_snippet_without_color() {
        let source = "namespace ns;\nfn main() {\n    bad();\n}\n";
        let diagnostic = Diagnostic::error(
            "BSL3006",
            "name",
            Span::new(25, 28),
            "unknown command function `bad`",
        )
        .with_note("use a defined function");
        let text = render(&diagnostic, "bad.bsl", source, false);
        assert!(text.contains("error[BSL3006]: unknown command function `bad`"));
        assert!(text.contains("bad.bsl"));
        assert!(text.contains("    bad();"));
        assert!(text.contains("note: use a defined function"));
        assert!(!text.contains('\x1b'));
    }

    #[test]
    fn styled_rendering_uses_ansi_sequences() {
        let source = "namespace ns;\nfn main() {\n    bad();\n}\n";
        let diagnostic = Diagnostic::error("BSL3006", "name", Span::new(25, 28), "bad call");
        let text = render(&diagnostic, "bad.bsl", source, true);
        assert!(text.contains('\x1b'));
    }
}

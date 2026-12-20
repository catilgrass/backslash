//! Conservative indentation formatting built on lexer tokens.
//!
//! Formatting runs on the original source so conditional directives and every
//! conditional branch survive intact. Target filtering belongs to read-only
//! semantic queries.

use lang_frontend::{TokenKind, lex};

/// Reindents code lines from brace depth while preserving every non-leading
/// character, line ending, comment, blank line, conditional directive, and
/// token spelling.
#[must_use]
pub fn format_indentation(source: &str, tab_size: usize, insert_spaces: bool) -> String {
    let tab_size = tab_size.clamp(1, 32);
    let indentation_unit = if insert_spaces {
        " ".repeat(tab_size)
    } else {
        "\t".to_owned()
    };
    let lexed = lex(source);
    let mut formatted = String::with_capacity(source.len());
    let mut depth = 0_usize;
    let mut line_start = 0_usize;
    for line in source.split_inclusive('\n') {
        let line_end = line_start + line.len();
        let tokens = lexed
            .tokens
            .iter()
            .filter(|token| token.span.start >= line_start && token.span.start < line_end)
            .collect::<Vec<_>>();
        let whitespace = line
            .find(|character: char| !character.is_whitespace())
            .unwrap_or(line.len());
        let content = &line[whitespace..];
        if tokens.is_empty() || content.is_empty() {
            formatted.push_str(line);
        } else {
            let leading_closes = tokens
                .iter()
                .take_while(|token| token.kind == TokenKind::RBrace)
                .count();
            let indent = depth.saturating_sub(leading_closes);
            for _ in 0..indent {
                formatted.push_str(&indentation_unit);
            }
            formatted.push_str(content);
        }
        for token in tokens {
            match token.kind {
                TokenKind::LBrace => depth += 1,
                TokenKind::RBrace => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        line_start = line_end;
    }
    formatted
}

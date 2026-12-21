//! Nested selection spans for editor smart-select support.

use crate::{DocumentTarget, document_source_for, folding_spans_with_target};
use lang_frontend::{Span, TokenKind, lex};

/// Returns an innermost-to-outermost chain of spans containing `offset` for the
/// default target.
///
/// The chain starts with a zero-width cursor range, then includes matched
/// parentheses/braces/brackets, declaration and control spans, the current
/// line, and the whole document. Overlapping non-nested candidates are dropped
/// so each span strictly contains its predecessor.
#[must_use]
pub fn selection_spans(source: &str, offset: usize) -> Vec<Span> {
    selection_spans_with_target(source, offset, DocumentTarget::default())
}

/// Returns an innermost-to-outermost chain of spans containing `offset` for one
/// backend target.
#[must_use]
pub fn selection_spans_with_target(
    source: &str,
    offset: usize,
    target: DocumentTarget,
) -> Vec<Span> {
    let source = document_source_for(source, target);
    let source = source.as_str();
    let offset = offset.min(source.len());
    let current = Span::point(offset);
    let mut candidates = Vec::new();
    let lexed = lex(source);
    let mut opens: Vec<Span> = Vec::new();
    for token in &lexed.tokens {
        match token.kind {
            TokenKind::LParen | TokenKind::LBrace | TokenKind::LBracket => {
                opens.push(token.span);
            }
            TokenKind::RParen | TokenKind::RBrace | TokenKind::RBracket => {
                if let Some(open) = opens.pop() {
                    let span = Span::new(open.start, token.span.end);
                    if span.start <= offset && offset <= span.end {
                        candidates.push(span);
                    }
                }
            }
            _ => {}
        }
    }
    candidates.extend(
        folding_spans_with_target(source, target)
            .into_iter()
            .filter(|span| span.start <= offset && offset <= span.end),
    );
    let line_start = source[..offset].rfind('\n').map_or(0, |index| index + 1);
    let line_end = source[offset..]
        .find('\n')
        .map_or(source.len(), |index| offset + index);
    let line_end = if line_end > line_start && source.as_bytes()[line_end - 1] == b'\r' {
        line_end - 1
    } else {
        line_end
    };
    candidates.push(Span::new(line_start, line_end));
    candidates.push(Span::new(0, source.len()));
    candidates.sort_by_key(|span| (span.end - span.start, span.start));
    let mut result = vec![current];
    let mut previous = current;
    for candidate in candidates {
        if candidate.start <= previous.start
            && candidate.end >= previous.end
            && candidate != previous
        {
            result.push(candidate);
            previous = candidate;
        }
    }
    result
}

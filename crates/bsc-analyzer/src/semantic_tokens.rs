//! Semantic token classification for editor highlighting.

use crate::{
    DocumentAnalysis, DocumentGraph, DocumentSymbolKind, DocumentTarget, analyze_document_in_graph,
    analyze_document_with_target, document_source_for,
};
use lang_frontend::{Span, TokenKind, lex};
use std::collections::BTreeMap;

/// Semantic token categories in LSP legend order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SemanticTokenKind {
    /// Namespace or module identifier.
    Namespace,
    /// Function declaration or call.
    Function,
    /// Constant, variable, anchor, or hook state.
    Variable,
    /// Function parameter or hook binding.
    Parameter,
    /// Property or bound member.
    Property,
    /// Language keyword.
    Keyword,
    /// String or selector literal.
    String,
    /// Numeric literal, including NBT numbers.
    Number,
}

impl SemanticTokenKind {
    /// Index in the LSP semantic token legend.
    #[must_use]
    pub const fn index(self) -> u32 {
        match self {
            Self::Namespace => 0,
            Self::Function => 1,
            Self::Variable => 2,
            Self::Parameter => 3,
            Self::Property => 4,
            Self::Keyword => 5,
            Self::String => 6,
            Self::Number => 7,
        }
    }
}

/// One classified source token.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticToken {
    /// UTF-8 byte span of the token in the source snapshot.
    pub span: Span,
    /// Semantic category used by the editor.
    pub kind: SemanticTokenKind,
}

const fn kind_from_symbol(kind: DocumentSymbolKind) -> SemanticTokenKind {
    match kind {
        DocumentSymbolKind::Function => SemanticTokenKind::Function,
        DocumentSymbolKind::Parameter => SemanticTokenKind::Parameter,
        DocumentSymbolKind::State
        | DocumentSymbolKind::Variable
        | DocumentSymbolKind::Constant
        | DocumentSymbolKind::Enum
        | DocumentSymbolKind::EnumMember
        | DocumentSymbolKind::Struct
        | DocumentSymbolKind::Field
        | DocumentSymbolKind::Trait
        | DocumentSymbolKind::AssociatedType => SemanticTokenKind::Variable,
        DocumentSymbolKind::Namespace | DocumentSymbolKind::Use | DocumentSymbolKind::Hook => {
            SemanticTokenKind::Namespace
        }
    }
}

/// Classifies lexer tokens for the default target using resolved definitions and
/// occurrences.
///
/// The result is in source order and contains no overlapping token spans.
/// Unresolved identifiers are intentionally omitted so `TextMate` fallback stays
/// in charge of unknown or incomplete text.
#[must_use]
pub fn semantic_tokens(source: &str) -> Vec<SemanticToken> {
    semantic_tokens_with_target(source, DocumentTarget::default())
}

/// Classifies lexer tokens using resolved definitions and occurrences for one
/// backend target.
#[must_use]
pub fn semantic_tokens_with_target(source: &str, target: DocumentTarget) -> Vec<SemanticToken> {
    let analysis = analyze_document_with_target(source, target);
    classify_tokens(source, target, &analysis)
}

/// Classifies lexer tokens for one graph document.
///
/// Returns no tokens when `document_path` is not present in the graph.
#[must_use]
pub fn semantic_tokens_in_graph(
    graph: &DocumentGraph,
    document_path: &str,
    target: DocumentTarget,
) -> Vec<SemanticToken> {
    let Some(file) = graph.file(document_path) else {
        return Vec::new();
    };
    let Some(analysis) = analyze_document_in_graph(graph, document_path, target) else {
        return Vec::new();
    };
    classify_tokens(&file.source, target, &analysis)
}

fn classify_tokens(
    source: &str,
    target: DocumentTarget,
    analysis: &DocumentAnalysis,
) -> Vec<SemanticToken> {
    let mut kinds: BTreeMap<(usize, usize), SemanticTokenKind> = BTreeMap::new();
    for definition in &analysis.definitions {
        kinds.insert(
            (definition.range.start, definition.range.end),
            kind_from_symbol(definition.kind),
        );
    }
    for occurrence in &analysis.occurrences {
        let kind = occurrence.target_kind.map(kind_from_symbol).or_else(|| {
            occurrence.target.map_or_else(
                || {
                    occurrence.detail.as_deref().and_then(|detail| {
                        if detail.starts_with("builtin constant")
                            || detail.starts_with("standard-library const ")
                        {
                            Some(SemanticTokenKind::Variable)
                        } else if detail.starts_with("builtin type ") {
                            Some(SemanticTokenKind::Keyword)
                        } else if detail.starts_with("builtin ")
                            || detail.starts_with("standard-library fn ")
                        {
                            Some(SemanticTokenKind::Function)
                        } else {
                            None
                        }
                    })
                },
                |target| {
                    kinds.get(&(target.start, target.end)).copied().or_else(|| {
                        analysis
                            .definitions
                            .iter()
                            .find(|definition| definition.range == target)
                            .map(|definition| kind_from_symbol(definition.kind))
                    })
                },
            )
        });
        if let Some(kind) = kind {
            kinds.insert((occurrence.span.start, occurrence.span.end), kind);
        }
    }
    let active_source = document_source_for(source, target);
    let lexed = lex(&active_source);
    let mut tokens = Vec::new();
    for token in &lexed.tokens {
        let kind = match &token.kind {
            TokenKind::Keyword(_) => Some(SemanticTokenKind::Keyword),
            TokenKind::Text(_)
            | TokenKind::Json(_)
            | TokenKind::NbtText(_)
            | TokenKind::Selector(_) => Some(SemanticTokenKind::String),
            TokenKind::Integer(_) | TokenKind::NbtNumber(_) => Some(SemanticTokenKind::Number),
            TokenKind::Identifier(_) => kinds.get(&(token.span.start, token.span.end)).copied(),
            _ => None,
        };
        if let Some(kind) = kind {
            tokens.push(SemanticToken {
                span: token.span,
                kind,
            });
        }
    }
    tokens
}

//! Backend-conditional compilation directives.
//!
//! Directives are ordinary source lines whose first non-whitespace character
//! is `#`. Active code is copied unchanged; inactive code and directive lines
//! are replaced with spaces so byte offsets and line endings remain identical
//! for the lexer, parser, and diagnostics.

use crate::diagnostic::{Diagnostic, codes};
use crate::span::Span;
use mc_profile::profiles;
use std::collections::BTreeSet;

const PHASE: &str = "conditional";

/// Source after conditional directives have been applied.
pub struct PreprocessedSource {
    /// Source of the same byte length as the input, with inactive lines blanked.
    pub source: String,
    /// Errors in directive syntax, nesting, or condition identifiers.
    pub diagnostics: Vec<Diagnostic>,
}

/// Evaluates conditional directives for an exact selected backend version.
///
/// `target_version` must be one of the registered Minecraft version strings.
/// The returned source keeps the input byte length and line endings so later
/// frontend stages report spans in the original snapshot.
#[must_use]
pub fn preprocess(source: &str, target_version: &str) -> PreprocessedSource {
    debug_assert!(
        mc_profile::matched_version(target_version).is_some(),
        "target version `{target_version}` is not a registered Minecraft version"
    );
    let mut state = State {
        output: String::with_capacity(source.len()),
        diagnostics: Vec::new(),
        frames: Vec::new(),
        valid_conditions: valid_conditions(),
        selected_condition: condition_name(target_version),
    };
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        state.process_line(line, offset);
        offset += line.len();
    }
    state.finish();
    debug_assert_eq!(state.output.len(), source.len());
    PreprocessedSource {
        source: state.output,
        diagnostics: state.diagnostics,
    }
}

struct State {
    output: String,
    diagnostics: Vec<Diagnostic>,
    frames: Vec<Frame>,
    valid_conditions: BTreeSet<String>,
    selected_condition: String,
}

// The flags track independent parts of conditional state: whether the parent
// is active, whether a branch was already taken, whether the current branch is
// active, and whether #else has appeared.
#[allow(clippy::struct_excessive_bools)]
struct Frame {
    parent_active: bool,
    branch_taken: bool,
    active: bool,
    else_seen: bool,
    open_span: Span,
}

impl State {
    fn process_line(&mut self, line: &str, offset: usize) {
        let (line_content, line_ending) = split_line_ending(line);
        let mut detection = line_content;
        let mut bom_length = 0;
        if offset == 0
            && let Some(rest) = detection.strip_prefix('\u{feff}')
        {
            bom_length = detection.len() - rest.len();
            detection = rest;
        }
        let trimmed = detection.trim_start();
        let trimmed_offset = offset + bom_length + (detection.len() - trimmed.len());
        if trimmed.starts_with('#') {
            self.handle_directive(trimmed, trimmed_offset);
            self.push_masked(line_content.len(), line_ending);
        } else if self.is_active() {
            self.output.push_str(line);
        } else {
            self.push_masked(line_content.len(), line_ending);
        }
    }

    fn handle_directive(&mut self, trimmed: &str, offset: usize) {
        let after_hash = &trimmed[1..];
        let keyword_length = after_hash
            .find(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
            .unwrap_or(after_hash.len());
        let keyword = &after_hash[..keyword_length];
        let rest = &after_hash[keyword_length..];
        let directive_span = Span::new(offset, offset + trimmed.len());
        let keyword_span = Span::new(offset + 1, offset + 1 + keyword_length);
        let condition_offset = offset + 1 + keyword_length;

        match keyword {
            "if" | "elif" => {
                let condition_text = strip_comment(rest);
                let condition = if condition_text.trim().is_empty() {
                    self.syntax(
                        directive_span,
                        format!("missing condition after `#{keyword}`"),
                    );
                    false
                } else {
                    self.parse_condition(condition_text, condition_offset)
                };
                if keyword == "if" {
                    self.open_if(condition, directive_span);
                } else {
                    self.elif(condition, directive_span);
                }
            }
            "else" => {
                if !strip_comment(rest).trim().is_empty() {
                    self.syntax(directive_span, "unexpected tokens after `#else`");
                }
                self.else_branch(directive_span);
            }
            "endif" => {
                if !strip_comment(rest).trim().is_empty() {
                    self.syntax(directive_span, "unexpected tokens after `#endif`");
                }
                self.close_if(directive_span);
            }
            _ => {
                if keyword.is_empty() {
                    self.syntax(directive_span, "expected a conditional directive after `#`");
                } else {
                    self.syntax(
                        keyword_span,
                        format!(
                            "unknown conditional directive `#{keyword}`; expected `#if`, `#elif`, `#else`, or `#endif`"
                        ),
                    );
                }
            }
        }
    }

    fn open_if(&mut self, condition: bool, directive_span: Span) {
        let parent_active = self.is_active();
        let active = parent_active && condition;
        self.frames.push(Frame {
            parent_active,
            branch_taken: active,
            active,
            else_seen: false,
            open_span: directive_span,
        });
    }

    fn elif(&mut self, condition: bool, directive_span: Span) {
        let Some(frame) = self.frames.last_mut() else {
            self.syntax(directive_span, "`#elif` without a matching `#if`");
            return;
        };
        if frame.else_seen {
            frame.active = false;
            self.syntax(directive_span, "`#elif` cannot follow `#else`");
            return;
        }
        let active = frame.parent_active && !frame.branch_taken && condition;
        frame.active = active;
        if active {
            frame.branch_taken = true;
        }
    }

    fn else_branch(&mut self, directive_span: Span) {
        let Some(frame) = self.frames.last_mut() else {
            self.syntax(directive_span, "`#else` without a matching `#if`");
            return;
        };
        if frame.else_seen {
            frame.active = false;
            self.syntax(directive_span, "duplicate `#else` in a conditional block");
            return;
        }
        frame.else_seen = true;
        frame.active = frame.parent_active && !frame.branch_taken;
        if frame.active {
            frame.branch_taken = true;
        }
    }

    fn close_if(&mut self, directive_span: Span) {
        if self.frames.pop().is_none() {
            self.syntax(directive_span, "`#endif` without a matching `#if`");
        }
    }

    fn finish(&mut self) {
        let frames = std::mem::take(&mut self.frames);
        for frame in frames {
            self.syntax(
                frame.open_span,
                "unterminated conditional block; expected `#endif`",
            );
        }
    }

    fn parse_condition(&mut self, text: &str, base: usize) -> bool {
        let valid_conditions = &self.valid_conditions;
        let selected_condition = &self.selected_condition;
        let diagnostics = &mut self.diagnostics;
        let mut parser = ConditionParser {
            text,
            base,
            position: 0,
            valid_conditions,
            selected_condition,
            diagnostics,
        };
        parser.parse().unwrap_or(false)
    }

    fn is_active(&self) -> bool {
        self.frames.last().is_none_or(|frame| frame.active)
    }

    fn push_masked(&mut self, content_length: usize, line_ending: &str) {
        self.output.extend(std::iter::repeat_n(' ', content_length));
        self.output.push_str(line_ending);
    }

    fn syntax(&mut self, span: Span, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(codes::SYNTAX, PHASE, span, message));
    }
}

struct ConditionParser<'a> {
    text: &'a str,
    base: usize,
    position: usize,
    valid_conditions: &'a BTreeSet<String>,
    selected_condition: &'a str,
    diagnostics: &'a mut Vec<Diagnostic>,
}

impl ConditionParser<'_> {
    fn parse(&mut self) -> Option<bool> {
        let value = self.parse_or()?;
        self.skip_whitespace();
        if self.position < self.text.len() {
            let start = self.position;
            let end = self.next_character_end();
            self.syntax(
                Span::new(self.base + start, self.base + end),
                "unexpected token in backend condition",
            );
            None
        } else {
            Some(value)
        }
    }

    fn parse_or(&mut self) -> Option<bool> {
        let mut value = self.parse_and()?;
        while self.consume("||") {
            let right = self.parse_and()?;
            value = value || right;
        }
        Some(value)
    }

    fn parse_and(&mut self) -> Option<bool> {
        let mut value = self.parse_unary()?;
        while self.consume("&&") {
            let right = self.parse_unary()?;
            value = value && right;
        }
        Some(value)
    }

    fn parse_unary(&mut self) -> Option<bool> {
        if self.consume("!") {
            let value = self.parse_unary()?;
            Some(!value)
        } else {
            self.parse_primary()
        }
    }

    fn parse_primary(&mut self) -> Option<bool> {
        self.skip_whitespace();
        if self.position >= self.text.len() {
            self.syntax(
                Span::point(self.base + self.position),
                "expected a backend condition",
            );
            return None;
        }
        let character = self.text[self.position..]
            .chars()
            .next()
            .unwrap_or_else(|| unreachable!("position is inside the condition"));
        if character == '(' {
            self.position += 1;
            let value = self.parse_or()?;
            if !self.consume(")") {
                self.syntax(
                    Span::point(self.base + self.position),
                    "expected `)` after backend condition",
                );
                return None;
            }
            return Some(value);
        }
        if !(character.is_ascii_alphabetic() || character == '_') {
            let end = self.position + character.len_utf8();
            self.syntax(
                Span::new(self.base + self.position, self.base + end),
                "expected a backend condition",
            );
            return None;
        }

        let start = self.position;
        let mut end = start;
        for (relative, character) in self.text[start..].char_indices() {
            if relative == 0 || character.is_ascii_alphanumeric() || character == '_' {
                end = start + relative + character.len_utf8();
            } else {
                break;
            }
        }
        let name = &self.text[start..end];
        self.position = end;
        let span = Span::new(self.base + start, self.base + end);
        if name == "true" {
            return Some(true);
        }
        if name == "false" {
            return Some(false);
        }
        if self.valid_conditions.contains(name) {
            return Some(name == self.selected_condition);
        }
        self.diagnostics.push(
            Diagnostic::error(
                codes::UNKNOWN_NAME,
                PHASE,
                span,
                format!("unknown backend condition `{name}`"),
            )
            .with_note(
                "conditions use `BACKEND_` followed by a registered Minecraft version with dots replaced by underscores, for example `BACKEND_1_20_1`",
            ),
        );
        Some(false)
    }

    fn consume(&mut self, token: &str) -> bool {
        self.skip_whitespace();
        if self.text[self.position..].starts_with(token) {
            self.position += token.len();
            true
        } else {
            false
        }
    }

    fn skip_whitespace(&mut self) {
        while let Some(character) = self.text[self.position..].chars().next() {
            if character.is_whitespace() {
                self.position += character.len_utf8();
            } else {
                break;
            }
        }
    }

    fn next_character_end(&self) -> usize {
        let rest = &self.text[self.position..];
        let Some(character) = rest.chars().next() else {
            return self.position;
        };
        self.position + character.len_utf8()
    }

    fn syntax(&mut self, span: Span, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(codes::SYNTAX, PHASE, span, message));
    }
}

fn valid_conditions() -> BTreeSet<String> {
    profiles()
        .iter()
        .flat_map(|profile| profile.versions.iter().copied())
        .map(condition_name)
        .collect()
}

fn condition_name(version: &str) -> String {
    let mut name = String::from("BACKEND_");
    name.push_str(&version.replace('.', "_"));
    name
}

fn strip_comment(text: &str) -> &str {
    text.find("//").map_or(text, |index| &text[..index])
}

fn split_line_ending(line: &str) -> (&str, &str) {
    let without_lf = line.strip_suffix('\n').unwrap_or(line);
    let content = without_lf.strip_suffix('\r').unwrap_or(without_lf);
    (content, &line[content.len()..])
}

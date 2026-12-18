//! Definition, occurrence, and scope queries over analyzed documents.

#![allow(clippy::too_many_lines)]

use bsc_analyzer::{CompletionContext, DocumentSymbolKind, analyze_document, completion_context};

fn nth_offset(source: &str, needle: &str, occurrence: usize) -> usize {
    source
        .match_indices(needle)
        .nth(occurrence)
        .unwrap_or_else(|| unreachable!("missing {needle:?} occurrence {occurrence}"))
        .0
}

#[test]
fn definitions_and_occurrences_follow_compiler_scoping() {
    let source = "\
namespace demo;
use std.exe;
use std.anchor;
const LIMIT = 2;
fn helper(a: Int) -> Int {
    let b = a + LIMIT;
    return b;
}
fn main() {
    let x = helper(LIMIT);
    let mark = anchor.spawn(1, 2, 3);
    anchor.destroy(mark);
    tellraw(select(@a, p => p.scores.selx >= LIMIT), \"select\");
}
hook player.hurt(player, _) {
    state hits = 0;
    hits = hits + 1;
    tellraw(player, \"hit\");
    tellraw(self, \"self\");
    if hits >= LIMIT {
        hits = 0;
    }
}
";
    let analysis = analyze_document(source);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );

    let find_definition = |name: &str| {
        analysis
            .definitions
            .iter()
            .find(|definition| definition.name == name)
            .unwrap_or_else(|| unreachable!("missing definition {name}"))
    };
    let helper = find_definition("helper");
    assert_eq!(helper.kind, DocumentSymbolKind::Function);
    assert_eq!(helper.detail, "fn helper(a: Int) -> Int");
    assert_eq!(find_definition("LIMIT").kind, DocumentSymbolKind::Constant);
    assert_eq!(find_definition("LIMIT").detail, "const LIMIT = 2");
    assert_eq!(find_definition("b").detail, "let b: Int");
    assert_eq!(find_definition("mark").detail, "anchor mark");
    assert_eq!(find_definition("hits").kind, DocumentSymbolKind::State);
    assert_eq!(find_definition("hits").detail, "state hits = 0");
    assert_eq!(
        find_definition("player").kind,
        DocumentSymbolKind::Parameter
    );
    assert_eq!(
        find_definition("player").detail,
        "hook binding player: Entity"
    );

    let helper_offset = source.find("helper(LIMIT)").unwrap();
    let target = analysis.target_at(helper_offset).unwrap();
    assert_eq!(target.name, "helper");
    assert_eq!(target.range, helper.range);

    let parameter_offset = source.find("a + LIMIT").unwrap();
    assert_eq!(
        analysis.target_at(parameter_offset).unwrap().detail,
        "param a: Int"
    );
    let constant_offset = source.find("a + LIMIT").unwrap() + 4;
    assert_eq!(analysis.target_at(constant_offset).unwrap().name, "LIMIT");
    let local_offset = source.find("return b").unwrap() + 7;
    assert_eq!(analysis.target_at(local_offset).unwrap().name, "b");
    let anchor_offset = source.find("anchor.destroy(mark)").unwrap() + 15;
    assert_eq!(
        analysis.target_at(anchor_offset).unwrap().detail,
        "anchor mark"
    );
    let state_offset = source.find("hits = hits + 1").unwrap() + 7;
    assert_eq!(analysis.target_at(state_offset).unwrap().name, "hits");
    let binding_offset = source.find("tellraw(player").unwrap() + 8;
    assert_eq!(analysis.target_at(binding_offset).unwrap().name, "player");
    let self_offset = source.find("tellraw(self").unwrap() + 8;
    assert_eq!(analysis.target_at(self_offset).unwrap().name, "player");

    assert_eq!(
        nth_offset(source, "LIMIT", 0),
        source.find("const LIMIT").unwrap() + 6
    );
    let binder = find_definition("p");
    assert_eq!(binder.detail, "selector binder p");
    assert_eq!(
        analysis
            .target_at(source.find("p =>").unwrap())
            .unwrap()
            .name,
        "p"
    );

    let main_body_offset = source.find("anchor.destroy(mark)").unwrap();
    let visible = analysis
        .visible_definitions(main_body_offset)
        .into_iter()
        .map(|definition| definition.name.as_str())
        .collect::<Vec<_>>();
    assert!(visible.contains(&"main"));
    assert!(visible.contains(&"helper"));
    assert!(visible.contains(&"LIMIT"));
    assert!(visible.contains(&"x"));
    assert!(visible.contains(&"mark"));
    assert!(!visible.contains(&"b"));
    assert!(!visible.contains(&"hits"));
    assert!(!visible.contains(&"player"));
    assert!(!visible.contains(&"p"));
}

#[test]
fn completion_context_suppresses_strings_selectors_and_line_comments() {
    let source = "namespace demo;\nuse std.exe;\nfn main() {\n    let x = 1;\n    tellraw(@a, \"hello\");\n    // comment text\n    let y = x;\n}\n";
    let code = source.find("let x").unwrap();
    assert_eq!(completion_context(source, code), CompletionContext::Code);
    assert_eq!(
        completion_context(source, source.find("hello").unwrap()),
        CompletionContext::String
    );
    assert_eq!(
        completion_context(source, source.find("@a").unwrap() + 1),
        CompletionContext::String
    );
    assert_eq!(
        completion_context(source, source.find("comment").unwrap()),
        CompletionContext::Comment
    );
    let unterminated = "namespace demo;\nfn main() { raw(\"abc";
    assert_eq!(
        completion_context(unterminated, unterminated.len()),
        CompletionContext::String
    );
}

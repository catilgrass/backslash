//! Definition, occurrence, and scope queries over analyzed documents.

#![allow(clippy::too_many_lines)]

use bsc_analyzer::{
    CompletionContext, DocumentSymbolKind, DocumentTarget, ProfileId, SemanticTokenKind,
    TargetError, analyze_document, analyze_document_with_target, comment_folding_spans,
    completion_context, folding_spans, folding_spans_with_target, format_indentation,
    selection_spans, semantic_tokens, semantic_tokens_with_target, signature_help,
    signature_help_with_target, supported_hook_events,
};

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
fn selector_constants_resolve_in_document_queries() {
    let source = "\
namespace demo;
use std.exe;
const ALL = @a;
const NORMAL = select(@a, p => p.gamemode != \"spectator\");
fn main() {
    execute as NORMAL {
        tellraw(ALL, \"hi\");
    };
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
    let all = find_definition("ALL");
    assert_eq!(all.kind, DocumentSymbolKind::Constant);
    assert_eq!(all.detail, "const ALL = @a");
    let normal = find_definition("NORMAL");
    assert_eq!(normal.kind, DocumentSymbolKind::Constant);
    assert_eq!(
        normal.detail,
        "const NORMAL = select(@a, p => p.gamemode != \"spectator\")"
    );
    let binder = find_definition("p");
    assert_eq!(binder.detail, "selector binder p");

    let normal_offset = source.find("execute as NORMAL").unwrap() + "execute as ".len();
    let normal_target = analysis
        .target_at(normal_offset)
        .unwrap_or_else(|| unreachable!("missing NORMAL reference"));
    assert_eq!(normal_target.name, "NORMAL");
    assert_eq!(normal_target.range, normal.range);
    let all_offset = source.find("tellraw(ALL").unwrap() + "tellraw(".len();
    let all_target = analysis
        .target_at(all_offset)
        .unwrap_or_else(|| unreachable!("missing ALL reference"));
    assert_eq!(all_target.name, "ALL");
    assert_eq!(all_target.range, all.range);
}

#[test]
fn nbt_constants_resolve_in_document_queries_and_string_contexts() {
    let source = r#"namespace demo;
use std.exe;
const TAG = { display: { Name: '{"text":"Hi"}' }, Flag: 1b };
const ITEM = { tag: TAG };
fn main() {
    const LOCAL = { nested: TAG, count: 2b };
    mc_summon("minecraft:armor_stand", 0, 64, 0, ITEM);
    mc_give(@a, "minecraft:stone" + LOCAL, 1);
    let found = block_nbt_matches(TAG);
}
"#;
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
    let tag = find_definition("TAG");
    assert_eq!(tag.kind, DocumentSymbolKind::Constant);
    assert!(tag.detail.starts_with("const TAG = {"));
    let item = find_definition("ITEM");
    assert_eq!(item.kind, DocumentSymbolKind::Constant);
    let local = find_definition("LOCAL");
    assert_eq!(local.kind, DocumentSymbolKind::Constant);

    let tag_in_item_offset = source.find("{ tag: TAG }").unwrap() + "{ tag: ".len();
    let tag_in_item = analysis
        .target_at(tag_in_item_offset)
        .unwrap_or_else(|| unreachable!("missing TAG reference in ITEM"));
    assert_eq!(tag_in_item.range, tag.range);
    let tag_in_local_offset = source.find("nested: TAG").unwrap() + "nested: ".len();
    let tag_in_local = analysis
        .target_at(tag_in_local_offset)
        .unwrap_or_else(|| unreachable!("missing TAG reference in LOCAL"));
    assert_eq!(tag_in_local.range, tag.range);
    let tag_in_match_offset =
        source.find("block_nbt_matches(TAG)").unwrap() + "block_nbt_matches(".len();
    let tag_in_match = analysis
        .target_at(tag_in_match_offset)
        .unwrap_or_else(|| unreachable!("missing TAG reference in block_nbt_matches"));
    assert_eq!(tag_in_match.range, tag.range);
    let item_offset = source.find("0, ITEM").unwrap() + "0, ".len();
    let item_target = analysis
        .target_at(item_offset)
        .unwrap_or_else(|| unreachable!("missing ITEM reference"));
    assert_eq!(item_target.range, item.range);
    let local_offset = source.find("\" + LOCAL").unwrap() + "\" + ".len();
    let local_target = analysis
        .target_at(local_offset)
        .unwrap_or_else(|| unreachable!("missing LOCAL reference"));
    assert_eq!(local_target.range, local.range);

    let string_offset = source.find("Hi").unwrap();
    assert_eq!(
        completion_context(source, string_offset),
        CompletionContext::String
    );
}

#[test]
fn text_constants_resolve_in_document_queries() {
    let source = r#"namespace demo;
use std.exe;
const PREFIX = "value: ";
const MESSAGE = "prefix: " + PREFIX;
const PREDICATE = json {"condition": "minecraft:weather_check", "raining": true};
fn main() {
    const LOCAL = "local";
    tellraw(@a, MESSAGE);
    actionbar(@a, PREFIX);
    if predicate_matches(PREDICATE) > 0 {
        tellraw(@a, "inside: " + LOCAL);
    };
}
"#;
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
    let prefix = find_definition("PREFIX");
    assert_eq!(prefix.kind, DocumentSymbolKind::Constant);
    assert_eq!(prefix.detail, "const PREFIX = \"value: \"");
    let message = find_definition("MESSAGE");
    assert_eq!(message.kind, DocumentSymbolKind::Constant);
    assert_eq!(message.detail, "const MESSAGE = \"prefix: \" + PREFIX");
    let predicate = find_definition("PREDICATE");
    assert_eq!(predicate.kind, DocumentSymbolKind::Constant);
    assert!(predicate.detail.starts_with("const PREDICATE = json {"));
    let local = find_definition("LOCAL");
    assert_eq!(local.kind, DocumentSymbolKind::Constant);

    let prefix_in_message_offset = source.find("const MESSAGE = \"prefix: \" + ").unwrap()
        + "const MESSAGE = \"prefix: \" + ".len();
    let prefix_in_message = analysis
        .target_at(prefix_in_message_offset)
        .unwrap_or_else(|| unreachable!("missing PREFIX reference in MESSAGE"));
    assert_eq!(prefix_in_message.range, prefix.range);
    let message_offset = source.find("tellraw(@a, MESSAGE)").unwrap() + "tellraw(@a, ".len();
    let message_target = analysis
        .target_at(message_offset)
        .unwrap_or_else(|| unreachable!("missing MESSAGE reference"));
    assert_eq!(message_target.range, message.range);
    let prefix_offset = source.find("actionbar(@a, PREFIX)").unwrap() + "actionbar(@a, ".len();
    let prefix_target = analysis
        .target_at(prefix_offset)
        .unwrap_or_else(|| unreachable!("missing PREFIX reference in actionbar"));
    assert_eq!(prefix_target.range, prefix.range);
    let predicate_offset =
        source.find("predicate_matches(PREDICATE)").unwrap() + "predicate_matches(".len();
    let predicate_target = analysis
        .target_at(predicate_offset)
        .unwrap_or_else(|| unreachable!("missing PREDICATE reference"));
    assert_eq!(predicate_target.range, predicate.range);
    let local_offset = source.find("\"inside: \" + LOCAL").unwrap() + "\"inside: \" + ".len();
    let local_target = analysis
        .target_at(local_offset)
        .unwrap_or_else(|| unreachable!("missing LOCAL reference"));
    assert_eq!(local_target.range, local.range);
}

#[test]
fn completion_context_treats_json_literals_as_strings() {
    let source = "const JSON = json {\"a\": \"value\"};";
    let offset = source.find("value").unwrap_or(0);
    assert_eq!(
        completion_context(source, offset),
        CompletionContext::String
    );
}

#[test]
fn semantic_tokens_classify_json_literals_as_strings() {
    let source = "namespace demo;\nconst DATA = json {\"a\": true};\nfn main() {}\n";
    let tokens = semantic_tokens(source);
    let json = tokens
        .iter()
        .find(|token| source[token.span.start..token.span.end].starts_with("json {"))
        .unwrap_or_else(|| unreachable!("missing JSON literal token"));
    assert_eq!(json.kind, SemanticTokenKind::String);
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
    let unterminated = "namespace demo;\nuse std.exe;\nfn main() { tellraw(@a, \"abc";
    assert_eq!(
        completion_context(unterminated, unterminated.len()),
        CompletionContext::String
    );
}

#[test]
fn signature_help_tracks_user_and_builtin_calls_and_arguments() {
    let source = "namespace demo;\nuse std.exe;\nfn helper(a: Int, b: Int) -> Int { return a + b; }\nfn main() {\n    let x = helper(1, 2);\n    let y = helper(10, 20) + helper(3, 4);\n    tellraw(@a, \"ok\");\n}\n";
    let first_call = source.find("helper(1, 2)").unwrap();
    let first = signature_help(source, first_call + 7).unwrap();
    assert_eq!(first.label, "fn helper(a: Int, b: Int) -> Int");
    assert_eq!(first.parameters, ["a: Int", "b: Int"]);
    assert_eq!(first.active_parameter, 0);
    let second_argument = signature_help(source, first_call + 10).unwrap();
    assert_eq!(second_argument.active_parameter, 1);
    let nested_call = source.find("helper(3, 4)").unwrap();
    let nested = signature_help(source, nested_call + 8).unwrap();
    assert_eq!(nested.label, "fn helper(a: Int, b: Int) -> Int");
    assert_eq!(nested.active_parameter, 0);
    let tellraw = source.find("tellraw(@a").unwrap() + 8;
    let builtin = signature_help(source, tellraw).unwrap();
    assert_eq!(builtin.label, "tellraw(selector, text)");
    assert_eq!(builtin.parameters, ["selector", "text"]);
    assert_eq!(builtin.active_parameter, 0);
    let text = source.find("\"ok\"").unwrap() + 1;
    assert_eq!(signature_help(source, text).unwrap().active_parameter, 1);
    assert!(signature_help(source, source.find("namespace").unwrap()).is_none());
}

#[test]
fn folding_spans_cover_declarations_and_nested_control_blocks() {
    let source = "namespace demo;\nuse std.exe;\nconst LIMIT = 2;\nfn helper(a: Int) -> Int {\n    if a > LIMIT {\n        return a;\n    }\n    return LIMIT;\n}\nfn main() {\n    let x = helper(1);\n    while x > 0 {\n        x = x - 1;\n    }\n    execute positioned 0 0 0 {\n        tellraw(@a, \"ok\");\n    }\n}\n";
    let spans = folding_spans(source);
    let text = |span: bsc_analyzer::Span| &source[span.start..span.end];
    assert!(
        spans
            .iter()
            .any(|span| text(*span).starts_with("fn helper"))
    );
    assert!(spans.iter().any(|span| text(*span).starts_with("fn main")));
    assert!(
        spans
            .iter()
            .any(|span| text(*span).starts_with("if a > LIMIT"))
    );
    assert!(
        spans
            .iter()
            .any(|span| text(*span).starts_with("while x > 0"))
    );
    assert!(
        spans
            .iter()
            .any(|span| text(*span).starts_with("execute positioned"))
    );
    assert!(spans.iter().all(|span| span.start < span.end));
}

#[test]
fn semantic_tokens_classify_resolved_names_keywords_and_literals() {
    let source = "namespace demo;\nuse std.exe;\nconst LIMIT = 2;\nconst TAG = { Name: 'x', Count: 1b };\nfn helper(a: Int) -> Int {\n    let b = a + LIMIT;\n    return b;\n}\nfn main() { let x = helper(1); }\n";
    let tokens = semantic_tokens(source);
    let kinds_for = |needle: &str| {
        tokens
            .iter()
            .filter(|token| &source[token.span.start..token.span.end] == needle)
            .map(|token| token.kind)
            .collect::<Vec<_>>()
    };
    assert!(
        kinds_for("helper")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::Function)
    );
    assert!(
        kinds_for("LIMIT")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::Variable)
    );
    assert!(
        kinds_for("b")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::Variable)
    );
    assert!(
        kinds_for("a")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::Parameter)
    );
    assert!(
        kinds_for("fn")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::Keyword)
    );
    assert!(
        kinds_for("1")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::Number)
    );
    assert!(
        kinds_for("'x'")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::String)
    );
    assert!(
        kinds_for("1b")
            .iter()
            .all(|kind| *kind == SemanticTokenKind::Number)
    );
    assert!(
        tokens
            .windows(2)
            .all(|pair| pair[0].span.end <= pair[1].span.start)
    );
}

#[test]
fn formatting_reindents_braces_but_preserves_content_comments_and_blank_lines() {
    let source = "namespace demo;\n\nfn main() {\nlet x = 1;\n  // keep this comment\nif x > 0 {\ntellraw(@a, \"{text}\");\n} else {\nlet y = 2;\n}\n}\n";
    let formatted = format_indentation(source, 4, true);
    assert_eq!(
        formatted,
        "namespace demo;\n\nfn main() {\n    let x = 1;\n  // keep this comment\n    if x > 0 {\n        tellraw(@a, \"{text}\");\n    } else {\n        let y = 2;\n    }\n}\n"
    );
    assert!(format_indentation(source, 4, false).contains("\n\tlet x = 1;"));
    assert_eq!(
        format_indentation(source, 4, true)
            .matches("// keep this comment")
            .count(),
        1
    );
}

#[test]
fn supported_hook_events_match_the_backend_capability_set() {
    let events = supported_hook_events();
    assert!(events.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(events.contains(&"tick".to_owned()));
    assert!(events.contains(&"player.hurt".to_owned()));
    assert!(events.contains(&"player.filled_bucket".to_owned()));
    assert!(events.contains(&"block.place".to_owned()));
    assert!(events.contains(&"player.effects_changed".to_owned()));
    assert!(events.contains(&"player.used_ender_eye".to_owned()));
    assert!(events.contains(&"block.bee_nest_destroyed".to_owned()));
    assert!(events.contains(&"player.fall_from_height".to_owned()));
    assert!(events.contains(&"player.bred_animals".to_owned()));
    assert!(events.contains(&"player.slept_in_bed".to_owned()));
    assert!(events.contains(&"player.traded_with_villager".to_owned()));
    assert!(events.contains(&"player.enchanted_item".to_owned()));
    assert!(events.contains(&"player.brewed_potion".to_owned()));
    assert!(events.contains(&"player.target_hit".to_owned()));
    assert!(events.contains(&"player.constructed_beacon".to_owned()));
    assert!(events.contains(&"player.levitation".to_owned()));
    assert!(events.contains(&"player.channeled_lightning".to_owned()));
    assert!(events.contains(&"player.ride_entity_in_lava".to_owned()));
    assert!(events.contains(&"player.lightning_strike".to_owned()));
    assert!(events.contains(&"player.mined_stone".to_owned()));
    assert!(events.contains(&"player.mined_cobblestone".to_owned()));
    assert!(events.contains(&"player.mined_deepslate".to_owned()));
    assert!(events.contains(&"player.mined_dirt".to_owned()));
    assert!(events.contains(&"player.mined_grass_block".to_owned()));
    assert!(events.contains(&"player.mined_sand".to_owned()));
    assert!(events.contains(&"player.mined_gravel".to_owned()));
    assert!(events.contains(&"player.mined_oak_log".to_owned()));
    assert!(events.contains(&"player.mined_iron_ore".to_owned()));
    assert!(events.contains(&"player.mined_coal_ore".to_owned()));
    assert!(events.contains(&"player.mined_copper_ore".to_owned()));
    assert!(events.contains(&"player.mined_gold_ore".to_owned()));
    assert!(events.contains(&"player.mined_diamond_ore".to_owned()));
    assert!(events.contains(&"player.mined_redstone_ore".to_owned()));
    assert!(events.contains(&"player.mined_emerald_ore".to_owned()));
    assert!(events.contains(&"player.mined_lapis_ore".to_owned()));
    assert!(events.contains(&"player.mined_netherrack".to_owned()));
    assert!(events.contains(&"player.mined_granite".to_owned()));
    assert!(events.contains(&"player.mined_diorite".to_owned()));
    assert!(events.contains(&"player.mined_andesite".to_owned()));
    assert!(events.contains(&"player.mined_tuff".to_owned()));
    assert!(events.contains(&"player.mined_basalt".to_owned()));
    assert!(events.contains(&"player.mined_blackstone".to_owned()));
    assert!(events.contains(&"player.mined_end_stone".to_owned()));
    assert!(events.contains(&"player.mined_obsidian".to_owned()));
    assert!(events.contains(&"stat".to_owned()));
    assert!(!events.contains(&"block.break".to_owned()));
    assert_eq!(events.len(), 58);
}

#[test]
fn selection_spans_expand_from_parentheses_to_function_line_and_document() {
    let source = "namespace demo;\nfn main() {\n    let x = helper(1);\n}\n";
    let offset = source.find("1)").unwrap();
    let spans = selection_spans(source, offset);
    assert_eq!(spans[0].start, offset);
    assert_eq!(spans[0].end, offset);
    assert_eq!(&source[spans[1].start..spans[1].end], "(1)");
    assert!(
        spans
            .iter()
            .any(|span| source[span.start..span.end].starts_with("fn main"))
    );
    assert!(
        spans
            .iter()
            .any(|span| source[span.start..span.end].contains("let x = helper(1);"))
    );
    assert_eq!(spans.last().unwrap().start, 0);
    assert_eq!(spans.last().unwrap().end, source.len());
    assert!(spans.windows(2).all(|pair| {
        pair[0].start >= pair[1].start
            && pair[0].end <= pair[1].end
            && (pair[0].start != pair[1].start || pair[0].end != pair[1].end)
    }));
}

#[test]
fn comment_folding_spans_cover_consecutive_line_comments_only() {
    let source = "namespace demo;\n// first\n// second\n// third\nfn main() {}\n\n// single\n";
    let spans = comment_folding_spans(source);
    let block = spans
        .iter()
        .find(|span| source[span.start..span.end].contains("// second"))
        .unwrap();
    assert_eq!(
        &source[block.start..block.end],
        "// first\n// second\n// third"
    );
    assert_eq!(
        spans
            .iter()
            .filter(|span| &source[span.start..span.end] == "// single")
            .count(),
        1
    );
    assert_eq!(spans.len(), 2);
}

#[test]
fn document_queries_use_default_target_conditionals() {
    let source = r"namespace conditional;
use std.exe;
#if BACKEND_1_20_1
fn active_helper(value: Int) -> Int {
    return value;
}
fn main() {
    let chosen = active_helper(1);
}
#elif BACKEND_1_20_4
fn preview_helper(value: Int) -> Int {
    return value;
}
fn preview_caller() -> Int {
    return preview_helper(1);
}
#endif
";
    let analysis = analyze_document(source);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let names: Vec<&str> = analysis
        .definitions
        .iter()
        .map(|definition| definition.name.as_str())
        .collect();
    assert!(names.contains(&"active_helper"), "{names:?}");
    assert!(names.contains(&"main"), "{names:?}");
    assert!(!names.contains(&"preview_helper"), "{names:?}");
    assert!(!names.contains(&"preview_caller"), "{names:?}");

    let folds = folding_spans(source);
    let has_fold = |needle: &str| {
        folds
            .iter()
            .any(|span| source[span.start..span.end].starts_with(needle))
    };
    assert!(has_fold("fn active_helper"), "{folds:?}");
    assert!(has_fold("fn main"), "{folds:?}");
    assert!(!has_fold("fn preview_helper"), "{folds:?}");
    assert!(!has_fold("fn preview_caller"), "{folds:?}");

    let tokens = semantic_tokens(source);
    assert!(
        tokens
            .iter()
            .any(|token| &source[token.span.start..token.span.end] == "active_helper")
    );
    assert!(
        !tokens
            .iter()
            .any(|token| &source[token.span.start..token.span.end] == "preview_helper")
    );
    assert!(
        !tokens
            .iter()
            .any(|token| &source[token.span.start..token.span.end] == "preview_caller")
    );

    let active_call = source.find("active_helper(1)").unwrap() + "active_helper(".len();
    let active_help = signature_help(source, active_call)
        .unwrap_or_else(|| unreachable!("active call signature"));
    assert_eq!(active_help.label, "fn active_helper(value: Int) -> Int");
    let inactive_call = source.find("preview_helper(1)").unwrap() + "preview_helper(".len();
    assert!(signature_help(source, inactive_call).is_none());
}

#[test]
fn document_queries_use_the_requested_target() {
    let source = r"namespace requested;
#if BACKEND_1_20_1
fn one() -> Int { return 1; }
#elif BACKEND_1_20_4
fn four() -> Int { return 4; }
#endif
fn main() {
#if BACKEND_1_20_1
    let value = one() + 1;
#elif BACKEND_1_20_4
    let value = four() + 1;
#endif
}
";
    let target = DocumentTarget::resolve("1.20.4").unwrap();
    let analysis = analyze_document_with_target(source, target);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let names: Vec<&str> = analysis
        .definitions
        .iter()
        .map(|definition| definition.name.as_str())
        .collect();
    assert!(names.contains(&"four"), "{names:?}");
    assert!(names.contains(&"main"), "{names:?}");
    assert!(!names.contains(&"one"), "{names:?}");

    let folds = folding_spans_with_target(source, target);
    let has_fold = |needle: &str| {
        folds
            .iter()
            .any(|span| source[span.start..span.end].starts_with(needle))
    };
    assert!(has_fold("fn four"), "{folds:?}");
    assert!(has_fold("fn main"), "{folds:?}");
    assert!(!has_fold("fn one"), "{folds:?}");

    let tokens = semantic_tokens_with_target(source, target);
    assert!(
        tokens
            .iter()
            .any(|token| &source[token.span.start..token.span.end] == "four")
    );
    assert!(
        !tokens
            .iter()
            .any(|token| &source[token.span.start..token.span.end] == "one")
    );

    let active_call = source.find("four() + 1").unwrap() + "four(".len();
    let help = signature_help_with_target(source, active_call, target)
        .unwrap_or_else(|| unreachable!("requested call signature"));
    assert_eq!(help.label, "fn four() -> Int");
    let inactive_call = source.find("one() + 1").unwrap() + "one(".len();
    assert!(signature_help_with_target(source, inactive_call, target).is_none());
}

#[test]
fn document_target_rejects_planned_and_unknown_versions() {
    let target = DocumentTarget::resolve("1.20.4").unwrap();
    assert_eq!(target.profile(), ProfileId::V1_20_3);
    assert!(matches!(
        DocumentTarget::resolve("1.21.2"),
        Err(TargetError::Planned(_))
    ));
    assert!(matches!(
        DocumentTarget::resolve("9.9.9"),
        Err(TargetError::Unknown(_))
    ));
}

#[test]
fn formatting_preserves_conditional_directives_and_all_branches() {
    let source = "namespace demo;\nfn main() {\n#if BACKEND_1_20_1\ntellraw(@a, \"one\");\n#else\ntellraw(@a, \"other\");\n#endif\n}\n";
    let formatted = format_indentation(source, 4, true);
    assert_eq!(
        formatted,
        "namespace demo;\nfn main() {\n    #if BACKEND_1_20_1\n    tellraw(@a, \"one\");\n    #else\n    tellraw(@a, \"other\");\n    #endif\n}\n"
    );
}

#[test]
fn raw_interpolation_occurrences_resolve_in_document_queries() {
    let source = "\
namespace rawdoc;
const LIMIT = 2;
fn main() {
    raw {
        /say {{LIMIT}};
    };
}
";
    let analysis = analyze_document(source);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let definition = analysis
        .definitions
        .iter()
        .find(|definition| definition.name == "LIMIT")
        .unwrap_or_else(|| unreachable!("missing LIMIT definition"));
    let offset = nth_offset(source, "LIMIT", 1);
    let target = analysis
        .target_at(offset)
        .unwrap_or_else(|| unreachable!("missing raw interpolation target"));
    assert_eq!(target.name, "LIMIT");
    assert_eq!(target.range, definition.range);
}

//! Raw block and proc injection frontend tests.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for Vec; the
// test crate has no library API, so the allow is test-only.
#![allow(clippy::assert_is_empty)]
#![allow(clippy::literal_string_with_formatting_args)]

use lang_frontend::{
    AnalyzedProgram, AnalyzedStmt, ProfileId, SourceAnalysis, analyze_source,
    analyze_source_with_profile, codes,
};

fn analyzed(source: &str) -> AnalyzedProgram {
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result
        .analyzed
        .unwrap_or_else(|| unreachable!("a valid source has an analyzed program"))
}

fn analyzed_with_profile(source: &str, profile: ProfileId) -> AnalyzedProgram {
    let result = analyze_source_with_profile(source, profile);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result
        .analyzed
        .unwrap_or_else(|| unreachable!("a valid source has an analyzed program"))
}

fn raw_commands(program: &AnalyzedProgram) -> Vec<String> {
    let function_statements = program
        .functions
        .iter()
        .flat_map(|function| &function.statements);
    let hook_statements = program.hooks.iter().flat_map(|hook| &hook.body);
    function_statements
        .chain(hook_statements)
        .filter_map(|statement| match statement {
            AnalyzedStmt::Raw { command, .. } => Some(command.clone()),
            _ => None,
        })
        .collect()
}

fn proc_texts(program: &AnalyzedProgram) -> Vec<String> {
    let function_statements = program
        .functions
        .iter()
        .flat_map(|function| &function.statements);
    let hook_statements = program.hooks.iter().flat_map(|hook| &hook.body);
    function_statements
        .chain(hook_statements)
        .filter_map(|statement| match statement {
            AnalyzedStmt::Proc { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn count_code(result: &SourceAnalysis, code: &str) -> usize {
    result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == code)
        .count()
}

fn has_syntax_error(source: &str) -> bool {
    analyze_source(source)
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == codes::SYNTAX)
}

#[test]
fn raw_blocks_split_commands_and_protect_strings_and_brackets() {
    let source = r#"
namespace rawblocks;
fn main() {
    raw {
        /say "a;b";
        /data modify entity @s Inventory[{Slot:0b}].id set value "x;y";
        /tellraw @a {"text":"a;b"};
    };
}
"#;
    let program = analyzed(source);
    assert_eq!(
        raw_commands(&program),
        vec![
            r#"say "a;b""#.to_owned(),
            r#"data modify entity @s Inventory[{Slot:0b}].id set value "x;y""#.to_owned(),
            r#"tellraw @a {"text":"a;b"}"#.to_owned(),
        ]
    );
}

#[test]
fn raw_blocks_strip_optional_slash_and_normalize_line_breaks() {
    let source = "namespace rawtrim;\nfn main() {\n    raw {\n        /say hello\nworld   ;\n        say plain;\n    };\n}\n";
    let program = analyzed(source);
    assert_eq!(
        raw_commands(&program),
        vec!["say hello world".to_owned(), "say plain".to_owned()]
    );
}

#[test]
fn raw_blocks_decode_literal_braces_and_backslashes() {
    let source = r#"
namespace rawescapes;
fn main() {
    raw {
        /say "\{{literal}}";
        /say "back\\slash";
    };
}
"#;
    let program = analyzed(source);
    assert_eq!(
        raw_commands(&program),
        vec![
            r#"say "{{literal}}""#.to_owned(),
            r#"say "back\slash""#.to_owned(),
        ]
    );
}

#[test]
fn raw_blocks_can_be_empty() {
    let source = "\
namespace rawempty;
fn main() {
    raw { };
}";
    let program = analyzed(source);
    assert!(program.main_function().statements.is_empty());
}

#[test]
fn proc_blocks_decode_escapes_and_skip_analysis() {
    let source = r"namespace rawproc;
fn main() {
    proc {function hidden:fn
return 1
literal \} and \\ and \{};
}
";
    let program = analyzed(source);
    assert_eq!(
        proc_texts(&program),
        vec!["function hidden:fn\nreturn 1\nliteral } and \\ and \\{".to_owned()]
    );
}

#[test]
fn raw_blocks_keep_command_and_proc_order_without_required_separators() {
    let source = r"
namespace rawmix;
fn main() {
    raw {
        /say before;
        proc {literal
text}
        /say after;
    };
    raw {
        proc {semi};
        /say next;
    };
}
";
    let program = analyzed(source);
    let statements = &program.main_function().statements;
    assert!(matches!(
        &statements[0],
        AnalyzedStmt::Raw { command, .. } if command == "say before"
    ));
    assert!(matches!(
        &statements[1],
        AnalyzedStmt::Proc { text, .. } if text == "literal\ntext"
    ));
    assert!(matches!(
        &statements[2],
        AnalyzedStmt::Raw { command, .. } if command == "say after"
    ));
    assert!(matches!(
        &statements[3],
        AnalyzedStmt::Proc { text, .. } if text == "semi"
    ));
    assert!(matches!(
        &statements[4],
        AnalyzedStmt::Raw { command, .. } if command == "say next"
    ));
}

#[test]
fn malformed_raw_and_proc_blocks_are_syntax_errors() {
    for source in [
        "namespace broken;\nfn main() { raw { ; }; }\n",
        "namespace broken;\nfn main() { raw { /say hi; } }\n",
        "namespace broken;\nfn main() { raw { /say hi; }\n",
        "namespace broken;\nfn main() { proc { unfinished",
        "namespace broken;\nfn main() { raw { /say {{TICK; }; }\n",
        "namespace broken;\nfn main() { raw { /say {{ @a + }}; }; }\n",
    ] {
        assert!(
            has_syntax_error(source),
            "expected a syntax error for {source:?}"
        );
    }
}

#[test]
fn raw_commands_reuse_existing_safety_guards() {
    let invalid = r"
namespace rawguard;
fn main() {
    raw {
        /return 1;
        /execute as @a run function rawguard:thing;
        /execute as @a;
        /# not a command;
    };
}
";
    let result = analyze_source(invalid);
    assert_eq!(count_code(&result, codes::INVALID_RAW), 4);

    let valid = r#"
namespace rawguard;
fn main() {
    raw {
        /say run function;
        /execute as @a run say run function;
        /say "run return";
    };
}
"#;
    let program = analyzed(valid);
    assert_eq!(
        raw_commands(&program),
        vec![
            "say run function".to_owned(),
            "execute as @a run say run function".to_owned(),
            r#"say "run return""#.to_owned(),
        ]
    );
}

#[test]
fn raw_macro_line_guards_follow_the_selected_profile() {
    let source = r"
namespace rawmacros;
fn main() {
    raw {
        /$say hi;
        /say tail\\;
    };
}
";
    let default = analyzed(source);
    assert_eq!(
        raw_commands(&default),
        vec!["$say hi".to_owned(), "say tail\\".to_owned()]
    );
    let preview = analyze_source_with_profile(source, ProfileId::V1_20_2);
    assert_eq!(count_code(&preview, codes::INVALID_RAW), 2);
}

#[test]
fn raw_interpolation_renders_selectors_text_and_compile_time_integers() {
    let source = r#"
namespace rawinterp;
use std.time;
const NAME = "world";
const ALL = @a;
const COUNT = 3;
fn main() {
    raw {
        /tellraw {{ALL}} {{NAME}};
        /say {{COUNT + 1}};
        /say {{TICK}};
        /say {{ "value: " + COUNT }};
    };
}
"#;
    let program = analyzed(source);
    assert_eq!(
        raw_commands(&program),
        vec![
            r#"tellraw @a {"text":"world"}"#.to_owned(),
            "say 4".to_owned(),
            "say 1".to_owned(),
            r#"say {"text":"value: 3"}"#.to_owned(),
        ]
    );
}

#[test]
fn raw_interpolation_supports_select_and_local_text() {
    let source = r#"
namespace rawselect;
fn main() {
    let greeting = "hello";
    raw {
        /say {{ select(@a, p => p.gamemode != "spectator") }};
        /say {{greeting}};
    };
}
"#;
    let program = analyzed(source);
    assert_eq!(
        raw_commands(&program),
        vec![
            "say @a[gamemode=!spectator]".to_owned(),
            r#"say {"text":"hello"}"#.to_owned(),
        ]
    );
}

#[test]
fn raw_interpolation_accepts_text_containing_braces_and_json_literals() {
    let source = r#"
namespace rawbraces;
fn main() {
    raw {
        /say {{ "closing }}" }};
        /say {{ json {"text":"hi"} }};
    };
}
"#;
    let program = analyzed(source);
    assert_eq!(
        raw_commands(&program),
        vec![
            r#"say {"text":"closing }}"}"#.to_owned(),
            r#"say {"text":"{\"text\":\"hi\"}"}"#.to_owned(),
        ]
    );
}

#[test]
fn raw_interpolation_uses_template_compile_time_parameters() {
    let source = r#"
namespace rawtpl;
fn announce(target: Selector, message: Text, times: const Int) {
    raw {
        /tellraw {{target}} {{message}};
        /say {{ "repeat: " + message }};
        /say {{times}};
    };
}
fn main() {
    announce(@a, "hello", 2);
}
"#;
    let program = analyzed(source);
    assert_eq!(
        raw_commands(&program),
        vec![
            r#"tellraw @a {"text":"hello"}"#.to_owned(),
            r#"say {"text":"repeat: hello"}"#.to_owned(),
            "say 2".to_owned(),
        ]
    );
}

#[test]
fn raw_interpolation_rejects_runtime_and_nbt_values() {
    for source in [
        r"
namespace rawruntime;
fn main() {
    let local = 1;
    raw { /say {{local}}; };
}
",
        r"
namespace rawruntime;
fn publish(value: Int) {
    raw { /say {{value}}; };
}
fn main() { publish(1); }
",
        r"
namespace rawruntime;
fn main() {
    execute as @a { raw { /say {{self}}; }; };
}
",
        r"
namespace rawruntime;
const PAYLOAD = {value: 1};
fn main() {
    raw { /say {{PAYLOAD}}; };
}
",
        r"
namespace rawruntime;
fn main() {
    raw { /say {{ {value: 1} }}; };
}
",
    ] {
        let result = analyze_source(source);
        assert_eq!(
            count_code(&result, codes::INVALID_ARGUMENT),
            1,
            "unexpected diagnostics for {source:?}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn raw_interpolation_respects_target_text_encoding() {
    let source = r#"
namespace rawtext;
fn show(message: Text) {
    raw {
        /tellraw @a {{message}};
    };
}
fn main() {
    show("hello");
}
"#;
    let program = analyzed_with_profile(source, ProfileId::V1_21_5);
    assert_eq!(
        raw_commands(&program),
        vec![r#"tellraw @a {text:"hello"}"#.to_owned()]
    );
}

#[test]
fn raw_and_proc_are_allowed_in_value_returning_functions() {
    let source = r"
namespace rawpure;
fn compute(value: Int) -> Int {
    raw { /say okay; };
    proc {literal};
    return value;
}
fn main() {}
";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let program = result
        .analyzed
        .unwrap_or_else(|| unreachable!("a valid source has an analyzed program"));
    assert_eq!(raw_commands(&program), vec!["say okay".to_owned()]);
    assert_eq!(proc_texts(&program), vec!["literal".to_owned()]);
}

#[test]
fn raw_and_proc_are_allowed_in_hooks_and_execute_blocks() {
    let source = r"
namespace rawcontexts;
fn main() {
    execute as @a {
        raw { /say inside; };
        proc {literal};
    };
}
hook tick {
    raw { /say tick; };
    proc {tick literal};
}
";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}

#[test]
fn legacy_raw_calls_are_syntax_errors() {
    for source in [
        r#"
namespace rawlegacy;
fn main() {
    raw("say hi");
}
"#,
        r#"
namespace rawlegacy;
fn main() {
    std.exe.raw("say hi");
}
"#,
    ] {
        let result = analyze_source(source);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == codes::SYNTAX),
            "expected a syntax error for {source:?}: {:?}",
            result.diagnostics
        );
    }
}

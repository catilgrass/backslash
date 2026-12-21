//! Frontend behavior tests for lexing, parsing, names, types, and constants.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for Vec and
// byte buffers; `is_empty` keeps the assertion readable and the failing value
// visible. This test crate has no library API, so the allow is test-only.
#![allow(clippy::assert_is_empty)]

use lang_frontend::{
    AnalyzedIntExpr, AnalyzedStmt, AnalyzedValueExpr, CheckedType, ConstExpr, HookCapabilities,
    Keyword, NbtEntry, NbtExpr, ProfileId, Severity, SourceAnalysis, TokenKind, analyze,
    analyze_source, analyze_source_with_hook_capabilities, analyze_source_with_profile,
    analyze_source_with_target, codes, conditional, lex, parse,
};

const fn hello_source() -> &'static str {
    include_str!("../../../examples/hello.bsl")
}

fn diagnostic_codes(source: &str) -> Vec<&'static str> {
    analyze_source(source)
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

fn diagnostic_codes_for_profile(source: &str, profile: ProfileId) -> Vec<&'static str> {
    analyze_source_with_profile(source, profile)
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

fn function_names(result: SourceAnalysis) -> Vec<String> {
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result
        .analyzed
        .unwrap_or_else(|| unreachable!("an analyzed source has a program"))
        .functions
        .into_iter()
        .map(|function| function.name)
        .collect()
}

fn nbt_entries(value: &NbtExpr) -> &[NbtEntry] {
    let NbtExpr::Compound { entries, .. } = value else {
        unreachable!("expected an NBT compound");
    };
    entries
}

fn nbt_field<'a>(entries: &'a [NbtEntry], key: &str) -> &'a NbtExpr {
    entries.iter().find(|entry| entry.key == key).map_or_else(
        || unreachable!("missing NBT field {key}"),
        |entry| &entry.value,
    )
}

#[test]
fn lexer_follows_hyphen_identifier_rules() {
    let lexed = lex("say-something x-1 15-3 foo--bar a - b if-1");
    assert!(lexed.diagnostics.is_empty());
    let kinds: Vec<TokenKind> = lexed.tokens.into_iter().map(|token| token.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Identifier("say-something".to_owned()),
            TokenKind::Identifier("x-1".to_owned()),
            TokenKind::Integer(15),
            TokenKind::Minus,
            TokenKind::Integer(3),
            TokenKind::Identifier("foo".to_owned()),
            TokenKind::Minus,
            TokenKind::Minus,
            TokenKind::Identifier("bar".to_owned()),
            TokenKind::Identifier("a".to_owned()),
            TokenKind::Minus,
            TokenKind::Identifier("b".to_owned()),
            TokenKind::Identifier("if-1".to_owned()),
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexer_handles_comments_strings_and_escapes() {
    let source = "// leading comment\n\"a\\\"b\\\\c\" // tail\n";
    let lexed = lex(source);
    assert!(lexed.diagnostics.is_empty());
    assert_eq!(lexed.tokens[0].kind, TokenKind::Text("a\"b\\c".to_owned()));
    assert_eq!(lexed.tokens[0].span.start, source.find('"').unwrap_or(0));
}

#[test]
fn lexer_reports_invalid_escape_and_unterminated_string() {
    let lexed = lex("\"bad\\n\" \"unterminated");
    let codes: Vec<&str> = lexed
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect();
    assert!(codes.contains(&codes::INVALID_ESCAPE));
    assert!(codes.contains(&codes::UNTERMINATED_STRING));
}

#[test]
fn lexer_tokenizes_nbt_numbers_brackets_and_single_quoted_text() {
    let lexed = lex("1b 0.25f 'hello' [I; 1, 2]");
    assert!(lexed.diagnostics.is_empty());
    let kinds: Vec<TokenKind> = lexed.tokens.into_iter().map(|token| token.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::NbtNumber("1b".to_owned()),
            TokenKind::NbtNumber("0.25f".to_owned()),
            TokenKind::NbtText("hello".to_owned()),
            TokenKind::LBracket,
            TokenKind::Identifier("I".to_owned()),
            TokenKind::Semicolon,
            TokenKind::Integer(1),
            TokenKind::Comma,
            TokenKind::Integer(2),
            TokenKind::RBracket,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexer_tokenizes_json_literals_with_full_json_syntax() {
    let source = r#"const JSON = json {"a": [true, null, "b\n\u0041"], "brace": "}", "quote": "\"x\"", "slash": "\\"}; const LIST = json [1, {"c": false}];"#;
    let lexed = lex(source);
    assert!(lexed.diagnostics.is_empty(), "{:?}", lexed.diagnostics);
    let kinds: Vec<TokenKind> = lexed.tokens.into_iter().map(|token| token.kind).collect();
    assert_eq!(
        kinds,
        vec![
            TokenKind::Keyword(Keyword::Const),
            TokenKind::Identifier("JSON".to_owned()),
            TokenKind::Equal,
            TokenKind::Json(
                r#"{"a": [true, null, "b\n\u0041"], "brace": "}", "quote": "\"x\"", "slash": "\\"}"#
                    .to_owned()
            ),
            TokenKind::Semicolon,
            TokenKind::Keyword(Keyword::Const),
            TokenKind::Identifier("LIST".to_owned()),
            TokenKind::Equal,
            TokenKind::Json(r#"[1, {"c": false}]"#.to_owned()),
            TokenKind::Semicolon,
            TokenKind::Eof,
        ]
    );
}

#[test]
fn lexer_keeps_json_as_an_identifier_outside_literal_positions() {
    let source = "const json = @a; const OTHER = json; fn main() { execute as json { tellraw(json, \"x\"); }; }";
    let lexed = lex(source);
    assert!(lexed.diagnostics.is_empty(), "{:?}", lexed.diagnostics);
    assert!(
        !lexed
            .tokens
            .iter()
            .any(|token| matches!(&token.kind, TokenKind::Json(_))),
        "{:?}",
        lexed.tokens
    );
    let identifiers = lexed
        .tokens
        .iter()
        .filter(|token| {
            matches!(
                &token.kind,
                TokenKind::Identifier(name) if name.as_str() == "json"
            )
        })
        .count();
    assert_eq!(identifiers, 4);
}

#[test]
fn lexer_reports_invalid_and_unterminated_json_literals() {
    let invalid = lex("const X = json {\"a\": true,};");
    assert!(
        invalid.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == codes::SYNTAX && diagnostic.message.contains("invalid JSON literal")
        }),
        "{:?}",
        invalid.diagnostics
    );
    let unterminated = lex("const X = json {\"a\": 1");
    assert!(
        unterminated.diagnostics.iter().any(|diagnostic| {
            diagnostic.code == codes::SYNTAX
                && diagnostic.message.contains("unterminated JSON literal")
        }),
        "{:?}",
        unterminated.diagnostics
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn nbt_literals_parse_typed_values_and_nested_references() {
    let source = r#"namespace ns;
const BASE = {
  signed: -128b,
  max: 9223372036854775807L,
  min: -9223372036854775808L,
  real: 0.25,
  single: 1.5f,
  text: '{"text":"hi"}',
};
const FULL = {
  base: BASE,
  bytes: [B; 1, -2],
  ints: [I; -2147483648, 2],
  longs: [L; -9223372036854775808],
  list: [1, 2],
  child: { value: "x", },
};
fn main() {}
"#;
    let lexed = lex(source);
    assert!(lexed.diagnostics.is_empty(), "{:?}", lexed.diagnostics);
    let parsed = parse(&lexed.tokens);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let constant = |name: &str| {
        let declaration = parsed
            .program
            .constants
            .iter()
            .find(|declaration| declaration.name.text == name)
            .unwrap_or_else(|| unreachable!("missing constant {name}"));
        let ConstExpr::Nbt(value) = &declaration.value else {
            unreachable!("constant {name} is not NBT");
        };
        value
    };
    let base = nbt_entries(constant("BASE"));
    assert!(matches!(
        nbt_field(base, "signed"),
        NbtExpr::Byte { value: -128, .. }
    ));
    assert!(matches!(
        nbt_field(base, "max"),
        NbtExpr::Long {
            value: 9_223_372_036_854_775_807,
            ..
        }
    ));
    assert!(matches!(
        nbt_field(base, "min"),
        NbtExpr::Long {
            value: -9_223_372_036_854_775_808,
            ..
        }
    ));
    assert!(matches!(
        nbt_field(base, "real"),
        NbtExpr::Double { value, .. } if value.to_bits() == 0.25_f64.to_bits()
    ));
    assert!(matches!(
        nbt_field(base, "single"),
        NbtExpr::Float { value, .. } if value.to_bits() == 1.5_f32.to_bits()
    ));
    assert!(matches!(
        nbt_field(base, "text"),
        NbtExpr::String { value, .. } if value.as_str() == r#"{"text":"hi"}"#
    ));

    let full = nbt_entries(constant("FULL"));
    let NbtExpr::Reference(path) = nbt_field(full, "base") else {
        unreachable!("base is not an NBT constant reference");
    };
    assert_eq!(path.joined(), "BASE");
    let NbtExpr::ByteArray { values, .. } = nbt_field(full, "bytes") else {
        unreachable!("bytes is not a byte array");
    };
    assert!(matches!(values[0], NbtExpr::Byte { value: 1, .. }));
    assert!(matches!(values[1], NbtExpr::Byte { value: -2, .. }));
    let NbtExpr::IntArray { values, .. } = nbt_field(full, "ints") else {
        unreachable!("ints is not an int array");
    };
    assert!(matches!(
        values[0],
        NbtExpr::Int {
            value: -2_147_483_648,
            ..
        }
    ));
    assert!(matches!(values[1], NbtExpr::Int { value: 2, .. }));
    let NbtExpr::LongArray { values, .. } = nbt_field(full, "longs") else {
        unreachable!("longs is not a long array");
    };
    assert!(matches!(
        values[0],
        NbtExpr::Long {
            value: -9_223_372_036_854_775_808,
            ..
        }
    ));
    let NbtExpr::List { values, .. } = nbt_field(full, "list") else {
        unreachable!("list is not an NBT list");
    };
    assert!(matches!(values[0], NbtExpr::Int { value: 1, .. }));
    assert!(matches!(values[1], NbtExpr::Int { value: 2, .. }));
    let child = nbt_entries(nbt_field(full, "child"));
    assert!(matches!(
        nbt_field(child, "value"),
        NbtExpr::String { value, .. } if value.as_str() == "x"
    ));
}

#[test]
fn parser_handles_bom_crlf_and_source_spans() {
    let source =
        "\u{feff}namespace ns;\r\nuse std.exe;\r\nfn main() {\r\n    raw { say hi; };\r\n}\r\n";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty());
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    let AnalyzedStmt::Raw { command, span } = &main.statements[0] else {
        unreachable!();
    };
    assert_eq!(command, "say hi");
    assert!(source.is_char_boundary(span.start));
    assert!(source.is_char_boundary(span.end));
    assert_eq!(&source[span.start..span.end], "say hi;");
}

#[test]
fn analyzes_the_v01_vertical_slice() {
    let result = analyze_source(hello_source());
    assert!(result.diagnostics.is_empty());
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    assert_eq!(analyzed.namespace, "say-some");
    let statements = &analyzed.main_function().statements;
    assert_eq!(statements.len(), 3);
    assert_eq!(
        statements[0],
        AnalyzedStmt::Tellraw {
            selector: "@a".to_owned(),
            text: "hi".to_owned(),
            span: statements[0].span(),
        }
    );
    assert!(matches!(
        statements[1],
        AnalyzedStmt::Wait { ticks: 40, .. }
    ));
    assert!(matches!(
        &statements[2],
        AnalyzedStmt::Tellraw { text, .. } if text == "bye"
    ));
}

#[test]
fn evaluates_precedence_unary_minus_and_floor_operations() {
    let source = "\
namespace ns;
use std.time;
use std.exe;
async fn main() {
    await wait(1 + 2 * 3);
    await wait((1 + 2) * 3);
    await wait(-7 % 3 + 2);
    await wait(-7 / 2 + 1_000_000);
}";
    // Underscores are not part of integer literals in v0.1, so keep the
    // arithmetic example free of them.
    let source = source.replace("1_000_000", "1000000");
    let result = analyze_source(&source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let ticks: Vec<u32> = result
        .analyzed
        .unwrap_or_else(|| unreachable!())
        .main_function()
        .statements
        .iter()
        .filter_map(|statement| match statement {
            AnalyzedStmt::Wait { ticks, .. } => Some(*ticks),
            _ => None,
        })
        .collect();
    assert_eq!(ticks, vec![7, 9, 4, 999_996]);
}

#[test]
fn missing_imports_are_name_errors() {
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { tellraw(@a, \"hi\"); }"),
        vec![codes::UNKNOWN_CALL]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; async fn main() { await wait(20); }"),
        vec![codes::UNKNOWN_CALL]
    );
    let fully_qualified =
        analyze_source("namespace ns; async fn main() { await std.time.wait(20); }");
    assert!(fully_qualified.diagnostics.is_empty());
}

#[test]
fn wait_range_and_zero_division_are_compile_errors() {
    let codes = diagnostic_codes(
        "\
namespace ns;
use std.time;
async fn main() {
    await wait(0);
    await wait(1000001);
    await wait(1 / 0);
}",
    );
    assert_eq!(
        codes
            .iter()
            .filter(|code| **code == codes::WAIT_RANGE)
            .count(),
        2
    );
    assert!(codes.contains(&codes::DIVISION_BY_ZERO));
}

#[test]
fn unsupported_constructs_are_explicit_errors() {
    let source = "namespace ns; fn main() { else; }";
    let result = analyze_source(source);
    assert!(result.analyzed.is_none());
    assert_eq!(result.diagnostics[0].code, codes::UNSUPPORTED);
    assert_eq!(result.diagnostics[0].severity, Severity::Error);
    assert!(result.diagnostics[0].message.contains("not supported"));
}

#[test]
fn typed_pure_functions_and_procedures_use_parameter_and_result_slots() {
    let source = "\
namespace ns;
use std.exe;
fn add(a: Int, b: Int) -> Int {
    let sum = a + b;
    return sum;
}
fn report(value: Int) -> Void {
    raw { say hi; };
    let copy = value;
}
fn main() {
    let result = add(1, 2);
    report(result);
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let add = analyzed
        .functions
        .iter()
        .find(|function| function.name == "add")
        .unwrap_or_else(|| unreachable!());
    assert_eq!(add.parameter_count, 2);
    assert_eq!(add.local_count, 3);
    assert_eq!(add.return_type, Some(CheckedType::Int));
    assert!(matches!(
        &add.statements[1],
        AnalyzedStmt::Return {
            value: Some(AnalyzedValueExpr::Scalar(AnalyzedIntExpr::Local(2))),
            ..
        }
    ));
    let report = analyzed
        .functions
        .iter()
        .find(|function| function.name == "report")
        .unwrap_or_else(|| unreachable!());
    assert_eq!(report.parameter_count, 1);
    assert!(report.return_type.is_none());
    let main = analyzed.main_function();
    assert_eq!(main.parameter_count, 0);
    let AnalyzedStmt::Let { value, .. } = &main.statements[0] else {
        unreachable!();
    };
    assert!(matches!(
        value,
        AnalyzedIntExpr::Call { function, arguments, .. }
            if function == "add" && arguments.len() == 2
    ));
    let AnalyzedStmt::Call {
        function,
        arguments,
        ..
    } = &main.statements[1]
    else {
        unreachable!();
    };
    assert_eq!(function, "report");
    assert_eq!(
        arguments,
        &[AnalyzedValueExpr::Scalar(AnalyzedIntExpr::Local(0))]
    );
}

#[test]
fn typed_function_type_errors_are_reported() {
    assert_eq!(
        diagnostic_codes(
            "namespace ns; fn add(a: Int) -> Int { return a; } fn main() { let x = add(); }"
        ),
        vec![codes::INVALID_CALL]
    );
    assert!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn bad() -> Int { raw { say hi; }; return 1; } fn main() {}"
        )
        .is_empty()
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn f() -> Int { let x = 1; } fn main() {}"),
        vec![codes::MISSING_RETURN]
    );
    assert!(diagnostic_codes("namespace ns; fn p() { return; } fn main() {}").is_empty());
    assert_eq!(
        diagnostic_codes("namespace ns; fn p() { return 1; } fn main() {}"),
        vec![codes::INVALID_RETURN]
    );
    let mismatch =
        diagnostic_codes("namespace ns; fn f(x: Int) -> Bool { return x; } fn main() {}");
    assert!(mismatch.contains(&codes::INVALID_RETURN));
    assert!(mismatch.contains(&codes::MISSING_RETURN));
    assert!(
        diagnostic_codes(
            "namespace ns; fn f() -> Int { if true { return 1; } else { return 2; }; } fn main() {}"
        )
        .is_empty()
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn f() -> Int { if true { return 1; }; } fn main() {}"),
        vec![codes::MISSING_RETURN]
    );
    assert!(
        diagnostic_codes(
            "namespace ns; fn f() -> Int { while false { return 1; }; return 2; } fn main() {}"
        )
        .is_empty()
    );
    assert!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn f() -> Int { execute { raw { say hi; }; return 1; }; return 2; } fn main() {}"
        )
        .contains(&codes::INVALID_RETURN)
    );
    assert!(
        diagnostic_codes("namespace ns; fn f(x: Int) -> Int { return f(x); } fn main() {}")
            .is_empty()
    );
}

#[test]
fn bool_locals_conditions_and_arithmetic_parentheses_are_analyzed() {
    let source = "\
namespace ns;
fn main() {
    let x = (1 + 2) * 3;
    let a = true;
    let b = x < 12;
    let c: Bool = a && b;
    let d = !c || (x == 9);
    if d && a { x = x + 1; };
    let flag: Bool = false;
    while flag { flag = true; };
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert_eq!(main.local_count, 6);
    let AnalyzedStmt::If { condition, .. } = &main.statements[5] else {
        unreachable!("expected if statement");
    };
    assert!(matches!(
        condition,
        lang_frontend::AnalyzedCondition::Compare { .. }
    ));
    let AnalyzedStmt::While {
        condition, body, ..
    } = &main.statements[7]
    else {
        unreachable!("expected while statement");
    };
    assert!(matches!(
        condition,
        lang_frontend::AnalyzedCondition::Compare { .. }
    ));
    assert_eq!(body.len(), 1);
}

#[test]
fn bool_type_errors_are_reported() {
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { let x = 1; if x {} }"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { let b: Bool = 1; }"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { let b = true; b = 1; }"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { while 1 {} }"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { let x = 1; if true && x {} }"),
        vec![codes::INVALID_ARGUMENT]
    );
}

#[test]
fn while_conditions_and_body_scopes_are_analyzed() {
    let source = "\
namespace ns;
fn main() {
    let i = 0;
    while i < 3 {
        let step = 1;
        i = i + step;
    }
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert_eq!(main.local_count, 2);
    assert_eq!(main.statements.len(), 2);
    let AnalyzedStmt::While {
        condition, body, ..
    } = &main.statements[1]
    else {
        unreachable!();
    };
    assert!(matches!(
        condition,
        lang_frontend::AnalyzedCondition::Compare {
            op: lang_frontend::CompareOp::Lt,
            ..
        }
    ));
    assert_eq!(body.len(), 2);
    assert!(matches!(&body[0], AnalyzedStmt::Let { slot: 1, .. }));
    assert!(matches!(&body[1], AnalyzedStmt::Assign { slot: 0, .. }));
}

#[test]
fn while_body_scope_leaks_are_rejected() {
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { while true { let x = 1; } x = 2; }"),
        vec![codes::UNKNOWN_VARIABLE]
    );
}

#[test]
fn macro_enabled_targets_reject_function_line_syntax() {
    let raw_macro_line = r"namespace ns;
use std.exe;
fn main() {
    raw { $say hi; };
}";
    let raw_continuation = r"namespace ns;
use std.exe;
fn main() {
    raw { say tail\\; };
}";
    let wrapper_continuation = r#"namespace ns;
use std.exe;
fn main() {
    mc_say("tail\\");
}"#;

    assert!(diagnostic_codes(raw_macro_line).is_empty());
    assert!(diagnostic_codes(raw_continuation).is_empty());
    assert!(diagnostic_codes(wrapper_continuation).is_empty());

    for profile in [
        ProfileId::V1_20_2,
        ProfileId::V1_20_3,
        ProfileId::V1_20_5,
        ProfileId::V1_21,
    ] {
        assert_eq!(
            diagnostic_codes_for_profile(raw_macro_line, profile),
            vec![codes::INVALID_RAW],
            "{profile:?}"
        );
        assert_eq!(
            diagnostic_codes_for_profile(raw_continuation, profile),
            vec![codes::INVALID_RAW],
            "{profile:?}"
        );
        assert_eq!(
            diagnostic_codes_for_profile(wrapper_continuation, profile),
            vec![codes::INVALID_ARGUMENT],
            "{profile:?}"
        );
    }
}

#[test]
fn bad_call_shapes_are_type_errors() {
    let cases = [
        (
            "namespace ns; use std.exe; fn main() { tellraw(@a); }",
            codes::INVALID_CALL,
        ),
        (
            "namespace ns; use std.exe; fn main() { tellraw(\"hi\", \"there\"); }",
            codes::INVALID_ARGUMENT,
        ),
        (
            "namespace ns; use std.time; fn main() { wait(); }",
            codes::INVALID_CALL,
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(diagnostic_codes(source), vec![expected], "{source}");
    }
}

#[test]
fn invalid_namespaces_and_function_shapes_are_rejected() {
    assert_eq!(
        diagnostic_codes("namespace Bad; fn main() {}"),
        vec![codes::INVALID_NAMESPACE]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() {} fn main() {}"),
        vec![codes::ONLY_MAIN]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn Bad() {} fn main() {}"),
        vec![codes::INVALID_FUNCTION_NAME]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn helper() {} fn helper() {} fn main() {}"),
        vec![codes::DUPLICATE_FUNCTION]
    );
    assert!(
        diagnostic_codes("namespace ns; fn a() { b(); } fn b() { a(); } fn main() { a(); }")
            .is_empty()
    );
}

#[test]
fn public_functions_and_user_calls_are_analyzed() {
    let source = "\
namespace ns;
use std.exe;
fn helper() { raw { say internal; }; }
pub fn exported() { helper(); }
fn main() { exported(); }";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let names: Vec<(&str, bool)> = analyzed
        .functions
        .iter()
        .map(|function| (function.name.as_str(), function.public))
        .collect();
    assert_eq!(
        names,
        vec![("helper", false), ("exported", true), ("main", false)]
    );
    assert!(matches!(
        &analyzed.main_function().statements[0],
        AnalyzedStmt::Call { function, .. } if function == "exported"
    ));
}

#[test]
fn compile_time_constants_resolve_forward_references_and_local_names() {
    let source = "\
namespace ns;
use std.time;
const TWO = 2;
const ROOT = LATE + TWO;
const LATE = SECOND;
async fn main() {
    const LOCAL = 5;
    await wait(ROOT + LOCAL);
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    assert!(matches!(
        &analyzed.main_function().statements[0],
        AnalyzedStmt::Wait { ticks: 27, .. }
    ));
}

#[test]
fn compile_time_constant_errors_are_reported() {
    assert!(
        diagnostic_codes("namespace ns; const A = 1; const A = 2; fn main() {}")
            .contains(&codes::DUPLICATE_CONSTANT)
    );
    assert!(
        diagnostic_codes("namespace ns; const A = 1; fn main() { const A = 2; }")
            .contains(&codes::DUPLICATE_CONSTANT)
    );
    assert!(
        diagnostic_codes(
            "namespace ns; const A = B; const B = A; async fn main() { await std.time.wait(A); }"
        )
        .contains(&codes::CONSTANT_CYCLE)
    );
    assert_eq!(
        diagnostic_codes("namespace ns; async fn main() { await std.time.wait(NOPE); }"),
        vec![codes::UNKNOWN_NAME]
    );
}

#[test]
fn compile_time_text_constants_resolve_in_text_positions() {
    let source = r#"
namespace ns;
use std.exe;
const PREDICATE = "{\"condition\":\"minecraft:weather_check\",\"raining\":true}";
const VALUE = 7;
const MESSAGE = "value: " + VALUE + "!";
const PREFIX = "hero: ";
const TITLE = "report: " + LATE;
const LATE = "late";
fn main() {
    const LOCAL = "local";
    tellraw(@a, MESSAGE);
    actionbar(@a, PREFIX);
    tellraw(@a, "prefix: " + PREFIX + LOCAL);
    let merged = "local: " + PREFIX;
    tellraw(@a, merged);
    if predicate_matches(PREDICATE) > 0 {
        tellraw(@a, TITLE);
    };
    mc_say(PREFIX);
}
"#;
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}

#[test]
fn compile_time_text_constant_errors_are_reported() {
    assert!(
        diagnostic_codes(
            "namespace ns; const MESSAGE = \"x\"; fn main() { const MESSAGE = \"y\"; }"
        )
        .contains(&codes::DUPLICATE_CONSTANT)
    );
    assert!(
        diagnostic_codes("namespace ns; const A = \"x\" + B; const B = \"y\" + A; fn main() {}")
            .contains(&codes::CONSTANT_CYCLE)
    );
    assert!(
        diagnostic_codes("namespace ns; const MESSAGE = \"x\"; fn main() { let value = MESSAGE; }")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        diagnostic_codes(
            "namespace ns; use std.exe; const MESSAGE = \"x\"; fn main() { tellraw(MESSAGE, \"ok\"); }"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        diagnostic_codes(
            "namespace ns; const MESSAGE = \"x\"; fn helper(MESSAGE: Int) {} fn main() {}"
        )
        .contains(&codes::DUPLICATE_VARIABLE)
    );
    assert!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { let value = 1; const MESSAGE = \"x\" + value; }"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        diagnostic_codes("namespace ns; const MESSAGE = \"x\"; fn main() { MESSAGE = 1; }")
            .contains(&codes::INVALID_ARGUMENT)
    );
}

#[test]
fn compile_time_json_literals_get_text_semantics() {
    let source = r#"
namespace ns;
use std.exe;
const PREDICATE = json {
    "condition": "minecraft:weather_check",
    "raining": true
};
const PREFIX = "value: ";
const INLINE = "prefix: " + json {"a": [1, true, null]};
const AFTER = json {"a": 1} + PREFIX;
const LIST = json [{"condition": "minecraft:weather_check", "raining": true}];
fn main() {
    const LOCAL = json {"local": "value"};
    if predicate_matches(PREDICATE) > 0 {
        tellraw(@a, "rain");
    };
    if predicate_matches(json {
        "condition": "minecraft:weather_check",
        "raining": true
    }) > 0 {
        actionbar(@a, "inline");
    };
    if predicate_matches(LIST) > 0 {
        actionbar(@a, "list");
    };
    tellraw(@a, INLINE);
    tellraw(@a, AFTER);
    tellraw(@a, json {"text": "direct"});
    let label = json {"label": "value"};
    tellraw(@a, "direct: " + label);
    let merged = "local: " + LOCAL;
    tellraw(@a, merged);
    let count = 2;
    tellraw(@a, json {"count": 0} + count);
}
"#;
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}

#[test]
fn compile_time_json_literal_errors_are_reported() {
    assert!(
        diagnostic_codes("namespace ns; const JSON = {\"a\": true}; fn main() {}")
            .contains(&codes::SYNTAX)
    );
    assert!(
        diagnostic_codes("namespace ns; const JSON = json {\"a\": true,}; fn main() {}")
            .contains(&codes::SYNTAX)
    );
    assert!(
        diagnostic_codes(
            "namespace ns; const JSON = json {\"a\": 1}; fn main() { let value = JSON; }"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        diagnostic_codes(
            "namespace ns; use std.exe; const JSON = json {\"a\": 1}; fn main() { tellraw(JSON, \"x\"); }"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
}

#[test]
fn json_can_still_be_an_identifier() {
    let source = "\
namespace ns;
use std.exe;
const json = @a;
fn main() {
    execute as json {
        tellraw(json, \"ok\");
    };
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}

#[test]
fn selector_constants_fold_into_selector_and_argument_positions() {
    let source = "\
namespace ns;
use std.exe;
const ALL = @a;
const NORMAL = select(@a, p => p.gamemode != \"spectator\");
const ZOMBIES = select(@e, p => p.type == \"minecraft:zombie\" && p.scores.bs.count >= LIMIT);
const LIMIT = 2;
fn main() {
    execute as NORMAL {
        tellraw(ALL, \"inside\");
    };
    execute at ALL {
        tellraw(@s, \"at\");
    };
    tellraw(NORMAL, \"outside\");
    actionbar(ALL, \"bar\");
    play_sound(NORMAL, \"minecraft:block.note_block.bell\", \"master\", 1, 1);
    mc_kill(ZOMBIES);
    let zombies = entity_count(ZOMBIES);
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert_eq!(main.statements.len(), 7);
    let AnalyzedStmt::Execute {
        selector,
        at_selector,
        function,
        ..
    } = &main.statements[0]
    else {
        unreachable!();
    };
    assert_eq!(selector.as_deref(), Some("@a[gamemode=!spectator]"));
    assert!(at_selector.is_none());
    let block = analyzed
        .functions
        .iter()
        .find(|candidate| &candidate.name == function)
        .unwrap_or_else(|| unreachable!());
    assert!(matches!(
        &block.statements[0],
        AnalyzedStmt::Tellraw { selector, text, .. }
            if selector == "@a" && text == "inside"
    ));
    assert!(matches!(
        &main.statements[1],
        AnalyzedStmt::Execute {
            selector: None,
            at_selector: Some(selector),
            ..
        } if selector == "@a"
    ));
    assert!(matches!(
        &main.statements[2],
        AnalyzedStmt::Tellraw { selector, text, .. }
            if selector == "@a[gamemode=!spectator]" && text == "outside"
    ));
    assert!(matches!(
        &main.statements[3],
        AnalyzedStmt::Actionbar { selector, .. } if selector == "@a"
    ));
    assert!(matches!(
        &main.statements[4],
        AnalyzedStmt::PlaySound { selector, .. } if selector == "@a[gamemode=!spectator]"
    ));
    assert!(matches!(
        &main.statements[5],
        AnalyzedStmt::VanillaCommand { command, .. }
            if command == "kill @e[type=minecraft:zombie,scores={bs.count=2..}]"
    ));
    assert!(matches!(
        &main.statements[6],
        AnalyzedStmt::Let {
            value: AnalyzedIntExpr::EntityCount { selector },
            ..
        } if selector == "@e[type=minecraft:zombie,scores={bs.count=2..}]"
    ));
}

#[test]
fn local_selector_constants_follow_block_and_hook_scopes() {
    let source = "\
namespace ns;
use std.exe;
const GLOBAL = select(@e, p => p.type == \"minecraft:zombie\");
fn main() {
    const LOCAL = select(@a, p => p.gamemode == \"creative\");
    tellraw(LOCAL, \"local\");
    if true {
        const INNER = @e;
        execute as INNER {
            tellraw(INNER, \"nested\");
        };
    };
    tellraw(GLOBAL, \"global\");
}
hook tick {
    const FAR = @a;
    tellraw(FAR, \"hook\");
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert_eq!(main.statements.len(), 3);
    assert!(matches!(
        &main.statements[0],
        AnalyzedStmt::Tellraw { selector, .. } if selector == "@a[gamemode=creative]"
    ));
    let AnalyzedStmt::If { then_branch, .. } = &main.statements[1] else {
        unreachable!();
    };
    assert!(matches!(
        &then_branch[0],
        AnalyzedStmt::Execute {
            selector: Some(selector),
            ..
        } if selector == "@e"
    ));
    assert!(matches!(
        &main.statements[2],
        AnalyzedStmt::Tellraw { selector, .. } if selector == "@e[type=minecraft:zombie]"
    ));
    assert_eq!(analyzed.hooks.len(), 1);
    assert!(matches!(
        &analyzed.hooks[0].body[0],
        AnalyzedStmt::Tellraw { selector, .. } if selector == "@a"
    ));
}

#[test]
fn selector_constants_report_duplicate_type_and_scope_errors() {
    assert_eq!(
        diagnostic_codes("namespace ns; const A = @a; const A = @e; fn main() {}"),
        vec![codes::DUPLICATE_CONSTANT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const A = 1; const A = @a; fn main() {}"),
        vec![codes::DUPLICATE_CONSTANT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const A = @a; fn main() { const A = @e; }"),
        vec![codes::DUPLICATE_CONSTANT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const A = @a; fn main() { let A = 1; }"),
        vec![codes::DUPLICATE_VARIABLE]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const A = @a; fn main() { const B = A; }"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const A = @a; fn main() { let x = A + 1; }"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const N = 1; fn main() { execute as N {}; }"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const S = @a; const N = S; fn main() {}"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; fn main() { if true { const TMP = @a; } execute as TMP {}; }"
        ),
        vec![codes::UNKNOWN_VARIABLE]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; use std.exe; fn main() { tellraw(NOPE, \"x\"); }"),
        vec![codes::UNKNOWN_VARIABLE]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; const S = select(@a, p => p.scores.bs.x > MISSING); fn main() {}"
        ),
        vec![codes::UNKNOWN_NAME]
    );
}

#[test]
fn selector_constants_conflict_with_hook_entity_bindings() {
    let mut capabilities = HookCapabilities::only_tick();
    capabilities.insert_with_payloads("player.hurt", &[0]);
    let top = "\
namespace ns;
use std.exe;
const victim = @a;
fn main() {}
hook player.hurt(victim, _) {
    tellraw(@s, \"x\");
}";
    let top_result = analyze_source_with_hook_capabilities(top, &capabilities);
    assert_eq!(
        top_result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>(),
        vec![codes::INVALID_HOOK]
    );
    let local = "\
namespace ns;
fn main() {}
hook player.hurt(victim, _) {
    const victim = @a;
}";
    let local_result = analyze_source_with_hook_capabilities(local, &capabilities);
    assert_eq!(
        local_result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.code)
            .collect::<Vec<_>>(),
        vec![codes::DUPLICATE_CONSTANT]
    );
}

#[test]
fn runtime_let_and_assignment_lower_to_slots() {
    let source = "\
namespace ns;
const TOP = 1;
fn main() {
    let a = 2 + 3 * 4;
    let b = a + TOP;
    b = -b * a;
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert_eq!(main.local_count, 2);
    assert_eq!(main.statements.len(), 3);
    let AnalyzedStmt::Let { slot: 0, value, .. } = &main.statements[0] else {
        unreachable!();
    };
    assert_eq!(value, &AnalyzedIntExpr::Literal(14));
    assert!(matches!(
        &main.statements[1],
        AnalyzedStmt::Let {
            slot: 1,
            value: AnalyzedIntExpr::Binary {
                op: lang_frontend::IntOp::Add,
                left,
                right,
            },
            ..
        } if **left == AnalyzedIntExpr::Local(0) && **right == AnalyzedIntExpr::Literal(1)
    ));
    assert!(matches!(
        &main.statements[2],
        AnalyzedStmt::Assign {
            slot: 1,
            value: AnalyzedIntExpr::Binary { .. },
            ..
        }
    ));
}

#[test]
fn runtime_local_errors_are_reported() {
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { x = 1; }"),
        vec![codes::UNKNOWN_VARIABLE]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { let x = 1; let x = 2; }"),
        vec![codes::DUPLICATE_VARIABLE]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const C = 1; fn main() { let C = 2; }"),
        vec![codes::DUPLICATE_VARIABLE]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { let x = y; }"),
        vec![codes::UNKNOWN_NAME]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { let x = 1; let y = x / 0; }"),
        vec![codes::DIVISION_BY_ZERO]
    );
}

#[test]
fn if_else_comparisons_and_branch_scopes_are_analyzed() {
    let source = "\
namespace ns;
fn main() {
    let x = 1;
    if x < 2 {
        let y = 3;
        x = y;
    } else {
        x = 4;
    }
    if x != 0 {
        x = 5;
    } else if x == 9 {
        x = 6;
    }
    if 1 >= 2 {
        x = 7;
    }
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert_eq!(main.local_count, 2);
    assert_eq!(main.statements.len(), 4);
    let AnalyzedStmt::If {
        condition,
        then_branch,
        else_branch,
        ..
    } = &main.statements[1]
    else {
        unreachable!();
    };
    assert!(matches!(
        condition,
        lang_frontend::AnalyzedCondition::Compare {
            op: lang_frontend::CompareOp::Lt,
            ..
        }
    ));
    assert_eq!(then_branch.len(), 2);
    assert!(matches!(
        &then_branch[1],
        AnalyzedStmt::Assign { slot: 0, .. }
    ));
    assert_eq!(else_branch.len(), 1);
    let AnalyzedStmt::If { else_branch, .. } = &main.statements[2] else {
        unreachable!();
    };
    assert_eq!(else_branch.len(), 1);
    assert!(matches!(&else_branch[0], AnalyzedStmt::If { .. }));
    assert!(matches!(
        &main.statements[3],
        AnalyzedStmt::If {
            condition: lang_frontend::AnalyzedCondition::Bool(false),
            ..
        }
    ));
}

#[test]
fn branch_scope_leaks_are_rejected() {
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { if true { let y = 1; } y = 2; }"),
        vec![codes::UNKNOWN_VARIABLE]
    );
}

#[test]
fn coroutine_control_flow_accepts_await_in_branches_and_loops() {
    let source = "\
namespace ns;
use std.time;
async fn main() {
    let i = 0;
    if i < 1 {
        await wait(1);
    } else {
        await wait(3);
    }
    while i < 2 {
        i = i + 1;
        await wait(2);
    }
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert!(matches!(
        &main.statements[1],
        AnalyzedStmt::If { then_branch, else_branch, .. }
            if matches!(&then_branch[0], AnalyzedStmt::Wait { ticks: 1, .. })
                && matches!(&else_branch[0], AnalyzedStmt::Wait { ticks: 3, .. })
    ));
    assert!(matches!(
        &main.statements[2],
        AnalyzedStmt::While { body, .. }
            if matches!(&body[1], AnalyzedStmt::Wait { ticks: 2, .. })
    ));
}

#[test]
fn parser_recovers_at_statement_boundaries() {
    let lexed = lex("namespace ns; use std.exe; fn main() { ; raw { say hi; }; } garbage");
    let parsed = parse(&lexed.tokens);
    assert!(!parsed.diagnostics.is_empty());
    assert_eq!(parsed.program.functions.len(), 1);
    assert!(analyze(&parsed.program).diagnostics.is_empty());
}

#[test]
fn execute_blocks_generate_independent_scoped_functions() {
    let source = "\
namespace ns;
use std.exe;
fn main() {
    let outer = 1;
    execute as @a positioned 1 64 -2 {
        tellraw(self, \"hi\");
        let inner = 2;
        if inner > 1 {
            raw { say local; };
        }
    };
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    assert_eq!(analyzed.functions.len(), 2);
    let main = analyzed.main_function();
    assert_eq!(main.statements.len(), 2);
    assert!(matches!(
        &main.statements[1],
        AnalyzedStmt::Execute {
            selector: Some(selector),
            position: Some([1, 64, -2]),
            function,
            ..
        } if selector == "@a" && function == "__bs_block_0"
    ));
    let block = analyzed
        .functions
        .iter()
        .find(|function| function.name == "__bs_block_0")
        .unwrap_or_else(|| unreachable!());
    assert_eq!(block.parameter_count, 0);
    assert_eq!(block.local_count, 1);
    assert!(matches!(
        &block.statements[0],
        AnalyzedStmt::Tellraw { selector, text, .. } if selector == "@s" && text == "hi"
    ));
}

#[test]
fn execute_block_errors_are_reported() {
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { let x = 1; execute { let y = x; }; }"
        ),
        vec![codes::UNKNOWN_NAME]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; use std.exe; fn main() { tellraw(self, \"hi\"); }"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn bad() -> Int { execute { raw { say hi; }; }; return 1; } fn main() {}"
        )
        .is_empty()
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.time; async fn main() { execute { await wait(1); }; }"
        ),
        vec![codes::INVALID_AWAIT]
    );
}

#[test]
fn restricted_select_compiles_positive_conjunctions() {
    let source = "\
namespace ns;
use std.exe;
fn main() {
    tellraw(select(@a, p => p.scores.bs.hero >= 10 && p.scores.bs.hero < 20), \"hi\");
    execute as select(@e, p => p.type == \"minecraft:zombie\" && p.tag == \"marked\") {
        raw { say z; };
    };
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert!(matches!(
        &main.statements[0],
        AnalyzedStmt::Tellraw { selector, .. }
            if selector == "@a[scores={bs.hero=10..19}]"
    ));
    assert!(matches!(
        &main.statements[1],
        AnalyzedStmt::Execute { selector: Some(selector), .. }
            if selector == "@e[type=minecraft:zombie,tag=marked]"
    ));
}

#[test]
fn restricted_select_compiles_negative_type_and_tag_predicates() {
    let source = "\
namespace ns;
use std.exe;
fn main() {
    tellraw(select(@e, p => p.type != \"minecraft:zombie\" && p.tag == \"marked\"), \"hi\");
    execute as select(@e, p => p.type == \"minecraft:cow\" && p.tag != \"marked\") {
        raw { say c; };
    };
    tellraw(select(@e, p => p.type != \"minecraft:zombie\" && p.type == \"minecraft:cow\"), \"cow\");
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert!(matches!(
        &main.statements[0],
        AnalyzedStmt::Tellraw { selector, .. }
            if selector == "@e[type=!minecraft:zombie,tag=marked]"
    ));
    assert!(matches!(
        &main.statements[1],
        AnalyzedStmt::Execute { selector: Some(selector), .. }
            if selector == "@e[type=minecraft:cow,tag=!marked]"
    ));
    assert!(matches!(
        &main.statements[2],
        AnalyzedStmt::Tellraw { selector, .. }
            if selector == "@e[type=minecraft:cow]"
    ));
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { tellraw(select(@e, p => p.type != \"a\" && p.type == \"a\"), \"hi\"); }"
        ),
        vec![codes::SELECT_UNSATISFIABLE]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { tellraw(select(@e, p => p.type != \"a\" && p.type != \"b\"), \"hi\"); }"
        ),
        Vec::<&str>::new()
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { tellraw(select(@e, p => p.type == \"a\" && p.type == \"b\"), \"hi\"); }"
        ),
        vec![codes::SELECT_UNSATISFIABLE]
    );
}

#[test]
fn restricted_select_compiles_multiple_tag_predicates() {
    let source = "\
namespace ns;
use std.exe;
fn main() {
    tellraw(select(@e, p => p.tag == \"a\" && p.tag == \"b\" && p.tag != \"c\" && p.tag != \"d\"), \"hi\");
    tellraw(select(@e, p => p.tag != \"c\" && p.tag == \"a\"), \"order\");
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert!(matches!(
        &main.statements[0],
        AnalyzedStmt::Tellraw { selector, .. }
            if selector == "@e[tag=a,tag=b,tag=!c,tag=!d]"
    ));
    assert!(matches!(
        &main.statements[1],
        AnalyzedStmt::Tellraw { selector, .. }
            if selector == "@e[tag=a,tag=!c]"
    ));
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { tellraw(select(@e, p => p.tag == \"a\" && p.tag != \"a\"), \"hi\"); }"
        ),
        vec![codes::SELECT_UNSATISFIABLE]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { tellraw(select(@e, p => p.tag == \"a\" && p.tag == \"a\"), \"hi\"); }"
        ),
        Vec::<&str>::new()
    );
}

#[test]
fn restricted_select_canonicalizes_equivalent_predicate_orders() {
    let sources = [
        "\
namespace ns; use std.exe; fn main() { tellraw(select(@a, p => p.type == \"minecraft:cow\" && p.type != \"minecraft:zombie\" && p.tag == \"b\" && p.tag == \"a\" && p.tag != \"d\" && p.tag != \"c\" && p.scores.bs.hero >= 2 && p.scores.bs.hero <= 7), \"hi\"); }",
        "\
namespace ns; use std.exe; fn main() { tellraw(select(@a, p => p.scores.bs.hero <= 7 && p.tag != \"c\" && p.type != \"minecraft:zombie\" && p.tag == \"a\" && p.type == \"minecraft:cow\" && p.tag != \"d\" && p.scores.bs.hero >= 2 && p.tag == \"b\"), \"hi\"); }",
    ];
    for source in sources {
        let result = analyze_source(source);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
        let main = analyzed.main_function();
        assert!(matches!(
            &main.statements[0],
            AnalyzedStmt::Tellraw { selector, .. }
                if selector
                    == "@a[type=minecraft:cow,tag=a,tag=b,tag=!c,tag=!d,scores={bs.hero=2..7}]"
        ));
    }
    let duplicate = analyze_source(
        "namespace ns; use std.exe; fn main() { tellraw(select(@a, p => p.type != \"minecraft:zombie\" && p.type != \"minecraft:zombie\"), \"hi\"); }",
    );
    assert!(
        duplicate.diagnostics.is_empty(),
        "{:?}",
        duplicate.diagnostics
    );
    let analyzed = duplicate.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert!(matches!(
        &main.statements[0],
        AnalyzedStmt::Tellraw { selector, .. }
            if selector == "@a[type=!minecraft:zombie]"
    ));
}

#[test]
fn restricted_select_evaluates_compile_time_score_bound_expressions() {
    let source = "\
namespace ns;
use std.exe;
const LOW = 10;
const STEP = 3;
fn main() {
    tellraw(select(@a, p => p.scores.bs.hero >= LOW + 2 * (STEP - 1) && p.scores.bs.hero <= LOW * 2), \"hi\");
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert!(matches!(
        &main.statements[0],
        AnalyzedStmt::Tellraw { selector, .. }
            if selector == "@a[scores={bs.hero=14..20}]"
    ));
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { let x = 1; tellraw(select(@a, p => p.scores.bs.hero > x + 1), \"hi\"); }"
        ),
        vec![codes::SELECT_UNSUPPORTED]
    );
}

#[test]
fn restricted_select_rejects_non_constant_score_bound_expressions() {
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { tellraw(select(@a, p => p.scores.x > foo()), \"hi\"); }"
        ),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { tellraw(select(@a, p => p.scores.x > MISSING + 1), \"hi\"); }"
        ),
        vec![codes::UNKNOWN_NAME]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { let x = 1; tellraw(select(@a, p => p.scores.x > (x + 1) * 2), \"hi\"); }"
        ),
        vec![codes::SELECT_UNSUPPORTED]
    );
}

#[test]
fn restricted_select_rejects_unsupported_predicates() {
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { tellraw(select(@a, p => p.scores.x > 1 || p.scores.x < 5), \"hi\"); }"
        ),
        vec![codes::SELECT_UNSUPPORTED]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { tellraw(select(@a, p => p.scores.x != 3), \"hi\"); }"
        ),
        vec![codes::SELECT_UNSUPPORTED]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { tellraw(select(@a, p => p.scores.x > 5 && p.scores.x < 3), \"hi\"); }"
        ),
        vec![codes::SELECT_UNSATISFIABLE]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { let x = 1; tellraw(select(@a, p => p.scores.x > x), \"hi\"); }"
        ),
        vec![codes::SELECT_UNSUPPORTED]
    );
}

#[test]
fn runtime_anchors_lower_to_spawn_destroy_and_execute_at() {
    let source = "\
namespace ns;
use std.exe;
use std.anchor;
fn main() {
    let place = anchor.spawn(1, 64, -2);
    execute at place {
        raw { say here; };
    };
    anchor.destroy(place);
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    assert_eq!(main.anchor_count, 1);
    assert_eq!(main.local_count, 0);
    assert!(matches!(
        &main.statements[0],
        AnalyzedStmt::AnchorSpawn {
            slot: 0,
            position: [1, 64, -2],
            ..
        }
    ));
    assert!(matches!(
        &main.statements[1],
        AnalyzedStmt::Execute {
            selector: None,
            position: None,
            at_anchor: Some(0),
            function,
            ..
        } if function == "__bs_block_0"
    ));
    assert!(matches!(
        &main.statements[2],
        AnalyzedStmt::AnchorDestroy { slot: 0, .. }
    ));
}

#[test]
fn runtime_anchor_errors_are_reported() {
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { let p = std.anchor.spawn(1, 2); }"),
        vec![codes::INVALID_CALL]
    );
    assert!(
        diagnostic_codes(
            "namespace ns; fn f() -> Int { let p = std.anchor.spawn(1, 2, 3); return 1; } fn main() {}"
        )
        .is_empty()
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() { execute at missing { raw { say hi; }; }; }"
        ),
        vec![codes::UNKNOWN_VARIABLE]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { std.anchor.destroy(missing); }"),
        vec![codes::UNKNOWN_VARIABLE]
    );
}

#[test]
fn hook_tick_and_persistent_state_are_analyzed() {
    let source = "\
namespace ns;
use std.exe;
fn main() {}
hook tick(period = 20) {
    state count = 1;
    count = count + 1;
    if count >= 3 {
        count = 0;
        raw { say periodic; };
    }
}
hook tick {
    let local = 2;
    if local > 1 {
        raw { say every tick; };
    }
}";
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    assert_eq!(analyzed.hooks.len(), 2);
    let first = &analyzed.hooks[0];
    assert_eq!(first.function_name, "__bs_hook_0");
    assert_eq!(first.event, "tick");
    assert_eq!(first.period, 20);
    assert_eq!(first.local_count, 1);
    assert_eq!(first.states.len(), 1);
    assert_eq!(first.states[0].slot, 0);
    assert_eq!(first.states[0].initial, 1);
    assert_eq!(first.body.len(), 2);
    assert!(matches!(
        &first.body[0],
        AnalyzedStmt::Assign {
            slot: 0,
            value: AnalyzedIntExpr::Binary {
                op: lang_frontend::IntOp::Add,
                ..
            },
            ..
        }
    ));
    let second = &analyzed.hooks[1];
    assert_eq!(second.period, 1);
    assert_eq!(second.local_count, 1);
    assert!(second.states.is_empty());
    assert!(matches!(&second.body[0], AnalyzedStmt::Let { slot: 0, .. }));
}

#[test]
fn hook_errors_are_reported() {
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() {} hook tick(period = 0) {}"),
        vec![codes::INVALID_HOOK]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() {} hook tick(foo) {}"),
        vec![codes::INVALID_HOOK]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() {} hook player.hurt(victim, amount) {}"),
        vec![codes::HOOK_UNSUPPORTED]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; use std.exe; fn main() {} hook tick { raw { a; }; state x = 1; }"
        ),
        vec![codes::INVALID_HOOK]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() { state x = 1; }"),
        vec![codes::INVALID_HOOK]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() {} hook tick { state x = 1; state x = 2; }"),
        vec![codes::DUPLICATE_VARIABLE]
    );
}

#[test]
fn hook_capabilities_gate_events_and_validate_binding_signatures() {
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() {} hook player.hurt(victim) {}"),
        vec![codes::INVALID_HOOK]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() {} hook player.hurt(victim, amount) {}"),
        vec![codes::HOOK_UNSUPPORTED]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() {} hook no.such_event() {}"),
        vec![codes::HOOK_UNSUPPORTED]
    );
    let mut capabilities = HookCapabilities::only_tick();
    capabilities.insert("player.hurt");
    let source = "\
namespace ns;
fn main() {}
hook player.hurt(victim, amount) {
}";
    let accepted = analyze_source_with_hook_capabilities(source, &capabilities);
    assert!(
        accepted.diagnostics.is_empty(),
        "{:?}",
        accepted.diagnostics
    );
    let analyzed = accepted.analyzed.unwrap_or_else(|| unreachable!());
    assert_eq!(analyzed.hooks.len(), 1);
    assert_eq!(analyzed.hooks[0].event, "player.hurt");
    assert_eq!(analyzed.hooks[0].period, 1);
}

#[test]
fn before_hooks_parse_and_require_native_interception_capability() {
    assert_eq!(
        diagnostic_codes(
            "namespace ns; fn main() {} hook before player.hurt(victim, amount) -> Bool { return false; }"
        ),
        vec![codes::HOOK_UNSUPPORTED]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; fn main() {} hook before tick -> Bool { return true; }"),
        vec![codes::HOOK_UNSUPPORTED]
    );
    let non_before_return =
        diagnostic_codes("namespace ns; fn main() {} hook player.hurt(victim, amount) -> Bool {}");
    assert!(!non_before_return.is_empty());
    assert!(non_before_return.iter().all(|code| *code == codes::SYNTAX));
}

#[test]
fn event_hook_capabilities_gate_payloads_and_enable_primary_self() {
    let mut capabilities = HookCapabilities::only_tick();
    capabilities.insert_without_payload("player.hurt");
    let accepted_source = "\
namespace ns;
use std.exe;
fn main() {}
hook player.hurt(_, _) {
    tellraw(self, \"ouch\");
}";
    let accepted = analyze_source_with_hook_capabilities(accepted_source, &capabilities);
    assert!(
        accepted.diagnostics.is_empty(),
        "{:?}",
        accepted.diagnostics
    );
    let analyzed = accepted.analyzed.unwrap_or_else(|| unreachable!());
    assert_eq!(analyzed.hooks[0].event, "player.hurt");

    let unsupported_binding = "\
namespace ns;
fn main() {}
hook player.hurt(victim, _) {
}";
    let rejected = analyze_source_with_hook_capabilities(unsupported_binding, &capabilities);
    assert_eq!(rejected.diagnostics[0].code, codes::HOOK_UNSUPPORTED);

    let tick_self = analyze_source(
        "namespace ns; use std.exe; fn main() {} hook tick { tellraw(self, \"no\"); }",
    );
    assert_eq!(tick_self.diagnostics[0].code, codes::INVALID_ARGUMENT);

    let mut primary_capability = HookCapabilities::only_tick();
    primary_capability.insert_with_payloads("player.hurt", &[0]);
    let primary_source = "\
namespace ns;
use std.exe;
fn main() {}
hook player.hurt(victim, _) {
    tellraw(victim, \"ouch\");
    execute as victim {
        raw { say assigned; };
    };
}";
    let primary = analyze_source_with_hook_capabilities(primary_source, &primary_capability);
    assert!(primary.diagnostics.is_empty(), "{:?}", primary.diagnostics);
    assert_eq!(
        primary.analyzed.unwrap_or_else(|| unreachable!()).hooks[0].event,
        "player.hurt"
    );
    let second_source = unsupported_binding.replace("victim, _", "victim, amount");
    let second_payload = analyze_source_with_hook_capabilities(&second_source, &primary_capability);
    assert_eq!(second_payload.diagnostics[0].code, codes::HOOK_UNSUPPORTED);
}

#[test]
fn nbt_constants_render_in_commands_and_block_predicates() {
    let source = r#"namespace nbtcommands;
use std.exe;
const ITEM_ALIAS = { tag: ITEM_TAG, nested: { value: 3L } };
const ITEM_TAG = { display: { Name: '{"text":"Tagged"}' }, Flag: 1b };
fn main() {
    mc_give(@a, "minecraft:stone" + ITEM_ALIAS, 1);
    mc_summon("minecraft:armor_stand", 0, 64, 0, { Tags: ["demo"] });
    mc_data("merge", "block", "0 64 0", ITEM_ALIAS);
    let found = block_nbt_matches({ CustomName: '{"text":"diamond"}' });
}
"#;
    let analyzed = analyze_source(source);
    assert!(
        analyzed.diagnostics.is_empty(),
        "{:?}",
        analyzed.diagnostics
    );
    let analyzed = analyzed.analyzed.unwrap_or_else(|| unreachable!());
    assert_eq!(
        analyzed.predicate_conditions,
        vec![
            r#"{"condition":"minecraft:location_check","predicate":{"block":{"nbt":"{CustomName:'{\"text\":\"diamond\"}'}"}}}"#
                .to_owned()
        ]
    );
    let main = analyzed.main_function();
    let commands: Vec<&str> = main
        .statements
        .iter()
        .filter_map(|statement| match statement {
            AnalyzedStmt::VanillaCommand { command, .. } => Some(command.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        commands,
        vec![
            r#"give @a minecraft:stone{tag:{display:{Name:'{"text":"Tagged"}'},Flag:1b},nested:{value:3L}} 1"#,
            r#"summon minecraft:armor_stand 0 64 0 {Tags:["demo"]}"#,
            r#"data merge block 0 64 0 {tag:{display:{Name:'{"text":"Tagged"}'},Flag:1b},nested:{value:3L}}"#,
        ]
    );
    let AnalyzedStmt::Let { value, .. } = &main.statements[3] else {
        unreachable!("missing block_nbt_matches let");
    };
    assert!(matches!(
        value,
        AnalyzedIntExpr::PredicateMatches { index: 0 }
    ));
}

#[test]
fn nbt_literals_report_invalid_types_names_and_cycles() {
    assert!(
        diagnostic_codes("namespace ns; const T = { A: true }; fn main() {}")
            .contains(&codes::SYNTAX)
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const T = { A: 1b, A: 2b }; fn main() {}"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const T = [1, 1b]; fn main() {}"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert!(
        diagnostic_codes("namespace ns; const T = { A: 128b }; fn main() {}")
            .contains(&codes::INVALID_INTEGER)
    );
    assert!(
        diagnostic_codes("namespace ns; const T = [I; 1b]; fn main() {}").contains(&codes::SYNTAX)
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const T = { A: MISSING }; fn main() {}"),
        vec![codes::UNKNOWN_NAME]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const T = { A: 1b }; fn main() { let x = T; }"),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const T = 1; const T = { A: 1b }; fn main() {}"),
        vec![codes::DUPLICATE_CONSTANT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; const T = [1]; fn main() { let x = block_nbt_matches(T); }"
        ),
        vec![codes::INVALID_ARGUMENT]
    );
    assert_eq!(
        diagnostic_codes(
            "namespace ns; const T = { A: 1b }; fn main() { let x = block_nbt_matches(T); }"
        ),
        Vec::<&str>::new()
    );
    let cycles =
        diagnostic_codes("namespace ns; const A = { b: B }; const B = { a: A }; fn main() {}");
    assert!(cycles.contains(&codes::CONSTANT_CYCLE), "{cycles:?}");
}

#[test]
fn bsl_integers_keep_the_i32_range_while_nbt_uses_tag_ranges() {
    assert_eq!(
        diagnostic_codes("namespace ns; const X = 2147483647; fn main() {}"),
        Vec::<&str>::new()
    );
    assert_eq!(
        diagnostic_codes("namespace ns; const X = 2147483648; fn main() {}"),
        vec![codes::INVALID_INTEGER]
    );
    assert!(
        diagnostic_codes("namespace ns; const X = 18446744073709551616; fn main() {}")
            .contains(&codes::INVALID_INTEGER)
    );
}

#[test]
fn execute_target_block_is_checked_and_stored_in_the_analyzed_plan() {
    let analyzed = analyze_source(
        r#"namespace targetblock;
fn main() {
    execute at target_block("minecraft:chest") {
    };
}
"#,
    );
    assert!(
        analyzed.diagnostics.is_empty(),
        "{:?}",
        analyzed.diagnostics
    );
    let analyzed = analyzed.analyzed.unwrap_or_else(|| unreachable!());
    let main = analyzed.main_function();
    let AnalyzedStmt::Execute {
        at_target_block, ..
    } = &main.statements[0]
    else {
        unreachable!("missing execute statement");
    };
    let target = at_target_block
        .as_ref()
        .unwrap_or_else(|| unreachable!("missing target_block"));
    assert_eq!(target.block, "minecraft:chest");

    assert_eq!(
        diagnostic_codes(
            "namespace ns; fn main() { execute at target_block(\"minecraft:no_such_block\") { }; }"
        ),
        vec![codes::INVALID_ARGUMENT]
    );
    assert!(
        !diagnostic_codes(
            "namespace ns; fn main() { execute as @a at target_block(\"minecraft:chest\") { }; }"
        )
        .is_empty()
    );
}

#[test]
fn profile_validation_uses_each_backend_block_vocabulary() {
    let source = r#"namespace profileblocks;
use std.exe;
fn main() {
    execute at target_block("minecraft:heavy_core") {
        fill_relative(0, 0, 0, 1, 1, 1, "minecraft:heavy_core");
    };
}
"#;
    let baseline = analyze_source_with_profile(source, ProfileId::V1_20_1);
    assert!(
        baseline
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::INVALID_ARGUMENT),
        "{:?}",
        baseline.diagnostics
    );
    let preview = analyze_source_with_profile(source, ProfileId::V1_20_3);
    assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
    assert!(preview.analyzed.is_some());
    let preview_1202 = analyze_source_with_profile(source, ProfileId::V1_20_2);
    assert!(
        preview_1202.diagnostics.is_empty(),
        "{:?}",
        preview_1202.diagnostics
    );
    assert!(preview_1202.analyzed.is_some());
    let preview_1205 = analyze_source_with_profile(source, ProfileId::V1_20_5);
    assert!(
        preview_1205.diagnostics.is_empty(),
        "{:?}",
        preview_1205.diagnostics
    );
    assert!(preview_1205.analyzed.is_some());
    let preview_121 = analyze_source_with_profile(source, ProfileId::V1_21);
    assert!(
        preview_121.diagnostics.is_empty(),
        "{:?}",
        preview_121.diagnostics
    );
    assert!(preview_121.analyzed.is_some());
}

#[test]
fn preview_command_surface_stays_on_the_shared_1201_set() {
    let source = "namespace previewcmd;\nfn main() {\n    mc_random();\n}\n";
    for profile in [
        ProfileId::V1_20_2,
        ProfileId::V1_20_3,
        ProfileId::V1_20_5,
        ProfileId::V1_21,
    ] {
        let output = analyze_source_with_profile(source, profile);
        assert!(
            output.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == codes::UNKNOWN_CALL
                    && diagnostic
                        .message
                        .contains("unknown Minecraft command wrapper")
            }),
            "{profile:?}: {:?}",
            output.diagnostics
        );
    }
}

#[test]
fn permissive_profile_still_rejects_invalid_block_syntax() {
    let invalid_name_source = r#"namespace profileblocks;
use std.exe;
fn main() {
    fill_relative(0, 0, 0, 1, 1, 1, "Minecraft:HeavyCore");
}
"#;
    for profile in [
        ProfileId::V1_20_1,
        ProfileId::V1_20_2,
        ProfileId::V1_20_3,
        ProfileId::V1_20_5,
        ProfileId::V1_21,
    ] {
        let output = analyze_source_with_profile(invalid_name_source, profile);
        assert!(
            output
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == codes::INVALID_ARGUMENT),
            "{profile:?}: {:?}",
            output.diagnostics
        );
    }

    let invalid_state_source = r#"namespace profileblocks;
use std.exe;
fn main() {
    fill_relative(0, 0, 0, 1, 1, 1, "minecraft:heavy_core[axis]");
}
"#;
    let output = analyze_source_with_profile(invalid_state_source, ProfileId::V1_20_3);
    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::INVALID_ARGUMENT),
        "{:?}",
        output.diagnostics
    );
}

#[test]
fn nbt_paths_accept_double_quoted_component_keys() {
    let source = r#"namespace nbtpath;
fn main() {
    let value = block_nbt_int("components.\"minecraft:custom_data\".foo");
}
"#;
    let output = analyze_source(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn nbt_paths_reject_single_quoted_component_keys() {
    let source = r#"namespace nbtpath;
fn main() {
    let value = block_nbt_int("components.'minecraft:custom_data'.foo");
}
"#;
    let output = analyze_source(source);
    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::INVALID_ARGUMENT),
        "{:?}",
        output.diagnostics
    );
}

#[test]
fn backend_conditions_select_the_exact_target_version() {
    let source = r"namespace conditional;
#if BACKEND_1_20_1
fn selected_one() {}
#elif BACKEND_1_20_3
fn selected_three() {}
#elif BACKEND_1_20_4
fn selected_four() {}
#elif BACKEND_1_20_5
fn selected_five() {}
#elif BACKEND_1_20_6
fn selected_six() {}
#elif BACKEND_1_21
fn selected_121() {}
#elif BACKEND_1_21_1
fn selected_1211() {}
#else
// inactive: é
fn selected_other() {}
#endif
fn main() {}
";

    for (profile, version, expected) in [
        (ProfileId::V1_20_1, "1.20.1", "selected_one"),
        (ProfileId::V1_20_2, "1.20.2", "selected_other"),
        (ProfileId::V1_20_3, "1.20.3", "selected_three"),
        (ProfileId::V1_20_3, "1.20.4", "selected_four"),
        (ProfileId::V1_20_5, "1.20.5", "selected_five"),
        (ProfileId::V1_20_5, "1.20.6", "selected_six"),
        (ProfileId::V1_21, "1.21", "selected_121"),
        (ProfileId::V1_21, "1.21.1", "selected_1211"),
    ] {
        let names = function_names(analyze_source_with_target(source, profile, version));
        assert_eq!(names, vec![expected, "main"], "{version}");
    }

    assert_eq!(
        function_names(analyze_source(source)),
        vec!["selected_one", "main"]
    );
    assert_eq!(
        function_names(analyze_source_with_profile(source, ProfileId::V1_20_3)),
        vec!["selected_three", "main"]
    );
}

#[test]
fn selectable_1202_condition_uses_the_exact_target() {
    let source = r"namespace conditional;
#if BACKEND_1_20_2
fn selected_two() {}
#else
fn selected_other() {}
#endif
fn main() {}
";

    assert_eq!(
        function_names(analyze_source_with_target(
            source,
            ProfileId::V1_20_2,
            "1.20.2"
        )),
        vec!["selected_two", "main"]
    );
    assert_eq!(
        function_names(analyze_source_with_target(
            source,
            ProfileId::V1_20_3,
            "1.20.3"
        )),
        vec!["selected_other", "main"]
    );
}

#[test]
fn conditional_preprocessing_preserves_bytes_and_masks_inactive_lines() {
    let source = "namespace demo;\r\n#if BACKEND_1_20_1\r\nfn main() {}\r\n#else\r\nfn other() {}\r\n#endif\r\n";
    let selected = conditional::preprocess(source, "1.20.1");
    assert!(selected.diagnostics.is_empty());
    assert_eq!(selected.source.len(), source.len());
    assert_eq!(
        selected.source.matches("\r\n").count(),
        source.matches("\r\n").count()
    );
    assert!(selected.source.contains("fn main() {}"));
    assert!(!selected.source.contains("fn other() {}"));
    assert!(!selected.source.contains("#if"));

    let preview = conditional::preprocess(source, "1.20.4");
    assert!(preview.diagnostics.is_empty());
    assert_eq!(preview.source.len(), source.len());
    assert!(preview.source.contains("fn other() {}"));
    assert!(!preview.source.contains("fn main() {}"));
}

#[test]
fn backend_conditions_support_boolean_operators_nesting_and_comments() {
    let source = r"namespace conditional;
// ordinary comments are not directives
#if BACKEND_1_20_1 || BACKEND_1_20_4 // first group
fn grouped() {}
#endif // group end
#if BACKEND_1_20_1
    #if !BACKEND_1_20_3 && (true || false)
    fn nested() {}
    #endif
#elif BACKEND_1_20_4
    fn preview_nested() {}
#endif
#if (BACKEND_1_20_1 || BACKEND_1_20_3) && !BACKEND_1_20_4
fn legacy_family() {}
#endif
#if BACKEND_1_21_5
fn planned() {}
#endif
#if true && !false
fn always() {}
#endif
fn main() {}
";

    for (profile, version, expected) in [
        (
            ProfileId::V1_20_1,
            "1.20.1",
            vec!["grouped", "nested", "legacy_family", "always", "main"],
        ),
        (
            ProfileId::V1_20_3,
            "1.20.3",
            vec!["legacy_family", "always", "main"],
        ),
        (
            ProfileId::V1_20_3,
            "1.20.4",
            vec!["grouped", "preview_nested", "always", "main"],
        ),
    ] {
        let names = function_names(analyze_source_with_target(source, profile, version));
        assert_eq!(names, expected, "{version}");
    }
}

#[test]
fn inactive_conditional_branches_are_not_parsed() {
    let source = r"namespace conditional;
use std.exe;
#if BACKEND_1_20_1
fn main() {
    raw { say one; };
}
#else
fn broken( { @@@
#endif
";

    let one = analyze_source_with_target(source, ProfileId::V1_20_1, "1.20.1");
    assert!(one.diagnostics.is_empty(), "{:?}", one.diagnostics);
    let analyzed = one.analyzed.unwrap_or_else(|| unreachable!());
    assert_eq!(
        analyzed.main_function().statements[0],
        AnalyzedStmt::Raw {
            command: "say one".to_owned(),
            span: analyzed.main_function().statements[0].span(),
        }
    );

    let four = analyze_source_with_target(source, ProfileId::V1_20_3, "1.20.4");
    assert!(four.analyzed.is_none());
    assert!(
        four.diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::SYNTAX),
        "{:?}",
        four.diagnostics
    );
}

#[test]
fn conditionals_work_between_statements_and_nbt_entries() {
    let source = r#"namespace conditional;
use std.exe;
const DATA = {
#if BACKEND_1_20_1
    a: 1
#elif BACKEND_1_20_4
    b: 2
#endif
};
fn main() {
#if BACKEND_1_20_1
    tellraw(@a, "one");
#elif BACKEND_1_20_4
    tellraw(@a, "four");
#endif
}
"#;
    for (profile, version) in [
        (ProfileId::V1_20_1, "1.20.1"),
        (ProfileId::V1_20_3, "1.20.4"),
    ] {
        let result = analyze_source_with_target(source, profile, version);
        assert!(
            result.diagnostics.is_empty(),
            "{version}: {:?}",
            result.diagnostics
        );
        assert!(result.analyzed.is_some(), "{version}");
    }
}

#[test]
fn conditional_diagnostics_use_syntax_and_unknown_name_codes() {
    let unknown = "namespace conditional;\n#if BACKEND_1_20\nfn main() {}\n#endif\n";
    let result = analyze_source_with_target(unknown, ProfileId::V1_20_1, "1.20.1");
    assert_eq!(result.diagnostics.len(), 1, "{:?}", result.diagnostics);
    let diagnostic = &result.diagnostics[0];
    assert_eq!(diagnostic.code, codes::UNKNOWN_NAME);
    assert_eq!(diagnostic.phase, "conditional");
    assert_eq!(
        &unknown[diagnostic.span.start..diagnostic.span.end],
        "BACKEND_1_20"
    );
    assert!(diagnostic.message.contains("BACKEND_1_20"));

    let cases = [
        ("#else", "`#else` without a matching `#if`"),
        ("#elif BACKEND_1_20_1", "`#elif` without a matching `#if`"),
        ("#endif", "`#endif` without a matching `#if`"),
        ("#if", "missing condition after `#if`"),
        ("#if BACKEND_1_20_1", "unterminated conditional block"),
        (
            "#if BACKEND_1_20_1\n#else\nfoo\n#elif BACKEND_1_20_3\n#endif",
            "`#elif` cannot follow `#else`",
        ),
        (
            "#if BACKEND_1_20_1\n#else\n#else\n#endif",
            "duplicate `#else`",
        ),
        (
            "#if BACKEND_1_20_1\n#endif extra",
            "unexpected tokens after `#endif`",
        ),
        ("#bogus", "unknown conditional directive"),
        ("#if BACKEND_1_20_1 &&", "expected a backend condition"),
    ];
    for (body, expected) in cases {
        let source = format!("namespace conditional;\n{body}\nfn main() {{}}\n");
        let result = analyze_source_with_target(&source, ProfileId::V1_20_1, "1.20.1");
        assert!(
            result.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == codes::SYNTAX && diagnostic.message.contains(expected)
            }),
            "{expected}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn conditional_directives_preserve_original_spans() {
    let source = "\u{feff}#if BACKEND_1_20_1\r\nnamespace conditional;\r\nfn main() {\r\n    let value = missing;\r\n}\r\n#endif\r\n";
    let result = analyze_source_with_target(source, ProfileId::V1_20_1, "1.20.1");
    assert!(
        !result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.phase == "conditional"),
        "{:?}",
        result.diagnostics
    );
    assert!(
        !result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::UNEXPECTED_CHARACTER),
        "{:?}",
        result.diagnostics
    );
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == codes::UNKNOWN_NAME)
        .unwrap_or_else(|| panic!("missing unknown-name diagnostic: {:?}", result.diagnostics));
    assert_eq!(
        &source[diagnostic.span.start..diagnostic.span.end],
        "missing"
    );
}

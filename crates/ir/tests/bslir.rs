//! Textual `.bslir` format tests.

use ir::{Operation, Program, bslir, lower};
use lang_frontend::analyze_source;

const TARGET: &str = "1.20.1";
const TARGET_LINE: &str = "target=\"1.20.1\"";

fn lower_source(source: &str) -> Program {
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result
        .analyzed
        .unwrap_or_else(|| unreachable!("missing analyzed program"));
    let program = lower(&analyzed);
    program
        .validate()
        .unwrap_or_else(|error| unreachable!("invalid lowered IR: {error}"));
    program
}

fn minimal_program() -> Program {
    lower_source(
        "\
namespace ns;
use std.exe;
fn main() {
    tellraw(@a, \"hi\");
}",
    )
}

fn canonical_ir(program: &Program) -> String {
    bslir::encode(std::slice::from_ref(program), TARGET)
}

fn decode_error(source: &str) -> bslir::Error {
    match bslir::decode(source) {
        Ok(_) => unreachable!("expected a decode error"),
        Err(error) => error,
    }
}

#[test]
fn bslir_roundtrips_strings_and_control_characters() {
    let mut program = minimal_program();
    let main = program
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .unwrap_or_else(|| unreachable!("missing main"));
    main.blocks[0].operations = vec![Operation::Tellraw {
        selector: "@a".to_owned(),
        text: "quote=\" slash=\\ line=\n tab=\t nul=\0 snowman=\u{2603} // still text".to_owned(),
    }];
    program
        .validate()
        .unwrap_or_else(|error| unreachable!("invalid test IR: {error}"));
    let encoded = canonical_ir(&program);
    assert!(encoded.contains("\\u0000"));
    assert!(encoded.starts_with("bslir 2\ntarget=\"1.20.1\"\n"));
    let document = bslir::decode(&encoded).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.format_version(), 2);
    assert_eq!(document.target(), Some(TARGET));
    assert_eq!(document.target_offset(), Some("bslir 2\n".len()));
    assert_eq!(document.encode(), encoded);
    let decoded = document
        .into_programs_for_target(TARGET)
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded, vec![program]);
}

#[test]
fn bslir_accepts_comments_bom_and_crlf() {
    let program = minimal_program();
    let canonical = canonical_ir(&program);
    let mut decorated = String::from("\u{feff}// leading comment\r\n");
    for line in canonical.lines() {
        decorated.push_str(line);
        decorated.push_str(" // trailing comment\r\n");
    }
    let document = bslir::decode(&decorated).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.target(), Some(TARGET));
    assert_eq!(document.encode(), canonical);
    let decoded = document
        .into_programs_for_target(TARGET)
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded, vec![program]);
}

#[test]
fn bslir_reports_version_syntax_and_validation_errors() {
    let canonical = canonical_ir(&minimal_program());
    let version_error = decode_error(&canonical.replacen("bslir 2", "bslir 3", 1));
    assert!(version_error.message.contains("unsupported bslir version"));

    let missing_target = canonical.replacen(&format!("{TARGET_LINE}\n"), "", 1);
    assert!(
        decode_error(&missing_target)
            .message
            .contains("expected `target` field")
    );
    let header_only = decode_error("bslir 2\n");
    assert!(header_only.message.contains("missing `target` field"));

    let legacy_with_target = canonical.replacen("bslir 2", "bslir 1", 1);
    assert!(
        decode_error(&legacy_with_target)
            .message
            .contains("not supported in bslir version 1")
    );
    let duplicate_target = canonical.replacen(
        &format!("{TARGET_LINE}\n"),
        &format!("{TARGET_LINE}\n{TARGET_LINE}\n"),
        1,
    );
    assert!(
        decode_error(&duplicate_target)
            .message
            .contains("must appear exactly once")
    );
    let late_target = format!("{canonical}{TARGET_LINE}\n");
    assert!(
        decode_error(&late_target)
            .message
            .contains("must appear exactly once")
    );
    let non_string_target = canonical.replacen(TARGET_LINE, "target=1.20.1", 1);
    assert!(
        decode_error(&non_string_target)
            .message
            .contains("expected a quoted string")
    );
    let empty_target = canonical.replacen(TARGET_LINE, "target=\"\"", 1);
    assert!(
        decode_error(&empty_target)
            .message
            .contains("must not be empty")
    );

    let unknown_operation = canonical.replacen("tellraw ", "bogus ", 1);
    assert!(
        decode_error(&unknown_operation)
            .message
            .contains("unknown block operation")
    );

    let missing_terminator = canonical.replacen("      return\n", "", 1);
    assert!(
        decode_error(&missing_terminator)
            .message
            .contains("missing a terminator")
    );

    let duplicate_field = canonical.replacen(
        "    public=false\n",
        "    public=false\n    public=false\n",
        1,
    );
    assert!(
        decode_error(&duplicate_field)
            .message
            .contains("duplicate field")
    );

    let invalid_target = canonical.replacen("      return\n", "      jump target=9\n", 1);
    let validation_error = decode_error(&invalid_target);
    assert!(validation_error.message.contains("invalid IR:"));
    assert!(validation_error.message.contains("target block 9"));
}

#[test]
fn bslir_accepts_legacy_v1_as_targetless_and_preserves_the_version() {
    let program = minimal_program();
    let canonical = canonical_ir(&program);
    let legacy = canonical.replacen("bslir 2\n", "bslir 1\n", 1).replacen(
        &format!("{TARGET_LINE}\n"),
        "",
        1,
    );
    let document = bslir::decode(&legacy).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.format_version(), 1);
    assert_eq!(document.target(), None);
    assert_eq!(document.target_offset(), None);
    assert_eq!(document.encode(), legacy);
    let decoded = document
        .into_programs_for_target("1.20.4")
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded, vec![program]);
}

#[test]
fn bslir_reports_target_mismatch_with_the_recorded_target_offset() {
    let canonical = canonical_ir(&minimal_program());
    let document = bslir::decode(&canonical).unwrap_or_else(|error| unreachable!("{error}"));
    let mismatch = document
        .into_programs_for_target("1.20.4")
        .expect_err("a different target must be rejected");
    assert_eq!(mismatch.recorded, TARGET);
    assert_eq!(mismatch.offset, "bslir 2\n".len());
}

#[test]
fn bslir_keeps_legacy_independent_programs_with_shared_function_names() {
    let first = minimal_program();
    let mut second = minimal_program();
    second.namespace = "other".to_owned();
    let encoded = bslir::encode(&[first, second], TARGET);
    let document = bslir::decode(&encoded).unwrap_or_else(|error| unreachable!("{error}"));
    let decoded = document
        .into_programs_for_target(TARGET)
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded.len(), 2);
    assert_eq!(decoded[0].namespace, "ns");
    assert_eq!(decoded[1].namespace, "other");
    assert_eq!(decoded[0].functions.len(), 1);
    assert_eq!(decoded[1].functions.len(), 1);
}

#[test]
fn program_validation_covers_hook_functions() {
    let mut program = lower_source(
        "\
namespace hooked;
fn main() {}
hook tick {}",
    );
    assert_eq!(program.hooks.len(), 1);
    program.hooks[0].function.blocks.clear();
    let error = program
        .validate()
        .err()
        .unwrap_or_else(|| unreachable!("missing validation error"));
    assert!(error.message.contains("has no entry block"));
    assert!(error.message.contains("__bs_hook_0"));
}

#[test]
fn empty_or_targetless_documents_are_rejected() {
    let error = decode_error("bslir 1\n");
    assert!(
        error
            .message
            .contains("expected at least one `program` block")
    );
    let v2_error = decode_error("bslir 2\n");
    assert!(v2_error.message.contains("missing `target` field"));
    let v2_target_only = decode_error("bslir 2\ntarget=\"1.20.1\"\n");
    assert!(
        v2_target_only
            .message
            .contains("expected at least one `program` block")
    );
    assert_eq!(
        bslir::decode("")
            .err()
            .unwrap_or_else(|| unreachable!("missing error"))
            .message,
        "missing `bslir` header"
    );
}

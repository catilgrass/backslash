//! Textual `.bslir` format tests.

use ir::{Operation, Program, bslir, lower};
use lang_frontend::analyze_source;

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
    let encoded = bslir::encode(std::slice::from_ref(&program));
    assert!(encoded.contains("\\u0000"));
    let decoded = bslir::decode(&encoded).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded, vec![program]);
    assert_eq!(bslir::encode(&decoded), encoded);
}

#[test]
fn bslir_accepts_comments_bom_and_crlf() {
    let program = minimal_program();
    let canonical = bslir::encode(std::slice::from_ref(&program));
    let mut decorated = String::from("\u{feff}// leading comment\r\n");
    for line in canonical.lines() {
        decorated.push_str(line);
        decorated.push_str(" // trailing comment\r\n");
    }
    let decoded = bslir::decode(&decorated).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded, vec![program]);
    assert_eq!(bslir::encode(&decoded), canonical);
}

#[test]
fn bslir_reports_version_syntax_and_validation_errors() {
    let canonical = bslir::encode(std::slice::from_ref(&minimal_program()));
    let version_error = decode_error(&canonical.replacen("bslir 1", "bslir 2", 1));
    assert!(version_error.message.contains("unsupported bslir version"));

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
fn empty_bslir_documents_are_rejected() {
    let error = decode_error("bslir 1\n");
    assert!(
        error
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

//! Textual `.bslir` format tests.

use ir::{Limits, Operation, Program, bslir, lower};
use lang_frontend::analyze_source;

const TARGET: &str = "1.20.1";
const TARGET_LINE: &str = "target=\"1.20.1\"";
const LIMITS_LINE: &str =
    "limits max_recursion_depth=64 max_concurrent_tasks=64 max_matrix_expansion=4096";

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
    assert!(encoded.starts_with("bslir 3\ntarget=\"1.20.1\"\n"));
    assert!(encoded.contains(&format!("{LIMITS_LINE}\n")));
    let document = bslir::decode(&encoded).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.format_version(), 3);
    assert_eq!(document.target(), Some(TARGET));
    assert_eq!(document.target_offset(), Some("bslir 3\n".len()));
    assert_eq!(document.limits(), Some(Limits::default()));
    assert_eq!(document.encode(), encoded);
    let decoded = document
        .into_programs_for_target(TARGET)
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded, vec![program]);
}

#[test]
fn bslir_roundtrips_overload_groups_and_public_names() {
    let program = lower_source(
        "\
namespace ns;
pub fn helper(value: Int) -> Int {
    return value;
}
pub fn helper(value: Bool) -> Int {
    if value {
        return 1;
    }
    return 0;
}
fn main() {
    let a = helper(1);
    let b = helper(true);
}",
    );
    let overloaded: Vec<_> = program
        .functions
        .iter()
        .filter(|function| function.overload_group.is_some())
        .collect();
    assert_eq!(overloaded.len(), 2);
    assert!(
        overloaded
            .iter()
            .all(|function| function.overload_group.as_deref() == Some("helper"))
    );
    assert!(
        overloaded
            .iter()
            .all(|function| function.public_name.is_some())
    );
    let encoded = canonical_ir(&program);
    assert!(encoded.contains("overload_group=\"helper\""));
    assert!(encoded.contains("public_name=\"helper__"));
    let document = bslir::decode(&encoded).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.format_version(), 3);
    assert_eq!(document.encode(), encoded);
    let decoded = document
        .into_programs_for_target(TARGET)
        .unwrap_or_else(|error| unreachable!("{error}"));
    let decoded_overloaded: Vec<_> = decoded[0]
        .functions
        .iter()
        .filter(|function| function.overload_group.is_some())
        .collect();
    assert_eq!(decoded_overloaded.len(), 2);
    assert!(decoded_overloaded.iter().all(|function| {
        function.overload_group.as_deref() == Some("helper") && function.public_name.is_some()
    }));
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
    let version_error = decode_error(&canonical.replacen("bslir 3", "bslir 4", 1));
    assert!(version_error.message.contains("unsupported bslir version"));

    let missing_target = canonical.replacen(&format!("{TARGET_LINE}\n"), "", 1);
    assert!(
        decode_error(&missing_target)
            .message
            .contains("expected `target` field")
    );
    let v2_header_only = decode_error("bslir 2\n");
    assert!(v2_header_only.message.contains("missing `target` field"));
    let header_only = decode_error("bslir 3\n");
    assert!(header_only.message.contains("missing `target` field"));
    let missing_limits = canonical.replacen(&format!("{LIMITS_LINE}\n"), "", 1);
    assert!(
        decode_error(&missing_limits)
            .message
            .contains("expected `limits` field")
    );
    let header_target_only = decode_error("bslir 3\ntarget=\"1.20.1\"\n");
    assert!(
        header_target_only
            .message
            .contains("missing `limits` field")
    );

    let legacy_with_target = canonical.replacen("bslir 3", "bslir 1", 1);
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
    let legacy = canonical
        .replacen("bslir 3\n", "bslir 1\n", 1)
        .replacen(&format!("{TARGET_LINE}\n"), "", 1)
        .replacen(&format!("{LIMITS_LINE}\n"), "", 1);
    let document = bslir::decode(&legacy).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.format_version(), 1);
    assert_eq!(document.target(), None);
    assert_eq!(document.target_offset(), None);
    assert_eq!(document.limits(), None);
    assert_eq!(document.encode(), legacy);
    let decoded = document
        .into_programs_for_target("1.20.4")
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded, vec![program]);
}

#[test]
fn bslir_accepts_v2_as_read_only_and_preserves_the_version() {
    let program = minimal_program();
    let canonical = canonical_ir(&program);
    let v2 = canonical.replacen("bslir 3\n", "bslir 2\n", 1).replacen(
        &format!("{LIMITS_LINE}\n"),
        "",
        1,
    );
    let document = bslir::decode(&v2).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.format_version(), 2);
    assert_eq!(document.target(), Some(TARGET));
    assert_eq!(document.limits(), None);
    assert_eq!(document.encode(), v2);
    let decoded = document
        .into_programs_for_target(TARGET)
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded, vec![program]);
}

#[test]
fn bslir_roundtrips_non_default_v3_limits() {
    let program = minimal_program();
    let limits = Limits {
        max_recursion_depth: 12,
        max_concurrent_tasks: 7,
        max_matrix_expansion: 99,
    };
    let encoded = bslir::encode_with_limits(std::slice::from_ref(&program), TARGET, limits);
    assert!(encoded.contains(
        "limits max_recursion_depth=12 max_concurrent_tasks=7 max_matrix_expansion=99\n"
    ));
    let document = bslir::decode(&encoded).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.limits(), Some(limits));
    assert_eq!(document.encode(), encoded);
}

#[test]
fn bslir_roundtrips_async_tasks_and_legacy_async_inference() {
    let program = lower_source(
        "\
namespace asyncdoc;
use std.time;
fn helper() {}
async fn ticker(n: Int) -> Int {
    let done = n > 0;
    await wait_until(done);
    await wait(1);
    return n;
}
async fn main() {
    let t = spawn ticker(1);
    let v = await t;
    let w = await ticker(v);
    t.cancel();
}",
    );
    let encoded = canonical_ir(&program);
    assert!(encoded.contains("async=true"), "{encoded}");
    assert!(encoded.contains("async=false"), "{encoded}");
    assert!(encoded.contains("type_task("), "{encoded}");
    assert!(encoded.contains("spawn slot="), "{encoded}");
    assert!(encoded.contains("task_cancel task="), "{encoded}");
    assert!(encoded.contains("wait_until condition="), "{encoded}");
    assert!(encoded.contains("await_call function="), "{encoded}");
    assert!(encoded.contains("await_task task="), "{encoded}");
    let document = bslir::decode(&encoded).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.format_version(), 3);
    assert_eq!(document.encode(), encoded);
    let decoded = document
        .into_programs_for_target(TARGET)
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded, vec![program]);

    let legacy_program = lower_source(
        "\
namespace legacyasync;
use std.time;
async fn worker() {
    await wait(4);
}
fn main() {}",
    );
    let v3 = canonical_ir(&legacy_program);
    let mut without_async_fields = v3
        .lines()
        .filter(|line| !line.trim_start().starts_with("async="))
        .collect::<Vec<_>>()
        .join("\n");
    without_async_fields.push('\n');
    let v2 = without_async_fields
        .replacen("bslir 3\n", "bslir 2\n", 1)
        .replacen(&format!("{LIMITS_LINE}\n"), "", 1);
    let document = bslir::decode(&v2).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.format_version(), 2);
    let decoded = document
        .into_programs_for_target(TARGET)
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded.len(), 1);
    let worker = decoded[0]
        .functions
        .iter()
        .find(|function| function.name == "worker")
        .unwrap_or_else(|| unreachable!("missing worker"));
    assert!(worker.is_async);
    let main = decoded[0]
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap_or_else(|| unreachable!("missing main"));
    assert!(!main.is_async);
}

#[test]
fn bslir_validates_v3_limits_metadata() {
    let canonical = canonical_ir(&minimal_program());
    let v2_with_limits = canonical.replacen("bslir 3\n", "bslir 2\n", 1);
    assert!(
        decode_error(&v2_with_limits)
            .message
            .contains("`limits` field is not supported in bslir version 2")
    );
    let duplicate_limits = canonical.replacen(
        &format!("{LIMITS_LINE}\n"),
        &format!("{LIMITS_LINE}\n{LIMITS_LINE}\n"),
        1,
    );
    assert!(
        decode_error(&duplicate_limits)
            .message
            .contains("must appear exactly once")
    );
    let zero_limit = canonical.replacen("max_recursion_depth=64", "max_recursion_depth=0", 1);
    assert!(
        decode_error(&zero_limit)
            .message
            .contains("must be a positive integer")
    );
    let reordered_limits = canonical.replacen(
        LIMITS_LINE,
        "limits max_concurrent_tasks=64 max_recursion_depth=64 max_matrix_expansion=4096",
        1,
    );
    assert!(
        decode_error(&reordered_limits)
            .message
            .contains("expected `max_recursion_depth`")
    );
}

#[test]
fn bslir_reports_target_mismatch_with_the_recorded_target_offset() {
    let canonical = canonical_ir(&minimal_program());
    let document = bslir::decode(&canonical).unwrap_or_else(|error| unreachable!("{error}"));
    let mismatch = document
        .into_programs_for_target("1.20.4")
        .expect_err("a different target must be rejected");
    assert_eq!(mismatch.recorded, TARGET);
    assert_eq!(mismatch.offset, "bslir 3\n".len());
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
    let v3_limits_only = decode_error(&format!("bslir 3\ntarget=\"1.20.1\"\n{LIMITS_LINE}\n"));
    assert!(
        v3_limits_only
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

#[test]
#[allow(clippy::too_many_lines)]
fn bslir_roundtrips_execute_matrices() {
    let program = lower_source(
        "\
namespace matrix;
use std.exe;
use std.anchor;
fn main() {
    let place = anchor.spawn(1, 2, 3);
    execute as [@e, @a] positioned [1, 0] [2, 2] 3 in [\"minecraft:overworld\", \"minecraft:overworld\"] {
        raw { say block; };
    };
    execute as [@e] at place {
        raw { say anchor; };
    };
    execute at [@e, @a] {
        raw { say at; };
    };
    execute at nearest_block([\"minecraft:stone\", \"minecraft:dirt\"], [2, 1]) {
        raw { say near; };
    };
    execute at each_block([\"minecraft:stone\", \"minecraft:dirt\"], 1) {
        raw { say each; };
    };
    execute at target_block([\"minecraft:stone\", \"minecraft:dirt\"]) {
        raw { say target; };
    };
    execute as [] {
        raw { say empty; };
    };
}",
    );
    let encoded = canonical_ir(&program);
    assert!(encoded.contains("execute_matrix function="), "{encoded}");
    assert!(encoded.contains("execute_block_branch("), "{encoded}");
    assert!(
        encoded.contains("execute_at_nearest_block_branch("),
        "{encoded}"
    );
    assert!(
        encoded.contains("execute_at_each_block_branch("),
        "{encoded}"
    );
    assert!(
        encoded.contains("execute_at_target_block_branch("),
        "{encoded}"
    );
    assert!(encoded.contains("branches=[]"), "{encoded}");
    let document = bslir::decode(&encoded).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.format_version(), 3);
    assert_eq!(document.encode(), encoded);
    let decoded = document
        .into_programs_for_target(TARGET)
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded, vec![program]);
    assert_eq!(bslir::encode(&decoded, TARGET), encoded);
}

#[test]
fn bslir_roundtrips_recursive_call_cycles() {
    let program = lower_source(
        "\
namespace rec;
fn even(n: Int) -> Int {
    if n <= 0 { return 1; };
    return odd(n - 1);
}
fn odd(n: Int) -> Int {
    if n <= 0 { return 0; };
    return even(n - 1);
}
fn main() {
    let x = even(4);
    let y = even(3);
}",
    );
    let encoded = canonical_ir(&program);
    let document = bslir::decode(&encoded).unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(document.limits(), Some(Limits::default()));
    assert_eq!(document.encode(), encoded);
    let decoded = document
        .into_programs_for_target(TARGET)
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded.len(), 1);
    let names: Vec<&str> = decoded[0]
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .collect();
    assert_eq!(names, vec!["even", "odd", "main"]);
    assert_eq!(bslir::encode(&decoded, TARGET), encoded);
}

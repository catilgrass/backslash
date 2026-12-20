//! Raw command and proc lowering, optimization, and textual IR tests.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for Vec; the
// test crate has no library API, so the allow is test-only.
#![allow(clippy::assert_is_empty)]

use ir::{Operation, Program, has_opaque_function_calls, lower, optimize};
use lang_frontend::{AnalyzedIntExpr, analyze_source};

fn lower_source(source: &str) -> Program {
    let analysis = analyze_source(source);
    assert!(
        analysis.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        analysis.diagnostics
    );
    let analyzed = analysis
        .analyzed
        .unwrap_or_else(|| unreachable!("missing analyzed program"));
    let program = lower(&analyzed);
    program
        .validate()
        .unwrap_or_else(|error| unreachable!("invalid lowered IR: {}", error.message));
    program
}

#[test]
fn lowers_raw_blocks_and_proc_operations_in_order() {
    let program = lower_source(
        r"
namespace rawlower;
fn main() {
    raw {
        /say one;
        /say two;
    };
    proc {literal
line};
}
",
    );
    let main = program.main_function();
    let operations = &main.blocks[0].operations;
    assert_eq!(
        operations,
        &vec![
            Operation::Raw {
                command: "say one".to_owned(),
            },
            Operation::Raw {
                command: "say two".to_owned(),
            },
            Operation::Proc {
                text: "literal\nline".to_owned(),
            },
        ]
    );
}

#[test]
fn proc_keeps_local_writes_in_optimized_functions() {
    let program = optimize(&lower_source(
        r"
namespace procbarrier;
fn main() {
    let hidden = 424242;
    proc {literal};
}
",
    ));
    assert!(program.main_function().blocks.iter().any(|block| {
        block.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Let { value, .. } | Operation::Assign { value, .. }
                    if *value == AnalyzedIntExpr::Literal(424_242)
            )
        })
    }));
}

#[test]
fn proc_content_does_not_mark_opaque_function_calls() {
    let mut program = lower_source(
        r"
namespace procopaque;
fn main() {
    proc {function hidden:fn};
}
",
    );
    assert!(!has_opaque_function_calls(&program));
    let main = program
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .unwrap_or_else(|| unreachable!("missing main"));
    main.blocks[0].operations.push(Operation::Raw {
        command: "function hidden:fn".to_owned(),
    });
    assert!(has_opaque_function_calls(&program));
}

#[test]
fn bslir_roundtrips_proc_operations() {
    let program = lower_source(
        r"
namespace rawir;
fn main() {
    raw {
        /say one;
        proc {first line
second line}
    };
    proc {final};
}
",
    );
    let encoded = ir::bslir::encode(std::slice::from_ref(&program), "1.20.1");
    assert!(encoded.contains("raw command=\"say one\""));
    assert!(encoded.contains("proc text=\"first line\\nsecond line\""));
    assert!(encoded.contains("proc text=\"final\""));
    let document = ir::bslir::decode(&encoded).unwrap_or_else(|error| unreachable!("{error}"));
    let decoded = document
        .into_programs_for_target("1.20.1")
        .unwrap_or_else(|error| unreachable!("{error}"));
    assert_eq!(decoded, vec![program]);
}

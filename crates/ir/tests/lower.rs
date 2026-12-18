//! IR lowering tests for plain and suspending programs.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for diagnostic
// lists; `is_empty` is clearer in these test assertions.
#![allow(clippy::assert_is_empty)]

use ir::{Operation, Terminator, lower};

fn analyze(source: &str) -> lang_frontend::AnalyzedProgram {
    let result = lang_frontend::analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.analyzed.unwrap_or_else(|| unreachable!())
}

#[test]
fn lowers_a_wait_into_two_basic_blocks() {
    let analyzed = analyze(include_str!("../../../examples/hello.bsl"));
    let program = lower(&analyzed);
    assert!(program.validate().is_ok());
    assert!(program.is_coroutine());
    assert_eq!(program.namespace, "say-some");
    let main = program.main_function();
    assert_eq!(main.blocks.len(), 2);
    assert_eq!(
        main.entry().operations,
        vec![Operation::Tellraw {
            selector: "@a".to_owned(),
            text: "hi".to_owned(),
        }]
    );
    assert_eq!(
        main.entry().terminator,
        Terminator::Suspend { ticks: 40, next: 1 }
    );
    let resume = main.block(1).unwrap_or_else(|| unreachable!());
    assert_eq!(
        resume.operations,
        vec![Operation::Tellraw {
            selector: "@a".to_owned(),
            text: "bye".to_owned(),
        }]
    );
    assert_eq!(resume.terminator, Terminator::Return);
}

#[test]
fn lowers_a_plain_program_to_one_return_block() {
    let analyzed = analyze(
        "\
namespace plain;
use std.exe;
fn main() {
    raw(\"say hi\");
}",
    );
    let program = lower(&analyzed);
    assert!(program.validate().is_ok());
    assert!(!program.is_coroutine());
    let main = program.main_function();
    assert_eq!(main.blocks.len(), 1);
    assert_eq!(main.entry().terminator, Terminator::Return);
    assert_eq!(
        main.entry().operations,
        vec![Operation::Raw {
            command: "say hi".to_owned(),
        }]
    );
}

#[test]
fn validation_rejects_a_missing_entry_block() {
    let program = ir::Program {
        namespace: "ns".to_owned(),
        functions: Vec::new(),
    };
    assert!(program.validate().is_err());
}

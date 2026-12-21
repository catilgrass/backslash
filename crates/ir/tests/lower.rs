//! IR lowering tests for plain and suspending programs.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for diagnostic
// lists; `is_empty` is clearer in these test assertions.
#![allow(clippy::assert_is_empty)]

use ir::{Operation, Terminator, lower};
use lang_frontend::{AnalyzedExecuteBranch, CheckedType};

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
fn lowers_async_calls_spawns_tasks_and_wait_until() {
    let analyzed = analyze(
        "\
namespace asyncir;
use std.time;
struct Pair { x: Int }
async fn produce(n: Int) -> Pair {
    let ready = n > 0;
    await wait_until(ready);
    await wait(2);
    return Pair { x: n };
}
async fn child(n: Int) -> Int {
    return n + 1;
}
async fn main() {
    let p = await produce(1);
    let t = spawn child(p.x);
    t.cancel();
    let v = await t;
    let direct = await child(v);
}",
    );
    let program = lower(&analyzed);
    assert!(program.validate().is_ok(), "{:?}", program.validate().err());
    let produce = program
        .functions
        .iter()
        .find(|function| function.name == "produce")
        .unwrap_or_else(|| unreachable!("missing produce"));
    assert!(produce.is_async);
    assert!(
        produce
            .blocks
            .iter()
            .any(|block| matches!(&block.terminator, Terminator::WaitUntil { site: 0, .. }))
    );
    assert!(
        produce
            .blocks
            .iter()
            .any(|block| matches!(&block.terminator, Terminator::Suspend { ticks: 2, .. }))
    );
    assert!(
        produce
            .return_type
            .as_ref()
            .is_some_and(|ty| matches!(ty, CheckedType::Struct(_)))
    );

    let main = program.main_function();
    assert!(main.is_async);
    assert!(
        main.local_types
            .iter()
            .any(|ty| matches!(ty, CheckedType::Task(Some(inner)) if **inner == CheckedType::Int)),
        "{:?}",
        main.local_types
    );
    assert!(main.blocks.iter().any(|block| {
        block
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::Spawn { .. }))
    }));
    assert!(main.blocks.iter().any(|block| {
        block
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::TaskCancel { .. }))
    }));
    assert!(
        main.blocks
            .iter()
            .any(|block| matches!(&block.terminator, Terminator::AwaitCall { .. }))
    );
    assert!(
        main.blocks
            .iter()
            .any(|block| matches!(&block.terminator, Terminator::AwaitTask { .. }))
    );
}

#[test]
fn lowers_a_plain_program_to_one_return_block() {
    let analyzed = analyze(
        "\
namespace plain;
use std.exe;
fn main() {
    raw { say hi; };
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
        hooks: Vec::new(),
        entity_score_keys: std::collections::BTreeSet::new(),
        location_score_keys: std::collections::BTreeSet::new(),
        global_score_keys: std::collections::BTreeSet::new(),
        predicate_conditions: Vec::new(),
        structs: std::collections::BTreeMap::new(),
    };
    assert!(program.validate().is_err());
}

#[test]
fn lowers_if_else_to_branch_then_jump_and_merge_blocks() {
    let analyzed = analyze(
        "\
namespace branchy;
fn main() {
    let x = 1;
    if x < 2 {
        x = 3;
    } else {
        x = 4;
    }
    x = 5;
}",
    );
    let program = lower(&analyzed);
    assert!(program.validate().is_ok());
    let main = program.main_function();
    assert_eq!(main.local_count, 1);
    assert_eq!(main.blocks.len(), 4);
    assert!(matches!(
        &main.entry().terminator,
        Terminator::Branch {
            then_block: 1,
            else_block: 2,
            ..
        }
    ));
    assert_eq!(
        main.block(1).unwrap_or_else(|| unreachable!()).terminator,
        Terminator::Jump { target: 3 }
    );
    assert_eq!(
        main.block(2).unwrap_or_else(|| unreachable!()).terminator,
        Terminator::Jump { target: 3 }
    );
    assert_eq!(
        main.block(3).unwrap_or_else(|| unreachable!()).terminator,
        Terminator::Return
    );
    assert!(matches!(
        &main.block(3).unwrap_or_else(|| unreachable!()).operations[0],
        Operation::Assign { slot: 0, .. }
    ));
}

#[test]
fn lowers_while_to_a_bounded_counter_loop() {
    let analyzed = analyze(
        "\
namespace loops;
fn main() {
    let i = 0;
    while i < 3 {
        i = i + 1;
    }
}",
    );
    let program = lower(&analyzed);
    assert!(program.validate().is_ok());
    let main = program.main_function();
    assert_eq!(main.local_count, 3);
    assert_eq!(main.blocks.len(), 4);
    assert!(matches!(
        &main.entry().terminator,
        Terminator::Jump { target: 1 }
    ));
    assert!(main.entry().operations.iter().any(|operation| matches!(
        operation,
        Operation::ResetLoopCounter {
            slot: 1,
            limit: ir::DEFAULT_WHILE_LIMIT
        }
    )));
    assert!(matches!(
        &main.block(1).unwrap_or_else(|| unreachable!()).terminator,
        Terminator::LoopBranch {
            body_block: 2,
            exit_block: 3,
            remaining_slot: 1,
            exit_slot: 2,
            ..
        }
    ));
    assert!(main.entry().operations.iter().any(|operation| matches!(
        operation,
        Operation::Let {
            slot: 2,
            value: lang_frontend::AnalyzedIntExpr::Literal(0)
        }
    )));
    let body = main.block(2).unwrap_or_else(|| unreachable!());
    assert!(matches!(
        body.operations.last(),
        Some(Operation::DecrementLoopCounter { slot: 1 })
    ));
    assert_eq!(body.terminator, Terminator::Jump { target: 1 });
    assert_eq!(
        main.block(3).unwrap_or_else(|| unreachable!()).terminator,
        Terminator::Return
    );
}

#[test]
fn nested_whiles_use_distinct_budget_and_exit_claim_slots() {
    let analyzed = analyze(
        "\
namespace nested;
fn main() {
    let a = 0;
    while a < 2 {
        let b = 0;
        while b < 2 {
            b = b + 1;
        }
        a = a + 1;
    }
}",
    );
    let program = lower(&analyzed);
    assert!(program.validate().is_ok());
    let main = program.main_function();
    let mut slots = Vec::new();
    for block in &main.blocks {
        if let Terminator::LoopBranch {
            remaining_slot,
            exit_slot,
            ..
        } = &block.terminator
        {
            slots.push((*remaining_slot, *exit_slot));
        }
    }
    assert_eq!(slots.len(), 2);
    let mut all_slots: Vec<u32> = slots
        .iter()
        .flat_map(|(remaining, exit)| [*remaining, *exit])
        .collect();
    all_slots.sort_unstable();
    all_slots.dedup();
    assert_eq!(all_slots.len(), 4);
    assert_eq!(main.local_count, 6);
}

#[test]
fn lowers_typed_calls_and_return_value_terminators() {
    let analyzed = analyze(
        "\
namespace abi;
fn add(a: Int, b: Int) -> Int {
    return a + b;
}
fn main() {
    let x = add(1, 2);
}",
    );
    let program = lower(&analyzed);
    assert!(program.validate().is_ok());
    let add = program
        .functions
        .iter()
        .find(|function| function.name == "add")
        .unwrap_or_else(|| unreachable!());
    assert_eq!(add.parameter_count, 2);
    assert_eq!(add.local_count, 2);
    assert_eq!(add.return_type, Some(CheckedType::Int));
    assert!(matches!(
        &add.entry().terminator,
        Terminator::ReturnValue { .. }
    ));
    let main = program.main_function();
    assert!(matches!(
        &main.entry().operations[0],
        Operation::Let {
            value: lang_frontend::AnalyzedIntExpr::Call { function, arguments, .. },
            ..
        } if function == "add" && arguments.len() == 2
    ));
}

#[test]
fn lowers_execute_block_to_a_generated_function_operation() {
    let analyzed = analyze(
        "\
namespace exe;
use std.exe;
fn main() {
    execute as @a positioned 0 64 0 {
        tellraw(self, \"hi\");
    };
}",
    );
    let program = lower(&analyzed);
    assert!(program.validate().is_ok());
    assert_eq!(program.functions.len(), 2);
    let main = program.main_function();
    assert!(matches!(
        &main.entry().operations[0],
        Operation::ExecuteBlock {
            selector: Some(selector),
            position: Some([0, 64, 0]),
            dimension: None,
            at_anchor: None,
            at_selector: None,
            function,
        } if selector == "@a" && function == "__bs_block_0"
    ));
    let block = program
        .functions
        .iter()
        .find(|function| function.name == "__bs_block_0")
        .unwrap_or_else(|| unreachable!());
    assert_eq!(block.parameter_count, 0);
    assert!(block.return_type.is_none());
    assert_eq!(
        block.entry().operations,
        vec![Operation::Tellraw {
            selector: "@s".to_owned(),
            text: "hi".to_owned(),
        }]
    );
}

#[test]
fn lowers_execute_matrix_to_one_operation_and_generated_block() {
    let analyzed = analyze(
        "\
namespace matrix;
use std.exe;
fn main() {
    execute positioned [2, 0, 2] 0 0 {
        tellraw(self, \"hi\");
    };
    execute at nearest_block([\"minecraft:stone\", \"minecraft:dirt\"], [2, 1]) {
    };
}",
    );
    let program = lower(&analyzed);
    assert!(program.validate().is_ok());
    assert_eq!(program.functions.len(), 3);
    let main = program.main_function();
    assert!(matches!(
        &main.entry().operations[0],
        Operation::ExecuteMatrix {
            branches,
            function,
        } if function == "__bs_block_0" && branches.len() == 2
            && branches.iter().all(|branch| matches!(branch, AnalyzedExecuteBranch::Block { .. }))
    ));
    assert!(matches!(
        &main.entry().operations[1],
        Operation::ExecuteMatrix {
            branches,
            function,
        } if function == "__bs_block_1" && branches.len() == 4
            && branches.iter().all(|branch| matches!(branch, AnalyzedExecuteBranch::AtNearestBlock { .. }))
    ));
    assert!(ir::validate_matrix_expansion(std::slice::from_ref(&program), 4).is_ok());
    let error = ir::validate_matrix_expansion(&[program], 3)
        .expect_err("four branches must exceed a limit of three");
    assert!(error.contains("max_matrix_expansion=3"), "{error}");
}

#[test]
fn lowers_coroutine_branches_and_loops_with_suspends() {
    let analyzed = analyze(
        "\
namespace coro;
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
}",
    );
    let program = lower(&analyzed);
    assert!(program.validate().is_ok());
    assert!(program.is_coroutine());
    let main = program.main_function();
    assert_eq!(main.blocks.len(), 10);
    assert!(matches!(
        &main.entry().terminator,
        Terminator::Branch {
            then_block: 1,
            else_block: 2,
            ..
        }
    ));
    let suspend_targets: Vec<usize> = main
        .blocks
        .iter()
        .filter_map(|block| match &block.terminator {
            Terminator::Suspend { next, .. } => Some(*next),
            _ => None,
        })
        .collect();
    assert_eq!(suspend_targets, vec![4, 5, 9]);
    assert!(
        main.blocks
            .iter()
            .any(|block| matches!(&block.terminator, Terminator::LoopBranch { .. }))
    );
}

#[test]
fn lowers_anchor_spawn_execute_at_and_destroy() {
    let analyzed = analyze(
        "\
namespace ns;
use std.exe;
fn main() {
    let place = std.anchor.spawn(1, 64, -2);
    execute at place {
        raw { say here; };
    };
    std.anchor.destroy(place);
}",
    );
    let program = lower(&analyzed);
    assert!(program.validate().is_ok());
    let main = program.main_function();
    assert_eq!(main.anchor_count, 1);
    assert!(matches!(
        &main.entry().operations[0],
        Operation::AnchorSpawn {
            slot: 0,
            position: [1, 64, -2],
        }
    ));
    assert!(matches!(
        &main.entry().operations[1],
        Operation::ExecuteBlock {
            selector: None,
            position: None,
            at_anchor: Some(0),
            ..
        }
    ));
    assert!(matches!(
        &main.entry().operations[2],
        Operation::AnchorDestroy { slot: 0 }
    ));
    let block = program
        .functions
        .iter()
        .find(|function| function.name == "__bs_block_0")
        .unwrap_or_else(|| unreachable!());
    assert_eq!(block.anchor_count, 0);
}

#[test]
fn lowers_tick_hooks_with_persistent_state_slots() {
    let analyzed = analyze(
        "\
namespace hooks;
fn main() {}
hook tick(period = 20) {
    state count = 1;
    count = count + 1;
}",
    );
    let program = lower(&analyzed);
    assert!(program.validate().is_ok());
    assert_eq!(program.hooks.len(), 1);
    let hook = &program.hooks[0];
    assert_eq!(hook.event, "tick");
    assert_eq!(hook.period, 20);
    assert_eq!(hook.states.len(), 1);
    assert_eq!(hook.states[0].slot, 0);
    assert_eq!(hook.states[0].initial, 1);
    assert_eq!(hook.function.name, "__bs_hook_0");
    assert_eq!(hook.function.local_count, 1);
    assert_eq!(hook.function.parameter_count, 0);
    assert!(hook.function.return_type.is_none());
    assert!(matches!(
        &hook.function.entry().operations[0],
        Operation::Assign { slot: 0, .. }
    ));
}

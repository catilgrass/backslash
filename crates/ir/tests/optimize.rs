//! Optimizer behavior tests.

use ir::{Operation, Program, Terminator, optimize};
use lang_frontend::{
    AnalyzedCondition, AnalyzedIntExpr, AnalyzedStructExpr, AnalyzedTextPart, AnalyzedValueExpr,
    analyze_source,
};

fn lower(source: &str) -> Program {
    let analysis = analyze_source(source);
    assert!(
        analysis.diagnostics.is_empty(),
        "unexpected diagnostics: {:?}",
        analysis.diagnostics
    );
    let analyzed = analysis
        .analyzed
        .unwrap_or_else(|| unreachable!("missing analyzed program"));
    let program = ir::lower(&analyzed);
    program
        .validate()
        .unwrap_or_else(|error| panic!("invalid lowered IR: {}", error.message));
    program
}

fn optimized(source: &str) -> Program {
    let program = optimize(&lower(source));
    program
        .validate()
        .unwrap_or_else(|error| panic!("invalid optimized IR: {}", error.message));
    assert_eq!(
        program,
        optimize(&program),
        "optimization must be idempotent"
    );
    program
}

fn function_names(program: &Program) -> Vec<&str> {
    program
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .collect()
}

fn has_tellraw(program: &Program, text: &str) -> bool {
    program.functions.iter().any(|function| {
        function.blocks.iter().any(|block| {
            block.operations.iter().any(
                |operation| matches!(operation, Operation::Tellraw { text: candidate, .. } if candidate == text),
            )
        })
    })
}

fn statement_call_count(program: &Program, target: &str) -> usize {
    program
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .flat_map(|block| &block.operations)
        .filter(
            |operation| matches!(operation, Operation::Call { function, .. } if function == target),
        )
        .count()
}

fn expression_call_exists(program: &Program, target: &str) -> bool {
    program.functions.iter().any(|function| {
        function.blocks.iter().any(|block| {
            block
                .operations
                .iter()
                .any(|operation| operation_expression_call_exists(operation, target))
                || terminator_expression_call_exists(&block.terminator, target)
        })
    })
}

fn operation_expression_call_exists(operation: &Operation, target: &str) -> bool {
    match operation {
        Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
            parts.iter().any(|part| match part {
                AnalyzedTextPart::Score(expression) => expression_call(expression, target),
                AnalyzedTextPart::Text(_) | AnalyzedTextPart::EntityNbtText { .. } => false,
            })
        }
        Operation::SetLocationScore { value, .. }
        | Operation::SetEntityScore { value, .. }
        | Operation::SetGlobalScore { value, .. }
        | Operation::Let { value, .. }
        | Operation::Assign { value, .. } => expression_call(value, target),
        Operation::Call { arguments, .. } => arguments
            .iter()
            .any(|argument| value_call(argument, target)),
        _ => false,
    }
}

fn terminator_expression_call_exists(terminator: &Terminator, target: &str) -> bool {
    match terminator {
        Terminator::Branch { condition, .. }
        | Terminator::LoopBranch { condition, .. }
        | Terminator::WaitUntil { condition, .. } => condition_call(condition, target),
        Terminator::AwaitCall { arguments, .. } => arguments
            .iter()
            .any(|argument| value_call(argument, target)),
        Terminator::AwaitTask { task, .. } => expression_call(task, target),
        Terminator::ReturnValue { value } => value_call(value, target),
        Terminator::Return | Terminator::Suspend { .. } | Terminator::Jump { .. } => false,
    }
}

fn condition_call(condition: &AnalyzedCondition, target: &str) -> bool {
    if let AnalyzedCondition::Compare { left, right, .. } = condition {
        expression_call(left, target) || expression_call(right, target)
    } else {
        false
    }
}

fn expression_call(expression: &AnalyzedIntExpr, target: &str) -> bool {
    match expression {
        AnalyzedIntExpr::Call {
            function,
            arguments,
            ..
        } => {
            function == target
                || arguments
                    .iter()
                    .any(|argument| value_call(argument, target))
        }
        AnalyzedIntExpr::Neg(inner) => expression_call(inner, target),
        AnalyzedIntExpr::Binary { left, right, .. } => {
            expression_call(left, target) || expression_call(right, target)
        }
        _ => false,
    }
}

fn value_call(value: &AnalyzedValueExpr, target: &str) -> bool {
    match value {
        AnalyzedValueExpr::Scalar(expression) => expression_call(expression, target),
        AnalyzedValueExpr::Struct(AnalyzedStructExpr::Call { function, .. }) => function == target,
        AnalyzedValueExpr::Struct(_) | AnalyzedValueExpr::Array(_) => false,
    }
}

fn has_literal_write(program: &Program, value: i32) -> bool {
    program.functions.iter().any(|function| {
        function.blocks.iter().any(|block| {
            block.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::Let {
                        value: AnalyzedIntExpr::Literal(candidate),
                        ..
                    } | Operation::Assign {
                        value: AnalyzedIntExpr::Literal(candidate),
                        ..
                    } if *candidate == value
                )
            })
        })
    })
}

#[test]
fn removes_unreachable_functions_dead_writes_and_single_use_calls() {
    let program = optimized(
        "\
namespace opt;
use std.exe;
fn unused() { tellraw(@a, \"unused\"); }
fn helper(value: Int) { tellraw(@a, \"helper\"); }
fn pure(value: Int) -> Int {
    return value + 1;
}
fn main() {
    let dead = 1234567;
    let value = pure(4);
    helper(value);
}",
    );
    assert_eq!(function_names(&program), vec!["main"]);
    assert!(!has_tellraw(&program, "unused"));
    assert!(has_tellraw(&program, "helper"));
    assert!(!has_literal_write(&program, 1_234_567));
    assert_eq!(statement_call_count(&program, "helper"), 0);
    assert!(!expression_call_exists(&program, "pure"));
    assert_eq!(program.functions[0].blocks.len(), 1);
}

#[test]
fn keeps_multi_call_and_public_and_raw_functions() {
    let program = optimized(
        "\
namespace keep;
use std.exe;
fn repeated() { tellraw(@a, \"repeated\"); }
pub fn exported() { tellraw(@a, \"exported\"); }
fn opaque() {
    let first = pure_twice();
    let second = pure_twice();
    raw { say opaque; };
}
fn pure_twice() -> Int { return 0; }
fn main() {
    repeated();
    repeated();
    exported();
    opaque();
}",
    );
    assert!(function_names(&program).contains(&"repeated"));
    assert!(function_names(&program).contains(&"exported"));
    assert!(function_names(&program).contains(&"opaque"));
    assert!(function_names(&program).contains(&"pure_twice"));
    assert_eq!(statement_call_count(&program, "repeated"), 2);
    assert_eq!(statement_call_count(&program, "exported"), 1);
    assert_eq!(statement_call_count(&program, "opaque"), 1);
}

#[test]
fn preserves_local_writes_in_functions_with_raw_commands() {
    let program = optimized(
        "\
namespace rawlocal;
use std.exe;
fn main() {
    let hidden = 424242;
    raw { say done; };
}",
    );
    assert!(has_literal_write(&program, 424_242));
}

#[test]
fn removes_blocks_unreachable_after_constant_branch_folding() {
    let source = "\
namespace branch;
use std.exe;
fn main() {
    if 1 == 2 {
        tellraw(@a, \"dead\");
    } else {
        tellraw(@a, \"live\");
    };
}";
    let before = lower(source);
    assert_eq!(before.functions[0].blocks.len(), 4);
    let program = optimized(source);
    assert!(!has_tellraw(&program, "dead"));
    assert!(has_tellraw(&program, "live"));
    assert_eq!(program.functions[0].blocks.len(), 1);
}

#[test]
fn inlines_a_pure_function_with_control_flow_used_in_a_condition() {
    let source = "\
namespace pureinline;
use std.exe;
fn choose(value: Int) -> Int {
    let result = 0;
    if value > 0 {
        result = 1;
    };
    return result;
}
fn main() {
    if choose(1) > 0 {
        tellraw(@a, \"chosen\");
    };
}";
    let before = lower(source);
    assert!(expression_call_exists(&before, "choose"));
    let program = optimized(source);
    assert_eq!(function_names(&program), vec!["main"]);
    assert!(!expression_call_exists(&program, "choose"));
    assert!(has_tellraw(&program, "chosen"));
    assert!(program.functions[0].blocks.len() > 2);
}

#[test]
fn inlines_single_use_functions_inside_a_coroutine_main() {
    let source = "\
namespace coro;
use std.exe;
use std.time;
fn after() { tellraw(@a, \"after\"); }
async fn main() {
    let value = 1;
    await wait(2);
    after();
}";
    let program = optimized(source);
    assert_eq!(function_names(&program), vec!["main"]);
    assert!(!expression_call_exists(&program, "after"));
    assert_eq!(statement_call_count(&program, "after"), 0);
    assert!(has_tellraw(&program, "after"));
    assert!(program.functions[0].is_coroutine());
}

#[test]
fn async_and_task_functions_are_not_inlined() {
    let source = "\
namespace barrier;
use std.time;
async fn hold() -> Int {
    await wait(1);
    return 1;
}
async fn start() -> Int {
    let t = spawn hold();
    return 2;
}
fn accept(t: Task<Int>) -> Int {
    return 3;
}
async fn main() {
    let a = await start();
    let t = spawn hold();
    accept(t);
    let c = await hold();
}";
    let program = optimized(source);
    let names = function_names(&program);
    assert!(names.contains(&"hold"), "{names:?}");
    assert!(names.contains(&"start"), "{names:?}");
    assert!(names.contains(&"accept"), "{names:?}");
    let main = program.main_function();
    assert!(main.is_async);
    assert!(
        program
            .functions
            .iter()
            .any(|function| function.name == "hold" && function.is_async)
    );
}

#[test]
fn threads_jump_only_blocks_and_simplifies_expressions() {
    let source = "\
namespace aggressive;
use std.exe;
fn main() {
    let x = 1;
    let y = x + 0;
    let z = -(-y);
    let unused = y * 1;
    if z > 5 {
        if z == 6 {
            tellraw(@a, \"six\");
        };
    } else {
        tellraw(@a, \"other\");
    };
}";
    let before = lower(source);
    let program = optimized(source);
    let main = &program.functions[0];
    assert!(
        main.blocks.len() < before.functions[0].blocks.len(),
        "jump threading should remove jump-only blocks"
    );
    for function in &program.functions {
        for block in &function.blocks {
            assert!(
                !(block.operations.is_empty()
                    && matches!(block.terminator, Terminator::Jump { .. })),
                "jump-only blocks must be threaded away"
            );
            for operation in &block.operations {
                match operation {
                    Operation::Let { value, .. } | Operation::Assign { value, .. } => {
                        assert!(
                            !contains_binary_or_neg(value),
                            "identities should simplify expressions"
                        );
                    }
                    _ => {}
                }
            }
            match &block.terminator {
                Terminator::Branch { condition, .. } | Terminator::LoopBranch { condition, .. } => {
                    if let AnalyzedCondition::Compare { left, right, .. } = condition {
                        assert!(!contains_binary_or_neg(left));
                        assert!(!contains_binary_or_neg(right));
                    }
                }
                _ => {}
            }
        }
    }
}

fn contains_binary_or_neg(expression: &AnalyzedIntExpr) -> bool {
    match expression {
        AnalyzedIntExpr::Neg(_) | AnalyzedIntExpr::Binary { .. } => true,
        AnalyzedIntExpr::Call { arguments, .. } => {
            arguments.iter().any(value_contains_binary_or_neg)
        }
        _ => false,
    }
}

fn value_contains_binary_or_neg(value: &AnalyzedValueExpr) -> bool {
    match value {
        AnalyzedValueExpr::Scalar(expression) => contains_binary_or_neg(expression),
        AnalyzedValueExpr::Struct(_) | AnalyzedValueExpr::Array(_) => false,
    }
}

#[test]
fn preserves_function_boundaries_when_raw_code_calls_functions() {
    let program = optimized(
        "\
namespace guard;
use std.exe;
fn helper() { tellraw(@a, \"helper\"); }
fn unused() { tellraw(@a, \"unused\"); }
fn main() {
    helper();
    mc_function(\"guard:__bs/internal/helper\");
}",
    );
    assert!(function_names(&program).contains(&"helper"));
    assert!(function_names(&program).contains(&"unused"));
    assert_eq!(statement_call_count(&program, "helper"), 1);
}

#[test]
fn optimization_keeps_recursive_and_mutually_recursive_functions() {
    let direct = optimized(
        "namespace rec; use std.exe; fn count(n: Int) -> Int { if n <= 0 { return 0; }; return 1 + count(n - 1); } fn main() { let x = count(3); set_global_score(\"out\", x); }",
    );
    assert!(
        function_names(&direct).contains(&"count"),
        "{:?}",
        function_names(&direct)
    );
    assert!(expression_call_exists(&direct, "count"));
    let mutual = optimized(
        "namespace rec; use std.exe; fn even(n: Int) -> Int { if n <= 0 { return 1; }; return odd(n - 1); } fn odd(n: Int) -> Int { if n <= 0 { return 0; }; return even(n - 1); } fn main() { let x = even(3); set_global_score(\"out\", x); }",
    );
    let names = function_names(&mutual);
    assert!(names.contains(&"even"), "{names:?}");
    assert!(names.contains(&"odd"), "{names:?}");
    assert!(expression_call_exists(&mutual, "even"));
    assert!(expression_call_exists(&mutual, "odd"));
}

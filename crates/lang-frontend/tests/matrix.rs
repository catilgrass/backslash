//! Compile-time `execute` matrix tests.

use lang_frontend::{
    AnalyzedExecuteBranch, AnalyzedProgram, AnalyzedStmt, ProfileId, SourceAnalysis,
    analyze_source, analyze_source_with_target_and_limits, codes,
};

fn analyze(source: &str) -> AnalyzedProgram {
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result
        .analyzed
        .unwrap_or_else(|| unreachable!("missing analyzed program"))
}

fn analyze_with_limit(source: &str, limit: u32) -> SourceAnalysis {
    analyze_source_with_target_and_limits(source, ProfileId::V1_20_1, "1.20.1", limit)
}

fn branches(statement: &AnalyzedStmt) -> Vec<AnalyzedExecuteBranch> {
    let AnalyzedStmt::ExecuteMatrix { branches, .. } = statement else {
        unreachable!("expected an execute matrix, got {statement:?}");
    };
    branches.clone()
}

fn block_branch(
    selector: Option<&str>,
    position: Option<[i32; 3]>,
    dimension: Option<&str>,
    at_anchor: Option<u32>,
    at_selector: Option<&str>,
) -> AnalyzedExecuteBranch {
    AnalyzedExecuteBranch::Block {
        selector: selector.map(str::to_owned),
        position,
        dimension: dimension.map(str::to_owned),
        at_anchor,
        at_selector: at_selector.map(str::to_owned),
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn selector_position_and_dimension_lists_sort_deduplicate_and_expand() {
    let analyzed = analyze(
        r#"namespace matrix;
const NETHER = "minecraft:the_nether";
fn main() {
    execute as [@e, @a, @a] positioned [2, 0, 2] [5, 5] 7 in [NETHER, "minecraft:overworld"] {
        raw { say hi; };
    };
}
"#,
    );
    let main = analyzed.main_function();
    assert_eq!(main.statements.len(), 1);
    let actual = branches(&main.statements[0]);
    let mut expected = Vec::new();
    for selector in ["@a", "@e"] {
        for x in [0, 2] {
            for dimension in ["minecraft:overworld", "minecraft:the_nether"] {
                expected.push(block_branch(
                    Some(selector),
                    Some([x, 5, 7]),
                    Some(dimension),
                    None,
                    None,
                ));
            }
        }
    }
    assert_eq!(actual, expected);
}

#[test]
fn at_selector_lists_and_anchor_mixing_expand_in_order() {
    let analyzed = analyze(
        r"namespace matrix;
use std.exe;
use std.anchor;
fn main() {
    let place = anchor.spawn(1, 2, 3);
    execute as [@e, @a] at place { raw { say here; }; };
    execute at [@e, @a, @a] { raw { say there; }; };
}
",
    );
    let main = analyzed.main_function();
    assert_eq!(
        branches(&main.statements[1]),
        vec![
            block_branch(Some("@a"), None, None, Some(0), None),
            block_branch(Some("@e"), None, None, Some(0), None),
        ]
    );
    assert_eq!(
        branches(&main.statements[2]),
        vec![
            block_branch(None, None, None, None, Some("@a")),
            block_branch(None, None, None, None, Some("@e")),
        ]
    );
}

#[test]
fn text_lists_resolve_constants_and_concat_before_deduplicating() {
    let analyzed = analyze(
        r#"namespace matrix;
use std.exe;
const PREFIX = "minecraft:over";
const SUFFIX = "world";
const ALL = @a;
fn main() {
    execute in [PREFIX + SUFFIX, "minecraft:overworld", "minecraft:the_nether"] {
        raw { say dim; };
    };
    execute as [select(@a, p => p.gamemode != "spectator"), ALL, @a] {
        raw { say sel; };
    };
}
"#,
    );
    let main = analyzed.main_function();
    assert_eq!(
        branches(&main.statements[0]),
        vec![
            block_branch(None, None, Some("minecraft:overworld"), None, None,),
            block_branch(None, None, Some("minecraft:the_nether"), None, None),
        ]
    );
    assert_eq!(
        branches(&main.statements[1]),
        vec![
            block_branch(Some("@a"), None, None, None, None,),
            block_branch(Some("@a[gamemode=!spectator]"), None, None, None, None,),
        ]
    );
}

#[test]
fn block_search_lists_sort_blocks_and_radii_and_expand_cartesian_product() {
    let analyzed = analyze(
        r#"namespace matrix;
fn main() {
    execute at nearest_block(["minecraft:stone", "minecraft:dirt", "minecraft:stone"], [2, 1, 2]) {
    };
    execute at each_block(["minecraft:stone", "minecraft:dirt"], 2) {
    };
    execute at target_block(["minecraft:stone", "minecraft:dirt", "minecraft:stone"]) {
    };
}
"#,
    );
    let main = analyzed.main_function();
    assert_eq!(
        branches(&main.statements[0]),
        vec![
            AnalyzedExecuteBranch::AtNearestBlock {
                block: "minecraft:dirt".to_owned(),
                radius: 1,
            },
            AnalyzedExecuteBranch::AtNearestBlock {
                block: "minecraft:dirt".to_owned(),
                radius: 2,
            },
            AnalyzedExecuteBranch::AtNearestBlock {
                block: "minecraft:stone".to_owned(),
                radius: 1,
            },
            AnalyzedExecuteBranch::AtNearestBlock {
                block: "minecraft:stone".to_owned(),
                radius: 2,
            },
        ]
    );
    assert_eq!(
        branches(&main.statements[1]),
        vec![
            AnalyzedExecuteBranch::AtEachBlock {
                block: "minecraft:dirt".to_owned(),
                radius: 2,
            },
            AnalyzedExecuteBranch::AtEachBlock {
                block: "minecraft:stone".to_owned(),
                radius: 2,
            },
        ]
    );
    assert_eq!(
        branches(&main.statements[2]),
        vec![
            AnalyzedExecuteBranch::AtTargetBlock {
                block: "minecraft:dirt".to_owned(),
            },
            AnalyzedExecuteBranch::AtTargetBlock {
                block: "minecraft:stone".to_owned(),
            },
        ]
    );
}

#[test]
fn const_int_arrays_sort_on_consumption_without_changing_index_order() {
    let analyzed = analyze(
        r"namespace matrix;
const COORDS: Array<Int> = [10, -1, 10, 2];
fn main() {
    execute positioned COORDS 0 0 { };
    const FIRST = COORDS[0];
    execute positioned FIRST 1 1 { };
}
",
    );
    let main = analyzed.main_function();
    assert_eq!(
        branches(&main.statements[0]),
        vec![
            block_branch(None, Some([-1, 0, 0]), None, None, None),
            block_branch(None, Some([2, 0, 0]), None, None, None),
            block_branch(None, Some([10, 0, 0]), None, None, None),
        ]
    );
    let AnalyzedStmt::Execute { position, .. } = &main.statements[1] else {
        unreachable!("expected a scalar execute block");
    };
    assert_eq!(*position, Some([10, 1, 1]));
}

#[test]
fn empty_lists_expand_to_zero_branches_within_any_positive_limit() {
    let result = analyze_with_limit(
        r"namespace matrix;
fn main() {
    execute as [] { raw { say a; }; };
    execute positioned [] 0 0 { };
    execute in [] { };
    execute at nearest_block([], 2) { };
}
",
        1,
    );
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let analyzed = result
        .analyzed
        .unwrap_or_else(|| unreachable!("missing analyzed program"));
    let main = analyzed.main_function();
    for statement in &main.statements {
        assert!(
            matches!(statement, AnalyzedStmt::ExecuteMatrix { branches, .. } if branches.is_empty()),
            "{statement:?}"
        );
    }
}

#[test]
fn matrix_limit_is_checked_after_deduplication_and_reports_bsl3102() {
    let deduplicated = "namespace matrix; fn main() { execute as [@a, @a, @e] { }; }";
    let result = analyze_with_limit(deduplicated, 2);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);

    let source = "namespace matrix; fn main() { execute as [@e, @a] positioned [0, 1] 0 0 { }; }";
    let result = analyze_with_limit(source, 4);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let result = analyze_with_limit(source, 3);
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == codes::INVALID_ARGUMENT)
        .unwrap_or_else(|| unreachable!("missing expansion limit diagnostic"));
    assert_eq!(diagnostic.phase, "const");
    assert!(
        diagnostic.message.contains("max_matrix_expansion=3"),
        "{}",
        diagnostic.message
    );
    assert!(result.analyzed.is_none());
}

#[test]
fn large_products_report_the_limit_without_expanding() {
    let values: Vec<String> = (0..65).map(|value| value.to_string()).collect();
    let list = values.join(", ");
    let source =
        format!("namespace matrix; fn main() {{ execute positioned [{list}] [{list}] 0 {{ }}; }}");
    let result = analyze_with_limit(&source, 4096);
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == codes::INVALID_ARGUMENT)
        .unwrap_or_else(|| unreachable!("missing expansion limit diagnostic"));
    assert!(
        diagnostic.message.contains("max_matrix_expansion=4096"),
        "{}",
        diagnostic.message
    );
}

#[test]
fn runtime_arrays_and_locals_are_rejected_as_matrix_operands() {
    let cases = [
        (
            "namespace matrix; fn main() { let values = [1, 2]; execute positioned values 0 0 { }; }",
            "runtime array `values` cannot be used as an execute matrix",
        ),
        (
            "namespace matrix; fn main() { let value = 1; execute positioned value 0 0 { }; }",
            "runtime local `value` is not a compile-time `positioned` value",
        ),
        (
            "namespace matrix; const FLAGS: Array<Bool> = [true, false]; fn main() { execute positioned FLAGS 0 0 { }; }",
            "expected a compile-time `Int` or `Array<Int>` for `positioned`, found `Array<Bool>`",
        ),
        (
            "namespace matrix; fn main() { let value = 1; execute in [\"minecraft:overworld\" + value] { }; }",
            "runtime local `value`",
        ),
        (
            "namespace matrix; fn main() { let value = 1; execute positioned [value, 2] 0 0 { }; }",
            "runtime local `value` is not a compile-time `positioned` value",
        ),
        (
            "namespace matrix; fn main() { let value = 1; execute positioned [value + 1, 2] 0 0 { }; }",
            "runtime local `value` is not a compile-time `positioned` value",
        ),
        (
            "namespace matrix; fn main() { let value = true; execute positioned [value] 0 0 { }; }",
            "runtime local `value` is not a compile-time `positioned` value",
        ),
        (
            "namespace matrix; fn main() { let values = [1, 2]; execute positioned [values, 0] 0 0 { }; }",
            "runtime array `values` cannot be used as an execute matrix",
        ),
        (
            "namespace matrix; fn main() { let value = 1; execute as [@a, value] { }; }",
            "runtime local `value` is not a compile-time selector value",
        ),
        (
            "namespace matrix; fn main() { let value = 1; execute at nearest_block(\"minecraft:stone\", [value]) { }; }",
            "runtime local `value` is not a compile-time `nearest_block` radius value",
        ),
    ];
    for (source, expected) in cases {
        let result = analyze_source(source);
        assert!(
            result.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == codes::INVALID_ARGUMENT && diagnostic.message.contains(expected)
            }),
            "{source}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn invalid_list_entries_report_argument_errors() {
    let cases = [
        (
            "namespace matrix; fn main() { execute in [\"NotA:Location\"] { }; }",
            "dimension id must be a lowercase `namespace:path` resource location",
        ),
        (
            "namespace matrix; fn main() { execute at target_block([\"minecraft:no_such_block\"]) { }; }",
            "invalid block id or block tag `minecraft:no_such_block`",
        ),
        (
            "namespace matrix; fn main() { execute at each_block(\"minecraft:stone\", [0, 1]) { }; }",
            "each_block radius must be an integer from 1 through 16",
        ),
    ];
    for (source, expected) in cases {
        let result = analyze_source(source);
        assert!(
            result.diagnostics.iter().any(|diagnostic| {
                diagnostic.code == codes::INVALID_ARGUMENT && diagnostic.message.contains(expected)
            }),
            "{source}: {:?}",
            result.diagnostics
        );
    }
}

#[test]
fn matrix_operands_follow_target_conditional_compilation() {
    let source = r"namespace matrix;
fn main() {
    execute positioned [
        1,
        #if BACKEND_1_20_1
        2,
        #else
        3,
        #endif
    ] 0 0 { };
}
";
    let legacy = analyze_source_with_target_and_limits(source, ProfileId::V1_20_1, "1.20.1", 4096);
    assert!(legacy.diagnostics.is_empty(), "{:?}", legacy.diagnostics);
    let legacy = legacy.analyzed.unwrap_or_else(|| unreachable!());
    assert_eq!(
        branches(&legacy.main_function().statements[0]),
        vec![
            block_branch(None, Some([1, 0, 0]), None, None, None),
            block_branch(None, Some([2, 0, 0]), None, None, None),
        ]
    );
    let preview = analyze_source_with_target_and_limits(source, ProfileId::V1_20_3, "1.20.4", 4096);
    assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
    let preview = preview.analyzed.unwrap_or_else(|| unreachable!());
    assert_eq!(
        branches(&preview.main_function().statements[0]),
        vec![
            block_branch(None, Some([1, 0, 0]), None, None, None),
            block_branch(None, Some([3, 0, 0]), None, None, None),
        ]
    );
}

#[test]
fn matrix_lists_keep_existing_execute_clause_conflicts() {
    for source in [
        "namespace matrix; fn main() { execute as [@a] at nearest_block(\"minecraft:stone\", 2) { }; }",
        "namespace matrix; fn main() { execute at [@a] positioned [1, 2, 3] { }; }",
        "namespace matrix; fn main() { execute as [@a] as [@b] { }; }",
        "namespace matrix; fn main() { execute positioned [1, 2, 3] { }; }",
    ] {
        let result = analyze_source(source);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == codes::INVALID_ARGUMENT
                    || diagnostic.code == codes::SYNTAX),
            "{source}: {:?}",
            result.diagnostics
        );
    }
}

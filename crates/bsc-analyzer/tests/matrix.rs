//! Analyzer, IR, backend, and document-query coverage for execute matrices.

use bsc_analyzer::{
    CompileOptions, Pack, ProfileId, SourceFile, analyze_document,
    compile_files_to_ir_with_options, compile_files_with_options, compile_ir_files_with_options,
    compile_source_modules,
};

const ORDER_SOURCE: &str = r#"namespace mat;
use std.exe;
fn main() {
    execute as [@e, @a] positioned [2, 0] 0 0 in ["minecraft:the_nether", "minecraft:overworld", "minecraft:overworld"] {
        tellraw(@s, "hit");
    };
}
"#;

const CROSS_TARGET_SOURCE: &str = r#"namespace matpack;
use std.exe;
fn pick(value: Int) -> Int {
    return value;
}
fn pick(value: Bool) -> Int {
    if value {
        return 1;
    };
    return 0;
}
fn main() {
    execute as [@e, @a] positioned [2, 0] [1, 1] 0 in ["minecraft:overworld", "minecraft:the_nether"] {
        let chosen = pick(4);
        let flag = pick(true);
        set_global_score("matrix_total", chosen + flag);
    };
    execute at nearest_block(["minecraft:stone", "minecraft:dirt"], [2, 1]) {
        set_global_score("matrix_near", 1);
    };
    execute at each_block(["minecraft:stone"], 1) {
        set_global_score("matrix_each", 1);
    };
    execute at target_block(["minecraft:stone"]) {
        set_global_score("matrix_target", 1);
    };
}
"#;

const LIMIT_SOURCE: &str = "namespace matrix; fn main() { execute as [@e, @a] positioned [0, 1] 0 0 { raw { say hi; }; }; }";

fn source_file(source: &str) -> SourceFile {
    SourceFile {
        path: "main.bsl".to_owned(),
        source: source.to_owned(),
    }
}

fn named_file(path: &str, source: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: source.to_owned(),
    }
}

fn artifact<'a>(pack: &'a Pack, path: &str) -> Option<&'a str> {
    pack.files
        .iter()
        .find(|artifact| artifact.path == path)
        .map(|artifact| artifact.contents.as_str())
}

#[test]
fn matrix_commands_expand_in_deterministic_order() {
    let output =
        compile_files_with_options(&[source_file(ORDER_SOURCE)], CompileOptions::default());
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let main = artifact(&pack, "data/mat/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    let expected = "\
execute in minecraft:overworld as @a positioned 0 0 0 run function mat:__bs/internal/__bs_block_0
execute in minecraft:the_nether as @a positioned 0 0 0 run function mat:__bs/internal/__bs_block_0
execute in minecraft:overworld as @a positioned 2 0 0 run function mat:__bs/internal/__bs_block_0
execute in minecraft:the_nether as @a positioned 2 0 0 run function mat:__bs/internal/__bs_block_0
execute in minecraft:overworld as @e positioned 0 0 0 run function mat:__bs/internal/__bs_block_0
execute in minecraft:the_nether as @e positioned 0 0 0 run function mat:__bs/internal/__bs_block_0
execute in minecraft:overworld as @e positioned 2 0 0 run function mat:__bs/internal/__bs_block_0
execute in minecraft:the_nether as @e positioned 2 0 0 run function mat:__bs/internal/__bs_block_0
";
    assert_eq!(main, expected);
    let block = artifact(
        &pack,
        "data/mat/functions/__bs/internal/__bs_block_0.mcfunction",
    )
    .unwrap_or_else(|| unreachable!("missing block function"));
    assert!(block.contains("\"hit\""), "{block}");
}

#[test]
fn matrix_branches_are_independently_guarded() {
    let source = r"namespace guard;
fn ping() {}
fn main() {
    execute as [@e, @a] {
        ping();
    };
}
";
    let output = compile_files_with_options(&[source_file(source)], CompileOptions::default());
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let main = artifact(&pack, "data/guard/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    let lines: Vec<&str> = main.lines().collect();
    let branch_positions: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains("run function guard:__bs/internal/__bs_block_0"))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(branch_positions.len(), 2, "{main}");
    assert!(
        branch_positions
            .iter()
            .all(|index| lines.get(index + 2).is_some_and(|line| line
                .contains("execute if score #__bs_failed bs.__runtime matches 1 run return 0"))),
        "{main}"
    );
}

#[test]
fn empty_matrix_emits_no_execute_command() {
    let source = "namespace empty; fn main() { execute as [] { raw { say never; }; }; }";
    let output = compile_files_with_options(
        &[source_file(source)],
        CompileOptions {
            max_matrix_expansion: Some(1),
            ..CompileOptions::default()
        },
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
    if let Some(main) = artifact(&pack, "data/empty/functions/main.mcfunction") {
        assert!(!main.contains("__bs_block_0"), "{main}");
        assert!(!main.contains("say never"), "{main}");
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn matrices_compile_across_all_selectable_targets_without_macros() {
    for (profile, version) in [
        (ProfileId::V1_20_1, "1.20.1"),
        (ProfileId::V1_20_2, "1.20.2"),
        (ProfileId::V1_20_3, "1.20.3"),
        (ProfileId::V1_20_3, "1.20.4"),
        (ProfileId::V1_20_5, "1.20.5"),
        (ProfileId::V1_20_5, "1.20.6"),
        (ProfileId::V1_21, "1.21"),
        (ProfileId::V1_21, "1.21.1"),
    ] {
        for optimize in [false, true] {
            let output = compile_files_with_options(
                &[source_file(CROSS_TARGET_SOURCE)],
                CompileOptions {
                    profile,
                    target_version: Some(version),
                    optimize,
                    ..CompileOptions::default()
                },
            );
            assert!(
                output.diagnostics.is_empty(),
                "{version} optimize={optimize}: {:?}",
                output.diagnostics
            );
            let pack = output
                .pack
                .unwrap_or_else(|| unreachable!("missing pack for {version}"));
            assert_eq!(pack.profile, profile);
            assert!(
                pack.files
                    .iter()
                    .all(|file| file.contents.lines().all(|line| !line.starts_with('$'))),
                "{version}: generated a function macro line"
            );
            let main = pack
                .files
                .iter()
                .find(|file| {
                    file.path.starts_with("data/matpack/")
                        && file.path.ends_with("/main.mcfunction")
                })
                .map_or_else(
                    || unreachable!("missing main for {version}"),
                    |file| file.contents.as_str(),
                );
            assert!(main.contains("as @a"), "{version}: {main}");
            assert!(main.contains("as @e"), "{version}: {main}");
        }
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn matrix_limit_applies_to_source_and_recorded_ir() {
    let files = [source_file(LIMIT_SOURCE)];
    let accepted = compile_files_with_options(
        &files,
        CompileOptions {
            max_matrix_expansion: Some(4),
            ..CompileOptions::default()
        },
    );
    assert!(
        accepted.diagnostics.is_empty(),
        "{:?}",
        accepted.diagnostics
    );
    let pack = accepted
        .pack
        .unwrap_or_else(|| unreachable!("missing pack"));
    assert_eq!(pack.limits.max_matrix_expansion, 4);

    let rejected = compile_files_with_options(
        &files,
        CompileOptions {
            max_matrix_expansion: Some(3),
            ..CompileOptions::default()
        },
    );
    assert!(rejected.pack.is_none());
    let diagnostic = rejected
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.diagnostic.code == "BSL3102")
        .unwrap_or_else(|| unreachable!("missing limit diagnostic"));
    assert_eq!(diagnostic.diagnostic.phase, "const");
    assert!(
        diagnostic
            .diagnostic
            .message
            .contains("max_matrix_expansion=3"),
        "{}",
        diagnostic.diagnostic.message
    );

    let ir = compile_files_to_ir_with_options(
        &files,
        CompileOptions {
            max_matrix_expansion: Some(4),
            ..CompileOptions::default()
        },
    );
    assert!(ir.diagnostics.is_empty(), "{:?}", ir.diagnostics);
    let ir = ir.ir.unwrap_or_else(|| unreachable!("missing IR"));
    assert!(
        ir.contains(
            "limits max_recursion_depth=64 max_concurrent_tasks=64 max_matrix_expansion=4\n"
        ),
        "{ir}"
    );
    assert!(ir.contains("execute_matrix "), "{ir}");
    let ir_files = [named_file("matrix.bslir", &ir)];
    let recorded = compile_ir_files_with_options(&ir_files, CompileOptions::default());
    assert!(
        recorded.diagnostics.is_empty(),
        "{:?}",
        recorded.diagnostics
    );
    assert_eq!(
        recorded
            .pack
            .unwrap_or_else(|| unreachable!("missing IR pack"))
            .limits
            .max_matrix_expansion,
        4
    );
    let overridden = compile_ir_files_with_options(
        &ir_files,
        CompileOptions {
            max_matrix_expansion: Some(3),
            ..CompileOptions::default()
        },
    );
    assert!(overridden.pack.is_none());
    let diagnostic = overridden
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.diagnostic.code == "BSL3102")
        .unwrap_or_else(|| unreachable!("missing IR limit diagnostic"));
    assert_eq!(diagnostic.diagnostic.phase, "ir");
    assert!(
        diagnostic
            .diagnostic
            .message
            .contains("max_matrix_expansion=3"),
        "{}",
        diagnostic.diagnostic.message
    );
    let raised = compile_ir_files_with_options(
        &ir_files,
        CompileOptions {
            max_matrix_expansion: Some(8),
            ..CompileOptions::default()
        },
    );
    assert!(raised.diagnostics.is_empty(), "{:?}", raised.diagnostics);
    assert_eq!(
        raised
            .pack
            .unwrap_or_else(|| unreachable!("missing raised pack"))
            .limits
            .max_matrix_expansion,
        8
    );
}

#[test]
fn matrices_work_with_module_exports_and_overloads() {
    let root = named_file(
        "main.bsl",
        r#"namespace modmatrix;
use std.exe;
use modmatrix.util;
fn main() {
    execute as [@e, @a] {
        let chosen = pick(4);
        let flag = pick(true);
        set_global_score("module_matrix", chosen + flag);
    };
}
"#,
    );
    let util = named_file(
        "util.bsl",
        r"namespace modmatrix;
export pick;
fn pick(value: Int) -> Int {
    return value + 1;
}
fn pick(value: Bool) -> Int {
    if value {
        return 1;
    };
    return 0;
}
",
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let main = artifact(&pack, "data/modmatrix/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    assert!(main.contains("as @a"), "{main}");
    assert!(main.contains("as @e"), "{main}");
}

#[test]
fn document_queries_resolve_matrix_operands() {
    let source = r#"namespace docmatrix;
use std.exe;
const DIM = "minecraft:overworld";
const CAP = 2;
fn main() {
    execute as [select(@a, p => p.scores.cap >= CAP), @a] in [DIM, "minecraft:the_nether"] {
        tellraw(@s, "x");
    };
}
"#;
    let analysis = analyze_document(source);
    let cap_offset = source.find(">= CAP").unwrap() + 3;
    let cap = analysis
        .target_at(cap_offset)
        .unwrap_or_else(|| unreachable!("missing CAP target"));
    assert_eq!(cap.name, "CAP");
    let dim_offset = source.find("[DIM").unwrap() + 1;
    let dim = analysis
        .target_at(dim_offset)
        .unwrap_or_else(|| unreachable!("missing DIM target"));
    assert_eq!(dim.name, "DIM");
}

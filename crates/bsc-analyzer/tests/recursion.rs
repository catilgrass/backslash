//! Runtime recursion, failure helpers, and recursion-limit tests.

use bsc_analyzer::{
    CompileOptions, Pack, ProfileId, SourceFile, compile_files_to_ir_with_options,
    compile_files_with_options, compile_ir_files_with_options,
};
use ir::Limits;

fn source_file(source: &str) -> SourceFile {
    SourceFile {
        path: "<memory>".to_owned(),
        source: source.to_owned(),
    }
}

fn artifact<'a>(pack: &'a Pack, path: &str) -> Option<&'a str> {
    pack.files
        .iter()
        .find(|artifact| artifact.path == path)
        .map(|artifact| artifact.contents.as_str())
}

const RECURSIVE_SOURCE: &str = r#"
namespace rec;
use std.exe;

enum RecColor { Red, Green = 3 }

struct RecNode { value: Int }

impl RecNode {
    fn sum_down(self, n: Int) -> Int {
        if n <= 0 { return self.value; };
        return self.value + self.sum_down(n - 1);
    }
    fn triangular(n: Int) -> Int {
        if n <= 0 { return 0; };
        return n + RecNode::triangular(n - 1);
    }
}

trait RecFact {
    fn fact(self, n: Int) -> Int;
}

impl RecFact for Int {
    fn fact(self, n: Int) -> Int {
        if n <= 1 { return self; };
        return n * self.fact(n - 1);
    }
}

fn fact(n: Int) -> Int {
    if n <= 1 { return 1; };
    return n * fact(n - 1);
}

fn is_even(n: Int) -> Bool {
    if n == 0 { return true; };
    return is_odd(n - 1);
}

fn is_odd(n: Int) -> Bool {
    if n == 0 { return false; };
    return is_even(n - 1);
}

fn generic_count<T>(n: Int, value: T) -> Int {
    if n <= 0 { return 0; };
    return 1 + generic_count::<T>(n - 1, value);
}

fn main() {
    let f = fact(5);
    let even = is_even(10);
    let node = RecNode { value: 2 };
    let sum = node.sum_down(4);
    let tri = RecNode::triangular(5);
    let tf = 5.fact(4);
    let gen = generic_count::<Bool>(3, true);
    let color = 0 as RecColor;
    let total = f + sum + tri + tf + gen + (color as Int);
    set_global_score("rec_total", total);
    if even {
        set_global_score("rec_even", 1);
    };
}
"#;

#[test]
fn recursive_runtime_functions_compile_across_all_targets() {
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
        let output = compile_files_with_options(
            &[source_file(RECURSIVE_SOURCE)],
            CompileOptions {
                profile,
                target_version: Some(version),
                ..CompileOptions::default()
            },
        );
        assert!(
            output.diagnostics.is_empty(),
            "{version}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
        assert_eq!(pack.limits, Limits::default());
        let all = pack
            .files
            .iter()
            .map(|artifact| artifact.contents.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            all.contains("function rec:__bs/fail/recursion_limit"),
            "{version}"
        );
        assert!(
            all.contains("[bsc] runtime failure: recursion-limit (max_recursion_depth=64)"),
            "{version}"
        );
        assert!(
            all.contains("data modify storage bs:__frames frames.f"),
            "{version}"
        );
    }
}

#[test]
fn optimized_recursive_functions_keep_valid_frames() {
    let output = compile_files_with_options(
        &[source_file(RECURSIVE_SOURCE)],
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let all = pack
        .files
        .iter()
        .map(|artifact| artifact.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all.contains("function rec:__bs/internal/fact"), "{all}");
    assert!(all.contains("function rec:__bs/internal/is_even"), "{all}");
    assert!(all.contains("function rec:__bs/internal/is_odd"), "{all}");
    assert!(all.contains("bs:__frames"), "{all}");
}

#[test]
fn recursion_limit_flows_through_ir_and_pack_metadata() {
    let files = [source_file(RECURSIVE_SOURCE)];
    let default_pack = compile_files_with_options(&files, CompileOptions::default())
        .pack
        .unwrap_or_else(|| unreachable!("missing pack"));
    assert_eq!(default_pack.limits.max_recursion_depth, 64);

    let ir = compile_files_to_ir_with_options(
        &files,
        CompileOptions {
            max_recursion_depth: Some(12),
            ..CompileOptions::default()
        },
    )
    .ir
    .unwrap_or_else(|| unreachable!("missing IR"));
    assert!(
        ir.contains(
            "limits max_recursion_depth=12 max_concurrent_tasks=64 max_matrix_expansion=4096"
        ),
        "{ir}"
    );
    assert!(ir.lines().any(|line| line.contains("(call")));

    let recorded = compile_ir_files_with_options(
        &[SourceFile {
            path: "bundle.bslir".to_owned(),
            source: ir.clone(),
        }],
        CompileOptions::default(),
    );
    assert!(
        recorded.diagnostics.is_empty(),
        "{:?}",
        recorded.diagnostics
    );
    let recorded_pack = recorded
        .pack
        .unwrap_or_else(|| unreachable!("missing IR pack"));
    assert_eq!(recorded_pack.limits.max_recursion_depth, 12);
    let fail = artifact(
        &recorded_pack,
        "data/rec/functions/__bs/fail/recursion_limit.mcfunction",
    )
    .unwrap_or_else(|| unreachable!("missing recursion helper"));
    assert!(fail.contains("max_recursion_depth=12"), "{fail}");
    let main = artifact(&recorded_pack, "data/rec/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    assert!(main.contains("matches 12.."), "{main}");

    let overridden = compile_ir_files_with_options(
        &[SourceFile {
            path: "bundle.bslir".to_owned(),
            source: ir,
        }],
        CompileOptions {
            max_recursion_depth: Some(5),
            ..CompileOptions::default()
        },
    );
    assert!(
        overridden.diagnostics.is_empty(),
        "{:?}",
        overridden.diagnostics
    );
    let overridden_pack = overridden
        .pack
        .unwrap_or_else(|| unreachable!("missing override pack"));
    assert_eq!(overridden_pack.limits.max_recursion_depth, 5);
    let fail = artifact(
        &overridden_pack,
        "data/rec/functions/__bs/fail/recursion_limit.mcfunction",
    )
    .unwrap_or_else(|| unreachable!("missing recursion helper"));
    assert!(fail.contains("max_recursion_depth=5"), "{fail}");
    let main = artifact(&overridden_pack, "data/rec/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    assert!(main.contains("matches 5.."), "{main}");
}

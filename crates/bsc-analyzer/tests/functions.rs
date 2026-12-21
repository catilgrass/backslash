//! End-to-end analyzer, IR, and backend coverage for unified functions and
//! aggregate parameters and returns.

use bsc_analyzer::{
    CompileOptions, ProfileId, SourceFile, compile_files_to_ir_with_options,
    compile_files_with_options, compile_ir_files_with_options, compile_source_modules_with_options,
};

fn file(path: &str, source: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: source.to_owned(),
    }
}

const SOURCE: &str = "\
namespace fns;
use std.exe;
struct Point {
    x: Int,
    y: Int,
}
fn add(p: Point, dx: Int) -> Point {
    return Point { x: p.x + dx, y: p.y };
}
fn sum(values: Array<Int>) -> Int {
    let total = 0;
    let i = 0;
    while i < values.len() {
        total = total + values[i];
        i = i + 1;
    };
    return total;
}
fn append_sum(values: Array<Int>) -> Array<Int> {
    return values.push(sum(values));
}
fn early(flag: Bool) -> Int {
    if flag {
        return 1;
    } else {
        return 2;
    };
}
fn bump() -> Int {
    tellraw(@a, \"bump\");
    return 3;
}
fn main() {
    let p = add(Point { x: 1, y: 2 }, 3);
    let initial: Array<Int> = [1, 2];
    let values = append_sum(initial);
    let total = sum(values) + p.x + early(true) + bump();
}
";

#[test]
fn aggregate_parameters_and_returns_compile_across_selectable_targets() {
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
            &[file("main.bsl", SOURCE)],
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
        assert!(output.pack.is_some(), "{version}: missing pack");
    }
}

#[test]
fn aggregate_calls_emit_storage_slots_and_roundtrip_through_ir() {
    let files = [file("main.bsl", SOURCE)];
    let direct = compile_files_with_options(&files, CompileOptions::default());
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let pack = direct.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let main = pack
        .files
        .iter()
        .find(|artifact| artifact.path == "data/fns/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main function"));
    assert!(
        main.contents.contains("bs:__values/fns"),
        "{}",
        main.contents
    );
    assert!(main.contents.contains("results."), "{}", main.contents);

    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("missing IR"));
    assert!(ir.contains("param_types=["), "{ir}");
    assert!(ir.contains("return_type="), "{ir}");
    assert!(ir.contains("struct_call("), "{ir}");
    assert!(ir.contains("array_call("), "{ir}");
    let rebuilt = compile_ir_files_with_options(
        &[SourceFile {
            path: "main.bslir".to_owned(),
            source: ir,
        }],
        CompileOptions::default(),
    );
    assert!(rebuilt.diagnostics.is_empty(), "{:?}", rebuilt.diagnostics);
    assert_eq!(rebuilt.pack, Some(pack));

    let optimized = compile_files_with_options(
        &files,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
    assert!(
        optimized.diagnostics.is_empty(),
        "{:?}",
        optimized.diagnostics
    );
    assert!(optimized.pack.is_some());
}

#[test]
fn aggregate_functions_work_across_modules() {
    let files = [
        file(
            "main.bsl",
            "\
namespace app;
use std.exe;
use lib.util;
fn main() {
    let p = lib.util.shift(lib.util.Point { x: 1, y: 2 }, 4);
    let values = lib.util.pair(p.x);
    let total = lib.util.first(values) + p.y;
    tellraw(@a, \"done\");
}
",
        ),
        file(
            "util.bsl",
            "\
namespace lib;
export Point;
export shift;
export pair;
export first;
struct Point {
    x: Int,
    y: Int,
}
fn shift(point: Point, amount: Int) -> Point {
    return Point { x: point.x + amount, y: point.y };
}
fn pair(value: Int) -> Array<Int> {
    return [value, value + 1];
}
fn first(values: Array<Int>) -> Int {
    return values[0];
}
",
        ),
    ];
    let output =
        compile_source_modules_with_options(&files[0], &files[1..], CompileOptions::default());
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.pack.is_some());
}

#[test]
fn template_specializations_with_aggregate_values_are_inlined() {
    let source = r#"
namespace tplagg;
use std.exe;
struct Point {
    x: Int,
    y: Int,
}
fn shift(point: Point, amount: const Int) -> Point {
    return Point { x: point.x + amount, y: point.y };
}
fn main() {
    let moved = shift(Point { x: 1, y: 2 }, 5);
    tellraw(@a, "done");
}
"#;
    let files = [file("main.bsl", source)];
    let output = compile_files_to_ir_with_options(&files, CompileOptions::default());
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let ir = output.ir.unwrap_or_else(|| unreachable!("missing IR"));
    assert!(!ir.contains("__bs_tpl_"), "{ir}");
    let pack = compile_files_with_options(&files, CompileOptions::default())
        .pack
        .unwrap_or_else(|| unreachable!("missing pack"));
    assert!(
        pack.files
            .iter()
            .all(|artifact| !artifact.contents.contains("__bs_tpl_"))
    );
    let optimized = compile_files_with_options(
        &files,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
    assert!(
        optimized.diagnostics.is_empty(),
        "{:?}",
        optimized.diagnostics
    );
    assert!(optimized.pack.is_some());
}

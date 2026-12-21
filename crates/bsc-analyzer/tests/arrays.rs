//! Analyzer, IR, backend, and document-query coverage for array values.

use bsc_analyzer::{
    CompileOptions, DocumentSymbolKind, ProfileId, SourceFile, analyze_document,
    compile_files_to_ir_with_options, compile_files_with_options, compile_ir_files_with_options,
    compile_source_modules,
};

const SOURCE: &str = "\
namespace arraypack;
use std.exe;
struct Point {
    x: Int,
    y: Int,
}
struct Bag {
    points: Array<Point>,
    tags: Array<Int>,
}
fn array_value(value: Int) -> Int {
    return value + 1;
}
fn main() {
    let values = [3, 1, 4];
    let pushed = values.push(array_value(5));
    let removed = pushed.remove(1);
    let joined = removed.concat([7, 8]);
    joined[0] = 10;
    let total = joined.len() + joined[0];
    let p = Point { x: total, y: 2 };
    let q = Point { x: 3, y: 4 };
    let bag = Bag { points: [p, q], tags: [5, 6] };
    let copy = bag;
    copy.points[1] = Point { x: 30, y: 40 };
    copy.tags[0] = 55;
    let same = bag == Bag { points: [p, q], tags: [5, 6] };
    let different = copy != bag;
    if same && different && copy.points[0].x == total && copy.tags[0] == 55 {
        tellraw(@a, \"arrays\");
    };
}
";

fn source_file() -> SourceFile {
    SourceFile {
        path: "main.bsl".to_owned(),
        source: SOURCE.to_owned(),
    }
}

fn file(path: &str, source: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: source.to_owned(),
    }
}

#[test]
fn array_values_compile_across_selectable_targets() {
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
            &[source_file()],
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
fn array_values_emit_list_storage_helpers_and_roundtrip_through_ir() {
    let files = [source_file()];
    let direct = compile_files_with_options(&files, CompileOptions::default());
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let pack = direct.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let main = pack
        .files
        .iter()
        .find(|artifact| artifact.path == "data/arraypack/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main function"));
    assert!(
        main.contents
            .contains("data modify storage bs:__values/arraypack"),
        "{}",
        main.contents
    );
    assert!(
        main.contents.contains("arraypack:__bs/array/select"),
        "{}",
        main.contents
    );
    let helper_names = ["select", "write", "remove", "concat"];
    for name in helper_names {
        assert!(
            pack.files.iter().any(|artifact| {
                artifact.path == format!("data/arraypack/functions/__bs/array/{name}.mcfunction")
            }),
            "missing helper {name}"
        );
    }
    assert!(
        pack.files.iter().any(|artifact| {
            artifact
                .path
                .starts_with("data/arraypack/functions/__bs/array/cmp_")
        }),
        "missing comparison helper"
    );

    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("missing IR"));
    for needle in [
        "set_index slot=",
        "array_literal([",
        "array_push(",
        "array_concat(",
        "array_remove(",
        "array_read(",
        "array_len(",
        "array_element(",
        "value_compare(",
        "shape_array(",
        "shape_struct(",
    ] {
        assert!(ir.contains(needle), "missing {needle} in {ir}");
    }
    let rebuilt = compile_ir_files_with_options(
        &[SourceFile {
            path: "main.bslir".to_owned(),
            source: ir,
        }],
        CompileOptions::default(),
    );
    assert!(rebuilt.diagnostics.is_empty(), "{:?}", rebuilt.diagnostics);
    assert_eq!(rebuilt.pack, Some(pack.clone()));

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
    let second = compile_files_with_options(&files, CompileOptions::default());
    assert_eq!(second.pack, Some(pack));
}

#[test]
fn array_modules_use_distinct_namespaced_runtime_storage_and_helpers() {
    let root = file(
        "main.bsl",
        "\
namespace app;
use lib.util;
fn main() {
    let values = [1, 2, 3];
    let extra = values.push(compute());
    let total = extra.len() + extra[0];
    if total > 0 { };
}
",
    );
    let util = file(
        "util.bsl",
        "\
namespace lib;
export compute;
fn compute() -> Int {
    let values = [4, 5];
    let joined = values.concat([6]);
    return joined.len();
}
",
    );
    let output = compile_source_modules(&root, &[util]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let mut app_helper = false;
    let mut lib_helper = false;
    for artifact in &pack.files {
        if artifact.path == "data/app/functions/__bs/array/select.mcfunction" {
            app_helper = artifact.contents.contains("bs:__values/app");
        }
        if artifact.path == "data/lib/functions/__bs/array/select.mcfunction" {
            lib_helper = artifact.contents.contains("bs:__values/lib");
        }
    }
    assert!(app_helper, "missing app array helpers");
    assert!(lib_helper, "missing lib array helpers");
}

#[test]
fn document_queries_resolve_array_symbols_fields_methods_and_types() {
    let source = "\
namespace arrays;
struct Point {
    x: Int,
    y: Int,
}
struct Bag {
    points: Array<Point>,
    tags: Array<Int>,
}
fn main() {
    let points: Array<Point> = [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }];
    let bag = Bag { points: points, tags: [5, 6] };
    let first = points[0].x;
    let tag = bag.tags[0];
    bag.tags[0] = 7;
    let pushed = points.push(Point { x: 5, y: 6 });
}
";
    let analysis = analyze_document(source);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );

    let bag_symbol = analysis
        .symbols
        .iter()
        .find(|symbol| symbol.name == "Bag")
        .unwrap_or_else(|| unreachable!("missing Bag symbol"));
    assert_eq!(bag_symbol.kind, DocumentSymbolKind::Struct);
    assert_eq!(bag_symbol.children.len(), 2);
    assert_eq!(bag_symbol.children[0].name, "points");
    assert_eq!(
        bag_symbol.children[0].detail.as_deref(),
        Some("Array<Point>")
    );
    assert_eq!(bag_symbol.children[1].name, "tags");
    assert_eq!(bag_symbol.children[1].detail.as_deref(), Some("Array<Int>"));

    let annotation_offset = source.find("Array<Point>").unwrap() + "Array<".len();
    let annotation = analysis
        .occurrence_at(annotation_offset)
        .unwrap_or_else(|| unreachable!("missing annotation occurrence"));
    assert_eq!(annotation.name, "Point");
    let annotation_target = analysis
        .target_at(annotation_offset)
        .unwrap_or_else(|| unreachable!("missing annotation target"));
    assert_eq!(annotation_target.name, "Point");
    assert_eq!(annotation_target.kind, DocumentSymbolKind::Struct);

    let field_offset = source.find("points[0].x").unwrap() + "points[0].".len();
    let field = analysis
        .target_at(field_offset)
        .unwrap_or_else(|| unreachable!("missing field occurrence"));
    assert_eq!(field.name, "x");
    assert_eq!(field.kind, DocumentSymbolKind::Field);

    let tag_offset = source.find("bag.tags[0]").unwrap() + "bag.".len();
    let tag = analysis
        .target_at(tag_offset)
        .unwrap_or_else(|| unreachable!("missing tag occurrence"));
    assert_eq!(tag.name, "tags");
    assert_eq!(tag.kind, DocumentSymbolKind::Field);

    let method_offset = source.find("points.push").unwrap() + "points.".len();
    let method = analysis
        .occurrence_at(method_offset)
        .unwrap_or_else(|| unreachable!("missing method occurrence"));
    assert_eq!(method.name, "push");
    assert_eq!(
        method.detail.as_deref(),
        Some("array method push(value) -> Array<T>")
    );
}

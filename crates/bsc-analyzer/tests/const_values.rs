//! Analyzer, IR, backend, and document-query coverage for compile-time aggregates.

use bsc_analyzer::{
    CompileOptions, DocumentSymbolKind, ProfileId, SourceFile, analyze_document,
    compile_files_to_ir_with_options, compile_files_with_options, compile_ir_files_with_options,
};

const SOURCE: &str = "\
namespace constpack;
struct Point {
    x: Int,
    y: Int,
}
struct Tree {
    children: Array<Tree>,
    value: Int,
}
const BASE = Point { x: 2, y: 3 };
const ROW: Array<Point> = [BASE, Point { x: 4, y: 5 }];
const ROW_PUSHED: Array<Int> = [1, 2, 3].push(4);
const TREE: Tree = Tree { children: [Tree { children: [], value: 7 }], value: 9 };
const FOLDED: Int = BASE.x + ROW[1].y + ROW.len() + ROW_PUSHED.remove(0).len() + TREE.children[0].value;
const CHECK: Bool = TREE == Tree { children: [Tree { children: [], value: 7 }], value: 9 };
fn main() {
    let folded = FOLDED;
    let check = CHECK;
    if check {
        let total = folded;
    };
}
";

fn source_file() -> SourceFile {
    SourceFile {
        path: "main.bsl".to_owned(),
        source: SOURCE.to_owned(),
    }
}

#[test]
fn compile_time_aggregates_compile_across_selectable_targets() {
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
fn compile_time_aggregates_fold_without_runtime_storage_and_roundtrip_ir() {
    let files = [source_file()];
    let direct = compile_files_with_options(&files, CompileOptions::default());
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let pack = direct.pack.unwrap_or_else(|| unreachable!("missing pack"));
    for artifact in &pack.files {
        assert!(
            !artifact.path.contains("__bs/array"),
            "unexpected array helper {}",
            artifact.path
        );
        assert!(
            !artifact.contents.contains("bs:__values"),
            "unexpected aggregate storage in {}",
            artifact.path
        );
    }
    let main = pack
        .files
        .iter()
        .find(|artifact| artifact.path == "data/constpack/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main function"));
    assert!(
        main.contents.contains("scoreboard players set"),
        "{}",
        main.contents
    );

    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("missing IR"));
    assert!(!ir.contains("struct_construct("), "{ir}");
    assert!(!ir.contains("array_literal("), "{ir}");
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
fn document_queries_resolve_constant_aggregate_types_and_fields() {
    let source = "\
namespace demo;
struct Point { x: Int, y: Int }
const ORIGIN: Point = Point { x: 1, y: 2 };
const POINTS: Array<Point> = [ORIGIN];
const TOTAL: Int = ORIGIN.x + POINTS[0].y;
fn main() {
    const LOCAL = Point { x: 3, y: 4 };
    let total = TOTAL + LOCAL.x;
}
";
    let analysis = analyze_document(source);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let find_definition = |name: &str| {
        analysis
            .definitions
            .iter()
            .find(|definition| definition.name == name)
            .unwrap_or_else(|| unreachable!("missing definition {name}"))
    };
    assert_eq!(
        find_definition("ORIGIN").detail,
        "const ORIGIN: Point = Point { x: 1, y: 2 }"
    );
    assert_eq!(
        find_definition("POINTS").detail,
        "const POINTS: Array<Point> = [ORIGIN]"
    );
    assert_eq!(find_definition("TOTAL").kind, DocumentSymbolKind::Constant);
    assert_eq!(
        find_definition("LOCAL").detail,
        "const LOCAL = Point { x: 3, y: 4 }"
    );

    let annotation_offset = source.find(": Point").unwrap() + 2;
    assert_eq!(analysis.target_at(annotation_offset).unwrap().name, "Point");
    let origin_field = source.find("ORIGIN.x").unwrap() + 7;
    assert_eq!(analysis.target_at(origin_field).unwrap().name, "x");
    let points_field = source.find("POINTS[0].y").unwrap() + 10;
    assert_eq!(analysis.target_at(points_field).unwrap().name, "y");
    let local_field = source.find("LOCAL.x").unwrap() + 6;
    assert_eq!(analysis.target_at(local_field).unwrap().name, "x");
}

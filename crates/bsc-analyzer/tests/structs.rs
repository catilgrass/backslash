//! Analyzer, IR, backend, and document-query coverage for struct values.

use bsc_analyzer::{
    CompileOptions, DocumentGraph, DocumentSymbolKind, DocumentTarget, ProfileId, SourceFile,
    analyze_document, analyze_document_in_graph, compile_files_to_ir_with_options,
    compile_files_with_options, compile_ir_files_with_options, compile_source_modules,
};

const SOURCE: &str = "\
namespace structpack;
use std.exe;
struct Point {
    x: Int,
    y: Int,
}
struct Segment {
    start: Point,
    end: Point,
    aligned: Bool,
}
fn main() {
    let a = Point { x: 1, y: 2 };
    let b = Point { x: 3, y: 4 };
    let segment = Segment { start: a, end: b, aligned: true };
    let copy = a;
    copy = b;
    copy.x = 10;
    let total = segment.start.x + copy.x + copy.y;
    copy.y = total;
    let same = segment == Segment { start: a, end: b, aligned: true };
    let changed = segment != Segment { start: copy, end: b, aligned: false };
    segment.end = a;
    if same && changed {
        tellraw(@a, \"struct\");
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
fn struct_values_compile_across_selectable_targets() {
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
fn struct_values_emit_nbt_storage_commands_and_roundtrip_through_ir() {
    let files = [source_file()];
    let direct = compile_files_with_options(&files, CompileOptions::default());
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let pack = direct.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let main = pack
        .files
        .iter()
        .find(|artifact| artifact.path == "data/structpack/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main function"));
    assert!(
        main.contents
            .contains("data modify storage bs:__values/structpack"),
        "{}",
        main.contents
    );
    assert!(
        main.contents
            .contains("execute store result storage bs:__values/structpack"),
        "{}",
        main.contents
    );
    assert!(
        main.contents
            .contains("data get storage bs:__values/structpack"),
        "{}",
        main.contents
    );
    assert!(
        main.contents.contains("execute unless score "),
        "{}",
        main.contents
    );

    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("missing IR"));
    assert!(ir.contains("let_value slot="), "{ir}");
    assert!(ir.contains("assign_value slot="), "{ir}");
    assert!(ir.contains("set_field slot="), "{ir}");
    assert!(ir.contains("struct_construct("), "{ir}");
    assert!(ir.contains("struct_access("), "{ir}");
    assert!(ir.contains("struct_field("), "{ir}");
    assert!(ir.contains("struct_compare("), "{ir}");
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
fn struct_modules_use_distinct_namespaced_runtime_storage() {
    let root = file(
        "main.bsl",
        "\
namespace app;
use std.exe;
use lib.util;
use lib.types;
fn main() {
    let p: Point = Point { x: 1, y: 2 };
    let q: lib.types.Point = lib.types.Point { x: 3, y: 4 };
    if helper() == 7 && p != q {
        tellraw(@a, \"ok\");
    };
}
",
    );
    let util = file(
        "util.bsl",
        "\
namespace lib;
use lib.types;
export helper;
fn helper() -> Int {
    let p = lib.types.Point { x: 3, y: 4 };
    return p.x + p.y;
}
",
    );
    let types = file(
        "types.bsl",
        "\
namespace lib;
export Point;
struct Point { x: Int, y: Int }
",
    );
    let output = compile_source_modules(&root, &[util, types]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let mut has_app = false;
    let mut has_lib = false;
    for artifact in &pack.files {
        has_app |= artifact.contents.contains("bs:__values/app");
        has_lib |= artifact.contents.contains("bs:__values/lib");
    }
    assert!(has_app, "missing app aggregate storage commands");
    assert!(has_lib, "missing lib aggregate storage commands");
}

#[test]
fn document_queries_resolve_struct_symbols_fields_and_occurrences() {
    let source = "\
namespace structs;
struct Point {
    x: Int,
    y: Int,
}
struct Segment {
    start: Point,
    end: Point,
}
fn main() {
    let p = Point { x: 1, y: 2 };
    let segment = Segment { start: p, end: p };
    segment.start.x = 5;
    let value = segment.start.x + p.y;
}
";
    let analysis = analyze_document(source);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );

    let point_symbol = analysis
        .symbols
        .iter()
        .find(|symbol| symbol.name == "Point")
        .unwrap_or_else(|| unreachable!("missing Point symbol"));
    assert_eq!(point_symbol.kind, DocumentSymbolKind::Struct);
    assert_eq!(point_symbol.detail.as_deref(), Some("struct"));
    assert_eq!(point_symbol.children.len(), 2);
    assert_eq!(point_symbol.children[0].name, "x");
    assert_eq!(point_symbol.children[0].kind, DocumentSymbolKind::Field);
    assert_eq!(point_symbol.children[0].detail.as_deref(), Some("Int"));

    let definition = |name: &str| {
        analysis
            .definitions
            .iter()
            .find(|definition| definition.name == name)
            .unwrap_or_else(|| unreachable!("missing definition {name}"))
    };
    assert_eq!(definition("Point").kind, DocumentSymbolKind::Struct);
    assert_eq!(definition("Point").detail, "struct Point");
    assert_eq!(definition("x").kind, DocumentSymbolKind::Field);
    assert_eq!(definition("x").detail, "field x: Int");

    let point_offset = source.find("Point { x: 1").unwrap();
    assert_eq!(analysis.target_at(point_offset).unwrap().name, "Point");
    let init_field_offset = source.find("{ x: 1").unwrap() + 2;
    assert_eq!(analysis.target_at(init_field_offset).unwrap().name, "x");

    let nested_base = source.find("segment.start.x = 5").unwrap();
    assert_eq!(
        analysis.target_at(nested_base).unwrap().detail,
        "let segment: Segment"
    );
    let nested_field = source.find("segment.start.x = 5").unwrap() + "segment.".len();
    assert_eq!(analysis.target_at(nested_field).unwrap().name, "start");
    let nested_leaf = source.find("segment.start.x = 5").unwrap() + "segment.start.".len();
    assert_eq!(analysis.target_at(nested_leaf).unwrap().name, "x");
    let read_leaf = source.find("segment.start.x + p.y").unwrap() + "segment.start.".len();
    assert_eq!(analysis.target_at(read_leaf).unwrap().name, "x");
    let point_field = source.find("segment.start.x + p.y").unwrap() + "segment.start.x + p.".len();
    assert_eq!(analysis.target_at(point_field).unwrap().name, "y");
}

const RECURSIVE_TREE_SOURCE: &str = "\
namespace recursivepack;
struct Tree {
    children: Array<Tree>,
    value: Int,
}
fn main() {
    let leaf = Tree { children: [], value: 2 };
    let middle = Tree { children: [leaf], value: 5 };
    let root = Tree { children: [middle, leaf], value: 9 };
    let copy = root;
    copy.children[0] = Tree { children: [], value: 7 };
    let same = root == Tree { children: [middle, leaf], value: 9 };
    let different = copy != root;
    let deep = root == Tree { children: [Tree { children: [leaf], value: 6 }, leaf], value: 9 };
    let first = root.children[0];
    let grand = first.children[0];
    let ok = same && different && !deep && first.value == 5 && grand.value == 2;
}
";

#[test]
fn recursive_struct_values_compile_across_selectable_targets() {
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
            &[file("main.bsl", RECURSIVE_TREE_SOURCE)],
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
fn recursive_struct_values_emit_reentrant_comparison_helpers_and_roundtrip_ir() {
    let files = [file("main.bsl", RECURSIVE_TREE_SOURCE)];
    let direct = compile_files_with_options(&files, CompileOptions::default());
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let pack = direct.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let tree_helper = pack
        .files
        .iter()
        .find(|artifact| artifact.path.contains("__bs/array/cmp_r"))
        .unwrap_or_else(|| unreachable!("missing recursive comparator helper"));
    assert!(
        tree_helper.contents.contains("insert 0 from storage"),
        "{}",
        tree_helper.contents
    );
    assert!(
        tree_helper.contents.contains("set from storage")
            && tree_helper.contents.contains(".stack[0]"),
        "{}",
        tree_helper.contents
    );
    let array_helper = pack
        .files
        .iter()
        .find(|artifact| artifact.path.contains("__bs/array/cmp_a"))
        .unwrap_or_else(|| unreachable!("missing array comparator helper"));
    assert!(
        array_helper.contents.contains("insert 0 from storage"),
        "{}",
        array_helper.contents
    );

    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("missing IR"));
    assert!(ir.contains("shape_named_struct("), "{ir}");
    assert!(ir.contains("shape_struct_ref("), "{ir}");
    assert!(ir.contains("shape_array("), "{ir}");
    let rebuilt =
        compile_ir_files_with_options(&[file("main.bslir", &ir)], CompileOptions::default());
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
fn document_queries_resolve_recursive_struct_fields() {
    let source = "\
namespace recursive;
struct Tree {
    children: Array<Tree>,
    value: Int,
}
fn main() {
    let root: Tree = Tree { children: [], value: 1 };
    let first: Tree = root.children[0];
    let value = first.value;
}
";
    let analysis = analyze_document(source);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let tree = analysis
        .definitions
        .iter()
        .find(|definition| definition.name == "Tree")
        .unwrap_or_else(|| unreachable!("missing recursive Tree definition"));
    assert_eq!(tree.kind, DocumentSymbolKind::Struct);
    let child_offset = source.find("Array<Tree>").unwrap() + "Array<".len();
    assert_eq!(analysis.target_at(child_offset).unwrap().name, "Tree");
    let value_offset = source.rfind("first.value").unwrap() + "first.".len();
    assert_eq!(analysis.target_at(value_offset).unwrap().name, "value");
    assert_eq!(
        analysis.target_at(value_offset).unwrap().detail,
        "field value: Int"
    );
}

#[test]
fn document_graph_resolves_imported_structs_and_fields() {
    let root = "\
namespace app;
use lib.types;
fn main() {
    let p = Point { x: 1, y: 2 };
    let q: lib.types.Point = lib.types.Point { x: 3, y: 4 };
    let total = p.x + q.y;
}
";
    let types = "\
namespace lib;
export Point;
struct Point { x: Int, y: Int }
";
    let graph = DocumentGraph::new(
        file("src/main.bsl", root),
        vec![file("src/types.bsl", types)],
    );
    let analysis = analyze_document_in_graph(&graph, "src/main.bsl", DocumentTarget::default())
        .unwrap_or_else(|| unreachable!("missing root analysis"));
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );

    let imported = analysis
        .imported_definitions
        .iter()
        .find(|definition| definition.name == "Point")
        .unwrap_or_else(|| unreachable!("missing imported Point"));
    assert_eq!(imported.kind, DocumentSymbolKind::Struct);
    assert_eq!(imported.path.as_deref(), Some("src/types.bsl"));
    assert_eq!(imported.detail, "struct Point");

    let literal_offset = root.find("Point { x: 1").unwrap();
    let occurrence = analysis
        .occurrences
        .iter()
        .find(|occurrence| {
            occurrence.span.start <= literal_offset && literal_offset < occurrence.span.end
        })
        .unwrap_or_else(|| unreachable!("missing literal type occurrence"));
    assert_eq!(occurrence.name, "Point");
    assert_eq!(occurrence.target_path.as_deref(), Some("src/types.bsl"));
    assert_eq!(occurrence.target_kind, Some(DocumentSymbolKind::Struct));

    let field_offset = root.find("p.x + q.y").unwrap() + 2;
    let field = analysis
        .occurrences
        .iter()
        .find(|occurrence| {
            occurrence.span.start <= field_offset && field_offset < occurrence.span.end
        })
        .unwrap_or_else(|| unreachable!("missing field occurrence"));
    assert_eq!(field.name, "x");
    assert_eq!(field.target_path.as_deref(), Some("src/types.bsl"));
    assert_eq!(field.target_kind, Some(DocumentSymbolKind::Field));
}

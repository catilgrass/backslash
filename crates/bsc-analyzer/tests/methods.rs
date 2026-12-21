//! Analyzer, IR, backend, and document-query coverage for inherent impl methods.

use bsc_analyzer::{
    CompileOptions, DocumentGraph, DocumentSymbolKind, ProfileId, SourceFile, analyze_document,
    analyze_document_in_graph, compile_files_to_ir_with_options, compile_files_with_options,
    compile_ir_files_with_options, compile_source_modules, signature_help, signature_help_in_graph,
};

const SOURCE: &str = "\
namespace methodpack;
use std.exe;
struct Point {
    x: Int,
    y: Int,
}
enum Color {
    Red,
    Green = 5,
}
impl Point {
    fn origin() -> Point {
        return Point { x: 0, y: 0 };
    }
    fn shifted(self, dx: Int, dy: Int) -> Point {
        self.x = self.x + dx;
        self.y = self.y + dy;
        return self;
    }
    fn touch(self) {
        self.x = self.x + 1;
    }
}
impl Color {
    fn primary() -> Color {
        return Color::Red;
    }
    fn code(self) -> Int {
        return self as Int;
    }
}
fn main() {
    let p = Point::origin();
    let q = p.shifted(2, 3);
    let r = Point::origin().shifted(1, 2);
    p.touch();
    let color = Color::primary();
    let number = color.code();
    if q.x == 2 && r.y == 2 && number == 0 {
        tellraw(@a, \"methods\");
    };
}
";

const DOCUMENT_SOURCE: &str = "\
namespace methods;
struct Point {
    x: Int,
    y: Int,
}
enum Color {
    Red,
    Green,
}
impl Point {
    fn origin() -> Point {
        return Point { x: 0, y: 0 };
    }
    fn from_xy(x: Int, y: Int) -> Point {
        return Point { x: x, y: y };
    }
    fn shifted(self, dx: Int) -> Point {
        self.x = self.x + dx;
        return self;
    }
    fn touch(self) {
        self.x = self.x + 1;
    }
}
impl Color {
    fn primary() -> Color {
        return Color::Red;
    }
    fn code(self) -> Int {
        return self as Int;
    }
}
fn main() {
    let p = Point::origin();
    let q = p.shifted(2);
    let r = Point::origin().shifted(1).shifted(2);
    let s = Point::from_xy(1, 2);
    p.touch();
    let color = Color::primary();
    let number = color.code();
}
";

fn file(path: &str, source: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: source.to_owned(),
    }
}

#[test]
fn method_values_compile_across_selectable_targets() {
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
fn method_values_roundtrip_through_ir_and_optimize() {
    let files = [file("main.bsl", SOURCE)];
    let direct = compile_files_with_options(&files, CompileOptions::default());
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let pack = direct.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let method_function = pack
        .files
        .iter()
        .find(|artifact| {
            artifact.path.contains("__bs_method_")
                && artifact
                    .contents
                    .contains("data modify storage bs:__values/methodpack")
        })
        .unwrap_or_else(|| unreachable!("missing method runtime function"));
    assert!(
        method_function.path.contains("__bs_method_"),
        "{}",
        method_function.path
    );

    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("missing IR"));
    assert!(ir.contains("__bs_method_shifted_"), "{ir}");
    assert!(ir.contains("__bs_method_origin_"), "{ir}");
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
fn method_modules_compile_across_exports_and_root_impls() {
    let root = file(
        "main.bsl",
        "\
namespace app;
use lib.util;
impl Point {
    fn doubled(self) -> Point {
        self.x = self.x * 2;
        return self;
    }
}
fn main() {
    let p = Point::origin();
    let q = p.shifted(2);
    let r = lib.util.Point::origin().shifted(1);
    let doubled = q.doubled();
    let total = doubled.x + r.x + p.x;
}
",
    );
    let util = file(
        "util.bsl",
        "\
namespace lib;
export Point;
struct Point {
    x: Int,
    y: Int,
}
impl Point {
    fn origin() -> Point {
        return Point { x: 0, y: 0 };
    }
    fn shifted(self, dx: Int) -> Point {
        self.x = self.x + dx;
        return self;
    }
}
",
    );
    let output = compile_source_modules(&root, &[util]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
    assert!(pack.files.iter().any(|artifact| {
        artifact.path.contains("__bs_method_") && artifact.path.contains("shifted")
    }));
    assert!(pack.files.iter().any(|artifact| {
        artifact.path.contains("__bs_method_") && artifact.path.contains("doubled")
    }));
}

#[test]
fn document_queries_resolve_methods_associated_functions_and_signatures() {
    let analysis = analyze_document(DOCUMENT_SOURCE);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let shifted_symbol = analysis
        .symbols
        .iter()
        .find(|symbol| symbol.name == "Point::shifted")
        .unwrap_or_else(|| unreachable!("missing Point::shifted symbol"));
    assert_eq!(shifted_symbol.kind, DocumentSymbolKind::Function);
    assert_eq!(
        shifted_symbol.detail.as_deref(),
        Some("method (dx: Int) -> Point")
    );
    let origin_symbol = analysis
        .symbols
        .iter()
        .find(|symbol| symbol.name == "Point::origin")
        .unwrap_or_else(|| unreachable!("missing Point::origin symbol"));
    assert_eq!(origin_symbol.kind, DocumentSymbolKind::Function);
    assert_eq!(
        origin_symbol.detail.as_deref(),
        Some("associated fn () -> Point")
    );

    let origin_offset = DOCUMENT_SOURCE.find("Point::origin()").unwrap() + "Point::".len();
    let origin_target = analysis
        .target_at(origin_offset)
        .unwrap_or_else(|| unreachable!("missing origin target"));
    assert_eq!(origin_target.name, "origin");
    assert_eq!(origin_target.detail, "fn Point::origin() -> Point");

    let shifted_offset = DOCUMENT_SOURCE.find("p.shifted(2)").unwrap() + "p.".len();
    let shifted_target = analysis
        .target_at(shifted_offset)
        .unwrap_or_else(|| unreachable!("missing shifted target"));
    assert_eq!(shifted_target.name, "shifted");
    assert_eq!(
        shifted_target.detail,
        "fn Point::shifted(self, dx: Int) -> Point"
    );
    assert_eq!(
        &DOCUMENT_SOURCE[shifted_target.range.start..shifted_target.range.end],
        "shifted"
    );

    let chained = DOCUMENT_SOURCE.find(".shifted(1).shifted(2)").unwrap() + ".shifted(1).".len();
    let chained_target = analysis
        .target_at(chained)
        .unwrap_or_else(|| unreachable!("missing chained shifted target"));
    assert_eq!(
        chained_target.detail,
        "fn Point::shifted(self, dx: Int) -> Point"
    );

    let touch_offset = DOCUMENT_SOURCE.find("p.touch()").unwrap() + "p.".len();
    let touch_target = analysis
        .target_at(touch_offset)
        .unwrap_or_else(|| unreachable!("missing touch target"));
    assert_eq!(touch_target.detail, "fn Point::touch(self) -> Void");

    let code_offset = DOCUMENT_SOURCE.find("color.code()").unwrap() + "color.".len();
    let code_target = analysis
        .target_at(code_offset)
        .unwrap_or_else(|| unreachable!("missing code target"));
    assert_eq!(code_target.name, "code");
    assert_eq!(code_target.detail, "fn Color::code(self) -> Int");

    let primary_offset = DOCUMENT_SOURCE.find("Color::primary()").unwrap() + "Color::".len();
    let primary_target = analysis
        .target_at(primary_offset)
        .unwrap_or_else(|| unreachable!("missing primary target"));
    assert_eq!(primary_target.detail, "fn Color::primary() -> Color");

    let shifted_call = DOCUMENT_SOURCE.find("p.shifted(2)").unwrap() + "p.shifted(".len();
    let help = signature_help(DOCUMENT_SOURCE, shifted_call)
        .unwrap_or_else(|| unreachable!("missing method signature"));
    assert_eq!(help.label, "fn Point::shifted(self, dx: Int) -> Point");
    assert_eq!(help.parameters, ["self", "dx: Int"]);
    assert_eq!(help.active_parameter, 1);

    let at_call = DOCUMENT_SOURCE.find("Point::from_xy(").unwrap() + "Point::from_xy(".len();
    let at_help = signature_help(DOCUMENT_SOURCE, at_call)
        .unwrap_or_else(|| unreachable!("missing associated signature"));
    assert_eq!(at_help.label, "fn Point::from_xy(x: Int, y: Int) -> Point");
    assert_eq!(at_help.parameters, ["x: Int", "y: Int"]);
    assert_eq!(at_help.active_parameter, 0);

    let origin_call = DOCUMENT_SOURCE.find("Point::origin(").unwrap() + "Point::origin(".len();
    let origin_help = signature_help(DOCUMENT_SOURCE, origin_call)
        .unwrap_or_else(|| unreachable!("missing associated signature"));
    assert_eq!(origin_help.label, "fn Point::origin() -> Point");
    assert!(
        origin_help.parameters.is_empty(),
        "{:?}",
        origin_help.parameters
    );
}

#[test]
fn module_graph_resolves_cross_module_methods_and_signatures() {
    let root = "\
namespace app;
use lib.util;
fn main() {
    let p = Point::origin();
    let q = p.shifted(2);
    let r = lib.util.Point::origin().shifted(3);
}
";
    let util = "\
namespace lib;
export Point;
struct Point {
    x: Int,
    y: Int,
}
impl Point {
    fn origin() -> Point {
        return Point { x: 0, y: 0 };
    }
    fn shifted(self, dx: Int) -> Point {
        self.x = self.x + dx;
        return self;
    }
}
";
    let graph = DocumentGraph::new(file("src/main.bsl", root), vec![file("src/util.bsl", util)]);
    let target = bsc_analyzer::DocumentTarget::default();
    let analysis = analyze_document_in_graph(&graph, "src/main.bsl", target)
        .unwrap_or_else(|| unreachable!("missing root analysis"));
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let shifted = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.name == "shifted")
        .unwrap_or_else(|| unreachable!("missing shifted occurrence"));
    assert_eq!(shifted.target_path.as_deref(), Some("src/util.bsl"));
    assert_eq!(shifted.target_kind, Some(DocumentSymbolKind::Function));
    assert_eq!(
        shifted.detail.as_deref(),
        Some("fn Point::shifted(self, dx: Int) -> Point")
    );
    let target_span = shifted
        .target
        .unwrap_or_else(|| unreachable!("missing shifted target span"));
    assert_eq!(&util[target_span.start..target_span.end], "shifted");

    let chained_offset = root.find(".shifted(3)").unwrap() + ".".len();
    let chained = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.span.start == chained_offset)
        .unwrap_or_else(|| unreachable!("missing chained shifted occurrence"));
    assert_eq!(chained.target_path.as_deref(), Some("src/util.bsl"));

    let call_offset = root.find("p.shifted(").unwrap() + "p.shifted(".len();
    let help = signature_help_in_graph(&graph, "src/main.bsl", call_offset, target)
        .unwrap_or_else(|| unreachable!("missing cross-module signature"));
    assert_eq!(help.label, "fn Point::shifted(self, dx: Int) -> Point");
    assert_eq!(help.parameters, ["self", "dx: Int"]);
    assert_eq!(help.active_parameter, 1);

    let origin_offset = root.find("Point::origin(").unwrap() + "Point::origin(".len();
    let origin_help = signature_help_in_graph(&graph, "src/main.bsl", origin_offset, target)
        .unwrap_or_else(|| unreachable!("missing cross-module associated signature"));
    assert_eq!(origin_help.label, "fn Point::origin() -> Point");
}

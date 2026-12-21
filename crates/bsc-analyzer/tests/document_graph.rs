//! Module-graph document queries for editor clients.

use bsc_analyzer::{
    DocumentGraph, DocumentSymbolKind, DocumentTarget, SemanticTokenKind, SourceFile,
    analyze_document_graph, analyze_document_in_graph, semantic_tokens_in_graph,
    signature_help_in_graph,
};
use lang_frontend::codes;

fn file(path: &str, source: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: source.to_owned(),
    }
}

fn sample_graph() -> (DocumentGraph, &'static str, &'static str) {
    let root = "\
namespace app;
use app.util;
fn main() {
    let total = helper(1) + VALUE;
}
";
    let util = "\
namespace app;
export helper;
export VALUE;
const VALUE = 41;
fn helper(value: Int) -> Int {
    return value + VALUE;
}
";
    (
        DocumentGraph::new(file("src/main.bsl", root), vec![file("src/util.bsl", util)]),
        root,
        util,
    )
}

#[test]
fn module_graph_resolves_imported_definitions_and_signatures() {
    let (graph, root, util) = sample_graph();
    let target = DocumentTarget::default();
    let analysis = analyze_document_in_graph(&graph, "src/main.bsl", target)
        .unwrap_or_else(|| unreachable!("missing root analysis"));
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );

    let imported = analysis
        .imported_definitions
        .iter()
        .find(|definition| definition.name == "helper")
        .unwrap_or_else(|| unreachable!("missing imported helper"));
    assert_eq!(imported.kind, DocumentSymbolKind::Function);
    assert_eq!(imported.path.as_deref(), Some("src/util.bsl"));
    assert_eq!(imported.detail, "fn helper(value: Int) -> Int");

    let value = analysis
        .imported_definitions
        .iter()
        .find(|definition| definition.name == "VALUE")
        .unwrap_or_else(|| unreachable!("missing imported VALUE"));
    assert_eq!(value.kind, DocumentSymbolKind::Constant);
    assert_eq!(value.path.as_deref(), Some("src/util.bsl"));
    assert_eq!(value.detail, "const VALUE = 41");

    let helper_call = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.name == "helper")
        .unwrap_or_else(|| unreachable!("missing helper call"));
    assert_eq!(helper_call.target_path.as_deref(), Some("src/util.bsl"));
    assert_eq!(helper_call.target_kind, Some(DocumentSymbolKind::Function));
    assert!(
        helper_call
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("fn helper(value: Int) -> Int"))
    );
    let target_span = helper_call
        .target
        .unwrap_or_else(|| unreachable!("missing helper target"));
    assert_eq!(
        &util[target_span.start..target_span.end],
        "helper",
        "target span must address the included declaration"
    );

    let value_use = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.name == "VALUE")
        .unwrap_or_else(|| unreachable!("missing VALUE use"));
    assert_eq!(value_use.target_path.as_deref(), Some("src/util.bsl"));
    assert_eq!(value_use.target_kind, Some(DocumentSymbolKind::Constant));
    assert!(
        value_use
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("const VALUE = 41"))
    );

    let completion_offset = root.find("helper(1)").unwrap_or(0);
    let visible = analysis.visible_definitions(completion_offset);
    assert!(visible.iter().any(|definition| definition.name == "helper"));
    assert!(visible.iter().any(|definition| definition.name == "VALUE"));

    let call_offset = root.find("helper(1)").unwrap_or(0) + "helper(".len();
    let help = signature_help_in_graph(&graph, "src/main.bsl", call_offset, target)
        .unwrap_or_else(|| unreachable!("missing imported signature"));
    assert_eq!(help.label, "fn helper(value: Int) -> Int");
    assert_eq!(help.parameters, ["value: Int"]);

    let util_analysis = analyze_document_in_graph(&graph, "src/util.bsl", target)
        .unwrap_or_else(|| unreachable!("missing included analysis"));
    assert!(
        util_analysis.diagnostics.is_empty(),
        "{:?}",
        util_analysis.diagnostics
    );
    assert!(
        util_analysis
            .symbols
            .iter()
            .any(|symbol| symbol.name == "helper")
    );
}

#[test]
fn module_graph_filters_diagnostics_to_each_source() {
    let root = "\
namespace app;
use app.util;
fn main() {
    helper();
}
";
    let util = "\
namespace app;
export helper;
fn helper() {
    let broken = missing_name;
}
";
    let graph = DocumentGraph::new(file("src/main.bsl", root), vec![file("src/util.bsl", util)]);
    let target = DocumentTarget::default();
    let root_analysis = analyze_document_in_graph(&graph, "src/main.bsl", target)
        .unwrap_or_else(|| unreachable!("missing root analysis"));
    assert!(
        root_analysis.diagnostics.is_empty(),
        "{:?}",
        root_analysis.diagnostics
    );
    let util_analysis = analyze_document_in_graph(&graph, "src/util.bsl", target)
        .unwrap_or_else(|| unreachable!("missing included analysis"));
    assert!(
        util_analysis
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::UNKNOWN_NAME),
        "{:?}",
        util_analysis.diagnostics
    );
    assert!(
        !util_analysis
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::ONLY_MAIN),
        "included modules must not be checked as roots: {:?}",
        util_analysis.diagnostics
    );

    let all = analyze_document_graph(&graph, target);
    let paths: Vec<_> = all.documents().map(|(path, _)| path).collect();
    assert_eq!(paths, ["src/main.bsl", "src/util.bsl"]);
    assert!(
        analyze_document_in_graph(&graph, "src/missing.bsl", target).is_none(),
        "unknown graph paths have no document analysis"
    );
}

#[test]
fn bool_variants_resolve_to_canonical_standard_declaration() {
    let source = "\
namespace app;
fn main() {
    let yes = Bool::True;
    let no = Bool::False;
    if yes && !no { };
}
";
    let graph = DocumentGraph::new(file("src/main.bsl", source), Vec::new());
    let analysis = analyze_document_in_graph(&graph, "src/main.bsl", DocumentTarget::default())
        .unwrap_or_else(|| unreachable!("missing root analysis"));
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let bool_type = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.name == "Bool")
        .unwrap_or_else(|| unreachable!("missing Bool type occurrence"));
    assert_eq!(bool_type.target_path.as_deref(), Some("<std>/bool.bsl"));
    assert_eq!(bool_type.target_kind, Some(DocumentSymbolKind::Enum));
    assert_eq!(
        bool_type.detail.as_deref(),
        Some("standard-library enum Bool")
    );
    let true_variant = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.name == "True")
        .unwrap_or_else(|| unreachable!("missing True variant occurrence"));
    assert_eq!(true_variant.target_path.as_deref(), Some("<std>/bool.bsl"));
    assert_eq!(
        true_variant.target_kind,
        Some(DocumentSymbolKind::EnumMember)
    );
    assert_eq!(
        true_variant.detail.as_deref(),
        Some("standard-library enum variant Bool::True")
    );
}

#[test]
fn position_module_derives_source_backed_type_and_function_queries() {
    let source = "\
namespace app;
use std.position;
fn main() {
    let here: Vector3 = position();
    let x = here.x;
}
";
    let graph = DocumentGraph::new(file("src/main.bsl", source), Vec::new());
    let target = DocumentTarget::default();
    let analysis = analyze_document_in_graph(&graph, "src/main.bsl", target)
        .unwrap_or_else(|| unreachable!("missing root analysis"));
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let call = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.name == "position")
        .unwrap_or_else(|| unreachable!("missing position call"));
    assert_eq!(call.target_path.as_deref(), Some("<std>/position.bsl"));
    assert_eq!(call.target_kind, Some(DocumentSymbolKind::Function));
    assert!(
        call.detail
            .as_deref()
            .is_some_and(|detail| detail.starts_with("standard-library fn position() -> Vector3")),
        "{:?}",
        call.detail
    );
    let imported_type = analysis
        .imported_definitions
        .iter()
        .find(|definition| definition.name == "Vector3")
        .unwrap_or_else(|| unreachable!("missing imported Vector3"));
    assert_eq!(imported_type.path.as_deref(), Some("<std>/position.bsl"));
    assert_eq!(imported_type.kind, DocumentSymbolKind::Struct);
    let call_offset = source.find("position(").unwrap_or(0) + "position(".len();
    let help = signature_help_in_graph(&graph, "src/main.bsl", call_offset, target)
        .unwrap_or_else(|| unreachable!("missing position signature"));
    assert_eq!(help.label, "fn position() -> Vector3");
    assert_eq!(help.parameters, Vec::<String>::new());
}

#[test]
fn module_graph_derives_source_backed_standard_library_documents() {
    let source = "\
namespace app;
use std.exe;
use std.time;
fn main() {
    translate(1, 2, 3);
    let tick = TICK;
}
";
    let graph = DocumentGraph::new(file("src/main.bsl", source), Vec::new());
    let target = DocumentTarget::default();
    let analysis = analyze_document_in_graph(&graph, "src/main.bsl", target)
        .unwrap_or_else(|| unreachable!("missing root analysis"));
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );

    let translate = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.name == "translate")
        .unwrap_or_else(|| unreachable!("missing translate call"));
    assert_eq!(translate.target_path.as_deref(), Some("<std>/exe.bsl"));
    assert_eq!(translate.target_kind, Some(DocumentSymbolKind::Function));
    assert!(
        translate
            .detail
            .as_deref()
            .is_some_and(|detail| detail.starts_with("standard-library fn translate")),
        "{:?}",
        translate.detail
    );
    let imported_translate = analysis
        .imported_definitions
        .iter()
        .find(|definition| definition.name == "translate")
        .unwrap_or_else(|| unreachable!("missing imported translate"));
    assert_eq!(imported_translate.path.as_deref(), Some("<std>/exe.bsl"));
    assert!(
        imported_translate
            .detail
            .starts_with("standard-library fn translate")
    );

    let tick = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.name == "TICK")
        .unwrap_or_else(|| unreachable!("missing TICK use"));
    assert_eq!(tick.target_path.as_deref(), Some("<std>/time.bsl"));
    assert_eq!(tick.target_kind, Some(DocumentSymbolKind::Constant));
    assert_eq!(
        tick.detail.as_deref(),
        Some("standard-library const TICK = 1")
    );

    let call_offset = source.find("translate(1").unwrap_or(0) + "translate(".len();
    let help = signature_help_in_graph(&graph, "src/main.bsl", call_offset, target)
        .unwrap_or_else(|| unreachable!("missing source-backed signature"));
    assert_eq!(
        help.label,
        "fn translate(x: const Int, y: const Int, z: const Int) -> Void"
    );
    assert_eq!(
        help.parameters,
        ["x: const Int", "y: const Int", "z: const Int"]
    );

    let tokens = semantic_tokens_in_graph(&graph, "src/main.bsl", target);
    assert!(
        tokens
            .iter()
            .any(|token| token.span == translate.span && token.kind == SemanticTokenKind::Function),
        "{tokens:?}"
    );
}

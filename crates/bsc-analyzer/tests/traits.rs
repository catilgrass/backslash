//! Analyzer, IR, backend, and document-query coverage for traits.

use bsc_analyzer::{
    CompileOptions, DocumentGraph, DocumentSymbolKind, ProfileId, SemanticTokenKind, SourceFile,
    analyze_document, analyze_document_in_graph, compile_files_to_ir_with_options,
    compile_files_with_options, compile_ir_files_with_options, format_indentation, signature_help,
    signature_help_in_graph,
};

const SOURCE: &str = "\
namespace traitpack;
trait Show {
    type Output;
    fn show(self) -> Self::Output;
    fn twice(self) -> Self::Output {
        return self.show();
    }
}
struct Point {
    x: Int,
}
impl Show for Point {
    type Output = Int;
    fn show(self) -> Self::Output {
        return self.x;
    }
}
fn via_bound<T: Show>(value: T) -> T::Output {
    return value.show();
}
fn main() {
    let p = Point { x: 3 };
    let a = p.show();
    let b = p.twice();
    let c = via_bound(p);
    if a + b + c == 3 + 3 + 3 {
        let ok = 1;
    };
}
";

const DOCUMENT_SOURCE: &str = "\
namespace traitdocs;
trait Show {
    type Output;
    fn show(self) -> Self::Output;
    fn twice(self) -> Self::Output {
        return self.show();
    }
}
struct Point {
    x: Int,
}
impl Show for Point {
    type Output = Int;
    fn show(self) -> Self::Output {
        return self.x;
    }
}
fn via_bound<T: Show>(value: T) -> T::Output {
    return value.show();
}
fn main() {
    let p = Point { x: 4 };
    let a = p.show();
    let b = p.twice();
    let c = via_bound(p);
}
";

fn file(path: &str, source: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: source.to_owned(),
    }
}

#[test]
fn trait_values_compile_across_selectable_targets() {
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
fn trait_values_roundtrip_through_ir_and_optimize() {
    let files = [file("main.bsl", SOURCE)];
    let direct = compile_files_with_options(&files, CompileOptions::default());
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let pack = direct.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let method_files = pack
        .files
        .iter()
        .filter(|artifact| artifact.path.contains("__bs_method_show_"))
        .collect::<Vec<_>>();
    assert!(
        !method_files.is_empty(),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.clone())
            .collect::<Vec<_>>()
    );
    assert!(
        method_files
            .iter()
            .any(|artifact| artifact.contents.contains("bs:__values/traitpack")),
        "{:?}",
        method_files
            .iter()
            .map(|artifact| (&artifact.path, &artifact.contents))
            .collect::<Vec<_>>()
    );

    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("missing IR"));
    assert!(ir.contains("__bs_method_show_"), "{ir}");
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
fn formatting_reindents_trait_and_impl_braces() {
    let source = "namespace fmt;\ntrait Show {\ntype Item;\nfn show(self) -> Self::Item;\n}\nstruct Point<T> {\nvalue: T,\n}\nimpl<T: Show> Show for Point<T> {\ntype Item = T::Item;\nfn show(self) -> Self::Item {\nreturn self.value.show();\n}\n}\nfn main() {\nlet ok = 1;\n}\n";
    let formatted = format_indentation(source, 4, true);
    assert_eq!(
        formatted,
        "namespace fmt;\ntrait Show {\n    type Item;\n    fn show(self) -> Self::Item;\n}\nstruct Point<T> {\n    value: T,\n}\nimpl<T: Show> Show for Point<T> {\n    type Item = T::Item;\n    fn show(self) -> Self::Item {\n        return self.value.show();\n    }\n}\nfn main() {\n    let ok = 1;\n}\n"
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn document_queries_resolve_traits_associated_types_and_methods() {
    let analysis = analyze_document(DOCUMENT_SOURCE);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );

    let symbol = |name: &str| {
        analysis
            .symbols
            .iter()
            .find(|symbol| symbol.name == name)
            .unwrap_or_else(|| unreachable!("missing symbol {name}"))
    };
    let trait_symbol = symbol("Show");
    assert_eq!(trait_symbol.kind, DocumentSymbolKind::Trait);
    assert_eq!(trait_symbol.detail.as_deref(), Some("trait"));
    let associated_symbol = trait_symbol
        .children
        .iter()
        .find(|symbol| symbol.name == "Output")
        .unwrap_or_else(|| unreachable!("missing associated type symbol"));
    assert_eq!(associated_symbol.kind, DocumentSymbolKind::AssociatedType);
    assert_eq!(associated_symbol.detail.as_deref(), Some("associated type"));
    let trait_method = trait_symbol
        .children
        .iter()
        .find(|symbol| symbol.name == "Show::show")
        .unwrap_or_else(|| unreachable!("missing trait method symbol"));
    assert_eq!(trait_method.kind, DocumentSymbolKind::Function);
    assert_eq!(
        trait_method.detail.as_deref(),
        Some("method () -> Self::Output")
    );
    assert!(trait_symbol.children.iter().any(|symbol| {
        symbol.name == "Show::twice"
            && symbol.detail.as_deref() == Some("method () -> Self::Output")
    }));
    let impl_associated = symbol("Point::Output");
    assert_eq!(impl_associated.kind, DocumentSymbolKind::AssociatedType);
    assert_eq!(
        impl_associated.detail.as_deref(),
        Some("associated type = Int")
    );
    let impl_method = symbol("Point::show");
    assert_eq!(impl_method.kind, DocumentSymbolKind::Function);
    assert_eq!(
        impl_method.detail.as_deref(),
        Some("method () -> Self::Output")
    );

    let definition = |detail: &str| {
        analysis
            .definitions
            .iter()
            .find(|definition| definition.detail == detail)
            .unwrap_or_else(|| unreachable!("missing definition {detail}"))
    };
    assert_eq!(definition("trait Show").kind, DocumentSymbolKind::Trait);
    assert_eq!(
        definition("associated type Show::Output").kind,
        DocumentSymbolKind::AssociatedType
    );
    assert_eq!(
        definition("associated type Point::Output = Int").kind,
        DocumentSymbolKind::AssociatedType
    );
    assert_eq!(
        definition("fn Show::show(self) -> Self::Output").kind,
        DocumentSymbolKind::Function
    );
    assert_eq!(
        definition("fn Show::twice(self) -> Self::Output").kind,
        DocumentSymbolKind::Function
    );
    assert_eq!(
        definition("fn Point::show(self) -> Self::Output").kind,
        DocumentSymbolKind::Function
    );

    let target = |needle: &str, offset_in: usize| {
        let offset = DOCUMENT_SOURCE.find(needle).unwrap() + offset_in;
        analysis
            .target_at(offset)
            .unwrap_or_else(|| unreachable!("missing target at {needle}"))
    };
    let impl_trait = target("impl Show for Point", "impl ".len());
    assert_eq!(impl_trait.name, "Show");
    assert_eq!(impl_trait.detail, "trait Show");
    let impl_target = target("impl Show for Point", "impl Show for ".len());
    assert_eq!(impl_target.name, "Point");
    assert_eq!(impl_target.kind, DocumentSymbolKind::Struct);

    let bound_trait = target("fn via_bound<T: Show>", "fn via_bound<T: ".len());
    assert_eq!(bound_trait.name, "Show");
    assert_eq!(bound_trait.detail, "trait Show");
    let projection = target("value: T) -> T::Output", "value: T) -> T::".len());
    assert_eq!(projection.name, "Output");
    assert_eq!(projection.detail, "associated type Show::Output");
    let self_projection = target("self.show()", "self.".len());
    assert_eq!(self_projection.name, "show");
    assert_eq!(
        self_projection.detail,
        "fn Show::show(self) -> Self::Output"
    );
    let bound_call = target("return value.show();", "return value.".len());
    assert_eq!(bound_call.name, "show");
    assert_eq!(bound_call.detail, "fn Show::show(self) -> Self::Output");

    let concrete_show = target("let a = p.show();", "let a = p.".len());
    assert_eq!(concrete_show.name, "show");
    assert_eq!(concrete_show.detail, "fn Point::show(self) -> Self::Output");
    let concrete_twice = target("let b = p.twice();", "let b = p.".len());
    assert_eq!(concrete_twice.name, "twice");
    assert_eq!(
        concrete_twice.detail,
        "fn Show::twice(self) -> Self::Output"
    );

    let help = signature_help(
        DOCUMENT_SOURCE,
        DOCUMENT_SOURCE.find("p.show(").unwrap() + "p.show(".len(),
    )
    .unwrap_or_else(|| unreachable!("missing method signature help"));
    assert_eq!(help.label, "fn Point::show(self) -> Self::Output");
    assert_eq!(help.parameters, ["self"]);
    let twice_help = signature_help(
        DOCUMENT_SOURCE,
        DOCUMENT_SOURCE.find("p.twice(").unwrap() + "p.twice(".len(),
    )
    .unwrap_or_else(|| unreachable!("missing default method signature help"));
    assert_eq!(twice_help.label, "fn Show::twice(self) -> Self::Output");
    let self_help = signature_help(
        DOCUMENT_SOURCE,
        DOCUMENT_SOURCE.find("self.show(").unwrap() + "self.show(".len(),
    )
    .unwrap_or_else(|| unreachable!("missing trait method signature help"));
    assert_eq!(self_help.label, "fn Point::show(self) -> Self::Output");

    let tokens = bsc_analyzer::semantic_tokens(DOCUMENT_SOURCE);
    let trait_token = tokens
        .iter()
        .find(|token| {
            &DOCUMENT_SOURCE[token.span.start..token.span.end] == "Show"
                && token.span.start == DOCUMENT_SOURCE.find("trait Show").unwrap() + "trait ".len()
        })
        .unwrap_or_else(|| unreachable!("missing trait semantic token"));
    assert_eq!(trait_token.kind, SemanticTokenKind::Variable);
    let keyword_token = tokens
        .iter()
        .find(|token| {
            &DOCUMENT_SOURCE[token.span.start..token.span.end] == "trait"
                && token.span.start == DOCUMENT_SOURCE.find("trait Show").unwrap()
        })
        .unwrap_or_else(|| unreachable!("missing trait keyword token"));
    assert_eq!(keyword_token.kind, SemanticTokenKind::Keyword);
}

#[test]
#[allow(clippy::too_many_lines)]
fn module_graph_resolves_cross_module_traits_and_methods() {
    let root_source = "\
namespace app;
use lib.items;
fn consume<T: Show>(value: T) -> T::Output {
    return value.show();
}
fn main() {
    let p = Point { x: 2 };
    let a = p.show();
    let b = p.twice();
    let c = consume(p);
}
";
    let items_source = "\
namespace lib;
trait Show {
    type Output;
    fn show(self) -> Self::Output;
    fn twice(self) -> Self::Output {
        return self.show();
    }
}
export Show;
struct Point {
    x: Int,
}
export Point;
impl Show for Point {
    type Output = Int;
    fn show(self) -> Self::Output {
        return self.x;
    }
}
";
    let graph = DocumentGraph::new(
        file("src/main.bsl", root_source),
        vec![file("src/items.bsl", items_source)],
    );
    let target = bsc_analyzer::DocumentTarget::default();
    let analysis = analyze_document_in_graph(&graph, "src/main.bsl", target)
        .unwrap_or_else(|| unreachable!("missing root analysis"));
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let imported_trait = analysis
        .imported_definitions
        .iter()
        .find(|definition| definition.name == "Show")
        .unwrap_or_else(|| unreachable!("missing imported trait definition"));
    assert_eq!(imported_trait.kind, DocumentSymbolKind::Trait);
    assert_eq!(imported_trait.path.as_deref(), Some("src/items.bsl"));
    assert_eq!(imported_trait.detail, "trait Show");

    let bound_offset = root_source.find("fn consume<T: Show>").unwrap() + "fn consume<T: ".len();
    let bound = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.span.start == bound_offset)
        .unwrap_or_else(|| unreachable!("missing bound trait occurrence"));
    assert_eq!(bound.name, "Show");
    assert_eq!(bound.target_path.as_deref(), Some("src/items.bsl"));
    assert_eq!(bound.target_kind, Some(DocumentSymbolKind::Trait));
    assert_eq!(bound.detail.as_deref(), Some("trait Show"));

    let projection_offset =
        root_source.find("value: T) -> T::Output").unwrap() + "value: T) -> T::".len();
    let projection = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.span.start == projection_offset)
        .unwrap_or_else(|| unreachable!("missing projection occurrence"));
    assert_eq!(projection.name, "Output");
    assert_eq!(projection.target_path.as_deref(), Some("src/items.bsl"));
    assert_eq!(
        projection.target_kind,
        Some(DocumentSymbolKind::AssociatedType)
    );
    assert_eq!(
        projection.detail.as_deref(),
        Some("associated type Show::Output")
    );

    let show_offset = root_source.find("let a = p.show();").unwrap() + "let a = p.".len();
    let show = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.span.start == show_offset)
        .unwrap_or_else(|| unreachable!("missing show occurrence"));
    assert_eq!(show.target_path.as_deref(), Some("src/items.bsl"));
    assert_eq!(show.target_kind, Some(DocumentSymbolKind::Function));
    assert_eq!(
        show.detail.as_deref(),
        Some("fn Point::show(self) -> Self::Output")
    );
    let twice_offset = root_source.find("let b = p.twice();").unwrap() + "let b = p.".len();
    let twice = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.span.start == twice_offset)
        .unwrap_or_else(|| unreachable!("missing twice occurrence"));
    assert_eq!(twice.target_path.as_deref(), Some("src/items.bsl"));
    assert_eq!(
        twice.detail.as_deref(),
        Some("fn Show::twice(self) -> Self::Output")
    );

    let help_offset = root_source.find("p.show(").unwrap() + "p.show(".len();
    let help = signature_help_in_graph(&graph, "src/main.bsl", help_offset, target)
        .unwrap_or_else(|| unreachable!("missing cross-module trait signature"));
    assert_eq!(help.label, "fn Point::show(self) -> Self::Output");
    assert_eq!(help.parameters, ["self"]);
}

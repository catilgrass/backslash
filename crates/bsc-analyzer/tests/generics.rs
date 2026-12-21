//! Analyzer, IR, backend, and document-query coverage for generic values.

use bsc_analyzer::{
    CompileOptions, DocumentSymbolKind, ProfileId, SourceFile, analyze_document,
    compile_files_to_ir_with_options, compile_files_with_options, compile_ir_files_with_options,
    compile_source_modules, signature_help,
};

const SOURCE: &str = "\
namespace genericpack;
use std.exe;
struct Pair<T> {
    left: T,
    right: T,
}
struct Tree<T> {
    value: T,
    children: Array<Tree<T>>,
}
enum Option<T> {
    None,
    Some,
}
impl<T> Pair<T> {
    fn new(left: T, right: T) -> Pair<T> {
        return Pair { left: left, right: right };
    }
    fn first(self) -> T {
        return self.left;
    }
    fn swapped(self) -> Pair<T> {
        return Pair { left: self.right, right: self.left };
    }
}
fn id<T>(value: T) -> T {
    return value;
}
fn make_pair<T>(left: T, right: T) -> Pair<T> {
    return Pair::new(left, right);
}
fn main() {
    let p: Pair<Int> = make_pair(1, 2);
    let q = p.swapped();
    let flag = id(true);
    let some: Option<Bool> = Option::Some;
    let tree: Tree<Int> = Tree { value: 1, children: [Tree { value: 2, children: [] }] };
    if q.left == 2 && q.right == 1 && flag && some == Option::Some && tree.children[0].value == 2 {
        tellraw(@a, \"generic\");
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
fn generic_values_compile_across_selectable_targets() {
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
fn generic_values_emit_storage_commands_and_roundtrip_through_ir() {
    let files = [source_file()];
    let direct = compile_files_with_options(&files, CompileOptions::default());
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let pack = direct.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let main = pack
        .files
        .iter()
        .find(|artifact| artifact.path == "data/genericpack/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main function"));
    assert!(
        main.contents
            .contains("data modify storage bs:__values/genericpack"),
        "{}",
        main.contents
    );
    assert!(
        main.contents
            .contains("run data get storage bs:__values/genericpack"),
        "{}",
        main.contents
    );
    assert!(
        main.contents.contains("execute if score "),
        "{}",
        main.contents
    );

    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("missing IR"));
    assert!(ir.contains("__bs_generic_"), "{ir}");
    assert!(ir.contains("__bs_method_new_"), "{ir}");
    assert!(ir.contains("type_struct(\"Pair<Int>\")"), "{ir}");
    assert!(ir.contains("struct_construct(\"Tree<Int>\""), "{ir}");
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
fn generic_modules_compile_and_keep_specializations_in_their_namespace() {
    let root = file(
        "main.bsl",
        "\
namespace app;
use std.exe;
use lib.util;
fn main() {
    let p: Pair<Int> = make_pair(1, 2);
    let flag = wrap(true);
    if p.left == 1 && flag.left {
        tellraw(@a, \"module generic\");
    };
}
",
    );
    let util = file(
        "util.bsl",
        "\
namespace lib;
export Pair;
export make_pair;
export wrap;
struct Pair<T> {
    left: T,
    right: T,
}
fn make_pair<T>(left: T, right: T) -> Pair<T> {
    return Pair { left: left, right: right };
}
fn wrap<T>(value: T) -> Pair<T> {
    return Pair { left: value, right: value };
}
",
    );
    let output = compile_source_modules(&root, &[util]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let has_generic_function = pack.files.iter().any(|artifact| {
        artifact.path.contains("data/lib/functions/") && artifact.path.contains("__bs_generic_")
    });
    assert!(
        has_generic_function,
        "missing module generic specialization"
    );
}

#[test]
fn document_queries_resolve_generic_symbols_types_and_signatures() {
    let source = "\
namespace genericdocs;
struct Pair<T> {
    left: T,
    right: T,
}
enum Option<T> {
    None,
    Some,
}
fn id<T>(value: T) -> T {
    return value;
}
impl<T> Pair<T> {
    fn new(left: T, right: T) -> Pair<T> {
        return Pair { left: left, right: right };
    }
    fn first(self) -> T {
        return self.left;
    }
}
fn main() {
    let p: Pair<Int> = Pair::new(1, 2);
    let v = p.left;
    let q = id(true);
    let o: Option<Int> = Option::None;
    let pair = Pair { left: 3, right: 4 };
}
";
    let analysis = analyze_document(source);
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
    assert_eq!(symbol("Pair").detail.as_deref(), Some("struct<T>"));
    assert_eq!(symbol("Option").detail.as_deref(), Some("enum<T>"));
    assert_eq!(symbol("id").detail.as_deref(), Some("<T>(value: T) -> T"));

    let definition = |name: &str| {
        analysis
            .definitions
            .iter()
            .find(|definition| definition.name == name)
            .unwrap_or_else(|| unreachable!("missing definition {name}"))
    };
    assert_eq!(definition("Pair").kind, DocumentSymbolKind::Struct);
    assert_eq!(definition("Pair").detail, "struct Pair<T>");
    assert_eq!(definition("Option").kind, DocumentSymbolKind::Enum);
    assert_eq!(definition("Option").detail, "enum Option<T>");
    assert_eq!(definition("id").detail, "fn id<T>(value: T) -> T");
    assert_eq!(
        definition("new").detail,
        "fn Pair<T>::new(left: T, right: T) -> Pair<T>"
    );

    let pair_offset = source.find("Pair<Int>").unwrap();
    assert_eq!(analysis.target_at(pair_offset).unwrap().name, "Pair");
    let option_offset = source.find("Option<Int>").unwrap();
    assert_eq!(analysis.target_at(option_offset).unwrap().name, "Option");
    let field_offset = source.find("p.left").unwrap() + "p.".len();
    assert_eq!(
        analysis.target_at(field_offset).unwrap().detail,
        "field left: T"
    );

    let help = signature_help(
        source,
        source.find("Pair::new(1, 2)").unwrap() + "Pair::new(".len(),
    )
    .unwrap_or_else(|| unreachable!("missing signature help"));
    assert_eq!(help.label, "fn Pair<T>::new(left: T, right: T) -> Pair<T>");
    let help = signature_help(source, source.find("id(true)").unwrap() + "id(".len())
        .unwrap_or_else(|| unreachable!("missing signature help"));
    assert_eq!(help.label, "fn id<T>(value: T) -> T");
    let _ = file("unused.bsl", "");
}

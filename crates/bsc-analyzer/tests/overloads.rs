//! Analyzer, IR, backend, and document-query coverage for overloads.

use bsc_analyzer::{
    CompileOptions, DocumentGraph, DocumentSymbolKind, DocumentTarget, ProfileId, SourceFile,
    analyze_document, analyze_document_in_graph, compile_files_to_ir_with_options,
    compile_files_with_options, compile_ir_files_with_options, compile_source_modules_with_options,
    signature_help_in_graph, signature_help_with_target,
};

const OVERLOAD_SOURCE: &str = "\
namespace overloads;
use std.exe;
pub fn value(input: Int) -> Int {
    return input;
}
pub fn value(input: Bool) -> Int {
    if input {
        return 1;
    }
    return 0;
}
pub fn only(input: Int) -> Int {
    return input;
}
fn local(input: Int) -> Int {
    return input + 1;
}
fn local(input: Bool) -> Int {
    if input {
        return 2;
    }
    return 0;
}
fn main() {
    let a = value(1);
    let b = value(true);
    let c = only(2);
    let d = local(3);
    let e = local(true);
    if a + b + c + d + e == 8 {
        tellraw(@a, \"overloads\");
    };
}
";

fn file(path: &str, source: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: source.to_owned(),
    }
}

#[test]
fn public_overloads_emit_suffixed_function_files_and_calls() {
    let files = [file("main.bsl", OVERLOAD_SOURCE)];
    let direct = compile_files_with_options(&files, CompileOptions::default());
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let pack = direct.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let public_paths: Vec<&str> = pack
        .files
        .iter()
        .map(|artifact| artifact.path.as_str())
        .filter(|path| {
            path.starts_with("data/overloads/functions/")
                && !path.contains("/__bs/")
                && !path.ends_with("/main.mcfunction")
        })
        .collect();
    assert_eq!(public_paths.len(), 3, "{public_paths:?}");
    assert!(
        public_paths
            .iter()
            .any(|path| path.ends_with("/only.mcfunction")),
        "{public_paths:?}"
    );
    for parameter in ["int", "bool"] {
        assert!(
            public_paths.iter().any(|path| {
                path.starts_with(&format!("data/overloads/functions/value__{parameter}_"))
                    && path.ends_with(".mcfunction")
            }),
            "{public_paths:?}"
        );
    }
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path == "data/overloads/functions/value.mcfunction"),
        "overloaded public functions must not keep the unsuffixed file"
    );
    let main = pack
        .files
        .iter()
        .find(|artifact| artifact.path == "data/overloads/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main function"));
    assert!(main.contents.contains("value__int_"), "{}", main.contents);
    assert!(main.contents.contains("value__bool_"), "{}", main.contents);
    assert!(
        !main.contents.contains("overloads:value\n"),
        "{}",
        main.contents
    );
    let public_artifact = pack
        .files
        .iter()
        .find(|artifact| {
            artifact
                .path
                .starts_with("data/overloads/functions/value__int_")
        })
        .unwrap_or_else(|| unreachable!("missing suffixed public function"));
    assert!(
        public_artifact.contents.contains("return 1")
            || public_artifact.contents.contains("return 0"),
        "unexpected public function body: {}",
        public_artifact.contents
    );

    let ir = compile_files_to_ir_with_options(&files, CompileOptions::default())
        .ir
        .unwrap_or_else(|| unreachable!("missing IR"));
    assert!(ir.contains("overload_group=\"value\""), "{ir}");
    assert!(ir.contains("overload_group=\"local\""), "{ir}");
    assert!(ir.contains("public_name=\"value__int_"), "{ir}");
    let rebuilt =
        compile_ir_files_with_options(&[file("main.bslir", &ir)], CompileOptions::default());
    assert!(rebuilt.diagnostics.is_empty(), "{:?}", rebuilt.diagnostics);
    assert_eq!(rebuilt.pack, Some(pack));
}

#[test]
fn public_overload_names_do_not_depend_on_declaration_order() {
    let forward = [file("main.bsl", OVERLOAD_SOURCE)];
    let reversed = [file(
        "main.bsl",
        "\
namespace overloads;
use std.exe;
pub fn value(input: Bool) -> Int {
    if input {
        return 1;
    }
    return 0;
}
pub fn value(input: Int) -> Int {
    return input;
}
pub fn only(input: Int) -> Int {
    return input;
}
fn local(input: Bool) -> Int {
    if input {
        return 2;
    }
    return 0;
}
fn local(input: Int) -> Int {
    return input + 1;
}
fn main() {
    let a = value(1);
    let b = value(true);
    let c = only(2);
    let d = local(3);
    let e = local(true);
    if a + b + c + d + e == 8 {
        tellraw(@a, \"overloads\");
    };
}
",
    )];
    let forward_pack = compile_files_with_options(&forward, CompileOptions::default())
        .pack
        .unwrap_or_else(|| unreachable!("missing pack"));
    let reversed_pack = compile_files_with_options(&reversed, CompileOptions::default())
        .pack
        .unwrap_or_else(|| unreachable!("missing pack"));
    let mut forward_names: Vec<&str> = forward_pack
        .files
        .iter()
        .map(|artifact| artifact.path.as_str())
        .filter(|path| path.contains("/value__"))
        .collect();
    let mut reversed_names: Vec<&str> = reversed_pack
        .files
        .iter()
        .map(|artifact| artifact.path.as_str())
        .filter(|path| path.contains("/value__"))
        .collect();
    forward_names.sort_unstable();
    reversed_names.sort_unstable();
    assert_eq!(forward_names.len(), 2);
    assert_eq!(forward_names, reversed_names);
}

#[test]
fn overloads_compile_across_selectable_targets() {
    let files = [file("main.bsl", OVERLOAD_SOURCE)];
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
            &files,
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

const DOCUMENT_SOURCE: &str = "\
namespace docs;
struct Counter {
    n: Int,
}
impl Counter {
    fn pick(self, value: Int) -> Int {
        return self.n + value;
    }
    fn pick(self, value: Bool) -> Int {
        if value {
            return self.n;
        }
        return 0;
    }
    fn make(value: Int) -> Counter {
        return Counter { n: value };
    }
    fn make(value: Bool) -> Counter {
        if value {
            return Counter { n: 1 };
        }
        return Counter { n: 0 };
    }
}
fn choose(input: Int) -> Int {
    return input;
}
fn choose(input: Bool) -> Int {
    if input {
        return 1;
    }
    return 0;
}
fn spread(input: Int) -> Int {
    return input;
}
fn spread(input: Int, flag: Bool) -> Int {
    if flag {
        return input;
    }
    return 0;
}
fn main() {
    let p = Counter::make(1);
    let q = Counter::make(true);
    let a = p.pick(2);
    let b = p.pick(true);
    let x = choose(1);
    let y = choose(true);
    let z = spread(1, true);
}
";

#[test]
fn document_queries_resolve_overloads_by_arity_and_argument_kind() {
    let analysis = analyze_document(DOCUMENT_SOURCE);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let count_name = |name: &str| {
        analysis
            .definitions
            .iter()
            .filter(|definition| definition.name == name)
            .count()
    };
    assert_eq!(count_name("choose"), 2);
    assert_eq!(count_name("spread"), 2);
    assert_eq!(count_name("pick"), 2);
    assert_eq!(count_name("make"), 2);
    let visible_offset = DOCUMENT_SOURCE.find("let x = choose(1)").unwrap();
    let visible_choose = analysis
        .visible_definitions(visible_offset)
        .into_iter()
        .filter(|definition| definition.name == "choose")
        .count();
    assert_eq!(visible_choose, 2);
    let definition_offset = DOCUMENT_SOURCE.find("fn pick(self, value: Bool)").unwrap();
    let visible_pick = analysis
        .visible_definitions(definition_offset)
        .into_iter()
        .filter(|definition| definition.name == "pick")
        .count();
    assert_eq!(visible_pick, 2);

    let choose_int = DOCUMENT_SOURCE.find("choose(1)").unwrap();
    let choose_bool = DOCUMENT_SOURCE.find("choose(true)").unwrap();
    let int_target = analysis
        .target_at(choose_int)
        .unwrap_or_else(|| unreachable!("missing Int overload target"));
    assert_eq!(int_target.kind, DocumentSymbolKind::Function);
    assert!(
        int_target.detail.contains("choose(input: Int)"),
        "{}",
        int_target.detail
    );
    let bool_target = analysis
        .target_at(choose_bool)
        .unwrap_or_else(|| unreachable!("missing Bool overload target"));
    assert!(
        bool_target.detail.contains("choose(input: Bool)"),
        "{}",
        bool_target.detail
    );
    assert_ne!(int_target.range, bool_target.range);

    let pick_int = DOCUMENT_SOURCE.find("pick(2)").unwrap();
    let pick_bool = DOCUMENT_SOURCE.find("pick(true)").unwrap();
    let pick_int_target = analysis
        .target_at(pick_int)
        .unwrap_or_else(|| unreachable!("missing Int method target"));
    assert!(
        pick_int_target
            .detail
            .contains("Counter::pick(self, value: Int)"),
        "{}",
        pick_int_target.detail
    );
    let pick_bool_target = analysis
        .target_at(pick_bool)
        .unwrap_or_else(|| unreachable!("missing Bool method target"));
    assert!(
        pick_bool_target
            .detail
            .contains("Counter::pick(self, value: Bool)"),
        "{}",
        pick_bool_target.detail
    );
    assert_ne!(pick_int_target.range, pick_bool_target.range);

    let make_int = DOCUMENT_SOURCE.find("Counter::make(1)").unwrap() + "Counter::".len();
    let make_bool = DOCUMENT_SOURCE.find("Counter::make(true)").unwrap() + "Counter::".len();
    let make_int_target = analysis
        .target_at(make_int)
        .unwrap_or_else(|| unreachable!("missing Int associated target"));
    assert!(
        make_int_target.detail.contains("Counter::make(value: Int)"),
        "{}",
        make_int_target.detail
    );
    let make_bool_target = analysis
        .target_at(make_bool)
        .unwrap_or_else(|| unreachable!("missing Bool associated target"));
    assert!(
        make_bool_target
            .detail
            .contains("Counter::make(value: Bool)"),
        "{}",
        make_bool_target.detail
    );
}

#[test]
fn signature_help_lists_overloads_and_selects_by_arity() {
    let target = DocumentTarget::resolve("1.20.1").unwrap();
    let offset = DOCUMENT_SOURCE.find("choose(1)").unwrap() + "choose(".len();
    let help = signature_help_with_target(DOCUMENT_SOURCE, offset, target)
        .unwrap_or_else(|| unreachable!("missing choose signature help"));
    assert_eq!(help.signatures.len(), 2, "{:?}", help.signatures);
    assert!(
        help.signatures
            .iter()
            .any(|signature| signature.label.contains("choose(input: Int)"))
    );
    assert!(
        help.signatures
            .iter()
            .any(|signature| signature.label.contains("choose(input: Bool)"))
    );
    assert_eq!(help.active_parameter, 0);

    let spread_offset = DOCUMENT_SOURCE.find("spread(1, true)").unwrap() + "spread(1, ".len();
    let spread_help = signature_help_with_target(DOCUMENT_SOURCE, spread_offset, target)
        .unwrap_or_else(|| unreachable!("missing spread signature help"));
    assert_eq!(
        spread_help.signatures.len(),
        2,
        "{:?}",
        spread_help.signatures
    );
    assert_eq!(spread_help.active_signature, 1);
    assert!(
        spread_help.label.contains("spread(input: Int, flag: Bool)"),
        "{}",
        spread_help.label
    );
    assert_eq!(spread_help.active_parameter, 1);

    let pick_offset = DOCUMENT_SOURCE.find("pick(true)").unwrap() + "pick(".len();
    let pick_help = signature_help_with_target(DOCUMENT_SOURCE, pick_offset, target)
        .unwrap_or_else(|| unreachable!("missing pick signature help"));
    assert_eq!(pick_help.signatures.len(), 2, "{:?}", pick_help.signatures);
    assert!(
        pick_help
            .signatures
            .iter()
            .any(|signature| signature.label.contains("Counter::pick(self, value: Int)"))
    );
    assert!(
        pick_help
            .signatures
            .iter()
            .any(|signature| signature.label.contains("Counter::pick(self, value: Bool)"))
    );
    assert_eq!(pick_help.active_parameter, 1);
}

#[test]
fn module_graph_queries_resolve_imported_overload_sets() {
    let root_source = "\
namespace app;
use app.util;
fn main() {
    let a = choose(1);
    let b = choose(true);
}
";
    let util_source = "\
namespace app;
export choose;
fn choose(input: Int) -> Int {
    return input;
}
fn choose(input: Bool) -> Int {
    if input {
        return 1;
    }
    return 0;
}
";
    let graph = DocumentGraph::new(
        file("src/main.bsl", root_source),
        vec![file("src/util.bsl", util_source)],
    );
    let target = DocumentTarget::resolve("1.20.1").unwrap();
    let analysis = analyze_document_in_graph(&graph, "src/main.bsl", target)
        .unwrap_or_else(|| unreachable!("missing root analysis"));
    assert_eq!(
        analysis
            .imported_definitions
            .iter()
            .filter(|definition| definition.name == "choose")
            .count(),
        2,
        "{:?}",
        analysis.imported_definitions
    );
    let int_call = root_source.find("choose(1)").unwrap();
    let bool_call = root_source.find("choose(true)").unwrap();
    let int_occ = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.name == "choose" && occurrence.span.start == int_call)
        .unwrap_or_else(|| unreachable!("missing Int call occurrence"));
    let bool_occ = analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.name == "choose" && occurrence.span.start == bool_call)
        .unwrap_or_else(|| unreachable!("missing Bool call occurrence"));
    assert_eq!(int_occ.target_path.as_deref(), Some("src/util.bsl"));
    assert_eq!(bool_occ.target_path.as_deref(), Some("src/util.bsl"));
    let int_span = int_occ.target.unwrap();
    let bool_span = bool_occ.target.unwrap();
    assert_ne!(int_span, bool_span);
    assert!(
        int_occ
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains("Int")
    );
    assert!(
        bool_occ
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains("Bool")
    );
    assert!(util_source[int_span.start..int_span.end].contains("choose"));
    assert!(util_source[bool_span.start..bool_span.end].contains("choose"));

    let offset = root_source.find("choose(1)").unwrap() + "choose(".len();
    let help = signature_help_in_graph(&graph, "src/main.bsl", offset, target)
        .unwrap_or_else(|| unreachable!("missing imported signature help"));
    assert_eq!(help.signatures.len(), 2, "{:?}", help.signatures);
    assert!(
        help.signatures
            .iter()
            .any(|signature| signature.label.contains("choose(input: Int)"))
    );
    assert!(
        help.signatures
            .iter()
            .any(|signature| signature.label.contains("choose(input: Bool)"))
    );
}

#[test]
fn document_queries_map_public_overload_names() {
    let analysis = analyze_document(OVERLOAD_SOURCE);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    let files = [file("main.bsl", OVERLOAD_SOURCE)];
    let pack = compile_files_with_options(&files, CompileOptions::default())
        .pack
        .unwrap_or_else(|| unreachable!("missing pack"));
    let public_file = |prefix: &str| {
        pack.files
            .iter()
            .find_map(|artifact| {
                let name = artifact.path.strip_prefix("data/overloads/functions/")?;
                let name = name.strip_suffix(".mcfunction")?;
                name.starts_with(prefix).then(|| name.to_owned())
            })
            .unwrap_or_else(|| unreachable!("missing public function {prefix}"))
    };
    let value_int = public_file("value__int_");
    let value_bool = public_file("value__bool_");
    let detail = |name: &str, parameter: &str| {
        analysis
            .definitions
            .iter()
            .find(|definition| definition.name == name && definition.detail.contains(parameter))
            .map_or_else(
                || unreachable!("missing definition {name} {parameter}"),
                |definition| definition.detail.clone(),
            )
    };
    let int_detail = detail("value", "input: Int");
    assert!(
        int_detail.contains(&format!("[public: overloads:{value_int}]")),
        "{int_detail}"
    );
    let bool_detail = detail("value", "input: Bool");
    assert!(
        bool_detail.contains(&format!("[public: overloads:{value_bool}]")),
        "{bool_detail}"
    );
    let only_detail = detail("only", "input: Int");
    assert!(
        only_detail.contains("[public: overloads:only]"),
        "{only_detail}"
    );
    let local_detail = detail("local", "input: Int");
    assert!(!local_detail.contains("[public:"), "{local_detail}");
    let call_offset = OVERLOAD_SOURCE.find("value(true)").unwrap();
    let call_target = analysis
        .target_at(call_offset)
        .unwrap_or_else(|| unreachable!("missing public overload call target"));
    assert!(
        call_target
            .detail
            .contains(&format!("[public: overloads:{value_bool}]")),
        "{}",
        call_target.detail
    );
}

#[test]
#[allow(clippy::too_many_lines)]
fn module_graph_queries_map_public_names_with_resolved_types() {
    let root_source = "\
namespace app;
use app.util;
use lib.types;
pub fn top(input: Point) -> Int {
    return input.x;
}
pub fn top(input: Int) -> Int {
    return input;
}
pub fn single(input: Point) -> Int {
    return input.x;
}
fn single(input: Int) -> Int {
    return input;
}
fn main() {
    let a = top(Point { x: 1 });
    let b = top(2);
    let c = single(Point { x: 3 });
    let d = helper(1);
    let e = helper(true);
    let f = single(4);
}
";
    let util_source = "\
namespace app;
export helper;
struct Box<T> {
    value: T,
}
pub fn helper(input: Int) -> Int {
    return input;
}
pub fn helper(input: Bool) -> Int {
    if input {
        return 1;
    }
    return 0;
}
pub fn helper(input: Box<Int>) -> Int {
    return input.value;
}
";
    let types_source = "\
namespace lib;
export Point;
struct Point {
    x: Int,
}
";
    let graph = DocumentGraph::new(
        file("src/main.bsl", root_source),
        vec![
            file("src/util.bsl", util_source),
            file("src/types.bsl", types_source),
        ],
    );
    let target = DocumentTarget::resolve("1.20.1").unwrap();
    let output = compile_source_modules_with_options(
        graph.root(),
        graph.includes(),
        CompileOptions {
            profile: target.profile(),
            target_version: Some(target.version()),
            ..CompileOptions::default()
        },
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let public_file = |prefix: &str| {
        pack.files
            .iter()
            .find_map(|artifact| {
                let name = artifact.path.strip_prefix("data/app/functions/")?;
                let name = name.strip_suffix(".mcfunction")?;
                name.starts_with(prefix).then(|| name.to_owned())
            })
            .unwrap_or_else(|| unreachable!("missing public function {prefix}"))
    };
    let top_point = public_file("top__s_point_");
    let top_int = public_file("top__int_");
    let helper_int = public_file("helper__int_");
    let helper_bool = public_file("helper__bool_");
    let helper_box = public_file("helper__s_box_int_");
    assert_eq!(public_file("single"), "single");
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.contains("single__")),
        "single public name should not be suffixed"
    );

    let root_analysis = analyze_document_in_graph(&graph, "src/main.bsl", target)
        .unwrap_or_else(|| unreachable!("missing root analysis"));
    let root_detail = |name: &str, parameter: &str| {
        root_analysis
            .definitions
            .iter()
            .find(|definition| definition.name == name && definition.detail.contains(parameter))
            .map_or_else(
                || unreachable!("missing root definition {name} {parameter}"),
                |definition| definition.detail.clone(),
            )
    };
    assert!(
        root_detail("top", "input: Point").contains(&format!("[public: app:{top_point}]")),
        "{}",
        root_detail("top", "input: Point")
    );
    assert!(
        root_detail("top", "input: Int").contains(&format!("[public: app:{top_int}]")),
        "{}",
        root_detail("top", "input: Int")
    );
    assert!(
        root_detail("single", "input: Point").contains("[public: app:single]"),
        "{}",
        root_detail("single", "input: Point")
    );
    let imported_detail = |parameter: &str| {
        root_analysis
            .imported_definitions
            .iter()
            .find(|definition| definition.name == "helper" && definition.detail.contains(parameter))
            .map_or_else(
                || unreachable!("missing imported helper {parameter}"),
                |definition| definition.detail.clone(),
            )
    };
    assert!(
        imported_detail("input: Int").contains(&format!("[public: app:{helper_int}]")),
        "{}",
        imported_detail("input: Int")
    );
    assert!(
        imported_detail("input: Bool").contains(&format!("[public: app:{helper_bool}]")),
        "{}",
        imported_detail("input: Bool")
    );
    assert!(
        imported_detail("input: Box<Int>").contains(&format!("[public: app:{helper_box}]")),
        "{}",
        imported_detail("input: Box<Int>")
    );
    let call_offset = root_source.find("helper(true)").unwrap();
    let call_occurrence = root_analysis
        .occurrences
        .iter()
        .find(|occurrence| occurrence.name == "helper" && occurrence.span.start == call_offset)
        .unwrap_or_else(|| unreachable!("missing helper call occurrence"));
    assert!(
        call_occurrence
            .detail
            .as_deref()
            .unwrap_or_default()
            .contains(&format!("[public: app:{helper_bool}]")),
        "{:?}",
        call_occurrence.detail
    );

    let util_analysis = analyze_document_in_graph(&graph, "src/util.bsl", target)
        .unwrap_or_else(|| unreachable!("missing util analysis"));
    for (parameter, expected) in [
        ("input: Int", helper_int.as_str()),
        ("input: Bool", helper_bool.as_str()),
        ("input: Box<Int>", helper_box.as_str()),
    ] {
        let detail = util_analysis
            .definitions
            .iter()
            .find(|definition| definition.name == "helper" && definition.detail.contains(parameter))
            .map_or_else(
                || unreachable!("missing util helper {parameter}"),
                |definition| definition.detail.clone(),
            );
        assert!(
            detail.contains(&format!("[public: app:{expected}]")),
            "{detail}"
        );
    }
}

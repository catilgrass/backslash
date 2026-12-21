//! Struct declaration, value, field, and comparison tests.

use lang_frontend::link::link_modules;
use lang_frontend::modules::ModuleSource;
use lang_frontend::{ProfileId, analyze_source, codes};

fn source(path: &str, text: &str) -> ModuleSource {
    ModuleSource {
        path: path.to_owned(),
        source: text.to_owned(),
    }
}

fn codes_for(text: &str) -> Vec<&'static str> {
    analyze_source(text)
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

fn assert_ok(text: &str) {
    let result = analyze_source(text);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result.analyzed.is_some());
}

#[test]
fn struct_literals_fields_copies_and_comparisons_compile() {
    assert_ok(
        "\
namespace structs;
struct Point {
    x: Int,
    y: Int,
}
struct Pair {
    left: Point,
    right: Point,
    aligned: Bool,
}
fn main() {
    let p: Point = Point { x: 1, y: 2, };
    let q = p;
    let pair = Pair { left: p, right: q, aligned: true };
    q.x = 5;
    pair.left.y = 3;
    pair.right = p;
    let sum = pair.left.x + pair.right.y + q.x;
    let same = p == Point { x: 1, y: 2 };
    let different = p != q;
    let flag = same && different && pair.left == p && pair.aligned;
    if flag {
        let nested = p.x == 1 && !pair.aligned;
    };
}
",
    );
}

#[test]
fn recursive_structs_through_arrays_compile() {
    assert_ok(
        "\
namespace recursive;
struct Tree {
    children: Array<Tree>,
    value: Int,
}
struct Forest {
    trees: Array<Tree>,
}
fn main() {
    let leaf = Tree { children: [], value: 1 };
    let middle = Tree { children: [leaf], value: 2 };
    let root = Tree { children: [middle, leaf], value: 3 };
    let copy = root;
    copy.children[0] = Tree { children: [], value: 4 };
    let same = root == Tree { children: [middle, leaf], value: 3 };
    let different = copy != root;
    let deep = root != Tree { children: [Tree { children: [leaf], value: 9 }, leaf], value: 3 };
    let first = root.children[0];
    let grand = first.children[0];
    let ok = same && different && deep && first.value == 2 && grand.value == 1;
    let forest = Forest { trees: [root, copy] };
    let same_forest = forest == Forest { trees: [root, copy] };
}
",
    );
    assert_ok(
        "\
namespace mutual;
struct A {
    b: B,
    value: Int,
}
struct B {
    items: Array<A>,
}
fn main() {
    let a = A { b: B { items: [] }, value: 1 };
    let b = B { items: [a] };
    let same = b == B { items: [a] };
    let changed = b != B { items: [] };
}
",
    );
}

#[test]
fn invalid_struct_declarations_are_rejected() {
    assert!(
        codes_for("namespace s; struct Point { x: Int, x: Int } fn main() {}\n")
            .contains(&codes::DUPLICATE_VARIABLE)
    );
    assert!(
        codes_for("namespace s; struct Point { x: Int } struct Point { y: Int } fn main() {}\n")
            .contains(&codes::DUPLICATE_CONSTANT)
    );
    assert!(
        codes_for("namespace s; enum Kind { A } struct Kind { x: Int } fn main() {}\n")
            .contains(&codes::DUPLICATE_CONSTANT)
    );
    assert!(
        codes_for("namespace s; struct Int { x: Int } fn main() {}\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; struct Empty {} fn main() {}\n").contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; struct Missing { value: Unknown } fn main() {}\n")
            .contains(&codes::UNKNOWN_NAME)
    );
    assert!(
        codes_for("namespace s; struct Node { next: Node } fn main() {}\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(
            "namespace s; struct Left { right: Right } struct Right { left: Left } fn main() {}\n"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
}

#[test]
fn invalid_struct_literals_and_field_access_are_rejected() {
    let point = "namespace s; struct Point { x: Int, y: Bool } ";
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: 1 }}; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: 1, y: true, z: 2 }}; }}\n"
        ))
        .contains(&codes::UNKNOWN_NAME)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: 1, x: 2, y: true }}; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: true, y: true }}; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!("{point}fn main() {{ let p: Point = 1; }}\n"))
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: 1, y: true }}; let n = p + 1; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: 1, y: true }}; let n = p.z; }}\n"
        ))
        .contains(&codes::UNKNOWN_NAME)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: 1, y: true }}; let n = p.x.y; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: 1, y: true }}; let n = p < p; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: 1, y: true }}; let n = p == 1; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: 1, y: true }}; p.x = true; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: 1, y: true }}; p.z = 1; }}\n"
        ))
        .contains(&codes::UNKNOWN_NAME)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let value = 1; value.x = 2; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let value = 1; let n = value.x; }}\n"
        ))
        .contains(&codes::UNKNOWN_NAME)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point {{ x: 1, y: true }}; if p {{ }} }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
}

#[test]
fn struct_values_are_not_compile_time_constants() {
    let result = analyze_source(
        "namespace s; struct Point { x: Int } const ORIGIN = Point { x: 0 }; fn main() {}\n",
    );
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::INVALID_ARGUMENT)
    );
}

#[test]
fn struct_types_export_import_and_link_across_modules() {
    let root = source(
        "main.bsl",
        "\
namespace app;
use lib.types;
fn main() {
    let p: Point = Point { x: 1, y: 2 };
    let q: lib.types.Point = lib.types.Point { x: 3, y: 4 };
    let same = p != q;
}
",
    );
    let types = source(
        "types.bsl",
        "\
namespace lib;
export Point;
struct Point { x: Int, y: Int }
",
    );
    let link = link_modules("1.20.1", &root, &[types]);
    assert!(link.diagnostics.is_empty(), "{:?}", link.diagnostics);
    let linked = link.linked.unwrap_or_else(|| unreachable!("missing link"));
    let analysis =
        analyze_linked_with_profile_for_test(&linked.program, linked.declaration_imports);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    assert!(analysis.analyzed.is_some());
}

#[test]
fn struct_type_import_conflicts_and_unexported_structs_are_rejected() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse lib.first;\nuse lib.second;\nfn main() {}\n",
    );
    let first = source(
        "first.bsl",
        "namespace lib;\nexport Shared;\nstruct Shared { value: Int }\n",
    );
    let second = source(
        "second.bsl",
        "namespace lib;\nexport Shared;\nstruct Shared { other: Int }\n",
    );
    let link = link_modules("1.20.1", &root, &[first, second]);
    assert!(
        link.diagnostics
            .iter()
            .any(|item| item.diagnostic.code == codes::IMPORT_CONFLICT)
    );

    let hidden_root = source(
        "main.bsl",
        "namespace app;\nuse lib.util;\nfn main() { let p = Secret { value: 1 }; }\n",
    );
    let hidden = source("util.bsl", "namespace lib;\nstruct Secret { value: Int }\n");
    let link = link_modules("1.20.1", &hidden_root, &[hidden]);
    assert!(link.diagnostics.is_empty(), "{:?}", link.diagnostics);
    let linked = link.linked.unwrap_or_else(|| unreachable!("missing link"));
    let analysis =
        analyze_linked_with_profile_for_test(&linked.program, linked.declaration_imports);
    assert!(
        analysis
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::UNKNOWN_NAME)
    );
}

fn analyze_linked_with_profile_for_test(
    program: &lang_frontend::Program,
    imports: lang_frontend::DeclarationImports,
) -> lang_frontend::AnalyzeOutput {
    lang_frontend::analyze_linked_with_profile(program, ProfileId::V1_20_1, imports)
}

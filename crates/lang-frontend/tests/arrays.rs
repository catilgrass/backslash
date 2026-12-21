//! Array declaration, value, index, method, and comparison tests.

use lang_frontend::link::link_modules;
use lang_frontend::modules::ModuleSource;
use lang_frontend::{ProfileId, analyze_source, codes, lex, parse};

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
fn array_literals_indexing_methods_and_struct_fields_compile() {
    assert_ok(
        "\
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
    let values: Array<Int> = [1, 2, 3];
    let empty: Array<Int> = [];
    let nested: Array<Array<Int>> = [[1, 2], [3, 4, 5]];
    let pushed = values.push(4);
    let joined = pushed.concat([5, 6]);
    let removed = joined.remove(1);
    let count = removed.len();
    let first = removed[0];
    removed[0] = 9;
    values[2] = first + count;
    let cell = nested[1][2];
    let row = nested[0];
    let row_len = row.len();
    let p = Point { x: 1, y: 2 };
    let q = Point { x: 3, y: 4 };
    let bag = Bag { points: [p, q], tags: [10, 20] };
    let copy = bag;
    copy.points[1] = Point { x: 30, y: 40 };
    copy.tags[0] = 11;
    let point_x = copy.points[1].x;
    let same_array = removed == [1, 3, 4, 5, 6];
    let different_array = removed != joined;
    let same_bag = bag == Bag { points: [p, q], tags: [10, 20] };
    let different_bag = copy != bag;
    let extra = bag.points.push(Point { x: 5, y: 6 });
    let extra_ok = extra.len() == 3 && extra[2].y == 6;
    let sum = 0;
    let index = 0;
    while index < removed.len() {
        sum = sum + removed[index];
        index = index + 1;
    };
    if same_array && different_array && same_bag && different_bag && extra_ok && cell == 5 && row_len == 2 && empty.len() == 0 {
        let flag = point_x == 30 && sum == 19;
    };
}
",
    );
}

#[test]
fn invalid_array_operations_are_rejected() {
    let point = "namespace s; struct Point { x: Int, y: Int } struct Bag { values: Array<Int> } ";
    assert!(
        codes_for("namespace s; fn main() { let values = []; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; fn main() { let x = 1; let values = [x, true]; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; fn main() { let x = 1; let y = x[0]; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; fn main() { let values = [1, 2]; let y = values[true]; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; fn main() { let values = [1, 2]; let y = values[0][0]; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; fn main() { let values = [1, 2]; let y = values.push(true); }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(
            "namespace s; fn main() { let values = [1, 2]; let y = values.concat([true]); }\n"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; fn main() { let values = [1, 2]; let y = values.remove(true); }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; fn main() { let values = [1, 2]; let y = values.len(1); }\n")
            .contains(&codes::INVALID_CALL)
    );
    assert!(
        codes_for("namespace s; fn main() { let values = [1, 2]; let y = values.clear(); }\n")
            .contains(&codes::UNKNOWN_CALL)
    );
    assert!(
        codes_for("namespace s; fn main() { let values = [1, 2]; let y = values < values; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; fn main() { let values = [1, 2]; values[0] = true; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; fn main() { let value = 1; value[0] = 2; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; fn main() { let values = [1, 2]; values[0][1] = 2; }\n")
            .contains(&codes::SYNTAX)
    );
    assert_eq!(
        codes_for("namespace s; fn main() { let values: Array<Int> = [1]; }\n"),
        Vec::<&'static str>::new()
    );
    assert!(
        codes_for("namespace s; fn main() { let values: Array = [1]; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let bag = Bag {{ values: [1] }}; let n = bag.values.len; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let values = [Point {{ x: 1, y: 2 }}, 1]; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let values: Array<Point> = [Point {{ x: 1, y: 2 }}]; values[0] = 1; }}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let values = [Point {{ x: 1, y: 2 }}]; values[0].x = 5; }}\n"
        ))
        .contains(&codes::SYNTAX)
    );
}

#[test]
fn recursive_structs_through_arrays_compile_and_direct_recursion_is_rejected() {
    let result =
        analyze_source("namespace s; struct Tree { children: Array<Tree> } fn main() {}\n");
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result.analyzed.is_some());
    let direct = analyze_source("namespace s; struct Node { next: Node } fn main() {}\n");
    assert!(
        direct
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::INVALID_ARGUMENT)
    );
}

#[test]
fn array_types_export_import_and_link_across_modules() {
    let root = source(
        "main.bsl",
        "\
namespace app;
use lib.types;
fn main() {
    let p: Point = Point { x: 1, y: 2 };
    let points: Array<Point> = [p];
    let qualified: Array<lib.types.Point> = [lib.types.Point { x: 3, y: 4 }];
    let bag: Bag = Bag { points: points, tags: [1, 2] };
    let first = points[0].x + qualified[0].y;
    let same = bag == Bag { points: qualified, tags: [1, 2] };
}
",
    );
    let types = source(
        "types.bsl",
        "\
namespace lib;
export Point;
export Bag;
struct Point { x: Int, y: Int }
struct Bag { points: Array<Point>, tags: Array<Int> }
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
fn array_type_imports_report_conflicts_and_unexported_structs() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse lib.first;\nuse lib.second;\nfn main() {}\n",
    );
    let first = source(
        "first.bsl",
        "namespace lib;\nexport Point;\nstruct Point { x: Int }\n",
    );
    let second = source(
        "second.bsl",
        "namespace lib;\nexport Point;\nstruct Point { y: Int }\n",
    );
    let link = link_modules("1.20.1", &root, &[first, second]);
    assert!(
        link.diagnostics
            .iter()
            .any(|item| item.diagnostic.code == codes::IMPORT_CONFLICT)
    );

    let hidden_root = source(
        "main.bsl",
        "namespace app;\nuse lib.util;\nfn main() { let values: Array<Secret> = [Secret { value: 1 }]; }\n",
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

#[test]
fn call_arguments_and_const_initializers_keep_nbt_bracket_syntax() {
    let lexed = lex("namespace s; fn main() { const VALUES = [1, 2]; }");
    let parsed = parse(&lexed.tokens);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let body = &parsed.program.functions[0].body.statements;
    let lang_frontend::ast::Stmt::Const(declaration) = &body[0] else {
        unreachable!("missing const declaration");
    };
    assert!(matches!(
        declaration.value,
        lang_frontend::ast::ConstExpr::Nbt(_)
    ));

    let lexed = lex("namespace s; fn main() { helper([1, 2]); }");
    let parsed = parse(&lexed.tokens);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let body = &parsed.program.functions[0].body.statements;
    let lang_frontend::ast::Stmt::Call(statement) = &body[0] else {
        unreachable!("missing call statement");
    };
    assert!(matches!(
        statement.args[0].value,
        lang_frontend::ast::CallArgValue::Nbt(_)
    ));
}

fn analyze_linked_with_profile_for_test(
    program: &lang_frontend::Program,
    imports: lang_frontend::DeclarationImports,
) -> lang_frontend::AnalyzeOutput {
    lang_frontend::analyze_linked_with_profile(program, ProfileId::V1_20_1, imports)
}

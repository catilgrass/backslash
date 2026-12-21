//! Compile-time struct and array constant evaluation tests.

use lang_frontend::link::link_modules;
use lang_frontend::modules::ModuleSource;
use lang_frontend::{
    AnalyzedIntExpr, AnalyzedStmt, ProfileId, analyze_linked_with_profile, analyze_source, codes,
};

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

fn literal_let(analyzed: Option<&lang_frontend::AnalyzedProgram>, index: usize) -> i32 {
    let analyzed = analyzed.unwrap_or_else(|| unreachable!("missing analyzed program"));
    let main = analyzed.main_function();
    let AnalyzedStmt::Let { value, .. } = &main.statements[index] else {
        unreachable!("expected a scalar let at {index}");
    };
    let AnalyzedIntExpr::Literal(value) = value else {
        unreachable!("expected a folded literal at {index}, got {value:?}");
    };
    *value
}

#[test]
fn compile_time_struct_and_array_values_fold() {
    let result = analyze_source(
        "\
namespace consts;
struct Point { x: Int, y: Bool }
struct Bag { points: Array<Point>, tags: Array<Int> }
struct Tree { children: Array<Tree>, value: Int }

const ORIGIN = Point { x: 3, y: false };
const POINTS: Array<Point> = [Point { x: 1, y: true }, Point { x: 2, y: false }];
const TAGS: Array<Int> = [3, 1, 4];
const PUSHED: Array<Int> = TAGS.push(9);
const JOINED: Array<Int> = PUSHED.concat([2, 6]);
const REMOVED: Array<Int> = JOINED.remove(1);
const FIRST_X = REMOVED[0];
const LEN = REMOVED.len();
const POINT_Y = POINTS[0].y;
const CANDIDATE = Bag { points: POINTS, tags: REMOVED };
const SAME_BAG: Bool = CANDIDATE == Bag { points: POINTS, tags: REMOVED };
const DIFFERENT_BAG = CANDIDATE != Bag { points: POINTS, tags: PUSHED };
const TREE: Tree = Tree { children: [Tree { children: [], value: 2 }], value: 5 };
const TREE_OK: Bool = TREE.value == 5 && TREE.children.len() == 1 && TREE.children[0].value == 2;
const TREE_SAME = TREE == Tree { children: [Tree { children: [], value: 2 }], value: 5 };
const TOTAL = ORIGIN.x + FIRST_X + LEN + POINTS[1].x + POINT_Y as Int;
fn main() {
    let total = TOTAL;
    let same = SAME_BAG;
    let different = DIFFERENT_BAG;
    let tree_ok = TREE_OK;
    let tree_same = TREE_SAME;
    let direct = ORIGIN.x;
}
",
    );
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(literal_let(result.analyzed.as_ref(), 0), 14);
    assert_eq!(literal_let(result.analyzed.as_ref(), 1), 1);
    assert_eq!(literal_let(result.analyzed.as_ref(), 2), 1);
    assert_eq!(literal_let(result.analyzed.as_ref(), 3), 1);
    assert_eq!(literal_let(result.analyzed.as_ref(), 4), 1);
    assert_eq!(literal_let(result.analyzed.as_ref(), 5), 3);
}

#[test]
fn compile_time_constants_work_in_locals_and_template_arguments() {
    let result = analyze_source(
        "\
namespace constanttemplates;
struct Point { x: Int }
fn scaled(value: Int, factor: const Int) -> Int {
    return value * factor;
}
const ORIGIN = Point { x: 7 };
const VALUES: Array<Int> = [2, 5, 8];
fn main() {
    const LOCAL = Point { x: 4 };
    const LOCAL_X = LOCAL.x;
    const PROFILE_TOTAL: Int = ORIGIN.x + LOCAL_X + VALUES.len();
    let from_constant = scaled(1, PROFILE_TOTAL);
    let from_index = scaled(1, VALUES[1]);
    let from_method = scaled(1, VALUES.push(4).len());
}
",
    );
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result.analyzed.is_some());
}

#[test]
fn invalid_compile_time_aggregate_operations_are_rejected() {
    let point = "namespace s; struct Point { x: Int, y: Bool } ";
    for invalid in [
        format!("{point}const P: Point = 1; fn main() {{}}\n"),
        format!("{point}const P = Point {{ x: true, y: true }}; fn main() {{}}\n"),
        format!("{point}const P = Point {{ x: 1, x: 2, y: true }}; fn main() {{}}\n"),
        format!("{point}const P = Point {{ x: 1 }}; fn main() {{}}\n"),
        format!("{point}const P = Point {{ x: 1, y: true }}; const N = P.z; fn main() {{}}\n"),
        format!("{point}const P = Point {{ x: 1, y: true }}; fn main() {{ let p = P; }}\n"),
        "namespace s; const A: Array<Int> = [1, true]; fn main() {}\n".to_owned(),
        "namespace s; const A: Array<Int> = [1]; const X = A[5]; fn main() {}\n".to_owned(),
        "namespace s; const A: Array<Int> = [1]; const X = A[-1]; fn main() {}\n".to_owned(),
        "namespace s; const A: Array<Int> = [1]; const X = A.remove(5); fn main() {}\n".to_owned(),
        "namespace s; const A: Array<Int> = [1]; const X = A.remove(true); fn main() {}\n"
            .to_owned(),
        "namespace s; const A: Array<Int> = [1]; const X = A.push(true); fn main() {}\n".to_owned(),
        "namespace s; const A: Array<Int> = [1]; const X = A.concat([true]); fn main() {}\n"
            .to_owned(),
        "namespace s; const A: Array<Int> = [1]; const X = A.len(1); fn main() {}\n".to_owned(),
        "namespace s; const A: Array<Int> = [1]; const X = A[0].clear(); fn main() {}\n".to_owned(),
        "namespace s; const A: Array<Int> = [1]; const X = A < A; fn main() {}\n".to_owned(),
        "namespace s; const A: Array<Int> = [1]; const B: Bool = A == 1; fn main() {}\n".to_owned(),
        "namespace s; const N: Int = true; fn main() {}\n".to_owned(),
        "namespace s; const A = B; const B = A; fn main() {}\n".to_owned(),
    ] {
        assert!(
            !codes_for(&invalid).is_empty(),
            "expected diagnostics for `{invalid}`"
        );
    }
    assert!(
        codes_for("namespace s; const A: Array<Int> = [1]; const X = A[5]; fn main() {}\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace s; const A: Array<Int> = [1]; const X = A[0].clear(); fn main() {}\n")
            .contains(&codes::UNKNOWN_CALL)
    );
    assert!(
        codes_for("namespace s; const A: Array<Int> = [1]; const X = A.len(1); fn main() {}\n")
            .contains(&codes::INVALID_CALL)
    );
    assert!(
        codes_for("namespace s; struct Point { x: Int } const P = Point { x: 1 }; const N = P.z; fn main() {}\n")
            .contains(&codes::UNKNOWN_NAME)
    );
    assert!(
        codes_for("namespace s; const A = B; const B = A; fn main() {}\n")
            .contains(&codes::CONSTANT_CYCLE)
    );
    assert_eq!(
        codes_for("namespace s; const A: Array<Int> = []; fn main() {}\n"),
        Vec::<&'static str>::new()
    );
}

#[test]
fn module_const_aggregate_annotations_link_across_modules() {
    let root = source(
        "main.bsl",
        "\
namespace app;
use lib.types;
const PATTERN: Array<lib.types.Point> = [lib.types.Point { x: 1, y: 2 }];
const TOTAL: Int = PATTERN[0].x + PATTERN[0].y + PATTERN.len();
fn main() {
    let total = TOTAL;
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
    let analysis = analyze_linked_with_profile(
        &linked.program,
        ProfileId::V1_20_1,
        linked.declaration_imports,
    );
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    assert_eq!(literal_let(analysis.analyzed.as_ref(), 0), 4);
}

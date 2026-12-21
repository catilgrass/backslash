//! Generic type, function, and method tests.

use lang_frontend::link::link_modules;
use lang_frontend::modules::ModuleSource;
use lang_frontend::{analyze_linked, analyze_source, codes};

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

fn assert_ok(text: &str) -> lang_frontend::SourceAnalysis {
    let result = analyze_source(text);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result.analyzed.is_some());
    result
}

#[test]
fn generic_functions_structs_and_inference_compile() {
    let result = assert_ok(
        "\
namespace generics;
struct Pair<T> {
    left: T,
    right: T,
}
fn id<T>(value: T) -> T {
    return value;
}
fn make_pair<T>(left: T, right: T) -> Pair<T> {
    return Pair::new(left, right);
}
fn empty<T>() -> Array<T> {
    return [];
}
fn swap<T>(pair: Pair<T>) -> Pair<T> {
    return Pair { left: pair.right, right: pair.left };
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
    let a: Int = id(1);
    let b = id::<Bool>(true);
    let p: Pair<Int> = make_pair(2, 3);
    let explicit = Pair::<Int>::new(4, 5);
    let inferred = Pair { left: 6, right: 7 };
    let swapped = swap(p);
    let none_array: Array<Int> = empty();
    let first = explicit.first();
    let with_pair: Pair<Bool> = Pair { left: b, right: true };
    if a == 1 && b && swapped.left == 3 && first == 4 && none_array.len() == 0 && with_pair.left {
        let ok = 1;
    };
}
",
    );
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let generic_functions: Vec<&str> = analyzed
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .filter(|name| name.contains("__bs_generic_"))
        .collect();
    assert!(generic_functions.len() >= 4, "{generic_functions:?}");
    let method_specializations: Vec<&str> = analyzed
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .filter(|name| name.contains("__bs_method_new_") || name.contains("__bs_method_first_"))
        .collect();
    assert!(
        method_specializations.len() >= 2,
        "{method_specializations:?}"
    );
}

#[test]
fn generic_enums_methods_and_concrete_instance_impls_compile() {
    assert_ok(
        "\
namespace generics;
enum Option<T> {
    None,
    Some,
}
struct Box<T> {
    value: T,
}
struct Point {
    x: Int,
    y: Int,
}
impl<T> Option<T> {
    fn is_some(self) -> Bool {
        return self == Option::Some;
    }
    fn make() -> Option<T> {
        return Option::Some;
    }
}
impl Box<Int> {
    fn doubled(self) -> Box<Int> {
        return Box { value: self.value * 2 };
    }
    fn map<U>(self, value: U) -> Box<U> {
        return Box { value: value };
    }
}
impl Point {
    fn wrap<U>(self, value: U) -> Box<U> {
        return Box { value: value };
    }
    fn origin() -> Point {
        return Point { x: 0, y: 0 };
    }
}
fn main() {
    let some: Option<Int> = Option::Some;
    let none: Option<Bool> = Option::<Bool>::None;
    let made: Option<Int> = Option::make();
    let boxed = Box { value: 3 };
    let doubled = boxed.doubled();
    let mapped = boxed.map(true);
    let point = Point::origin();
    let wrapped = point.wrap(9);
    if some.is_some() && !none.is_some() && made == Option::<Int>::Some
        && doubled.value == 6 && mapped.value && wrapped.value == 9
    {
        let ok = 1;
    };
}
",
    );
}

#[test]
fn generic_methods_specialize_per_type_argument() {
    let result = assert_ok(
        "\
namespace generics;
struct Box<T> {
    value: T,
}
struct Point {
    x: Int,
}
impl Point {
    fn wrap<U>(self, value: U) -> Box<U> {
        return Box { value: value };
    }
}
fn main() {
    let p = Point { x: 1 };
    let a = p.wrap(2);
    let b = p.wrap(true);
    if a.value == 2 && b.value {
        let ok = 1;
    };
}
",
    );
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let wraps = analyzed
        .functions
        .iter()
        .filter(|function| function.name.contains("__bs_method_wrap_"))
        .count();
    assert_eq!(
        wraps,
        2,
        "{:?}",
        analyzed
            .functions
            .iter()
            .map(|f| &f.name)
            .collect::<Vec<_>>()
    );
}

#[test]
fn generic_recursive_structs_through_arrays_compile() {
    assert_ok(
        "\
namespace generics;
struct Tree<T> {
    value: T,
    children: Array<Tree<T>>,
}
fn pair_tree<T>(value: T, child: T) -> Tree<T> {
    return Tree { value: value, children: [Tree { value: child, children: [] }] };
}
fn main() {
    let tree: Tree<Int> = pair_tree(1, 2);
    let other: Tree<Int> = Tree { value: 1, children: [Tree { value: 2, children: [] }] };
    if tree == other && tree.children.len() == 1 && tree.children[0].value == 2 {
        let ok = 1;
    };
}
",
    );
}

#[test]
fn generic_compile_time_values_compile() {
    assert_ok(
        "\
namespace generics;
struct Pair<T> {
    left: T,
    right: T,
}
enum Option<T> {
    None,
    Some,
}
const DEFAULT: Pair<Int> = Pair { left: 1, right: 2 };
const EXPLICIT: Pair<Bool> = Pair::<Bool> { left: true, right: false };
const SOME: Option<Int> = Option::<Int>::Some;
const NONE: Option<Bool> = Option::None;
fn main() {
    if DEFAULT.left == 1 && EXPLICIT.left && SOME == Option::<Int>::Some && NONE == Option::<Bool>::None {
        let ok = 1;
    };
}
",
    );
}

#[test]
fn generic_types_and_functions_work_across_modules() {
    let root = source(
        "main.bsl",
        "\
namespace app;
use lib.util;
impl<T> Pair<T> {
    fn swapped(self) -> Pair<T> {
        return Pair { left: self.right, right: self.left };
    }
}
fn main() {
    let p: Pair<Int> = make_pair(1, 2);
    let q = p.first();
    let s = p.swapped();
    let explicit = lib.util.Pair::<Int>::new(3, 4);
    let wrapped = wrap(true);
    let some: Option<Bool> = Option::<Bool>::Some;
    if q == 1 && s.left == 2 && explicit.left == 3 && wrapped.left && some == Option::Some {
        let ok = 1;
    };
}
",
    );
    let util = source(
        "util.bsl",
        "\
namespace lib;
export Pair;
export Option;
export make_pair;
export wrap;
struct Pair<T> {
    left: T,
    right: T,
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
}
fn make_pair<T>(left: T, right: T) -> Pair<T> {
    return Pair::new(left, right);
}
fn wrap<T>(value: T) -> Pair<T> {
    return Pair { left: value, right: value };
}
",
    );
    let link = link_modules("1.20.1", &root, &[util]);
    assert!(link.diagnostics.is_empty(), "{:?}", link.diagnostics);
    let linked = link.linked.unwrap_or_else(|| unreachable!("missing link"));
    let analysis = analyze_linked(&linked.program, linked.declaration_imports);
    assert!(
        analysis.diagnostics.is_empty(),
        "{:?}",
        analysis.diagnostics
    );
    assert!(analysis.analyzed.is_some());
}

#[test]
fn generic_multi_parameter_and_explicit_method_arguments_compile() {
    assert_ok(
        "\
namespace generics;
struct State<T, U> {
    first: T,
    second: U,
}
struct Pair<T> {
    left: T,
    right: T,
}
struct Point {
    x: Int,
}
fn swap<T, U>(input: State<T, U>) -> State<U, T> {
    return State { first: input.second, second: input.first };
}
fn no_boxes<T>() -> Array<Pair<T>> {
    return [];
}
impl<T> Pair<T> {
    fn singleton<U>(value: U) -> Pair<U> {
        return Pair { left: value, right: value };
    }
}
impl Point {
    fn wrap<U>(self, value: U) -> Pair<U> {
        return Pair { left: value, right: value };
    }
}
fn main() {
    let input = State { first: 1, second: true };
    let swapped = swap(input);
    let empty: Array<Pair<Int>> = no_boxes();
    let singleton = Pair::<Int>::singleton::<Bool>(true);
    let point = Point { x: 1 };
    let wrapped = Point::wrap::<Bool>(point, true);
    let wrapped_method = point.wrap::<Int>(7);
    if swapped.first && swapped.second == 1 && empty.len() == 0 && singleton.left
        && wrapped.right && wrapped_method.left == 7
    {
        let ok = 1;
    };
}
",
    );
    assert!(
        codes_for(
            "namespace generics; struct Point { x: Int } fn main() { let p = Point { x: 1 }; let q = Point::<Int>::origin(); }\n"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
}

#[test]
fn invalid_generic_declarations_are_rejected() {
    assert!(
        codes_for("namespace generics; struct Box<T, T> { value: T } fn main() {}\n")
            .contains(&codes::DUPLICATE_VARIABLE)
    );
    assert!(
        codes_for("namespace generics; fn id<Int>(value: Int) -> Int { return value; } fn main() { let x = id(1); }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace generics; fn id<T: Show>(value: T) -> T { return value; } fn main() { let x = id(1); }\n")
            .contains(&codes::UNKNOWN_NAME)
    );
    assert!(
        codes_for("namespace generics; pub fn id<T>(value: T) -> T { return value; } fn main() { let x = id(1); }\n")
            .contains(&codes::UNSUPPORTED)
    );
    assert!(codes_for("namespace generics; fn main<T>() {}\n").contains(&codes::INVALID_RETURN));
    assert!(
        codes_for(
            "namespace generics; fn id<T>(value: const Int) -> Int { return value; } fn main() {}\n"
        )
        .contains(&codes::UNSUPPORTED)
    );
    assert!(
        codes_for("namespace generics; struct Node<T> { next: Node<T> } fn main() {}\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace generics; struct Point { x: Int } impl<T> Point { fn get(self) -> Int { return self.x; } } fn main() {}\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace generics; struct Pair<T> { left: T, right: T } impl<T, U> Pair<T> { fn left_of(self) -> T { return self.left; } } fn main() {}\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace generics; struct Pair<T> { left: T, right: T } impl<T> Pair<T, T> { fn left_of(self) -> T { return self.left; } } fn main() {}\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace generics; struct Pair<T> { left: T, right: T } impl<T> Pair<T> { fn get(self) -> T { return self.left; } } impl<T> Pair<T> { fn get(self) -> T { return self.right; } } fn main() {}\n")
            .contains(&codes::DUPLICATE_FUNCTION)
    );
}

#[test]
fn invalid_generic_expressions_are_rejected() {
    assert!(
        codes_for("namespace generics; struct Box<T> { value: T } fn main() { let x: Box = Box { value: 1 }; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace generics; fn id<T>(value: T) -> T { return value; } fn main() { let x = id::<Int, Bool>(1); }\n")
            .contains(&codes::INVALID_CALL)
    );
    assert!(
        codes_for("namespace generics; struct Pair<T> { left: T, right: T } fn main() { let p = Pair { left: 1, right: true }; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace generics; enum Option<T> { None, Some } fn main() { let x = Option::None; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace generics; fn id(value: Int) -> Int { return value; } fn main() { let x = id::<Int>(1); }\n")
            .contains(&codes::INVALID_CALL)
    );
    assert!(
        codes_for("namespace generics; struct Point { x: Int } impl Point { fn get(self) -> Int { return self.x; } } fn main() { let p = Point { x: 1 }; let y = p.get::<Int>(); }\n")
            .contains(&codes::INVALID_CALL)
    );
    assert!(
        codes_for("namespace generics; struct Point { x: Int } fn main() { let p = Point::<Int> { x: 1 }; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace generics; struct Box<T> { value: T } fn main() { let x: Box<Int, Bool> = Box { value: 1 }; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace generics; struct Box<T> { value: T } fn main() { let x: Box<Int> = Box { value: true }; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace generics; fn loop<T>() -> Int { return loop::<Array<T>>(); } fn main() { let x = loop::<Int>(); }\n")
            .contains(&codes::RECURSION)
    );
    assert_eq!(
        codes_for(
            "namespace generics; fn bad<T>(value: T) -> T { return bad(value); } fn main() { let x = bad(1); }\n"
        ),
        [] as [&str; 0]
    );
    assert!(
        codes_for(
            "namespace generics; struct Point { x: Int } impl Point { fn loop<U>(self) -> Int { return self.loop::<Array<U>>(); } } fn main() { let p = Point { x: 1 }; let x = p.loop::<Int>(); }\n"
        )
        .contains(&codes::RECURSION)
    );
}

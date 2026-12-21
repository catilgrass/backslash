//! Unified function model, nested returns, and aggregate parameter/return tests.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for Vec; the
// test crate has no library API, so this allow is test-only.
#![allow(clippy::assert_is_empty)]

use lang_frontend::{CheckedType, SourceAnalysis, analyze_source, codes};

fn analyze(source: &str) -> SourceAnalysis {
    let result = analyze_source(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result
}

fn diagnostic_codes(source: &str) -> Vec<&'static str> {
    analyze_source(source)
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.code)
        .collect()
}

#[test]
fn unified_functions_allow_side_effects_nested_returns_and_void_returns() {
    let source = r#"
namespace fnmodel;
use std.exe;
fn bump() -> Int {
    tellraw(@a, "bump");
    return 3;
}
fn early(flag: Bool) -> Int {
    if flag {
        return 1;
    } else {
        return 2;
    };
}
fn nested(limit: Int) -> Int {
    let i = 0;
    while i < limit {
        i = i + 1;
        if i == 2 {
            return i;
        };
    };
    return 0;
}
fn nothing() {
    return;
}
fn main() {
    nothing();
    let total = bump() + early(true) + nested(3);
}
"#;
    let analyzed = analyze(source).analyzed.unwrap_or_else(|| unreachable!());
    let bump = analyzed
        .functions
        .iter()
        .find(|function| function.name == "bump")
        .unwrap_or_else(|| unreachable!());
    assert_eq!(bump.return_type, Some(CheckedType::Int));
    let nothing = analyzed
        .functions
        .iter()
        .find(|function| function.name == "nothing")
        .unwrap_or_else(|| unreachable!());
    assert!(nothing.return_type.is_none());
    let early = analyzed
        .functions
        .iter()
        .find(|function| function.name == "early")
        .unwrap_or_else(|| unreachable!());
    assert_eq!(early.return_type, Some(CheckedType::Int));
    assert_eq!(early.parameter_types, vec![CheckedType::Bool]);
}

#[test]
fn struct_and_array_parameters_and_returns_are_checked() {
    let source = r"
namespace aggfn;
struct Point {
    x: Int,
    y: Int,
}
fn add(p: Point, dx: Int) -> Point {
    return Point { x: p.x + dx, y: p.y };
}
fn sum(values: Array<Int>) -> Int {
    let total = 0;
    let i = 0;
    while i < values.len() {
        total = total + values[i];
        i = i + 1;
    };
    return total;
}
fn wrap(values: Array<Int>) -> Array<Int> {
    return values.push(sum(values));
}
fn main() {
    let p = add(Point { x: 1, y: 2 }, 3);
    let initial: Array<Int> = [1, 2];
    let list = wrap(initial);
    let total = sum(list);
}
";
    let analyzed = analyze(source).analyzed.unwrap_or_else(|| unreachable!());
    let add = analyzed
        .functions
        .iter()
        .find(|function| function.name == "add")
        .unwrap_or_else(|| unreachable!());
    assert_eq!(
        add.parameter_types,
        vec![CheckedType::Struct("Point".to_owned()), CheckedType::Int]
    );
    assert_eq!(
        add.return_type,
        Some(CheckedType::Struct("Point".to_owned()))
    );
    let sum = analyzed
        .functions
        .iter()
        .find(|function| function.name == "sum")
        .unwrap_or_else(|| unreachable!());
    assert_eq!(
        sum.parameter_types,
        vec![CheckedType::Array(Box::new(CheckedType::Int))]
    );
    assert_eq!(sum.return_type, Some(CheckedType::Int));
    let wrap = analyzed
        .functions
        .iter()
        .find(|function| function.name == "wrap")
        .unwrap_or_else(|| unreachable!());
    assert_eq!(
        wrap.return_type,
        Some(CheckedType::Array(Box::new(CheckedType::Int)))
    );
}

#[test]
fn aggregate_call_type_errors_are_reported() {
    let source = r"
namespace aggerr;
struct Point {
    x: Int,
    y: Int,
}
struct Size {
    x: Int,
    y: Int,
}
fn take_point(p: Point) {}
fn take_array(values: Array<Int>) {}
fn main() {
    let flags: Array<Bool> = [true];
    take_point(1);
    take_point(Size { x: 1, y: 2 });
    take_array(flags);
}
";
    let result = analyze_source(source);
    assert!(
        result
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code == codes::INVALID_ARGUMENT),
        "{:?}",
        result.diagnostics
    );
    assert_eq!(result.diagnostics.len(), 3);
}

#[test]
fn aggregate_return_type_errors_are_reported() {
    assert!(
        diagnostic_codes(
            "namespace ns; struct Point { x: Int } fn bad() -> Point { return 1; } fn main() {}"
        )
        .contains(&codes::INVALID_RETURN)
    );
    assert!(
        diagnostic_codes("namespace ns; fn bad() -> Array<Int> { return [true]; } fn main() {}")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        diagnostic_codes(
            "namespace ns; fn bad() -> Array<Int> { let flags: Array<Bool> = [true]; return flags; } fn main() {}"
        )
        .contains(&codes::INVALID_RETURN)
    );
    let empty =
        diagnostic_codes("namespace ns; fn empty() -> Array<Int> { return []; } fn main() {}");
    assert!(empty.is_empty());
}

#[test]
fn templates_accept_aggregate_runtime_parameters_and_returns() {
    let source = r"
namespace aggtpl;
struct Point {
    x: Int,
    y: Int,
}
fn shift(point: Point, amount: const Int) -> Point {
    return Point { x: point.x + amount, y: point.y };
}
fn main() {
    let moved = shift(Point { x: 1, y: 2 }, 5);
    let x = moved.x;
}
";
    let analyzed = analyze(source).analyzed.unwrap_or_else(|| unreachable!());
    assert!(
        analyzed
            .functions
            .iter()
            .any(|function| function.name.starts_with("__bs_tpl_")),
        "template call should create a specialization"
    );
}

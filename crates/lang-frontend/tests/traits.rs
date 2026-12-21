//! Trait declarations, trait impls, associated types, and trait bounds tests.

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
fn traits_methods_defaults_supertraits_and_bounds_compile() {
    let result = assert_ok(
        "\
namespace traits;
trait Display {
    type Item;
    fn show(self) -> Int;
    fn twice(self) -> Int {
        return self.show() + self.show();
    }
}
trait Labeled: Display {
    fn label(self) -> Int;
}
struct Point {
    x: Int,
    y: Int,
}
impl Display for Point {
    type Item = Int;
    fn show(self) -> Int {
        return self.x;
    }
}
impl Labeled for Point {
    fn label(self) -> Int {
        return self.show() + 10;
    }
}
struct Box<T> {
    value: T,
}
impl<T: Display> Display for Box<T> {
    type Item = T::Item;
    fn show(self) -> Int {
        return self.value.show();
    }
}
fn via_bound<T: Display>(value: T) -> Int {
    return value.show();
}
fn main() {
    let p = Point { x: 3, y: 4 };
    let a = p.show();
    let b = p.twice();
    let c = p.label();
    let boxed = Box { value: p };
    let d = boxed.show();
    let e = via_bound(p);
    if a + b + c + d + e == 3 + 6 + 13 + 3 + 3 {
        let ok = 1;
    };
}
",
    );
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    assert!(
        analyzed
            .functions
            .iter()
            .any(|function| function.name.contains("__bs_method_show_")),
        "{:?}",
        analyzed
            .functions
            .iter()
            .map(|function| &function.name)
            .collect::<Vec<_>>()
    );
}

#[test]
fn invalid_trait_declarations_and_impls_are_rejected() {
    assert!(
        codes_for(
            "namespace traits; trait Show { fn show(self) -> Int; } struct Point { x: Int } impl Show for Point { fn show(self) -> Int { return self.x; } } impl Show for Point { fn show(self) -> Int { return self.x; } } fn main() {}\n"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(
            "namespace traits; trait Show { fn show(self) -> Int; } struct Point { x: Int } impl Show for Point { fn show(self) -> Bool { return true; } } fn main() {}\n"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(
            "namespace traits; trait Show { fn show(self) -> Int; } struct Point { x: Int } impl Show for Point { } fn main() {}\n"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(
            "namespace traits; trait Base { fn base(self) -> Int; } trait Derived: Base { fn derived(self) -> Int; } struct Point { x: Int } impl Derived for Point { fn derived(self) -> Int { return 1; } } fn main() {}\n"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(
            "namespace traits; trait Show { fn show(self) -> Int; } struct Point { x: Int } impl Show for Point { fn show(self) -> Int { return self.x; } } fn need<T: Show>(value: T) -> Int { return value.show(); } fn main() { let x = need(1); }\n"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
}

#[test]
fn trait_visibility_across_modules() {
    let root = source(
        "/root.bsl",
        "\
namespace app;
use lib.items;
fn main() {
    let p = Point { x: 2 };
    let a = p.show();
}
",
    );
    let module = source(
        "/items.bsl",
        "\
namespace lib;
trait Show {
    fn show(self) -> Int;
}
export Show;
struct Point {
    x: Int,
}
export Point;
impl Show for Point {
    fn show(self) -> Int {
        return self.x;
    }
}
",
    );
    let linked = link_modules("1.20.1", &root, &[module]);
    assert!(linked.diagnostics.is_empty(), "{:?}", linked.diagnostics);
    let linked = linked.linked.unwrap_or_else(|| unreachable!());
    let result = analyze_linked(&linked.program, linked.declaration_imports);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);

    let root_hidden = source(
        "/root.bsl",
        "\
namespace app;
use lib.items;
fn main() {
    let p = Point { x: 2 };
    let a = p.show();
}
",
    );
    let module_hidden = source(
        "/items.bsl",
        "\
namespace lib;
trait Show {
    fn show(self) -> Int;
}
struct Point {
    x: Int,
}
export Point;
impl Show for Point {
    fn show(self) -> Int {
        return self.x;
    }
}
",
    );
    let linked = link_modules("1.20.1", &root_hidden, &[module_hidden]);
    assert!(linked.diagnostics.is_empty(), "{:?}", linked.diagnostics);
    let linked = linked.linked.unwrap_or_else(|| unreachable!());
    let result = analyze_linked(&linked.program, linked.declaration_imports);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::UNKNOWN_CALL),
        "{:?}",
        result.diagnostics
    );
    assert_eq!(
        codes_for(
            "namespace traits; trait Show { fn show(self) -> Int; } struct Point { x: Int } impl Show for Point { fn show(self) -> Int { return self.x; } } fn main() { let p = Point { x: 2 }; let a = p.show(); }\n"
        ),
        Vec::<&str>::new()
    );
}

#[test]
fn associated_types_static_methods_and_generic_traits_compile() {
    assert_ok(
        "\
namespace traits;
trait Producer {
    type Output;
    fn produce(self) -> Self::Output;
    fn produce_twice(self) -> Self::Output {
        return self.produce();
    }
}
trait Factory {
    fn create(value: Int) -> Self;
}
struct Number {
    value: Int,
}
impl Producer for Number {
    type Output = Int;
    fn produce(self) -> Self::Output {
        return self.value;
    }
}
impl Factory for Number {
    fn create(value: Int) -> Self {
        return Number { value: value };
    }
}
struct Wrap<T> {
    value: T,
}
impl<T> Producer for Wrap<T> {
    type Output = T;
    fn produce(self) -> Self::Output {
        return self.value;
    }
}
trait Convert<U> {
    fn convert(self) -> U;
    fn converted_twice(self) -> U {
        return self.convert();
    }
}
struct Boxed<T> {
    value: T,
}
impl<T> Convert<T> for Boxed<T> {
    fn convert(self) -> T {
        return self.value;
    }
}
fn main() {
    let n = Number { value: 5 };
    let a = n.produce();
    let b = n.produce_twice();
    let made = Number::create(7);
    let wrapped = Wrap { value: 9 };
    let c = wrapped.produce();
    let boxed = Boxed { value: 11 };
    let d = boxed.convert();
    let e = boxed.converted_twice();
    let explicit = Number::produce(n);
    if a + b + made.value + c + d + e + explicit == 5 + 5 + 7 + 9 + 11 + 11 + 5 {
        let ok = 1;
    };
}
",
    );
}

#[test]
fn supertraits_defaults_self_projections_and_generic_bounds_compile() {
    assert_ok(
        "\
namespace traits;
trait Producer {
    type Output;
    fn produce(self) -> Self::Output;
    fn local_twice(self) -> Self::Output {
        let value: <Self as Producer>::Output = self.produce();
        return self.produce();
    }
}
trait Factory {
    fn create(value: Int) -> Self;
}
struct Number {
    value: Int,
}
impl Producer for Number {
    type Output = Int;
    fn produce(self) -> <Self as Producer>::Output {
        return self.value;
    }
}
impl Factory for Number {
    fn create(value: Int) -> Self {
        return Number { value: value };
    }
}
struct Wrap<T> {
    value: T,
}
impl<T> Producer for Wrap<T> {
    type Output = T;
    fn produce(self) -> Self::Output {
        return self.value;
    }
}
trait Base {
    fn base(self) -> Int;
}
trait Extended: Base {
    fn extended(self) -> Int {
        return self.base() + 1;
    }
}
struct Pair {
    left: Int,
    right: Int,
}
impl Producer for Pair {
    type Output = Int;
    fn produce(self) -> Int {
        return self.left + self.right;
    }
    fn local_twice(self) -> Int {
        return self.left + self.right + 2;
    }
}
impl Base for Pair {
    fn base(self) -> Int {
        return self.left;
    }
}
impl Extended for Pair {}
fn produce_int<T: Producer>(value: T) -> T::Output {
    return value.produce();
}
fn produce_twice<T: Producer>(value: T) -> T::Output {
    let first: T::Output = value.produce();
    let second: <T as Producer>::Output = value.produce();
    return second;
}
fn consume_output<T: Producer>(value: T::Output) -> Int {
    return 1;
}
fn consume_other<T: Factory>(value: T) -> Int {
    return 1;
}
fn main() {
    let n = Number { value: 4 };
    let a = n.local_twice();
    let wrapped = Wrap { value: 6 };
    let b = wrapped.produce();
    let wrapped_twice = wrapped.local_twice();
    let pair = Pair { left: 2, right: 3 };
    let c = pair.extended();
    let d = pair.local_twice();
    let e = produce_int(pair);
    let f = consume_output::<Number>(4);
    let g = produce_twice(pair);
    if a + b + wrapped_twice + c + d + e + f + g
        == 8 + 6 + 6 + 3 + 7 + 5 + 1 + 5
    {
        let ok = 1;
    };
}
",
    );
}

#[test]
fn traits_can_extend_builtin_and_array_types() {
    assert_ok(
        "\
namespace traits;
trait Scale {
    fn scaled(self) -> Int;
    fn base() -> Int;
}
trait Flagged {
    fn flag(self) -> Int;
}
trait Sized {
    fn size(self) -> Int;
}
trait Tagged {
    fn tag(self) -> Int;
}
impl Scale for Int {
    fn scaled(self) -> Int {
        return self * 3;
    }
    fn base() -> Int {
        return 7;
    }
}
impl Flagged for Bool {
    fn flag(self) -> Int {
        if self {
            return 1;
        };
        return 0;
    }
}
impl Sized for Array<Int> {
    fn size(self) -> Int {
        return self.len();
    }
}
impl<T> Tagged for Array<T> {
    fn tag(self) -> Int {
        return self.len() + 1;
    }
}
fn scale_via_bound<T: Scale>(value: T) -> Int {
    return value.scaled();
}
fn main() {
    let n = 4;
    let a = n.scaled();
    let b = Int::base();
    let c = true.flag();
    let values = [1, 2, 3];
    let d = values.size();
    let f = values.tag();
    let e = scale_via_bound(n);
    if a + b + c + d + e + f == 12 + 7 + 1 + 3 + 12 + 4 {
        let ok = 1;
    };
}
",
    );
}

#[test]
fn trait_impl_in_another_module_extends_imported_type() {
    let root = source(
        "/root.bsl",
        "\
namespace app;
use lib.types;
use lib.impls;
fn main() {
    let p = Point { x: 4 };
    let value = p.label();
}
",
    );
    let types = source(
        "/types.bsl",
        "\
namespace lib;
struct Point {
    x: Int,
}
export Point;
",
    );
    let impls = source(
        "/impls.bsl",
        "\
namespace lib;
use lib.types;
trait Label {
    fn label(self) -> Int;
}
export Label;
impl Label for Point {
    fn label(self) -> Int {
        return self.x;
    }
}
",
    );
    let linked = link_modules("1.20.1", &root, &[types, impls]);
    assert!(linked.diagnostics.is_empty(), "{:?}", linked.diagnostics);
    let linked = linked.linked.unwrap_or_else(|| unreachable!());
    let result = analyze_linked(&linked.program, linked.declaration_imports);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result.analyzed.is_some());
}

#[test]
fn trait_method_conflicts_and_bound_violations_are_rejected() {
    assert!(
        codes_for(
            "namespace traits; trait Show { fn show(self) -> Int; } struct Point { x: Int } impl Point { fn show(self) -> Int { return self.x; } } impl Show for Point { fn show(self) -> Int { return self.x; } } fn main() {}\n"
        )
        .contains(&codes::DUPLICATE_FUNCTION)
    );
    assert!(
        codes_for(
            "namespace traits; trait Show { fn show(self) -> Int; } struct Point { x: Int } impl Show for Point { fn show(self) -> Int { return self.x; } } struct Box<T> { value: T } impl<T> Show for Box<T> { fn show(self) -> Int { return 1; } } impl Show for Box<Int> { fn show(self) -> Int { return 2; } } fn main() {}\n"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(
            "namespace traits; fn need<T: Missing>(value: T) -> Int { return 1; } fn main() {}\n"
        )
        .contains(&codes::UNKNOWN_NAME)
    );
    assert!(
        codes_for(
            "namespace traits; trait Show { fn show(self) -> Int; } struct Point { x: Int } impl Show for Point { fn show(self) -> Int { return self.x; } } struct Box<T: Show> { value: T } struct Plain { x: Int } fn main() { let b = Box { value: Plain { x: 1 } }; }\n"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(
            "namespace traits; trait Show { fn show(self) -> Int; } struct Point { x: Int } impl Show for Point { fn show(self) -> Int { return self.x; } } struct Box<T> { value: T } impl<T> Show for Box<T> { fn show(self) -> Int { return 1; } } impl<T> Show for Box<T> { fn show(self) -> Int { return 2; } } fn main() {}\n"
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
}

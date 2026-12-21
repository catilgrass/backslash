//! Function, method, associated-function, and trait method overload tests.

use lang_frontend::link::link_modules;
use lang_frontend::modules::{ModuleDiagnostic, ModuleSource};
use lang_frontend::{AnalyzedProgram, Severity, analyze_linked, analyze_source, codes};
use std::collections::BTreeMap;

fn source(path: &str, text: &str) -> ModuleSource {
    ModuleSource {
        path: path.to_owned(),
        source: text.to_owned(),
    }
}

fn diagnostic_codes(text: &str) -> Vec<&'static str> {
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

fn compile_modules(
    root: &ModuleSource,
    includes: &[ModuleSource],
) -> (Vec<String>, Option<AnalyzedProgram>) {
    let link = link_modules("1.20.1", root, includes);
    let mut errors: Vec<String> = link
        .diagnostics
        .iter()
        .filter(|item| item.diagnostic.severity == Severity::Error)
        .map(|item| item.diagnostic.code.to_owned())
        .collect();
    if !errors.is_empty() {
        return (errors, None);
    }
    let linked = link.linked.as_ref().expect("linking should succeed");
    let output = analyze_linked(&linked.program, linked.declaration_imports.clone());
    errors.extend(output.diagnostics.iter().map(|item| item.code.to_owned()));
    (errors, output.analyzed)
}

#[test]
fn function_overloads_resolve_by_arity_and_type() {
    let result = assert_ok(
        "\
namespace overloads;
fn pick(input: Int) -> Int {
    return input + 1;
}
fn pick(input: Bool) -> Bool {
    return !input;
}
fn pick(left: Int, right: Int) -> Int {
    return left + right;
}
fn pick(left: Int, right: Bool) -> Int {
    if right {
        return left;
    }
    return 0;
}
fn main() {
    let a = pick(1);
    let b = pick(true);
    let c = pick(1, 2);
    let d = pick(1, true);
    if a == 2 && b && c == 3 && d == 1 {
        let ok = 1;
    };
}
",
    );
    assert_eq!(result.analyzed.unwrap().functions.len(), 5);
}

#[test]
fn template_and_generic_function_overloads_resolve_by_category_and_bounds() {
    let result = assert_ok(
        r#"
namespace overloads;
use std.exe;
trait Tag {
    fn tag(self) -> Int;
}
struct First {
    value: Int,
}
struct Second {
    value: Int,
}
impl Tag for First {
    fn tag(self) -> Int {
        return self.value;
    }
}
impl Tag for Second {
    fn tag(self) -> Int {
        return self.value + 1;
    }
}
fn choose(value: Int) -> Int {
    return value;
}
fn choose(message: Text) -> Int {
    tellraw(@a, message);
    return 1;
}
fn choose(value: Int, target: Selector) -> Int {
    return value + entity_count(target);
}
fn describe<T: Tag>(value: T) -> Int {
    return value.tag();
}
fn describe(value: Int) -> Int {
    return value + 10;
}
fn wrap<T>(value: T) -> Int {
    return 1;
}
fn wrap<T>(left: T, right: T) -> Int {
    return 2;
}
fn main() {
    let a = choose(5);
    let b = choose("hello");
    let c = choose(5, @a);
    let first = First { value: 3 };
    let second = Second { value: 3 };
    let d = describe(first);
    let e = describe(second);
    let f = describe(7);
    let g = wrap(1);
    let h = wrap(1, 2);
    if a == 5 && b == 1 && c == 5 && d == 3 && e == 4 && f == 17 && g == 1 && h == 2 {
        let ok = 1;
    };
}
"#,
    );
    assert!(result.analyzed.is_some());
}

#[test]
fn duplicate_signatures_and_ambiguous_overloads_are_rejected() {
    assert_eq!(
        diagnostic_codes(
            "\
namespace overloads;
fn pick(value: Int) -> Int {
    return value;
}
fn pick(other: Int) -> Bool {
    return true;
}
fn main() {}
",
        ),
        vec![codes::DUPLICATE_FUNCTION]
    );
    assert_eq!(
        diagnostic_codes(
            "\
namespace overloads;
fn compare<T>(value: T) -> Int {
    return 1;
}
fn compare(value: Int) -> Int {
    return 2;
}
fn main() {
    let ambiguous = compare(5);
}
",
        ),
        vec![codes::INVALID_CALL]
    );
    assert!(
        diagnostic_codes(
            "\
namespace overloads;
fn pick(value: Int) -> Int {
    return value;
}
fn pick(value: Bool) -> Bool {
    return value;
}
fn main() {
    let too_many = pick(1, 2, 3);
}
",
        )
        .contains(&codes::INVALID_CALL)
    );
    assert!(
        diagnostic_codes(
            "\
namespace overloads;
struct Item {
    value: Int,
}
fn pick(value: Int) -> Int {
    return value;
}
fn pick(value: Bool) -> Bool {
    return value;
}
fn main() {
    let item = Item { value: 1 };
    let wrong = pick(item);
}
",
        )
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        diagnostic_codes(
            "\
namespace overloads;
fn pick(value: Int) -> Int {
    return value;
}
fn main() {
    let typed = pick::<Int>(1);
}
",
        )
        .contains(&codes::INVALID_CALL)
    );
}

#[test]
fn methods_and_associated_functions_overload() {
    let result = assert_ok(
        "\
namespace overloads;
struct Box {
    value: Int,
}
impl Box {
    fn pick(self, extra: Int) -> Int {
        return self.value + extra;
    }
    fn pick(self, extra: Bool) -> Int {
        if extra {
            return self.value;
        }
        return 0;
    }
    fn pick(extra: Int) -> Int {
        return extra * 2;
    }
    fn make(value: Int) -> Box {
        return Box { value: value };
    }
    fn make(value: Bool) -> Box {
        if value {
            return Box { value: 1 };
        }
        return Box { value: 0 };
    }
}
fn main() {
    let boxed = Box::make(4);
    let flagged = Box::make(true);
    let a = boxed.pick(2);
    let b = boxed.pick(false);
    let c = Box::pick(3);
    let d = Box::pick(boxed, 1);
    let e = Box::pick(boxed, true);
    if a == 6 && b == 0 && c == 6 && d == 5 && e == 4 && flagged.value == 1 {
        let ok = 1;
    };
}
",
    );
    assert!(result.analyzed.is_some());
}

#[test]
fn generic_methods_and_associated_functions_overload() {
    let result = assert_ok(
        "\
namespace overloads;
struct Box<T> {
    value: T,
}
impl<T> Box<T> {
    fn first(self) -> T {
        return self.value;
    }
    fn first(self, fallback: T) -> T {
        return self.value;
    }
    fn make(value: T) -> Box<T> {
        return Box { value: value };
    }
    fn make(value: T, ignored: Int) -> Box<T> {
        return Box { value: value };
    }
    fn pick<U>(self, extra: U) -> Int {
        return 1;
    }
    fn pick(self, extra: Int, flag: Bool) -> Int {
        if flag {
            return 2;
        }
        return 0;
    }
}
fn main() {
    let boxed = Box::make(5);
    let other = Box::make(6, 9);
    let a = boxed.first();
    let b = boxed.first(8);
    let c = boxed.pick(true);
    let d = boxed.pick(1, false);
    if a == 5 && b == 5 && c == 1 && d == 0 && other.value == 6 {
        let ok = 1;
    };
}
",
    );
    assert!(result.analyzed.is_some());
}

#[test]
fn trait_method_overloads_and_defaults_compile() {
    let result = assert_ok(
        "\
namespace overloads;
trait Convert {
    fn convert(self, value: Int) -> Int;
    fn convert(self, value: Bool) -> Bool;
    fn convert(self) -> Int {
        return 0;
    }
    fn label(self, value: Int) -> Int {
        return value;
    }
}
struct Counter {
    n: Int,
}
impl Convert for Counter {
    fn convert(self, value: Int) -> Int {
        return self.n + value;
    }
    fn convert(self, value: Bool) -> Bool {
        return value;
    }
}
fn main() {
    let counter = Counter { n: 2 };
    let a = counter.convert(3);
    let b = counter.convert(true);
    let c = counter.convert();
    let d = counter.label(4);
    let e = Counter::convert(counter, 5);
    if a == 5 && b && c == 0 && d == 4 && e == 7 {
        let ok = 1;
    };
}
",
    );
    assert!(result.analyzed.is_some());
}

#[test]
fn duplicate_trait_and_method_signatures_are_rejected() {
    assert_eq!(
        diagnostic_codes(
            "\
namespace overloads;
trait Broken {
    fn same(self, value: Int) -> Int;
    fn same(self, other: Int) -> Int;
}
fn main() {}
",
        ),
        vec![codes::DUPLICATE_FUNCTION]
    );
    assert_eq!(
        diagnostic_codes(
            "\
namespace overloads;
struct Box {
    value: Int,
}
impl Box {
    fn same(self, value: Int) -> Int {
        return self.value;
    }
    fn same(self, other: Int) -> Int {
        return other;
    }
}
fn main() {}
",
        ),
        vec![codes::DUPLICATE_FUNCTION]
    );
}

#[test]
fn module_exports_and_imports_cover_whole_overload_sets() {
    let root = source(
        "main.bsl",
        "\
namespace app;
use app.util;
fn main() {
    let a = helper(1);
    let b = helper(true);
    if a == 2 && b {
        let ok = 1;
    };
}
",
    );
    let util = source(
        "util.bsl",
        "\
namespace app;
export helper;
fn helper(value: Int) -> Int {
    return value + 1;
}
fn helper(value: Bool) -> Bool {
    return value;
}
",
    );
    let (errors, analyzed) = compile_modules(&root, &[util]);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(analyzed.is_some());

    let qualified_root = source(
        "main.bsl",
        "\
namespace app;
fn main() {
    let a = app.util.helper(1);
    let b = app.util.helper(true);
}
",
    );
    let qualified = source(
        "util.bsl",
        "\
namespace app;
export helper;
fn helper(value: Int) -> Int {
    return value;
}
fn helper(value: Bool) -> Bool {
    return value;
}
",
    );
    let (errors, analyzed) = compile_modules(&qualified_root, &[qualified]);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(analyzed.is_some());

    let conflict_root = source(
        "main.bsl",
        "\
namespace app;
use app.util;
use app.other;
fn main() {
    let a = helper(1);
}
",
    );
    let util = source(
        "util.bsl",
        "\
namespace app;
export helper;
fn helper(value: Int) -> Int {
    return value;
}
",
    );
    let other = source(
        "other.bsl",
        "\
namespace app;
export helper;
fn helper(value: Int) -> Int {
    return value;
}
",
    );
    let (errors, _) = compile_modules(&conflict_root, &[util, other]);
    assert!(
        errors.contains(&codes::IMPORT_CONFLICT.to_owned()),
        "{errors:?}"
    );
}

fn public_names(program: &AnalyzedProgram) -> BTreeMap<String, String> {
    program
        .functions
        .iter()
        .filter(|function| function.public)
        .filter_map(|function| {
            function
                .public_name
                .clone()
                .map(|public| (function.name.clone(), public))
        })
        .collect()
}

#[test]
fn single_public_name_ignores_private_overloads() {
    let root = assert_ok(
        "\
namespace pubs;
fn value(input: Int) -> Int {
    return input;
}
pub fn value(input: Bool) -> Int {
    if input {
        return 1;
    }
    return 0;
}
fn main() {
    let a = value(1);
    let b = value(true);
}
",
    );
    let program = root.analyzed.expect("analysis should succeed");
    let public: Vec<_> = program
        .functions
        .iter()
        .filter(|function| function.public)
        .collect();
    assert_eq!(public.len(), 1, "{public:?}");
    assert_eq!(
        public[0].public_name.as_deref(),
        Some("value"),
        "{public:?}"
    );
    assert!(public[0].name.contains(".__bs_ov_"), "{}", public[0].name);
}

#[test]
fn public_overload_names_are_deterministic_and_path_safe() {
    let first = assert_ok(
        "\
namespace pubs;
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
fn main() {
    let a = value(1);
    let b = value(true);
    let c = only(2);
}
",
    );
    let program = first.analyzed.expect("analysis should succeed");
    let names = public_names(&program);
    assert_eq!(names.len(), 2, "{names:?}");
    let mut by_parameter = BTreeMap::new();
    for function in program.functions.iter().filter(|function| function.public) {
        let parameter = function.parameter_types[0].display();
        if function.name.contains("value") && function.name.contains(".__bs_ov_") {
            by_parameter.insert(parameter, function.public_name.clone());
        } else {
            assert_eq!(function.name, "only");
            assert!(function.public_name.is_none());
        }
    }
    for parameter in ["Int", "Bool"] {
        let public = by_parameter
            .get(parameter)
            .and_then(Option::as_ref)
            .expect("both public overloads should carry public names");
        assert!(public.starts_with("value__"), "{public}");
        assert!(
            public
                .chars()
                .all(|character| character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || character == '_'),
            "{public}"
        );
        let suffix = public.rsplit('_').next().unwrap_or_default();
        assert_eq!(suffix.len(), 16, "{public}");
        assert!(
            suffix
                .chars()
                .all(|character| character.is_ascii_hexdigit())
        );
    }
    assert!(
        by_parameter[&"Int".to_owned()]
            .as_deref()
            .unwrap()
            .starts_with("value__int_")
    );
    assert!(
        by_parameter[&"Bool".to_owned()]
            .as_deref()
            .unwrap()
            .starts_with("value__bool_")
    );

    let reversed = assert_ok(
        "\
namespace pubs;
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
fn main() {
    let a = value(1);
    let b = value(true);
    let c = only(2);
}
",
    );
    let reversed_names = public_names(&reversed.analyzed.expect("analysis should succeed"));
    assert_eq!(names, reversed_names);
}

#[test]
fn public_rules_reject_templates_generics_and_methods() {
    assert_eq!(
        diagnostic_codes(
            "\
namespace pubs;
pub fn shown(message: Text) {
}
fn main() {}
",
        ),
        vec![codes::UNSUPPORTED]
    );
    assert_eq!(
        diagnostic_codes(
            "\
namespace pubs;
pub fn identity<T>(value: T) -> T {
    return value;
}
fn main() {}
",
        ),
        vec![codes::UNSUPPORTED]
    );
    assert_eq!(
        diagnostic_codes(
            "\
namespace pubs;
struct Item {
    value: Int,
}
impl Item {
    pub fn value(self) -> Int {
        return self.value;
    }
}
fn main() {}
",
        ),
        vec![codes::SYNTAX]
    );
}

fn link_errors(link: &ModuleDiagnostic) -> Option<&str> {
    (link.diagnostic.severity == Severity::Error).then_some(link.diagnostic.code)
}

#[test]
fn module_public_overload_names_follow_namespace_groups() {
    let root = source(
        "main.bsl",
        "\
namespace app;
use app.util;
fn main() {
    let a = helper(1);
    let b = helper(true);
}
",
    );
    let util = source(
        "util.bsl",
        "\
namespace app;
export helper;
pub fn helper(value: Int) -> Int {
    return value;
}
pub fn helper(value: Bool) -> Bool {
    return value;
}
",
    );
    let link = link_modules("1.20.1", &root, &[util]);
    assert!(
        link.diagnostics
            .iter()
            .all(|item| link_errors(item).is_none()),
        "{:?}",
        link.diagnostics
    );
    let linked = link.linked.as_ref().expect("linking should succeed");
    let output = analyze_linked(&linked.program, linked.declaration_imports.clone());
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let program = output.analyzed.expect("analysis should succeed");
    let public: Vec<_> = program
        .functions
        .iter()
        .filter(|function| function.public)
        .collect();
    assert_eq!(public.len(), 2, "{public:?}");
    for function in &public {
        let public_name = function
            .public_name
            .as_deref()
            .expect("overloaded public functions have suffixed names");
        assert!(public_name.starts_with("helper__"), "{public_name}");
        assert!(function.name.contains(".__bs_ov_"), "{}", function.name);
    }
    assert!(public.iter().all(|function| function.namespace == "app"));
}

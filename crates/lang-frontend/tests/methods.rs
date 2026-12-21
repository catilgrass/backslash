//! Inherent impl methods and associated function tests.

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
fn struct_and_enum_methods_and_associated_functions_compile() {
    let result = assert_ok(
        "\
namespace methods;
struct Point {
    x: Int,
    y: Int,
}
struct Holder {
    point: Point,
    values: Array<Int>,
}
enum Color {
    Red,
    Green = 5,
}
impl Point {
    fn origin() -> Point {
        return Point { x: 0, y: 0 };
    }
    fn shifted(self, dx: Int, dy: Int) -> Point {
        self.x = self.x + dx;
        self.y = self.y + dy;
        return self;
    }
    fn combined(self, other: Point) -> Point {
        return Point { x: self.x + other.x, y: self.y + other.y };
    }
    fn touch(self) {
        self.x = self.x + 1;
    }
    fn scaled(self, factor: Int) -> Point {
        return Point::scaled_by(self, factor);
    }
    fn scaled_by(value: Point, factor: Int) -> Point {
        value.x = value.x * factor;
        value.y = value.y * factor;
        return value;
    }
}
impl Holder {
    fn bump_point(self) -> Point {
        self.point.x = self.point.x + 1;
        return self.point;
    }
    fn replace_first(self, value: Int) -> Int {
        self.values[0] = value;
        return self.values[0];
    }
}
impl Color {
    fn primary() -> Color {
        return Color::Red;
    }
    fn code(self) -> Int {
        return self as Int;
    }
    fn is_red(self) -> Bool {
        return self == Color::Red;
    }
}
fn main() {
    let p = Point::origin();
    let q = p.shifted(2, 3);
    let r = Point::origin().shifted(4, 5).scaled(2);
    let combined = p.combined(q);
    let explicit = Point::shifted(p, 1, 1);
    p.touch();
    let holder = Holder {
        point: Point { x: 1, y: 2 },
        values: [3, 4],
    };
    let moved = holder.bump_point();
    let replaced = holder.replace_first(9);
    let color = Color::primary();
    let code = color.code();
    if color.is_red() && q.x == 2 && r.y == 15 && replaced == 9 {
        let same = combined == explicit && moved.x == 2;
    };
}
",
    );
    let analyzed = result.analyzed.unwrap_or_else(|| unreachable!());
    let method_names: Vec<&str> = analyzed
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .filter(|name| name.starts_with("__bs_method_"))
        .collect();
    assert!(
        method_names
            .iter()
            .any(|name| name.starts_with("__bs_method_shifted_")),
        "{method_names:?}"
    );
    assert!(
        method_names
            .iter()
            .any(|name| name.starts_with("__bs_method_origin_")),
        "{method_names:?}"
    );
}

#[test]
fn self_copy_semantics_and_mutation_compile() {
    assert_ok(
        "\
namespace copies;
struct Point {
    x: Int,
    y: Int,
}
impl Point {
    fn shifted(self, dx: Int) -> Point {
        self.x = self.x + dx;
        return self;
    }
    fn reset(self) -> Point {
        self.x = 0;
        self.y = 0;
        return self;
    }
}
fn main() {
    let original = Point { x: 1, y: 2 };
    let copy = original;
    let moved = copy.shifted(5);
    let reset = moved.reset();
    let original_unchanged = original.x == 1;
    let copy_unchanged = copy.x == 1;
    let moved_changed = moved.x == 6;
    let reset_value = reset == Point { x: 0, y: 0 };
}
",
    );
}

#[test]
fn invalid_method_declarations_are_rejected() {
    assert!(
        codes_for(
            "namespace methods; struct Point { x: Int } impl Point { fn move(self) -> Int { return self.x; } fn move(self) -> Int { return 2; } } fn main() {}\n"
        )
        .contains(&codes::DUPLICATE_FUNCTION)
    );
    assert!(
        codes_for(
            "namespace methods; struct Point { x: Int } impl Point { fn move(self) -> Int { return self.x; } } impl Point { fn move(self) -> Int { return 2; } } fn main() {}\n"
        )
        .contains(&codes::DUPLICATE_FUNCTION)
    );
    assert!(
        codes_for(
            "namespace methods; struct Point { x: Int } impl Point { fn move(self) -> Int { self.x = 1; } } fn main() {}\n"
        )
        .contains(&codes::MISSING_RETURN)
    );
    assert!(
        codes_for(
            "namespace methods; struct Point { x: Int } impl Point { fn Move(self) -> Int { return self.x; } } fn main() {}\n"
        )
        .contains(&codes::INVALID_FUNCTION_NAME)
    );
    assert!(
        codes_for(
            "namespace methods; struct Point { x: Int } impl Point { fn main(self) -> Int { return self.x; } } fn main() {}\n"
        )
        .contains(&codes::INVALID_FUNCTION_NAME)
    );
    assert!(
        codes_for(
            "namespace methods; struct Point { x: Int } impl Point { pub fn move(self) -> Int { return self.x; } } fn main() {}\n"
        )
        .contains(&codes::SYNTAX)
    );
    assert!(
        codes_for("namespace methods; impl Missing { fn go(self) {} } fn main() {}\n")
            .contains(&codes::UNKNOWN_NAME)
    );
    assert!(
        codes_for(
            "namespace methods; impl Int { fn go(self) -> Int { return self; } } fn main() {}\n"
        )
        .contains(&codes::UNSUPPORTED)
    );
    assert!(
        codes_for(
            "namespace methods; struct Point { x: Int } impl Point { fn go(self, value: const Int) -> Int { return self.x; } } fn main() {}\n"
        )
        .contains(&codes::UNSUPPORTED)
    );
}

#[test]
fn invalid_method_and_associated_calls_are_rejected() {
    let point = "namespace methods; struct Point { x: Int } impl Point { fn origin() -> Point { return Point { x: 0 }; } fn shifted(self, dx: Int) -> Point { self.x = self.x + dx; return self; } } ";
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point::origin(); let q = p.missing(); }}\n"
        ))
        .contains(&codes::UNKNOWN_CALL)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point::missing(); }}\n"
        ))
        .contains(&codes::UNKNOWN_CALL)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point::origin(); let q = p.origin(); }}\n"
        ))
        .contains(&codes::INVALID_CALL)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let x = 1; let p = x.shifted(2); }}\n"
        ))
        .contains(&codes::UNKNOWN_CALL)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point::shifted(Point::origin()); }}\n"
        ))
        .contains(&codes::INVALID_CALL)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ let p = Point::origin(); let q = p.shifted(1, 2); }}\n"
        ))
        .contains(&codes::INVALID_CALL)
    );
    assert!(
        codes_for(&format!("{point}fn main() {{ let x = self.x; }}\n"))
            .contains(&codes::UNKNOWN_VARIABLE)
    );
    assert!(
        codes_for(&format!("{point}fn main() {{ self.shifted(2); }}\n"))
            .contains(&codes::UNKNOWN_VARIABLE)
    );
    assert!(
        codes_for(&format!(
            "{point}fn main() {{ Point::shifted(self, 2); }}\n"
        ))
        .contains(&codes::UNKNOWN_VARIABLE)
    );
    assert!(
        codes_for(&format!(
            "{point}impl Point {{ fn bad() -> Point {{ return self; }} }} fn main() {{}}\n"
        ))
        .contains(&codes::UNKNOWN_VARIABLE)
    );
    assert!(
        codes_for(&format!(
            "{point}const P = Point::origin(); fn main() {{}}\n"
        ))
        .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(&format!(
            "{point}const P = Point::origin().x; fn main() {{}}\n"
        ))
        .iter()
        .any(|code| *code == codes::UNKNOWN_CALL || *code == codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for(
            "namespace methods; struct Point { x: Int } fn main() { let p = Point { x: 1 }; let q = p.shifted(1); }\n"
        )
        .contains(&codes::UNKNOWN_CALL)
    );
    assert!(
        codes_for(
            "namespace methods; struct Point { x: Int } impl Point { fn shifted(self, dx: Int) -> Point { self.x = self.x + dx; return self; } } fn main() { let p = Point { x: 1 }; p.shifted(); }\n"
        )
        .contains(&codes::INVALID_CALL)
    );
}

#[test]
fn methods_work_across_module_exports_and_qualified_paths() {
    let root = source(
        "main.bsl",
        "\
namespace app;
use lib.util;
impl Point {
    fn doubled(self) -> Point {
        self.x = self.x * 2;
        return self;
    }
}
fn main() {
    let p = Point::origin();
    let q = p.shifted(2);
    let r = lib.util.Point::origin().shifted(3);
    let s = Point::shifted(p, 4);
    let doubled = q.doubled();
}
",
    );
    let util = source(
        "util.bsl",
        "\
namespace lib;
export Point;
struct Point {
    x: Int,
    y: Int,
}
impl Point {
    fn origin() -> Point {
        return Point { x: 0, y: 0 };
    }
    fn shifted(self, dx: Int) -> Point {
        self.x = self.x + dx;
        return self;
    }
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
    let analyzed = analysis.analyzed.unwrap_or_else(|| unreachable!());
    assert!(analyzed.functions.iter().any(|function| {
        function
            .name
            .starts_with("__bs_m_lib.util.__bs_method_shifted_")
    }));
    assert!(analyzed.functions.iter().any(|function| {
        function
            .name
            .starts_with("__bs_m_lib.util.__bs_method_doubled_")
    }));
}

#[test]
fn method_names_are_validated_during_linking() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse lib.util;\nfn main() { let p = Point::origin(); let q = p.Bad(); }\n",
    );
    let util = source(
        "util.bsl",
        "namespace lib;\nexport Point;\nstruct Point { x: Int }\nimpl Point { fn origin() -> Point { return Point { x: 0 }; } fn Bad(self) -> Int { return self.x; } }\n",
    );
    let link = link_modules("1.20.1", &root, &[util]);
    assert!(
        link.diagnostics
            .iter()
            .any(|item| item.diagnostic.code == codes::INVALID_FUNCTION_NAME)
    );
}

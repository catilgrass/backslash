//! Unit enum, `as`, and dual-namespace module tests.

use lang_frontend::link::link_modules;
use lang_frontend::modules::{ModuleSource, canonical_bool_source};
use lang_frontend::{ProfileId, analyze_linked, analyze_source, codes};
use lang_frontend::{lex, parse_module};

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
fn enum_discriminants_casts_and_comparisons_compile() {
    assert_ok(
        "\
namespace enums;
const GREEN = Color::Green as Int;
const BLUE = Color::Blue;
enum Color {
    Red,
    Green = 5,
    Blue,
}
fn identity(value: Int) -> Int {
    return value;
}
fn main() {
    let color = BLUE;
    let tuned = identity(5) as Color;
    let number = color as Int + GREEN;
    let same = tuned == Color::Green && color > Color::Red;
    if same && number == 11 {
        let ok = Bool::True == true;
    };
}
",
    );
}

#[test]
fn canonical_bool_source_matches_compiler_discriminants() {
    let source = canonical_bool_source();
    let lexed = lex(source);
    assert!(lexed.diagnostics.is_empty(), "{:?}", lexed.diagnostics);
    let parsed = parse_module(&lexed.tokens);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let declaration = parsed
        .program
        .enums
        .iter()
        .find(|enumeration| enumeration.name.text == "Bool")
        .unwrap_or_else(|| panic!("canonical Bool declaration missing"));
    let variants: Vec<(&str, i32)> = declaration
        .variants
        .iter()
        .map(|variant| {
            let value = match &variant.discriminant {
                Some(lang_frontend::IntExpr::Literal { value, .. }) => *value,
                other => panic!("Bool variant discriminant must be a literal: {other:?}"),
            };
            (variant.name.text.as_str(), value)
        })
        .collect();
    assert_eq!(variants, vec![("False", 0), ("True", 1)]);
    assert!(
        parsed
            .program
            .exports
            .iter()
            .any(|export| export.name.text == "Bool")
    );
    assert_ok(
        "\
namespace boolcheck;
const FALSE_INT = Bool::False as Int;
const TRUE_INT = Bool::True as Int;
fn main() {
    if false && TRUE_INT == 1 && FALSE_INT == 0 { };
    let flag: Bool = true;
    let from_bool = Bool::False == flag;
}
",
    );
}

#[test]
fn bool_is_a_builtin_unit_enum_for_casts_and_variants() {
    assert_ok(
        "\
namespace enums;
fn main() {
    let one = true as Int;
    let yes = 0 as Bool;
    if yes == Bool::False && Bool::True as Int == one { };
}
",
    );
}

#[test]
fn invalid_enum_declarations_and_casts_are_rejected() {
    assert!(
        codes_for("namespace enums; enum Bad { A = 1, B = 1 } fn main() {}\n")
            .contains(&codes::DUPLICATE_CONSTANT)
    );
    assert!(
        codes_for("namespace enums; enum Bad { A, A } fn main() {}\n")
            .contains(&codes::DUPLICATE_CONSTANT)
    );
    assert!(
        codes_for("namespace enums; enum Bad { A = true } fn main() {}\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace enums; enum Color { Red } fn main() { let x = 4 as Color; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace enums; enum Color { Red } fn main() { let x: Int = Color::Red; }\n")
            .contains(&codes::INVALID_ARGUMENT)
    );
    assert!(
        codes_for("namespace enums; enum Color { Red } fn main() { let x = Color::Blue; }\n")
            .contains(&codes::UNKNOWN_NAME)
    );
}

#[test]
fn enum_types_export_and_import_with_shared_value_and_type_names() {
    let root = source(
        "main.bsl",
        "\
namespace app;
use lib.types;
use lib.values;
fn main() {
    let kind: lib.types.Kind = Kind::Active;
    let count = Count;
    let other = lib.types.Count::One;
    let value = kind as Int + count + (other as Int);
}
",
    );
    let types = source(
        "types.bsl",
        "\
namespace lib;
export Kind;
export Count;
enum Kind { Active, Idle }
enum Count { One, Two }
",
    );
    let values = source(
        "values.bsl",
        "\
namespace lib;
export Count;
const Count = 7;
",
    );
    let link = link_modules("1.20.1", &root, &[types, values]);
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
fn imported_type_names_conflict_only_in_the_type_namespace() {
    let root = source(
        "main.bsl",
        "\
namespace app;
use lib.first;
use lib.second;
fn main() {}
",
    );
    let first = source(
        "first.bsl",
        "namespace lib;\nexport Shared;\nenum Shared { A }\n",
    );
    let second = source(
        "second.bsl",
        "namespace lib;\nexport Shared;\nenum Shared { B }\n",
    );
    let link = link_modules("1.20.1", &root, &[first, second]);
    assert!(
        link.diagnostics
            .iter()
            .any(|item| item.diagnostic.code == codes::IMPORT_CONFLICT)
    );
}

#[test]
fn unimported_and_unexported_enum_types_are_rejected() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse lib.util;\nfn main() { let x = Secret::Hidden; }\n",
    );
    let util = source("util.bsl", "namespace lib;\nenum Secret { Hidden }\n");
    let link = link_modules("1.20.1", &root, &[util]);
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

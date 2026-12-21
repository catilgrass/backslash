//! Source module linking tests.

#![allow(clippy::assert_is_empty, clippy::needless_raw_string_hashes)]

use lang_frontend::link::{ModuleLink, link_modules};
use lang_frontend::modules::{ModuleDiagnostic, ModuleSource};
use lang_frontend::{Severity, analyze_linked, codes};

fn source(path: &str, text: &str) -> ModuleSource {
    ModuleSource {
        path: path.to_owned(),
        source: text.to_owned(),
    }
}

fn link(root: &ModuleSource, includes: &[ModuleSource]) -> ModuleLink {
    link_modules("1.20.1", root, includes)
}

fn link_errors(link: &ModuleLink) -> Vec<&ModuleDiagnostic> {
    link.diagnostics
        .iter()
        .filter(|item| item.diagnostic.severity == Severity::Error)
        .collect()
}

fn analyze(link: &ModuleLink) -> lang_frontend::AnalyzeOutput {
    let linked = link.linked.as_ref().expect("linking should succeed");
    analyze_linked(&linked.program, linked.declaration_imports.clone())
}

#[test]
fn links_imported_functions_constants_and_qualified_selectors() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use app.util;
fn main() {
    helper(limit);
    let count = entity_count(app.util.TARGET);
}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
export helper;
export limit;
export TARGET;
const limit = 2;
const TARGET = @a;
fn helper(value: Int) { let local = value; }
"#,
    );
    let link = link(&root, &[util]);
    assert!(link_errors(&link).is_empty(), "{:?}", link.diagnostics);
    let linked = link.linked.as_ref().expect("linking should succeed");
    assert_eq!(
        linked
            .program
            .namespace
            .as_ref()
            .map(|name| name.text.as_str()),
        Some("app")
    );
    assert!(linked.program.uses.is_empty());
    assert!(linked.program.exports.is_empty());

    let output = analyze(&link);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn links_fully_qualified_function_calls_without_imports() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
fn main() { app.util.helper(2); }
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
export helper;
fn helper(value: Int) { let local = value; }
"#,
    );
    let link = link(&root, &[util]);
    assert!(link_errors(&link).is_empty(), "{:?}", link.diagnostics);
    let output = analyze(&link);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn module_std_imports_are_scoped_to_their_declarations() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use app.util;
fn main() {
    emit(1);
    helper();
}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
export emit;
export helper;
use std.exe;
fn emit(value: const Int) { tellraw(@a, "value: " + value); }
fn helper() { tellraw(@a, "helper"); }
"#,
    );
    let link = link(&root, &[util]);
    assert!(link_errors(&link).is_empty(), "{:?}", link.diagnostics);
    let output = analyze(&link);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn module_std_imports_do_not_leak_to_the_root() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use app.util;
fn main() {
    emit(1);
    helper();
    tellraw(@a, "root");
}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
export emit;
export helper;
use std.exe;
fn emit(value: const Int) { tellraw(@a, "value: " + value); }
fn helper() { tellraw(@a, "helper"); }
"#,
    );
    let link = link(&root, &[util]);
    assert!(link_errors(&link).is_empty(), "{:?}", link.diagnostics);
    let output = analyze(&link);
    let unknown_calls: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == codes::UNKNOWN_CALL)
        .collect();
    assert_eq!(unknown_calls.len(), 1, "{:?}", output.diagnostics);
    let linked = link.linked.as_ref().expect("linking should succeed");
    let (source, _) = linked
        .locate(unknown_calls[0].span)
        .expect("semantic diagnostic span should map to a source");
    assert_eq!(source.path, "main.bsl");
}

#[test]
fn root_std_imports_do_not_leak_to_modules() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use app.util;
use std.exe;
fn main() {
    tellraw(@a, "root");
    helper();
}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
export helper;
fn helper() { tellraw(@a, "helper"); }
"#,
    );
    let link = link(&root, &[util]);
    assert!(link_errors(&link).is_empty(), "{:?}", link.diagnostics);
    let output = analyze(&link);
    let unknown_calls: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == codes::UNKNOWN_CALL)
        .collect();
    assert_eq!(unknown_calls.len(), 1, "{:?}", output.diagnostics);
    let linked = link.linked.as_ref().expect("linking should succeed");
    let (source, _) = linked
        .locate(unknown_calls[0].span)
        .expect("semantic diagnostic span should map to a source");
    assert_eq!(source.path, "util.bsl");
}

#[test]
fn top_level_constant_std_names_are_qualified_by_the_linker() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use app.util;
fn main() { let value = UNIT; }
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
use std.time;
export UNIT;
const UNIT = TICK + 1;
"#,
    );
    let link = link(&root, &[util]);
    assert!(link_errors(&link).is_empty(), "{:?}", link.diagnostics);
    let output = analyze(&link);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn unimported_public_functions_are_rejected() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
fn main() { helper(); }
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
export helper;
pub fn helper() {}
"#,
    );
    let link = link(&root, &[util]);
    let errors = link_errors(&link);
    assert!(
        errors.iter().any(|item| {
            item.diagnostic.code == codes::UNKNOWN_CALL
                && item.diagnostic.message.contains("not imported")
        }),
        "{:?}",
        link.diagnostics
    );
    assert!(link.linked.is_none());
}

#[test]
fn unexported_public_functions_are_rejected() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
fn main() { helper(); }
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
pub fn helper() {}
"#,
    );
    let link = link(&root, &[util]);
    let errors = link_errors(&link);
    assert!(
        errors.iter().any(|item| {
            item.diagnostic.code == codes::UNKNOWN_CALL
                && item.diagnostic.message.contains("not exported")
        }),
        "{:?}",
        link.diagnostics
    );
    assert!(link.linked.is_none());
}

#[test]
fn private_functions_in_different_modules_can_share_names() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
fn main() {
    app.util.helper();
    app.extra.helper();
}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
export helper;
fn helper() {}
"#,
    );
    let extra = source(
        "extra.bsl",
        r#"
namespace app;
export helper;
fn helper() {}
"#,
    );
    let link = link(&root, &[util, extra]);
    assert!(link_errors(&link).is_empty(), "{:?}", link.diagnostics);
    let output = analyze(&link);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn local_declarations_cannot_shadow_visible_top_level_names() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use app.util;
fn main() { let limit = 1; }
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
export limit;
const limit = 2;
"#,
    );
    let link = link(&root, &[util]);
    let errors = link_errors(&link);
    assert!(
        errors.iter().any(|item| {
            item.diagnostic.code == codes::DUPLICATE_VARIABLE
                && item.diagnostic.message.contains("limit")
        }),
        "{:?}",
        link.diagnostics
    );
    assert!(link.linked.is_none());
}

#[test]
fn same_name_public_and_private_functions_and_duplicate_signatures() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
fn main() {}
"#,
    );
    let overloads = source(
        "util.bsl",
        r#"
namespace app;
pub fn helper(value: Int) { let local = value; }
fn helper(value: Bool) { let local = !value; }
"#,
    );
    let overloaded_link = link(&root, &[overloads]);
    assert!(
        link_errors(&overloaded_link).is_empty(),
        "{:?}",
        overloaded_link.diagnostics
    );
    let output = analyze(&overloaded_link);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let duplicate = source(
        "util.bsl",
        r#"
namespace app;
pub fn helper() {}
fn helper() {}
"#,
    );
    let duplicate_link = link(&root, &[duplicate]);
    assert!(
        link_errors(&duplicate_link).is_empty(),
        "{:?}",
        duplicate_link.diagnostics
    );
    let output = analyze(&duplicate_link);
    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::DUPLICATE_FUNCTION),
        "{:?}",
        output.diagnostics
    );
}

#[test]
fn duplicate_public_functions_across_modules_are_rejected() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
pub fn helper() {}
fn main() {}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
pub fn helper() {}
"#,
    );
    let link = link(&root, &[util]);
    assert!(link_errors(&link).is_empty(), "{:?}", link.diagnostics);
    let output = analyze(&link);
    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == codes::DUPLICATE_FUNCTION),
        "{:?}",
        output.diagnostics
    );
}

#[test]
fn links_modules_in_other_namespaces() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use other.util;
fn main() { helper(); }
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace other;
export helper;
fn helper() {}
"#,
    );
    let link = link(&root, &[util]);
    assert!(link_errors(&link).is_empty(), "{:?}", link.diagnostics);
    let linked = link.linked.as_ref().expect("linking should succeed");
    assert!(
        linked
            .program
            .functions
            .iter()
            .any(|function| function.name.text == "__bs_m_other.util.helper")
    );
    let output = analyze(&link);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

#[test]
fn module_source_names_are_validated_before_canonicalization() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
fn main() {}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
fn Bad() {}
"#,
    );
    let link = link(&root, &[util]);
    let errors = link_errors(&link);
    assert!(
        errors
            .iter()
            .any(|item| item.diagnostic.code == codes::INVALID_FUNCTION_NAME),
        "{:?}",
        link.diagnostics
    );
    assert!(link.linked.is_none());
}

#[test]
fn single_module_link_keeps_source_names() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
export helper;
const limit = 2;
fn helper() { let value = limit; }
fn main() { helper(); }
"#,
    );
    let link = link(&root, &[]);
    assert!(link_errors(&link).is_empty(), "{:?}", link.diagnostics);
    let linked = link.linked.as_ref().expect("linking should succeed");
    let function_names: Vec<&str> = linked
        .program
        .functions
        .iter()
        .map(|function| function.name.text.as_str())
        .collect();
    assert_eq!(function_names, vec!["helper", "main"]);
    let constant_names: Vec<&str> = linked
        .program
        .constants
        .iter()
        .map(|constant| constant.name.text.as_str())
        .collect();
    assert_eq!(constant_names, vec!["limit"]);

    let output = analyze(&link);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(output.analyzed.is_some());
}

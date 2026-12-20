//! Source module compilation and diagnostic mapping tests.

use bsc_analyzer::{
    CompileOptions, Severity, SourceFile, compile_files, compile_source_modules,
    compile_source_modules_to_ir, compile_source_modules_with_options,
};

fn source(path: &str, text: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: text.to_owned(),
    }
}

#[test]
fn single_source_module_compilation_matches_standard_compilation() {
    let text = r#"
namespace compare;
use std.exe;
const LIMIT = 2;
fn helper(value: Int) { tellraw(@a, "value: " + value); }
fn emit(value: const Int) { tellraw(@a, "const: " + value); }
pub fn exported() { tellraw(@a, "export"); }
fn main() { helper(LIMIT); emit(3); exported(); }
"#;
    let root = source("main.bsl", text);
    let legacy = compile_files(std::slice::from_ref(&root));
    assert!(legacy.diagnostics.is_empty(), "{:?}", legacy.diagnostics);
    let modules = compile_source_modules(&root, &[]);
    assert!(modules.diagnostics.is_empty(), "{:?}", modules.diagnostics);
    assert_eq!(modules.pack, legacy.pack);
}

#[test]
fn linked_modules_emit_one_program_with_internal_module_functions() {
    let root = source(
        "main.bsl",
        r#"
namespace modtest;
use std.exe;
use modtest.util;
fn main() { tellraw(@a, "root"); greet(); }
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace modtest;
use std.exe;
export greet;
fn greet() { tellraw(@a, "module"); }
"#,
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output
        .pack
        .expect("module compilation should produce a pack");
    assert_eq!(pack.namespace, "modtest");
    assert_eq!(pack.namespaces, vec!["modtest".to_owned()]);
    let module_function = pack
        .files
        .iter()
        .find(|artifact| {
            artifact.path
                == "data/modtest/functions/__bs/internal/__bs_m_modtest.util.greet.mcfunction"
        })
        .expect("the module function should be emitted under its internal id");
    assert!(
        module_function
            .contents
            .contains("tellraw @a {\"text\":\"module\"}")
    );
    let main = pack
        .files
        .iter()
        .find(|artifact| artifact.path == "data/modtest/functions/main.mcfunction")
        .expect("the root main function should be emitted");
    assert!(
        main.contents
            .contains("function modtest:__bs/internal/__bs_m_modtest.util.greet\n")
    );

    let ir = compile_source_modules_to_ir(&root, std::slice::from_ref(&util));
    assert!(ir.diagnostics.is_empty(), "{:?}", ir.diagnostics);
    let text = ir.ir.expect("module compilation should produce IR");
    assert_eq!(ir.namespace.as_deref(), Some("modtest"));
    assert_eq!(text.matches("program \"").count(), 1);
    assert!(text.contains("program \"modtest\" {"));
    assert!(text.contains("__bs_m_modtest.util.greet"));
}

#[test]
fn module_diagnostics_map_to_the_module_and_use_source_names() {
    let root = source(
        "main.bsl",
        r"
namespace modtest;
use modtest.util;
fn main() { helper(); }
",
    );
    let util = source(
        "util.bsl",
        r"
namespace modtest;
export helper;
fn target(value: Int) {}
fn helper() { target(); }
",
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.pack.is_none());
    assert_eq!(output.diagnostics.len(), 1, "{:?}", output.diagnostics);
    let diagnostic = &output.diagnostics[0];
    assert_eq!(diagnostic.path, "util.bsl");
    assert_eq!(diagnostic.diagnostic.code, "BSL3101");
    assert!(
        diagnostic.diagnostic.message.contains("`target`"),
        "{}",
        diagnostic.diagnostic.message
    );
    assert!(
        !diagnostic.diagnostic.message.contains("__bs_m_"),
        "{}",
        diagnostic.diagnostic.message
    );
}

#[test]
fn repeated_module_exports_warn_without_blocking_the_pack() {
    let root = source(
        "main.bsl",
        r"
namespace modtest;
use modtest.util;
fn main() { helper(); }
",
    );
    let util = source(
        "util.bsl",
        r"
namespace modtest;
export helper;
export helper;
fn helper() {}
",
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.pack.is_some(), "{:?}", output.diagnostics);
    let warnings: Vec<_> = output
        .diagnostics
        .iter()
        .filter(|item| item.diagnostic.severity == Severity::Warning)
        .collect();
    assert_eq!(warnings.len(), 1, "{:?}", output.diagnostics);
    assert_eq!(warnings[0].path, "util.bsl");
    assert_eq!(warnings[0].diagnostic.code, "BSL3024");
}

#[test]
fn exported_templates_and_selector_constants_work_across_modules() {
    let root = source(
        "main.bsl",
        r#"
namespace modtest;
use std.exe;
use modtest.util;
fn main() {
    announce("ready");
    tellraw(@a, "call: " + PREFIX);
    let count = entity_count(modtest.util.TARGET);
}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace modtest;
use std.exe;
export announce;
export TARGET;
export PREFIX;
const TARGET = @a;
const PREFIX = "prefix";
fn announce(message: Text) { tellraw(@a, "module: " + message); }
"#,
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output
        .pack
        .expect("module compilation should produce a pack");
    assert!(
        pack.files
            .iter()
            .any(|artifact| artifact.contents.contains("module: ready")),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect::<Vec<_>>()
    );
    assert!(
        pack.files
            .iter()
            .any(|artifact| artifact.contents.contains("call: prefix")),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect::<Vec<_>>()
    );
    assert!(
        pack.files
            .iter()
            .all(|artifact| !artifact.contents.contains("__bs_tpl_"))
    );
}

#[test]
fn module_compilation_options_validate_the_selected_target() {
    let root = source("main.bsl", "namespace modtest;\nfn main() {}\n");
    let output = compile_source_modules_with_options(
        &root,
        &[],
        CompileOptions {
            target_version: Some("not-a-target"),
            ..CompileOptions::default()
        },
    );
    assert!(output.pack.is_none());
    assert_eq!(output.diagnostics.len(), 1);
    assert_eq!(output.diagnostics[0].path, "main.bsl");
    assert_eq!(output.diagnostics[0].diagnostic.severity, Severity::Error);
}

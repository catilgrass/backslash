//! End-to-end template specialization and mandatory inlining.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for Vec; the
// test crate has no library API, so this allow is test-only.
#![allow(clippy::assert_is_empty)]

use bsc_analyzer::{
    CompileOptions, SourceFile, compile_files, compile_files_to_ir,
    compile_files_to_ir_with_options, compile_ir_files,
};

fn source_files(source: &str) -> Vec<SourceFile> {
    vec![SourceFile {
        path: "<memory>".to_owned(),
        source: source.to_owned(),
    }]
}

fn ir_text(source: &str) -> String {
    let output = compile_files_to_ir(&source_files(source));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    output
        .ir
        .unwrap_or_else(|| unreachable!("a successful source compile emits IR"))
}

fn pack_contents(source: &str) -> Vec<String> {
    let output = compile_files(&source_files(source));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output
        .pack
        .unwrap_or_else(|| unreachable!("a successful source compile emits a pack"));
    pack.files
        .into_iter()
        .map(|artifact| artifact.contents)
        .collect()
}

#[test]
fn template_specializations_are_absent_from_ir_and_packs() {
    let source = r#"
namespace tplpack;
use std.exe;

fn announce(target: Selector, message: Text) {
    tellraw(target, message);
}

fn main() {
    announce(@a, "hello");
}
"#;
    let ir = ir_text(source);
    assert!(!ir.contains("__bs_tpl_"), "{ir}");
    assert!(!ir.contains("function \"announce\""), "{ir}");
    let contents = pack_contents(source);
    assert!(
        contents
            .iter()
            .any(|text| text.contains("tellraw @a {\"text\":\"hello\"}"))
    );
    assert!(contents.iter().all(|text| !text.contains("__bs_tpl_")));
}

#[test]
fn template_control_flow_and_runtime_arguments_are_inlined() {
    let source = r#"
namespace tplflow;
use std.exe;

fn scaled(value: Int, factor: const Int) -> Int {
    return value * factor;
}

fn classify(value: Int, low: const Int) -> Int {
    let result = 0;
    if value < low {
        result = 1;
    };
    return result;
}

fn main() {
    let input = 2;
    if classify(input, 3) > 0 {
        tellraw(@a, "branch");
    };
    while scaled(input, 2) > 0 {
        tellraw(@a, "loop");
    };
}
"#;
    let ir = ir_text(source);
    assert!(!ir.contains("__bs_tpl_"), "{ir}");
    let output = compile_files_to_ir_with_options(
        &source_files(source),
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert!(!output.ir.unwrap_or_default().contains("__bs_tpl_"));
}

#[test]
fn nested_templates_without_runtime_parameters_inline() {
    let source = r"
namespace tplnested;

fn double(value: const Int) -> Int {
    return value * 2;
}

fn increase(value: const Int) -> Int {
    return double(value) + 1;
}

fn main() {
    let nested = increase(4);
}
";
    let ir = ir_text(source);
    assert!(!ir.contains("__bs_tpl_"), "{ir}");
    assert!(!ir.contains("function \"double\""));
    assert!(!ir.contains("function \"increase\""));
}

#[test]
fn template_bodies_with_raw_commands_are_inlined() {
    let source = r#"
namespace tplraw;
use std.exe;

fn say_once(unused: const Int) {
    raw("say done");
}

fn main() {
    say_once(1);
}
"#;
    let ir = ir_text(source);
    assert!(!ir.contains("__bs_tpl_"), "{ir}");
    let contents = pack_contents(source);
    assert!(contents.iter().any(|text| text.contains("say done")));
}

#[test]
fn template_compiled_ir_is_a_complete_bundle() {
    let source = r#"
namespace tplbundle;
use std.exe;

fn announce(target: Selector, message: Text) {
    tellraw(target, message);
}

fn main() {
    announce(@a, "bundle");
}
"#;
    let ir = ir_text(source);
    assert!(!ir.contains("__bs_tpl_"));
    let pack = compile_ir_files(&[SourceFile {
        path: "tplbundle.bslir".to_owned(),
        source: ir,
    }]);
    assert!(pack.diagnostics.is_empty(), "{:?}", pack.diagnostics);
    let contents = pack
        .pack
        .unwrap_or_else(|| unreachable!("decoded IR emits a pack"))
        .files
        .into_iter()
        .map(|artifact| artifact.contents)
        .collect::<Vec<_>>();
    assert!(
        contents
            .iter()
            .any(|text| text.contains("tellraw @a {\"text\":\"bundle\"}"))
    );
}

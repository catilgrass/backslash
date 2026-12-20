//! Raw block and proc compilation pipeline tests.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for Vec; the
// test crate has no library API, so the allow is test-only.
#![allow(clippy::assert_is_empty)]

use bsc_analyzer::{
    CompileOptions, SourceFile, compile_source_modules, compile_source_modules_to_ir,
    compile_source_modules_with_options,
};

fn source(path: &str, text: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: text.to_owned(),
    }
}

fn function_contents<'a>(pack: &'a bsc_analyzer::Pack, path: &str) -> &'a str {
    &pack
        .files
        .iter()
        .find(|artifact| artifact.path == path)
        .unwrap_or_else(|| unreachable!("missing pack artifact {path}"))
        .contents
}

#[test]
fn raw_and_proc_source_emits_lines_unchanged_with_optimization() {
    let root = source(
        "main.bsl",
        r"
namespace rawpack;
fn main() {
    raw {
        /say raw-line;
        proc {literal line
second line}
    };
}
",
    );
    for optimize in [false, true] {
        let output = compile_source_modules_with_options(
            &root,
            &[],
            CompileOptions {
                optimize,
                ..CompileOptions::default()
            },
        );
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let pack = output
            .pack
            .expect("raw and proc sources should build a pack");
        assert_eq!(
            function_contents(&pack, "data/rawpack/functions/main.mcfunction"),
            "say raw-line\nliteral line\nsecond line\n"
        );
    }
}

#[test]
fn raw_interpolation_resolves_linked_module_constants() {
    let root = source(
        "main.bsl",
        r"
namespace rawmod;
use rawmod.values;
fn main() {
    raw {
        /tellraw {{TARGET}} {{MESSAGE}};
        /say {{TARGET}};
    };
}
",
    );
    let values = source(
        "values.bsl",
        r#"
namespace rawmod;
export TARGET;
export MESSAGE;
const TARGET = @a;
const MESSAGE = "module message";
"#,
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&values));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output
        .pack
        .expect("linked raw interpolation should build a pack");
    let main = function_contents(&pack, "data/rawmod/functions/main.mcfunction");
    assert!(
        main.contains("tellraw @a {\"text\":\"module message\"}\n"),
        "{main}"
    );
    assert!(main.contains("say @a\n"), "{main}");
}

#[test]
fn raw_proc_source_modules_emit_ir_with_proc_operations() {
    let root = source(
        "main.bsl",
        r"
namespace rawir;
fn main() {
    raw { /say one; };
    proc {literal line
second line};
}
",
    );
    let output = compile_source_modules_to_ir(&root, &[]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let ir = output.ir.expect("raw and proc sources should emit IR");
    assert!(ir.contains("raw command=\"say one\""), "{ir}");
    assert!(
        ir.contains("proc text=\"literal line\\nsecond line\""),
        "{ir}"
    );
}

#[test]
fn template_proc_content_is_inlined_into_the_caller() {
    let root = source(
        "main.bsl",
        r"
namespace rawtpl;
fn emit(value: const Int) {
    raw { /say {{value}}; };
    proc {literal};
}
fn main() {
    emit(2);
}
",
    );
    let output = compile_source_modules(&root, &[]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output
        .pack
        .expect("a template with raw and proc statements should build a pack");
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.contains("__bs_tpl_"))
    );
    assert!(pack.files.iter().any(|artifact| {
        artifact.path.ends_with(".mcfunction") && artifact.contents.contains("say 2\nliteral\n")
    }));
}

#[test]
fn raw_interpolation_errors_map_to_the_module_file() {
    let root = source(
        "main.bsl",
        r"
namespace rawmoderr;
use rawmoderr.util;
fn main() {
    helper(1);
}
",
    );
    let util = source(
        "util.bsl",
        r"
namespace rawmoderr;
export helper;
fn helper(value: Int) {
    raw { /say {{value}}; };
}
",
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.pack.is_none());
    assert_eq!(output.diagnostics.len(), 1, "{:?}", output.diagnostics);
    assert_eq!(output.diagnostics[0].path, "util.bsl");
    assert_eq!(output.diagnostics[0].diagnostic.code, "BSL3102");
    assert!(
        output.diagnostics[0]
            .diagnostic
            .message
            .contains("runtime value `value`"),
        "{:?}",
        output.diagnostics[0].diagnostic
    );
}

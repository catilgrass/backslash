//! Compile-session tests for the opt-in IR optimization pipeline.

use bsc_analyzer::{
    CompileOptions, SourceFile, compile, compile_files_to_ir_with_options,
    compile_files_with_options, compile_ir_files, compile_ir_files_with_options,
    compile_with_options,
};

const SOURCE: &str = "\
namespace optimize;
use std.exe;
fn helper(value: Int) { tellraw(@a, \"helper\"); }
fn pure(value: Int) -> Int { return value + 1; }
fn unused() { tellraw(@a, \"unused\"); }
fn main() {
    let dead = 1234567;
    let value = pure(4);
    helper(value);
    if 1 == 2 {
        tellraw(@a, \"dead\");
    } else {
        tellraw(@a, \"live\");
    };
}";

fn artifact<'a>(pack: &'a bsc_analyzer::Pack, path: &str) -> Option<&'a str> {
    pack.files
        .iter()
        .find(|file| file.path == path)
        .map(|file| file.contents.as_str())
}

#[test]
fn optimization_removes_unused_functions_and_inlines_single_use_helpers() {
    let plain = compile(SOURCE);
    assert!(plain.diagnostics.is_empty(), "{:?}", plain.diagnostics);
    let plain_pack = plain
        .pack
        .as_ref()
        .unwrap_or_else(|| unreachable!("missing plain pack"));
    for name in ["helper", "pure", "unused"] {
        let path = format!("data/optimize/functions/__bs/internal/{name}.mcfunction");
        assert!(
            artifact(plain_pack, &path).is_some(),
            "the default pipeline must keep {path}"
        );
    }

    let optimized = compile_with_options(SOURCE, CompileOptions { optimize: true });
    assert!(
        optimized.diagnostics.is_empty(),
        "{:?}",
        optimized.diagnostics
    );
    let optimized_pack = optimized
        .pack
        .as_ref()
        .unwrap_or_else(|| unreachable!("missing optimized pack"));
    for name in ["helper", "pure", "unused"] {
        let path = format!("data/optimize/functions/__bs/internal/{name}.mcfunction");
        assert!(
            artifact(optimized_pack, &path).is_none(),
            "optimization must remove {path}"
        );
    }
    let main_path = "data/optimize/functions/main.mcfunction";
    let main = artifact(optimized_pack, main_path)
        .unwrap_or_else(|| unreachable!("missing optimized main"));
    assert!(main.contains("tellraw @a {\"text\":\"helper\"}"));
    assert!(main.contains("tellraw @a {\"text\":\"live\"}"));
    assert!(!main.contains("dead"));
    assert!(!main.contains("function optimize:__bs/internal/"));

    let files = [SourceFile {
        path: "main.bsl".to_owned(),
        source: SOURCE.to_owned(),
    }];
    let through_files = compile_files_with_options(&files, CompileOptions { optimize: true });
    assert_eq!(
        through_files.pack.as_ref(),
        Some(optimized_pack),
        "compile_files_with_options must match compile_with_options"
    );
    assert_eq!(
        compile_with_options(SOURCE, CompileOptions::default()).pack,
        plain.pack,
        "the default options must match compile"
    );
}

#[test]
fn raw_function_commands_disable_optimization_for_the_whole_session() {
    let provider = "\
namespace provider;
use std.exe;
fn helper() { tellraw(@a, \"helper\"); }
fn unused() { tellraw(@a, \"unused\"); }
fn main() {}";
    let caller = "\
namespace rawcaller;
fn main() { mc_function(\"provider:__bs/internal/helper\"); }";
    let files = [
        SourceFile {
            path: "provider.bsl".to_owned(),
            source: provider.to_owned(),
        },
        SourceFile {
            path: "caller.bsl".to_owned(),
            source: caller.to_owned(),
        },
    ];
    let output = compile_files_with_options(&files, CompileOptions { optimize: true });
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output
        .pack
        .as_ref()
        .unwrap_or_else(|| unreachable!("missing pack"));
    for name in ["helper", "unused"] {
        let path = format!("data/provider/functions/__bs/internal/{name}.mcfunction");
        assert!(
            artifact(pack, &path).is_some(),
            "a raw function call must keep {path}"
        );
    }

    let direct = "\
namespace directraw;
use std.exe;
fn main() { raw(\"say direct\"); }";
    let files = [
        SourceFile {
            path: "provider.bsl".to_owned(),
            source: provider.to_owned(),
        },
        SourceFile {
            path: "direct.bsl".to_owned(),
            source: direct.to_owned(),
        },
    ];
    let output = compile_files_with_options(&files, CompileOptions { optimize: true });
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output
        .pack
        .as_ref()
        .unwrap_or_else(|| unreachable!("missing pack"));
    for name in ["helper", "unused"] {
        let path = format!("data/provider/functions/__bs/internal/{name}.mcfunction");
        assert!(
            artifact(pack, &path).is_none(),
            "ordinary raw commands must not disable optimization for {path}"
        );
    }
}

#[test]
fn inlining_remaps_anchor_slots_and_execute_block_anchors() {
    let source = "\
namespace anchorinline;
use std.exe;
use std.anchor;
fn place() {
    let spot = anchor.spawn(1, 64, -2);
    execute at spot {
        set_global_score(\"anchor\", 1);
    };
    anchor.destroy(spot);
}

fn main() {
    place();
}";
    let output = compile_with_options(source, CompileOptions { optimize: true });
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output
        .pack
        .as_ref()
        .unwrap_or_else(|| unreachable!("missing pack"));
    assert!(
        artifact(
            pack,
            "data/anchorinline/functions/__bs/internal/place.mcfunction"
        )
        .is_none()
    );
    let main = artifact(pack, "data/anchorinline/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    assert!(main.contains("bs.anchorinline.main.a0"));
    assert!(!main.contains("bs.anchorinline.place.a0"));
    let init = artifact(pack, "data/anchorinline/functions/__bs/init.mcfunction")
        .unwrap_or_else(|| unreachable!("missing init"));
    assert!(init.contains("bs.anchorinline.main.a0"));
    assert!(!init.contains("bs.anchorinline.place.a0"));
    assert!(
        pack.files
            .iter()
            .any(|file| file.path.contains("__bs_block_0.mcfunction"))
    );
}

#[test]
fn textual_ir_preserves_optimization_and_can_optimize_ir() {
    let source = SourceFile {
        path: "main.bsl".to_owned(),
        source: SOURCE.to_owned(),
    };
    let files = [source];
    let direct = compile_files_with_options(&files, CompileOptions { optimize: true });
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    assert!(direct.pack.is_some());

    let plain_ir = compile_files_to_ir_with_options(&files, CompileOptions::default());
    assert!(
        plain_ir.diagnostics.is_empty(),
        "{:?}",
        plain_ir.diagnostics
    );
    let plain_bundle = SourceFile {
        path: "plain.bslir".to_owned(),
        source: plain_ir.ir.unwrap_or_else(|| unreachable!()),
    };
    let optimized_from_ir =
        compile_ir_files_with_options(&[plain_bundle], CompileOptions { optimize: true });
    assert!(
        optimized_from_ir.diagnostics.is_empty(),
        "{:?}",
        optimized_from_ir.diagnostics
    );
    assert_eq!(optimized_from_ir.pack, direct.pack);

    let optimized_ir = compile_files_to_ir_with_options(&files, CompileOptions { optimize: true });
    assert!(
        optimized_ir.diagnostics.is_empty(),
        "{:?}",
        optimized_ir.diagnostics
    );
    let optimized_bundle = SourceFile {
        path: "optimized.bslir".to_owned(),
        source: optimized_ir.ir.unwrap_or_else(|| unreachable!()),
    };
    let compiled_optimized_ir = compile_ir_files(&[optimized_bundle]);
    assert!(
        compiled_optimized_ir.diagnostics.is_empty(),
        "{:?}",
        compiled_optimized_ir.diagnostics
    );
    assert_eq!(compiled_optimized_ir.pack, direct.pack);
}

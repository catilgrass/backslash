//! Compile-session tests for the opt-in IR optimization pipeline.

use bsc_analyzer::{
    CompileOptions, Pack, ProfileId, SourceFile, compile, compile_files_to_ir_with_options,
    compile_files_with_options, compile_ir_files, compile_ir_files_with_options,
    compile_source_modules_with_options, compile_with_options,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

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

fn artifact<'a>(pack: &'a Pack, path: &str) -> Option<&'a str> {
    pack.files
        .iter()
        .find(|file| file.path == path)
        .map(|file| file.contents.as_str())
}

fn all_mcfunction_text(pack: &Pack) -> String {
    pack.files
        .iter()
        .filter(|file| file.path.ends_with(".mcfunction"))
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn count_occurrences(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

fn function_id_from_path(path: &str, functions: &str) -> Option<String> {
    let rest = path.strip_prefix("data/")?;
    let (namespace, file) = rest.split_once(&format!("/{functions}/"))?;
    let relative = file.strip_suffix(".mcfunction")?;
    Some(format!("{namespace}:{relative}"))
}

fn parse_call_id(line: &str) -> Option<&str> {
    if let Some(id) = line.strip_prefix("function ")
        && !id.is_empty()
        && !id.chars().any(char::is_whitespace)
    {
        return Some(id);
    }
    let (prefix, id) = line.rsplit_once(" run function ")?;
    if prefix.starts_with("execute ") && !id.is_empty() && !id.chars().any(char::is_whitespace) {
        Some(id)
    } else {
        None
    }
}

fn validate_optimized_pack(pack: &Pack, strict_generated: bool) {
    let functions_directory = mc_profile::profile(pack.profile).layout.functions;
    let mut functions: BTreeMap<String, &str> = BTreeMap::new();
    for artifact in &pack.files {
        if artifact.path.ends_with(".mcfunction")
            && let Some(id) = function_id_from_path(&artifact.path, functions_directory)
        {
            functions.insert(id, artifact.contents.as_str());
        }
    }
    for artifact in &pack.files {
        if !artifact.path.ends_with(".mcfunction") {
            continue;
        }
        let generated =
            artifact.path.contains("/__bs/blocks/") || artifact.path.contains("/__bs/state/");
        if strict_generated && generated {
            assert!(
                !artifact.contents.is_empty(),
                "optimized pack kept an empty generated function {}",
                artifact.path
            );
            let only_line = artifact.contents.trim_end();
            assert!(
                artifact.contents.lines().count() != 1
                    || !only_line.starts_with("function ")
                    || parse_call_id(only_line).is_none(),
                "optimized pack kept an alias function {}",
                artifact.path
            );
        }
        for line in artifact.contents.lines() {
            if let Some(id) = parse_call_id(line) {
                assert!(
                    functions.contains_key(id),
                    "{} calls missing function {id}",
                    artifact.path
                );
            }
        }
    }
}

#[test]
fn optimized_backend_fuses_queries_and_simplifies_conditions() {
    let source = "\
namespace backendopt;
use std.exe;
fn main() {
    let x = position_int(\"x\");
    let y = position_int(\"y\");
    set_entity_score(\"hits\", entity_score(\"hits\") + 1);
    if entity_score(\"hits\") > 10 {
        tellraw(@a, \"high \" + x + \",\" + y);
    };
}";
    let plain = compile(source);
    assert!(plain.diagnostics.is_empty(), "{:?}", plain.diagnostics);
    let plain_pack = plain
        .pack
        .as_ref()
        .unwrap_or_else(|| unreachable!("missing plain pack"));
    let plain_text = all_mcfunction_text(plain_pack);
    let optimized = compile_with_options(
        source,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
    assert!(
        optimized.diagnostics.is_empty(),
        "{:?}",
        optimized.diagnostics
    );
    let optimized_pack = optimized
        .pack
        .as_ref()
        .unwrap_or_else(|| unreachable!("missing optimized pack"));
    let optimized_text = all_mcfunction_text(optimized_pack);
    validate_optimized_pack(optimized_pack, true);
    assert!(
        optimized_text.contains("scoreboard players add @s bs.backendopt.u.hits 1"),
        "{optimized_text}"
    );
    assert!(optimized_text.contains("matches 11.."), "{optimized_text}");
    assert!(
        count_occurrences(&optimized_text, "summon minecraft:marker ~ ~ ~")
            < count_occurrences(&plain_text, "summon minecraft:marker ~ ~ ~"),
        "consecutive position reads should share one marker"
    );
}

#[test]
fn optimized_pack_uses_singular_paths_for_121() {
    let optimized = compile_with_options(
        SOURCE,
        CompileOptions {
            optimize: true,
            profile: ProfileId::V1_21,
            ..CompileOptions::default()
        },
    );
    assert!(
        optimized.diagnostics.is_empty(),
        "{:?}",
        optimized.diagnostics
    );
    let pack = optimized
        .pack
        .as_ref()
        .unwrap_or_else(|| unreachable!("missing optimized pack"));
    assert_eq!(pack.profile, ProfileId::V1_21);
    assert_eq!(pack.entry, "data/optimize/function/main.mcfunction");
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.contains("/functions/"))
    );
    validate_optimized_pack(pack, true);
}

#[test]
fn every_example_compiles_to_a_deterministic_optimized_pack() {
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples");
    let mut count = 0_usize;
    for entry in fs::read_dir(&examples).unwrap_or_else(|error| panic!("read examples: {error}")) {
        let path = entry
            .unwrap_or_else(|error| panic!("read example entry: {error}"))
            .path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("bsl") {
            continue;
        }
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let first = compile_with_options(
            &source,
            CompileOptions {
                optimize: true,
                ..CompileOptions::default()
            },
        );
        assert!(
            first.diagnostics.is_empty(),
            "{}: {:?}",
            path.display(),
            first.diagnostics
        );
        let second = compile_with_options(
            &source,
            CompileOptions {
                optimize: true,
                ..CompileOptions::default()
            },
        );
        assert_eq!(
            first.pack,
            second.pack,
            "{} optimization must be deterministic",
            path.display()
        );
        let pack = first
            .pack
            .as_ref()
            .unwrap_or_else(|| unreachable!("missing optimized pack"));
        validate_optimized_pack(pack, false);
        count += 1;
    }
    assert!(count >= 20, "expected repository examples, found {count}");
}

#[test]
#[allow(clippy::too_many_lines)]
fn every_example_compiles_deterministically_through_source_modules() {
    let examples = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples");
    let mut count = 0_usize;
    for entry in fs::read_dir(&examples).unwrap_or_else(|error| panic!("read examples: {error}")) {
        let path = entry
            .unwrap_or_else(|error| panic!("read example entry: {error}"))
            .path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("bsl") {
            continue;
        }
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let file = SourceFile {
            path: path.to_string_lossy().into_owned(),
            source,
        };
        for optimize in [false, true] {
            let options = CompileOptions {
                optimize,
                ..CompileOptions::default()
            };
            let first = compile_source_modules_with_options(&file, &[], options);
            assert!(
                first.diagnostics.is_empty(),
                "{} optimize={optimize}: {:?}",
                path.display(),
                first.diagnostics
            );
            let second = compile_source_modules_with_options(&file, &[], options);
            assert!(
                second.diagnostics.is_empty(),
                "{} optimize={optimize}: {:?}",
                path.display(),
                second.diagnostics
            );
            assert_eq!(
                first.pack,
                second.pack,
                "{} optimize={optimize}: source compilation must be deterministic",
                path.display()
            );
            let pack = first
                .pack
                .as_ref()
                .unwrap_or_else(|| unreachable!("missing source pack"));
            validate_optimized_pack(pack, false);
        }
        count += 1;
    }
    assert!(count >= 20, "expected repository examples, found {count}");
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

    let optimized = compile_with_options(
        SOURCE,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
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
    let through_files = compile_files_with_options(
        &files,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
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
    let output = compile_files_with_options(
        &files,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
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
fn main() { raw { say direct; }; }";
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
    let output = compile_files_with_options(
        &files,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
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
    let output = compile_with_options(
        source,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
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
fn inlining_remaps_execute_matrix_anchors() {
    let source = "\
namespace matrixinline;
use std.exe;
use std.anchor;
fn place() {
    let spot = anchor.spawn(1, 64, -2);
    execute as [@e, @a] at spot {
        set_global_score(\"anchor\", 1);
    };
    anchor.destroy(spot);
}

fn main() {
    place();
}";
    let output = compile_with_options(
        source,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output
        .pack
        .as_ref()
        .unwrap_or_else(|| unreachable!("missing pack"));
    assert!(
        artifact(
            pack,
            "data/matrixinline/functions/__bs/internal/place.mcfunction"
        )
        .is_none()
    );
    let main = artifact(pack, "data/matrixinline/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    assert!(main.contains("bs.matrixinline.main.a0"));
    assert!(!main.contains("bs.matrixinline.place.a0"));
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
    let direct = compile_files_with_options(
        &files,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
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
    let optimized_from_ir = compile_ir_files_with_options(
        &[plain_bundle],
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
    assert!(
        optimized_from_ir.diagnostics.is_empty(),
        "{:?}",
        optimized_from_ir.diagnostics
    );
    assert_eq!(optimized_from_ir.pack, direct.pack);

    let optimized_ir = compile_files_to_ir_with_options(
        &files,
        CompileOptions {
            optimize: true,
            ..CompileOptions::default()
        },
    );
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

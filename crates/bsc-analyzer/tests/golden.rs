//! End-to-end analyzer tests against checked-in data-pack goldens.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for diagnostic
// lists; `is_empty` is clearer in these test assertions.
#![allow(clippy::assert_is_empty)]

use bsc_analyzer::{
    SourceFile, compile, compile_files, compile_files_to_ir, compile_ir_files,
    compile_source_modules,
};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

const HELLO_SOURCE: &str = include_str!("../../../examples/hello.bsl");

const HELLO_PATHS: [&str; 49] = [
    "pack.mcmeta",
    "data/say-some/functions/__bs/async/main/0.mcfunction",
    "data/say-some/functions/__bs/async/main/1.mcfunction",
    "data/say-some/functions/__bs/async/main/load.mcfunction",
    "data/say-some/functions/__bs/async/main/save.mcfunction",
    "data/say-some/functions/main.mcfunction",
    "data/say-some/functions/__bs/task/main_cleanup.mcfunction",
    "data/say-some/functions/__bs/task/main_resume.mcfunction",
    "data/say-some/functions/__bs/fail/task_limit.mcfunction",
    "data/say-some/functions/__bs/fail/task_cancelled.mcfunction",
    "data/say-some/functions/__bs/task/alloc.mcfunction",
    "data/say-some/functions/__bs/task/save_slot.mcfunction",
    "data/say-some/functions/__bs/task/remove_slot.mcfunction",
    "data/say-some/functions/__bs/task/cleanup_context.mcfunction",
    "data/say-some/functions/__bs/task/capture_context.mcfunction",
    "data/say-some/functions/__bs/task/probe_handle.mcfunction",
    "data/say-some/functions/__bs/task/request_cancel.mcfunction",
    "data/say-some/functions/__bs/task/retain_handle.mcfunction",
    "data/say-some/functions/__bs/task/release_handle.mcfunction",
    "data/say-some/functions/__bs/task/drop_slot.mcfunction",
    "data/say-some/functions/__bs/task/release_drop_result.mcfunction",
    "data/say-some/functions/__bs/task/apply_shape.mcfunction",
    "data/say-some/functions/__bs/task/walk.mcfunction",
    "data/say-some/functions/__bs/task/prepare_segment.mcfunction",
    "data/say-some/functions/__bs/task/cancel_current.mcfunction",
    "data/say-some/functions/__bs/task/cancel_propagated.mcfunction",
    "data/say-some/functions/__bs/task/release_frames.mcfunction",
    "data/say-some/functions/__bs/task/save_dispatch.mcfunction",
    "data/say-some/functions/__bs/task/release_frame/0.mcfunction",
    "data/say-some/functions/__bs/task/finalize_task.mcfunction",
    "data/say-some/functions/__bs/task/run_task_current.mcfunction",
    "data/say-some/functions/__bs/task/load_dispatch.mcfunction",
    "data/say-some/functions/__bs/task/wait_condition_dispatch.mcfunction",
    "data/say-some/functions/__bs/task/drive.mcfunction",
    "data/say-some/functions/__bs/task/drive_frame_complete.mcfunction",
    "data/say-some/functions/__bs/task/drive_pop_frame.mcfunction",
    "data/say-some/functions/__bs/task/drive_root_complete.mcfunction",
    "data/say-some/functions/__bs/task/drive_run_child.mcfunction",
    "data/say-some/functions/__bs/task/check_ready_raw.mcfunction",
    "data/say-some/functions/__bs/task/check_wait.mcfunction",
    "data/say-some/functions/__bs/task/check_wait_ticks.mcfunction",
    "data/say-some/functions/__bs/task/check_wait_until.mcfunction",
    "data/say-some/functions/__bs/task/check_wait_task.mcfunction",
    "data/say-some/functions/__bs/task/check_wait_task_done.mcfunction",
    "data/say-some/functions/__bs/task/scheduler.mcfunction",
    "data/say-some/functions/__bs/tick.mcfunction",
    "data/say-some/functions/__bs/init.mcfunction",
    "data/minecraft/tags/functions/load.json",
    "data/minecraft/tags/functions/tick.json",
];

const STDLIB_SOURCE: &str = include_str!("fixtures/stdlib_source.bsl");

const STDLIB_PATHS: [&str; 18] = [
    "pack.mcmeta",
    "data/stdgolden/functions/main.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/1.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/2.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/3.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/4.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/5.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/6.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/7.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/8.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/9.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/10.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/11.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/12.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/13.mcfunction",
    "data/stdgolden/functions/__bs/blocks/main/14.mcfunction",
    "data/stdgolden/functions/__bs/init.mcfunction",
    "data/minecraft/tags/functions/load.json",
];

const STORAGE_TARGET_BLOCKS: [&str; 20] = [
    "minecraft:chest",
    "minecraft:trapped_chest",
    "minecraft:barrel",
    "minecraft:shulker_box",
    "minecraft:white_shulker_box",
    "minecraft:orange_shulker_box",
    "minecraft:magenta_shulker_box",
    "minecraft:light_blue_shulker_box",
    "minecraft:yellow_shulker_box",
    "minecraft:lime_shulker_box",
    "minecraft:pink_shulker_box",
    "minecraft:gray_shulker_box",
    "minecraft:light_gray_shulker_box",
    "minecraft:cyan_shulker_box",
    "minecraft:purple_shulker_box",
    "minecraft:blue_shulker_box",
    "minecraft:brown_shulker_box",
    "minecraft:green_shulker_box",
    "minecraft:red_shulker_box",
    "minecraft:black_shulker_box",
];

#[test]
fn hello_pack_matches_golden_files_in_deterministic_order() {
    let first = compile(HELLO_SOURCE);
    let second = compile(HELLO_SOURCE);
    assert!(first.diagnostics.is_empty());
    let pack = first.pack.clone().unwrap_or_else(|| unreachable!());
    assert_eq!(first.pack, second.pack);
    assert_eq!(pack.namespace, "say-some");
    assert_eq!(pack.entry, "data/say-some/functions/main.mcfunction");
    let actual_paths: Vec<&str> = pack
        .files
        .iter()
        .map(|artifact| artifact.path.as_str())
        .collect();
    assert_eq!(actual_paths, HELLO_PATHS);

    let golden_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join("hello");
    for artifact in &pack.files {
        let expected_path = golden_root.join(&artifact.path);
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", expected_path.display()));
        // A Windows checkout without LF attributes must compare as LF text.
        let expected = expected.replace("\r\n", "\n");
        assert_eq!(artifact.contents, expected, "{}", artifact.path);
    }
}

#[test]
fn source_stdlib_pack_matches_golden_files() {
    let root = SourceFile {
        path: "stdlib_source.bsl".to_owned(),
        source: STDLIB_SOURCE.to_owned(),
    };
    let first = compile_source_modules(&root, &[]);
    let second = compile_source_modules(&root, &[]);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    assert!(second.diagnostics.is_empty(), "{:?}", second.diagnostics);
    assert_eq!(first.pack, second.pack);
    let pack = first
        .pack
        .unwrap_or_else(|| unreachable!("source compilation should emit a pack"));
    let actual_paths: Vec<&str> = pack
        .files
        .iter()
        .map(|artifact| artifact.path.as_str())
        .collect();
    assert_eq!(actual_paths, STDLIB_PATHS);
    let golden_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("golden")
        .join("stdlib");
    for artifact in &pack.files {
        let expected_path = golden_root.join(&artifact.path);
        let expected = fs::read_to_string(&expected_path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", expected_path.display()));
        let expected = expected.replace("\r\n", "\n");
        assert_eq!(artifact.contents, expected, "{}", artifact.path);
    }
}

#[test]
fn failed_compilation_returns_diagnostics_and_no_pack() {
    let source = "\
namespace ns;
use std.time;
fn main() {
    await wait(0);
}";
    let output = compile(source);
    assert!(output.pack.is_none());
    assert_eq!(output.diagnostics.len(), 1);
    assert_eq!(output.diagnostics[0].code, "BSL3103");
    assert_eq!(output.diagnostics[0].severity.as_str(), "error");
}

#[test]
fn program_without_await_emits_only_a_plain_main_function() {
    let source = "\
namespace plain;
use std.exe;
fn main() {
    tellraw(@a, \"hi\");
}";
    let output = compile(source);
    assert!(output.diagnostics.is_empty());
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let paths: Vec<&str> = pack
        .files
        .iter()
        .map(|artifact| artifact.path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec!["pack.mcmeta", "data/plain/functions/main.mcfunction",]
    );
    let main = &pack.files[1].contents;
    assert_eq!(main, "tellraw @a {\"text\":\"hi\"}\n");
}

#[test]
fn included_files_merge_namespaces_and_visibility_controls_function_paths() {
    let main = SourceFile {
        path: "main.bsl".to_owned(),
        source: "\
namespace app;
use std.exe;
fn helper() { raw { say internal; }; }
pub fn exported() { helper(); }
fn main() { exported(); }
"
        .to_owned(),
    };
    let library = SourceFile {
        path: "lib.bsl".to_owned(),
        source: "\
namespace lib;
use std.exe;
pub fn greet() { raw { say lib; }; }
fn main() { greet(); }
"
        .to_owned(),
    };
    let output = compile_files(&[main, library]);
    assert!(output.diagnostics.is_empty());
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    assert_eq!(pack.namespace, "app");
    assert_eq!(pack.namespaces, ["app", "lib"]);
    assert_eq!(pack.entry, "data/app/functions/main.mcfunction");
    let paths: Vec<&str> = pack.files.iter().map(|file| file.path.as_str()).collect();
    assert!(paths.contains(&"data/app/functions/exported.mcfunction"));
    assert!(paths.contains(&"data/app/functions/__bs/internal/helper.mcfunction"));
    assert!(paths.contains(&"data/lib/functions/greet.mcfunction"));
    assert!(paths.contains(&"data/lib/functions/main.mcfunction"));
    let main_text = pack
        .files
        .iter()
        .find(|file| file.path == "data/app/functions/main.mcfunction")
        .map_or_else(|| unreachable!(), |file| file.contents.as_str());
    assert_eq!(
        main_text,
        "scoreboard players set #__bs_depth bs.__runtime 1\n\
scoreboard players set #__bs_failed bs.__runtime 0\n\
data modify storage bs:__frames frames set value {}\n\
execute if score #__bs_failed bs.__runtime matches 1 run return 0\n\
execute if score #__bs_failed bs.__runtime matches 1 run return 0\n\
execute if score #__bs_depth bs.__runtime matches 64.. run function app:__bs/fail/recursion_limit\n\
execute if score #__bs_depth bs.__runtime matches 64.. run return 0\n\
scoreboard players add #__bs_depth bs.__runtime 1\n\
function app:exported\n\
scoreboard players remove #__bs_depth bs.__runtime 1\n\
execute if score #__bs_failed bs.__runtime matches 1 run return 0\n"
    );
    let helper_text = pack
        .files
        .iter()
        .find(|file| file.path == "data/app/functions/__bs/internal/helper.mcfunction")
        .map_or_else(|| unreachable!(), |file| file.contents.as_str());
    assert_eq!(
        helper_text,
        "execute if score #__bs_failed bs.__runtime matches 1 run return 0\nsay internal\n"
    );
}

#[test]
fn duplicate_namespace_across_sources_is_rejected_with_a_located_diagnostic() {
    let first = SourceFile {
        path: "one.bsl".to_owned(),
        source: "namespace same;\nfn main() {}\n".to_owned(),
    };
    let second = SourceFile {
        path: "two.bsl".to_owned(),
        source: "namespace same;\nfn main() {}\n".to_owned(),
    };
    let output = compile_files(&[first, second]);
    assert!(output.pack.is_none());
    assert_eq!(output.diagnostics.len(), 1);
    assert_eq!(output.diagnostics[0].path, "two.bsl");
    assert_eq!(output.diagnostics[0].diagnostic.code, "BSL3007");
}

#[test]
fn async_mains_from_multiple_namespaces_share_one_scheduler() {
    let first = SourceFile {
        path: "first.bsl".to_owned(),
        source: "\
namespace first;
use std.time;
async fn main() { await wait(20); }
"
        .to_owned(),
    };
    let second = SourceFile {
        path: "second.bsl".to_owned(),
        source: "\
namespace second;
use std.time;
async fn main() { await wait(20); }
"
        .to_owned(),
    };
    let output = compile_files(&[first, second]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    let load = contents("data/minecraft/tags/functions/load.json");
    assert!(load.contains("first:__bs/init"), "{load}");
    assert!(load.contains("second:__bs/init"), "{load}");
    let tick = contents("data/minecraft/tags/functions/tick.json");
    assert_eq!(tick, "{\"values\":[\"first:__bs/tick\"]}\n");
    let scheduler = contents("data/first/functions/__bs/task/scheduler.mcfunction");
    assert!(scheduler.contains("mains.first"), "{scheduler}");
    assert!(scheduler.contains("mains.second"), "{scheduler}");
    for shared in ["scheduler", "alloc", "drive"] {
        assert!(
            !pack.files.iter().any(|file| {
                file.path == format!("data/second/functions/__bs/task/{shared}.mcfunction")
            }),
            "shared task helper `{shared}` must live only in the helper namespace"
        );
    }
}

#[test]
fn runtime_locals_emit_scoreboard_initialization_and_operations() {
    let source = "\
namespace calc;
fn main() {
    let x = 2;
    let y = x * 3;
    y = y / x;
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let paths: Vec<&str> = pack.files.iter().map(|file| file.path.as_str()).collect();
    assert!(paths.contains(&"data/calc/functions/__bs/init.mcfunction"));
    assert!(paths.contains(&"data/minecraft/tags/functions/load.json"));
    assert!(!paths.contains(&"data/minecraft/tags/functions/tick.json"));
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/calc/functions/main.mcfunction")
        .map_or_else(|| unreachable!(), |file| file.contents.as_str());
    assert!(main.contains("scoreboard players set #main.__local.0 bs.calc.vars 2\n"));
    assert!(main.contains(
        "scoreboard players operation #main.__tmp.1 bs.calc.vars = #main.__local.0 bs.calc.vars\n"
    ));
    assert!(main.contains("execute if score #main.__local.0 bs.calc.vars matches 0 run scoreboard players set #main.__tmp.2 bs.calc.vars 0\n"));
    assert!(main.contains("execute unless score #main.__local.0 bs.calc.vars matches 0 run scoreboard players operation #main.__tmp.2 bs.calc.vars /= #main.__local.0 bs.calc.vars\n"));
    let init = pack
        .files
        .iter()
        .find(|file| file.path == "data/calc/functions/__bs/init.mcfunction")
        .map_or_else(|| unreachable!(), |file| file.contents.as_str());
    assert_eq!(init, "scoreboard objectives add bs.calc.vars dummy\n");
    let load = pack
        .files
        .iter()
        .find(|file| file.path == "data/minecraft/tags/functions/load.json")
        .map_or_else(|| unreachable!(), |file| file.contents.as_str());
    assert_eq!(load, "{\"values\":[\"calc:__bs/init\"]}\n");
}

#[test]
fn if_else_generates_branch_blocks_and_condition_guards() {
    let source = "\
namespace branchy;
use std.exe;
fn main() {
    let x = 1;
    if x < 2 {
        raw { say small; };
    } else {
        raw { say big; };
    }
    raw { say done; };
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let paths: Vec<&str> = pack.files.iter().map(|file| file.path.as_str()).collect();
    for path in [
        "data/branchy/functions/__bs/blocks/main/1.mcfunction",
        "data/branchy/functions/__bs/blocks/main/2.mcfunction",
        "data/branchy/functions/__bs/blocks/main/3.mcfunction",
    ] {
        assert!(paths.contains(&path), "{path}");
    }
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    let main = contents("data/branchy/functions/main.mcfunction");
    assert!(main.contains("scoreboard players set #main.__tmp.1 bs.branchy.vars 0\n"));
    assert!(main.contains(
        "execute if score #main.__local.0 bs.branchy.vars < #main.__tmp.0 bs.branchy.vars run scoreboard players set #main.__tmp.1 bs.branchy.vars 1\n"
    ));
    assert!(main.contains(
        "execute if score #main.__tmp.1 bs.branchy.vars matches 1 run function branchy:__bs/blocks/main/1\n"
    ));
    assert!(main.contains(
        "execute if score #main.__tmp.1 bs.branchy.vars matches 0 run function branchy:__bs/blocks/main/2\n"
    ));
    assert_eq!(
        contents("data/branchy/functions/__bs/blocks/main/1.mcfunction"),
        "say small\nfunction branchy:__bs/blocks/main/3\n"
    );
    assert_eq!(
        contents("data/branchy/functions/__bs/blocks/main/2.mcfunction"),
        "say big\nfunction branchy:__bs/blocks/main/3\n"
    );
    assert_eq!(
        contents("data/branchy/functions/__bs/blocks/main/3.mcfunction"),
        "say done\n"
    );
}

#[test]
fn while_emits_a_bounded_counter_and_tail_dispatch() {
    let source = "\
namespace loops;
fn main() {
    let i = 0;
    while i < 3 {
        i = i + 1;
    }
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    let main = contents("data/loops/functions/main.mcfunction");
    assert!(main.contains("scoreboard players set #main.__local.0 bs.loops.vars 0\n"));
    assert!(main.contains("scoreboard players set #main.__local.1 bs.loops.vars 1000\n"));
    assert!(main.contains("scoreboard players set #main.__local.2 bs.loops.vars 0\n"));
    assert!(main.ends_with("function loops:__bs/blocks/main/1\n"));
    let condition = contents("data/loops/functions/__bs/blocks/main/1.mcfunction");
    assert!(condition.contains(
        "execute if score #main.__local.1 bs.loops.vars matches ..0 run function loops:__bs/blocks/main/3\n"
    ));
    assert!(condition.contains("scoreboard players set #main.__tmp.1 bs.loops.vars 0\n"));
    assert!(condition.contains(
        "execute if score #main.__local.1 bs.loops.vars matches 1.. if score #main.__local.0 bs.loops.vars < #main.__tmp.0 bs.loops.vars run scoreboard players set #main.__tmp.1 bs.loops.vars 1\n"
    ));
    assert!(condition.contains(
        "execute if score #main.__local.1 bs.loops.vars matches 1.. if score #main.__tmp.1 bs.loops.vars matches 1 run function loops:__bs/blocks/main/2\n"
    ));
    assert!(condition.contains(
        "execute if score #main.__local.1 bs.loops.vars matches 1.. if score #main.__tmp.1 bs.loops.vars matches 0 run function loops:__bs/blocks/main/3\n"
    ));
    let body = contents("data/loops/functions/__bs/blocks/main/2.mcfunction");
    assert!(body.ends_with(
        "scoreboard players remove #main.__local.1 bs.loops.vars 1\nfunction loops:__bs/blocks/main/1\n"
    ));
    assert_eq!(
        contents("data/loops/functions/__bs/blocks/main/3.mcfunction"),
        "execute if score #main.__local.2 bs.loops.vars matches 1 run return 0\n\
scoreboard players set #main.__local.2 bs.loops.vars 1\n"
    );
}

#[test]
fn typed_functions_use_static_parameter_and_result_slots() {
    let source = "\
namespace abi;
fn add(a: Int, b: Int) -> Int {
    return a + b;
}
fn main() {
    let x = add(1, 2);
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/abi/functions/__bs/internal/add.mcfunction"),
        "execute if score #__bs_failed bs.__runtime matches 1 run return 0\n\
scoreboard players operation #add.__tmp.0 bs.abi.vars = #add.__local.0 bs.abi.vars\n\
scoreboard players operation #add.__tmp.0 bs.abi.vars += #add.__local.1 bs.abi.vars\n\
scoreboard players operation #add.__result bs.abi.vars = #add.__tmp.0 bs.abi.vars\n"
    );
    assert_eq!(
        contents("data/abi/functions/main.mcfunction"),
        "scoreboard players set #__bs_depth bs.__runtime 1\n\
scoreboard players set #__bs_failed bs.__runtime 0\n\
data modify storage bs:__frames frames set value {}\n\
execute if score #__bs_failed bs.__runtime matches 1 run return 0\n\
scoreboard players set #main.__tmp.0 bs.abi.vars 1\n\
scoreboard players set #main.__tmp.1 bs.abi.vars 2\n\
execute if score #__bs_failed bs.__runtime matches 1 run return 0\n\
execute if score #__bs_depth bs.__runtime matches 64.. run function abi:__bs/fail/recursion_limit\n\
execute if score #__bs_depth bs.__runtime matches 64.. run return 0\n\
scoreboard players add #__bs_depth bs.__runtime 1\n\
scoreboard players operation #add.__local.0 bs.abi.vars = #main.__tmp.0 bs.abi.vars\n\
scoreboard players operation #add.__local.1 bs.abi.vars = #main.__tmp.1 bs.abi.vars\n\
function abi:__bs/internal/add\n\
scoreboard players remove #__bs_depth bs.__runtime 1\n\
scoreboard players operation #__bs_ret bs.__runtime = #add.__result bs.abi.vars\n\
execute if score #__bs_failed bs.__runtime matches 1 run return 0\n\
scoreboard players operation #main.__tmp.2 bs.abi.vars = #__bs_ret bs.__runtime\n\
scoreboard players operation #main.__tmp.3 bs.abi.vars = #main.__tmp.2 bs.abi.vars\n\
scoreboard players operation #main.__local.0 bs.abi.vars = #main.__tmp.3 bs.abi.vars\n"
    );
    assert_eq!(
        contents("data/abi/functions/__bs/init.mcfunction"),
        "scoreboard objectives add bs.abi.vars dummy\n\
scoreboard objectives add bs.__runtime dummy\n\
scoreboard players set #__bs_depth bs.__runtime 0\n\
scoreboard players set #__bs_failed bs.__runtime 0\n"
    );
}

#[test]
fn typed_call_results_are_copied_before_the_next_call() {
    let source = "\
namespace abi2;
fn twice(v: Int) -> Int {
    return v + v;
}
fn main() {
    let total = twice(1) + twice(2);
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/abi2/functions/main.mcfunction")
        .map_or_else(|| unreachable!(), |file| file.contents.as_str());
    let first_copy = main
        .find("scoreboard players operation #main.__tmp.2 bs.abi2.vars = #main.__tmp.1 bs.abi2.vars\n")
        .unwrap_or_else(|| unreachable!());
    let second_call = main
        .rfind("function abi2:__bs/internal/twice\n")
        .unwrap_or_else(|| unreachable!());
    assert!(first_copy < second_call, "{main}");
    assert!(main.contains(
        "scoreboard players operation #main.__tmp.4 bs.abi2.vars = #__bs_ret bs.__runtime\n"
    ));
}

#[test]
fn execute_block_emits_a_prefixed_call_and_a_separate_function() {
    let source = "\
namespace exe;
use std.exe;
fn main() {
    execute as @a positioned 0 64 0 {
        tellraw(self, \"hi\");
    };
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/exe/functions/main.mcfunction"),
        "execute as @a positioned 0 64 0 run function exe:__bs/internal/__bs_block_0\n"
    );
    assert_eq!(
        contents("data/exe/functions/__bs/internal/__bs_block_0.mcfunction"),
        "tellraw @s {\"text\":\"hi\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/exe/functions/__bs/init.mcfunction")
    );
}

#[test]
fn restricted_select_refines_tellraw_and_execute_as_selectors() {
    let source = "\
namespace sel;
use std.exe;
const LOW = 10;
const HIGH = 20;
fn main() {
    tellraw(select(@a, p => p.scores.bs.hero >= LOW && p.scores.bs.hero < HIGH), \"hi\");
    execute as select(@e, p => p.type == \"minecraft:zombie\" && p.tag == \"marked\") {
        raw { say z; };
    };
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/sel/functions/main.mcfunction"),
        "tellraw @a[scores={bs.hero=10..19}] {\"text\":\"hi\"}\n\
execute as @e[type=minecraft:zombie,tag=marked] run function sel:__bs/internal/__bs_block_0\n"
    );
    assert_eq!(
        contents("data/sel/functions/__bs/internal/__bs_block_0.mcfunction"),
        "say z\n"
    );
}

#[test]
fn selector_constants_lower_without_runtime_storage() {
    let source = "\
namespace selconst;
use std.exe;
const ALL = @a;
const NORMAL = select(@a, p => p.gamemode != \"spectator\");
const ZOMBIES = select(@e, p => p.type == \"minecraft:zombie\");
fn main() {
    execute as NORMAL {
        tellraw(ALL, \"inside\");
    };
    tellraw(ALL, \"outside\");
    mc_kill(ZOMBIES);
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let paths: Vec<&str> = pack
        .files
        .iter()
        .map(|artifact| artifact.path.as_str())
        .collect();
    assert_eq!(
        paths,
        vec![
            "pack.mcmeta",
            "data/selconst/functions/main.mcfunction",
            "data/selconst/functions/__bs/internal/__bs_block_0.mcfunction",
        ]
    );
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/selconst/functions/main.mcfunction"),
        "execute as @a[gamemode=!spectator] run function selconst:__bs/internal/__bs_block_0\n\
tellraw @a {\"text\":\"outside\"}\n\
kill @e[type=minecraft:zombie]\n"
    );
    assert_eq!(
        contents("data/selconst/functions/__bs/internal/__bs_block_0.mcfunction"),
        "tellraw @a {\"text\":\"inside\"}\n"
    );
}

#[test]
fn restricted_select_accepts_negative_type_and_tag_predicates() {
    let source = "\
namespace selneg;
use std.exe;
fn main() {
    tellraw(select(@e, p => p.type == \"minecraft:cow\" && p.tag != \"marked\"), \"negative\");
    execute as select(@e, p => p.type != \"minecraft:zombie\" && p.tag == \"kept\") {
        raw { say kept; };
    };
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/selneg/functions/main.mcfunction"),
        "tellraw @e[type=minecraft:cow,tag=!marked] {\"text\":\"negative\"}\n\
execute as @e[type=!minecraft:zombie,tag=kept] run function selneg:__bs/internal/__bs_block_0\n"
    );
    assert_eq!(
        contents("data/selneg/functions/__bs/internal/__bs_block_0.mcfunction"),
        "say kept\n"
    );
}

#[test]
fn restricted_select_accepts_multiple_tag_predicates() {
    let source = "\
namespace multtag;
use std.exe;
fn main() {
    execute as select(@e, p => p.tag == \"selprobe_a\" && p.tag == \"selprobe_b\" && p.tag != \"selprobe_blocked\" && p.tag != \"selprobe_other\") {
        raw { say matched; };
    };
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/multtag/functions/main.mcfunction"),
        "execute as @e[tag=selprobe_a,tag=selprobe_b,tag=!selprobe_blocked,tag=!selprobe_other] run function multtag:__bs/internal/__bs_block_0\n"
    );
    assert_eq!(
        contents("data/multtag/functions/__bs/internal/__bs_block_0.mcfunction"),
        "say matched\n"
    );
}

#[test]
fn restricted_select_accepts_multiple_negative_type_predicates() {
    let source = "\
namespace multtypneg;
use std.exe;
fn main() {
    execute as select(@e, p => p.type != \"minecraft:zombie\" && p.type != \"minecraft:cow\" && p.type != \"minecraft:pig\") {
        raw { say excluded; };
    };
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/multtypneg/functions/main.mcfunction"),
        "execute as @e[type=!minecraft:cow,type=!minecraft:pig,type=!minecraft:zombie] run function multtypneg:__bs/internal/__bs_block_0\n"
    );
    assert_eq!(
        contents("data/multtypneg/functions/__bs/internal/__bs_block_0.mcfunction"),
        "say excluded\n"
    );
}

#[test]
fn restricted_select_evaluates_compile_time_score_bound_expressions() {
    let source = "\
namespace selarith;
use std.exe;
const BASE = 5;
fn main() {
    tellraw(select(@e, p => p.scores.bs.hero >= BASE + 1 && p.scores.bs.hero < BASE * 3), \"arith\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/selarith/functions/main.mcfunction"),
        "tellraw @e[scores={bs.hero=6..14}] {\"text\":\"arith\"}\n"
    );
}

#[test]
fn async_control_flow_uses_async_blocks_and_only_resumes_suspend_targets() {
    let source = "\
namespace coro;
use std.time;
async fn main() {
    let i = 0;
    if i < 1 {
        await wait(1);
    } else {
        await wait(3);
    }
    while i < 2 {
        i = i + 1;
        await wait(2);
    }
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/coro/functions/__bs/tick.mcfunction"),
        "function coro:__bs/task/scheduler\n"
    );
    assert_eq!(
        contents("data/coro/functions/__bs/async/main/4.mcfunction"),
        "function coro:__bs/async/main/3\n"
    );
    assert_eq!(
        contents("data/coro/functions/__bs/async/main/5.mcfunction"),
        "function coro:__bs/async/main/3\n"
    );
    assert_eq!(
        contents("data/coro/functions/__bs/async/main/9.mcfunction"),
        "scoreboard players remove #main.__local.1 bs.coro.vars 1\n\
function coro:__bs/async/main/6\n"
    );
    assert!(
        contents("data/coro/functions/__bs/async/main/1.mcfunction")
            .contains("scoreboard players add #__bs_due bs.__tasks 1\n")
    );
    assert!(
        contents("data/coro/functions/__bs/async/main/1.mcfunction")
            .contains("data modify storage bs:__tasks current.frames[0].state set value 4\n")
    );
    assert!(
        contents("data/coro/functions/__bs/async/main/2.mcfunction")
            .contains("data modify storage bs:__tasks current.frames[0].state set value 5\n")
    );
    assert!(
        contents("data/coro/functions/__bs/init.mcfunction")
            .contains("scoreboard objectives add bs.coro.vars dummy\n")
    );
}

#[test]
fn runtime_anchor_uses_backend_marker_carrier_and_cleanup() {
    let source = "\
namespace loc;
use std.exe;
fn main() {
    let place = std.anchor.spawn(1, 64, -2);
    execute at place {
        raw { say here; };
    };
    std.anchor.destroy(place);
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/loc/functions/main.mcfunction"),
        "kill @e[type=minecraft:marker,tag=bs.loc.main.a0,limit=1]\n\
summon minecraft:marker 1 64 -2 {Tags:[\"bs.loc.main.a0\"]}\n\
execute at @e[type=minecraft:marker,tag=bs.loc.main.a0,limit=1] run function loc:__bs/internal/__bs_block_0\n\
kill @e[type=minecraft:marker,tag=bs.loc.main.a0,limit=1]\n"
    );
    assert_eq!(
        contents("data/loc/functions/__bs/init.mcfunction"),
        "kill @e[type=minecraft:marker,tag=bs.loc.main.a0,limit=1]\n"
    );
    assert_eq!(
        contents("data/loc/functions/__bs/internal/__bs_block_0.mcfunction"),
        "say here\n"
    );
    assert_eq!(
        contents("data/minecraft/tags/functions/load.json"),
        "{\"values\":[\"loc:__bs/init\"]}\n"
    );
}

#[test]
fn tick_hooks_generate_periodic_dispatch_and_persistent_state_initialization() {
    let source = "\
namespace ticky;
use std.exe;
fn main() {}
hook tick(period = 20) {
    state count = 1;
    count = count + 1;
    if count >= 3 {
        count = 0;
        raw { say periodic; };
    }
}
hook tick {
    let local = 2;
    if local > 1 {
        raw { say every tick; };
    }
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/ticky/functions/__bs/tick.mcfunction"),
        "execute if score #__bs_hook_0.timer bs.ticky.vars matches 1.. run scoreboard players remove #__bs_hook_0.timer bs.ticky.vars 1\n\
execute if score #__bs_hook_0.timer bs.ticky.vars matches 0 run function ticky:__bs/internal/__bs_hook_0\n\
execute if score #__bs_hook_0.timer bs.ticky.vars matches 0 run scoreboard players set #__bs_hook_0.timer bs.ticky.vars 20\n\
execute if score #__bs_hook_1.timer bs.ticky.vars matches 1.. run scoreboard players remove #__bs_hook_1.timer bs.ticky.vars 1\n\
execute if score #__bs_hook_1.timer bs.ticky.vars matches 0 run function ticky:__bs/internal/__bs_hook_1\n\
execute if score #__bs_hook_1.timer bs.ticky.vars matches 0 run scoreboard players set #__bs_hook_1.timer bs.ticky.vars 1\n"
    );
    assert_eq!(
        contents("data/ticky/functions/__bs/init.mcfunction"),
        "scoreboard objectives add bs.ticky.vars dummy\n\
scoreboard players set #__bs_hook_0.__local.0 bs.ticky.vars 1\n\
scoreboard players set #__bs_hook_0.timer bs.ticky.vars 0\n\
scoreboard players set #__bs_hook_1.timer bs.ticky.vars 0\n"
    );
    assert_eq!(
        contents("data/ticky/functions/__bs/blocks/__bs_hook_0/1.mcfunction"),
        "scoreboard players set #__bs_hook_0.__local.0 bs.ticky.vars 0\n\
say periodic\n\
function ticky:__bs/blocks/__bs_hook_0/3\n"
    );
    assert_eq!(
        contents("data/minecraft/tags/functions/tick.json"),
        "{\"values\":[\"ticky:__bs/tick\"]}\n"
    );
    assert_eq!(
        contents("data/minecraft/tags/functions/load.json"),
        "{\"values\":[\"ticky:__bs/init\"]}\n"
    );
}

#[test]
fn tick_hooks_run_after_coroutine_runtime_in_one_namespace_dispatcher() {
    let source = "\
namespace tickcoro;
use std.exe;
use std.time;
async fn main() {
    await wait(1);
}
hook tick {
    raw { say hook; };
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert!(
        contents("data/tickcoro/functions/__bs/tick.mcfunction")
            .starts_with("function tickcoro:__bs/task/scheduler\n")
    );
    assert_eq!(
        contents("data/minecraft/tags/functions/tick.json"),
        "{\"values\":[\"tickcoro:__bs/tick\"]}\n"
    );
    assert!(
        contents("data/tickcoro/functions/__bs/init.mcfunction")
            .contains("scoreboard players set #__bs_hook_0.timer bs.tickcoro.vars 0\n")
    );
}

#[test]
fn advancement_hooks_emit_hurt_and_place_providers_without_tick_registration() {
    let source = "\
namespace events;
use std.exe;
fn main() {}
hook player.hurt(_, _) {
    state seen = 0;
    seen = seen + 1;
    tellraw(self, \"hurt\");
}
hook block.place(_, _) {
    raw { say placed; };
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/events/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:entity_hurt_player\"}},\"rewards\":{\"function\":\"events:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/events/advancements/__bs/hooks/1.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:placed_block\",\"conditions\":{\"location\":[{\"condition\":\"minecraft:location_check\",\"predicate\":{}}]}}},\"rewards\":{\"function\":\"events:__bs/hooks/1\"}}\n"
    );
    assert_eq!(
        contents("data/events/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only events:__bs/hooks/0\n\
function events:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/events/functions/__bs/hooks/1.mcfunction"),
        "advancement revoke @s only events:__bs/hooks/1\n\
function events:__bs/internal/__bs_hook_1\n"
    );
    assert_eq!(
        contents("data/events/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "scoreboard players set #__bs_hook_0.__tmp.0 bs.events.vars 1\n\
scoreboard players operation #__bs_hook_0.__tmp.1 bs.events.vars = #__bs_hook_0.__local.0 bs.events.vars\n\
scoreboard players operation #__bs_hook_0.__tmp.1 bs.events.vars += #__bs_hook_0.__tmp.0 bs.events.vars\n\
scoreboard players operation #__bs_hook_0.__local.0 bs.events.vars = #__bs_hook_0.__tmp.1 bs.events.vars\n\
tellraw @s {\"text\":\"hurt\"}\n"
    );
    assert_eq!(
        contents("data/events/functions/__bs/internal/__bs_hook_1.mcfunction"),
        "say placed\n"
    );
    assert_eq!(
        contents("data/events/functions/__bs/init.mcfunction"),
        "scoreboard objectives add bs.events.vars dummy\n\
scoreboard players set #__bs_hook_0.__local.0 bs.events.vars 0\n"
    );
    assert_eq!(
        contents("data/minecraft/tags/functions/load.json"),
        "{\"values\":[\"events:__bs/init\"]}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn player_hurt_entity_advancement_uses_the_attacker_as_primary_self() {
    let source = "\
namespace attack;
use std.exe;
fn main() {}
hook player.hurt_entity(_, _) {
    tellraw(self, \"hit\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/attack/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:player_hurt_entity\"}},\"rewards\":{\"function\":\"attack:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/attack/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only attack:__bs/hooks/0\n\
function attack:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/attack/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"hit\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn primary_entity_binding_aliases_self_in_tellraw_and_execute_as() {
    let source = "\
namespace alias;
use std.exe;
fn main() {}
hook player.hurt(victim, _) {
    tellraw(victim, \"ouch\");
    execute as victim {
        raw { say aliased; };
    };
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/alias/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:entity_hurt_player\"}},\"rewards\":{\"function\":\"alias:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/alias/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"ouch\"}\n\
execute as @s run function alias:__bs/internal/__bs_block_0\n"
    );
    assert_eq!(
        contents("data/alias/functions/__bs/internal/__bs_block_0.mcfunction"),
        "say aliased\n"
    );
}

#[test]
fn player_kill_entity_advancement_uses_the_attacker_as_primary_binding() {
    let source = "\
namespace kill;
use std.exe;
fn main() {}
hook player.kill_entity(killer, _) {
    tellraw(killer, \"kill\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/kill/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:player_killed_entity\"}},\"rewards\":{\"function\":\"kill:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/kill/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only kill:__bs/hooks/0\n\
function kill:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/kill/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"kill\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn block_interact_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace interact;
use std.exe;
fn main() {}
hook block.interact(user, _) {
    tellraw(user, \"used\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/interact/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:item_used_on_block\",\"conditions\":{\"location\":[{\"condition\":\"minecraft:location_check\",\"predicate\":{}}]}}},\"rewards\":{\"function\":\"interact:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/interact/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only interact:__bs/hooks/0\n\
function interact:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/interact/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"used\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn entity_interact_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace pet;
use std.exe;
fn main() {}
hook entity.interact(player, _) {
    tellraw(player, \"pet\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/pet/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:player_interacted_with_entity\"}},\"rewards\":{\"function\":\"pet:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/pet/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only pet:__bs/hooks/0\n\
function pet:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/pet/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"pet\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn block_interact_hook_accepts_a_generic_block_id_filter() {
    let source = "\
namespace interactfilter;
use std.exe;
fn main() {}
hook block.interact(\"minecraft:beacon\", user, _) {
    tellraw(user, \"used\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/interactfilter/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:item_used_on_block\",\"conditions\":{\"location\":[{\"condition\":\"minecraft:location_check\",\"predicate\":{\"block\":{\"blocks\":[\"minecraft:beacon\"]}}}]}}},\"rewards\":{\"function\":\"interactfilter:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/interactfilter/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"used\"}\n"
    );
}

#[test]
fn block_interact_filter_rejects_unknown_blocks_states_tags_and_other_events() {
    for source in [
        "namespace x; use std.exe; fn main() {} hook block.interact(\"minecraft:not_a_block\", player, _) { };",
        "namespace x; use std.exe; fn main() {} hook block.interact(\"minecraft:oak_stairs[facing=north]\", player, _) { };",
        "namespace x; use std.exe; fn main() {} hook block.interact(\"#minecraft:beacon_base_blocks\", player, _) { };",
        "namespace x; use std.exe; fn main() {} hook player.hurt(\"minecraft:stone\", primary, _) { };",
    ] {
        let output = compile(source);
        assert!(output.pack.is_none(), "{source}");
    }
}

#[test]
fn item_consume_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace consume;
use std.exe;
fn main() {}
hook item.consume(player, _) {
    tellraw(player, \"eaten\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/consume/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:consume_item\"}},\"rewards\":{\"function\":\"consume:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/consume/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only consume:__bs/hooks/0\n\
function consume:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/consume/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"eaten\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn player_using_item_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace using;
use std.exe;
fn main() {}
hook player.using_item(player, _) {
    tellraw(player, \"using\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/using/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:using_item\"}},\"rewards\":{\"function\":\"using:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/using/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only using:__bs/hooks/0\n\
function using:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/using/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"using\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn player_tame_entity_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace tame;
use std.exe;
fn main() {}
hook player.tame_entity(player, _) {
    tellraw(player, \"tamed\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/tame/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:tame_animal\"}},\"rewards\":{\"function\":\"tame:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/tame/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only tame:__bs/hooks/0\n\
function tame:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/tame/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"tamed\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn player_start_riding_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace ride;
use std.exe;
fn main() {}
hook player.start_riding(player, _) {
    tellraw(player, \"riding\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/ride/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:started_riding\"}},\"rewards\":{\"function\":\"ride:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/ride/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only ride:__bs/hooks/0\n\
function ride:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/ride/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"riding\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn player_shot_crossbow_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace shot;
use std.exe;
fn main() {}
hook player.shot_crossbow(player, _) {
    tellraw(player, \"shot\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/shot/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:shot_crossbow\"}},\"rewards\":{\"function\":\"shot:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/shot/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only shot:__bs/hooks/0\n\
function shot:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/shot/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"shot\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn player_inventory_changed_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace inventoryevent;
use std.exe;
fn main() {}
hook player.inventory_changed(player, _) {
    tellraw(player, \"changed\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/inventoryevent/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:inventory_changed\"}},\"rewards\":{\"function\":\"inventoryevent:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/inventoryevent/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only inventoryevent:__bs/hooks/0\n\
function inventoryevent:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/inventoryevent/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"changed\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn player_changed_dimension_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace dimension;
use std.exe;
fn main() {}
hook player.changed_dimension(player, _) {
    tellraw(player, \"changed\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/dimension/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:changed_dimension\"}},\"rewards\":{\"function\":\"dimension:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/dimension/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only dimension:__bs/hooks/0\n\
function dimension:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/dimension/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"changed\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn player_changed_dimension_accepts_named_from_and_to_filters() {
    let source = "\
namespace dimfilter;
use std.exe;
fn main() {}
hook player.changed_dimension(from = \"minecraft:overworld\", to = \"minecraft:the_nether\", player, _) {
    tellraw(player, \"changed\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/dimfilter/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:changed_dimension\",\"conditions\":{\"from\":\"minecraft:overworld\",\"to\":\"minecraft:the_nether\"}}},\"rewards\":{\"function\":\"dimfilter:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/dimfilter/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"changed\"}\n"
    );
}

#[test]
fn player_changed_dimension_accepts_one_sided_dimension_filters() {
    let source = "\
namespace dimonesided;
use std.exe;
fn main() {}
hook player.changed_dimension(to = \"minecraft:the_nether\", player, _) {
    tellraw(player, \"to\");
}
hook player.changed_dimension(from = \"minecraft:the_nether\", player, _) {
    tellraw(player, \"from\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/dimonesided/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:changed_dimension\",\"conditions\":{\"to\":\"minecraft:the_nether\"}}},\"rewards\":{\"function\":\"dimonesided:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/dimonesided/advancements/__bs/hooks/1.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:changed_dimension\",\"conditions\":{\"from\":\"minecraft:the_nether\"}}},\"rewards\":{\"function\":\"dimonesided:__bs/hooks/1\"}}\n"
    );
}

#[test]
fn dimension_hook_filters_reject_invalid_values_other_events_and_duplicates() {
    for source in [
        "namespace x; use std.exe; fn main() {} hook player.changed_dimension(from = \"Overworld\", player, _) { };",
        "namespace x; use std.exe; fn main() {} hook player.changed_dimension(to = \"minecraft:\", player, _) { };",
        "namespace x; use std.exe; fn main() {} hook player.changed_dimension(from = \"minecraft:overworld\", from = \"minecraft:the_nether\", player, _) { };",
        "namespace x; use std.exe; fn main() {} hook player.hurt(from = \"minecraft:overworld\", primary, _) { };",
        "namespace x; use std.exe; fn main() {} hook player.changed_dimension(from = 1, player, _) { };",
        "namespace x; use std.exe; fn main() {} hook block.interact(\"minecraft:beacon\", from = \"minecraft:overworld\", player, _) { };",
        "namespace x; use std.exe; fn main() {} hook player.changed_dimension(from = \"minecraft:overworld\", to = \"minecraft:the_nether\") { };",
    ] {
        let output = compile(source);
        assert!(output.pack.is_none(), "{source}");
    }
}

#[test]
fn player_item_damaged_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace durabilityevent;
use std.exe;
fn main() {}
hook player.item_damaged(player, _) {
    tellraw(player, \"damaged\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/durabilityevent/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:item_durability_changed\"}},\"rewards\":{\"function\":\"durabilityevent:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/durabilityevent/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only durabilityevent:__bs/hooks/0\n\
function durabilityevent:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/durabilityevent/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"damaged\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn player_used_totem_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace totem;
use std.exe;
fn main() {}
hook player.used_totem(player, _) {
    tellraw(player, \"saved\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/totem/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:used_totem\"}},\"rewards\":{\"function\":\"totem:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/totem/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only totem:__bs/hooks/0\n\
function totem:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/totem/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"saved\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn player_filled_bucket_advancement_provider_uses_the_primary_player_binding() {
    let source = "\
namespace bucket;
use std.exe;
fn main() {}
hook player.filled_bucket(player, _) {
    tellraw(player, \"filled\");
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let contents = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str())
    };
    assert_eq!(
        contents("data/bucket/advancements/__bs/hooks/0.json"),
        "{\"criteria\":{\"event\":{\"trigger\":\"minecraft:filled_bucket\"}},\"rewards\":{\"function\":\"bucket:__bs/hooks/0\"}}\n"
    );
    assert_eq!(
        contents("data/bucket/functions/__bs/hooks/0.mcfunction"),
        "advancement revoke @s only bucket:__bs/hooks/0\n\
function bucket:__bs/internal/__bs_hook_0\n"
    );
    assert_eq!(
        contents("data/bucket/functions/__bs/internal/__bs_hook_0.mcfunction"),
        "tellraw @s {\"text\":\"filled\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[test]
fn current_backend_rejects_unavailable_payloads_events_and_interception() {
    let hooks = [
        "hook player.hurt(victim, amount) {}",
        "hook player.hurt_entity(attacker, victim) {}",
        "hook player.kill_entity(killer, victim) {}",
        "hook block.place(player, position) {}",
        "hook block.break(player, position) {}",
        "hook entity.hurt(victim, amount) {}",
        "hook player.join(player) {}",
        "hook before player.hurt(victim, amount) -> Bool { return true; }",
    ];
    for hook in hooks {
        let source = format!("namespace ns; use std.exe; fn main() {{}} {hook}");
        let output = compile(&source);
        assert!(output.pack.is_none(), "{hook}");
        assert_eq!(
            output.diagnostics.len(),
            1,
            "{hook}: {:?}",
            output.diagnostics
        );
        assert_eq!(output.diagnostics[0].code, "BSL3022", "{hook}");
    }
}

#[test]
fn current_backend_rejects_second_payloads_for_new_observers_and_remaining_events() {
    let hooks = [
        "hook block.interact(player, position) {}",
        "hook entity.interact(player, target) {}",
        "hook item.consume(player, item) {}",
        "hook player.using_item(player, item) {}",
        "hook player.tame_entity(player, target) {}",
        "hook player.start_riding(player, vehicle) {}",
        "hook player.shot_crossbow(player, item) {}",
        "hook player.inventory_changed(player, item) {}",
        "hook player.changed_dimension(player, dimension) {}",
        "hook player.item_damaged(player, item) {}",
        "hook player.used_totem(player, item) {}",
        "hook player.filled_bucket(player, item) {}",
        "hook player.effects_changed(player, effect) {}",
        "hook player.used_ender_eye(player, target) {}",
        "hook block.bee_nest_destroyed(player, position) {}",
        "hook player.fall_from_height(player, distance) {}",
        "hook player.bred_animals(player, child) {}",
        "hook player.slept_in_bed(player, bed) {}",
        "hook player.traded_with_villager(player, trade) {}",
        "hook player.enchanted_item(player, item) {}",
        "hook player.brewed_potion(player, potion) {}",
        "hook player.constructed_beacon(player, beacon) {}",
        "hook player.levitation(player, effect) {}",
        "hook player.channeled_lightning(player, victims) {}",
        "hook player.ride_entity_in_lava(player, lava) {}",
        "hook player.lightning_strike(player, lightning) {}",
        "hook player.mined_stone(player, stone) {}",
        "hook player.mined_cobblestone(player, block) {}",
        "hook player.mined_deepslate(player, block) {}",
        "hook player.mined_dirt(player, block) {}",
        "hook player.mined_grass_block(player, block) {}",
        "hook player.mined_sand(player, block) {}",
        "hook player.mined_gravel(player, block) {}",
        "hook player.mined_oak_log(player, block) {}",
        "hook player.mined_iron_ore(player, block) {}",
        "hook player.mined_coal_ore(player, block) {}",
        "hook player.mined_copper_ore(player, block) {}",
        "hook player.mined_gold_ore(player, block) {}",
        "hook player.mined_diamond_ore(player, block) {}",
        "hook player.mined_redstone_ore(player, block) {}",
        "hook player.mined_emerald_ore(player, block) {}",
        "hook player.mined_lapis_ore(player, block) {}",
        "hook player.mined_netherrack(player, block) {}",
        "hook player.mined_granite(player, block) {}",
        "hook player.mined_diorite(player, block) {}",
        "hook player.mined_andesite(player, block) {}",
        "hook player.mined_tuff(player, block) {}",
        "hook player.mined_basalt(player, block) {}",
        "hook player.mined_blackstone(player, block) {}",
        "hook player.mined_end_stone(player, block) {}",
        "hook player.mined_obsidian(player, block) {}",
        "hook entity.death(entity) {}",
        "hook player.leave(player) {}",
    ];
    for hook in hooks {
        let source = format!("namespace ns; use std.exe; fn main() {{}} {hook}");
        let output = compile(&source);
        assert!(output.pack.is_none(), "{hook}");
        assert_eq!(
            output.diagnostics.len(),
            1,
            "{hook}: {:?}",
            output.diagnostics
        );
        assert_eq!(output.diagnostics[0].code, "BSL3022", "{hook}");
    }
}

#[test]
fn all_supported_observer_providers_compile_in_one_pack() {
    let providers = [
        ("player.hurt", "entity_hurt_player"),
        ("player.hurt_entity", "player_hurt_entity"),
        ("player.kill_entity", "player_killed_entity"),
        ("block.place", "placed_block"),
        ("block.interact", "item_used_on_block"),
        ("entity.interact", "player_interacted_with_entity"),
        ("item.consume", "consume_item"),
        ("player.using_item", "using_item"),
        ("player.tame_entity", "tame_animal"),
        ("player.start_riding", "started_riding"),
        ("player.shot_crossbow", "shot_crossbow"),
        ("player.inventory_changed", "inventory_changed"),
        ("player.changed_dimension", "changed_dimension"),
        ("player.item_damaged", "item_durability_changed"),
        ("player.used_totem", "used_totem"),
        ("player.filled_bucket", "filled_bucket"),
        ("player.effects_changed", "effects_changed"),
        ("player.used_ender_eye", "used_ender_eye"),
        ("block.bee_nest_destroyed", "bee_nest_destroyed"),
        ("player.fall_from_height", "fall_from_height"),
        ("player.bred_animals", "bred_animals"),
        ("player.slept_in_bed", "slept_in_bed"),
        ("player.traded_with_villager", "villager_trade"),
        ("player.enchanted_item", "enchanted_item"),
        ("player.brewed_potion", "brewed_potion"),
        ("player.target_hit", "target_hit"),
        ("player.constructed_beacon", "construct_beacon"),
        ("player.levitation", "levitation"),
        ("player.channeled_lightning", "channeled_lightning"),
        ("player.ride_entity_in_lava", "ride_entity_in_lava"),
        ("player.lightning_strike", "lightning_strike"),
    ];
    let mut source = String::from("namespace allhooks; use std.exe; fn main() {}\n");
    for (event, _) in providers {
        let _ = writeln!(
            source,
            "hook {event}(player, _) {{ tellraw(player, \"x\"); }}"
        );
    }
    source.push_str("hook tick {}\n");
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let advancement_prefix = "data/allhooks/advancements/__bs/hooks/";
    let advancement_count = pack
        .files
        .iter()
        .filter(|file| file.path.starts_with(advancement_prefix))
        .count();
    assert_eq!(advancement_count, providers.len());
    for (index, (event, trigger)) in providers.iter().enumerate() {
        let path = format!("{advancement_prefix}{index}.json");
        let file = pack
            .files
            .iter()
            .find(|file| file.path == path)
            .unwrap_or_else(|| unreachable!("missing advancement for {event}"));
        assert!(
            file.contents
                .contains(&format!("\"trigger\":\"minecraft:{trigger}\"")),
            "{event}: {}",
            file.contents
        );
    }
}

#[test]
fn player_mined_stone_uses_scoreboard_stat_tick_check_without_advancement() {
    let source = "namespace mined; use std.exe; fn main() {} hook player.mined_stone(player, _) { tellraw(player, \"stone\"); }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path.contains("/advancements/"))
    );
    let init = pack
        .files
        .iter()
        .find(|file| file.path == "data/mined/functions/__bs/init.mcfunction")
        .unwrap_or_else(|| unreachable!("missing init"));
    assert!(
        init.contents
            .contains("scoreboard objectives add bs.mined.mine.0 minecraft.mined:minecraft.stone")
    );
    assert!(
        init.contents
            .contains("scoreboard objectives add bs.mined.mprev.0 dummy")
    );
    let tick = pack
        .files
        .iter()
        .find(|file| file.path == "data/mined/functions/__bs/tick.mcfunction")
        .unwrap_or_else(|| unreachable!("missing tick"));
    assert!(
        tick.contents
            .contains("execute as @a run function mined:__bs/hooks/0_tick")
    );
    let check = pack
        .files
        .iter()
        .find(|file| file.path == "data/mined/functions/__bs/hooks/0_tick.mcfunction")
        .unwrap_or_else(|| unreachable!("missing stat check"));
    assert!(
        check
            .contents
            .contains("scoreboard players operation #delta bs.mined.mprev.0 = @s bs.mined.mine.0")
    );
    assert!(check.contents.contains("execute if score #delta bs.mined.mprev.0 matches 1.. run function mined:__bs/internal/__bs_hook_0"));
    assert!(
        check
            .contents
            .contains("scoreboard players operation @s bs.mined.mprev.0 = @s bs.mined.mine.0")
    );
    let handler = pack
        .files
        .iter()
        .find(|file| file.path == "data/mined/functions/__bs/internal/__bs_hook_0.mcfunction")
        .unwrap_or_else(|| unreachable!("missing handler"));
    assert_eq!(handler.contents, "tellraw @s {\"text\":\"stone\"}\n");
}

#[test]
fn mined_stat_events_map_to_their_vanilla_block_objectives() {
    let blocks = [
        ("player.mined_cobblestone", "minecraft.cobblestone"),
        ("player.mined_deepslate", "minecraft.deepslate"),
        ("player.mined_dirt", "minecraft.dirt"),
        ("player.mined_grass_block", "minecraft.grass_block"),
        ("player.mined_sand", "minecraft.sand"),
        ("player.mined_gravel", "minecraft.gravel"),
        ("player.mined_oak_log", "minecraft.oak_log"),
        ("player.mined_iron_ore", "minecraft.iron_ore"),
        ("player.mined_coal_ore", "minecraft.coal_ore"),
        ("player.mined_copper_ore", "minecraft.copper_ore"),
        ("player.mined_gold_ore", "minecraft.gold_ore"),
        ("player.mined_diamond_ore", "minecraft.diamond_ore"),
        ("player.mined_redstone_ore", "minecraft.redstone_ore"),
        ("player.mined_emerald_ore", "minecraft.emerald_ore"),
        ("player.mined_lapis_ore", "minecraft.lapis_ore"),
        ("player.mined_netherrack", "minecraft.netherrack"),
        ("player.mined_granite", "minecraft.granite"),
        ("player.mined_diorite", "minecraft.diorite"),
        ("player.mined_andesite", "minecraft.andesite"),
        ("player.mined_tuff", "minecraft.tuff"),
        ("player.mined_basalt", "minecraft.basalt"),
        ("player.mined_blackstone", "minecraft.blackstone"),
        ("player.mined_end_stone", "minecraft.end_stone"),
        ("player.mined_obsidian", "minecraft.obsidian"),
    ];
    let mut source = String::from("namespace minedblocks; use std.exe; fn main() {}\n");
    for (event, _) in blocks {
        let _ = writeln!(source, "hook {event}(player, _) {{}}");
    }
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path.contains("/advancements/"))
    );
    let init = pack
        .files
        .iter()
        .find(|file| file.path == "data/minedblocks/functions/__bs/init.mcfunction")
        .unwrap_or_else(|| unreachable!("missing init"));
    for (index, (_, block)) in blocks.iter().enumerate() {
        assert!(init.contents.contains(&format!(
            "scoreboard objectives add bs.minedblocks.mine.{index} minecraft.mined:{block}"
        )));
        assert!(init.contents.contains(&format!(
            "scoreboard objectives add bs.minedblocks.mprev.{index} dummy"
        )));
    }
    let tick = pack
        .files
        .iter()
        .find(|file| file.path == "data/minedblocks/functions/__bs/tick.mcfunction")
        .unwrap_or_else(|| unreachable!("missing tick"));
    assert!(
        tick.contents
            .contains("execute as @a run function minedblocks:__bs/hooks/23_tick")
    );
}

#[test]
fn player_health_condition_lowers_to_data_get_health_in_hook_context() {
    let source = "namespace healthcheck; use std.exe; fn main() {} hook player.hurt(player, _) { if player.health > 14 { tellraw(player, \"high\"); } else { tellraw(player, \"low\"); } }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let init = pack
        .files
        .iter()
        .find(|file| file.path == "data/healthcheck/functions/__bs/init.mcfunction")
        .unwrap_or_else(|| unreachable!("missing init"));
    assert!(
        init.contents
            .contains("scoreboard objectives add bs.healthcheck.vars dummy")
    );
    let handler = pack
        .files
        .iter()
        .find(|file| file.path == "data/healthcheck/functions/__bs/internal/__bs_hook_0.mcfunction")
        .unwrap_or_else(|| unreachable!("missing health handler"));
    assert!(handler.contents.contains(
        "execute store result score #__bs_hook_0.__tmp.0 bs.healthcheck.vars run data get entity @s Health"
    ));
    assert!(handler.contents.contains(
        "execute if score #__bs_hook_0.__tmp.0 bs.healthcheck.vars > #__bs_hook_0.__tmp.1 bs.healthcheck.vars"
    ));
    assert!(
        pack.files
            .iter()
            .any(|file| file.contents.contains("tellraw @s {\"text\":\"high\"}"))
    );
    assert!(
        pack.files
            .iter()
            .any(|file| file.contents.contains("tellraw @s {\"text\":\"low\"}"))
    );
}

#[test]
fn player_health_requires_primary_entity_context() {
    let source = "namespace ns; use std.exe; fn main() { let h = player.health; } hook tick {}";
    let output = compile(source);
    assert!(output.pack.is_none());
    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "BSL3005"),
        "{:?}",
        output.diagnostics
    );
}

#[test]
fn player_y_condition_lowers_to_pos_data_get_in_execute_context() {
    let source = "namespace ycheck; use std.exe; fn main() { execute as @a { if player.y < 60 { tellraw(self, \"low\"); } else { tellraw(self, \"high\"); } }; }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let init = pack
        .files
        .iter()
        .find(|file| file.path == "data/ycheck/functions/__bs/init.mcfunction")
        .unwrap_or_else(|| unreachable!("missing init"));
    assert!(
        init.contents
            .contains("scoreboard objectives add bs.ycheck.vars dummy")
    );
    let handler = pack
        .files
        .iter()
        .find(|file| file.path == "data/ycheck/functions/__bs/internal/__bs_block_0.mcfunction")
        .unwrap_or_else(|| unreachable!("missing y handler"));
    assert!(handler.contents.contains(
        "execute store result score #__bs_block_0.__tmp.0 bs.ycheck.vars run data get entity @s Pos[1]"
    ));
    assert!(handler.contents.contains(
        "execute if score #__bs_block_0.__tmp.0 bs.ycheck.vars < #__bs_block_0.__tmp.1 bs.ycheck.vars"
    ));
    assert!(
        pack.files
            .iter()
            .any(|file| file.contents.contains("tellraw @s {\"text\":\"low\"}"))
    );
    assert!(
        pack.files
            .iter()
            .any(|file| file.contents.contains("tellraw @s {\"text\":\"high\"}"))
    );
}

#[test]
fn stat_hook_emits_per_player_threshold_watcher_and_persistent_state() {
    let source = "namespace statcheck; use std.exe; fn main() {} hook stat(\"minecraft:tune_noteblock\", reaches = 3, player) { tellraw(player, \"third\"); }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let init = pack
        .files
        .iter()
        .find(|file| file.path == "data/statcheck/functions/__bs/init.mcfunction")
        .unwrap_or_else(|| unreachable!("missing init"));
    assert!(init.contents.contains(
        "scoreboard objectives add bs.statcheck.stat.0 minecraft.custom:minecraft.tune_noteblock"
    ));
    assert!(
        init.contents
            .contains("scoreboard objectives add bs.statcheck.sstate.0 dummy")
    );
    assert!(
        init.contents
            .contains("scoreboard players reset * bs.statcheck.sstate.0")
    );
    let tick = pack
        .files
        .iter()
        .find(|file| file.path == "data/statcheck/functions/__bs/tick.mcfunction")
        .unwrap_or_else(|| unreachable!("missing tick"));
    assert!(
        tick.contents
            .contains("execute as @a run function statcheck:__bs/hooks/0_stat")
    );
    let watcher = pack
        .files
        .iter()
        .find(|file| file.path == "data/statcheck/functions/__bs/hooks/0_stat.mcfunction")
        .unwrap_or_else(|| unreachable!("missing stat watcher"));
    assert!(watcher.contents.contains(
        "execute if score @s bs.statcheck.sstate.0 matches 0 if score @s bs.statcheck.stat.0 matches 3.. run scoreboard players set @s bs.statcheck.sstate.0 2"
    ));
    assert!(watcher.contents.contains(
        "execute if score @s bs.statcheck.sstate.0 matches 0 if score @s bs.statcheck.stat.0 matches ..2 run scoreboard players set @s bs.statcheck.sstate.0 1"
    ));
    assert!(watcher.contents.contains(
        "execute if score @s bs.statcheck.sstate.0 matches 1 if score @s bs.statcheck.stat.0 matches 3.. run function statcheck:__bs/internal/__bs_hook_0"
    ));
    assert!(watcher.contents.contains(
        "execute if score @s bs.statcheck.sstate.0 matches 1 if score @s bs.statcheck.stat.0 matches 3.. run scoreboard players set @s bs.statcheck.sstate.0 2"
    ));
    assert!(
        pack.files
            .iter()
            .any(|file| file.contents.contains("tellraw @s {\"text\":\"third\"}"))
    );
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn stat_hook_rearm_adds_rearm_transition_only_when_requested() {
    for (keyword, expected_rearm) in [("false", false), ("true", true)] {
        let source = format!(
            "namespace rearmstat; use std.exe; fn main() {{}} hook stat(\"minecraft:tune_noteblock\", reaches = 3, rearm = {keyword}, player) {{ tellraw(player, \"once\"); }}"
        );
        let output = compile(&source);
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let watcher = pack
            .files
            .iter()
            .find(|file| file.path == "data/rearmstat/functions/__bs/hooks/0_stat.mcfunction")
            .unwrap_or_else(|| unreachable!("missing stat watcher"));
        let rearm_line = "execute if score @s bs.rearmstat.sstate.0 matches 2 if score @s bs.rearmstat.stat.0 matches ..2 run scoreboard players set @s bs.rearmstat.sstate.0 1";
        assert_eq!(
            watcher.contents.contains(rearm_line),
            expected_rearm,
            "unexpected rearm transition for rearm = {keyword}"
        );
        assert!(watcher.contents.contains(
            "execute if score @s bs.rearmstat.sstate.0 matches 0 if score @s bs.rearmstat.stat.0 matches 3.. run scoreboard players set @s bs.rearmstat.sstate.0 2"
        ));
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn stat_hook_rearm_rejects_invalid_option_syntax() {
    for source in [
        "namespace x; fn main() {} hook stat(\"minecraft:time_since_rest\", reaches = 72000, rearm = maybe, player) {}",
        "namespace x; fn main() {} hook stat(\"minecraft:time_since_rest\", reaches = 72000, rearm =, player) {}",
        "namespace x; fn main() {} hook stat(\"minecraft:time_since_rest\", reaches = 72000, rearm = true) {}",
        "namespace x; fn main() {} hook stat(\"minecraft:time_since_rest\", reaches = 72000, rearm true, player) {}",
    ] {
        assert!(compile(source).pack.is_none(), "{source}");
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn insomnia_warning_uses_rearming_time_since_rest_stat_hook() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/phantom_insomnia_warning.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing insomnia warning example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "scoreboard objectives add bs.insomniawarning.stat.0 minecraft.custom:minecraft.time_since_rest",
        "scoreboard objectives add bs.insomniawarning.sstate.0 dummy",
        "scoreboard players reset * bs.insomniawarning.sstate.0",
        "execute as @a run function insomniawarning:__bs/hooks/0_stat",
        "execute if score @s bs.insomniawarning.sstate.0 matches 0 if score @s bs.insomniawarning.stat.0 matches 72000.. run scoreboard players set @s bs.insomniawarning.sstate.0 2",
        "execute if score @s bs.insomniawarning.sstate.0 matches 0 if score @s bs.insomniawarning.stat.0 matches ..71999 run scoreboard players set @s bs.insomniawarning.sstate.0 1",
        "execute if score @s bs.insomniawarning.sstate.0 matches 1 if score @s bs.insomniawarning.stat.0 matches 72000.. run function insomniawarning:__bs/internal/__bs_hook_0",
        "execute if score @s bs.insomniawarning.sstate.0 matches 2 if score @s bs.insomniawarning.stat.0 matches ..71999 run scoreboard players set @s bs.insomniawarning.sstate.0 1",
        "execute at @s run function insomniawarning:__bs/internal/__bs_block_0",
        "tellraw @s {\"text\":\"Insomnia warning: You have not slept for 3 days. Phantoms can now spawn at night.\"}",
        "playsound minecraft:block.note_block.bell master @s ~ ~ ~ 1 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn storage_container_status_reads_items_and_item_stack_limits() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/storage_container_comparator_status.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing storage container example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());

    let hook_files = pack
        .files
        .iter()
        .filter(|file| {
            file.path
                .starts_with("data/containerstatus/advancements/__bs/hooks/")
        })
        .collect::<Vec<_>>();
    assert_eq!(hook_files.len(), STORAGE_TARGET_BLOCKS.len());
    for block in STORAGE_TARGET_BLOCKS {
        let fragment = format!("\"blocks\":[\"{block}\"]");
        let matching = hook_files
            .iter()
            .filter(|file| {
                file.contents
                    .contains("\"trigger\":\"minecraft:item_used_on_block\"")
                    && file.contents.contains(&fragment)
            })
            .count();
        assert_eq!(matching, 1, "expected one hook filter for {block}");
    }

    let predicate_files = pack
        .files
        .iter()
        .filter(|file| {
            file.path
                .starts_with("data/containerstatus/predicates/__bs/")
        })
        .collect::<Vec<_>>();
    assert_eq!(predicate_files.len(), 2);
    let item_condition = "\"condition\":\"minecraft:entity_properties\"";
    let mut counts = predicate_files
        .iter()
        .map(|file| file.contents.matches(item_condition).count())
        .collect::<Vec<_>>();
    counts.sort_unstable();
    assert_eq!(counts, vec![45, 177]);
    let stack_one = predicate_files
        .iter()
        .find(|file| file.contents.matches(item_condition).count() == 177)
        .unwrap_or_else(|| unreachable!("missing stack-one predicate"));
    let stack_sixteen = predicate_files
        .iter()
        .find(|file| file.contents.matches(item_condition).count() == 45)
        .unwrap_or_else(|| unreachable!("missing stack-sixteen predicate"));
    assert!(stack_one.contents.contains("minecraft:stone_sword"));
    assert!(stack_one.contents.contains("minecraft:diamond_pickaxe"));
    assert!(!stack_one.contents.contains("minecraft:ender_pearl"));
    assert!(stack_sixteen.contents.contains("minecraft:ender_pearl"));
    assert!(stack_sixteen.contents.contains("minecraft:oak_sign"));

    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "summon minecraft:marker ~ ~ ~ {Tags:[\"bs_containerstatus_scratch\"]}",
        "kill @e[type=minecraft:marker,tag=bs_containerstatus_scratch]",
        "data get entity @s SelectedItemSlot",
        "data get block ~ ~ ~ Items[{Slot:0b}].Count",
        "data get block ~ ~ ~ Items[{Slot:26b}].Count",
        "from block ~ ~ ~ Items[{Slot:0b}].id",
        "from block ~ ~ ~ Items[{Slot:26b}].id",
        "\"Container signal: \"",
        "\"/15 | occupied slots: \"",
    ] {
        assert!(
            all.contains(expected),
            "missing generated fragment: {expected}"
        );
    }
    assert!(source.contains("signal = (14 * weight) / (64 * total) + 1;"));
    assert!(source.contains("if block_matches(\"minecraft:chest[type=left]\") > 0"));
    assert!(source.contains("execute at each_block(\"minecraft:chest\", 1)"));
    assert!(source.contains("execute at each_block(\"minecraft:trapped_chest\", 1)"));
}

#[test]
fn string_concat_folds_for_tellraw_and_let_text_bindings() {
    let source = "namespace strcheck; use std.exe; const value = -14; fn main() { tellraw(@a, \"value: \" + value); let msg = \"value: \" + value + \"!\"; tellraw(@a, msg); }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/strcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    assert_eq!(
        main.contents,
        "tellraw @a {\"text\":\"value: -14\"}\ntellraw @a {\"text\":\"value: -14!\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/strcheck/functions/__bs/init.mcfunction")
    );
}

#[test]
fn compile_time_text_constants_fold_without_runtime_storage() {
    let source = "\
namespace textconst;
use std.exe;
const PREFIX = \"prefix: \";
const VALUE = 7;
const MESSAGE = \"value: \" + VALUE + \"!\";
fn main() {
    const LOCAL = \"local\";
    tellraw(@a, MESSAGE);
    tellraw(@a, PREFIX);
    tellraw(@a, \"both: \" + PREFIX + LOCAL);
}";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/textconst/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    assert_eq!(
        main.contents,
        "tellraw @a {\"text\":\"value: 7!\"}\n\
         tellraw @a {\"text\":\"prefix: \"}\n\
         tellraw @a {\"text\":\"both: prefix: local\"}\n"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/textconst/functions/__bs/init.mcfunction")
    );
}

#[test]
fn compile_time_text_constants_emit_predicates() {
    let source = r#"namespace textpredicate; use std.exe; const RAIN = "{\"condition\":\"minecraft:weather_check\",\"raining\":true}"; fn main() { if predicate_matches(RAIN) > 0 { tellraw(@a, "rain"); }; }"#;
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all.contains("if predicate textpredicate:__bs/predicate_0"),
        "missing predicate query"
    );
    let predicate = pack
        .files
        .iter()
        .find(|file| file.path == "data/textpredicate/predicates/__bs/predicate_0.json")
        .unwrap_or_else(|| unreachable!("missing text constant predicate"));
    assert_eq!(
        predicate.contents,
        "{\"condition\":\"minecraft:weather_check\",\"raining\":true}\n"
    );
}

#[test]
fn compile_time_json_literal_emits_predicate_with_original_formatting() {
    let source = r#"namespace jsonliteral;
use std.exe;
const MAINHAND = json {
    "condition": "minecraft:entity_properties",
    "entity": "this",
    "predicate": {
        "equipment": {
            "mainhand": {
                "items": ["minecraft:golden_axe"]
            }
        }
    }
};
fn main() {
    if predicate_matches(MAINHAND) > 0 {
        tellraw(@a, "golden axe");
    };
}"#;
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all.contains("if predicate jsonliteral:__bs/predicate_0"),
        "missing JSON literal predicate query"
    );
    let predicate = pack
        .files
        .iter()
        .find(|file| file.path == "data/jsonliteral/predicates/__bs/predicate_0.json")
        .unwrap_or_else(|| unreachable!("missing JSON literal predicate"));
    let body_start = source
        .find("json {")
        .unwrap_or_else(|| unreachable!("missing JSON literal"))
        + "json ".len();
    let body_end = source
        .find("};")
        .unwrap_or_else(|| unreachable!("missing JSON literal terminator"));
    assert_eq!(
        predicate.contents,
        format!("{}\n", &source[body_start..=body_end])
    );
}

#[test]
fn string_const_in_function_rejects_runtime_values_without_a_parse_loop() {
    let source = "namespace ok; use std.exe; fn main () { let a = 1; let b = 2 + a; const msg = \"message: \" + b; }";
    let output = compile(source);
    assert!(output.pack.is_none());
    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "BSL3102"
                && diagnostic
                    .message
                    .contains("string concatenation requires compile-time values")),
        "{:?}",
        output.diagnostics
    );
    assert!(output.diagnostics.len() < 20, "{:?}", output.diagnostics);
}

#[test]
fn block_parser_progresses_after_an_unparseable_statement() {
    let source = "namespace ns; use std.exe; fn main() { \"orphan\"; raw { say ok; }; }";
    let output = compile(source);
    assert!(output.pack.is_none());
    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "BSL2001"),
        "{:?}",
        output.diagnostics
    );
    assert!(output.diagnostics.len() < 20, "{:?}", output.diagnostics);
}

#[test]
fn runtime_tellraw_uses_score_components_for_locals() {
    let source = "namespace strcheck; use std.exe; fn main() { let value = 14; tellraw(@a, \"value: \" + value + \"!\"); }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/strcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    assert!(main.contents.contains(
        "tellraw @a [{\"text\":\"value: \"},{\"score\":{\"name\":\"#main.__local.0\",\"objective\":\"bs.strcheck.vars\"}},{\"text\":\"!\"}]"
    ));
    let init = pack
        .files
        .iter()
        .find(|file| file.path == "data/strcheck/functions/__bs/init.mcfunction")
        .unwrap_or_else(|| unreachable!("missing init"));
    assert!(
        init.contents
            .contains("scoreboard objectives add bs.strcheck.vars dummy")
    );
}

#[test]
fn string_concat_rejects_runtime_locals_with_a_clear_diagnostic() {
    let source = "namespace strcheck; use std.exe; fn main() { let value = 14; let msg = \"value: \" + value; }";
    let output = compile(source);
    assert!(output.pack.is_none());
    assert_eq!(output.diagnostics.len(), 1, "{:?}", output.diagnostics);
    assert!(
        output
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code == "BSL3102"
                && diagnostic.message.contains("compile-time values")),
        "{:?}",
        output.diagnostics
    );
}

#[test]
fn item_use_is_rejected_at_the_parser_level_due_to_the_reserved_use_keyword() {
    let source = "namespace ns; use std.exe; fn main() {} hook item.use(player) {}";
    let output = compile(source);
    assert!(output.pack.is_none());
    assert!(!output.diagnostics.is_empty());
    assert!(
        output
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.code == "BSL2001"),
        "{:?}",
        output.diagnostics
    );
}

#[test]
fn execute_as_at_entity_selector_keeps_batch_entity_context() {
    let source = "namespace atcheck; use std.exe; fn main() { execute as select(@e, p => p.type == \"minecraft:villager\") at self { tellraw(self, \"ok\"); }; }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all.contains("execute as @e[type=minecraft:villager] at @s run function atcheck:__bs/internal/__bs_block_0"),
        "{all}"
    );
}

#[test]
fn hurt_entity_hook_authors_fill_and_translate_without_raw_commands() {
    let source = "namespace rawfree; use std.exe; fn main() {} hook player.hurt_entity(_, _) { execute as select(@e, p => p.type == \"minecraft:villager\") at self { if entity_nbt_int(\"HurtTime\") > 0 { fill_relative(0, 1, 0, 0, 17, 0, \"minecraft:air\"); translate(0, 15, 0); }; }; }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all.contains("execute as @e[type=minecraft:villager] at @s run function rawfree:__bs/internal/__bs_block_0"));
    assert!(all.contains("run data get entity @s HurtTime"));
    assert!(all.contains("fill ~ ~1 ~ ~ ~17 ~ minecraft:air"));
    assert!(all.contains("tp @s ~ ~15 ~"));
    assert!(
        pack.files
            .iter()
            .any(|file| file.path == "data/rawfree/functions/__bs/init.mcfunction")
    );
    assert!(
        pack.files
            .iter()
            .any(|file| file.path == "data/rawfree/advancements/__bs/hooks/0.json")
    );
}

#[test]
fn raw_free_entity_and_command_primitives_reject_invalid_inputs() {
    for source in [
        "namespace rawfree; use std.exe; fn main() { let x = entity_nbt_int(\"bad path\"); }",
        "namespace rawfree; use std.exe; fn main() { const X = entity_nbt_int(\"HurtTime\"); }",
        "namespace rawfree; use std.exe; fn main() { fill_relative(0, 1, 0, 0, 17, 0, \"minecraft:not_a_block\"); }",
        "namespace rawfree; use std.exe; fn main() { let d = 1; fill_relative(0, d, 0, 0, 17, 0, \"minecraft:air\"); }",
        "namespace rawfree; use std.exe; fn main() { translate(0, 15); }",
        "namespace rawfree; use std.exe; fn main() { let d = 1; translate(0, d, 0); }",
    ] {
        let output = compile(source);
        assert!(output.pack.is_none(), "{source}");
    }
}

#[test]
fn reference_examples_are_raw_free_and_compile() {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut paths = fs::read_dir(&directory)
        .unwrap_or_else(|error| unreachable!("missing examples dir: {error}"))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "bsl"))
        .collect::<Vec<_>>();
    paths.sort();
    assert!(
        !paths.is_empty(),
        "no examples found in {}",
        directory.display()
    );
    for path in paths {
        let name = path
            .file_name()
            .unwrap_or_else(|| unreachable!())
            .to_string_lossy()
            .into_owned();
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|error| unreachable!("cannot read {name}: {error}"));
        if !name.contains("raw-bypass") {
            let tokens = lang_frontend::lex(&source).tokens;
            let has_raw_or_proc = tokens.iter().any(|token| {
                matches!(
                    &token.kind,
                    lang_frontend::TokenKind::Keyword(
                        lang_frontend::Keyword::Raw | lang_frontend::Keyword::Proc
                    ) | lang_frontend::TokenKind::RawBlock(_)
                        | lang_frontend::TokenKind::ProcBlock(_)
                )
            });
            assert!(
                !has_raw_or_proc,
                "reference example `{name}` must remain free of raw and proc blocks"
            );
        }
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "reference example `{name}` failed to compile: {:?}",
            output.diagnostics
        );
        assert!(
            output.pack.is_some(),
            "reference example `{name}` produced no pack"
        );
    }
}

#[test]
fn speed_sword_example_emits_structured_item_nbt_and_view_ray_search() {
    let output = compile(include_str!(
        "../../../examples/speed_sword_diamond_chest.bsl"
    ));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!("missing pack"));
    let artifact = |path: &str| {
        pack.files
            .iter()
            .find(|file| file.path == path)
            .unwrap_or_else(|| unreachable!("missing artifact {path}"))
    };

    let predicate = artifact("data/speedsword/predicates/__bs/predicate_0.json");
    assert_eq!(
        predicate.contents.trim_end(),
        r#"{"condition":"minecraft:location_check","predicate":{"block":{"nbt":"{CustomName:'{\"text\":\"diamond\"}'}"}}}"#
    );
    let advancement = artifact("data/speedsword/advancements/__bs/hooks/0.json");
    assert!(
        advancement
            .contents
            .contains("\"trigger\":\"minecraft:item_used_on_block\"")
    );
    assert!(
        advancement
            .contents
            .contains("\"blocks\":[\"minecraft:chest\"]")
    );

    let hook = pack
        .files
        .iter()
        .find(|file| file.contents.contains("anchored eyes positioned ^ ^ ^0.05"))
        .unwrap_or_else(|| unreachable!("missing view-ray search"));
    assert!(hook.contents.contains(
        "execute anchored eyes positioned ^ ^ ^0.05 if block ~ ~ ~ minecraft:chest run summon minecraft:marker"
    ));
    assert!(
        hook.contents
            .contains("positioned ^ ^ ^6.00 if block ~ ~ ~ minecraft:chest")
    );
    assert!(hook.contents.contains(
        "execute anchored eyes positioned ^ ^ ^0 at @e[type=minecraft:marker,tag=bstb_speedsword___bs_block_0,limit=1,sort=nearest,distance=..6] align xyz positioned ~0.5 ~0.5 ~0.5 anchored feet run function speedsword:__bs/internal/__bs_block_0"
    ));

    let item = pack
        .files
        .iter()
        .find(|file| {
            file.contents
                .contains("item replace block ~ ~ ~ container.0 with")
        })
        .unwrap_or_else(|| unreachable!("missing item replacement"));
    assert!(item.contents.contains(
        r#"item replace block ~ ~ ~ container.0 with minecraft:diamond_sword{display:{Name:'{"text":"SpeedSword","color":"aqua","italic":false}'},AttributeModifiers:[{AttributeName:"generic.movement_speed",Name:"SpeedSword",Amount:0.2d,Operation:0,UUID:[I;1,2,3,4],Slot:"mainhand"}]} 1"#
    ));
}

#[test]
fn textual_ir_roundtrips_reference_examples() {
    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut paths = fs::read_dir(&directory)
        .unwrap_or_else(|error| unreachable!("missing examples dir: {error}"))
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "bsl"))
        .collect::<Vec<_>>();
    paths.sort();
    assert!(
        !paths.is_empty(),
        "no examples found in {}",
        directory.display()
    );
    for path in paths {
        let name = path
            .file_name()
            .unwrap_or_else(|| unreachable!())
            .to_string_lossy()
            .into_owned();
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|error| unreachable!("cannot read {name}: {error}"));
        let input = SourceFile {
            path: name.clone(),
            source,
        };
        let direct = compile_files(std::slice::from_ref(&input));
        assert!(
            direct.diagnostics.is_empty(),
            "reference example `{name}` failed to compile: {:?}",
            direct.diagnostics
        );
        let lowered = compile_files_to_ir(std::slice::from_ref(&input));
        assert!(
            lowered.diagnostics.is_empty(),
            "reference example `{name}` failed to lower to IR: {:?}",
            lowered.diagnostics
        );
        let ir = lowered
            .ir
            .unwrap_or_else(|| unreachable!("missing IR for {name}"));
        assert!(
            ir.starts_with("bslir 3\ntarget=\"1.20.1\"\n"),
            "{name}: {ir}"
        );
        let bundle = SourceFile {
            path: format!("{name}.bslir"),
            source: ir,
        };
        let rebuilt = compile_ir_files(&[bundle]);
        assert!(
            rebuilt.diagnostics.is_empty(),
            "reference example `{name}` failed to rebuild from IR: {:?}",
            rebuilt.diagnostics
        );
        assert_eq!(rebuilt.pack, direct.pack, "{name}");
    }
}

#[test]
fn textual_ir_bundles_multiple_namespaces_in_one_file() {
    let root = SourceFile {
        path: "root.bsl".to_owned(),
        source: "\
namespace app;
use std.exe;
fn main() {
    tellraw(@a, \"root\");
}
"
        .to_owned(),
    };
    let library = SourceFile {
        path: "lib.bsl".to_owned(),
        source: "\
namespace libns;
use std.exe;
fn main() {
    tellraw(@a, \"lib\");
}
"
        .to_owned(),
    };
    let files = [root, library];
    let direct = compile_files(&files);
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let lowered = compile_files_to_ir(&files);
    assert!(lowered.diagnostics.is_empty(), "{:?}", lowered.diagnostics);
    let ir = lowered.ir.unwrap_or_else(|| unreachable!());
    assert_eq!(ir.matches("program \"").count(), 2);
    let bundle = SourceFile {
        path: "bundle.bslir".to_owned(),
        source: ir,
    };
    let rebuilt = compile_ir_files(&[bundle]);
    assert!(rebuilt.diagnostics.is_empty(), "{:?}", rebuilt.diagnostics);
    assert_eq!(rebuilt.pack, direct.pack);
}

#[test]
fn malformed_textual_ir_reports_a_compile_diagnostic() {
    let broken = SourceFile {
        path: "broken.bslir".to_owned(),
        source: "bslir 3\ntarget=\"1.20.1\"\n\nprogram \"broken\" {\n".to_owned(),
    };
    let output = compile_ir_files(&[broken]);
    assert!(output.pack.is_none());
    assert_eq!(output.diagnostics.len(), 1);
    assert_eq!(output.diagnostics[0].path, "broken.bslir");
    assert_eq!(output.diagnostics[0].diagnostic.code, "BSL2001");
    assert_eq!(output.diagnostics[0].diagnostic.phase, "ir");
    assert!(
        output.diagnostics[0]
            .diagnostic
            .message
            .starts_with("invalid .bslir: ")
    );
}

#[test]
fn brewing_hud_uses_general_position_and_state_primitives() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/brewing-hud.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing brewing HUD example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "scoreboard objectives add bs.brewhud.u.brew_notice dummy",
        "scoreboard objectives add bs.brewhud.l.bs_seen dummy",
        "execute align xyz positioned",
        "sort=nearest,distance=..8",
        "data get block ~ ~ ~ BrewTime",
        "title @s actionbar",
        "minecraft:block.brewing_stand.brew",
        "execute as @a[distance=..8] run function",
        "bsloc_brewhud_bs_seen",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[test]
fn general_position_and_state_primitives_reject_invalid_inputs() {
    for source in [
        "namespace x; use std.exe; fn main() { execute at nearest_block(\"minecraft:brewing_stand\", 0) { }; }",
        "namespace x; use std.exe; fn main() { execute as @a at nearest_block(\"minecraft:brewing_stand\", 8) { }; }",
        "namespace x; use std.exe; fn main() { set_location_score(\"Bad\", 1); }",
        "namespace x; use std.exe; fn main() { let x = location_score(\"Bad\"); }",
        "namespace x; use std.exe; fn main() { set_global_score(\"Bad\", 1); }",
        "namespace x; use std.exe; fn main() { let x = global_score(\"Bad\"); }",
        "namespace x; use std.exe; fn main() { play_sound(@a, \"minecraft:not a sound\", \"block\", 1, 1); }",
        "namespace x; use std.exe; fn main() { play_sound(@a, \"minecraft:block.brewing_stand.brew\", \"bad_source\", 1, 1); }",
        "namespace x; use std.exe; fn main() { const X = location_score(\"brew_seen\"); }",
        "namespace x; use std.exe; fn main() { const X = global_score(\"epoch\"); }",
        "namespace x; use std.exe; fn main() { let x = predicate_matches(\"not json\"); }",
        "namespace x; use std.exe; fn main() { let x = predicate_matches(\"{}\"); }",
        "namespace x; use std.exe; fn main() { let x = predicate_matches(\"[1]\"); }",
        "namespace x; use std.exe; fn main() { const X = predicate_matches(\"{\\\"condition\\\":\\\"minecraft:weather_check\\\"}\"); }",
        "namespace x; use std.exe; fn main() { let x = entity_score(\"Bad\"); }",
    ] {
        let output = compile(source);
        assert!(output.pack.is_none(), "{source}");
    }
}

#[test]
fn global_score_state_is_initialized_and_lowered_to_a_fixed_score_holder() {
    let source = "\
namespace globalscore;
use std.exe;
hook tick(period = 10) {
    set_global_score(\"counter\", global_score(\"counter\") + 1);
}
fn main() {}";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "scoreboard objectives add bs.globalscore.g.counter dummy",
        "run scoreboard players get #__bs_global bs.globalscore.g.counter",
        "scoreboard players operation #__bs_global bs.globalscore.g.counter =",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
    let init = pack
        .files
        .iter()
        .find(|file| file.path == "data/globalscore/functions/__bs/init.mcfunction")
        .unwrap_or_else(|| unreachable!("missing init function"));
    assert!(
        !init
            .contents
            .contains("scoreboard players set #__bs_global")
    );
}

#[test]
fn predicate_matches_emits_data_pack_predicates_and_queries_them() {
    let source = "\
namespace predicatecheck;
use std.exe;
fn current() -> Int {
    let thunder = \"{\\\"condition\\\":\\\"minecraft:weather_check\\\",\\\"thundering\\\":true}\";
    let rain = \"{\\\"condition\\\":\\\"minecraft:weather_check\\\",\\\"raining\\\":true}\";
    let value = 0;
    if predicate_matches(thunder) > 0 {
        value = 2;
    };
    if value == 0 {
        if predicate_matches(rain) > 0 {
            value = 1;
        };
    };
    return value;
}
hook tick(period = 5) {
    set_global_score(\"current\", current());
}
fn main() {}";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "if predicate predicatecheck:__bs/predicate_0",
        "if predicate predicatecheck:__bs/predicate_1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
    let thunder = pack
        .files
        .iter()
        .find(|file| file.path == "data/predicatecheck/predicates/__bs/predicate_0.json")
        .unwrap_or_else(|| unreachable!("missing thunder predicate"));
    assert_eq!(
        thunder.contents,
        "{\"condition\":\"minecraft:weather_check\",\"thundering\":true}\n"
    );
    let rain = pack
        .files
        .iter()
        .find(|file| file.path == "data/predicatecheck/predicates/__bs/predicate_1.json")
        .unwrap_or_else(|| unreachable!("missing rain predicate"));
    assert_eq!(
        rain.contents,
        "{\"condition\":\"minecraft:weather_check\",\"raining\":true}\n"
    );
}

#[test]
fn despawn_rescue_alert_uses_general_entity_text_and_gamemode() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/despawn_rescue_alert.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing despawn rescue example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "execute as @e[type=minecraft:item] at @s run function",
        "data get entity @s Age",
        "data get entity @s Item.Count",
        "data get entity @s Pos[0]",
        "tellraw @a[distance=..32,gamemode=!spectator]",
        r#"{"nbt":"Item.id","entity":"@s","interpret":false}"#,
        "playsound minecraft:block.note_block.bell master @a[distance=..32,gamemode=!spectator] ~ ~ ~ 1 1",
        "scoreboard players set @s bs.despawnrescue.u.despawn_alerted 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[test]
fn entity_nbt_text_and_gamemode_reject_invalid_inputs() {
    for source in [
        "namespace x; use std.exe; fn main() { tellraw(@a, entity_nbt_text(\"bad path\")); }",
        "namespace x; use std.exe; fn main() { let msg = \"x\" + entity_nbt_text(\"Item.id\"); }",
        "namespace x; use std.exe; fn main() { tellraw(select(@a, p => p.gamemode == \"walking\"), \"x\"); }",
        "namespace x; use std.exe; fn main() { tellraw(select(@a, p => p.gamemode != \"spectator\" && p.gamemode == \"survival\"), \"x\"); }",
    ] {
        let output = compile(source);
        assert!(output.pack.is_none(), "{source}");
    }
}

#[test]
fn target_hit_power_exposes_signal_strength_through_fifteen_advancements() {
    let source = "namespace targethit; use std.exe; hook player.target_hit(player, power) { tellraw(player, \"hit=\" + power); } fn main() {}";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    for power in 1..=15 {
        let advancement_path = format!("data/targethit/advancements/__bs/hooks/0_{power}.json");
        let advancement = pack
            .files
            .iter()
            .find(|file| file.path == advancement_path)
            .unwrap_or_else(|| unreachable!("missing target hit advancement {power}"));
        assert!(advancement.contents.contains(&format!(
            "\"trigger\":\"minecraft:target_hit\",\"conditions\":{{\"signal_strength\":{power}}}"
        )));
        let dispatch_path = format!("data/targethit/functions/__bs/hooks/0_{power}.mcfunction");
        let dispatch = pack
            .files
            .iter()
            .find(|file| file.path == dispatch_path)
            .unwrap_or_else(|| unreachable!("missing target hit dispatch {power}"));
        assert!(dispatch.contents.contains(&format!(
            "scoreboard players set #__bs_hook_0.__local.0 bs.targethit.vars {power}"
        )));
    }
    assert!(
        pack.files
            .iter()
            .any(|file| file.contents.contains("\"hit=\"") && file.contents.contains("\"score\""))
    );

    let ignored = compile(
        "namespace targethit; use std.exe; hook player.target_hit(player, _) {} fn main() {}",
    );
    assert!(ignored.diagnostics.is_empty(), "{:?}", ignored.diagnostics);
    let ignored_pack = ignored.pack.unwrap_or_else(|| unreachable!());
    assert!(
        ignored_pack
            .files
            .iter()
            .any(|file| file.path == "data/targethit/advancements/__bs/hooks/0.json")
    );
    assert!(
        !ignored_pack
            .files
            .iter()
            .any(|file| file.path == "data/targethit/advancements/__bs/hooks/0_1.json")
    );
}

#[test]
fn target_practice_scoreboard_uses_power_payload_and_persistent_player_scores() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/target_practice_scoreboard.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing target practice example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    for power in 1..=15 {
        let path = format!("data/targetpractice/advancements/__bs/hooks/0_{power}.json");
        let advancement = pack
            .files
            .iter()
            .find(|file| file.path == path)
            .unwrap_or_else(|| unreachable!("missing target hit advancement {power}"));
        assert!(advancement.contents.contains(&format!(
            "\"trigger\":\"minecraft:target_hit\",\"conditions\":{{\"signal_strength\":{power}}}"
        )));
    }
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "scoreboard objectives add bs.targetpractice.u.target_hits dummy",
        "scoreboard objectives add bs.targetpractice.u.target_best dummy",
        "\"Target hit: \"",
        "\"/15 | NEW BEST | hits: \"",
        "\"/15 | best: \"",
        "\"/15 | hits: \"",
        "playsound minecraft:block.note_block.bell master @s ~ ~ ~ 1 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated fragment: {expected}"
        );
    }
}

#[test]
fn dimension_execution_and_entity_count_lower_to_general_commands() {
    let source = r#"namespace counts; use std.exe; hook tick(period = 10) { execute in "minecraft:the_nether" { let n = entity_count(select(@e, p => p.type == "minecraft:trader_llama")); if n > 0 { tellraw(@a, "n=" + n); }; }; } fn main() {}"#;
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "execute in minecraft:the_nether run function",
        "if entity @e[type=minecraft:trader_llama]",
        "tellraw @a",
        "\"score\"",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[test]
fn dimension_and_entity_count_reject_invalid_inputs() {
    for source in [
        "namespace x; use std.exe; fn main() { execute in \"minecraft\" { }; }",
        "namespace x; use std.exe; fn main() { execute in \"minecraft:the_nether\" at nearest_block(\"minecraft:stone\", 1) { }; }",
        "namespace x; use std.exe; const N = entity_count(select(@e, p => p.type == \"minecraft:pig\")); fn main() {}",
    ] {
        let output = compile(source);
        assert!(output.pack.is_none(), "{source}");
    }
}

#[test]
fn wandering_trader_alert_uses_dimension_count_and_entity_dedup() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/wandering_trader_alert.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing wandering trader example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "execute in minecraft:overworld run function",
        "execute in minecraft:the_nether run function",
        "execute in minecraft:the_end run function",
        "execute as @e[type=minecraft:wandering_trader] at @s run function",
        "scoreboard objectives add bs.wanderingtraderalert.u.trader_alerted dummy",
        "execute store result score",
        "if entity @a[distance=..64,gamemode=!spectator]",
        "if entity @e[type=minecraft:trader_llama,distance=..16]",
        "data get entity @s Pos[0]",
        "scoreboard players set @s bs.wanderingtraderalert.u.trader_alerted 1",
        "\"Wandering trader spotted at \"",
        "\" (trader llamas: \"",
        "tellraw @a[distance=..64,gamemode=!spectator]",
        "playsound minecraft:block.note_block.bell master @a[distance=..64,gamemode=!spectator] ~ ~ ~ 5 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[test]
fn block_scan_block_state_and_position_primitives_lower_to_general_commands() {
    let source = r#"namespace scan; use std.exe; fn probe() { execute at each_block("minecraft:chiseled_bookshelf", 6) { let matched = block_matches("minecraft:chiseled_bookshelf[slot_0_occupied=true,slot_1_occupied=false]"); let x = position_int("x"); if matched == 1 { tellraw(@a, "x=" + x); }; }; } fn main() {}"#;
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "if block ~ ~ ~ minecraft:chiseled_bookshelf positioned ~0.5 ~0.5 ~0.5 run function",
        "if block ~ ~ ~ minecraft:chiseled_bookshelf[slot_0_occupied=true,slot_1_occupied=false]",
        "summon minecraft:marker ~ ~ ~ {Tags:[\"bspos_",
        "data get entity @e[type=minecraft:marker,tag=bspos_",
        "Pos[0]",
        "tellraw @a",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[test]
fn block_scan_block_state_and_position_primitives_reject_invalid_inputs() {
    for source in [
        "namespace x; use std.exe; fn main() { execute at each_block(\"minecraft:stone\", 0) { }; }",
        "namespace x; use std.exe; fn main() { execute in \"minecraft:overworld\" at each_block(\"minecraft:stone\", 1) { }; }",
        "namespace x; use std.exe; fn main() { execute as @a at each_block(\"minecraft:stone\", 1) { }; }",
        "namespace x; use std.exe; fn main() { execute at each_block(\"minecraft:not_a_block\", 1) { }; }",
        "namespace x; use std.exe; fn main() { execute at each_block(\"#minecraft:\", 1) { }; }",
        "namespace x; use std.exe; const B = block_matches(\"minecraft:stone\"); fn main() {}",
        "namespace x; use std.exe; fn main() { let b = block_matches(\"not a block\"); }",
        "namespace x; use std.exe; fn main() { let b = block_matches(\"#not a tag\"); }",
        "namespace x; use std.exe; fn main() { let p = position_int(\"w\"); }",
    ] {
        let output = compile(source);
        assert!(output.pack.is_none(), "{source}");
    }
}

#[test]
fn block_search_and_match_targets_accept_vanilla_block_tags() {
    let source = "\
namespace blocktags;
use std.exe;
fn main() {
    execute at each_block(\"#minecraft:beacon_base_blocks\", 7) {
        let matched = block_matches(\"#minecraft:beacon_base_blocks\");
        if matched == 1 {
            execute at nearest_block(\"#minecraft:iron_block\", 2) {
                tellraw(@a, \"tagged\");
            };
        };
    };
}
";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "if block ~ ~ ~ #minecraft:beacon_base_blocks positioned ~0.5 ~0.5 ~0.5 run function",
        "if block ~ ~ ~ #minecraft:beacon_base_blocks",
        "if block ~ ~ ~ #minecraft:iron_block run summon minecraft:marker",
    ] {
        assert!(
            all.contains(expected),
            "missing generated block tag fragment: {expected}"
        );
    }
}

#[test]
fn chiseled_bookshelf_lock_uses_block_scan_and_transition_state() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/chiseled_bookshelf_lock.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing bookshelf lock example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "execute in minecraft:overworld run function",
        "bookshelflock:__bs/internal/scan_initialize",
        "bookshelflock:__bs/internal/scan_update",
        "if block ~ ~ ~ minecraft:chiseled_bookshelf positioned ~0.5 ~0.5 ~0.5 run function",
        "minecraft:chiseled_bookshelf[slot_0_occupied=true,slot_1_occupied=false,slot_2_occupied=true,slot_3_occupied=false,slot_4_occupied=true,slot_5_occupied=false]",
        "if entity @a[distance=..6,gamemode=!spectator]",
        "scoreboard objectives add bs.bookshelflock.l.shelf_state dummy",
        "scoreboard objectives add bs.bookshelflock.l.shelf_last_seen dummy",
        "summon minecraft:marker ~ ~ ~ {Tags:[\"bspos_",
        "data get entity @e[type=minecraft:marker,tag=bspos_",
        "Pos[0]",
        "\"Bookshelf lock opened at \"",
        "tellraw @a[distance=..6,gamemode=!spectator]",
        "playsound minecraft:block.note_block.bell master @a[distance=..6,gamemode=!spectator] ~ ~ ~ 2 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[test]
fn zombie_villager_cure_alert_uses_general_entity_and_state_commands() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/zombie_villager_cure_alert.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing zombie cure example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "execute in minecraft:overworld run function",
        "execute in minecraft:the_nether run function",
        "execute in minecraft:the_end run function",
        "execute as @e[type=minecraft:zombie_villager] at @s run function",
        "data get entity @s ConversionTime",
        "data get entity @s Pos[0]",
        "data get entity @s Pos[1]",
        "data get entity @s Pos[2]",
        "if entity @a[distance=..32,gamemode=!spectator]",
        "scoreboard objectives add bs.zombiecurealert.u.cure_alerted dummy",
        "scoreboard players set @s bs.zombiecurealert.u.cure_alerted 1",
        "scoreboard players set @s bs.zombiecurealert.u.cure_alerted 0",
        "\"Zombie villager at \"",
        "\" is almost cured!\"",
        "tellraw @a[distance=..32,gamemode=!spectator]",
        "playsound minecraft:block.note_block.bell master @a[distance=..32,gamemode=!spectator] ~ ~ ~ 5 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[test]
fn honey_ready_alert_uses_general_block_state_and_position_commands() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/honey_ready_alert.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing honey alert example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "execute in minecraft:overworld run function",
        "execute in minecraft:the_nether run function",
        "execute in minecraft:the_end run function",
        "honeyreadyalert:__bs/internal/scan_beehives",
        "honeyreadyalert:__bs/internal/scan_bee_nests",
        "if block ~ ~ ~ minecraft:beehive[honey_level=5]",
        "if block ~ ~ ~ minecraft:bee_nest[honey_level=5]",
        "if entity @a[distance=..6,gamemode=!spectator]",
        "scoreboard objectives add bs.honeyreadyalert.l.honey_alerted dummy",
        "summon minecraft:marker ~ ~ ~ {Tags:[\"bspos_",
        "data get entity @e[type=minecraft:marker,tag=bspos_",
        "Pos[0]",
        "\"Honey is ready at \"",
        "tellraw @a[distance=..6,gamemode=!spectator]",
        "playsound minecraft:block.note_block.bell master @a[distance=..6,gamemode=!spectator] ~ ~ ~ 5 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

// NBT filter braces are data, not Rust format arguments.
#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn nbt_path_list_filters_lower_to_data_queries_and_reject_unsafe_paths() {
    let source = r#"namespace nbtfilter; use std.exe; hook tick(period = 5) { execute as @a at @s { let value = entity_nbt_int("Inventory[{Slot:0}].Count"); }; } fn main() {}"#;
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all.contains("data get entity @s Inventory[{Slot:0}].Count"),
        "missing filtered NBT path query"
    );
    let quoted = compile(
        r#"namespace nbtfilter; use std.exe; hook tick(period = 5) { execute as @a at @s { let value = entity_nbt_int("Inventory[{Slot:103b,id:\"minecraft:diamond_helmet\"}].tag.Damage"); }; } fn main() {}"#,
    );
    assert!(quoted.diagnostics.is_empty(), "{:?}", quoted.diagnostics);
    let quoted_pack = quoted.pack.unwrap_or_else(|| unreachable!());
    let quoted_all = quoted_pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        quoted_all.contains(
            r#"data get entity @s Inventory[{Slot:103b,id:"minecraft:diamond_helmet"}].tag.Damage"#
        ),
        "missing quoted-string NBT filter query"
    );
    for invalid in [
        r#"namespace nbtfilter; use std.exe; hook tick(period = 5) { execute as @a at @s { let value = entity_nbt_int("Inventory[{Slot:0}] bad"); }; } fn main() {}"#,
        r#"namespace nbtfilter; use std.exe; hook tick(period = 5) { execute as @a at @s { let value = entity_nbt_int("Inventory[{Slot:0}];say hi"); }; } fn main() {}"#,
    ] {
        let output = compile(invalid);
        assert!(output.pack.is_none(), "{invalid}");
    }
}

// NBT effect filters are data, not Rust format arguments.
#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn potion_effect_expiry_alert_uses_per_player_effect_state() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/potion_effect_expiry_alert.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing potion expiry example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "execute as @a[gamemode=!spectator] at @s run function potionexpiry:__bs/internal/__bs_block_0",
        "potionexpiry:__bs/internal/effect_transition",
        "data get entity @s ActiveEffects[{Id:12}].Duration",
        "data get entity @s ActiveEffects[{Id:13}].Duration",
        "data get entity @s ActiveEffects[{Id:16}].Duration",
        "scoreboard objectives add bs.potionexpiry.u.effect_12_deadline dummy",
        "scoreboard objectives add bs.potionexpiry.u.effect_12_state dummy",
        "scoreboard players set #__bs_hook_0.timer bs.potionexpiry.vars 5",
        "tellraw @s {\"text\":\"Potion effect expiring soon: minecraft:fire_resistance\"}",
        "tellraw @s {\"text\":\"Potion effect expiring soon: minecraft:water_breathing\"}",
        "tellraw @s {\"text\":\"Potion effect expiring soon: minecraft:night_vision\"}",
        "playsound minecraft:block.note_block.bell master @s ~ ~ ~ 1 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
    for id in 1..=33 {
        let query = format!("data get entity @s ActiveEffects[{{Id:{id}}}].Duration");
        assert!(all.contains(&query), "missing effect query: {query}");
        let state = format!("scoreboard objectives add bs.potionexpiry.u.effect_{id}_state dummy");
        assert!(all.contains(&state), "missing effect state: {state}");
        let deadline =
            format!("scoreboard objectives add bs.potionexpiry.u.effect_{id}_deadline dummy");
        assert!(
            all.contains(&deadline),
            "missing effect deadline: {deadline}"
        );
    }
    assert_eq!(
        all.matches("Potion effect expiring soon: minecraft:")
            .count(),
        33,
        "every vanilla effect id must have a resource location message"
    );
}

// NBT item filters contain data braces, not Rust formatting arguments.
#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn armor_durability_warning_uses_general_equipment_and_item_state() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/armor_durability_warning.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing armor warning example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "execute as @a[gamemode=!spectator] at @s run function armordurability:__bs/internal/__bs_block_0",
        "data get entity @s Inventory[{Slot:103b}].tag.Damage",
        "data get entity @s Inventory[{Slot:102b}].tag.Damage",
        "data get entity @s Inventory[{Slot:101b}].tag.Damage",
        "data get entity @s Inventory[{Slot:100b}].tag.Damage",
        "scoreboard objectives add bs.armordurability.u.armor_head_low dummy",
        "scoreboard objectives add bs.armordurability.u.armor_chest_low dummy",
        "scoreboard objectives add bs.armordurability.u.armor_legs_low dummy",
        "scoreboard objectives add bs.armordurability.u.armor_feet_low dummy",
        "scoreboard players set #__bs_hook_0.timer bs.armordurability.vars 5",
        "Armor durability warning: head ",
        "Armor durability warning: chest ",
        "Armor durability warning: legs ",
        "Armor durability warning: feet ",
        " durability remaining",
        "Inventory[{Slot:103b}].id",
        "playsound minecraft:block.note_block.bell master @s ~ ~ ~ 1 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
    for (slot, item) in [
        (103, "leather_helmet"),
        (103, "chainmail_helmet"),
        (103, "iron_helmet"),
        (103, "golden_helmet"),
        (103, "diamond_helmet"),
        (103, "netherite_helmet"),
        (103, "turtle_helmet"),
        (102, "leather_chestplate"),
        (102, "chainmail_chestplate"),
        (102, "iron_chestplate"),
        (102, "golden_chestplate"),
        (102, "diamond_chestplate"),
        (102, "netherite_chestplate"),
        (102, "elytra"),
        (101, "leather_leggings"),
        (101, "chainmail_leggings"),
        (101, "iron_leggings"),
        (101, "golden_leggings"),
        (101, "diamond_leggings"),
        (101, "netherite_leggings"),
        (100, "leather_boots"),
        (100, "chainmail_boots"),
        (100, "iron_boots"),
        (100, "golden_boots"),
        (100, "diamond_boots"),
        (100, "netherite_boots"),
    ] {
        let query = format!(
            "data get entity @s Inventory[{{Slot:{slot}b,id:\"minecraft:{item}\"}}].tag.Damage"
        );
        assert!(all.contains(&query), "missing item query: {query}");
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn gamerule_queries_and_entity_score_selectors_lower_to_commands() {
    let source = r#"namespace sleepsupport; use std.exe; hook tick(period = 5) { execute as @a at @s { let count = entity_count(select(@a, p => p.entity_score.sleeping == 1)); let percentage = gamerule_int("playersSleepingPercentage"); }; } fn main() {}"#;
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "scores={bs.sleepsupport.u.sleeping=1}",
        "scoreboard objectives add bs.sleepsupport.u.sleeping dummy",
        "run gamerule playersSleepingPercentage",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
    for invalid in [
        r#"namespace badrule; use std.exe; hook tick(period = 5) { let percentage = gamerule_int("bad rule"); } fn main() {}"#,
        r#"namespace badrule; use std.exe; hook tick(period = 5) { let percentage = gamerule_int("players;Sleeping"); } fn main() {}"#,
        r"namespace badstate; use std.exe; hook tick(period = 5) { execute as @a at @s { let count = entity_count(select(@a, p => p.entity_score.Sleeping == 1)); }; } fn main() {}",
        r"namespace badstate; use std.exe; hook tick(period = 5) { execute as @a at @s { let count = entity_count(select(@a, p => p.entity_score.bad-key == 1)); }; } fn main() {}",
    ] {
        let output = compile(invalid);
        assert!(output.pack.is_none(), "{invalid}");
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn sleep_vote_progress_uses_dimension_scoped_current_state() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sleep_vote_progress.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing sleep vote example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "execute in minecraft:overworld run function sleepvoteprogress:__bs/internal/__bs_block_0",
        "execute as @a[distance=..2147483647,gamemode=!spectator] at @s run function sleepvoteprogress:__bs/internal/__bs_block_1",
        "data get entity @s SleepTimer",
        "scoreboard objectives add bs.sleepvoteprogress.u.sleeping dummy",
        "if entity @a[distance=..2147483647,gamemode=!spectator]",
        "if entity @a[scores={bs.sleepvoteprogress.u.sleeping=1},distance=..2147483647,gamemode=!spectator]",
        "run gamerule playersSleepingPercentage",
        "title @a[distance=..2147483647,gamemode=!spectator] actionbar",
        "\"Sleep vote: \"",
        "\" sleeping | need \"",
        "scoreboard players set #__bs_hook_0.timer bs.sleepvoteprogress.vars 5",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn nbt_selector_patterns_lower_to_selector_filters() {
    let source = r#"namespace nbtselect; use std.exe; hook tick(period = 5) { execute as @a at @s { let count = entity_count(select(@a, p => p.gamemode != "spectator" && p.nbt == "{Health:0.0f}" && p.distance <= 4)); }; } fn main() {}"#;
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "@a[nbt={Health:0.0f},distance=..4,gamemode=!spectator]",
        "if entity @a[nbt={Health:0.0f},distance=..4,gamemode=!spectator]",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
    let quoted = r#"namespace nbtquoted; use std.exe; hook tick(period = 5) { execute as @a { let count = entity_count(select(@e, p => p.nbt == "{Dimension:\"minecraft:the_nether\"}")); }; } fn main() {}"#;
    let output = compile(quoted);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        all.contains("@e[nbt={Dimension:\"minecraft:the_nether\"}]"),
        "quoted NBT string values must be preserved"
    );
    for invalid in [
        r#"namespace badnbt; use std.exe; hook tick(period = 5) { let count = entity_count(select(@a, p => p.nbt == "Health")); } fn main() {}"#,
        r#"namespace badnbt; use std.exe; hook tick(period = 5) { let count = entity_count(select(@a, p => p.nbt == "{Health:0.0f")); } fn main() {}"#,
        r#"namespace badnbt; use std.exe; hook tick(period = 5) { let count = entity_count(select(@a, p => p.nbt == "{Health:0.0f}}")); } fn main() {}"#,
        r#"namespace badnbt; use std.exe; hook tick(period = 5) { let count = entity_count(select(@a, p => p.nbt == "{Health:0.0f}" && p.nbt == "{Health:1.0f}")); } fn main() {}"#,
        r#"namespace badnbt; use std.exe; hook tick(period = 5) { let count = entity_count(select(@a, p => p.nbt != "{Health:0.0f}")); } fn main() {}"#,
    ] {
        let output = compile(invalid);
        assert!(output.pack.is_none(), "{invalid}");
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn death_location_receipt_uses_exact_health_and_last_death_location() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/death_location_receipt.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing death receipt example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "scoreboard players set @s bs.deathreceipt.u.death_seen_alive 0",
        "execute as @a[gamemode=!spectator] run function deathreceipt:__bs/internal/__bs_block_0",
        "execute as @a[gamemode=!spectator] at @s run function deathreceipt:__bs/internal/__bs_block_1",
        "execute store result score #__bs_block_1.__tmp.0 bs.deathreceipt.vars if entity @s[nbt={Health:0.0f}]",
        "scoreboard players set @s bs.deathreceipt.u.death_pending 1",
        "scoreboard players set @s bs.deathreceipt.u.death_seen_alive 1",
        "data get entity @s LastDeathLocation.pos[0]",
        "data get entity @s LastDeathLocation.pos[1]",
        "data get entity @s LastDeathLocation.pos[2]",
        "scoreboard players set @s bs.deathreceipt.u.death_pending 0",
        "tellraw @s",
        "\"text\":\"You died at \"",
        "\"text\":\" in \"",
        "\"nbt\":\"LastDeathLocation.dimension\"",
        "scoreboard players set #__bs_hook_0.timer bs.deathreceipt.vars 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn bell_restock_report_counts_current_villagers_around_the_ringing_bell() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/bell_restock_report.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing bell restock example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "\"trigger\":\"minecraft:item_used_on_block\"",
        "execute store result score #__bs_hook_0.__tmp.0 bs.bellrestock.vars if entity @s[gamemode=!spectator]",
        "minecraft:bell run summon minecraft:marker",
        "execute at @e[type=minecraft:marker,tag=bsnb_bellrestock___bs_block_0,limit=1,sort=nearest,distance=..5] run function bellrestock:__bs/internal/__bs_block_0",
        "kill @e[type=minecraft:marker,tag=bsnb_bellrestock___bs_block_0]",
        "execute store result score #__bs_block_0.__tmp.0 bs.bellrestock.vars if block ~ ~ ~ minecraft:bell[powered=false]",
        "if entity @e[type=minecraft:villager,nbt={Age:0},distance=..32]",
        "if entity @e[type=minecraft:villager,nbt={Age:0,VillagerData:{profession:\"minecraft:none\"}},distance=..32]",
        "if entity @e[type=minecraft:villager,nbt={Age:0,VillagerData:{profession:\"minecraft:nitwit\"}},distance=..32]",
        "if entity @e[type=minecraft:villager,nbt={Age:0,RestocksToday:0},distance=..32]",
        "if entity @e[type=minecraft:villager,nbt={Age:0,RestocksToday:1},distance=..32]",
        "if entity @e[type=minecraft:villager,nbt={Age:0,VillagerData:{profession:\"minecraft:none\"},RestocksToday:0},distance=..32]",
        "if entity @e[type=minecraft:villager,nbt={Age:0,VillagerData:{profession:\"minecraft:none\"},RestocksToday:1},distance=..32]",
        "if entity @e[type=minecraft:villager,nbt={Age:0,VillagerData:{profession:\"minecraft:nitwit\"},RestocksToday:0},distance=..32]",
        "if entity @e[type=minecraft:villager,nbt={Age:0,VillagerData:{profession:\"minecraft:nitwit\"},RestocksToday:1},distance=..32]",
        "tellraw @s [{\"text\":\"Restock report: \"}",
        "{\"text\":\" ready, \"}",
        "{\"text\":\" done\"}",
        "scoreboard players operation #__bs_block_0.__tmp.15 bs.bellrestock.vars -= #__bs_block_0.__local.1 bs.bellrestock.vars",
        "scoreboard players operation #__bs_block_0.__tmp.19 bs.bellrestock.vars -= #__bs_block_0.__local.7 bs.bellrestock.vars",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn beacon_pyramid_check_filters_block_use_and_counts_all_four_layers() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/beacon_pyramid_check.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing beacon pyramid example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "\"trigger\":\"minecraft:item_used_on_block\"",
        "\"predicate\":{\"block\":{\"blocks\":[\"minecraft:beacon\"]}}",
        "execute store result score #__bs_hook_0.__tmp.0 bs.beaconcheck.vars if entity @s[gamemode=!spectator]",
        "minecraft:beacon run summon minecraft:marker",
        "execute at @e[type=minecraft:marker,tag=bsnb_beaconcheck___bs_block_0,limit=1,sort=nearest,distance=..5] run function beaconcheck:__bs/internal/__bs_block_0",
        "positioned ~4 ~-4 ~4 if block ~ ~ ~ #minecraft:beacon_base_blocks positioned ~0.5 ~0.5 ~0.5 run function beaconcheck:__bs/internal/__bs_block_1",
        "scoreboard players set @s bs.beaconcheck.u.l1_valid 0",
        "scoreboard players set @s bs.beaconcheck.u.l2_valid 0",
        "scoreboard players set @s bs.beaconcheck.u.l3_valid 0",
        "scoreboard players set @s bs.beaconcheck.u.l4_valid 0",
        "scoreboard players set #__bs_block_0.__tmp.4 bs.beaconcheck.vars 9",
        "scoreboard players set #__bs_block_0.__tmp.7 bs.beaconcheck.vars 25",
        "scoreboard players set #__bs_block_0.__tmp.10 bs.beaconcheck.vars 49",
        "scoreboard players set #__bs_block_0.__tmp.13 bs.beaconcheck.vars 81",
        "scoreboard players operation @s bs.beaconcheck.u.l1_valid = #count_base_block.__tmp.23 bs.beaconcheck.vars",
        "scoreboard players operation @s bs.beaconcheck.u.l2_valid = #count_base_block.__tmp.36 bs.beaconcheck.vars",
        "scoreboard players operation @s bs.beaconcheck.u.l3_valid = #count_base_block.__tmp.49 bs.beaconcheck.vars",
        "scoreboard players operation @s bs.beaconcheck.u.l4_valid = #count_base_block.__tmp.60 bs.beaconcheck.vars",
        "{\"text\":\"Beacon check: tier \"}",
        "{\"text\":\" | L1 \"}",
        "{\"text\":\" | L2 \"}",
        "{\"text\":\" | L3 \"}",
        "{\"text\":\" | L4 \"}",
        "{\"text\":\" missing\"}",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn dimension_coordinate_echo_uses_filtered_directions_and_floor_conversion() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/dimension_coordinate_echo.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing dimension echo example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "\"conditions\":{\"from\":\"minecraft:overworld\",\"to\":\"minecraft:the_nether\"}",
        "\"conditions\":{\"from\":\"minecraft:the_nether\",\"to\":\"minecraft:overworld\"}",
        "data get entity @e[type=minecraft:marker,tag=bspos_dimensionecho___bs_hook_0____bs_hook_0___tmp_0,limit=1,sort=nearest,distance=..0.01] Pos[0]",
        "scoreboard players operation #__bs_hook_0.__tmp.4 bs.dimensionecho.vars *= #__bs_hook_0.__tmp.3 bs.dimensionecho.vars",
        "scoreboard players operation #__bs_hook_1.__tmp.4 bs.dimensionecho.vars /= #__bs_hook_1.__tmp.3 bs.dimensionecho.vars",
        "tellraw @s [{\"text\":\"Now in minecraft:the_nether at \"}",
        "{\"text\":\" | minecraft:overworld equivalent: \"}",
        "tellraw @s [{\"text\":\"Now in minecraft:overworld at \"}",
        "{\"text\":\" | minecraft:the_nether equivalent: \"}",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
    assert_eq!(
        pack.files
            .iter()
            .filter(|file| file.path.contains("advancements/__bs/hooks/"))
            .count(),
        2
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn enchanting_setup_check_counts_only_valid_bookshelf_ring_positions() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/enchanting_setup_check.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing enchanting setup example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "\"predicate\":{\"block\":{\"blocks\":[\"minecraft:enchanting_table\"]}}",
        "execute store result score #__bs_hook_0.__tmp.0 bs.enchantcheck.vars if entity @s[gamemode=!spectator]",
        "minecraft:enchanting_table run summon minecraft:marker",
        "positioned ~2 ~1 ~2 if block ~ ~ ~ minecraft:bookshelf positioned ~0.5 ~0.5 ~0.5 run function enchantcheck:__bs/internal/__bs_block_1",
        "scoreboard players set @s bs.enchantcheck.u.shelf_count 0",
        "scoreboard players operation @s bs.enchantcheck.u.shelf_count = #count_bookshelf.__tmp.18 bs.enchantcheck.vars",
        "{\"text\":\"Enchanting setup: power \"}",
        "{\"text\":\"/15 | counted bookshelves: \"}",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
    assert_eq!(
        pack.files
            .iter()
            .filter(|file| file.path.contains("advancements/__bs/hooks/"))
            .count(),
        1
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json")
    );
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn villager_profession_alert_scans_local_villagers_and_reports_changes() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/villager_profession_alert.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing villager profession example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "scoreboard objectives add bs.villagerprof.g.cycle dummy",
        "scoreboard objectives add bs.villagerprof.g.epoch dummy",
        "run scoreboard players get #__bs_global bs.villagerprof.g.epoch",
        "scoreboard players operation #__bs_global bs.villagerprof.g.epoch =",
        "scoreboard players set #__bs_hook_0.timer bs.villagerprof.vars 10",
        "execute as @a[gamemode=!spectator] at @s run function villagerprof:__bs/internal/__bs_block_0",
        "execute as @e[type=minecraft:villager,distance=..32] at @s run function villagerprof:__bs/internal/__bs_block_1",
        "tellraw @a[distance=..32,gamemode=!spectator]",
        r#"{"nbt":"VillagerData.profession","entity":"@s","interpret":false}"#,
        "scoreboard players operation @s bs.villagerprof.u.seen_epoch =",
        "scoreboard players operation @s bs.villagerprof.u.seen_cycle =",
        "scoreboard players operation @s bs.villagerprof.u.profession_index =",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
    for profession in [
        "armorer",
        "butcher",
        "cartographer",
        "cleric",
        "farmer",
        "fisherman",
        "fletcher",
        "leatherworker",
        "librarian",
        "mason",
        "nitwit",
        "shepherd",
        "toolsmith",
        "weaponsmith",
    ] {
        assert!(
            all.contains(&format!(
                "if entity @s[nbt={{VillagerData:{{profession:\"minecraft:{profession}\"}}}}]"
            )),
            "missing profession query for {profession}"
        );
    }
    for profession in [
        "none",
        "armorer",
        "butcher",
        "cartographer",
        "cleric",
        "farmer",
        "fisherman",
        "fletcher",
        "leatherworker",
        "librarian",
        "mason",
        "nitwit",
        "shepherd",
        "toolsmith",
        "weaponsmith",
    ] {
        assert!(
            all.contains(&format!(
                r#"{{"text":"Villager profession: minecraft:{profession} -> "}}"#
            )),
            "missing message prefix for {profession}"
        );
    }
    assert_eq!(
        pack.files
            .iter()
            .filter(|file| file
                .path
                .contains("data/minecraft/tags/functions/tick.json"))
            .count(),
        1
    );
    assert!(
        pack.files
            .iter()
            .any(|file| file.path == "data/minecraft/tags/functions/tick.json"),
        "missing generated tick tag"
    );
}

#[test]
fn weather_change_broadcast_uses_generic_predicates_and_overworld_recipients() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/weather_change_broadcast.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing weather broadcast example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "if predicate weatherbroadcast:__bs/predicate_0",
        "if predicate weatherbroadcast:__bs/predicate_1",
        "scoreboard players set #__bs_hook_0.timer bs.weatherbroadcast.vars 5",
        "tellraw @a[distance=..2147483647,gamemode=!spectator]",
        r#"{"text":"Weather update: clear"}"#,
        r#"{"text":"Weather update: rain"}"#,
        r#"{"text":"Weather update: thunder"}"#,
        "execute in minecraft:overworld run function weatherbroadcast:__bs/internal/__bs_block_0",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
    let thunder = pack
        .files
        .iter()
        .find(|file| file.path == "data/weatherbroadcast/predicates/__bs/predicate_0.json")
        .unwrap_or_else(|| unreachable!("missing thunder predicate"));
    assert_eq!(
        thunder.contents,
        "{\"condition\":\"minecraft:weather_check\",\"thundering\":true}\n"
    );
    let rain = pack
        .files
        .iter()
        .find(|file| file.path == "data/weatherbroadcast/predicates/__bs/predicate_1.json")
        .unwrap_or_else(|| unreachable!("missing rain predicate"));
    assert_eq!(
        rain.contents,
        "{\"condition\":\"minecraft:weather_check\",\"raining\":true}\n"
    );
    assert!(
        !all.contains("@e"),
        "weather checks must not scan entities or blocks"
    );
    assert_eq!(
        pack.files
            .iter()
            .filter(|file| file
                .path
                .contains("data/minecraft/tags/functions/tick.json"))
            .count(),
        1
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|file| file.path.contains("advancements/__bs/hooks/")),
        "weather broadcast should use a tick hook, not an advancement event"
    );
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn minecraft_command_wrappers_emit_typed_commands() {
    let source = "\
namespace cmdprobe;
const COUNT = 16;
fn main() {
    mc_time(\"set\", \"day\");
    let target = \"minecraft:stone\";
    mc_give(@a, target, COUNT);
    let message = \"hello world\";
    mc_say(message);
    mc_say(\"prefix \" + \"suffix\");
    mc_tp(0, 64, 0);
    mc_summon(\"minecraft:villager\", 0, 64, 0, \"{NoAI:1b}\");
    mc_kill(select(@e, e => e.type == \"minecraft:zombie\"));
    mc_return(\"0\");
    mc_execute(\"as\", \"@a\", \"run\", \"say\", \"hi\");
    execute as @a at @s {
        mc_tp(self, \"~ ~ ~\");
    };
}";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/cmdprobe/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing generated main function"));
    let lines: Vec<&str> = main.contents.lines().collect();
    assert_eq!(
        lines,
        vec![
            "time set day",
            "give @a minecraft:stone 16",
            "say hello world",
            "say prefix suffix",
            "tp 0 64 0",
            "summon minecraft:villager 0 64 0 {NoAI:1b}",
            "kill @e[type=minecraft:zombie]",
            "return 0",
            "execute as @a run say hi",
            "execute as @a at @s run function cmdprobe:__bs/internal/__bs_block_0",
        ]
    );
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all.contains("tp @s ~ ~ ~"));
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn minecraft_command_wrappers_reject_invalid_inputs() {
    for source in [
        "namespace x; fn main() { mc_missing_root(); }",
        "namespace x; fn main() { mc_op(@a); }",
        "namespace x; fn main() { let count = 1; mc_give(@a, \"minecraft:stone\", count); }",
        "namespace x; fn main() { mc_kill(self); }",
        "namespace x; fn main() { mc_say(\"\"); }",
        "namespace x; fn main() { mc_summon(\"minecraft:villager\", 0, 64, 0, \"{NoAI:1b\"); }",
        "namespace x; fn mc_time() {} fn main() {}",
    ] {
        let output = compile(source);
        assert!(
            output.pack.is_none(),
            "wrapper source unexpectedly compiled: {source}"
        );
    }
}

#[test]
fn every_minecraft_command_wrapper_root_compiles() {
    let commands = &mc_profile::profile(mc_profile::DEFAULT_PROFILE).commands;
    for root in commands.exposed_roots {
        let source = format!("namespace wrappercheck; fn main() {{ mc_{root}(); }}");
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "wrapper mc_{root} failed to compile: {:?}",
            output.diagnostics
        );
        assert!(output.pack.is_some(), "wrapper mc_{root} produced no pack");
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn pillager_patrol_captain_alert_uses_leader_nbt_and_entity_dedup() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/pillager_patrol_captain_alert.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing pillager patrol captain example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "execute as @e[type=minecraft:pillager,nbt={PatrolLeader:1b}] at @s run function",
        "scoreboard objectives add bs.pillagerpatrolalert.u.patrol_alerted dummy",
        "if entity @a[distance=..64,gamemode=!spectator]",
        "data get entity @s Pos[0]",
        "data get entity @s Pos[1]",
        "data get entity @s Pos[2]",
        "scoreboard players set @s bs.pillagerpatrolalert.u.patrol_alerted 1",
        "scoreboard players set #__bs_hook_0.timer bs.pillagerpatrolalert.vars 10",
        "\"Pillager patrol captain spotted at \"",
        "tellraw @a[distance=..64,gamemode=!spectator]",
        "playsound minecraft:event.raid.horn master @a[distance=..64,gamemode=!spectator] ~ ~ ~ 5 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn charged_creeper_alert_uses_powered_nbt_and_entity_dedup() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/charged_creeper_alert.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing charged creeper example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "execute as @e[type=minecraft:creeper,nbt={powered:1b}] at @s run function",
        "scoreboard objectives add bs.chargedcreeperalert.u.creeper_alerted dummy",
        "run scoreboard players get @s bs.chargedcreeperalert.u.creeper_alerted",
        "if entity @a[distance=..64,gamemode=!spectator]",
        "data get entity @s Pos[0]",
        "data get entity @s Pos[1]",
        "data get entity @s Pos[2]",
        "scoreboard players set @s bs.chargedcreeperalert.u.creeper_alerted 1",
        "scoreboard players set #__bs_hook_0.timer bs.chargedcreeperalert.vars 10",
        "\"Charged creeper spotted at \"",
        "tellraw @a[distance=..64,gamemode=!spectator]",
        "playsound minecraft:event.raid.horn master @a[distance=..64,gamemode=!spectator] ~ ~ ~ 5 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[test]
fn elytra_flight_record_counts_fall_flying_ticks_and_persists_best() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/elytra_flight_record.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing elytra record example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for expected in [
        "scoreboard objectives add bs.elytrarecord.u.flight_best dummy",
        "scoreboard objectives add bs.elytrarecord.u.flight_ticks dummy",
        "scoreboard objectives add bs.elytrarecord.u.gliding dummy",
        "scoreboard players set #__bs_hook_0.timer bs.elytrarecord.vars 1",
        "execute as @a[gamemode=spectator] run function",
        "run data get entity @s FallFlying",
        "scoreboard players set @s bs.elytrarecord.u.gliding 1",
        "scoreboard players set @s bs.elytrarecord.u.flight_ticks 1",
        "scoreboard players operation @s bs.elytrarecord.u.flight_best =",
        "\"Elytra flight: \"",
        "\" ticks | NEW BEST\"",
        "\" ticks | best: \"",
        "tellraw @s",
        "playsound minecraft:entity.player.levelup master @s ~ ~ ~ 1 1",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
}

#[allow(clippy::literal_string_with_formatting_args)]
#[test]
fn anvil_repair_penalty_check_reads_selected_main_hand_and_computes_next_penalty() {
    let source = fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/anvil_repair_penalty_check.bsl"),
    )
    .unwrap_or_else(|error| unreachable!("missing anvil penalty example: {error}"));
    let output = compile(&source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let all = pack
        .files
        .iter()
        .map(|file| file.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    for block in [
        "minecraft:anvil",
        "minecraft:chipped_anvil",
        "minecraft:damaged_anvil",
    ] {
        assert!(
            all.contains(&format!("\"blocks\":[\"{block}\"]")),
            "missing anvil hook filter for {block}"
        );
    }
    assert_eq!(all.matches("minecraft:item_used_on_block").count(), 3);
    for expected in [
        "run data get entity @s SelectedItemSlot",
        "if entity @s[gamemode=!spectator]",
        "\"text\":\"Anvil check: \"",
        "\"text\":\" | current penalty: \"",
        "\"text\":\" | after next use: \"",
        "tellraw @s",
    ] {
        assert!(
            all.contains(expected),
            "missing generated command fragment: {expected}"
        );
    }
    for slot in 0..=8 {
        assert!(
            all.contains(&format!(
                "run data get entity @s Inventory[{{Slot:{slot}b}}].Count"
            )),
            "missing count query for hotbar slot {slot}"
        );
        assert!(
            all.contains(&format!(
                "run data get entity @s Inventory[{{Slot:{slot}b}}].tag.RepairCost"
            )),
            "missing RepairCost query for hotbar slot {slot}"
        );
        assert!(
            all.contains(&format!("\"nbt\":\"Inventory[{{Slot:{slot}b}}].id\"")),
            "missing item id text component for hotbar slot {slot}"
        );
    }
    assert!(
        !all.contains("Inventory[{Slot:98b}]") && !all.contains("weapon.offhand"),
        "off-hand item data must not be read"
    );
}

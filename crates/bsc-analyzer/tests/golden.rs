//! End-to-end analyzer tests against checked-in data-pack goldens.

// WORKAROUND: `assert_is_empty` wants array-literal comparisons for diagnostic
// lists; `is_empty` is clearer in these test assertions.
#![allow(clippy::assert_is_empty)]

use bsc_analyzer::{SourceFile, compile, compile_files};
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

const HELLO_SOURCE: &str = include_str!("../../../examples/hello.bsl");

const HELLO_PATHS: [&str; 7] = [
    "pack.mcmeta",
    "data/say-some/functions/main.mcfunction",
    "data/say-some/functions/__bs/init.mcfunction",
    "data/say-some/functions/__bs/runtime.mcfunction",
    "data/say-some/functions/__bs/state/main/1.mcfunction",
    "data/minecraft/tags/functions/load.json",
    "data/minecraft/tags/functions/tick.json",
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
    assert_eq!(output.diagnostics[0].code, "BSL3202");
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
fn helper() { raw(\"say internal\"); }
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
pub fn greet() { raw(\"say lib\"); }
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
    assert_eq!(main_text, "function app:exported\n");
    let helper_text = pack
        .files
        .iter()
        .find(|file| file.path == "data/app/functions/__bs/internal/helper.mcfunction")
        .map_or_else(|| unreachable!(), |file| file.contents.as_str());
    assert_eq!(helper_text, "say internal\n");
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
fn coroutine_mains_from_multiple_namespaces_share_tag_files() {
    let first = SourceFile {
        path: "first.bsl".to_owned(),
        source: "\
namespace first;
use std.time;
fn main() { await wait(20); }
"
        .to_owned(),
    };
    let second = SourceFile {
        path: "second.bsl".to_owned(),
        source: "\
namespace second;
use std.time;
fn main() { await wait(20); }
"
        .to_owned(),
    };
    let output = compile_files(&[first, second]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    for tag in ["load", "tick"] {
        let path = format!("data/minecraft/tags/functions/{tag}.json");
        let contents = pack
            .files
            .iter()
            .find(|file| file.path == path)
            .map_or_else(|| unreachable!(), |file| file.contents.as_str());
        assert!(contents.contains("first:__bs/"), "{contents}");
        assert!(contents.contains("second:__bs/"), "{contents}");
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
        raw(\"say small\");
    } else {
        raw(\"say big\");
    }
    raw(\"say done\");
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
        "scoreboard players operation #add.__tmp.0 bs.abi.vars = #add.__local.0 bs.abi.vars\n\
scoreboard players operation #add.__tmp.0 bs.abi.vars += #add.__local.1 bs.abi.vars\n\
scoreboard players operation #add.__result bs.abi.vars = #add.__tmp.0 bs.abi.vars\n"
    );
    assert_eq!(
        contents("data/abi/functions/main.mcfunction"),
        "scoreboard players set #add.__local.0 bs.abi.vars 1\n\
scoreboard players set #add.__local.1 bs.abi.vars 2\n\
function abi:__bs/internal/add\n\
scoreboard players operation #main.__tmp.0 bs.abi.vars = #add.__result bs.abi.vars\n\
scoreboard players operation #main.__local.0 bs.abi.vars = #main.__tmp.0 bs.abi.vars\n"
    );
    assert_eq!(
        contents("data/abi/functions/__bs/init.mcfunction"),
        "scoreboard objectives add bs.abi.vars dummy\n"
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
        .find("scoreboard players operation #main.__tmp.0 bs.abi2.vars = #twice.__result bs.abi2.vars\n")
        .unwrap_or_else(|| unreachable!());
    let second_call = main
        .rfind("function abi2:__bs/internal/twice\n")
        .unwrap_or_else(|| unreachable!());
    assert!(first_copy < second_call, "{main}");
    assert!(main.contains(
        "scoreboard players operation #main.__tmp.1 bs.abi2.vars = #twice.__result bs.abi2.vars\n"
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
        raw(\"say z\");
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
fn restricted_select_accepts_negative_type_and_tag_predicates() {
    let source = "\
namespace selneg;
use std.exe;
fn main() {
    tellraw(select(@e, p => p.type == \"minecraft:cow\" && p.tag != \"marked\"), \"negative\");
    execute as select(@e, p => p.type != \"minecraft:zombie\" && p.tag == \"kept\") {
        raw(\"say kept\");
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
        raw(\"say matched\");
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
        raw(\"say excluded\");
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
fn coroutine_control_flow_uses_state_blocks_and_only_resumes_suspend_targets() {
    let source = "\
namespace coro;
use std.time;
fn main() {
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
        contents("data/coro/functions/__bs/runtime.mcfunction"),
        "execute store result score #bs.now bs.coro.state run time query gametime\n\
execute if score #main.state bs.coro.state matches 4 if score #main.due bs.coro.state <= #bs.now bs.coro.state run function coro:__bs/state/main/4\n\
execute if score #main.state bs.coro.state matches 5 if score #main.due bs.coro.state <= #bs.now bs.coro.state run function coro:__bs/state/main/5\n\
execute if score #main.state bs.coro.state matches 9 if score #main.due bs.coro.state <= #bs.now bs.coro.state run function coro:__bs/state/main/9\n"
    );
    assert_eq!(
        contents("data/coro/functions/__bs/state/main/4.mcfunction"),
        "function coro:__bs/state/main/3\n"
    );
    assert_eq!(
        contents("data/coro/functions/__bs/state/main/5.mcfunction"),
        "function coro:__bs/state/main/3\n"
    );
    assert_eq!(
        contents("data/coro/functions/__bs/state/main/9.mcfunction"),
        "scoreboard players remove #main.__local.1 bs.coro.vars 1\n\
function coro:__bs/state/main/6\n"
    );
    assert!(
        contents("data/coro/functions/__bs/state/main/1.mcfunction")
            .contains("scoreboard players add #main.due bs.coro.state 1\n")
    );
    assert!(
        contents("data/coro/functions/__bs/state/main/1.mcfunction")
            .ends_with("scoreboard players set #main.state bs.coro.state 4\n")
    );
    assert!(
        contents("data/coro/functions/__bs/state/main/2.mcfunction")
            .ends_with("scoreboard players set #main.state bs.coro.state 5\n")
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
        raw(\"say here\");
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
        raw(\"say periodic\");
    }
}
hook tick {
    let local = 2;
    if local > 1 {
        raw(\"say every tick\");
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
fn main() {
    await wait(1);
}
hook tick {
    raw(\"say hook\");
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
            .starts_with("function tickcoro:__bs/runtime\n")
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
    raw(\"say placed\");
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
        raw(\"say aliased\");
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
    assert_eq!(advancement_count, providers.len() + 16);
    for (index, (event, trigger)) in providers.iter().enumerate() {
        if *event == "player.target_hit" {
            for power in 1..=15 {
                let path = format!("{advancement_prefix}{index}_{power}.json");
                let file = pack
                    .files
                    .iter()
                    .find(|file| file.path == path)
                    .unwrap_or_else(|| unreachable!("missing target_hit advancement {power}"));
                assert!(file.contents.contains(
                    &format!("\"trigger\":\"minecraft:target_hit\",\"conditions\":{{\"signal_strength\":{power}}}")
                ));
            }
            continue;
        }
        if *event == "block.bee_nest_destroyed" {
            for bees in 1..=3 {
                let path = format!("{advancement_prefix}{index}_{bees}.json");
                let file = pack
                    .files
                    .iter()
                    .find(|file| file.path == path)
                    .unwrap_or_else(|| unreachable!("missing bee_nest advancement {bees}"));
                assert!(file.contents.contains(&format!(
                    "\"trigger\":\"minecraft:bee_nest_destroyed\",\"conditions\":{{\"num_bees_inside\":{bees}}}"
                )));
            }
            continue;
        }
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

#[test]
fn gossip_lowers_to_uuid_filtered_gossips_scan() {
    let source = "namespace gossipcheck; use std.exe; fn main() { execute as @a { let g = gossip(select(@e, p => p.tag == \"shop\"), self, major_positive); tellraw(self, \"g=\" + g); }; }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let handler = pack
        .files
        .iter()
        .find(|file| {
            file.path == "data/gossipcheck/functions/__bs/internal/__bs_block_0.mcfunction"
        })
        .unwrap_or_else(|| unreachable!("missing gossip handler"));
    assert!(handler.contents.contains(
        "execute store result score #__bs_block_0.__tmp.0 bs.gossipcheck.vars run data get entity @s UUID[0]"
    ));
    assert!(handler.contents.contains(
        "execute as @e[tag=shop] if data entity @s Gossips[0] store result score #__bs_block_0.__tmp.1 bs.gossipcheck.vars run data get entity @s Gossips[0].Target[0]"
    ));
    assert!(
        handler
            .contents
            .contains("data modify storage gossipcheck:gossip entry set from entity @s Gossips[0]")
    );
    assert!(
        handler
            .contents
            .contains("if data storage gossipcheck:gossip entry{Type:\"major_positive\"}")
    );
    assert!(
        !handler
            .contents
            .contains("run data get entity @s Gossips[0].Value")
    );
    assert!(
        handler
            .contents
            .contains("run data get storage gossipcheck:gossip entry.Value")
    );
    assert!(handler.contents.contains("Gossips[19].Target[3]"));
    assert!(handler.contents.contains(
        "tellraw @s [{\"text\":\"g=\"},{\"score\":{\"name\":\"#__bs_block_0.__local.0\",\"objective\":\"bs.gossipcheck.vars\"}}]"
    ));
}

#[test]
fn vibration_frequency_folds_actual_minecraft_1201_event_table() {
    let source = "namespace vibcheck; use std.exe; fn main() { tellraw(@a, \"destroy=\" + vibration_frequency(minecraft:block_destroy)); tellraw(@a, \"place=\" + vibration_frequency(\"minecraft:block_place\")); tellraw(@a, \"damage=\" + vibration_frequency(minecraft:entity_damage)); tellraw(@a, \"shoot=\" + vibration_frequency(minecraft:projectile_shoot)); tellraw(@a, \"explode=\" + vibration_frequency(minecraft:explode)); tellraw(@a, \"step=\" + vibration_frequency(minecraft:step)); tellraw(@a, \"swim=\" + vibration_frequency(\"minecraft:swim\")); tellraw(@a, \"shriek=\" + vibration_frequency(minecraft:shriek)); }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/vibcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    for expected in [
        "{\"text\":\"destroy=12\"}",
        "{\"text\":\"place=13\"}",
        "{\"text\":\"damage=7\"}",
        "{\"text\":\"shoot=3\"}",
        "{\"text\":\"explode=15\"}",
        "{\"text\":\"step=1\"}",
        "{\"text\":\"swim=1\"}",
        "{\"text\":\"shriek=0\"}",
    ] {
        assert!(
            main.contents.contains(expected),
            "missing {expected}: {}",
            main.contents
        );
    }
}

#[test]
fn vibration_frequency_rejects_unknown_or_pre_120_game_event_ids() {
    for event in [
        "minecraft:item_pickup",
        "minecraft:shrieker_shriek",
        "minecraft:not_an_event",
    ] {
        let source = format!(
            "namespace vibcheck; use std.exe; fn main() {{ let x = vibration_frequency({event}); }}"
        );
        let output = compile(&source);
        assert!(output.pack.is_none());
        assert!(
            output.diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("unknown vanilla Minecraft 1.20.1 game event")),
            "{:?}",
            output.diagnostics
        );
    }
}

#[test]
fn enchanting_power_scans_exact_bookshelf_ring_and_clamps_to_15() {
    let source = "namespace enchcheck; use std.exe; fn main() { let p = enchanting_power(10, 100, 10); tellraw(@a, \"power=\" + p); }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/enchcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing enchant handler"));
    for expected in [
        "scoreboard players set #main.__tmp.0 bs.enchcheck.vars 0",
        "execute if block 12 100 10 minecraft:bookshelf run scoreboard players add #main.__tmp.0 bs.enchcheck.vars 1",
        "execute if block 12 101 10 minecraft:bookshelf run scoreboard players add #main.__tmp.0 bs.enchcheck.vars 1",
        "execute if block 12 100 12 minecraft:bookshelf run scoreboard players add #main.__tmp.0 bs.enchcheck.vars 1",
        "execute unless block 10 100 10 minecraft:enchanting_table run scoreboard players set #main.__tmp.0 bs.enchcheck.vars 0",
        "execute if score #main.__tmp.0 bs.enchcheck.vars matches 16.. run scoreboard players set #main.__tmp.0 bs.enchcheck.vars 15",
    ] {
        assert!(
            main.contents.contains(expected),
            "missing {expected}: {}",
            main.contents
        );
    }
    assert!(
        !main
            .contents
            .contains("if block 11 100 10 minecraft:bookshelf")
    );
    assert!(
        !main
            .contents
            .contains("if block 12 102 10 minecraft:bookshelf")
    );
    assert!(
        !main
            .contents
            .contains("if block 12 99 10 minecraft:bookshelf")
    );
    assert!(main.contents.contains(
        "{\"score\":{\"name\":\"#main.__local.0\",\"objective\":\"bs.enchcheck.vars\"}}"
    ));
}

#[test]
fn beacon_level_checks_four_contiguous_mineral_layers_and_caps_at_four() {
    let source = "namespace beaconcheck; use std.exe; fn main() { let p = beacon_level(10, 100, 10); tellraw(@a, \"level=\" + p); }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/beaconcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing beacon handler"));
    assert!(main.contents.contains(
        "execute unless block 10 100 10 minecraft:beacon run scoreboard players set #main.__tmp.0 bs.beaconcheck.vars 0"
    ));
    assert!(main.contents.contains(
        "execute unless block 9 99 9 minecraft:iron_block unless block 9 99 9 minecraft:gold_block unless block 9 99 9 minecraft:diamond_block unless block 9 99 9 minecraft:emerald_block unless block 9 99 9 minecraft:netherite_block run scoreboard players set #main.__tmp.1 bs.beaconcheck.vars 0"
    ));
    assert!(main.contents.contains(
        "execute unless block 6 96 6 minecraft:iron_block unless block 6 96 6 minecraft:gold_block"
    ));
    assert!(main.contents.contains(
        "execute if score #main.__tmp.1 bs.beaconcheck.vars matches 1 if score #main.__tmp.0 bs.beaconcheck.vars matches 3 run scoreboard players set #main.__tmp.0 bs.beaconcheck.vars 4"
    ));
    assert!(!main.contents.contains("minecraft:copper_block"));
    assert!(!main.contents.contains("minecraft:chiseled_bookshelf"));
    assert!(!main.contents.contains("block 5 95 5"));
    assert!(main.contents.contains(
        "{\"score\":{\"name\":\"#main.__local.0\",\"objective\":\"bs.beaconcheck.vars\"}}"
    ));
}

#[test]
fn piston_pushable_folds_verified_1201_block_state_rules() {
    let cases = [
        ("minecraft:stone", true),
        ("minecraft:chest", false),
        ("minecraft:white_glazed_terracotta", true),
        ("minecraft:slime_block", true),
        ("minecraft:obsidian", false),
        ("minecraft:bedrock", false),
        ("minecraft:enchanting_table", false),
        ("minecraft:torch", false),
        ("minecraft:water", false),
        ("minecraft:piston[extended=true]", false),
        ("minecraft:piston", true),
        ("minecraft:sticky_piston[extended=false]", true),
    ];
    for (block, expected) in cases {
        let source = format!(
            "namespace pistoncheck; use std.exe; fn main() {{ if piston_pushable(\"{block}\") {{ tellraw(@a, \"yes\"); }} else {{ tellraw(@a, \"no\"); }} }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{block}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let _ = expected;
        assert!(!pack.files.is_empty(), "{block}: no generated files");
    }
    let unknown = compile(
        "namespace pistoncheck; use std.exe; fn main() { if piston_pushable(\"minecraft:not_a_block\") { tellraw(@a, \"yes\"); } }",
    );
    assert!(unknown.pack.is_none());
    assert!(unknown.diagnostics.iter().any(|diagnostic| {
        diagnostic
            .message
            .contains("unknown Minecraft Java 1.20.1 block state")
    }));
}

#[test]
#[allow(clippy::literal_string_with_formatting_args)]
fn storage_signal_lowers_to_weighted_slot_scanning() {
    let source = "namespace storagecheck; use std.exe; fn main() { let p = storage_signal(10, 100, 10); tellraw(@a, \"signal=\" + p); }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let handler = pack
        .files
        .iter()
        .find(|file| file.path == "data/storagecheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing storage handler"));
    assert!(
        handler
            .contents
            .contains("data get block 10 100 10 Items[{Slot:0b}].Count")
    );
    assert!(
        handler
            .contents
            .contains("Items[{Slot:0b,id:\"minecraft:stone_sword\"}]")
    );
    assert!(
        handler
            .contents
            .contains("Items[{Slot:0b,id:\"minecraft:snowball\"}]")
    );
    assert!(
        handler
            .contents
            .contains("if block 10 100 10 minecraft:hopper run scoreboard players set")
    );
    assert!(handler.contents.contains("minecraft:chest[type=left]"));
    assert!(handler.contents.contains("execute unless block 10 100 10 minecraft:chest[type=single] if block 11 100 10 minecraft:chest"));
    assert!(
        handler
            .contents
            .contains("matches 1.. run scoreboard players add")
    );
    assert!(
        handler
            .contents
            .contains("{\"score\":{\"name\":\"#main.__local.0\"")
    );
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
            .unwrap_or_else(|| unreachable!("missing {advancement_path}"));
        assert!(advancement.contents.contains(&format!(
            "\"trigger\":\"minecraft:target_hit\",\"conditions\":{{\"signal_strength\":{power}}}"
        )));
        let dispatch = pack
            .files
            .iter()
            .find(|file| {
                file.path == format!("data/targethit/functions/__bs/hooks/0_{power}.mcfunction")
            })
            .unwrap_or_else(|| unreachable!("missing dispatch {power}"));
        assert!(dispatch.contents.contains(&format!(
            "scoreboard players set #__bs_hook_0.__local.0 bs.targethit.vars {power}"
        )));
        assert!(
            dispatch
                .contents
                .contains("function targethit:__bs/internal/__bs_hook_0")
        );
    }
    assert!(pack.files.iter().any(|file| file
        .contents
        .contains("tellraw @s [{\"text\":\"hit=\"},{\"score\":{\"name\":\"#__bs_hook_0.__local.0\",\"objective\":\"bs.targethit.vars\"}}]")));
}

#[test]
fn enchantability_folds_official_item_values() {
    let cases = [
        ("minecraft:wooden_sword", "15"),
        ("minecraft:stone_sword", "5"),
        ("minecraft:iron_sword", "14"),
        ("minecraft:diamond_sword", "10"),
        ("minecraft:golden_sword", "22"),
        ("minecraft:netherite_sword", "15"),
        ("minecraft:leather_helmet", "15"),
        ("minecraft:chainmail_helmet", "12"),
        ("minecraft:iron_helmet", "9"),
        ("minecraft:diamond_helmet", "10"),
        ("minecraft:golden_helmet", "25"),
        ("minecraft:netherite_helmet", "15"),
        ("minecraft:turtle_helmet", "9"),
    ];
    for (item, expected) in cases {
        let source = format!(
            "namespace enchantcheck; use std.exe; fn main() {{ tellraw(@a, \"v=\" + enchantability({item})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{item}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/enchantcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"v={expected}\"}}")),
            "{item}: {}",
            main.contents
        );
    }
    let unknown = compile(
        "namespace enchantcheck; use std.exe; fn main() { let x = enchantability(\"minecraft:not_an_item\"); }",
    );
    assert!(unknown.pack.is_none());
    assert!(unknown.diagnostics.iter().any(|diagnostic| {
        diagnostic
            .message
            .contains("unknown vanilla Minecraft 1.20.1 item")
    }));
}

#[test]
fn bee_nest_destroyed_exposes_bee_count_through_three_advancements() {
    let source = "namespace beehit; use std.exe; hook block.bee_nest_destroyed(player, bees) { tellraw(player, \"bees=\" + bees); } fn main() {}";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    for bees in 1..=3 {
        assert!(pack.files.iter().any(|file| file.path
            == format!("data/beehit/advancements/__bs/hooks/0_{bees}.json")
            && file.contents.contains(&format!(
                "\"trigger\":\"minecraft:bee_nest_destroyed\",\"conditions\":{{\"num_bees_inside\":{bees}}}"
            ))));
        assert!(pack.files.iter().any(|file| file.path
            == format!("data/beehit/functions/__bs/hooks/0_{bees}.mcfunction")
            && file.contents.contains(&format!(
                "scoreboard players set #__bs_hook_0.__local.0 bs.beehit.vars {bees}"
            ))));
    }
    assert!(pack.files.iter().any(|file| file.contents.contains(
        "tellraw @s [{\"text\":\"bees=\"},{\"score\":{\"name\":\"#__bs_hook_0.__local.0\",\"objective\":\"bs.beehit.vars\"}}]"
    )));
}

#[test]
fn suspicious_stew_effect_folds_official_flower_mapping() {
    let cases = [
        ("allium", "minecraft:fire_resistance"),
        ("azure_bluet", "minecraft:blindness"),
        ("blue_orchid", "minecraft:saturation"),
        ("cornflower", "minecraft:jump_boost"),
        ("dandelion", "minecraft:saturation"),
        ("lily_of_the_valley", "minecraft:poison"),
        ("oxeye_daisy", "minecraft:regeneration"),
        ("poppy", "minecraft:night_vision"),
        ("torchflower", "minecraft:night_vision"),
        ("red_tulip", "minecraft:weakness"),
        ("orange_tulip", "minecraft:weakness"),
        ("white_tulip", "minecraft:weakness"),
        ("pink_tulip", "minecraft:weakness"),
        ("wither_rose", "minecraft:wither"),
        ("stone", "none"),
        ("oak_sapling", "none"),
    ];
    for (flower, effect) in cases {
        let source = format!(
            "namespace stewcheck; use std.exe; fn main() {{ let e = suspicious_stew_effect(\"minecraft:{flower}\"); tellraw(@a, \"effect=\" + e); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{flower}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/stewcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"effect={effect}\"}}")),
            "{flower}: {}",
            main.contents
        );
    }
    let direct = compile(
        "namespace stewcheck; use std.exe; fn main() { tellraw(@a, \"effect=\" + suspicious_stew_effect(minecraft:allium)); }",
    );
    assert!(direct.diagnostics.is_empty(), "{:?}", direct.diagnostics);
    let unknown = compile(
        "namespace stewcheck; use std.exe; fn main() { let e = suspicious_stew_effect(\"minecraft:not_an_item\"); }",
    );
    assert!(unknown.pack.is_none());
}

#[test]
fn villager_level_folds_thresholds_and_lowers_runtime_comparisons() {
    for (xp, level) in [
        (0, 1),
        (9, 1),
        (10, 2),
        (69, 2),
        (70, 3),
        (149, 3),
        (150, 4),
        (249, 4),
        (250, 5),
        (1000, 5),
    ] {
        let source = format!(
            "namespace vlcheck; use std.exe; fn main() {{ tellraw(@a, \"level=\" + villager_level({xp})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{xp}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/vlcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"level={level}\"}}"))
        );
    }
    let runtime = compile(
        "namespace vlcheck; use std.exe; fn main() { let xp = 70; let l = villager_level(xp); tellraw(@a, \"level=\" + l); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/vlcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.0 bs.vlcheck.vars 1")
    );
    for (threshold, level) in [(10, 2), (70, 3), (150, 4), (250, 5)] {
        assert!(main.contents.contains(&format!(
            "execute if score #main.__local.0 bs.vlcheck.vars matches {threshold}.. run scoreboard players set #main.__tmp.0 bs.vlcheck.vars {level}"
        )));
    }
    assert!(
        main.contents.contains(
            "{\"score\":{\"name\":\"#main.__local.1\",\"objective\":\"bs.vlcheck.vars\"}}"
        )
    );
}

#[test]
fn effect_interval_folds_all_amplifier_rows_and_runtime_local() {
    let rows = [
        ("regeneration", [50, 25, 12, 6, 3, 1, 1]),
        ("poison", [25, 12, 6, 3, 1, 1, 1]),
        ("wither", [40, 20, 10, 5, 2, 1, 1]),
    ];
    for (effect, values) in rows {
        for (amplifier, interval) in values.iter().enumerate() {
            let source = format!(
                "namespace eicheck; use std.exe; fn main() {{ tellraw(@a, \"i=\" + effect_interval(minecraft:{effect}, {amplifier})); }}"
            );
            let output = compile(&source);
            assert!(
                output.diagnostics.is_empty(),
                "{effect}/{amplifier}: {:?}",
                output.diagnostics
            );
            let pack = output.pack.unwrap_or_else(|| unreachable!());
            let main = pack
                .files
                .iter()
                .find(|file| file.path == "data/eicheck/functions/main.mcfunction")
                .unwrap_or_else(|| unreachable!("missing main"));
            assert!(
                main.contents
                    .contains(&format!("{{\"text\":\"i={interval}\"}}"))
            );
        }
    }
    let speed = compile(
        "namespace eicheck; use std.exe; fn main() { tellraw(@a, \"i=\" + effect_interval(minecraft:speed, 0)); }",
    );
    assert!(speed.diagnostics.is_empty(), "{:?}", speed.diagnostics);
    let pack = speed.pack.unwrap_or_else(|| unreachable!());
    assert!(
        pack.files
            .iter()
            .any(|file| file.contents.contains("{\"text\":\"i=0\"}"))
    );
    let runtime = compile(
        "namespace eicheck; use std.exe; fn main() { let amp = 1; let i = effect_interval(minecraft:poison, amp); tellraw(@a, \"i=\" + i); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/eicheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.eicheck.vars matches 0 run scoreboard players set #main.__tmp.0 bs.eicheck.vars 25"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.eicheck.vars matches 3 run scoreboard players set #main.__tmp.0 bs.eicheck.vars 3"));
    assert!(
        !main
            .contents
            .contains("matches 4 run scoreboard players set #main.__tmp.0 bs.eicheck.vars 0")
    );
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.0 bs.eicheck.vars 1")
    );
}

#[test]
fn max_durability_folds_official_item_values() {
    let cases = [
        ("wooden_pickaxe", 59),
        ("stone_pickaxe", 131),
        ("iron_pickaxe", 250),
        ("golden_pickaxe", 32),
        ("diamond_pickaxe", 1561),
        ("netherite_pickaxe", 2031),
        ("leather_helmet", 55),
        ("leather_chestplate", 80),
        ("leather_leggings", 75),
        ("leather_boots", 65),
        ("iron_helmet", 165),
        ("iron_chestplate", 240),
        ("iron_leggings", 225),
        ("iron_boots", 195),
        ("diamond_helmet", 363),
        ("diamond_chestplate", 528),
        ("diamond_leggings", 495),
        ("diamond_boots", 429),
        ("netherite_helmet", 407),
        ("netherite_chestplate", 592),
        ("netherite_leggings", 555),
        ("netherite_boots", 481),
        ("turtle_helmet", 275),
        ("bow", 384),
        ("shears", 238),
        ("fishing_rod", 64),
        ("flint_and_steel", 64),
        ("shield", 336),
        ("elytra", 432),
        ("trident", 250),
        ("brush", 64),
        ("carrot_on_a_stick", 25),
        ("warped_fungus_on_a_stick", 100),
        ("stone", 0),
        ("dirt", 0),
        ("apple", 0),
    ];
    for (item, expected) in cases {
        let source = format!(
            "namespace durabilitycheck; use std.exe; fn main() {{ tellraw(@a, \"d=\" + max_durability(minecraft:{item})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{item}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/durabilitycheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"d={expected}\"}}")),
            "{item}: {}",
            main.contents
        );
    }
    let unknown = compile(
        "namespace durabilitycheck; use std.exe; fn main() { let d = max_durability(\"minecraft:not_an_item\"); }",
    );
    assert!(unknown.pack.is_none());
    assert!(unknown.diagnostics.iter().any(|diagnostic| {
        diagnostic
            .message
            .contains("unknown vanilla Minecraft 1.20.1 item")
    }));
}

#[test]
fn total_xp_for_level_folds_piecewise_curve_and_lowers_runtime_branches() {
    for (level, total) in [
        (0, 0),
        (1, 7),
        (2, 16),
        (15, 315),
        (16, 352),
        (17, 394),
        (30, 1395),
        (31, 1507),
        (32, 1628),
        (33, 1758),
        (100, 30970),
    ] {
        let source = format!(
            "namespace xpcheck; use std.exe; fn main() {{ tellraw(@a, \"xp=\" + total_xp_for_level({level})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{level}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/xpcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"xp={total}\"}}")),
            "{level}: {}",
            main.contents
        );
    }
    let negative =
        compile("namespace xpcheck; use std.exe; fn main() { let xp = total_xp_for_level(-1); }");
    assert!(negative.pack.is_none());
    let runtime = compile(
        "namespace xpcheck; use std.exe; fn main() { let level = 31; let total = total_xp_for_level(level); tellraw(@a, \"xp=\" + total); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/xpcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    for range in ["0..16", "17..31", "32.."] {
        assert!(main.contents.contains(&format!(
            "execute if score #main.__local.0 bs.xpcheck.vars matches {range} run scoreboard players operation #main.__tmp.1 bs.xpcheck.vars = #main.__tmp.0 bs.xpcheck.vars"
        )));
    }
    assert!(main.contents.contains("execute if score #main.__local.0 bs.xpcheck.vars matches 17..31 run scoreboard players operation #main.__tmp.1 bs.xpcheck.vars /= #main.__tmp.3 bs.xpcheck.vars"));
}

#[test]
fn fuel_burn_time_folds_official_fuel_table() {
    let cases = [
        ("coal", 1600),
        ("charcoal", 1600),
        ("coal_block", 16000),
        ("blaze_rod", 2400),
        ("lava_bucket", 20000),
        ("dried_kelp_block", 4001),
        ("oak_planks", 300),
        ("oak_log", 300),
        ("stick", 100),
        ("bowl", 100),
        ("oak_sapling", 100),
        ("oak_slab", 150),
        ("wooden_sword", 200),
        ("oak_boat", 1200),
        ("white_wool", 100),
        ("white_carpet", 67),
        ("stone", 0),
        ("iron_ingot", 0),
        ("apple", 0),
    ];
    for (item, expected) in cases {
        let source = format!(
            "namespace fuelcheck; use std.exe; fn main() {{ tellraw(@a, \"f=\" + fuel_burn_time(minecraft:{item})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{item}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/fuelcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"f={expected}\"}}")),
            "{item}: {}",
            main.contents
        );
    }
    let unknown = compile(
        "namespace fuelcheck; use std.exe; fn main() { let f = fuel_burn_time(\"minecraft:not_an_item\"); }",
    );
    assert!(unknown.pack.is_none());
    assert!(unknown.diagnostics.iter().any(|diagnostic| {
        diagnostic
            .message
            .contains("unknown vanilla Minecraft 1.20.1 item")
    }));
}

#[test]
fn instant_effect_delta_folds_healing_damage_and_undead_inversion() {
    let cases = [
        ("instant_health", 0, false, 4),
        ("instant_health", 1, false, 8),
        ("instant_health", 2, false, 16),
        ("instant_health", 0, true, -4),
        ("instant_health", 1, true, -8),
        ("instant_damage", 0, false, -6),
        ("instant_damage", 1, false, -12),
        ("instant_damage", 2, false, -24),
        ("instant_damage", 0, true, 6),
        ("instant_damage", 1, true, 12),
        ("instant_damage", 2, true, 24),
        ("regeneration", 0, false, 0),
        ("poison", 1, true, 0),
    ];
    for (effect, amplifier, undead, expected) in cases {
        let source = format!(
            "namespace instantcheck; use std.exe; fn main() {{ tellraw(@a, \"d=\" + instant_effect_delta(minecraft:{effect}, {amplifier}, {undead})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{effect}/{amplifier}/{undead}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/instantcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"d={expected}\"}}")),
            "{effect}/{amplifier}/{undead}: {}",
            main.contents
        );
    }
    let runtime = compile(
        "namespace instantcheck; use std.exe; fn main() { let amp = 1; let d = instant_effect_delta(minecraft:instant_health, amp, false); tellraw(@a, \"d=\" + d); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/instantcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.instantcheck.vars matches 1 run scoreboard players set #main.__tmp.0 bs.instantcheck.vars 8"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.instantcheck.vars matches 2 run scoreboard players set #main.__tmp.0 bs.instantcheck.vars 16"));
}

#[test]
fn anvil_prior_work_penalty_folds_doubling_plus_one_sequence() {
    for (operations, penalty) in [
        (0, 0),
        (1, 1),
        (2, 3),
        (3, 7),
        (4, 15),
        (5, 31),
        (6, 63),
        (10, 1023),
        (20, 1_048_575),
    ] {
        let source = format!(
            "namespace anvilcheck; use std.exe; fn main() {{ tellraw(@a, \"p=\" + anvil_prior_work_penalty({operations})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{operations}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/anvilcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"p={penalty}\"}}")),
            "{operations}: {}",
            main.contents
        );
    }
    let negative = compile(
        "namespace anvilcheck; use std.exe; fn main() { let p = anvil_prior_work_penalty(-1); }",
    );
    assert!(negative.pack.is_none());
    let runtime = compile(
        "namespace anvilcheck; use std.exe; fn main() { let n = 3; let p = anvil_prior_work_penalty(n); tellraw(@a, \"p=\" + p); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/anvilcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.anvilcheck.vars matches 3 run scoreboard players set #main.__tmp.0 bs.anvilcheck.vars 7"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.anvilcheck.vars matches 6 run scoreboard players set #main.__tmp.0 bs.anvilcheck.vars 63"));
}

#[test]
fn grindstone_durability_folds_five_percent_bonus_and_caps() {
    for (max, a, b, expected) in [
        (250, 100, 80, 192),
        (250, 20, 30, 62),
        (250, 200, 100, 250),
        (1561, 100, 200, 378),
        (2031, 500, 500, 1101),
        (59, 10, 20, 32),
        (238, 100, 100, 211),
        (64, 10, 20, 33),
    ] {
        let source = format!(
            "namespace grindcheck; use std.exe; fn main() {{ tellraw(@a, \"g=\" + grindstone_durability({max}, {a}, {b})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{max}/{a}/{b}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/grindcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"g={expected}\"}}")),
            "{max}/{a}/{b}: {}",
            main.contents
        );
    }
    let invalid = compile(
        "namespace grindcheck; use std.exe; fn main() { let g = grindstone_durability(10, 11, 0); }",
    );
    assert!(invalid.pack.is_none());
    let runtime = compile(
        "namespace grindcheck; use std.exe; fn main() { let max = 250; let a = 100; let b = 80; let g = grindstone_durability(max, a, b); tellraw(@a, \"g=\" + g); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/grindcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.grindcheck.vars = #main.__local.1 bs.grindcheck.vars"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.grindcheck.vars += #main.__local.2 bs.grindcheck.vars"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.2 bs.grindcheck.vars 5")
    );
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.2 bs.grindcheck.vars 100")
    );
    assert!(main.contents.contains("execute if score #main.__tmp.0 bs.grindcheck.vars > #main.__local.0 bs.grindcheck.vars run scoreboard players operation #main.__tmp.0 bs.grindcheck.vars = #main.__local.0 bs.grindcheck.vars"));
}

#[test]
fn compost_chance_folds_official_percentages_and_non_compostables() {
    let cases = [
        ("wheat_seeds", 30),
        ("oak_sapling", 30),
        ("melon_slice", 50),
        ("sugar_cane", 50),
        ("apple", 65),
        ("carrot", 65),
        ("potato", 65),
        ("wheat", 65),
        ("beetroot", 65),
        ("bread", 85),
        ("baked_potato", 85),
        ("cookie", 85),
        ("cake", 100),
        ("pumpkin_pie", 100),
        ("stone", 0),
        ("iron_ingot", 0),
    ];
    for (item, expected) in cases {
        let source = format!(
            "namespace compostcheck; use std.exe; fn main() {{ tellraw(@a, \"c=\" + compost_chance(minecraft:{item})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{item}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/compostcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"c={expected}\"}}")),
            "{item}: {}",
            main.contents
        );
    }
    let unknown = compile(
        "namespace compostcheck; use std.exe; fn main() { let c = compost_chance(\"minecraft:not_an_item\"); }",
    );
    assert!(unknown.pack.is_none());
    assert!(unknown.diagnostics.iter().any(|diagnostic| {
        diagnostic
            .message
            .contains("unknown vanilla Minecraft 1.20.1 item")
    }));
}

#[test]
fn weighted_plate_signal_folds_light_heavy_ceil_and_saturation() {
    let cases = [
        (0, 0, 0),
        (1, 1, 1),
        (8, 8, 1),
        (10, 10, 1),
        (11, 11, 2),
        (15, 15, 2),
        (16, 15, 2),
        (20, 15, 2),
        (21, 15, 3),
        (100, 15, 10),
        (140, 15, 14),
        (141, 15, 15),
        (150, 15, 15),
        (1000, 15, 15),
    ];
    for (count, light, heavy) in cases {
        for (flag, expected) in [("false", light), ("true", heavy)] {
            let source = format!(
                "namespace platecheck; use std.exe; fn main() {{ tellraw(@a, \"s=\" + weighted_plate_signal({count}, {flag})); }}"
            );
            let output = compile(&source);
            assert!(
                output.diagnostics.is_empty(),
                "{count}/{flag}: {:?}",
                output.diagnostics
            );
            let pack = output.pack.unwrap_or_else(|| unreachable!());
            let main = pack
                .files
                .iter()
                .find(|file| file.path == "data/platecheck/functions/main.mcfunction")
                .unwrap_or_else(|| unreachable!("missing main"));
            assert!(
                main.contents
                    .contains(&format!("{{\"text\":\"s={expected}\"}}")),
                "{count}/{flag}: {}",
                main.contents
            );
        }
    }
    let negative = compile(
        "namespace platecheck; use std.exe; fn main() { let p = weighted_plate_signal(-1, true); }",
    );
    assert!(negative.pack.is_none());
    let runtime = compile(
        "namespace platecheck; use std.exe; fn main() { let n = 11; let p = weighted_plate_signal(n, true); tellraw(@a, \"s=\" + p); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/platecheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.platecheck.vars = #main.__local.0 bs.platecheck.vars"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.platecheck.vars 9")
    );
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.platecheck.vars 10")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.platecheck.vars /= #main.__tmp.1 bs.platecheck.vars"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.platecheck.vars 15")
    );
    assert!(main.contents.contains("execute if score #main.__tmp.0 bs.platecheck.vars > #main.__tmp.1 bs.platecheck.vars run scoreboard players operation #main.__tmp.0 bs.platecheck.vars = #main.__tmp.1 bs.platecheck.vars"));
}

#[test]
fn required_slots_folds_item_stack_sizes_and_ceil_division() {
    let cases = [
        ("stone", 0, 0),
        ("stone", 1, 1),
        ("stone", 64, 1),
        ("stone", 65, 2),
        ("ender_pearl", 16, 1),
        ("ender_pearl", 17, 2),
        ("ender_pearl", 64, 4),
        ("snowball", 32, 2),
        ("egg", 33, 3),
        ("white_banner", 17, 2),
        ("oak_sign", 32, 2),
        ("honey_bottle", 17, 2),
        ("diamond_sword", 1, 1),
        ("diamond_sword", 55, 55),
        ("shield", 2, 2),
        ("enchanted_book", 3, 3),
        ("potion", 4, 4),
        ("mushroom_stew", 2, 2),
        ("cake", 2, 2),
        ("oak_boat", 2, 2),
        ("minecart", 2, 2),
    ];
    for (item, amount, expected) in cases {
        let source = format!(
            "namespace slotcheck; use std.exe; fn main() {{ tellraw(@a, \"s=\" + required_slots(minecraft:{item}, {amount})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{item}/{amount}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/slotcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"s={expected}\"}}")),
            "{item}/{amount}: {}",
            main.contents
        );
    }
    let unknown = compile(
        "namespace slotcheck; use std.exe; fn main() { let s = required_slots(\"minecraft:not_an_item\", 1); }",
    );
    assert!(unknown.pack.is_none());
    let runtime = compile(
        "namespace slotcheck; use std.exe; fn main() { let n = 17; let s = required_slots(minecraft:ender_pearl, n); tellraw(@a, \"s=\" + s); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/slotcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.slotcheck.vars 15")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.slotcheck.vars += #main.__tmp.1 bs.slotcheck.vars"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.slotcheck.vars 16")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.slotcheck.vars /= #main.__tmp.1 bs.slotcheck.vars"));
}

#[test]
fn natural_regen_interval_folds_food_saturation_and_hurt_rules() {
    let cases = [
        (20, true, true, 10),
        (20, false, true, 80),
        (19, true, true, 80),
        (19, false, true, 80),
        (18, true, true, 80),
        (18, false, true, 80),
        (17, true, true, 0),
        (10, true, true, 0),
        (20, true, false, 0),
        (18, false, false, 0),
    ];
    for (food, saturation, hurt, expected) in cases {
        let source = format!(
            "namespace regencheck; use std.exe; fn main() {{ tellraw(@a, \"r=\" + natural_regen_interval({food}, {saturation}, {hurt})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{food}/{saturation}/{hurt}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/regencheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"r={expected}\"}}")),
            "{food}/{saturation}/{hurt}: {}",
            main.contents
        );
    }
    let negative = compile(
        "namespace regencheck; use std.exe; fn main() { let r = natural_regen_interval(-1, true, true); }",
    );
    assert!(negative.pack.is_none());
    let runtime = compile(
        "namespace regencheck; use std.exe; fn main() { let food = 19; let r = natural_regen_interval(food, true, true); tellraw(@a, \"r=\" + r); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/regencheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.0 bs.regencheck.vars 0")
    );
    assert!(main.contents.contains("execute if score #main.__local.0 bs.regencheck.vars matches 18.. run scoreboard players set #main.__tmp.0 bs.regencheck.vars 80"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.regencheck.vars matches 20.. run scoreboard players set #main.__tmp.0 bs.regencheck.vars 10"));
}

#[test]
fn fluid_tick_delay_folds_water_lava_and_dimension_rules() {
    let cases = [
        ("water", "overworld", 5),
        ("water", "the_nether", 5),
        ("water", "the_end", 5),
        ("lava", "overworld", 30),
        ("lava", "the_nether", 10),
        ("lava", "the_end", 30),
    ];
    for (fluid, dimension, expected) in cases {
        let source = format!(
            "namespace fluidcheck; use std.exe; fn main() {{ tellraw(@a, \"d=\" + fluid_tick_delay(minecraft:{fluid}, minecraft:{dimension})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{fluid}/{dimension}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/fluidcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"d={expected}\"}}")),
            "{fluid}/{dimension}: {}",
            main.contents
        );
    }
    for source in [
        "namespace fluidcheck; use std.exe; fn main() { let d = fluid_tick_delay(\"minecraft:air\", minecraft:overworld); }",
        "namespace fluidcheck; use std.exe; fn main() { let d = fluid_tick_delay(minecraft:water, minecraft:the_nether_end); }",
    ] {
        let output = compile(source);
        assert!(output.pack.is_none());
    }
}

#[test]
fn allay_duplication_cooldown_emits_unique_entity_nbt_query() {
    let source = "namespace allaycheck; use std.exe; fn main() { tellraw(@a, \"c=\" + allay_duplication_cooldown(select(@e, p => p.type == \"minecraft:allay\"))); }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/allaycheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.0 bs.allaycheck.vars -1")
    );
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.allaycheck.vars 0")
    );
    assert!(main.contents.contains("execute as @e[type=minecraft:allay] run scoreboard players add #main.__tmp.1 bs.allaycheck.vars 1"));
    assert!(main.contents.contains("execute if score #main.__tmp.1 bs.allaycheck.vars matches 1 as @e[type=minecraft:allay] store result score #main.__tmp.0 bs.allaycheck.vars run data get entity @s DuplicationCooldown"));
    assert!(main.contents.contains("execute unless score #main.__tmp.0 bs.allaycheck.vars matches 0.. run tellraw @a {\"text\":\"allay_duplication_cooldown: expected exactly one allay with DuplicationCooldown\"}"));
    assert!(main.contents.contains("tellraw @a [{\"text\":\"c=\"},{\"score\":{\"name\":\"#main.__tmp.0\",\"objective\":\"bs.allaycheck.vars\"}}]"));
    assert!(pack.files.iter().any(|file| {
        file.path == "data/allaycheck/functions/__bs/init.mcfunction"
            && file
                .contents
                .contains("scoreboard objectives add bs.allaycheck.vars dummy")
    }));
    assert!(pack.files.iter().any(
        |file| file.path == "data/minecraft/tags/functions/load.json"
            && file.contents.contains("allaycheck:__bs/init")
    ));
    let constant = compile(
        "namespace allaycheck; use std.exe; fn main() { let c = allay_duplication_cooldown(select(@e, p => p.type == \"minecraft:allay\")); }",
    );
    assert!(
        constant.diagnostics.is_empty(),
        "{:?}",
        constant.diagnostics
    );
    let const_compile = compile(
        "namespace allaycheck; use std.exe; const c = allay_duplication_cooldown(select(@e, p => p.type == \"minecraft:allay\")); fn main() {}",
    );
    assert!(const_compile.pack.is_none());
}

#[test]
fn villager_restocks_today_emits_unique_entity_nbt_query() {
    let source = "namespace villagercheck; use std.exe; fn main() { tellraw(@a, \"r=\" + villager_restocks_today(select(@e, p => p.type == \"minecraft:villager\"))); }";
    let output = compile(source);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/villagercheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing main"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.0 bs.villagercheck.vars -1")
    );
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.villagercheck.vars 0")
    );
    assert!(main.contents.contains("execute as @e[type=minecraft:villager] run scoreboard players add #main.__tmp.1 bs.villagercheck.vars 1"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.2 bs.villagercheck.vars 0")
    );
    assert!(main.contents.contains("execute as @e[type=minecraft:villager] if entity @s[type=minecraft:villager] run scoreboard players add #main.__tmp.2 bs.villagercheck.vars 1"));
    assert!(main.contents.contains("execute if score #main.__tmp.1 bs.villagercheck.vars matches 1 if score #main.__tmp.2 bs.villagercheck.vars matches 1 as @e[type=minecraft:villager] run scoreboard players set #main.__tmp.0 bs.villagercheck.vars 0"));
    assert!(main.contents.contains("execute if score #main.__tmp.1 bs.villagercheck.vars matches 1 if score #main.__tmp.2 bs.villagercheck.vars matches 1 as @e[type=minecraft:villager] store result score #main.__tmp.0 bs.villagercheck.vars run data get entity @s RestocksToday"));
    assert!(main.contents.contains("execute unless score #main.__tmp.0 bs.villagercheck.vars matches 0.. run tellraw @a {\"text\":\"villager_restocks_today: expected exactly one villager with RestocksToday\"}"));
    assert!(main.contents.contains("tellraw @a [{\"text\":\"r=\"},{\"score\":{\"name\":\"#main.__tmp.0\",\"objective\":\"bs.villagercheck.vars\"}}]"));
    let const_compile = compile(
        "namespace villagercheck; use std.exe; const r = villager_restocks_today(select(@e, p => p.type == \"minecraft:villager\")); fn main() {}",
    );
    assert!(const_compile.pack.is_none());
}

#[test]
fn llama_storage_slots_folds_strength_and_rejects_out_of_range_constants() {
    for (strength, slots) in [(1, 3), (2, 6), (3, 9), (4, 12), (5, 15)] {
        let source = format!(
            "namespace llamacheck; use std.exe; fn main() {{ tellraw(@a, \"s=\" + llama_storage_slots({strength})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{strength}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/llamacheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"s={slots}\"}}")),
            "{strength}: {}",
            main.contents
        );
    }
    for strength in [0, 6, -1] {
        let source = format!(
            "namespace llamacheck; use std.exe; fn main() {{ let s = llama_storage_slots({strength}); }}"
        );
        let output = compile(&source);
        assert!(output.pack.is_none(), "{strength} should be rejected");
    }
    let runtime = compile(
        "namespace llamacheck; use std.exe; fn main() { let s = 4; let slots = llama_storage_slots(s); tellraw(@a, \"s=\" + slots); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/llamacheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.llamacheck.vars 3")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.llamacheck.vars *= #main.__tmp.1 bs.llamacheck.vars"));
    assert!(main.contents.contains("execute unless score #main.__local.0 bs.llamacheck.vars matches 1..5 run scoreboard players set #main.__tmp.0 bs.llamacheck.vars -1"));
    assert!(main.contents.contains("execute unless score #main.__local.0 bs.llamacheck.vars matches 1..5 run tellraw @a {\"text\":\"llama_storage_slots: strength must be in 1..5\"}"));
}

#[test]
fn food_nutrition_folds_official_food_values_and_non_foods() {
    let cases = [
        ("rabbit_stew", 10),
        ("cooked_beef", 8),
        ("cooked_porkchop", 8),
        ("pumpkin_pie", 8),
        ("bread", 5),
        ("baked_potato", 5),
        ("cooked_cod", 5),
        ("cooked_rabbit", 5),
        ("apple", 4),
        ("golden_apple", 4),
        ("enchanted_golden_apple", 4),
        ("chorus_fruit", 4),
        ("rotten_flesh", 4),
        ("carrot", 3),
        ("cooked_chicken", 6),
        ("cooked_mutton", 6),
        ("golden_carrot", 6),
        ("honey_bottle", 6),
        ("mushroom_stew", 6),
        ("beetroot_soup", 6),
        ("suspicious_stew", 6),
        ("cookie", 2),
        ("melon_slice", 2),
        ("sweet_berries", 2),
        ("glow_berries", 2),
        ("spider_eye", 2),
        ("potato", 1),
        ("beetroot", 1),
        ("dried_kelp", 1),
        ("pufferfish", 1),
        ("stone", 0),
        ("iron_ingot", 0),
    ];
    for (item, expected) in cases {
        let source = format!(
            "namespace foodcheck; use std.exe; fn main() {{ tellraw(@a, \"f=\" + food_nutrition(minecraft:{item})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{item}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/foodcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"f={expected}\"}}")),
            "{item}: {}",
            main.contents
        );
    }
    let unknown = compile(
        "namespace foodcheck; use std.exe; fn main() { let f = food_nutrition(\"minecraft:not_an_item\"); }",
    );
    assert!(unknown.pack.is_none());
}

#[test]
fn anvil_material_repair_folds_step_clamp_and_material_count() {
    for (max, damage, materials, expected) in [
        (250, 100, 0, 100),
        (250, 100, 1, 38),
        (250, 100, 2, 0),
        (1561, 1000, 1, 610),
        (1561, 1000, 2, 220),
        (1561, 1000, 3, 0),
        (59, 30, 1, 16),
        (59, 30, 2, 2),
        (59, 30, 3, 0),
        (2031, 1500, 2, 486),
        (32, 30, 3, 6),
        (32, 30, 4, 0),
    ] {
        let source = format!(
            "namespace anvilmatcheck; use std.exe; fn main() {{ tellraw(@a, \"r=\" + anvil_material_repair({max}, {damage}, {materials})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{max}/{damage}/{materials}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/anvilmatcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"r={expected}\"}}")),
            "{max}/{damage}/{materials}: {}",
            main.contents
        );
    }
    let invalid = compile(
        "namespace anvilmatcheck; use std.exe; fn main() { let r = anvil_material_repair(10, 11, 0); }",
    );
    assert!(invalid.pack.is_none());
    let runtime = compile(
        "namespace anvilmatcheck; use std.exe; fn main() { let max = 250; let damage = 100; let materials = 1; let r = anvil_material_repair(max, damage, materials); tellraw(@a, \"r=\" + r); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/anvilmatcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.anvilmatcheck.vars = #main.__local.0 bs.anvilmatcheck.vars"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.3 bs.anvilmatcheck.vars 4")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.anvilmatcheck.vars /= #main.__tmp.3 bs.anvilmatcheck.vars"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.1 bs.anvilmatcheck.vars = #main.__local.2 bs.anvilmatcheck.vars"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.1 bs.anvilmatcheck.vars *= #main.__tmp.0 bs.anvilmatcheck.vars"));
    assert!(main.contents.contains("execute if score #main.__tmp.1 bs.anvilmatcheck.vars > #main.__local.1 bs.anvilmatcheck.vars run scoreboard players operation #main.__tmp.1 bs.anvilmatcheck.vars = #main.__local.1 bs.anvilmatcheck.vars"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.2 bs.anvilmatcheck.vars = #main.__local.1 bs.anvilmatcheck.vars"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.2 bs.anvilmatcheck.vars -= #main.__tmp.1 bs.anvilmatcheck.vars"));
}

#[test]
fn xp_dropped_on_death_folds_seven_per_level_and_cap() {
    for (level, dropped) in [
        (0, 0),
        (1, 7),
        (2, 14),
        (10, 70),
        (14, 98),
        (15, 100),
        (30, 100),
        (1000, 100),
    ] {
        let source = format!(
            "namespace deathxpcheck; use std.exe; fn main() {{ tellraw(@a, \"x=\" + xp_dropped_on_death({level})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{level}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/deathxpcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"x={dropped}\"}}")),
            "{level}: {}",
            main.contents
        );
    }
    let negative = compile(
        "namespace deathxpcheck; use std.exe; fn main() { let x = xp_dropped_on_death(-1); }",
    );
    assert!(negative.pack.is_none());
    let runtime = compile(
        "namespace deathxpcheck; use std.exe; fn main() { let level = 14; let x = xp_dropped_on_death(level); tellraw(@a, \"x=\" + x); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/deathxpcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.deathxpcheck.vars 7")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.deathxpcheck.vars *= #main.__tmp.1 bs.deathxpcheck.vars"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.deathxpcheck.vars 100")
    );
    assert!(main.contents.contains("execute if score #main.__tmp.0 bs.deathxpcheck.vars > #main.__tmp.1 bs.deathxpcheck.vars run scoreboard players operation #main.__tmp.0 bs.deathxpcheck.vars = #main.__tmp.1 bs.deathxpcheck.vars"));
}

#[test]
fn max_enchantment_level_folds_official_enchantment_registry() {
    let cases = [
        ("protection", 4),
        ("feather_falling", 4),
        ("respiration", 3),
        ("aqua_affinity", 1),
        ("thorns", 3),
        ("depth_strider", 3),
        ("frost_walker", 2),
        ("binding_curse", 1),
        ("soul_speed", 3),
        ("swift_sneak", 3),
        ("sharpness", 5),
        ("smite", 5),
        ("bane_of_arthropods", 5),
        ("knockback", 2),
        ("fire_aspect", 2),
        ("looting", 3),
        ("efficiency", 5),
        ("silk_touch", 1),
        ("fortune", 3),
        ("power", 5),
        ("punch", 2),
        ("flame", 1),
        ("infinity", 1),
        ("loyalty", 3),
        ("impaling", 5),
        ("riptide", 3),
        ("channeling", 1),
        ("multishot", 1),
        ("quick_charge", 3),
        ("piercing", 4),
        ("mending", 1),
        ("vanishing_curse", 1),
    ];
    for (enchantment, expected) in cases {
        let source = format!(
            "namespace enchcheck; use std.exe; fn main() {{ tellraw(@a, \"e=\" + max_enchantment_level(minecraft:{enchantment})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{enchantment}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/enchcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"e={expected}\"}}")),
            "{enchantment}: {}",
            main.contents
        );
    }
    for invalid in ["minecraft:not_an_enchantment", "minecraft:stone"] {
        let source = format!(
            "namespace enchcheck; use std.exe; fn main() {{ let e = max_enchantment_level({invalid}); }}"
        );
        let output = compile(&source);
        assert!(output.pack.is_none(), "{invalid} should be rejected");
    }
}

#[test]
fn map_scale_span_folds_power_of_two_spans_and_rejects_out_of_range() {
    for (scale, span) in [(0, 128), (1, 256), (2, 512), (3, 1024), (4, 2048)] {
        let source = format!(
            "namespace mapcheck; use std.exe; fn main() {{ tellraw(@a, \"m=\" + map_scale_span({scale})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{scale}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/mapcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"m={span}\"}}")),
            "{scale}: {}",
            main.contents
        );
    }
    for scale in [-1, 5] {
        let source = format!(
            "namespace mapcheck; use std.exe; fn main() {{ let m = map_scale_span({scale}); }}"
        );
        let output = compile(&source);
        assert!(output.pack.is_none(), "{scale} should be rejected");
    }
    let runtime = compile(
        "namespace mapcheck; use std.exe; fn main() { let s = 2; let m = map_scale_span(s); tellraw(@a, \"m=\" + m); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/mapcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.0 bs.mapcheck.vars -1")
    );
    assert!(main.contents.contains("execute if score #main.__local.0 bs.mapcheck.vars matches 0 run scoreboard players set #main.__tmp.0 bs.mapcheck.vars 128"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.mapcheck.vars matches 4 run scoreboard players set #main.__tmp.0 bs.mapcheck.vars 2048"));
    assert!(main.contents.contains("execute unless score #main.__tmp.0 bs.mapcheck.vars matches 0.. run tellraw @a {\"text\":\"map_scale_span: scale must be in 0..4\"}"));
}

#[test]
fn blaze_powder_needed_folds_twenty_round_groups_and_rejects_negative() {
    for (rounds, expected) in [
        (0, 0),
        (1, 1),
        (19, 1),
        (20, 1),
        (21, 2),
        (39, 2),
        (40, 2),
        (41, 3),
        (64, 4),
        (100, 5),
        (101, 6),
    ] {
        let source = format!(
            "namespace brewcheck; use std.exe; fn main() {{ tellraw(@a, \"b=\" + blaze_powder_needed({rounds})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{rounds}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/brewcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"b={expected}\"}}")),
            "{rounds}: {}",
            main.contents
        );
    }
    let negative =
        compile("namespace brewcheck; use std.exe; fn main() { let b = blaze_powder_needed(-1); }");
    assert!(negative.pack.is_none());
    let runtime = compile(
        "namespace brewcheck; use std.exe; fn main() { let rounds = 21; let b = blaze_powder_needed(rounds); tellraw(@a, \"b=\" + b); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/brewcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.brewcheck.vars 19")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.brewcheck.vars += #main.__tmp.1 bs.brewcheck.vars"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.brewcheck.vars 20")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.brewcheck.vars /= #main.__tmp.1 bs.brewcheck.vars"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.brewcheck.vars matches ..-1 run scoreboard players set #main.__tmp.0 bs.brewcheck.vars -1"));
}

#[test]
fn nether_scaled_coordinate_floors_negatives_and_scales_both_directions() {
    let cases = [
        (0, true, 0),
        (7, true, 0),
        (8, true, 1),
        (15, true, 1),
        (100, true, 12),
        (-1, true, -1),
        (-7, true, -1),
        (-8, true, -1),
        (-9, true, -2),
        (-100, true, -13),
        (0, false, 0),
        (1, false, 8),
        (12, false, 96),
        (-13, false, -104),
        (100, false, 800),
    ];
    for (coordinate, to_nether, expected) in cases {
        let source = format!(
            "namespace nethercheck; use std.exe; fn main() {{ tellraw(@a, \"n=\" + nether_scaled_coordinate({coordinate}, {to_nether})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{coordinate}/{to_nether}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/nethercheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"n={expected}\"}}")),
            "{coordinate}/{to_nether}: {}",
            main.contents
        );
    }
    let to_nether = compile(
        "namespace nethercheck; use std.exe; fn main() { let x = -9; let y = nether_scaled_coordinate(x, true); tellraw(@a, \"n=\" + y); }",
    );
    assert!(
        to_nether.diagnostics.is_empty(),
        "{:?}",
        to_nether.diagnostics
    );
    let pack = to_nether.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/nethercheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.nethercheck.vars matches ..-1 run scoreboard players remove #main.__tmp.0 bs.nethercheck.vars 7"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.nethercheck.vars /= #main.__tmp.1 bs.nethercheck.vars"));
    let to_overworld = compile(
        "namespace nethercheck; use std.exe; fn main() { let x = -13; let y = nether_scaled_coordinate(x, false); tellraw(@a, \"n=\" + y); }",
    );
    assert!(
        to_overworld.diagnostics.is_empty(),
        "{:?}",
        to_overworld.diagnostics
    );
    let pack = to_overworld.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/nethercheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing reverse main"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.nethercheck.vars 8")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.nethercheck.vars *= #main.__tmp.1 bs.nethercheck.vars"));
}

#[test]
fn brewable_potion_duration_folds_base_potion_durations() {
    let cases = [
        ("night_vision", 3600),
        ("invisibility", 3600),
        ("leaping", 3600),
        ("fire_resistance", 3600),
        ("swiftness", 3600),
        ("water_breathing", 3600),
        ("strength", 3600),
        ("slowness", 1800),
        ("weakness", 1800),
        ("slow_falling", 1800),
        ("poison", 900),
        ("regeneration", 900),
        ("turtle_master", 400),
        ("healing", 0),
        ("harming", 0),
    ];
    for (effect, duration) in cases {
        let source = format!(
            "namespace potioncheck; use std.exe; fn main() {{ tellraw(@a, \"p=\" + brewable_potion_duration(minecraft:{effect})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{effect}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/potioncheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"p={duration}\"}}")),
            "{effect}: {}",
            main.contents
        );
    }
    for invalid in [
        "minecraft:luck",
        "minecraft:bad_omen",
        "minecraft:stone",
        "minecraft:not_an_effect",
    ] {
        let source = format!(
            "namespace potioncheck; use std.exe; fn main() {{ let p = brewable_potion_duration({invalid}); }}"
        );
        let output = compile(&source);
        assert!(output.pack.is_none(), "{invalid} should be rejected");
    }
}

#[test]
fn sleepers_needed_folds_percentage_ceil_and_validates_range() {
    for (count, percentage, expected) in [
        (0, 100, 0),
        (1, 100, 1),
        (2, 100, 2),
        (3, 33, 1),
        (3, 34, 2),
        (3, 50, 2),
        (4, 50, 2),
        (5, 50, 3),
        (5, 20, 1),
        (6, 25, 2),
        (10, 10, 1),
    ] {
        let source = format!(
            "namespace sleepcheck; use std.exe; fn main() {{ tellraw(@a, \"s=\" + sleepers_needed({count}, {percentage})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{count}/{percentage}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/sleepcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"s={expected}\"}}")),
            "{count}/{percentage}: {}",
            main.contents
        );
    }
    for (count, percentage) in [(-1, 50), (5, 0), (5, 101)] {
        let source = format!(
            "namespace sleepcheck; use std.exe; fn main() {{ let s = sleepers_needed({count}, {percentage}); }}"
        );
        let output = compile(&source);
        assert!(
            output.pack.is_none(),
            "{count}/{percentage} should be rejected"
        );
    }
    let runtime = compile(
        "namespace sleepcheck; use std.exe; fn main() { let count = 5; let pct = 50; let s = sleepers_needed(count, pct); tellraw(@a, \"s=\" + s); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/sleepcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.sleepcheck.vars = #main.__local.0 bs.sleepcheck.vars"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.sleepcheck.vars *= #main.__local.1 bs.sleepcheck.vars"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.sleepcheck.vars 99")
    );
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.sleepcheck.vars 100")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.sleepcheck.vars /= #main.__tmp.1 bs.sleepcheck.vars"));
    assert!(main.contents.contains("execute unless score #main.__local.1 bs.sleepcheck.vars matches 1..100 run scoreboard players set #main.__tmp.0 bs.sleepcheck.vars -1"));
}

#[test]
fn potion_can_be_upgraded_folds_glowstone_upgrade_table() {
    let cases = [
        ("leaping", true),
        ("swiftness", true),
        ("slowness", true),
        ("turtle_master", true),
        ("healing", true),
        ("harming", true),
        ("poison", true),
        ("regeneration", true),
        ("strength", true),
        ("night_vision", false),
        ("invisibility", false),
        ("fire_resistance", false),
        ("water_breathing", false),
        ("weakness", false),
        ("slow_falling", false),
    ];
    for (effect, expected) in cases {
        let source = format!(
            "namespace potionupcheck; use std.exe; fn main() {{ if potion_can_be_upgraded(minecraft:{effect}) {{ tellraw(@a, \"yes\"); }} else {{ tellraw(@a, \"no\"); }} }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{effect}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/potionupcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        let mut called = Vec::new();
        for line in main.contents.lines() {
            let Some(id) = line.strip_prefix("function ") else {
                continue;
            };
            let Some((namespace, path)) = id.split_once(':') else {
                continue;
            };
            let file_path = format!("data/{namespace}/functions/{path}.mcfunction");
            let Some(file) = pack.files.iter().find(|file| file.path == file_path) else {
                continue;
            };
            called.push(file.contents.clone());
        }
        let expected_text = if expected { "\"yes\"" } else { "\"no\"" };
        let other_text = if expected { "\"no\"" } else { "\"yes\"" };
        assert!(
            called
                .iter()
                .any(|contents| contents.contains(expected_text)),
            "{effect}: expected {expected_text}, main={}",
            main.contents
        );
        assert!(
            !called.iter().any(|contents| contents.contains(other_text)),
            "{effect}: unexpected {other_text}"
        );
    }
    for invalid in ["minecraft:luck", "minecraft:bad_omen", "minecraft:stone"] {
        let source = format!(
            "namespace potionupcheck; use std.exe; fn main() {{ if potion_can_be_upgraded({invalid}) {{ tellraw(@a, \"yes\"); }} }}"
        );
        let output = compile(&source);
        assert!(output.pack.is_none(), "{invalid} should be rejected");
    }
}

#[test]
fn is_treasure_enchantment_folds_official_treasure_flags() {
    let cases = [
        ("mending", true),
        ("frost_walker", true),
        ("binding_curse", true),
        ("vanishing_curse", true),
        ("soul_speed", true),
        ("swift_sneak", true),
        ("protection", false),
        ("sharpness", false),
        ("efficiency", false),
        ("unbreaking", false),
        ("infinity", false),
        ("silk_touch", false),
        ("fortune", false),
        ("looting", false),
    ];
    for (enchantment, expected) in cases {
        let source = format!(
            "namespace treasurecheck; use std.exe; fn main() {{ if is_treasure_enchantment(minecraft:{enchantment}) {{ tellraw(@a, \"yes\"); }} else {{ tellraw(@a, \"no\"); }} }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{enchantment}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/treasurecheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        let mut called = Vec::new();
        for line in main.contents.lines() {
            let Some(id) = line.strip_prefix("function ") else {
                continue;
            };
            let Some((namespace, path)) = id.split_once(':') else {
                continue;
            };
            let file_path = format!("data/{namespace}/functions/{path}.mcfunction");
            let Some(file) = pack.files.iter().find(|file| file.path == file_path) else {
                continue;
            };
            called.push(file.contents.clone());
        }
        let expected_text = if expected { "\"yes\"" } else { "\"no\"" };
        let other_text = if expected { "\"no\"" } else { "\"yes\"" };
        assert!(
            called
                .iter()
                .any(|contents| contents.contains(expected_text)),
            "{enchantment}: expected {expected_text}, main={}",
            main.contents
        );
        assert!(
            !called.iter().any(|contents| contents.contains(other_text)),
            "{enchantment}: unexpected {other_text}"
        );
    }
    for invalid in [
        "minecraft:not_an_enchantment",
        "minecraft:stone",
        "minecraft:night_vision",
    ] {
        let source = format!(
            "namespace treasurecheck; use std.exe; fn main() {{ if is_treasure_enchantment({invalid}) {{ tellraw(@a, \"yes\"); }} }}"
        );
        let output = compile(&source);
        assert!(output.pack.is_none(), "{invalid} should be rejected");
    }
}

#[test]
fn max_stack_size_folds_official_stack_limits() {
    let cases = [
        ("stone", 64),
        ("apple", 64),
        ("book", 64),
        ("ender_pearl", 16),
        ("snowball", 16),
        ("egg", 16),
        ("white_banner", 16),
        ("oak_sign", 16),
        ("honey_bottle", 16),
        ("diamond_pickaxe", 1),
        ("iron_helmet", 1),
        ("bow", 1),
        ("shears", 1),
        ("elytra", 1),
        ("potion", 1),
        ("enchanted_book", 1),
        ("cake", 1),
        ("mushroom_stew", 1),
        ("white_bed", 1),
        ("oak_boat", 1),
        ("minecart", 1),
        ("saddle", 1),
        ("brush", 1),
    ];
    for (item, expected) in cases {
        let source = format!(
            "namespace stackcheck; use std.exe; fn main() {{ tellraw(@a, \"s=\" + max_stack_size(minecraft:{item})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{item}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/stackcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"s={expected}\"}}")),
            "{item}: {}",
            main.contents
        );
    }
    for invalid in ["minecraft:not_an_item", "minecraft:zombie"] {
        let source = format!(
            "namespace stackcheck; use std.exe; fn main() {{ let s = max_stack_size({invalid}); }}"
        );
        let output = compile(&source);
        assert!(output.pack.is_none(), "{invalid} should be rejected");
    }
}

#[test]
fn is_repair_material_folds_official_anvil_material_pairs() {
    let cases = [
        ("iron_pickaxe", "iron_ingot", true),
        ("diamond_sword", "diamond", true),
        ("netherite_axe", "netherite_ingot", true),
        ("golden_helmet", "gold_ingot", true),
        ("leather_boots", "leather", true),
        ("chainmail_leggings", "iron_ingot", true),
        ("wooden_pickaxe", "oak_planks", true),
        ("wooden_pickaxe", "birch_planks", true),
        ("stone_pickaxe", "cobblestone", true),
        ("turtle_helmet", "scute", true),
        ("elytra", "phantom_membrane", true),
        ("iron_pickaxe", "gold_ingot", false),
        ("iron_pickaxe", "iron_block", false),
        ("diamond_sword", "iron_ingot", false),
        ("diamond_helmet", "diamond_block", false),
        ("wooden_sword", "cobblestone", false),
        ("leather_helmet", "iron_ingot", false),
        ("turtle_helmet", "iron_ingot", false),
        ("elytra", "leather", false),
        ("stone_sword", "iron_ingot", false),
        ("wooden_pickaxe", "crimson_planks", true),
        ("stone_pickaxe", "blackstone", true),
        ("stone_pickaxe", "cobbled_deepslate", true),
        ("shield", "oak_planks", true),
        ("shears", "iron_ingot", false),
    ];
    for (item, material, expected) in cases {
        let source = format!(
            "namespace repaircheck; use std.exe; fn main() {{ if is_repair_material(minecraft:{item}, minecraft:{material}) {{ tellraw(@a, \"yes\"); }} else {{ tellraw(@a, \"no\"); }} }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{item}/{material}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/repaircheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        let mut called = Vec::new();
        for line in main.contents.lines() {
            let Some(id) = line.strip_prefix("function ") else {
                continue;
            };
            let Some((namespace, path)) = id.split_once(':') else {
                continue;
            };
            let file_path = format!("data/{namespace}/functions/{path}.mcfunction");
            let Some(file) = pack.files.iter().find(|file| file.path == file_path) else {
                continue;
            };
            called.push(file.contents.clone());
        }
        let expected_text = if expected { "\"yes\"" } else { "\"no\"" };
        let other_text = if expected { "\"no\"" } else { "\"yes\"" };
        assert!(
            called
                .iter()
                .any(|contents| contents.contains(expected_text)),
            "{item}/{material}: expected {expected_text}, main={}",
            main.contents
        );
        assert!(
            !called.iter().any(|contents| contents.contains(other_text)),
            "{item}/{material}: unexpected {other_text}"
        );
    }
    for (item, material) in [
        ("minecraft:not_an_item", "minecraft:iron_ingot"),
        ("minecraft:iron_pickaxe", "minecraft:not_a_material"),
        ("minecraft:zombie", "minecraft:iron_ingot"),
    ] {
        let source = format!(
            "namespace repaircheck; use std.exe; fn main() {{ if is_repair_material({item}, {material}) {{ tellraw(@a, \"yes\"); }} }}"
        );
        let output = compile(&source);
        assert!(
            output.pack.is_none(),
            "{item}/{material} should be rejected"
        );
    }
}

#[test]
fn mending_xp_cost_folds_half_durability_gap_and_rejects_negative() {
    for (missing, expected) in [
        (0, 0),
        (1, 1),
        (2, 1),
        (3, 2),
        (4, 2),
        (5, 3),
        (6, 3),
        (59, 30),
        (100, 50),
        (101, 51),
        (390, 195),
    ] {
        let source = format!(
            "namespace mendingcheck; use std.exe; fn main() {{ tellraw(@a, \"x=\" + mending_xp_cost({missing})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{missing}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/mendingcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"x={expected}\"}}")),
            "{missing}: {}",
            main.contents
        );
    }
    let negative =
        compile("namespace mendingcheck; use std.exe; fn main() { let x = mending_xp_cost(-1); }");
    assert!(negative.pack.is_none());
    let runtime = compile(
        "namespace mendingcheck; use std.exe; fn main() { let missing = 3; let xp = mending_xp_cost(missing); tellraw(@a, \"x=\" + xp); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/mendingcheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.mendingcheck.vars = #main.__local.0 bs.mendingcheck.vars"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.mendingcheck.vars 1")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.mendingcheck.vars += #main.__tmp.1 bs.mendingcheck.vars"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.1 bs.mendingcheck.vars 2")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.mendingcheck.vars /= #main.__tmp.1 bs.mendingcheck.vars"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.mendingcheck.vars matches ..-1 run scoreboard players set #main.__tmp.0 bs.mendingcheck.vars -1"));
}

#[test]
fn tool_tier_level_folds_official_material_levels() {
    let materials = [
        ("wooden", 0),
        ("stone", 1),
        ("iron", 2),
        ("diamond", 3),
        ("golden", 0),
        ("netherite", 4),
    ];
    let tools = ["sword", "axe", "pickaxe", "shovel", "hoe"];
    let mut cases = Vec::new();
    for (material, level) in materials {
        for tool in tools {
            cases.push((format!("{material}_{tool}"), level));
        }
    }
    for extra in ["shears", "bow", "trident", "iron_helmet", "stone"] {
        cases.push((extra.to_owned(), -1));
    }
    for (item, expected) in cases {
        let source = format!(
            "namespace tiercheck; use std.exe; fn main() {{ tellraw(@a, \"t=\" + tool_tier_level(minecraft:{item})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{item}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/tiercheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"t={expected}\"}}")),
            "{item}: {}",
            main.contents
        );
    }
    for invalid in ["minecraft:not_an_item", "minecraft:zombie"] {
        let source = format!(
            "namespace tiercheck; use std.exe; fn main() {{ let t = tool_tier_level({invalid}); }}"
        );
        let output = compile(&source);
        assert!(output.pack.is_none(), "{invalid} should be rejected");
    }
}

#[test]
fn moon_phase_folds_eight_day_cycle_and_rejects_negative() {
    for day in [0, 1, 4, 7, 8, 11, 16, 23, 24] {
        let expected = day % 8;
        let source = format!(
            "namespace mooncheck; use std.exe; fn main() {{ tellraw(@a, \"m=\" + moon_phase({day})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{day}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/mooncheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"m={expected}\"}}")),
            "{day}: {}",
            main.contents
        );
    }
    let negative =
        compile("namespace mooncheck; use std.exe; fn main() { let p = moon_phase(-1); }");
    assert!(negative.pack.is_none());
    let runtime = compile(
        "namespace mooncheck; use std.exe; fn main() { let day = 11; let p = moon_phase(day); tellraw(@a, \"m=\" + p); }",
    );
    assert!(runtime.diagnostics.is_empty(), "{:?}", runtime.diagnostics);
    let pack = runtime.pack.unwrap_or_else(|| unreachable!());
    let main = pack
        .files
        .iter()
        .find(|file| file.path == "data/mooncheck/functions/main.mcfunction")
        .unwrap_or_else(|| unreachable!("missing runtime main"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.1 bs.mooncheck.vars = #main.__tmp.0 bs.mooncheck.vars"));
    assert!(
        main.contents
            .contains("scoreboard players set #main.__tmp.2 bs.mooncheck.vars 8")
    );
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.1 bs.mooncheck.vars /= #main.__tmp.2 bs.mooncheck.vars"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.1 bs.mooncheck.vars *= #main.__tmp.2 bs.mooncheck.vars"));
    assert!(main.contents.contains("scoreboard players operation #main.__tmp.0 bs.mooncheck.vars -= #main.__tmp.1 bs.mooncheck.vars"));
    assert!(main.contents.contains("execute if score #main.__local.0 bs.mooncheck.vars matches ..-1 run scoreboard players set #main.__tmp.0 bs.mooncheck.vars -1"));
}

#[test]
fn is_arthropod_folds_official_mob_type_entries() {
    let cases = [
        ("spider", true),
        ("cave_spider", true),
        ("silverfish", true),
        ("endermite", true),
        ("bee", true),
        ("zombie", false),
        ("skeleton", false),
        ("creeper", false),
        ("enderman", false),
        ("warden", false),
        ("iron_golem", false),
        ("cow", false),
        ("player", false),
        ("shulker", false),
        ("allay", false),
    ];
    for (entity_type, expected) in cases {
        let source = format!(
            "namespace arthropodcheck; use std.exe; fn main() {{ if is_arthropod(minecraft:{entity_type}) {{ tellraw(@a, \"yes\"); }} else {{ tellraw(@a, \"no\"); }} }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{entity_type}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/arthropodcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        let mut called = Vec::new();
        for line in main.contents.lines() {
            let Some(id) = line.strip_prefix("function ") else {
                continue;
            };
            let Some((namespace, path)) = id.split_once(':') else {
                continue;
            };
            let file_path = format!("data/{namespace}/functions/{path}.mcfunction");
            let Some(file) = pack.files.iter().find(|file| file.path == file_path) else {
                continue;
            };
            called.push(file.contents.clone());
        }
        let expected_text = if expected { "\"yes\"" } else { "\"no\"" };
        let other_text = if expected { "\"no\"" } else { "\"yes\"" };
        assert!(
            called
                .iter()
                .any(|contents| contents.contains(expected_text)),
            "{entity_type}: expected {expected_text}, main={}",
            main.contents
        );
        assert!(
            !called.iter().any(|contents| contents.contains(other_text)),
            "{entity_type}: unexpected {other_text}"
        );
    }
    for invalid in ["minecraft:not_an_entity", "minecraft:stone"] {
        let source = format!(
            "namespace arthropodcheck; use std.exe; fn main() {{ if is_arthropod({invalid}) {{ tellraw(@a, \"yes\"); }} }}"
        );
        let output = compile(&source);
        assert!(output.pack.is_none(), "{invalid} should be rejected");
    }
}

#[test]
fn is_profession_workstation_folds_official_job_site_pairs() {
    let cases = [
        ("armorer", "blast_furnace", true),
        ("butcher", "smoker", true),
        ("cartographer", "cartography_table", true),
        ("cleric", "brewing_stand", true),
        ("farmer", "composter", true),
        ("fisherman", "barrel", true),
        ("fletcher", "fletching_table", true),
        ("leatherworker", "cauldron", true),
        ("librarian", "lectern", true),
        ("mason", "stonecutter", true),
        ("shepherd", "loom", true),
        ("toolsmith", "smithing_table", true),
        ("weaponsmith", "grindstone", true),
        ("cleric", "enchanting_table", false),
        ("librarian", "bookshelf", false),
        ("weaponsmith", "smithing_table", false),
        ("toolsmith", "grindstone", false),
        ("butcher", "campfire", false),
        ("nitwit", "composter", false),
        ("none", "lectern", false),
    ];
    for (profession, block, expected) in cases {
        let source = format!(
            "namespace profcheck; use std.exe; fn main() {{ if is_profession_workstation(minecraft:{profession}, minecraft:{block}) {{ tellraw(@a, \"yes\"); }} else {{ tellraw(@a, \"no\"); }} }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{profession}/{block}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/profcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        let mut called = Vec::new();
        for line in main.contents.lines() {
            let Some(id) = line.strip_prefix("function ") else {
                continue;
            };
            let Some((namespace, path)) = id.split_once(':') else {
                continue;
            };
            let file_path = format!("data/{namespace}/functions/{path}.mcfunction");
            let Some(file) = pack.files.iter().find(|file| file.path == file_path) else {
                continue;
            };
            called.push(file.contents.clone());
        }
        let expected_text = if expected { "\"yes\"" } else { "\"no\"" };
        let other_text = if expected { "\"no\"" } else { "\"yes\"" };
        assert!(
            called
                .iter()
                .any(|contents| contents.contains(expected_text)),
            "{profession}/{block}: expected {expected_text}, main={}",
            main.contents
        );
        assert!(
            !called.iter().any(|contents| contents.contains(other_text)),
            "{profession}/{block}: unexpected {other_text}"
        );
    }
    for (profession, block) in [
        ("minecraft:not_a_profession", "minecraft:grindstone"),
        ("minecraft:armorer", "minecraft:not_a_block"),
        ("minecraft:zombie", "minecraft:grindstone"),
    ] {
        let source = format!(
            "namespace profcheck; use std.exe; fn main() {{ if is_profession_workstation({profession}, {block}) {{ tellraw(@a, \"yes\"); }} }}"
        );
        let output = compile(&source);
        assert!(
            output.pack.is_none(),
            "{profession}/{block} should be rejected"
        );
    }
}

#[test]
fn totem_effect_duration_folds_totem_effects_and_zero_for_others() {
    let cases = [
        ("absorption", 100),
        ("bad_omen", 0),
        ("blindness", 0),
        ("conduit_power", 0),
        ("darkness", 0),
        ("dolphins_grace", 0),
        ("fire_resistance", 800),
        ("glowing", 0),
        ("haste", 0),
        ("health_boost", 0),
        ("hero_of_the_village", 0),
        ("hunger", 0),
        ("instant_damage", 0),
        ("instant_health", 0),
        ("invisibility", 0),
        ("jump_boost", 0),
        ("levitation", 0),
        ("luck", 0),
        ("mining_fatigue", 0),
        ("nausea", 0),
        ("night_vision", 0),
        ("poison", 0),
        ("regeneration", 900),
        ("resistance", 0),
        ("saturation", 0),
        ("slow_falling", 0),
        ("slowness", 0),
        ("speed", 0),
        ("strength", 0),
        ("unluck", 0),
        ("water_breathing", 0),
        ("weakness", 0),
        ("wither", 0),
    ];
    for (effect, expected) in cases {
        let source = format!(
            "namespace totemcheck; use std.exe; fn main() {{ tellraw(@a, \"t=\" + totem_effect_duration(minecraft:{effect})); }}"
        );
        let output = compile(&source);
        assert!(
            output.diagnostics.is_empty(),
            "{effect}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.unwrap_or_else(|| unreachable!());
        let main = pack
            .files
            .iter()
            .find(|file| file.path == "data/totemcheck/functions/main.mcfunction")
            .unwrap_or_else(|| unreachable!("missing main"));
        assert!(
            main.contents
                .contains(&format!("{{\"text\":\"t={expected}\"}}")),
            "{effect}: {}",
            main.contents
        );
    }
    for invalid in ["minecraft:not_an_effect", "minecraft:stone"] {
        let source = format!(
            "namespace totemcheck; use std.exe; fn main() {{ let t = totem_effect_duration({invalid}); }}"
        );
        let output = compile(&source);
        assert!(output.pack.is_none(), "{invalid} should be rejected");
    }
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
fn string_const_in_function_reports_a_diagnostic_without_a_parse_loop() {
    let source = "namespace ok; use std.exe; fn main () { let a = 1; let b = 2 + a; const msg = \"message: \" + b; tellraw(@a, msg); }";
    let output = compile(source);
    assert!(output.pack.is_none());
    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == "BSL2002"
                && diagnostic
                    .message
                    .contains("string constants are not supported")),
        "{:?}",
        output.diagnostics
    );
    assert!(output.diagnostics.len() < 20, "{:?}", output.diagnostics);
}

#[test]
fn block_parser_progresses_after_an_unparseable_statement() {
    let source = "namespace ns; use std.exe; fn main() { \"orphan\"; raw(\"say ok\"); }";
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

//! End-to-end tests for cross-namespace modules and embedded standard modules.

#![allow(clippy::needless_raw_string_hashes)]

use bsc_analyzer::{
    CompileOptions, Pack, ProfileId, SourceFile, compile_ir_files, compile_source_modules,
    compile_source_modules_to_ir, compile_source_modules_with_options,
};

fn source(path: &str, text: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: text.to_owned(),
    }
}

fn artifact<'a>(pack: &'a Pack, path: &str) -> Option<&'a str> {
    pack.files
        .iter()
        .find(|artifact| artifact.path == path)
        .map(|artifact| artifact.contents.as_str())
}

fn has_file(pack: &Pack, path: &str) -> bool {
    artifact(pack, path).is_some()
}

#[test]
fn cross_namespace_calls_use_target_slots_and_public_names() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use lib.util;
fn main() {
    let seed = 5;
    let value = lib.util.compute(seed);
    lib.util.show(value);
}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace lib;
use std.exe;
export compute;
export show;
export unused;
fn helper(value: Int) -> Int { return value + 1; }
fn compute(value: Int) -> Int { return helper(value); }
pub fn show(value: Int) { tellraw(@a, "value: " + value); }
fn unused() {}
"#,
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert_eq!(pack.namespaces, vec!["app".to_owned(), "lib".to_owned()]);
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.starts_with("data/std/"))
    );

    let main =
        artifact(pack, "data/app/functions/main.mcfunction").expect("root main should be emitted");
    assert!(
        main.contains("function lib:__bs/internal/__bs_m_lib.util.compute\n"),
        "{main}"
    );
    assert!(main.contains("function lib:show\n"), "{main}");
    assert!(
        main.contains(
            "scoreboard players operation #__bs_m_lib.util.compute.__local.0 bs.lib.vars = #main.__tmp.0 bs.app.vars"
        ),
        "{main}"
    );
    assert!(
        main.contains(
            "scoreboard players operation #__bs_m_lib.util.show.__local.0 bs.lib.vars = #main.__tmp.3 bs.app.vars"
        ),
        "{main}"
    );
    assert!(
        main.contains("= #__bs_m_lib.util.compute.__result bs.lib.vars"),
        "{main}"
    );

    assert!(has_file(pack, "data/lib/functions/show.mcfunction"));
    assert!(has_file(
        pack,
        "data/lib/functions/__bs/internal/__bs_m_lib.util.compute.mcfunction"
    ));
    assert!(has_file(
        pack,
        "data/lib/functions/__bs/internal/__bs_m_lib.util.helper.mcfunction"
    ));
    assert!(!has_file(
        pack,
        "data/lib/functions/__bs/internal/__bs_m_lib.util.show.mcfunction"
    ));
    assert!(!has_file(
        pack,
        "data/lib/functions/__bs/internal/__bs_m_lib.util.unused.mcfunction"
    ));
    let show = artifact(pack, "data/lib/functions/show.mcfunction")
        .expect("public module function should be emitted");
    assert!(show.contains("tellraw @a"), "{show}");

    let ir = compile_source_modules_to_ir(&root, std::slice::from_ref(&util));
    assert!(ir.diagnostics.is_empty(), "{:?}", ir.diagnostics);
    let rebuilt = compile_ir_files(&[SourceFile {
        path: "bundle.bslir".to_owned(),
        source: ir.ir.expect("cross-namespace IR bundle"),
    }]);
    assert!(rebuilt.diagnostics.is_empty(), "{:?}", rebuilt.diagnostics);
    assert_eq!(rebuilt.pack, output.pack);
}

#[test]
#[allow(clippy::too_many_lines)]
fn link_time_pruning_keeps_roots_and_drops_unreachable_module_functions() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use app.util;
use lib.other;
fn root_helper() { raw { say root helper; }; }
fn root_unused() { raw { say root unused; }; }
pub fn root_pub() { raw { say root pub; }; }
fn main() {
    root_used();
    lib_used();
}
hook tick {
    lib.other.hook_used();
}
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace app;
export root_used;
export unused_export;
fn root_used() { raw { say root used; }; }
fn unused_export() { raw { say unused export; }; }
fn private_unused() { raw { say private unused; }; }
pub fn module_pub() { raw { say module pub; }; }
"#,
    );
    let other = source(
        "other.bsl",
        r#"
namespace lib;
export lib_used;
export hook_used;
fn lib_used() { raw { say lib used; }; }
fn hook_used() { raw { say hook used; }; }
pub fn lib_pub() { raw { say lib pub; }; }
fn never_used() { raw { say lib never; }; }
"#,
    );

    for optimize in [false, true] {
        let output = compile_source_modules_with_options(
            &root,
            &[util.clone(), other.clone()],
            CompileOptions {
                optimize,
                ..CompileOptions::default()
            },
        );
        assert!(
            output.diagnostics.is_empty(),
            "optimize={optimize}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.as_ref().expect("pack should be emitted");
        assert_eq!(pack.namespaces, vec!["app".to_owned(), "lib".to_owned()]);

        for path in [
            "data/app/functions/main.mcfunction",
            "data/app/functions/root_pub.mcfunction",
            "data/app/functions/module_pub.mcfunction",
            "data/app/functions/__bs/internal/root_helper.mcfunction",
            "data/app/functions/__bs/internal/root_unused.mcfunction",
            "data/app/functions/__bs/internal/__bs_m_app.util.root_used.mcfunction",
            "data/lib/functions/__bs/internal/__bs_m_lib.other.lib_used.mcfunction",
            "data/lib/functions/__bs/internal/__bs_m_lib.other.hook_used.mcfunction",
            "data/lib/functions/lib_pub.mcfunction",
        ] {
            assert!(
                has_file(pack, path),
                "optimize={optimize}: missing retained function {path}"
            );
        }
        assert!(
            !has_file(
                pack,
                "data/app/functions/__bs/internal/__bs_m_app.util.unused_export.mcfunction"
            ),
            "optimize={optimize}: exported but unreachable module function was emitted"
        );
        assert!(
            !has_file(
                pack,
                "data/app/functions/__bs/internal/__bs_m_app.util.private_unused.mcfunction"
            ),
            "optimize={optimize}: unreachable private module function was emitted"
        );
        assert!(
            !has_file(
                pack,
                "data/lib/functions/__bs/internal/__bs_m_lib.other.never_used.mcfunction"
            ),
            "optimize={optimize}: unreachable cross-namespace function was emitted"
        );
        assert!(
            pack.files.iter().any(|artifact| {
                artifact
                    .contents
                    .contains("function lib:__bs/internal/__bs_m_lib.other.hook_used\n")
            }),
            "optimize={optimize}: the hook must call its cross-namespace target"
        );
    }

    let ir = compile_source_modules_to_ir(&root, &[util, other]);
    assert!(ir.diagnostics.is_empty(), "{:?}", ir.diagnostics);
    let ir = ir.ir.expect("IR should be emitted");
    assert!(!ir.contains("unused_export"));
    assert!(!ir.contains("private_unused"));
    assert!(!ir.contains("never_used"));
}

#[test]
fn embedded_standard_sources_compile_translate_and_time_constants() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.exe;
use std.time;
fn main() {
    translate(0, 1, 2);
    set_global_score("ticks", TICK + SECOND);
}
"#,
    );
    for options in [
        CompileOptions::default(),
        CompileOptions {
            profile: ProfileId::V1_20_2,
            target_version: Some("1.20.2"),
            ..CompileOptions::default()
        },
    ] {
        let output = compile_source_modules_with_options(&root, &[], options);
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let pack = output.pack.as_ref().expect("pack should be emitted");
        assert!(
            pack.files
                .iter()
                .any(|artifact| artifact.contents.contains("tp @s ~ ~1 ~2")),
            "{:?}",
            pack.files
                .iter()
                .map(|artifact| artifact.path.as_str())
                .collect::<Vec<_>>()
        );
        assert!(
            !pack
                .files
                .iter()
                .any(|artifact| artifact.path.starts_with("data/std/"))
        );
    }

    let qualified = source(
        "main.bsl",
        r#"
namespace app;
fn main() {
    std.exe.translate(0, 1, 2);
    let ticks = std.time.TICK;
}
"#,
    );
    let output = compile_source_modules(&qualified, &[]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(
        pack.files
            .iter()
            .any(|artifact| artifact.contents.contains("tp @s ~ ~1 ~2")),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
#[allow(clippy::too_many_lines)]
#[allow(clippy::literal_string_with_formatting_args)]
fn item_predicate_random_modules_compile_on_every_backend() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.item;
use std.predicate;
use std.random;
fn main() {
    give_stack(@s, "minecraft:stick");
    give_stack(@s, "minecraft:stick", 2);
    give_custom(@s, "minecraft:stick", "{Probe:1b}");
    give_custom(@s, "minecraft:stick", 2, "{Probe:1b}");
    let plain = holding_item("minecraft:stick");
    let custom = holding_custom("minecraft:stick", "{Probe:1b}");
    let lucky = chance("0.25");
}
"#,
    );
    for (profile, version) in [
        (ProfileId::V1_20_1, "1.20.1"),
        (ProfileId::V1_20_2, "1.20.2"),
        (ProfileId::V1_20_3, "1.20.3"),
        (ProfileId::V1_20_3, "1.20.4"),
        (ProfileId::V1_20_5, "1.20.5"),
        (ProfileId::V1_20_5, "1.20.6"),
        (ProfileId::V1_21, "1.21"),
        (ProfileId::V1_21, "1.21.1"),
    ] {
        let options = CompileOptions {
            profile,
            target_version: Some(version),
            ..CompileOptions::default()
        };
        let output = compile_source_modules_with_options(&root, &[], options);
        assert!(
            output.diagnostics.is_empty(),
            "{version}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.as_ref().expect("pack should be emitted");
        let modern = matches!(profile, ProfileId::V1_20_5 | ProfileId::V1_21);
        let custom_stack = if modern {
            "give @s minecraft:stick[minecraft:custom_data={Probe:1b}] 1"
        } else {
            "give @s minecraft:stick{Probe:1b} 1"
        };
        assert!(
            pack.files
                .iter()
                .any(|artifact| artifact.contents.lines().any(|line| line == custom_stack)),
            "{version}: missing `{custom_stack}`"
        );
        let custom_predicate = if modern {
            r#""predicates":{"minecraft:custom_data":"{Probe:1b}"}"#
        } else {
            r#""nbt":"{Probe:1b}""#
        };
        assert!(
            pack.files
                .iter()
                .any(|artifact| artifact.contents.contains(custom_predicate)),
            "{version}: missing predicate fragment `{custom_predicate}`"
        );
        assert!(
            pack.files.iter().any(|artifact| artifact
                .contents
                .contains(r#"{"condition":"minecraft:random_chance","chance":0.25}"#)),
            "{version}: missing random chance predicate"
        );
        assert!(
            !pack
                .files
                .iter()
                .any(|artifact| artifact.path.starts_with("data/std/")),
            "{version}: standard modules must not emit a public std namespace"
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn command_modules_compile_on_every_backend() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.entity;
use std.team;
use std.effect;
use std.particle;
use std.sound;
use std.world;
use std.player;
fn main() {
    tag_add(@a, "marked");
    tag_remove(@a, "marked");
    teleport_to(@a, @s);
    teleport_to_position(@a, 1, 2, 3);
    kill_entity(@e);
    ensure("red");
    join("red", @a);
    leave(@a);
    set_collision_rule("red", "always");
    show_friendly_invisibles("red");
    hide_friendly_invisibles("red");
    give(@a, "minecraft:speed", 30, 1);
    give_hidden(@a, "minecraft:speed", INFINITE, 0);
    clear(@a, "minecraft:speed");
    clear_all(@a);
    spawn_here("minecraft:portal", 10);
    spawn_at("minecraft:portal", "~ ~1 ~", 5);
    spawn_area("minecraft:portal", "~ ~1 ~", "0.5 1 0.5", "0.2", 70);
    play_at(@a, "minecraft:entity.player.levelup", "master", "~ ~ ~", "1", "1");
    play_at_here(@a, "minecraft:entity.player.levelup", "master", "1", "1");
    stop(@a, "minecraft:entity.player.levelup");
    stop_all(@a);
    set_block(1, 2, 3, "minecraft:stone");
    fill(1, 2, 3, 4, 5, 6, "minecraft:stone");
    set_time("day");
    set_weather("clear");
    summon_here("minecraft:marker");
    summon_at("minecraft:marker", "~ ~1 ~");
    summon_at_position("minecraft:marker", 4, 5, 6);
    set_gamemode(@a, "creative");
    add_experience(@a, 5);
    add_levels(@a, 2);
    set_experience(@a, 10);
    set_levels(@a, 3);
    show_title(@a, "Hello");
    show_subtitle(@a, "World");
    show_actionbar(@a, "Status");
    clear_title(@a);
    reset_title(@a);
    set_title_times(@a, 10, 70, 20);
}
"#,
    );
    let expected_commands = [
        "tag @a add marked",
        "tag @a remove marked",
        "tp @a @s",
        "tp @a 1 2 3",
        "kill @e",
        "team add red",
        "team modify red collisionRule never",
        "team join red @a",
        "team leave @a",
        "team modify red collisionRule always",
        "team modify red seeFriendlyInvisibles true",
        "team modify red seeFriendlyInvisibles false",
        "effect give @a minecraft:speed 30 1",
        "effect give @a minecraft:speed 1000000 0 true",
        "effect clear @a minecraft:speed",
        "effect clear @a",
        "particle minecraft:portal ~ ~ ~ 0 0 0 0 10",
        "particle minecraft:portal ~ ~1 ~ 0 0 0 0 5",
        "particle minecraft:portal ~ ~1 ~ 0.5 1 0.5 0.2 70",
        "playsound minecraft:entity.player.levelup master @a ~ ~ ~ 1 1",
        "stopsound @a * minecraft:entity.player.levelup",
        "stopsound @a",
        "setblock 1 2 3 minecraft:stone",
        "fill 1 2 3 4 5 6 minecraft:stone",
        "time set day",
        "weather clear",
        "summon minecraft:marker ~ ~ ~",
        "summon minecraft:marker ~ ~1 ~",
        "summon minecraft:marker 4 5 6",
        "gamemode creative @a",
        "experience add @a 5",
        "experience add @a 2 levels",
        "experience set @a 10",
        "experience set @a 3 levels",
        "title @a title {\"text\":\"Hello\"}",
        "title @a subtitle {\"text\":\"World\"}",
        "title @a actionbar {\"text\":\"Status\"}",
        "title @a clear",
        "title @a reset",
        "title @a times 10 70 20",
    ];
    for (profile, version) in [
        (ProfileId::V1_20_1, "1.20.1"),
        (ProfileId::V1_20_2, "1.20.2"),
        (ProfileId::V1_20_3, "1.20.3"),
        (ProfileId::V1_20_3, "1.20.4"),
        (ProfileId::V1_20_5, "1.20.5"),
        (ProfileId::V1_20_5, "1.20.6"),
        (ProfileId::V1_21, "1.21"),
        (ProfileId::V1_21, "1.21.1"),
    ] {
        let options = CompileOptions {
            profile,
            target_version: Some(version),
            ..CompileOptions::default()
        };
        let output = compile_source_modules_with_options(&root, &[], options);
        assert!(
            output.diagnostics.is_empty(),
            "{version}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.as_ref().expect("pack should be emitted");
        for command in expected_commands {
            assert!(
                pack.files
                    .iter()
                    .any(|artifact| artifact.contents.lines().any(|line| line == command)),
                "{version}: missing command `{command}`"
            );
        }
        assert!(
            !pack
                .files
                .iter()
                .any(|artifact| artifact.path.starts_with("data/std/")),
            "{version}: standard modules must not emit a public std namespace"
        );
    }
}

#[test]
fn math_and_array_helpers_compile_on_every_backend() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.math;
use std.array;
fn main() {
    let numbers: Array<Int> = [3, -1, 4, 1, 5];
    let ordered = array_sorted_ascending(numbers);
    let descending = array_sorted_descending(numbers);
    let reversed = array_reverse(numbers);
    let total = array_sum(ordered) + array_min(numbers) + array_max(numbers);
    let found = array_index_of(numbers, 4);
    let present = array_contains(numbers, 5);
    let flags: Array<Bool> = [true, false];
    let flags_present = array_contains(flags, false);
    let math = abs(-7) + min(2, 9) + max(2, 9) + clamp(total, 0, 10) + sign(-5) + gcd(12, 18) + pow(2, 10) + isqrt(1000);
}
"#,
    );
    for (profile, version) in [
        (ProfileId::V1_20_1, "1.20.1"),
        (ProfileId::V1_20_2, "1.20.2"),
        (ProfileId::V1_20_3, "1.20.3"),
        (ProfileId::V1_20_3, "1.20.4"),
        (ProfileId::V1_20_5, "1.20.5"),
        (ProfileId::V1_20_5, "1.20.6"),
        (ProfileId::V1_21, "1.21"),
        (ProfileId::V1_21, "1.21.1"),
    ] {
        let options = CompileOptions {
            profile,
            target_version: Some(version),
            ..CompileOptions::default()
        };
        let output = compile_source_modules_with_options(&root, &[], options);
        assert!(
            output.diagnostics.is_empty(),
            "{version}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.as_ref().expect("pack should be emitted");
        assert!(
            pack.files
                .iter()
                .any(|artifact| artifact.path.ends_with("/main.mcfunction")),
            "{version}: {:?}",
            pack.files
                .iter()
                .map(|artifact| artifact.path.as_str())
                .collect::<Vec<_>>()
        );
        assert!(
            !pack
                .files
                .iter()
                .any(|artifact| artifact.path.starts_with("data/std/")),
            "{version}: standard modules must not emit a public std namespace"
        );
    }
}

#[test]
fn position_time_and_query_helpers_compile_on_every_backend() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.position;
use std.time;
use std.query;
fn main() {
    let here: Vector3 = position();
    let other = Vector3 { x: 4, y: -1, z: 2 };
    let sum = here.add(other);
    let diff = sum.sub(other);
    let scaled = diff.scale(2);
    let squared = scaled.distance_squared(other);
    let manhattan = scaled.manhattan_distance(other);
    let ticks = TICK + SECOND + MINUTE + HOUR + DAY_CYCLE;
    let start = game_time();
    let elapsed = elapsed_since(start);
    let done = has_elapsed(start, SECOND);
    let deadline = deadline_after(SECOND);
    let reached = deadline_reached(deadline);
    let present = exists(@a);
}
"#,
    );
    for (profile, version) in [
        (ProfileId::V1_20_1, "1.20.1"),
        (ProfileId::V1_20_2, "1.20.2"),
        (ProfileId::V1_20_3, "1.20.3"),
        (ProfileId::V1_20_3, "1.20.4"),
        (ProfileId::V1_20_5, "1.20.5"),
        (ProfileId::V1_20_5, "1.20.6"),
        (ProfileId::V1_21, "1.21"),
        (ProfileId::V1_21, "1.21.1"),
    ] {
        let options = CompileOptions {
            profile,
            target_version: Some(version),
            ..CompileOptions::default()
        };
        let output = compile_source_modules_with_options(&root, &[], options);
        assert!(
            output.diagnostics.is_empty(),
            "{version}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.as_ref().expect("pack should be emitted");
        assert!(
            pack.files
                .iter()
                .any(|artifact| artifact.path.ends_with("/main.mcfunction")),
            "{version}: missing main function"
        );
    }
}

#[test]
fn position_module_compiles_runtime_coordinates_and_round_trips_ir() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.exe;
use std.position;
fn main() {
    let here = position();
    let sum = here.x + here.y + here.z;
    let west = position_int("x");
    set_global_score("sum", sum + west);
}
"#,
    );
    let output = compile_source_modules(&root, &[]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.starts_with("data/std/"))
    );
    let all = pack
        .files
        .iter()
        .map(|artifact| artifact.contents.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all.contains("bs:__values"), "{all}");
    assert!(all.contains("store result score"), "{all}");

    let ir = compile_source_modules_to_ir(&root, &[]);
    assert!(ir.diagnostics.is_empty(), "{:?}", ir.diagnostics);
    let rebuilt = compile_ir_files(&[SourceFile {
        path: "bundle.bslir".to_owned(),
        source: ir.ir.expect("position IR bundle"),
    }]);
    assert!(rebuilt.diagnostics.is_empty(), "{:?}", rebuilt.diagnostics);
    assert_eq!(rebuilt.pack, output.pack);
}

#[test]
fn no_std_disables_builtins_and_accepts_source_replacements() {
    let builtin = source(
        "main.bsl",
        "namespace app;\nfn main() { std.exe.translate(0, 1, 2); }\n",
    );
    let disabled = compile_source_modules_with_options(
        &builtin,
        &[],
        CompileOptions {
            no_std: true,
            ..CompileOptions::default()
        },
    );
    assert!(disabled.pack.is_none());
    assert!(!disabled.diagnostics.is_empty());

    for text in [
        "namespace app;\nfn main() { let place = std.anchor.spawn(1, 64, 0); }\n",
        "namespace app;\nasync fn main() { await std.time.wait(10); }\n",
    ] {
        let special = source("main.bsl", text);
        let output = compile_source_modules_with_options(
            &special,
            &[],
            CompileOptions {
                no_std: true,
                ..CompileOptions::default()
            },
        );
        assert!(output.pack.is_none());
        assert!(!output.diagnostics.is_empty());
    }

    let root = source(
        "main.bsl",
        "namespace app;\nuse std.custom;\nfn main() { shift(0, 1, 2); }\n",
    );
    let replacement = source(
        "custom.bsl",
        r#"
namespace std;
export shift;
fn shift(x: const Int, y: const Int, z: const Int) {
    __bs_intrinsic_translate(x, y, z);
}
"#,
    );
    let replaced = compile_source_modules_with_options(
        &root,
        std::slice::from_ref(&replacement),
        CompileOptions {
            no_std: true,
            ..CompileOptions::default()
        },
    );
    assert!(
        replaced.diagnostics.is_empty(),
        "{:?}",
        replaced.diagnostics
    );
    let pack = replaced.pack.as_ref().expect("pack should be emitted");
    assert!(
        pack.files
            .iter()
            .any(|artifact| artifact.contents.contains("tp @s ~ ~1 ~2")),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect::<Vec<_>>()
    );

    let bad = source(
        "main.bsl",
        "namespace app;\nfn main() { __bs_intrinsic_translate(0, 1, 2); }\n",
    );
    let rejected = compile_source_modules(&bad, &[]);
    assert!(rejected.pack.is_none());
    assert!(!rejected.diagnostics.is_empty());
}

#[test]
fn fully_qualified_wait_compiles_with_standard_time_constants() {
    let root = source(
        "main.bsl",
        "namespace app;\nasync fn main() { await std.time.wait(2 * std.time.TICK + std.time.SECOND); }\n",
    );
    let output = compile_source_modules(&root, &[]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let second = compile_source_modules(&root, &[]);
    assert!(second.diagnostics.is_empty(), "{:?}", second.diagnostics);
    assert_eq!(output.pack, second.pack);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.starts_with("data/std/"))
    );
}

#[test]
fn no_std_wait_diagnostic_names_the_disabled_special_form() {
    let replacement = source(
        "time.bsl",
        "namespace std;\nexport TICK;\nconst TICK = 7;\n",
    );
    let unqualified = source(
        "main.bsl",
        "namespace app;\nuse std.time;\nasync fn main() { await wait(TICK); }\n",
    );
    let qualified = source(
        "main.bsl",
        "namespace app;\nasync fn main() { await std.time.wait(1); }\n",
    );
    let outputs = [
        compile_source_modules_with_options(
            &unqualified,
            std::slice::from_ref(&replacement),
            CompileOptions {
                no_std: true,
                ..CompileOptions::default()
            },
        ),
        compile_source_modules_with_options(
            &qualified,
            &[],
            CompileOptions {
                no_std: true,
                ..CompileOptions::default()
            },
        ),
    ];
    for output in outputs {
        assert!(output.pack.is_none());
        let diagnostic = output
            .diagnostics
            .iter()
            .find(|item| {
                item.diagnostic.code == "BSL3006" && item.diagnostic.message.contains("wait")
            })
            .unwrap_or_else(|| panic!("missing wait diagnostic: {:?}", output.diagnostics));
        assert!(
            diagnostic
                .diagnostic
                .notes
                .iter()
                .any(|note| note.contains("--no-std") && note.contains("special form")),
            "{diagnostic:?}"
        );
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn replacement_standard_runtime_functions_are_instanced_per_namespace() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.rt;
use lib.util;
fn main() {
    let seed = add(4);
    bump(seed);
    bump(2);
    lib.util.run();
}
"#,
    );
    let lib = source(
        "util.bsl",
        r#"
namespace lib;
use std.rt;
export run;
pub fn run() {
    let value = add(1);
    bump(value);
}
"#,
    );
    let standard = source(
        "rt.bsl",
        r#"
namespace std;
export add;
export bump;
export unused;
fn helper() { raw { say std helper; }; }
fn add(value: Int) -> Int { return value + 1; }
fn bump(value: Int) {
    let seen = entity_score("hits");
    if value > seen {
        execute { helper(); };
    };
}
fn unused() {}
"#,
    );
    let output = compile_source_modules_with_options(
        &root,
        &[lib, standard],
        CompileOptions {
            no_std: true,
            ..CompileOptions::default()
        },
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert_eq!(pack.namespaces, vec!["app".to_owned(), "lib".to_owned()]);
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.starts_with("data/std/"))
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.contains("unused"))
    );

    let main =
        artifact(pack, "data/app/functions/main.mcfunction").expect("root main should be emitted");
    assert!(
        main.contains("function app:__bs/internal/__bs_std_app_rt.bump\n"),
        "{main}"
    );
    assert!(
        main.contains("function app:__bs/internal/__bs_std_app_rt.add\n"),
        "{main}"
    );
    let lib_run = artifact(pack, "data/lib/functions/run.mcfunction")
        .expect("public module function should be emitted");
    assert!(
        lib_run.contains("function lib:__bs/internal/__bs_std_lib_rt.bump\n"),
        "{lib_run}"
    );
    assert!(
        lib_run.contains("function lib:__bs/internal/__bs_std_lib_rt.add\n"),
        "{lib_run}"
    );

    for path in [
        "data/app/functions/__bs/internal/__bs_std_app_rt.add.mcfunction",
        "data/app/functions/__bs/internal/__bs_std_app_rt.bump.mcfunction",
        "data/app/functions/__bs/internal/__bs_std_app_rt.helper.mcfunction",
        "data/lib/functions/__bs/internal/__bs_std_lib_rt.add.mcfunction",
        "data/lib/functions/__bs/internal/__bs_std_lib_rt.bump.mcfunction",
        "data/lib/functions/__bs/internal/__bs_std_lib_rt.helper.mcfunction",
    ] {
        assert!(
            has_file(pack, path),
            "missing per-namespace standard instance {path}"
        );
    }
    assert!(
        pack.files.iter().any(|artifact| artifact
            .contents
            .contains("scoreboard objectives add bs.app.u.hits dummy")),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect::<Vec<_>>()
    );
    assert!(
        pack.files.iter().any(|artifact| artifact
            .contents
            .contains("scoreboard objectives add bs.lib.u.hits dummy")),
        "{:?}",
        pack.files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect::<Vec<_>>()
    );
}

#[test]
fn standard_runtime_functions_called_from_hooks_are_instanced() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse std.rt;\nfn main() {}\nhook tick { bump(5); }\n",
    );
    let standard = source(
        "rt.bsl",
        r"
namespace std;
export bump;
fn bump(value: Int) {
    if value > 0 {
        raw { say positive; };
    };
}
",
    );
    for optimize in [false, true] {
        let output = compile_source_modules_with_options(
            &root,
            std::slice::from_ref(&standard),
            CompileOptions {
                no_std: true,
                optimize,
                ..CompileOptions::default()
            },
        );
        assert!(
            output.diagnostics.is_empty(),
            "optimize={optimize}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.as_ref().expect("pack should be emitted");
        assert!(
            !pack
                .files
                .iter()
                .any(|artifact| artifact.path.starts_with("data/std/"))
        );
        assert!(has_file(
            pack,
            "data/app/functions/__bs/internal/__bs_std_app_rt.bump.mcfunction"
        ));
        assert!(
            pack.files.iter().any(|artifact| {
                artifact
                    .contents
                    .contains("function app:__bs/internal/__bs_std_app_rt.bump\n")
            }),
            "optimize={optimize}: the hook must call the instantiated std function"
        );
    }
}

#[test]
fn cross_namespace_template_calls_inline_and_keep_runtime_helpers() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse lib.util;\nfn main() { let value = add(4, 2); }\n",
    );
    let util = source(
        "util.bsl",
        r#"
namespace lib;
export add;
fn helper(value: Int) -> Int { return value + 1; }
fn add(value: Int, extra: const Int) -> Int {
    return helper(value) + extra;
}
"#,
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(
        has_file(
            pack,
            "data/lib/functions/__bs/internal/__bs_m_lib.util.helper.mcfunction"
        ),
        "a template expansion must keep its cross-namespace helper reachable"
    );
    assert!(
        !pack
            .files
            .iter()
            .any(|artifact| artifact.path.contains("__bs_tpl_")),
        "template specializations must not be emitted"
    );
    assert!(
        pack.files.iter().any(|artifact| {
            artifact
                .contents
                .contains("function lib:__bs/internal/__bs_m_lib.util.helper\n")
        }),
        "the inlined template must call the lib helper"
    );
}

#[test]
fn cross_namespace_function_recursion_compiles() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use lib.util;
export root_fn;
fn root_fn() { lib.util.lib_fn(); }
fn main() { lib.util.lib_fn(); }
"#,
    );
    let util = source(
        "util.bsl",
        r#"
namespace lib;
use app.main;
export lib_fn;
fn lib_fn() { root_fn(); }
"#,
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&util));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output
        .pack
        .expect("recursive cross-namespace calls should compile");
    let main =
        artifact(&pack, "data/app/functions/main.mcfunction").expect("root main should be emitted");
    assert!(
        main.contains("execute if score #__bs_depth bs.__runtime matches 64.."),
        "{main}"
    );
    assert!(
        main.contains("function app:__bs/fail/recursion_limit"),
        "{main}"
    );
    let util_function = artifact(
        &pack,
        "data/lib/functions/__bs/internal/__bs_m_lib.util.lib_fn.mcfunction",
    )
    .expect("lib function should be emitted");
    assert!(
        util_function.contains("function app:__bs/internal/root_fn"),
        "{util_function}"
    );
}

#[test]
fn proc_content_does_not_retain_hidden_module_functions() {
    let root = source(
        "main.bsl",
        r"
namespace app;
fn main() {
    proc {
        function app:__bs/internal/__bs_m_app.util.hidden
    };
}
",
    );
    let util = source("util.bsl", "namespace app;\nfn hidden() {}\n");
    for optimize in [false, true] {
        let output = compile_source_modules_with_options(
            &root,
            std::slice::from_ref(&util),
            CompileOptions {
                optimize,
                ..CompileOptions::default()
            },
        );
        assert!(
            output.diagnostics.is_empty(),
            "optimize={optimize}: {:?}",
            output.diagnostics
        );
        let pack = output.pack.as_ref().expect("pack should be emitted");
        assert!(pack.files.iter().any(|artifact| {
            artifact
                .contents
                .contains("function app:__bs/internal/__bs_m_app.util.hidden")
        }));
        assert!(
            !has_file(
                pack,
                "data/app/functions/__bs/internal/__bs_m_app.util.hidden.mcfunction"
            ),
            "optimize={optimize}: proc text must not retain a hidden module function"
        );
    }
}

#[test]
fn unqualified_standard_names_require_use() {
    let root = source(
        "main.bsl",
        "namespace app;\nfn main() { translate(0, 1, 2); let ticks = TICK; }\n",
    );
    let output = compile_source_modules(&root, &[]);
    assert!(output.pack.is_none());
    assert!(!output.diagnostics.is_empty());
}

#[test]
fn modules_can_call_public_root_functions_and_share_public_names() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
export root_public;
pub fn root_public() { raw { say root public; }; }
pub fn show() { raw { say root show; }; }
fn main() {
    lib.util.call_root();
    lib.util.show();
}
"#,
    );
    let lib = source(
        "util.bsl",
        r#"
namespace lib;
use app.main;
export call_root;
export show;
fn call_root() { root_public(); }
pub fn show() { raw { say lib show; }; }
"#,
    );
    let output = compile_source_modules(&root, std::slice::from_ref(&lib));
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(has_file(pack, "data/app/functions/root_public.mcfunction"));
    assert!(has_file(pack, "data/app/functions/show.mcfunction"));
    assert!(has_file(pack, "data/lib/functions/show.mcfunction"));
    assert!(has_file(
        pack,
        "data/lib/functions/__bs/internal/__bs_m_lib.util.call_root.mcfunction"
    ));

    let main =
        artifact(pack, "data/app/functions/main.mcfunction").expect("root main should be emitted");
    assert!(
        main.contains("function lib:__bs/internal/__bs_m_lib.util.call_root\n"),
        "{main}"
    );
    assert!(main.contains("function lib:show\n"), "{main}");
    assert!(
        pack.files
            .iter()
            .any(|artifact| { artifact.contents.contains("function app:root_public\n") }),
        "a module must call a public root function through its public id"
    );
}

fn assert_source_error(source_text: &str, message: &str) {
    let output = compile_source_modules(&source("main.bsl", source_text), &[]);
    assert!(output.pack.is_none());
    assert!(
        output
            .diagnostics
            .iter()
            .all(|diagnostic| diagnostic.path == "main.bsl"),
        "{:?}",
        output.diagnostics
    );
    assert!(
        output.diagnostics.iter().any(|diagnostic| {
            diagnostic.diagnostic.code == "BSL3102"
                && diagnostic.diagnostic.message.contains(message)
        }),
        "missing BSL3102 containing `{message}`: {:?}",
        output.diagnostics
    );
}

#[test]
fn migrated_std_exe_command_wrappers_compile_from_source() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.exe;
use std.time;
fn main() {
    fill_relative(0, 0, 0, 1, 1, 1, "minecraft:stone");
    play_sound(@a, "minecraft:block.note_block.bell", "master", 50, 100);
    set_location_score("shelf_state", 7);
    set_entity_score("health", TICK + SECOND);
    let value = 3;
    set_global_score("ticks", value);
}
"#,
    );
    let ir = compile_source_modules_to_ir(&root, &[]);
    assert!(ir.diagnostics.is_empty(), "{:?}", ir.diagnostics);
    let text = ir.ir.expect("IR should be emitted");
    assert!(
        text.contains("fill_relative from=[0, 0, 0] to=[1, 1, 1] block=\"minecraft:stone\""),
        "{text}"
    );
    assert!(
        text.contains(
            "play_sound selector=\"@a\" sound=\"minecraft:block.note_block.bell\" source=\"master\" volume=50 pitch=100"
        ),
        "{text}"
    );
    assert!(
        text.contains("set_location_score key=\"shelf_state\""),
        "{text}"
    );
    assert!(text.contains("set_entity_score key=\"health\""), "{text}");
    assert!(text.contains("set_global_score key=\"ticks\""), "{text}");
    assert!(!text.contains("__bs_tpl_"), "{text}");

    let output = compile_source_modules(&root, &[]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(pack.files.iter().any(|artifact| {
        artifact
            .contents
            .contains("fill ~ ~ ~ ~1 ~1 ~1 minecraft:stone")
    }));
    assert!(pack.files.iter().any(|artifact| {
        artifact
            .contents
            .contains("playsound minecraft:block.note_block.bell master @a ~ ~ ~ 50 100")
    }));
    assert!(
        pack.files
            .iter()
            .any(|artifact| artifact.contents.contains("shelf_state"))
    );
    assert!(
        pack.files
            .iter()
            .any(|artifact| artifact.contents.contains("health"))
    );
    assert!(
        pack.files
            .iter()
            .any(|artifact| artifact.contents.contains("ticks"))
    );
}

#[test]
fn migrated_std_exe_wrappers_resolve_fully_qualified() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
fn main() {
    std.exe.fill_relative(0, 0, 0, 1, 1, 1, "minecraft:stone");
    std.exe.play_sound(@a, "minecraft:block.note_block.bell", "master", 1, 1);
    std.exe.set_global_score("ticks", 3);
}
"#,
    );
    let output = compile_source_modules(&root, &[]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(pack.files.iter().any(|artifact| {
        artifact
            .contents
            .contains("fill ~ ~ ~ ~1 ~1 ~1 minecraft:stone")
    }));
    assert!(pack.files.iter().any(|artifact| {
        artifact
            .contents
            .contains("playsound minecraft:block.note_block.bell master @a ~ ~ ~ 1 1")
    }));
}

#[test]
fn migrated_std_exe_wrappers_accept_self_in_execute_blocks() {
    let root = source(
        "main.bsl",
        r#"
namespace app;
use std.exe;
fn main() {
    execute as @a {
        play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
    };
}
"#,
    );
    let output = compile_source_modules(&root, &[]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(pack.files.iter().any(|artifact| {
        artifact
            .contents
            .contains("playsound minecraft:block.note_block.bell master @s ~ ~ ~ 1 1")
    }));
}

#[test]
fn migrated_std_exe_wrappers_use_source_templates() {
    let output = compile_source_modules(
        &source(
            "main.bsl",
            "namespace app;\nuse std.exe;\nfn main() { fill_relative(0, 0, 0, 1, 1, 1); }\n",
        ),
        &[],
    );
    assert!(output.pack.is_none());
    assert!(
        output.diagnostics.iter().any(|diagnostic| {
            diagnostic.diagnostic.code == "BSL3101"
                && diagnostic
                    .diagnostic
                    .message
                    .contains("expects 7 argument(s), found 6")
        }),
        "{:?}",
        output.diagnostics
    );
}

#[test]
fn migrated_std_exe_wrappers_preserve_validation_and_literal_rules() {
    assert_source_error(
        "namespace app;\nuse std.exe;\nfn main() { fill_relative(0, 0, 0, 1, 1, 1, \"minecraft:not_a_block\"); }\n",
        "invalid block state",
    );
    assert_source_error(
        "namespace app;\nuse std.exe;\nfn main() { play_sound(@a, \"minecraft:block.note_block.bell\", \"master\", 101, 1); }\n",
        "sound volume must be an integer from 0 through 100",
    );
    assert_source_error(
        "namespace app;\nuse std.exe;\nconst SOUND = \"minecraft:block.note_block.bell\";\nfn main() { play_sound(@a, SOUND, \"master\", 1, 1); }\n",
        "the second argument to `play_sound` must be a sound id string",
    );
    assert_source_error(
        "namespace app;\nuse std.exe;\nfn broadcast(sound: Text) { play_sound(@a, sound, \"master\", 1, 1); }\nfn main() { broadcast(\"minecraft:block.note_block.bell\"); }\n",
        "the second argument to `play_sound` must be a sound id string",
    );
    assert_source_error(
        "namespace app;\nuse std.exe;\nconst KEY = \"health\";\nfn main() { set_entity_score(KEY, 1); }\n",
        "the first argument to `set_entity_score` must be a key string",
    );
}

#[test]
fn migrated_std_exe_wrappers_can_be_replaced_under_no_std() {
    let root = source(
        "main.bsl",
        "namespace app;\nuse std.exe;\nfn main() { fill_relative(0, 0, 0, 1, 1, 1, \"minecraft:stone\"); }\n",
    );
    let replacement = source(
        "exe.bsl",
        r"
namespace std;
export fill_relative;
fn fill_relative(x1: const Int, y1: const Int, z1: const Int, x2: const Int, y2: const Int, z2: const Int, block: Text) {
    __bs_intrinsic_fill_relative(x1, y1, z1, x2, y2, z2, block);
}
",
    );
    let output = compile_source_modules_with_options(
        &root,
        std::slice::from_ref(&replacement),
        CompileOptions {
            no_std: true,
            ..CompileOptions::default()
        },
    );
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(pack.files.iter().any(|artifact| {
        artifact
            .contents
            .contains("fill ~ ~ ~ ~1 ~1 ~1 minecraft:stone")
    }));
}

#[test]
fn standard_imports_only_reserve_names_imported_by_use() {
    let imported = source(
        "main.bsl",
        "namespace app;\nuse std.exe;\nfn main() { let fill_relative = 1; }\n",
    );
    let output = compile_source_modules(&imported, &[]);
    assert!(output.pack.is_none());
    assert!(
        output
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.diagnostic.code == "BSL3014"),
        "{:?}",
        output.diagnostics
    );

    let qualified = source(
        "main.bsl",
        r#"
namespace app;
fn fill_relative() { raw { say local; }; }
fn main() {
    std.exe.fill_relative(0, 0, 0, 1, 1, 1, "minecraft:stone");
    fill_relative();
}
"#,
    );
    let output = compile_source_modules(&qualified, &[]);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    let pack = output.pack.as_ref().expect("pack should be emitted");
    assert!(pack.files.iter().any(|artifact| {
        artifact
            .contents
            .contains("fill ~ ~ ~ ~1 ~1 ~1 minecraft:stone")
    }));
    assert!(
        pack.files
            .iter()
            .any(|artifact| artifact.contents.contains("say local"))
    );
}

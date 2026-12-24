//! Unified cross-backend standard-library matrix tests.

#![allow(clippy::too_many_lines)]
#![allow(clippy::literal_string_with_formatting_args)]

use bsc_analyzer::{
    CompileOptions, Pack, ProfileId, SourceFile, compile_source_modules_with_options,
};

const TARGETS: [(ProfileId, &str); 8] = [
    (ProfileId::V1_20_1, "1.20.1"),
    (ProfileId::V1_20_2, "1.20.2"),
    (ProfileId::V1_20_3, "1.20.3"),
    (ProfileId::V1_20_3, "1.20.4"),
    (ProfileId::V1_20_5, "1.20.5"),
    (ProfileId::V1_20_5, "1.20.6"),
    (ProfileId::V1_21, "1.21"),
    (ProfileId::V1_21, "1.21.1"),
];

const MATRIX_SOURCE: &str = r#"
namespace matrix;
use std.exe;
use std.position;
use std.time;
use std.math;
use std.array;
use std.query;
use std.entity;
use std.team;
use std.effect;
use std.particle;
use std.sound;
use std.world;
use std.player;
use std.item;
use std.predicate;
use std.random;

fn main() {
    translate(0, 1, 2);
    fill_relative(0, 0, 0, 1, 1, 1, "minecraft:stone");
    play_sound(@a, "minecraft:entity.player.levelup", "master", 1, 1);
    set_location_score("matrix_loc", 1);
    set_entity_score("matrix_ent", 1);
    set_global_score("matrix_glob", 1);
    let here: Vector3 = position();
    let moved = here.add(here).sub(here).scale(1);
    let dist = moved.distance_squared(here) + moved.manhattan_distance(here);
    let ticks = TICK + SECOND + MINUTE + HOUR + DAY_CYCLE;
    let elapsed = elapsed_since(game_time());
    let ready = has_elapsed(game_time(), SECOND);
    let deadline = deadline_after(SECOND);
    let reached = deadline_reached(deadline);
    let math = abs(-1) + min(1, 2) + max(1, 2) + clamp(5, 0, 10) + sign(-2) + gcd(4, 6) + pow(2, 3) + isqrt(9);
    let nums: Array<Int> = [3, 1, 2];
    let sum = array_sum(nums) + array_min(nums) + array_max(nums);
    let rev = array_reverse(nums);
    let asc = array_sorted_ascending(nums);
    let desc = array_sorted_descending(nums);
    let present = array_contains(nums, 2);
    let idx = array_index_of(nums, 1);
    let any = exists(@a);
    tag_add(@a, "matrix_tag");
    tag_remove(@a, "matrix_tag");
    teleport_to(@a, @s);
    teleport_to_position(@a, 1, 2, 3);
    kill_entity(@e);
    summon_here("minecraft:marker");
    summon_at("minecraft:marker", "~ ~1 ~");
    summon_at_position("minecraft:marker", 1, 2, 3);
    ensure("matrix_team");
    join("matrix_team", @a);
    leave(@a);
    set_collision_rule("matrix_team", "always");
    show_friendly_invisibles("matrix_team");
    hide_friendly_invisibles("matrix_team");
    give(@a, "minecraft:speed", 10, 0);
    give_hidden(@a, "minecraft:speed", INFINITE, 0);
    clear(@a, "minecraft:speed");
    clear_all(@a);
    spawn_here("minecraft:portal", 1);
    spawn_at("minecraft:portal", "~ ~1 ~", 1);
    spawn_area("minecraft:portal", "~ ~1 ~", "0.5 1 0.5", "0.2", 1);
    play_at(@a, "minecraft:entity.player.levelup", "master", "~ ~ ~", "1", "1");
    play_at_here(@a, "minecraft:entity.player.levelup", "master", "1", "1");
    stop(@a, "minecraft:entity.player.levelup");
    stop_all(@a);
    set_block(1, 2, 3, "minecraft:stone");
    fill(1, 2, 3, 4, 5, 6, "minecraft:stone");
    set_time("day");
    set_weather("clear");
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
    give_stack(@a, "minecraft:stick");
    give_stack(@a, "minecraft:stick", 2);
    give_custom(@a, "minecraft:stick", "{Probe:1b}");
    give_custom(@a, "minecraft:stick", 2, "{Probe:1b}");
    let holding = holding_item("minecraft:stick");
    let holding_wand = holding_custom("minecraft:stick", "{Probe:1b}");
    let lucky = chance("0.25");
    tellraw(@a, "Matrix: " + std.minecraft_items.ITEMS_DIAMOND + std.minecraft_effects.EFFECTS_SPEED + std.minecraft_particles.PARTICLES_PORTAL);
}
"#;

fn source(path: &str, text: &str) -> SourceFile {
    SourceFile {
        path: path.to_owned(),
        source: text.to_owned(),
    }
}

fn options(profile: ProfileId, version: &'static str, no_std: bool) -> CompileOptions {
    CompileOptions {
        profile,
        target_version: Some(version),
        no_std,
        ..CompileOptions::default()
    }
}

fn has_line(pack: &Pack, line: &str) -> bool {
    pack.files
        .iter()
        .any(|artifact| artifact.contents.lines().any(|candidate| candidate == line))
}

#[test]
fn all_standard_modules_compile_deterministically_on_every_backend() {
    let root = source("main.bsl", MATRIX_SOURCE);
    for (profile, version) in TARGETS {
        let output =
            compile_source_modules_with_options(&root, &[], options(profile, version, false));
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
        assert!(
            !pack
                .files
                .iter()
                .any(|artifact| artifact.path.starts_with("data/std/")),
            "{version}: standard modules must not emit a public std namespace"
        );
        let modern = matches!(profile, ProfileId::V1_20_5 | ProfileId::V1_21);
        let custom_item = if modern {
            "give @a minecraft:stick[minecraft:custom_data={Probe:1b}] 1"
        } else {
            "give @a minecraft:stick{Probe:1b} 1"
        };
        assert!(
            has_line(pack, custom_item),
            "{version}: missing `{custom_item}`"
        );
        let predicate_fragment = if modern {
            r#""predicates":{"minecraft:custom_data":"{Probe:1b}"}"#
        } else {
            r#""nbt":"{Probe:1b}""#
        };
        assert!(
            pack.files
                .iter()
                .any(|artifact| artifact.contents.contains(predicate_fragment)),
            "{version}: missing predicate fragment `{predicate_fragment}`"
        );
        assert!(
            pack.files.iter().any(|artifact| artifact
                .contents
                .contains(r#"{"condition":"minecraft:random_chance","chance":0.25}"#)),
            "{version}: missing random chance predicate"
        );
        for line in [
            "tag @a add matrix_tag",
            "gamemode creative @a",
            "effect give @a minecraft:speed 10 0",
            "setblock 1 2 3 minecraft:stone",
            "time set day",
            "weather clear",
            "title @a title {\"text\":\"Hello\"}",
            "summon minecraft:marker ~ ~ ~",
            "team join matrix_team @a",
        ] {
            assert!(has_line(pack, line), "{version}: missing `{line}`");
        }
        let again =
            compile_source_modules_with_options(&root, &[], options(profile, version, false));
        assert_eq!(
            again.pack.as_ref(),
            Some(pack),
            "{version}: repeated compilation must be deterministic"
        );
    }
}

#[test]
fn no_std_disables_embedded_modules_and_accepts_replacements_on_every_backend() {
    let embedded = source(
        "main.bsl",
        "namespace app;\nuse std.math;\nfn main() { let value = abs(-1); }\n",
    );
    let replacement_root = source(
        "main.bsl",
        "namespace app;\nuse std.custom;\nfn main() { shift(0, 1, 2); }\n",
    );
    let replacement = source(
        "custom.bsl",
        r"
namespace std;
export shift;
fn shift(x: const Int, y: const Int, z: const Int) {
    __bs_intrinsic_translate(x, y, z);
}
",
    );
    for (profile, version) in TARGETS {
        let disabled =
            compile_source_modules_with_options(&embedded, &[], options(profile, version, true));
        assert!(
            disabled.pack.is_none(),
            "{version}: --no-std must reject embedded std.math"
        );
        assert!(
            !disabled.diagnostics.is_empty(),
            "{version}: --no-std must report the disabled embedded module"
        );
        let replaced = compile_source_modules_with_options(
            &replacement_root,
            std::slice::from_ref(&replacement),
            options(profile, version, true),
        );
        assert!(
            replaced.diagnostics.is_empty(),
            "{version}: {:?}",
            replaced.diagnostics
        );
        let pack = replaced.pack.as_ref().expect("pack should be emitted");
        assert!(
            has_line(pack, "tp @s ~ ~1 ~2"),
            "{version}: replacement command missing"
        );
        assert!(
            !pack
                .files
                .iter()
                .any(|artifact| artifact.path.starts_with("data/std/")),
            "{version}: replacement modules must not emit a public std namespace"
        );
    }
}

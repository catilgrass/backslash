namespace probe;

use std.exe;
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

// Runtime probe for the standard library command wrappers and version-aware
// modules. Scores are stored in the bsc.probe objective and checked by
// tests/probes/run_probe.py.

fn main() {
    raw {
        scoreboard objectives add bsc.probe dummy;
        scoreboard players set #stdlib_marker_count bsc.probe 0;
        scoreboard players set #stdlib_tags bsc.probe 0;
        scoreboard players set #stdlib_untagged bsc.probe 0;
        scoreboard players set #stdlib_tp_count bsc.probe 0;
        scoreboard players set #stdlib_team_join bsc.probe 0;
        scoreboard players set #stdlib_team_leave bsc.probe 0;
        scoreboard players set #stdlib_effect bsc.probe 0;
        scoreboard players set #stdlib_setblock bsc.probe 0;
        scoreboard players set #stdlib_fill bsc.probe 0;
        scoreboard players set #stdlib_world bsc.probe 0;
        scoreboard players set #stdlib_particle bsc.probe 0;
        scoreboard players set #stdlib_sound bsc.probe 0;
        scoreboard players set #stdlib_player bsc.probe 0;
        scoreboard players set #stdlib_item bsc.probe 0;
        scoreboard players set #stdlib_predicate bsc.probe 0;
        scoreboard players set #stdlib_random bsc.probe 0;
        scoreboard players set #stdlib_cleanup bsc.probe 0;
        scoreboard players set #stdlib_done bsc.probe 0;
    };

    execute positioned 0 100 0 {
        summon_here("minecraft:marker");
        summon_at("minecraft:marker", "0 100 0");
        summon_at_position("minecraft:marker", 0, 100, 0);
    };
    set_global_score(
        "stdlib_marker_count",
        entity_count(select(@e, p => p.type == "minecraft:marker"))
    );
    raw {
        execute store result score #stdlib_marker_count bsc.probe run scoreboard players get #__bs_global bs.probe.g.stdlib_marker_count;
    };

    tag_add(select(@e, p => p.type == "minecraft:marker"), "stdlib_tag");
    raw {
        execute if entity @e[type=minecraft:marker,tag=stdlib_tag] run scoreboard players set #stdlib_tags bsc.probe 1;
    };
    tag_remove(select(@e, p => p.type == "minecraft:marker"), "stdlib_tag");
    raw {
        execute unless entity @e[type=minecraft:marker,tag=stdlib_tag] run scoreboard players set #stdlib_untagged bsc.probe 1;
    };

    teleport_to_position(select(@e, p => p.type == "minecraft:marker"), 0, 103, 0);
    execute positioned 0 103 0 {
        set_global_score(
            "stdlib_tp_count",
            entity_count(select(@e, p => p.type == "minecraft:marker" && p.distance <= 1))
        );
    };
    raw {
        execute store result score #stdlib_tp_count bsc.probe run scoreboard players get #__bs_global bs.probe.g.stdlib_tp_count;
    };

    ensure("stdlib_team");
    join("stdlib_team", select(@e, p => p.type == "minecraft:marker"));
    raw {
        execute if entity @e[type=minecraft:marker,team=stdlib_team] run scoreboard players set #stdlib_team_join bsc.probe 1;
    };
    set_collision_rule("stdlib_team", "always");
    show_friendly_invisibles("stdlib_team");
    hide_friendly_invisibles("stdlib_team");
    leave(select(@e, p => p.type == "minecraft:marker"));
    raw {
        execute unless entity @e[type=minecraft:marker,team=stdlib_team] run scoreboard players set #stdlib_team_leave bsc.probe 1;
    };

    raw {
        summon minecraft:pig 0 100 0 {NoAI:1b,NoGravity:1b};
    };
    give(select(@e, p => p.type == "minecraft:pig"), "minecraft:speed", 10, 0);
    give_hidden(
        select(@e, p => p.type == "minecraft:pig"),
        "minecraft:night_vision",
        10,
        0
    );
    clear(select(@e, p => p.type == "minecraft:pig"), "minecraft:speed");
    clear_all(select(@e, p => p.type == "minecraft:pig"));
    raw {
        execute if entity @e[type=minecraft:pig] run scoreboard players set #stdlib_effect bsc.probe 1;
    };

    set_block(0, 99, 0, "minecraft:stone");
    execute positioned 0 99 0 {
        set_global_score("stdlib_setblock", block_matches("minecraft:stone"));
    };
    raw {
        execute store result score #stdlib_setblock bsc.probe run scoreboard players get #__bs_global bs.probe.g.stdlib_setblock;
    };
    fill(0, 98, 0, 1, 98, 0, "minecraft:stone");
    execute positioned 1 98 0 {
        set_global_score("stdlib_fill", block_matches("minecraft:stone"));
    };
    raw {
        execute store result score #stdlib_fill bsc.probe run scoreboard players get #__bs_global bs.probe.g.stdlib_fill;
    };
    set_time("day");
    set_weather("clear");
    raw {
        scoreboard players set #stdlib_world bsc.probe 1;
    };

    execute positioned 0 100 0 {
        spawn_here("minecraft:portal", 1);
        spawn_at("minecraft:portal", "0 100 0", 1);
        spawn_area("minecraft:portal", "0 100 0", "0.5 1 0.5", "0.2", 1);
    };
    raw {
        scoreboard players set #stdlib_particle bsc.probe 1;
    };

    play_at(@a, "minecraft:entity.player.levelup", "master", "0 100 0", "1", "1");
    play_at_here(@a, "minecraft:entity.player.levelup", "master", "1", "1");
    stop(@a, "minecraft:entity.player.levelup");
    stop_all(@a);
    raw {
        scoreboard players set #stdlib_sound bsc.probe 1;
    };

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
    raw {
        scoreboard players set #stdlib_player bsc.probe 1;
    };

    give_custom(@a, "minecraft:stick", "{Probe:1b}");
    give_custom(@a, "minecraft:stick", 2, "{Probe:1b}");
    give_stack(@a, "minecraft:stick");
    give_stack(@a, "minecraft:stick", 2);
    raw {
        scoreboard players set #stdlib_item bsc.probe 1;
    };

    execute as select(@e, p => p.type == "minecraft:pig") {
        if holding_item("minecraft:stick") {
            set_global_score("stdlib_predicate_hit", 1);
        };
        if holding_custom("minecraft:stick", "{Probe:1b}") {
            set_global_score("stdlib_predicate_custom_hit", 1);
        };
    };
    raw {
        scoreboard players set #stdlib_predicate bsc.probe 1;
    };

    if chance("0.25") {
        set_global_score("stdlib_random_hit", 1);
    };
    raw {
        scoreboard players set #stdlib_random bsc.probe 1;
    };

    kill_entity(select(@e, p => p.type == "minecraft:marker"));
    kill_entity(select(@e, p => p.type == "minecraft:pig"));
    raw {
        execute unless entity @e[type=minecraft:marker] unless entity @e[type=minecraft:pig] run scoreboard players set #stdlib_cleanup bsc.probe 1;
        scoreboard players set #stdlib_done bsc.probe 1;
    };
}

// ---
// name: Target Practice Scoreboard
// description: Track each shooter's target block hits and best accuracy from the target_hit advancement trigger.
// category: player
// labels: ["scores", "tellraw", "sounds", "advancement"]
// ---

namespace targetpractice;

use std.exe;

// Vanilla target blocks report the hit accuracy as a signal strength from 1
// to 15 through the target_hit advancement trigger. Each shooter gets their
// own persistent hit count and best accuracy, stored as player scoreboard
// values so they survive logout and pack reload.
hook player.target_hit(player, power) {
    let hits = entity_score("target_hits") + 1;
    set_entity_score("target_hits", hits);
    let best = entity_score("target_best");
    if power > best {
        set_entity_score("target_best", power);
        tellraw(player, "Target hit: " + power + "/15 | NEW BEST | hits: " + hits);
    } else {
        tellraw(player, "Target hit: " + power + "/15 | best: " + best + "/15 | hits: " + hits);
    };
    // A centered hit gets the celebration bell every time, even when it does
    // not improve the shooter's best accuracy.
    if power == 15 {
        play_sound(player, "minecraft:block.note_block.bell", "master", 1, 1);
    };
}

fn main() {}

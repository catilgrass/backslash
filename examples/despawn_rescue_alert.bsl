// ---
// name: Despawn Rescue Alert
// description: Warn nearby players once when an item entity enters the 5400..5999 age window before despawning at 6000.
// category: ticks
// labels: ["selectors", "nbt", "execute", "scores"]
// ---

namespace despawnrescue;

use std.exe;

// Vanilla item entities are removed at Age 6000. Warn nearby non-spectator
// players once when an item first enters the hidden 5400..5999 warning window.
hook tick(period = 1) {
    execute as select(@e, p => p.type == "minecraft:item") at @s {
        let age = entity_nbt_int("Age");
        if age >= 5400 {
            if age < 6000 {
                if entity_score("despawn_alerted") == 0 {
                    // Mark the entity before broadcasting so later ticks and
                    // later arrivals never repeat this one-time warning.
                    set_entity_score("despawn_alerted", 1);
                    let count = entity_nbt_int("Item.Count");
                    let x = entity_nbt_int("Pos[0]");
                    let y = entity_nbt_int("Pos[1]");
                    let z = entity_nbt_int("Pos[2]");
                    tellraw(
                        select(@a, p => p.distance <= 32 && p.gamemode != "spectator"),
                        "Despawn warning: " + count + "x " + entity_nbt_text("Item.id") + " at " + x + ", " + y + ", " + z
                    );
                    play_sound(
                        select(@a, p => p.distance <= 32 && p.gamemode != "spectator"),
                        "minecraft:block.note_block.bell",
                        "master",
                        1,
                        1
                    );
                };
            };
        };
    };
}

fn main() {}

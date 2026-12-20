// ---
// name: Zombie Villager Cure Alert
// description: Alert nearby players when a zombie villager enters the final ten seconds of its cure conversion.
// category: ticks
// labels: ["selectors", "nbt", "execute", "scores"]
// ---

namespace zombiecurealert;

use std.exe;

const SCAN_PERIOD = 5;

// Vanilla ConversionTime is the remaining conversion countdown. A positive
// value at or below 200 is the last ten seconds of an active cure. Entries
// outside that window reset the per-entity reminder flag for a future cure.
fn scan_zombie_villagers() {
    execute as select(@e, p => p.type == "minecraft:zombie_villager") at @s {
        let conversion_time = entity_nbt_int("ConversionTime");
        if conversion_time > 0 {
            if conversion_time <= 200 {
                if entity_score("cure_alerted") == 0 {
                    if entity_count(select(@a, p => p.distance <= 32 && p.gamemode != "spectator")) > 0 {
                        set_entity_score("cure_alerted", 1);
                        let x = entity_nbt_int("Pos[0]");
                        let y = entity_nbt_int("Pos[1]");
                        let z = entity_nbt_int("Pos[2]");
                        tellraw(
                            select(@a, p => p.distance <= 32 && p.gamemode != "spectator"),
                            "Zombie villager at " + x + ", " + y + ", " + z + " is almost cured!"
                        );
                        play_sound(
                            select(@a, p => p.distance <= 32 && p.gamemode != "spectator"),
                            "minecraft:block.note_block.bell",
                            "master",
                            5,
                            1
                        );
                    };
                };
            } else {
                set_entity_score("cure_alerted", 0);
            };
        } else {
            set_entity_score("cure_alerted", 0);
        };
    };
}

// Five-tick checks are frequent enough to stay inside the ten-tick response
// limit without scanning all loaded entities every game tick.
hook tick(period = SCAN_PERIOD) {
    execute in "minecraft:overworld" { scan_zombie_villagers(); };
    execute in "minecraft:the_nether" { scan_zombie_villagers(); };
    execute in "minecraft:the_end" { scan_zombie_villagers(); };
}

fn main() {}

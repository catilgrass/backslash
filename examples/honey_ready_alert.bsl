// ---
// name: Honey Ready Alert
// description: Alert nearby players once when a bee nest or beehive reaches honey_level 5 and re-arm after it drops.
// category: ticks
// labels: ["selectors", "execute", "scores", "tellraw"]
// ---

namespace honeyreadyalert;

use std.exe;

const SCAN_PERIOD = 5;

// A bee nest or beehive whose honey_level reaches 5 is ready to harvest.
// Alert nearby non-spectator players once per full cycle; a lower level re-arms
// the same coordinate for the next cycle.
fn handle_honey_block(matched: Int) {
    if entity_count(select(@a, p => p.distance <= 6 && p.gamemode != "spectator")) > 0 {
        if matched == 1 {
            if location_score("honey_alerted") == 0 {
                set_location_score("honey_alerted", 1);
                let x = position_int("x");
                let y = position_int("y");
                let z = position_int("z");
                tellraw(
                    select(@a, p => p.distance <= 6 && p.gamemode != "spectator"),
                    "Honey is ready at " + x + ", " + y + ", " + z
                );
                play_sound(
                    select(@a, p => p.distance <= 6 && p.gamemode != "spectator"),
                    "minecraft:block.note_block.bell",
                    "master",
                    5,
                    1
                );
            };
        } else {
            set_location_score("honey_alerted", 0);
        };
    };
}

fn scan_beehives() {
    execute as select(@a, p => p.gamemode != "spectator") at @s {
        execute at each_block("minecraft:beehive", 6) {
            let matched = block_matches("minecraft:beehive[honey_level=5]");
            handle_honey_block(matched);
        };
    };
}

fn scan_bee_nests() {
    execute as select(@a, p => p.gamemode != "spectator") at @s {
        execute at each_block("minecraft:bee_nest", 6) {
            let matched = block_matches("minecraft:bee_nest[honey_level=5]");
            handle_honey_block(matched);
        };
    };
}

fn scan_honey() {
    scan_beehives();
    scan_bee_nests();
}

// A five-tick local scan keeps the response within ten ticks without touching
// the whole loaded world every game tick.
hook tick(period = SCAN_PERIOD) {
    execute in "minecraft:overworld" { scan_honey(); };
    execute in "minecraft:the_nether" { scan_honey(); };
    execute in "minecraft:the_end" { scan_honey(); };
}

fn main() {}

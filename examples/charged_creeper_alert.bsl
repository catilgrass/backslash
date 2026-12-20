// ---
// name: Charged Creeper Alert
// description: Detect lightning-charged creepers by type and NBT, then alert nearby players.
// category: ticks
// labels: ["selectors", "nbt", "execute", "predicates"]
// ---

namespace chargedcreeperalert;

use std.exe;

const ALERT_RADIUS = 64;
const SCAN_PERIOD = 10;

// Vanilla marks a creeper charged by lightning with powered:1b. Ordinary
// creepers, lightning-struck mobs of other types, and lightning weather do not
// satisfy the creeper type plus NBT predicate.
fn scan_charged_creepers() {
    execute as select(@e, p => p.type == "minecraft:creeper" && p.nbt == "{powered:1b}") at @s {
        if entity_score("creeper_alerted") == 0 {
            if entity_count(select(@a, p => p.distance <= ALERT_RADIUS && p.gamemode != "spectator")) > 0 {
                set_entity_score("creeper_alerted", 1);
                let x = entity_nbt_int("Pos[0]");
                let y = entity_nbt_int("Pos[1]");
                let z = entity_nbt_int("Pos[2]");
                tellraw(
                    select(@a, p => p.distance <= ALERT_RADIUS && p.gamemode != "spectator"),
                    "Charged creeper spotted at " + x + ", " + y + ", " + z
                );
                play_sound(
                    select(@a, p => p.distance <= ALERT_RADIUS && p.gamemode != "spectator"),
                    "minecraft:event.raid.horn",
                    "master",
                    5,
                    1
                );
            };
        };
    };
}

// A ten-tick check stays inside the twenty-tick alert limit. The selector
// scans already-loaded creepers in every dimension, and execute at @s makes
// distance checks and the horn position relative to each creeper.
hook tick(period = SCAN_PERIOD) {
    scan_charged_creepers();
}

fn main() {}

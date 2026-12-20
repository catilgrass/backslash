// ---
// name: Pillager Patrol Captain Alert
// description: Identify pillager patrol captains by the PatrolLeader NBT flag and alert nearby players once.
// category: ticks
// labels: ["selectors", "nbt", "execute", "scores"]
// ---

namespace pillagerpatrolalert;

use std.exe;

const ALERT_RADIUS = 64;
const SCAN_PERIOD = 10;

// Vanilla marks every patrol captain with PatrolLeader:1b. Ordinary pillagers,
// patrol followers, and other illagers do not carry that identity. Checking the
// leader flag avoids relying on visual equipment that commands or other game
// mechanics can change.
fn scan_captains() {
    execute as select(@e, p => p.type == "minecraft:pillager" && p.nbt == "{PatrolLeader:1b}") at @s {
        if entity_score("patrol_alerted") == 0 {
            if entity_count(select(@a, p => p.distance <= ALERT_RADIUS && p.gamemode != "spectator")) > 0 {
                set_entity_score("patrol_alerted", 1);
                let x = entity_nbt_int("Pos[0]");
                let y = entity_nbt_int("Pos[1]");
                let z = entity_nbt_int("Pos[2]");
                tellraw(
                    select(@a, p => p.distance <= ALERT_RADIUS && p.gamemode != "spectator"),
                    "Pillager patrol captain spotted at " + x + ", " + y + ", " + z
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

// Ten-tick checks stay well inside the twenty-tick alert limit. The selector
// scans loaded pillagers in every dimension, and execute at @s switches
// the command context to each leader's dimension before players are filtered by
// distance and the horn is played at the leader's position.
hook tick(period = SCAN_PERIOD) {
    scan_captains();
}

fn main() {}

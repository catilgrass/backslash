// ---
// name: Death Location Receipt
// description: Message a player their latest death location once after respawning, using LastDeathLocation NBT.
// category: ticks
// labels: ["selectors", "nbt", "execute", "scores"]
// ---

namespace deathreceipt;

use std.exe;

// Health is exactly zero while a player is dead. Vanilla LastDeathLocation NBT
// stores the block position and dimension of the latest death and keeps both
// after respawn. A receipt is armed only for a player observed alive before the
// death, so a player already dead when the example loads does not receive a
// stale receipt. The pending flag is cleared after the private message.
hook tick(period = 1) {
    state armed_reset = 0;
    if armed_reset == 0 {
        // Clear last run's armed markers for online players. Pending
        // receipts are kept across loads and are still delivered after a
        // later respawn.
        execute as select(@a, p => p.gamemode != "spectator") {
            set_entity_score("death_seen_alive", 0);
        };
        armed_reset = 1;
    };
    execute as select(@a, p => p.gamemode != "spectator") at @s {
        if entity_count(select(@s, p => p.nbt == "{Health:0.0f}")) > 0 {
            if entity_score("death_pending") == 0 {
                if entity_score("death_seen_alive") == 1 {
                    set_entity_score("death_pending", 1);
                };
            };
        } else {
            set_entity_score("death_seen_alive", 1);
            if entity_score("death_pending") == 1 {
                let x = entity_nbt_int("LastDeathLocation.pos[0]");
                let y = entity_nbt_int("LastDeathLocation.pos[1]");
                let z = entity_nbt_int("LastDeathLocation.pos[2]");
                set_entity_score("death_pending", 0);
                tellraw(
                    self,
                    "You died at " + x + ", " + y + ", " + z + " in " + entity_nbt_text("LastDeathLocation.dimension")
                );
            };
        };
    };
}

fn main() {}

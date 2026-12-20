// ---
// name: Brewing HUD
// description: Show the nearest brewing stand's BrewTime and Fuel on the action bar and announce completed batches with a sound.
// category: ticks
// labels: ["actionbar", "nbt", "scores", "sounds"]
// ---

namespace brewhud;

use std.exe;

// Reference example: brewing-stand HUD built from general primitives.
// Each player watches the nearest brewing stand within 8 blocks.
// The action bar shows the vanilla BrewTime and Fuel values, and a
// completed batch posts a 20-tick completion notice plus a sound.
hook tick(period = 1) {
    execute as @a at @s {
        // A player-scoped score keeps a short completion notice alive.
        if entity_score("brew_notice") > 0 {
            actionbar(self, "Brew complete!");
        } else {
            // Clear an old HUD when no brewing stand is in range.
            actionbar(self, "");
        };
        // Search the current execution position for the nearest brewing stand.
        execute at nearest_block("minecraft:brewing_stand", 8) {
            // Read general block NBT, position-scoped state, and the world clock.
            let now = game_time();
            let brew = block_nbt_int("BrewTime");
            let fuel = block_nbt_int("Fuel");
            let last_seen = location_score("bs_seen");
            let last_brew = location_score("bs_brew");
            // A positive BrewTime that falls to zero on the next observed tick
            // is a completed batch. The per-stand timestamp prevents stale
            // completion notices when nobody was watching in between.
            if last_seen == now - 1 {
                if last_brew > 0 {
                    if brew == 0 {
                        execute as select(@a, p => p.distance <= 8) {
                            set_entity_score("brew_notice", 21);
                            actionbar(self, "Brew complete!");
                        };
                        play_sound(select(@a, p => p.distance <= 8), "minecraft:block.brewing_stand.brew", "block", 1, 1);
                    };
                };
            };
            set_location_score("bs_seen", now);
            set_location_score("bs_brew", brew);
            // Do not overwrite completion text while a notice is active.
            if entity_score("brew_notice") == 0 {
                if brew > 0 {
                    actionbar(self, "Brew: " + brew + "t | Fuel: " + fuel);
                } else {
                    actionbar(self, "Brew: idle | Fuel: " + fuel);
                };
            };
        };
        // Count down the notice after all updates for this player.
        if entity_score("brew_notice") > 0 {
            set_entity_score("brew_notice", entity_score("brew_notice") - 1);
        };
    };
}

fn main() {}

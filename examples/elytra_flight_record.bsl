// ---
// name: Elytra Flight Record
// description: Track each player's elytra gliding state and flight ticks from the FallFlying NBT flag.
// category: ticks
// labels: ["selectors", "nbt", "execute", "scores"]
// ---

namespace elytrarecord;

use std.exe;

// FallFlying is the player's vanilla elytra gliding state. Walking, jumping,
// falling without an elytra, creative flight, swimming, riding, and players
// who never deploy an elytra do not have this NBT flag set. Players in
// spectator mode are handled separately and never produce a result.
hook tick(period = 1) {
    state initialized = 0;
    if initialized == 0 {
        // A reload starts from a new observation boundary: discard an
        // unfinished segment for online players, but keep every personal best.
        execute as @a {
            set_entity_score("gliding", 0);
            set_entity_score("flight_ticks", 0);
        };
        initialized = 1;
    };

    // Spectators are outside the path. Clear any segment they had before
    // changing mode so it cannot leak into a later survival session.
    execute as select(@a, p => p.gamemode == "spectator") {
        set_entity_score("gliding", 0);
        set_entity_score("flight_ticks", 0);
    };

    execute as select(@a, p => p.gamemode != "spectator") at @s {
        if entity_nbt_int("FallFlying") > 0 {
            if entity_score("gliding") == 0 {
                set_entity_score("gliding", 1);
                set_entity_score("flight_ticks", 1);
            } else {
                set_entity_score("flight_ticks", entity_score("flight_ticks") + 1);
            };
        } else {
            if entity_score("gliding") == 1 {
                let duration = entity_score("flight_ticks");
                if duration >= 1 {
                    let best = entity_score("flight_best");
                    if duration > best {
                        set_entity_score("flight_best", duration);
                        tellraw(self, "Elytra flight: " + duration + " ticks | NEW BEST");
                    } else {
                        tellraw(self, "Elytra flight: " + duration + " ticks | best: " + best + " ticks");
                    };
                    play_sound(self, "minecraft:entity.player.levelup", "master", 1, 1);
                };
                set_entity_score("gliding", 0);
                set_entity_score("flight_ticks", 0);
            };
        };
    };
}

fn main() {}

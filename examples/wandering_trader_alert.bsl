// ---
// name: Wandering Trader Alert
// description: Scan every vanilla dimension for loaded wandering traders and announce each once to nearby players.
// category: ticks
// labels: ["selectors", "nbt", "execute", "scores"]
// ---

namespace wanderingtraderalert;

use std.exe;

// Scan every vanilla dimension for loaded wandering traders. A trader is
// announced only once, and only when at least one non-spectator player is
// within 64 blocks of it.
fn scan_traders() {
    execute as select(@e, p => p.type == "minecraft:wandering_trader") at @s {
        if entity_score("trader_alerted") == 0 {
            if entity_count(select(@a, p => p.distance <= 64 && p.gamemode != "spectator")) > 0 {
                set_entity_score("trader_alerted", 1);
                let llamas = entity_count(select(@e, p => p.type == "minecraft:trader_llama" && p.distance <= 16));
                let x = entity_nbt_int("Pos[0]");
                let y = entity_nbt_int("Pos[1]");
                let z = entity_nbt_int("Pos[2]");
                tellraw(
                    select(@a, p => p.distance <= 64 && p.gamemode != "spectator"),
                    "Wandering trader spotted at " + x + ", " + y + ", " + z + " (trader llamas: " + llamas + ")"
                );
                play_sound(
                    select(@a, p => p.distance <= 64 && p.gamemode != "spectator"),
                    "minecraft:block.note_block.bell",
                    "master",
                    5,
                    1
                );
            };
        };
    };
}

// Ten ticks between checks keeps notification latency well under one second
// without scanning the loaded world every game tick.
hook tick(period = 10) {
    execute in "minecraft:overworld" { scan_traders(); };
    execute in "minecraft:the_nether" { scan_traders(); };
    execute in "minecraft:the_end" { scan_traders(); };
}

fn main() {}

// ---
// name: Phantom Insomnia Warning
// description: Use a rearming statistic hook to warn players once when they have not slept for three in-game days.
// category: stats
// labels: ["selectors", "execute", "tellraw", "sounds"]
// ---

namespace insomniawarning;

use std.exe;

// The vanilla custom statistic minecraft.time_since_rest counts ticks since
// the last sleep or rest; three full days is 72000 ticks. The rearming stat
// hook alerts once while the statistic stays at or above the threshold and
// re-arms after it is observed below the threshold. The pack-load state keeps
// players who are already at the threshold silent until a new crossing.
hook stat("minecraft:time_since_rest", reaches = 72000, rearm = true, player) {
    if entity_count(select(@s, p => p.gamemode != "spectator")) > 0 {
        // The stat watcher runs at the tick dispatcher's position. Moving to
        // the player before playing the bell keeps the sound at the recipient.
        execute at self {
            tellraw(self, "Insomnia warning: You have not slept for 3 days. Phantoms can now spawn at night.");
            play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
        };
    };
}

fn main() {}

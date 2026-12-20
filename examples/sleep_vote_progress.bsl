// ---
// name: Sleep Vote Progress
// description: Show live sleep-vote progress on the action bar from the non-spectator players in the Overworld.
// category: ticks
// labels: ["selectors", "nbt", "execute", "predicates"]
// ---

namespace sleepvoteprogress;

use std.exe;

const SELECTOR_RANGE = 2147483647;

// Participants are the non-spectator players in the Overworld. Player
// selectors are not limited by the execution dimension, but a distance
// predicate is evaluated only inside the source dimension; the maximum score
// bound keeps every player in the current dimension and excludes other
// dimensions. A sleeping player has a positive SleepTimer in player NBT; it
// is copied into a per-player sleeping state before a selector counts the
// states. The required count is the ceiling of participants times the
// percentage rule divided by 100. When nobody is sleeping, no action bar is
// sent, so the client fades out the previous one.
hook tick(period = 5) {
    execute in "minecraft:overworld" {
        execute as select(@a, p => p.distance <= SELECTOR_RANGE && p.gamemode != "spectator") at @s {
            if entity_nbt_int("SleepTimer") > 0 {
                set_entity_score("sleeping", 1);
            } else {
                set_entity_score("sleeping", 0);
            };
        };
        let participants = entity_count(select(@a, p => p.distance <= SELECTOR_RANGE && p.gamemode != "spectator"));
        let sleepers = entity_count(select(@a, p => p.distance <= SELECTOR_RANGE && p.gamemode != "spectator" && p.entity_score.sleeping == 1));
        if participants > 0 {
            if sleepers > 0 {
                let rule = gamerule_int("playersSleepingPercentage");
                let need = (participants * rule + 99) / 100;
                actionbar(select(@a, p => p.distance <= SELECTOR_RANGE && p.gamemode != "spectator"), "Sleep vote: " + sleepers + "/" + participants + " sleeping | need " + need);
            };
        };
    };
}

fn main() {}

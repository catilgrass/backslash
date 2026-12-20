// ---
// name: Bell Restock Report
// description: Report a bell ring from a player's block use when the nearest bell is unpowered, keeping redstone rings out.
// category: blocks
// labels: ["selectors", "execute", "tellraw"]
// ---

namespace bellrestock;

use std.exe;

const BELL_SEARCH = 5;
const VILLAGER_RADIUS = 32;

// A bell rung by redstone or a projectile does not award the player block-use
// event. A player can also press a button near a bell, so require the nearest
// bell to be unpowered here; this keeps redstone-driven rings out of the
// report. No villager state is modified.
hook block.interact(player, _) {
    if entity_count(select(@s, p => p.gamemode != "spectator")) > 0 {
        execute at nearest_block("minecraft:bell", BELL_SEARCH) {
            if block_matches("minecraft:bell[powered=false]") > 0 {
                let adults = entity_count(select(@e, p => p.type == "minecraft:villager" && p.distance <= VILLAGER_RADIUS && p.nbt == "{Age:0}"));
                let no_job = entity_count(select(@e, p => p.type == "minecraft:villager" && p.distance <= VILLAGER_RADIUS && p.nbt == "{Age:0,VillagerData:{profession:\"minecraft:none\"}}"));
                let nitwits = entity_count(select(@e, p => p.type == "minecraft:villager" && p.distance <= VILLAGER_RADIUS && p.nbt == "{Age:0,VillagerData:{profession:\"minecraft:nitwit\"}}"));
                let ready_all = entity_count(select(@e, p => p.type == "minecraft:villager" && p.distance <= VILLAGER_RADIUS && p.nbt == "{Age:0,RestocksToday:0}")) + entity_count(select(@e, p => p.type == "minecraft:villager" && p.distance <= VILLAGER_RADIUS && p.nbt == "{Age:0,RestocksToday:1}"));
                let ready_no_job = entity_count(select(@e, p => p.type == "minecraft:villager" && p.distance <= VILLAGER_RADIUS && p.nbt == "{Age:0,VillagerData:{profession:\"minecraft:none\"},RestocksToday:0}")) + entity_count(select(@e, p => p.type == "minecraft:villager" && p.distance <= VILLAGER_RADIUS && p.nbt == "{Age:0,VillagerData:{profession:\"minecraft:none\"},RestocksToday:1}"));
                let ready_nitwits = entity_count(select(@e, p => p.type == "minecraft:villager" && p.distance <= VILLAGER_RADIUS && p.nbt == "{Age:0,VillagerData:{profession:\"minecraft:nitwit\"},RestocksToday:0}")) + entity_count(select(@e, p => p.type == "minecraft:villager" && p.distance <= VILLAGER_RADIUS && p.nbt == "{Age:0,VillagerData:{profession:\"minecraft:nitwit\"},RestocksToday:1}"));
                let eligible = adults - no_job - nitwits;
                let ready = ready_all - ready_no_job - ready_nitwits;
                let done = eligible - ready;
                tellraw(self, "Restock report: " + ready + " ready, " + done + " done");
            };
        };
    };
}

fn main() {}

// ---
// name: Beacon Pyramid Check
// description: Scan valid beacon base blocks near a beacon and decide which pyramid layer each block contributes to.
// category: blocks
// labels: ["selectors", "execute", "scores", "tellraw"]
// ---

namespace beaconcheck;

use std.exe;

const BEACON_SEARCH = 5;
const BASE_SCAN_RADIUS = 7;

// The vanilla beacon base tag contains exactly iron, gold, diamond, emerald,
// and netherite blocks. The tag scan visits valid base blocks near the beacon,
// and the layer checks below decide which layer each block contributes to.
fn count_base_block() {
    let x = position_int("x");
    let y = position_int("y");
    let z = position_int("z");
    let beacon_x = entity_score("beacon_x");
    let beacon_y = entity_score("beacon_y");
    let beacon_z = entity_score("beacon_z");
    let dx = x - beacon_x;
    let dy = y - beacon_y;
    let dz = z - beacon_z;

    if dy == -1 {
        if dx >= -1 {
            if dx <= 1 {
                if dz >= -1 {
                    if dz <= 1 {
                        set_entity_score("l1_valid", entity_score("l1_valid") + 1);
                    };
                };
            };
        };
    };
    if dy == -2 {
        if dx >= -2 {
            if dx <= 2 {
                if dz >= -2 {
                    if dz <= 2 {
                        set_entity_score("l2_valid", entity_score("l2_valid") + 1);
                    };
                };
            };
        };
    };
    if dy == -3 {
        if dx >= -3 {
            if dx <= 3 {
                if dz >= -3 {
                    if dz <= 3 {
                        set_entity_score("l3_valid", entity_score("l3_valid") + 1);
                    };
                };
            };
        };
    };
    if dy == -4 {
        if dx >= -4 {
            if dx <= 4 {
                if dz >= -4 {
                    if dz <= 4 {
                        set_entity_score("l4_valid", entity_score("l4_valid") + 1);
                    };
                };
            };
        };
    };
}

// Only direct use of a beacon fires this hook. The runtime support identifies
// the nearest beacon block for positioning, then counts current base blocks
// without changing the pyramid.
hook block.interact("minecraft:beacon", player, _) {
    if entity_count(select(@s, p => p.gamemode != "spectator")) > 0 {
        execute at nearest_block("minecraft:beacon", BEACON_SEARCH) {
            set_entity_score("beacon_x", position_int("x"));
            set_entity_score("beacon_y", position_int("y"));
            set_entity_score("beacon_z", position_int("z"));
            set_entity_score("l1_valid", 0);
            set_entity_score("l2_valid", 0);
            set_entity_score("l3_valid", 0);
            set_entity_score("l4_valid", 0);

            execute at each_block("#minecraft:beacon_base_blocks", BASE_SCAN_RADIUS) {
                count_base_block();
            };

            let l1_missing = 9 - entity_score("l1_valid");
            let l2_missing = 25 - entity_score("l2_valid");
            let l3_missing = 49 - entity_score("l3_valid");
            let l4_missing = 81 - entity_score("l4_valid");

            let tier = 0;
            if l1_missing == 0 {
                tier = 1;
                if l2_missing == 0 {
                    tier = 2;
                    if l3_missing == 0 {
                        tier = 3;
                        if l4_missing == 0 {
                            tier = 4;
                        };
                    };
                };
            };

            tellraw(self, "Beacon check: tier " + tier + " | L1 " + l1_missing + " missing" + " | L2 " + l2_missing + " missing" + " | L3 " + l3_missing + " missing" + " | L4 " + l4_missing + " missing");
        };
    };
}

fn main() {}

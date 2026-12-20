// ---
// name: Chiseled Bookshelf Lock
// description: Match a chiseled bookshelf only when its six slot occupancy states are true, false, true, false, true, false.
// category: ticks
// labels: ["selectors", "execute", "predicates", "scores"]
// ---

namespace bookshelflock;

use std.exe;

const SCAN_PERIOD = 5;

// Chiseled bookshelves expose six independent slot occupancy states. This
// predicate matches only the combination true, false, true, false, true, false.
// Facing, book items, and custom names are intentionally not checked.
fn shelf_matches_code() -> Int {
    return block_matches("minecraft:chiseled_bookshelf[slot_0_occupied=true,slot_1_occupied=false,slot_2_occupied=true,slot_3_occupied=false,slot_4_occupied=true,slot_5_occupied=false]");
}

// First pass after load or reload records the current state without unlocking.
fn initialize_shelf() {
    if entity_count(select(@a, p => p.distance <= 6 && p.gamemode != "spectator")) > 0 {
        let matched = shelf_matches_code();
        if matched == 1 {
            set_location_score("shelf_state", 2);
        } else {
            set_location_score("shelf_state", 1);
        };
        set_location_score("shelf_last_seen", game_time());
    };
}

// Unlock only on a continuously observed change from a non-matching state (1)
// to the matching state. State 2 means matched; state 0 means uninitialized.
fn update_shelf() {
    if entity_count(select(@a, p => p.distance <= 6 && p.gamemode != "spectator")) > 0 {
        let matched = shelf_matches_code();
        let previous = location_score("shelf_state");
        let previous_seen = location_score("shelf_last_seen");
        let now = game_time();
        let continuous = 0;
        if previous != 0 {
            let elapsed = now - previous_seen;
            if elapsed >= 0 {
                if elapsed <= SCAN_PERIOD {
                    continuous = 1;
                };
            };
        };
        if continuous == 1 {
            if previous == 1 {
                if matched == 1 {
                    set_location_score("shelf_state", 2);
                    let x = position_int("x");
                    let y = position_int("y");
                    let z = position_int("z");
                    tellraw(
                        select(@a, p => p.distance <= 6 && p.gamemode != "spectator"),
                        "Bookshelf lock opened at " + x + ", " + y + ", " + z
                    );
                    play_sound(
                        select(@a, p => p.distance <= 6 && p.gamemode != "spectator"),
                        "minecraft:block.note_block.bell",
                        "master",
                        2,
                        1
                    );
                } else {
                    set_location_score("shelf_state", 1);
                };
            } else {
                if matched == 1 {
                    set_location_score("shelf_state", 2);
                } else {
                    set_location_score("shelf_state", 1);
                };
            };
        } else {
            if matched == 1 {
                set_location_score("shelf_state", 2);
            } else {
                set_location_score("shelf_state", 1);
            };
        };
        set_location_score("shelf_last_seen", now);
    };
}

fn scan_initialize() {
    execute as select(@a, p => p.gamemode != "spectator") at @s {
        execute at each_block("minecraft:chiseled_bookshelf", 6) {
            initialize_shelf();
        };
    };
}

// The periodic player scan covers loaded bookshelves near non-spectator
// players. The tick period is five, well inside the ten-tick response bound.
fn scan_update() {
    execute as select(@a, p => p.gamemode != "spectator") at @s {
        execute at each_block("minecraft:chiseled_bookshelf", 6) {
            update_shelf();
        };
    };
}

hook tick(period = SCAN_PERIOD) {
    state ready = 0;
    if ready == 0 {
        execute in "minecraft:overworld" { scan_initialize(); };
        execute in "minecraft:the_nether" { scan_initialize(); };
        execute in "minecraft:the_end" { scan_initialize(); };
        ready = 1;
    } else {
        execute in "minecraft:overworld" { scan_update(); };
        execute in "minecraft:the_nether" { scan_update(); };
        execute in "minecraft:the_end" { scan_update(); };
    };
}

fn main() {}

// ---
// name: Enchanting Setup Check
// description: Inspect the bookshelf ring around an enchanting table and report the table's enchanting setup.
// category: blocks
// labels: ["selectors", "execute", "scores", "tellraw"]
// ---

namespace enchantcheck;

use std.exe;

// The vanilla enchanting table only counts ordinary bookshelves on the outer
// ring of the 5x5 square centered on it, at the table's own layer and the layer
// above. Inner positions, lower or higher layers, and other block types do not
// contribute. Shelves may be floating or have neighbors on every side.
fn counted_shelf_position(dx: Int, dy: Int, dz: Int) -> Int {
    let on_layer = 0;
    if dy == 0 {
        on_layer = 1;
    };
    if dy == 1 {
        on_layer = 1;
    };
    let counted = 0;
    if on_layer == 1 {
        if dx >= -2 {
            if dx <= 2 {
                if dz >= -2 {
                    if dz <= 2 {
                        let on_edge = 0;
                        if dx == -2 {
                            on_edge = 1;
                        };
                        if dx == 2 {
                            on_edge = 1;
                        };
                        if dz == -2 {
                            on_edge = 1;
                        };
                        if dz == 2 {
                            on_edge = 1;
                        };
                        counted = on_edge;
                    };
                };
            };
        };
    };
    return counted;
}

// The table position is stored only for the current check. Each ordinary
// bookshelf found by the radius-3 scan is classified against it.
fn count_bookshelf() {
    let dx = position_int("x") - entity_score("table_x");
    let dy = position_int("y") - entity_score("table_y");
    let dz = position_int("z") - entity_score("table_z");
    if counted_shelf_position(dx, dy, dz) == 1 {
        set_entity_score("shelf_count", entity_score("shelf_count") + 1);
    };
}

hook block.interact("minecraft:enchanting_table", player, _) {
    if entity_count(select(@s, p => p.gamemode != "spectator")) > 0 {
        execute at nearest_block("minecraft:enchanting_table", 5) {
            set_entity_score("table_x", position_int("x"));
            set_entity_score("table_y", position_int("y"));
            set_entity_score("table_z", position_int("z"));
            set_entity_score("shelf_count", 0);

            execute at each_block("minecraft:bookshelf", 3) {
                count_bookshelf();
            };

            let shelves = entity_score("shelf_count");
            let power = shelves;
            if power > 15 {
                power = 15;
            };
            tellraw(self, "Enchanting setup: power " + power + "/15 | counted bookshelves: " + shelves);
        };
    };
}

fn main() {}

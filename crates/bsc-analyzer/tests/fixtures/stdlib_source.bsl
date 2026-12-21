namespace stdgolden;
use std.exe;
use std.time;
fn main() {
    fill_relative(0, 0, 0, 1, 1, 1, "minecraft:stone");
    play_sound(@a, "minecraft:block.note_block.bell", "master", 50, 100);
    translate(0, 1, 2);
    set_location_score("shelf_state", 7);
    set_entity_score("health", TICK + SECOND);
    set_global_score("ticks", 3);
}

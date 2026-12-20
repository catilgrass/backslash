// ---
// name: Dimension Coordinate Echo
// description: Echo scaled Nether and Overworld coordinates when a player changes dimension, using floor division.
// category: player
// labels: ["player", "coordinates", "tellraw"]
// ---

namespace dimensionecho;

use std.exe;

// position_int floors the arrival position to block coordinates. The runtime
// division operator is floor division, so x / 8 already maps negative
// overworld coordinates to the lower nether block coordinate. Only x and z
// are scaled; Y is unchanged.
hook player.changed_dimension(from = "minecraft:overworld", to = "minecraft:the_nether", player, _) {
    let x = position_int("x");
    let y = position_int("y");
    let z = position_int("z");
    let ex = x * 8;
    let ez = z * 8;
    tellraw(self, "Now in minecraft:the_nether at " + x + ", " + y + ", " + z + " | minecraft:overworld equivalent: " + ex + ", " + y + ", " + ez);
}

hook player.changed_dimension(from = "minecraft:the_nether", to = "minecraft:overworld", player, _) {
    let x = position_int("x");
    let y = position_int("y");
    let z = position_int("z");
    let ex = x / 8;
    let ez = z / 8;
    tellraw(self, "Now in minecraft:overworld at " + x + ", " + y + ", " + z + " | minecraft:the_nether equivalent: " + ex + ", " + y + ", " + ez);
}

fn main() {}

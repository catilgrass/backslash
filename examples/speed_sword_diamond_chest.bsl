// ---
// name: Speed Sword Diamond Chest
// description: Give a speed sword from a chest whose CustomName is the canonical text component diamond.
// category: blocks
// labels: ["nbt", "execute", "items"]
// ---

namespace speedsword;

use std.exe;

// A chest named diamond stores CustomName as this canonical text component.
const DIAMOND_CHEST = { CustomName: '{"text":"diamond"}' };

// Holding SpeedSword applies the vanilla movement speed attribute.
const SPEED_SWORD = {
  display: { Name: '{"text":"SpeedSword","color":"aqua","italic":false}' },
  AttributeModifiers: [{
    AttributeName: "generic.movement_speed",
    Name: "SpeedSword",
    Amount: 0.2d,
    Operation: 0,
    UUID: [I; 1, 2, 3, 4],
    Slot: "mainhand",
  }],
};

// Opening any chest resolves the block under the crosshair and refreshes
// SpeedSword in its first slot when that block is a diamond chest.
hook block.interact("minecraft:chest", player, _) {
  execute at target_block("minecraft:chest") {
    if block_nbt_matches(DIAMOND_CHEST) > 0 {
      mc_item(
        "replace",
        "block",
        "~ ~ ~",
        "container.0",
        "with",
        "minecraft:diamond_sword" + SPEED_SWORD,
        "1"
      );
    };
  };
}

fn main() {}

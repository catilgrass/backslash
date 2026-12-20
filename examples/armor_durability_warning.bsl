// ---
// name: Armor Durability Warning
// description: Track wearable armor durability from item damage and warn a player once when a slot is nearly broken.
// category: ticks
// labels: ["selectors", "nbt", "execute", "scores"]
// ---

namespace armordurability;

use std.exe;

// A vanilla player's armor slots are Inventory entries with Slot values 100
// (feet), 101 (legs), 102 (chest), and 103 (head). Damageable equipment stores
// damage in tag.Damage; remaining durability is maximum durability minus that
// value. 1.20.1 item NBT does not carry maximum durability, so this example
// records the vanilla maximum for every wearable damageable item. A slot
// alerts once when ten times its remaining durability becomes at most its
// maximum and clears again when the slot no longer holds a low item.
hook tick(period = 5) {
    execute as select(@a, p => p.gamemode != "spectator") at @s {
        let low = 0;
        let max_durability = 0;
        let damage = 0;
        let remaining = 0;
        // Head slot (inventory slot 103).
        low = 0;
        max_durability = 0;
        damage = entity_nbt_int("Inventory[{Slot:103b,id:\"minecraft:leather_helmet\"}].tag.Damage");
        remaining = 55 - damage;
        if 10 * remaining <= 55 {
            low = 1;
            max_durability = 55;
        };
        damage = entity_nbt_int("Inventory[{Slot:103b,id:\"minecraft:chainmail_helmet\"}].tag.Damage");
        remaining = 165 - damage;
        if 10 * remaining <= 165 {
            low = 1;
            max_durability = 165;
        };
        damage = entity_nbt_int("Inventory[{Slot:103b,id:\"minecraft:iron_helmet\"}].tag.Damage");
        remaining = 165 - damage;
        if 10 * remaining <= 165 {
            low = 1;
            max_durability = 165;
        };
        damage = entity_nbt_int("Inventory[{Slot:103b,id:\"minecraft:golden_helmet\"}].tag.Damage");
        remaining = 77 - damage;
        if 10 * remaining <= 77 {
            low = 1;
            max_durability = 77;
        };
        damage = entity_nbt_int("Inventory[{Slot:103b,id:\"minecraft:diamond_helmet\"}].tag.Damage");
        remaining = 363 - damage;
        if 10 * remaining <= 363 {
            low = 1;
            max_durability = 363;
        };
        damage = entity_nbt_int("Inventory[{Slot:103b,id:\"minecraft:netherite_helmet\"}].tag.Damage");
        remaining = 407 - damage;
        if 10 * remaining <= 407 {
            low = 1;
            max_durability = 407;
        };
        damage = entity_nbt_int("Inventory[{Slot:103b,id:\"minecraft:turtle_helmet\"}].tag.Damage");
        remaining = 275 - damage;
        if 10 * remaining <= 275 {
            low = 1;
            max_durability = 275;
        };
        if low == 1 {
            damage = entity_nbt_int("Inventory[{Slot:103b}].tag.Damage");
            remaining = max_durability - damage;
            if entity_score("armor_head_low") == 0 {
                set_entity_score("armor_head_low", 1);
                tellraw(
                    self,
                    "Armor durability warning: head " + entity_nbt_text("Inventory[{Slot:103b}].id") + " has " + remaining + "/" + max_durability + " durability remaining"
                );
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            };
        } else {
            set_entity_score("armor_head_low", 0);
        };
        // Chest slot (inventory slot 102).
        low = 0;
        max_durability = 0;
        damage = entity_nbt_int("Inventory[{Slot:102b,id:\"minecraft:leather_chestplate\"}].tag.Damage");
        remaining = 80 - damage;
        if 10 * remaining <= 80 {
            low = 1;
            max_durability = 80;
        };
        damage = entity_nbt_int("Inventory[{Slot:102b,id:\"minecraft:chainmail_chestplate\"}].tag.Damage");
        remaining = 240 - damage;
        if 10 * remaining <= 240 {
            low = 1;
            max_durability = 240;
        };
        damage = entity_nbt_int("Inventory[{Slot:102b,id:\"minecraft:iron_chestplate\"}].tag.Damage");
        remaining = 240 - damage;
        if 10 * remaining <= 240 {
            low = 1;
            max_durability = 240;
        };
        damage = entity_nbt_int("Inventory[{Slot:102b,id:\"minecraft:golden_chestplate\"}].tag.Damage");
        remaining = 112 - damage;
        if 10 * remaining <= 112 {
            low = 1;
            max_durability = 112;
        };
        damage = entity_nbt_int("Inventory[{Slot:102b,id:\"minecraft:diamond_chestplate\"}].tag.Damage");
        remaining = 528 - damage;
        if 10 * remaining <= 528 {
            low = 1;
            max_durability = 528;
        };
        damage = entity_nbt_int("Inventory[{Slot:102b,id:\"minecraft:netherite_chestplate\"}].tag.Damage");
        remaining = 592 - damage;
        if 10 * remaining <= 592 {
            low = 1;
            max_durability = 592;
        };
        damage = entity_nbt_int("Inventory[{Slot:102b,id:\"minecraft:elytra\"}].tag.Damage");
        remaining = 432 - damage;
        if 10 * remaining <= 432 {
            low = 1;
            max_durability = 432;
        };
        if low == 1 {
            damage = entity_nbt_int("Inventory[{Slot:102b}].tag.Damage");
            remaining = max_durability - damage;
            if entity_score("armor_chest_low") == 0 {
                set_entity_score("armor_chest_low", 1);
                tellraw(
                    self,
                    "Armor durability warning: chest " + entity_nbt_text("Inventory[{Slot:102b}].id") + " has " + remaining + "/" + max_durability + " durability remaining"
                );
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            };
        } else {
            set_entity_score("armor_chest_low", 0);
        };
        // Legs slot (inventory slot 101).
        low = 0;
        max_durability = 0;
        damage = entity_nbt_int("Inventory[{Slot:101b,id:\"minecraft:leather_leggings\"}].tag.Damage");
        remaining = 75 - damage;
        if 10 * remaining <= 75 {
            low = 1;
            max_durability = 75;
        };
        damage = entity_nbt_int("Inventory[{Slot:101b,id:\"minecraft:chainmail_leggings\"}].tag.Damage");
        remaining = 225 - damage;
        if 10 * remaining <= 225 {
            low = 1;
            max_durability = 225;
        };
        damage = entity_nbt_int("Inventory[{Slot:101b,id:\"minecraft:iron_leggings\"}].tag.Damage");
        remaining = 225 - damage;
        if 10 * remaining <= 225 {
            low = 1;
            max_durability = 225;
        };
        damage = entity_nbt_int("Inventory[{Slot:101b,id:\"minecraft:golden_leggings\"}].tag.Damage");
        remaining = 105 - damage;
        if 10 * remaining <= 105 {
            low = 1;
            max_durability = 105;
        };
        damage = entity_nbt_int("Inventory[{Slot:101b,id:\"minecraft:diamond_leggings\"}].tag.Damage");
        remaining = 495 - damage;
        if 10 * remaining <= 495 {
            low = 1;
            max_durability = 495;
        };
        damage = entity_nbt_int("Inventory[{Slot:101b,id:\"minecraft:netherite_leggings\"}].tag.Damage");
        remaining = 555 - damage;
        if 10 * remaining <= 555 {
            low = 1;
            max_durability = 555;
        };
        if low == 1 {
            damage = entity_nbt_int("Inventory[{Slot:101b}].tag.Damage");
            remaining = max_durability - damage;
            if entity_score("armor_legs_low") == 0 {
                set_entity_score("armor_legs_low", 1);
                tellraw(
                    self,
                    "Armor durability warning: legs " + entity_nbt_text("Inventory[{Slot:101b}].id") + " has " + remaining + "/" + max_durability + " durability remaining"
                );
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            };
        } else {
            set_entity_score("armor_legs_low", 0);
        };
        // Feet slot (inventory slot 100).
        low = 0;
        max_durability = 0;
        damage = entity_nbt_int("Inventory[{Slot:100b,id:\"minecraft:leather_boots\"}].tag.Damage");
        remaining = 65 - damage;
        if 10 * remaining <= 65 {
            low = 1;
            max_durability = 65;
        };
        damage = entity_nbt_int("Inventory[{Slot:100b,id:\"minecraft:chainmail_boots\"}].tag.Damage");
        remaining = 195 - damage;
        if 10 * remaining <= 195 {
            low = 1;
            max_durability = 195;
        };
        damage = entity_nbt_int("Inventory[{Slot:100b,id:\"minecraft:iron_boots\"}].tag.Damage");
        remaining = 195 - damage;
        if 10 * remaining <= 195 {
            low = 1;
            max_durability = 195;
        };
        damage = entity_nbt_int("Inventory[{Slot:100b,id:\"minecraft:golden_boots\"}].tag.Damage");
        remaining = 91 - damage;
        if 10 * remaining <= 91 {
            low = 1;
            max_durability = 91;
        };
        damage = entity_nbt_int("Inventory[{Slot:100b,id:\"minecraft:diamond_boots\"}].tag.Damage");
        remaining = 429 - damage;
        if 10 * remaining <= 429 {
            low = 1;
            max_durability = 429;
        };
        damage = entity_nbt_int("Inventory[{Slot:100b,id:\"minecraft:netherite_boots\"}].tag.Damage");
        remaining = 481 - damage;
        if 10 * remaining <= 481 {
            low = 1;
            max_durability = 481;
        };
        if low == 1 {
            damage = entity_nbt_int("Inventory[{Slot:100b}].tag.Damage");
            remaining = max_durability - damage;
            if entity_score("armor_feet_low") == 0 {
                set_entity_score("armor_feet_low", 1);
                tellraw(
                    self,
                    "Armor durability warning: feet " + entity_nbt_text("Inventory[{Slot:100b}].id") + " has " + remaining + "/" + max_durability + " durability remaining"
                );
                play_sound(self, "minecraft:block.note_block.bell", "master", 1, 1);
            };
        } else {
            set_entity_score("armor_feet_low", 0);
        };
    };
}

fn main() {}

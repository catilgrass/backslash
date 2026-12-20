// ---
// name: Anvil Repair Penalty Check
// description: Read the selected hotbar item on an anvil and report its repair penalty before and after the next use.
// category: blocks
// labels: ["selectors", "nbt", "tellraw"]
// ---

namespace anvilpenaltycheck;

use std.exe;

// A player's main-hand item is the item in the hotbar slot named by
// SelectedItemSlot. NBT paths are compile-time literals, so each of the nine
// hotbar slots needs its own branch. Only the selected slot is read; off-hand
// and unselected slots are never consulted.
fn check_main_hand() {
    if entity_count(select(@s, p => p.gamemode != "spectator")) > 0 {
        let selected = entity_nbt_int("SelectedItemSlot");

        if selected == 0 {
            if entity_nbt_int("Inventory[{Slot:0b}].Count") > 0 {
                let current = entity_nbt_int("Inventory[{Slot:0b}].tag.RepairCost");
                if current <= 0 { current = 0; };
                let next = current * 2 + 1;
                tellraw(
                    @s,
                    "Anvil check: " + entity_nbt_text("Inventory[{Slot:0b}].id") + " | current penalty: " + current + " | after next use: " + next
                );
            };
        };
        if selected == 1 {
            if entity_nbt_int("Inventory[{Slot:1b}].Count") > 0 {
                let current = entity_nbt_int("Inventory[{Slot:1b}].tag.RepairCost");
                if current <= 0 { current = 0; };
                let next = current * 2 + 1;
                tellraw(
                    @s,
                    "Anvil check: " + entity_nbt_text("Inventory[{Slot:1b}].id") + " | current penalty: " + current + " | after next use: " + next
                );
            };
        };
        if selected == 2 {
            if entity_nbt_int("Inventory[{Slot:2b}].Count") > 0 {
                let current = entity_nbt_int("Inventory[{Slot:2b}].tag.RepairCost");
                if current <= 0 { current = 0; };
                let next = current * 2 + 1;
                tellraw(
                    @s,
                    "Anvil check: " + entity_nbt_text("Inventory[{Slot:2b}].id") + " | current penalty: " + current + " | after next use: " + next
                );
            };
        };
        if selected == 3 {
            if entity_nbt_int("Inventory[{Slot:3b}].Count") > 0 {
                let current = entity_nbt_int("Inventory[{Slot:3b}].tag.RepairCost");
                if current <= 0 { current = 0; };
                let next = current * 2 + 1;
                tellraw(
                    @s,
                    "Anvil check: " + entity_nbt_text("Inventory[{Slot:3b}].id") + " | current penalty: " + current + " | after next use: " + next
                );
            };
        };
        if selected == 4 {
            if entity_nbt_int("Inventory[{Slot:4b}].Count") > 0 {
                let current = entity_nbt_int("Inventory[{Slot:4b}].tag.RepairCost");
                if current <= 0 { current = 0; };
                let next = current * 2 + 1;
                tellraw(
                    @s,
                    "Anvil check: " + entity_nbt_text("Inventory[{Slot:4b}].id") + " | current penalty: " + current + " | after next use: " + next
                );
            };
        };
        if selected == 5 {
            if entity_nbt_int("Inventory[{Slot:5b}].Count") > 0 {
                let current = entity_nbt_int("Inventory[{Slot:5b}].tag.RepairCost");
                if current <= 0 { current = 0; };
                let next = current * 2 + 1;
                tellraw(
                    @s,
                    "Anvil check: " + entity_nbt_text("Inventory[{Slot:5b}].id") + " | current penalty: " + current + " | after next use: " + next
                );
            };
        };
        if selected == 6 {
            if entity_nbt_int("Inventory[{Slot:6b}].Count") > 0 {
                let current = entity_nbt_int("Inventory[{Slot:6b}].tag.RepairCost");
                if current <= 0 { current = 0; };
                let next = current * 2 + 1;
                tellraw(
                    @s,
                    "Anvil check: " + entity_nbt_text("Inventory[{Slot:6b}].id") + " | current penalty: " + current + " | after next use: " + next
                );
            };
        };
        if selected == 7 {
            if entity_nbt_int("Inventory[{Slot:7b}].Count") > 0 {
                let current = entity_nbt_int("Inventory[{Slot:7b}].tag.RepairCost");
                if current <= 0 { current = 0; };
                let next = current * 2 + 1;
                tellraw(
                    @s,
                    "Anvil check: " + entity_nbt_text("Inventory[{Slot:7b}].id") + " | current penalty: " + current + " | after next use: " + next
                );
            };
        };
        if selected == 8 {
            if entity_nbt_int("Inventory[{Slot:8b}].Count") > 0 {
                let current = entity_nbt_int("Inventory[{Slot:8b}].tag.RepairCost");
                if current <= 0 { current = 0; };
                let next = current * 2 + 1;
                tellraw(
                    @s,
                    "Anvil check: " + entity_nbt_text("Inventory[{Slot:8b}].id") + " | current penalty: " + current + " | after next use: " + next
                );
            };
        };
    };
}

// The block-use event carries the interacting player as @s. Each filter covers
// one vanilla anvil block; other block uses and nearby anvils do not reach this
// handler.
hook block.interact("minecraft:anvil", player, _) {
    check_main_hand();
}

hook block.interact("minecraft:chipped_anvil", player, _) {
    check_main_hand();
}

hook block.interact("minecraft:damaged_anvil", player, _) {
    check_main_hand();
}

fn main() {}

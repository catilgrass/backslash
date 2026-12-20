// ---
// name: Storage Container Comparator Status
// description: Read a storage container's comparator signal state on block use without placing a comparator.
// category: blocks
// labels: ["storage", "nbt", "interaction", "predicates"]
// ---

namespace containerstatus;

use std.exe;

// Reference example: read a vanilla storage container's comparator state
// without placing a comparator or changing container contents. The trigger is
// an empty-main-hand block use, filtered to the supported container block ids.
// The advancement trigger carries no block position, so each handler locates
// the nearest container of the matching type within normal interaction reach.
const SEARCH_RADIUS = 5;

// Container slots are read through block entity NBT. The item's own maximum
// stack size is not stored in 1.20.1 item NBT, so the two official exception
// lists are represented as predicates. Only the selected main-hand hotbar slot
// is checked; the off-hand is not part of this example's empty-hand contract.
fn main_hand_empty() -> Int {
    let selected = entity_nbt_int("SelectedItemSlot");
    let used = 0;
    if selected == 0 { if entity_nbt_int("Inventory[{Slot:0b}].Count") > 0 { used = 1; }; };
    if selected == 1 { if entity_nbt_int("Inventory[{Slot:1b}].Count") > 0 { used = 1; }; };
    if selected == 2 { if entity_nbt_int("Inventory[{Slot:2b}].Count") > 0 { used = 1; }; };
    if selected == 3 { if entity_nbt_int("Inventory[{Slot:3b}].Count") > 0 { used = 1; }; };
    if selected == 4 { if entity_nbt_int("Inventory[{Slot:4b}].Count") > 0 { used = 1; }; };
    if selected == 5 { if entity_nbt_int("Inventory[{Slot:5b}].Count") > 0 { used = 1; }; };
    if selected == 6 { if entity_nbt_int("Inventory[{Slot:6b}].Count") > 0 { used = 1; }; };
    if selected == 7 { if entity_nbt_int("Inventory[{Slot:7b}].Count") > 0 { used = 1; }; };
    if selected == 8 { if entity_nbt_int("Inventory[{Slot:8b}].Count") > 0 { used = 1; }; };
    return 1 - used;
}

fn container_inspection_allowed() -> Int {
    let allowed = 0;
    if entity_count(select(@s, p => p.gamemode != "spectator")) > 0 {
        allowed = main_hand_empty();
    };
    return allowed;
}

// The item max-stack table is stored in the generated predicates rather than
// in new language syntax. A temporary marker carries the item id copied from
// the current container slot, and the predicates test the marker's data.id.
// The marker is created and removed by the inspection below; no container or
// item stack is written.
fn marker_stack_flags() {
    let one_predicate = "{\"condition\":\"minecraft:any_of\",\"terms\":["
        + "{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:acacia_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:acacia_chest_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:axolotl_bucket\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:bamboo_chest_raft\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:bamboo_raft\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:beetroot_soup\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:birch_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:birch_chest_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:black_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:black_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:blue_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:blue_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:bow\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:brown_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:brown_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:brush\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:bundle\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:cake\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:carrot_on_a_stick\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:chainmail_boots\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:chainmail_chestplate\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:chainmail_helmet\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:chainmail_leggings\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:cherry_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:cherry_chest_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:chest_minecart\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:cod_bucket\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:command_block_minecart\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:creeper_banner_pattern\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:crossbow\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:cyan_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:cyan_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:dark_oak_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:dark_oak_chest_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:debug_stick\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:decorated_pot\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:diamond_axe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:diamond_boots\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:diamond_chestplate\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:diamond_helmet\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:diamond_hoe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:diamond_horse_armor\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:diamond_leggings\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:diamond_pickaxe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:diamond_shovel\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:diamond_sword\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:elytra\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:enchanted_book\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:fishing_rod\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:flint_and_steel\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:flower_banner_pattern\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:furnace_minecart\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:globe_banner_pattern\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:goat_horn\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:golden_axe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:golden_boots\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:golden_chestplate\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:golden_helmet\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:golden_hoe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:golden_horse_armor\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:golden_leggings\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:golden_pickaxe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:golden_shovel\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:golden_sword\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:gray_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:gray_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:green_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:green_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:hopper_minecart\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:iron_axe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:iron_boots\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:iron_chestplate\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:iron_helmet\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:iron_hoe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:iron_horse_armor\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:iron_leggings\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:iron_pickaxe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:iron_shovel\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:iron_sword\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:jungle_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:jungle_chest_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:knowledge_book\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:lava_bucket\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:leather_boots\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:leather_chestplate\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:leather_helmet\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:leather_horse_armor\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:leather_leggings\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:light_blue_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:light_blue_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:light_gray_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:light_gray_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:lime_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:lime_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:lingering_potion\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:magenta_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:magenta_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:mangrove_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:mangrove_chest_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:milk_bucket\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:minecart\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:mojang_banner_pattern\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:mushroom_stew\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_11\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_13\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_5\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_blocks\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_cat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_chirp\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_far\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_mall\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_mellohi\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_otherside\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_pigstep\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_relic\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_stal\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_strad\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_wait\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:music_disc_ward\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:netherite_axe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:netherite_boots\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:netherite_chestplate\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:netherite_helmet\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:netherite_hoe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:netherite_leggings\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:netherite_pickaxe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:netherite_shovel\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:netherite_sword\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:oak_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:oak_chest_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:orange_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:orange_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:piglin_banner_pattern\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:pink_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:pink_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:potion\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:powder_snow_bucket\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:pufferfish_bucket\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:purple_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:purple_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:rabbit_stew\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:red_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:red_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:saddle\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:salmon_bucket\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:shears\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:shield\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:skull_banner_pattern\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:splash_potion\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:spruce_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:spruce_chest_boat\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:spyglass\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:stone_axe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:stone_hoe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:stone_pickaxe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:stone_shovel\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:stone_sword\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:suspicious_stew\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:tadpole_bucket\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:tnt_minecart\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:totem_of_undying\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:trident\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:tropical_fish_bucket\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:turtle_helmet\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:warped_fungus_on_a_stick\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:water_bucket\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:white_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:white_shulker_box\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:wooden_axe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:wooden_hoe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:wooden_pickaxe\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:wooden_shovel\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:wooden_sword\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:writable_book\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:yellow_bed\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:yellow_shulker_box\\\"}}\"}}"
        + "]}";
    let sixteen_predicate = "{\"condition\":\"minecraft:any_of\",\"terms\":["
        + "{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:acacia_hanging_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:acacia_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:armor_stand\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:bamboo_hanging_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:bamboo_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:birch_hanging_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:birch_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:black_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:blue_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:brown_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:bucket\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:cherry_hanging_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:cherry_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:crimson_hanging_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:crimson_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:cyan_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:dark_oak_hanging_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:dark_oak_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:egg\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:ender_pearl\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:gray_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:green_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:honey_bottle\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:jungle_hanging_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:jungle_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:light_blue_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:light_gray_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:lime_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:magenta_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:mangrove_hanging_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:mangrove_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:oak_hanging_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:oak_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:orange_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:pink_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:purple_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:red_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:snowball\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:spruce_hanging_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:spruce_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:warped_hanging_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:warped_sign\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:white_banner\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:written_book\\\"}}\"}}"
        + ",{\"condition\":\"minecraft:entity_properties\",\"entity\":\"this\",\"predicate\":{\"nbt\":\"{data:{id:\\\"minecraft:yellow_banner\\\"}}\"}}"
        + "]}";
    set_global_score("container_stack_one", predicate_matches(one_predicate));
    set_global_score("container_stack_sixteen", predicate_matches(sixteen_predicate));
}

// count is the valid stack size in one occupied slot. Vanilla stack limits are
// 1, 16, or 64; count > 16 can only be a 64-stack item. For the remaining
// counts, the marker predicates identify the item's stack limit. Weight is
// stored in 1/64-slot units, so the final signal calculation stays integral.
fn classify_low_count(count: Int) {
    execute as select(@e, p => p.type == "minecraft:marker" && p.tag == "bs_containerstatus_scratch") {
        marker_stack_flags();
    };
    if count == 1 {
        if global_score("container_stack_one") > 0 {
            set_entity_score("container_weight", entity_score("container_weight") + 64);
        } else {
            if global_score("container_stack_sixteen") > 0 {
                set_entity_score("container_weight", entity_score("container_weight") + 4);
            } else {
                set_entity_score("container_weight", entity_score("container_weight") + 1);
            };
        };
    } else {
        if global_score("container_stack_sixteen") > 0 {
            set_entity_score("container_weight", entity_score("container_weight") + count * 4);
        } else {
            set_entity_score("container_weight", entity_score("container_weight") + count);
        };
    };
}

// Read the 27 slots of the block at the current execution position. The
// temporary marker exists only for the stack-limit lookup and is always
// removed before this function returns.
fn inspect_current_container() {
    let marker_selector = "@e[type=minecraft:marker,tag=bs_containerstatus_scratch,limit=1]";
    mc_kill("@e[type=minecraft:marker,tag=bs_containerstatus_scratch]");
    mc_summon("minecraft:marker", "~ ~ ~", "{Tags:[\"bs_containerstatus_scratch\"]}");
    let count_0 = block_nbt_int("Items[{Slot:0b}].Count");
    if count_0 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_0 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_0);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:0b}].id");
            classify_low_count(count_0);
        };
    };
    let count_1 = block_nbt_int("Items[{Slot:1b}].Count");
    if count_1 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_1 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_1);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:1b}].id");
            classify_low_count(count_1);
        };
    };
    let count_2 = block_nbt_int("Items[{Slot:2b}].Count");
    if count_2 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_2 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_2);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:2b}].id");
            classify_low_count(count_2);
        };
    };
    let count_3 = block_nbt_int("Items[{Slot:3b}].Count");
    if count_3 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_3 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_3);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:3b}].id");
            classify_low_count(count_3);
        };
    };
    let count_4 = block_nbt_int("Items[{Slot:4b}].Count");
    if count_4 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_4 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_4);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:4b}].id");
            classify_low_count(count_4);
        };
    };
    let count_5 = block_nbt_int("Items[{Slot:5b}].Count");
    if count_5 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_5 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_5);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:5b}].id");
            classify_low_count(count_5);
        };
    };
    let count_6 = block_nbt_int("Items[{Slot:6b}].Count");
    if count_6 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_6 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_6);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:6b}].id");
            classify_low_count(count_6);
        };
    };
    let count_7 = block_nbt_int("Items[{Slot:7b}].Count");
    if count_7 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_7 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_7);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:7b}].id");
            classify_low_count(count_7);
        };
    };
    let count_8 = block_nbt_int("Items[{Slot:8b}].Count");
    if count_8 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_8 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_8);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:8b}].id");
            classify_low_count(count_8);
        };
    };
    let count_9 = block_nbt_int("Items[{Slot:9b}].Count");
    if count_9 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_9 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_9);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:9b}].id");
            classify_low_count(count_9);
        };
    };
    let count_10 = block_nbt_int("Items[{Slot:10b}].Count");
    if count_10 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_10 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_10);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:10b}].id");
            classify_low_count(count_10);
        };
    };
    let count_11 = block_nbt_int("Items[{Slot:11b}].Count");
    if count_11 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_11 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_11);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:11b}].id");
            classify_low_count(count_11);
        };
    };
    let count_12 = block_nbt_int("Items[{Slot:12b}].Count");
    if count_12 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_12 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_12);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:12b}].id");
            classify_low_count(count_12);
        };
    };
    let count_13 = block_nbt_int("Items[{Slot:13b}].Count");
    if count_13 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_13 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_13);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:13b}].id");
            classify_low_count(count_13);
        };
    };
    let count_14 = block_nbt_int("Items[{Slot:14b}].Count");
    if count_14 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_14 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_14);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:14b}].id");
            classify_low_count(count_14);
        };
    };
    let count_15 = block_nbt_int("Items[{Slot:15b}].Count");
    if count_15 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_15 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_15);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:15b}].id");
            classify_low_count(count_15);
        };
    };
    let count_16 = block_nbt_int("Items[{Slot:16b}].Count");
    if count_16 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_16 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_16);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:16b}].id");
            classify_low_count(count_16);
        };
    };
    let count_17 = block_nbt_int("Items[{Slot:17b}].Count");
    if count_17 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_17 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_17);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:17b}].id");
            classify_low_count(count_17);
        };
    };
    let count_18 = block_nbt_int("Items[{Slot:18b}].Count");
    if count_18 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_18 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_18);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:18b}].id");
            classify_low_count(count_18);
        };
    };
    let count_19 = block_nbt_int("Items[{Slot:19b}].Count");
    if count_19 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_19 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_19);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:19b}].id");
            classify_low_count(count_19);
        };
    };
    let count_20 = block_nbt_int("Items[{Slot:20b}].Count");
    if count_20 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_20 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_20);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:20b}].id");
            classify_low_count(count_20);
        };
    };
    let count_21 = block_nbt_int("Items[{Slot:21b}].Count");
    if count_21 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_21 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_21);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:21b}].id");
            classify_low_count(count_21);
        };
    };
    let count_22 = block_nbt_int("Items[{Slot:22b}].Count");
    if count_22 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_22 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_22);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:22b}].id");
            classify_low_count(count_22);
        };
    };
    let count_23 = block_nbt_int("Items[{Slot:23b}].Count");
    if count_23 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_23 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_23);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:23b}].id");
            classify_low_count(count_23);
        };
    };
    let count_24 = block_nbt_int("Items[{Slot:24b}].Count");
    if count_24 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_24 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_24);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:24b}].id");
            classify_low_count(count_24);
        };
    };
    let count_25 = block_nbt_int("Items[{Slot:25b}].Count");
    if count_25 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_25 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_25);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:25b}].id");
            classify_low_count(count_25);
        };
    };
    let count_26 = block_nbt_int("Items[{Slot:26b}].Count");
    if count_26 > 0 {
        set_entity_score("container_occupied", entity_score("container_occupied") + 1);
        if count_26 > 16 {
            set_entity_score("container_weight", entity_score("container_weight") + count_26);
        } else {
            mc_data("modify", "entity", marker_selector, "data.id", "set", "from", "block", "~ ~ ~", "Items[{Slot:26b}].id");
            classify_low_count(count_26);
        };
    };
    mc_kill("@e[type=minecraft:marker,tag=bs_containerstatus_scratch]");
}

// Weight = sum of 64 * count / maxStack for all occupied slots. The comparator
// signal is floor(14 * weight / (64 * totalSlots)) + 1, or 0 when no slot is
// occupied. The occupied slot count is maintained separately.
fn report_container(total: Int) {
    let weight = entity_score("container_weight");
    let occupied = entity_score("container_occupied");
    let signal = 0;
    if weight > 0 {
        signal = (14 * weight) / (64 * total) + 1;
    };
    tellraw(@s, "Container signal: " + signal + "/15 | occupied slots: " + occupied + "/" + total);
}

fn inspect_single_container() {
    set_entity_score("container_occupied", 0);
    set_entity_score("container_weight", 0);
    inspect_current_container();
    report_container(27);
}

// A neighboring trapped chest or chest is a partner only when it is the
// opposite half on the same horizontal level. The target half's type was
// saved by the caller before this scan.
fn add_adjacent_chest() {
    let dx = position_int("x") - entity_score("target_x");
    let dy = position_int("y") - entity_score("target_y");
    let dz = position_int("z") - entity_score("target_z");
    let adjacent = 0;
    if dy == 0 {
        if dx == 0 {
            if dz == 1 { adjacent = 1; };
            if dz == -1 { adjacent = 1; };
        };
        if dz == 0 {
            if dx == 1 { adjacent = 1; };
            if dx == -1 { adjacent = 1; };
        };
    };
    if adjacent == 1 {
        let opposite = 0;
        if entity_score("target_left") == 1 {
            if block_matches("minecraft:chest[type=right]") > 0 { opposite = 1; };
        } else {
            if block_matches("minecraft:chest[type=left]") > 0 { opposite = 1; };
        };
        if opposite == 1 {
            inspect_current_container();
        };
    };
}

fn add_adjacent_trapped_chest() {
    let dx = position_int("x") - entity_score("target_x");
    let dy = position_int("y") - entity_score("target_y");
    let dz = position_int("z") - entity_score("target_z");
    let adjacent = 0;
    if dy == 0 {
        if dx == 0 {
            if dz == 1 { adjacent = 1; };
            if dz == -1 { adjacent = 1; };
        };
        if dz == 0 {
            if dx == 1 { adjacent = 1; };
            if dx == -1 { adjacent = 1; };
        };
    };
    if adjacent == 1 {
        let opposite = 0;
        if entity_score("target_left") == 1 {
            if block_matches("minecraft:trapped_chest[type=right]") > 0 { opposite = 1; };
        } else {
            if block_matches("minecraft:trapped_chest[type=left]") > 0 { opposite = 1; };
        };
        if opposite == 1 {
            inspect_current_container();
        };
    };
}

fn inspect_normal_chest() {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:chest", SEARCH_RADIUS) {
            set_entity_score("container_occupied", 0);
            set_entity_score("container_weight", 0);
            let target_left = 0;
            let is_double = 0;
            if block_matches("minecraft:chest[type=left]") > 0 {
                target_left = 1;
                is_double = 1;
            };
            if block_matches("minecraft:chest[type=right]") > 0 {
                is_double = 1;
            };
            if is_double == 0 {
                inspect_current_container();
                report_container(27);
            } else {
                set_entity_score("target_x", position_int("x"));
                set_entity_score("target_y", position_int("y"));
                set_entity_score("target_z", position_int("z"));
                set_entity_score("target_left", target_left);
                inspect_current_container();
                execute at each_block("minecraft:chest", 1) {
                    add_adjacent_chest();
                };
                report_container(54);
            };
        };
    };
}

fn inspect_trapped_chest() {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:trapped_chest", SEARCH_RADIUS) {
            set_entity_score("container_occupied", 0);
            set_entity_score("container_weight", 0);
            let target_left = 0;
            let is_double = 0;
            if block_matches("minecraft:trapped_chest[type=left]") > 0 {
                target_left = 1;
                is_double = 1;
            };
            if block_matches("minecraft:trapped_chest[type=right]") > 0 {
                is_double = 1;
            };
            if is_double == 0 {
                inspect_current_container();
                report_container(27);
            } else {
                set_entity_score("target_x", position_int("x"));
                set_entity_score("target_y", position_int("y"));
                set_entity_score("target_z", position_int("z"));
                set_entity_score("target_left", target_left);
                inspect_current_container();
                execute at each_block("minecraft:trapped_chest", 1) {
                    add_adjacent_trapped_chest();
                };
                report_container(54);
            };
        };
    };
}

fn inspect_barrel() {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:barrel", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}

hook block.interact("minecraft:chest", player, _) {
    inspect_normal_chest();
}
hook block.interact("minecraft:trapped_chest", player, _) {
    inspect_trapped_chest();
}
hook block.interact("minecraft:barrel", player, _) {
    inspect_barrel();
}
hook block.interact("minecraft:shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:white_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:white_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:orange_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:orange_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:magenta_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:magenta_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:light_blue_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:light_blue_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:yellow_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:yellow_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:lime_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:lime_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:pink_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:pink_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:gray_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:gray_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:light_gray_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:light_gray_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:cyan_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:cyan_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:purple_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:purple_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:blue_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:blue_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:brown_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:brown_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:green_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:green_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:red_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:red_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}
hook block.interact("minecraft:black_shulker_box", player, _) {
    if container_inspection_allowed() > 0 {
        execute at nearest_block("minecraft:black_shulker_box", SEARCH_RADIUS) {
            inspect_single_container();
        };
    };
}

fn main() {}

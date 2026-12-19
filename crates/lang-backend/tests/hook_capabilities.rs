//! Integration coverage for the backend hook capability registry.

#[test]
/// The capability registry lists only verified observers and primary payload field 0.
fn hook_capabilities_match_the_verified_observer_set() {
    let capabilities = lang_backend::hook_capabilities();
    let observers = [
        "player.hurt",
        "player.hurt_entity",
        "player.kill_entity",
        "block.place",
        "block.interact",
        "entity.interact",
        "item.consume",
        "player.using_item",
        "player.tame_entity",
        "player.start_riding",
        "player.shot_crossbow",
        "player.inventory_changed",
        "player.changed_dimension",
        "player.item_damaged",
        "player.used_totem",
        "player.filled_bucket",
        "player.effects_changed",
        "player.used_ender_eye",
        "block.bee_nest_destroyed",
        "player.fall_from_height",
        "player.bred_animals",
        "player.slept_in_bed",
        "player.traded_with_villager",
        "player.enchanted_item",
        "player.brewed_potion",
        "player.target_hit",
        "player.constructed_beacon",
        "player.levitation",
        "player.channeled_lightning",
        "player.ride_entity_in_lava",
        "player.lightning_strike",
        "player.mined_stone",
        "player.mined_cobblestone",
        "player.mined_deepslate",
        "player.mined_dirt",
        "player.mined_grass_block",
        "player.mined_sand",
        "player.mined_gravel",
        "player.mined_oak_log",
        "player.mined_iron_ore",
        "player.mined_coal_ore",
        "player.mined_copper_ore",
        "player.mined_gold_ore",
        "player.mined_diamond_ore",
        "player.mined_redstone_ore",
        "player.mined_emerald_ore",
        "player.mined_lapis_ore",
        "player.mined_netherrack",
        "player.mined_granite",
        "player.mined_diorite",
        "player.mined_andesite",
        "player.mined_tuff",
        "player.mined_basalt",
        "player.mined_blackstone",
        "player.mined_end_stone",
        "player.mined_obsidian",
    ];
    assert!(capabilities.supports("tick"));
    assert!(!capabilities.supports_payload("tick", 0));
    for event in observers {
        assert!(capabilities.supports(event), "{event}");
        assert!(capabilities.supports_payload(event, 0), "{event} primary");
        if matches!(event, "player.target_hit" | "block.bee_nest_destroyed") {
            assert!(capabilities.supports_payload(event, 1), "{event} power");
        } else {
            assert!(!capabilities.supports_payload(event, 1), "{event} second");
        }
    }
    for event in [
        "block.break",
        "entity.hurt",
        "entity.death",
        "player.join",
        "player.leave",
        "item.use",
        "player.recipe_crafted",
        "player.recipe_unlocked",
        "player.enter_block",
        "player.fishing_rod_hooked",
        "player.honey_block_slide",
        "player.bad_omen",
        "player.killed_by_crossbow",
        "player.picked_up_item",
        "player.death",
        "player.nether_travel",
        "player.tamed_animal",
        "unknown.event",
    ] {
        assert!(!capabilities.supports(event), "{event}");
        assert!(!capabilities.supports_payload(event, 0), "{event}");
    }
}

// ---
// name: Villager Profession Alert
// description: Read a villager's vanilla profession as a stable integer index, falling back to none when unknown.
// category: ticks
// labels: ["selectors", "nbt", "execute", "scores"]
// ---

namespace villagerprof;

use std.exe;

// Read the current vanilla profession as a stable integer index. Only vanilla
// professions are enumerated; an absent or unknown value falls back to none.
fn current_profession_index() -> Int {
    let index = 0;
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:armorer\"}}")) > 0 {
        index = 1;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:butcher\"}}")) > 0 {
        index = 2;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:cartographer\"}}")) > 0 {
        index = 3;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:cleric\"}}")) > 0 {
        index = 4;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:farmer\"}}")) > 0 {
        index = 5;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:fisherman\"}}")) > 0 {
        index = 6;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:fletcher\"}}")) > 0 {
        index = 7;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:leatherworker\"}}")) > 0 {
        index = 8;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:librarian\"}}")) > 0 {
        index = 9;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:mason\"}}")) > 0 {
        index = 10;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:nitwit\"}}")) > 0 {
        index = 11;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:shepherd\"}}")) > 0 {
        index = 12;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:toolsmith\"}}")) > 0 {
        index = 13;
    };
    if entity_count(select(@s, p => p.nbt == "{VillagerData:{profession:\"minecraft:weaponsmith\"}}")) > 0 {
        index = 14;
    };
    return index;
}

// The new profession is interpolated from the villager's current entity data.
// The old profession comes from the stored index, so each index needs a literal
// prefix in the shared message format.
fn notify_profession_change(old: Int) {
    let x = position_int("x");
    let y = position_int("y");
    let z = position_int("z");
    if old == 0 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:none -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 1 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:armorer -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 2 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:butcher -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 3 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:cartographer -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 4 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:cleric -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 5 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:farmer -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 6 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:fisherman -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 7 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:fletcher -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 8 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:leatherworker -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 9 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:librarian -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 10 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:mason -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 11 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:nitwit -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 12 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:shepherd -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 13 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:toolsmith -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
    if old == 14 {
        tellraw(select(@a, p => p.distance <= 32 && p.gamemode != "spectator"), "Villager profession: minecraft:weaponsmith -> " + entity_nbt_text("VillagerData.profession") + " at " + x + ", " + y + ", " + z);
    };
}

fn observe_villager() {
    let epoch = global_score("epoch");
    let cycle = global_score("cycle");
    let already_seen = 0;
    if entity_score("seen_epoch") == epoch {
        if entity_score("seen_cycle") == cycle {
            already_seen = 1;
        };
    };
    if already_seen == 0 {
        let current = current_profession_index();
        let continuous = 0;
        if entity_score("seen_epoch") == epoch {
            if entity_score("seen_cycle") == cycle - 1 {
                continuous = 1;
            };
        };
        if continuous == 1 {
            let old = entity_score("profession_index");
            if old != current {
                notify_profession_change(old);
            };
        };
        set_entity_score("profession_index", current);
        set_entity_score("seen_epoch", epoch);
        set_entity_score("seen_cycle", cycle);
    };
}

// Each load starts a new epoch; every scan advances the cycle. A villager is
// considered continuous only when it was scanned in the immediately preceding
// cycle of the same epoch. This discards changes during reloads, observer gaps,
// and range gaps instead of queueing them.
hook tick(period = 10) {
    state run_started = 0;
    if run_started == 0 {
        set_global_score("epoch", global_score("epoch") + 1);
        run_started = 1;
    };
    set_global_score("cycle", global_score("cycle") + 1);

    execute as select(@a, p => p.gamemode != "spectator") at @s {
        execute as select(@e, p => p.type == "minecraft:villager" && p.distance <= 32) at @s {
            observe_villager();
        };
    };
}

fn main() {}

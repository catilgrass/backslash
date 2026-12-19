#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! v0.1 lowers linear IR functions into the smallest practical Minecraft Java
//! Edition 1.20.1 data pack. All names are derived from validated namespaces
//! and function names; generated files never contain timestamps or
//! environment-dependent text.

use ir::{Block, Function, Operation, Program, Terminator};
use lang_frontend::{
    AnalyzedCondition, AnalyzedIntExpr, AnalyzedTextPart, CompareOp, GossipKind, IntOp,
};
use std::collections::BTreeSet;
use std::fmt::Write as _;

const PACK_FORMAT: u32 = 15;
const PACK_DESCRIPTION: &str = "backslash data pack";
const MAX_TICKS: u32 = 1_000_000;

/// Hook events that the 1.20.1 backend can provide exactly today.
#[must_use]
pub fn hook_capabilities() -> lang_frontend::HookCapabilities {
    let mut capabilities = lang_frontend::HookCapabilities::only_tick();
    capabilities.insert_with_payloads("stat", &[0]);
    capabilities.insert_with_payloads("player.hurt", &[0]);
    capabilities.insert_with_payloads("player.hurt_entity", &[0]);
    capabilities.insert_with_payloads("player.kill_entity", &[0]);
    capabilities.insert_with_payloads("block.place", &[0]);
    capabilities.insert_with_payloads("block.interact", &[0]);
    capabilities.insert_with_payloads("entity.interact", &[0]);
    capabilities.insert_with_payloads("item.consume", &[0]);
    capabilities.insert_with_payloads("player.using_item", &[0]);
    capabilities.insert_with_payloads("player.tame_entity", &[0]);
    capabilities.insert_with_payloads("player.start_riding", &[0]);
    capabilities.insert_with_payloads("player.shot_crossbow", &[0]);
    capabilities.insert_with_payloads("player.inventory_changed", &[0]);
    capabilities.insert_with_payloads("player.changed_dimension", &[0]);
    capabilities.insert_with_payloads("player.item_damaged", &[0]);
    capabilities.insert_with_payloads("player.used_totem", &[0]);
    capabilities.insert_with_payloads("player.filled_bucket", &[0]);
    capabilities.insert_with_payloads("player.effects_changed", &[0]);
    capabilities.insert_with_payloads("player.used_ender_eye", &[0]);
    capabilities.insert_with_payloads("block.bee_nest_destroyed", &[0, 1]);
    capabilities.insert_with_payloads("player.fall_from_height", &[0]);
    capabilities.insert_with_payloads("player.bred_animals", &[0]);
    capabilities.insert_with_payloads("player.slept_in_bed", &[0]);
    capabilities.insert_with_payloads("player.traded_with_villager", &[0]);
    capabilities.insert_with_payloads("player.enchanted_item", &[0]);
    capabilities.insert_with_payloads("player.brewed_potion", &[0]);
    capabilities.insert_with_payloads("player.target_hit", &[0, 1]);
    capabilities.insert_with_payloads("player.constructed_beacon", &[0]);
    capabilities.insert_with_payloads("player.levitation", &[0]);
    capabilities.insert_with_payloads("player.channeled_lightning", &[0]);
    capabilities.insert_with_payloads("player.ride_entity_in_lava", &[0]);
    capabilities.insert_with_payloads("player.lightning_strike", &[0]);
    capabilities.insert_with_payloads("player.mined_stone", &[0]);
    capabilities.insert_with_payloads("player.mined_cobblestone", &[0]);
    capabilities.insert_with_payloads("player.mined_deepslate", &[0]);
    capabilities.insert_with_payloads("player.mined_dirt", &[0]);
    capabilities.insert_with_payloads("player.mined_grass_block", &[0]);
    capabilities.insert_with_payloads("player.mined_sand", &[0]);
    capabilities.insert_with_payloads("player.mined_gravel", &[0]);
    capabilities.insert_with_payloads("player.mined_oak_log", &[0]);
    capabilities.insert_with_payloads("player.mined_iron_ore", &[0]);
    capabilities.insert_with_payloads("player.mined_coal_ore", &[0]);
    capabilities.insert_with_payloads("player.mined_copper_ore", &[0]);
    capabilities.insert_with_payloads("player.mined_gold_ore", &[0]);
    capabilities.insert_with_payloads("player.mined_diamond_ore", &[0]);
    capabilities.insert_with_payloads("player.mined_redstone_ore", &[0]);
    capabilities.insert_with_payloads("player.mined_emerald_ore", &[0]);
    capabilities.insert_with_payloads("player.mined_lapis_ore", &[0]);
    capabilities.insert_with_payloads("player.mined_netherrack", &[0]);
    capabilities.insert_with_payloads("player.mined_granite", &[0]);
    capabilities.insert_with_payloads("player.mined_diorite", &[0]);
    capabilities.insert_with_payloads("player.mined_andesite", &[0]);
    capabilities.insert_with_payloads("player.mined_tuff", &[0]);
    capabilities.insert_with_payloads("player.mined_basalt", &[0]);
    capabilities.insert_with_payloads("player.mined_blackstone", &[0]);
    capabilities.insert_with_payloads("player.mined_end_stone", &[0]);
    capabilities.insert_with_payloads("player.mined_obsidian", &[0]);
    capabilities
}

fn mined_stat_block(event: &str) -> Option<&'static str> {
    match event {
        "player.mined_stone" => Some("minecraft.stone"),
        "player.mined_cobblestone" => Some("minecraft.cobblestone"),
        "player.mined_deepslate" => Some("minecraft.deepslate"),
        "player.mined_dirt" => Some("minecraft.dirt"),
        "player.mined_grass_block" => Some("minecraft.grass_block"),
        "player.mined_sand" => Some("minecraft.sand"),
        "player.mined_gravel" => Some("minecraft.gravel"),
        "player.mined_oak_log" => Some("minecraft.oak_log"),
        "player.mined_iron_ore" => Some("minecraft.iron_ore"),
        "player.mined_coal_ore" => Some("minecraft.coal_ore"),
        "player.mined_copper_ore" => Some("minecraft.copper_ore"),
        "player.mined_gold_ore" => Some("minecraft.gold_ore"),
        "player.mined_diamond_ore" => Some("minecraft.diamond_ore"),
        "player.mined_redstone_ore" => Some("minecraft.redstone_ore"),
        "player.mined_emerald_ore" => Some("minecraft.emerald_ore"),
        "player.mined_lapis_ore" => Some("minecraft.lapis_ore"),
        "player.mined_netherrack" => Some("minecraft.netherrack"),
        "player.mined_granite" => Some("minecraft.granite"),
        "player.mined_diorite" => Some("minecraft.diorite"),
        "player.mined_andesite" => Some("minecraft.andesite"),
        "player.mined_tuff" => Some("minecraft.tuff"),
        "player.mined_basalt" => Some("minecraft.basalt"),
        "player.mined_blackstone" => Some("minecraft.blackstone"),
        "player.mined_end_stone" => Some("minecraft.end_stone"),
        "player.mined_obsidian" => Some("minecraft.obsidian"),
        _ => None,
    }
}

/// One generated file, keyed by a slash-separated path relative to the pack root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Artifact {
    /// Pack-relative output path.
    pub path: String,
    /// Complete UTF-8 file contents.
    pub contents: String,
}

/// In-memory data pack produced by the backend.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pack {
    /// Data-pack namespace of the root source file.
    pub namespace: String,
    /// All namespaces included in this pack, in source order.
    pub namespaces: Vec<String>,
    /// Generated files in deterministic order.
    pub files: Vec<Artifact>,
    /// Pack-relative path of the root main function file.
    pub entry: String,
}

/// Lowers and renders one validated IR program.
///
/// # Panics
///
/// Panics only for structurally invalid IR that bypassed [`Program::validate`].
/// Callers should call `validate` first; this function does not read files or
/// external state.
#[must_use]
pub fn emit(program: &Program) -> Pack {
    emit_many(std::slice::from_ref(program))
}

/// Lowers and renders all included namespace programs into one data pack.
///
/// `main` is always exported as the namespace entry. Other functions are
/// exported at `namespace:name` only when marked `pub`; private functions live
/// under `namespace:__bs/internal/name`. An empty program list yields an empty
/// pack and is rejected earlier by the analyzer.
#[must_use]
pub fn emit_many(programs: &[Program]) -> Pack {
    let Some(first) = programs.first() else {
        return Pack {
            namespace: String::new(),
            namespaces: Vec::new(),
            files: Vec::new(),
            entry: String::new(),
        };
    };
    let mut files = vec![Artifact {
        path: "pack.mcmeta".to_owned(),
        contents: pack_meta(&first.namespace),
    }];
    let mut namespaces = Vec::new();
    let mut load = Vec::new();
    let mut tick = Vec::new();
    let mut entry = String::new();
    for program in programs {
        namespaces.push(program.namespace.clone());
        if program.namespace == first.namespace {
            entry = function_path(&program.namespace, program.main_function());
        }
        emit_namespace(program, &mut files, &mut load, &mut tick);
    }
    if !load.is_empty() {
        files.push(file(
            "data/minecraft/tags/functions/load.json",
            tag_json(&load),
        ));
    }
    if !tick.is_empty() {
        files.push(file(
            "data/minecraft/tags/functions/tick.json",
            tag_json(&tick),
        ));
    }
    Pack {
        namespace: first.namespace.clone(),
        namespaces,
        files,
        entry,
    }
}

/// Returns whether `ticks` is in the v0.1 wait range.
#[must_use]
pub const fn is_valid_wait(ticks: u32) -> bool {
    ticks >= 1 && ticks <= MAX_TICKS
}

fn emit_namespace(
    program: &Program,
    files: &mut Vec<Artifact>,
    load: &mut Vec<String>,
    tick: &mut Vec<String>,
) {
    NamespaceEmitter {
        program,
        namespace: program.namespace.as_str(),
        files,
        load,
        tick,
    }
    .emit();
}

struct NamespaceEmitter<'a> {
    program: &'a Program,
    namespace: &'a str,
    files: &'a mut Vec<Artifact>,
    load: &'a mut Vec<String>,
    tick: &'a mut Vec<String>,
}

impl NamespaceEmitter<'_> {
    fn emit(&mut self) {
        let namespace = self.namespace;
        let objective = format!("bs.{namespace}.state");
        let vars_objective = format!("bs.{namespace}.vars");
        let main = self.program.main_function();
        let coroutine = main.is_coroutine();
        let has_tick_hooks = self.program.hooks.iter().any(|hook| hook.event == "tick");
        let has_mined_stat_hooks = self
            .program
            .hooks
            .iter()
            .any(|hook| mined_stat_block(&hook.event).is_some());
        let has_stat_hooks = self.program.hooks.iter().any(|hook| hook.event == "stat");
        let has_tick_dispatch = has_tick_hooks || has_mined_stat_hooks || has_stat_hooks;
        let has_hook_vars = self.program.hooks.iter().any(|hook| {
            matches!(hook.event.as_str(), "tick" | "stat")
                || mined_stat_block(&hook.event).is_some()
                || hook.function.local_count > 0
                || hook.function.returns_int
        });
        let has_locals = self
            .program
            .functions
            .iter()
            .any(|function| function.local_count > 0 || function.returns_int)
            || has_hook_vars
            || program_uses_player_health(self.program);
        let has_anchors = self
            .program
            .functions
            .iter()
            .any(|function| function.anchor_count > 0)
            || self
                .program
                .hooks
                .iter()
                .any(|hook| hook.function.anchor_count > 0);
        let functions = self.program.functions.clone();
        for function in &functions {
            let is_main = function.name == "main";
            if is_main && coroutine {
                self.emit_coroutine_main(
                    function,
                    &objective,
                    &vars_objective,
                    has_locals,
                    has_anchors,
                );
            } else {
                self.emit_sync_function(function, &vars_objective);
            }
        }
        let hooks = self.program.hooks.clone();
        for (index, hook) in hooks.iter().enumerate() {
            self.emit_sync_function(&hook.function, &vars_objective);
            self.emit_event_hook(index, hook);
        }
        if has_tick_dispatch {
            let mut lines = Vec::new();
            if coroutine {
                lines.push(format!("function {namespace}:__bs/runtime"));
            }
            for (index, hook) in self.program.hooks.iter().enumerate() {
                if hook.event != "tick" {
                    continue;
                }
                let timer = hook_timer_holder(index);
                let target = function_id(namespace, &hook.function);
                lines.push(format!(
                    "execute if score {timer} {vars_objective} matches 1.. run scoreboard players remove {timer} {vars_objective} 1"
                ));
                lines.push(format!(
                    "execute if score {timer} {vars_objective} matches 0 run function {target}"
                ));
                lines.push(format!(
                    "execute if score {timer} {vars_objective} matches 0 run scoreboard players set {timer} {vars_objective} {}",
                    hook.period
                ));
            }
            self.append_mined_stat_checks(&mut lines, namespace);
            self.files.push(file(
                &format!("data/{namespace}/functions/__bs/tick.mcfunction"),
                lines_to_text(&lines),
            ));
            self.tick.push(format!("{namespace}:__bs/tick"));
        } else if coroutine {
            self.tick.push(format!("{namespace}:__bs/runtime"));
        }
        if (has_locals || has_anchors) && !coroutine {
            let mut init_lines = Vec::new();
            if has_locals {
                init_lines.push(format!("scoreboard objectives add {vars_objective} dummy"));
            }
            init_lines.extend(anchor_cleanup_lines(self.program, namespace));
            init_lines.extend(hook_init_lines(self.program, namespace, &vars_objective));
            self.files.push(file(
                &format!("data/{namespace}/functions/__bs/init.mcfunction"),
                lines_to_text(&init_lines),
            ));
            self.load.push(format!("{namespace}:__bs/init"));
        }
    }

    fn append_mined_stat_checks(&mut self, lines: &mut Vec<String>, namespace: &str) {
        self.append_player_stat_checks(lines, namespace);
        for (index, hook) in self.program.hooks.iter().enumerate() {
            if mined_stat_block(&hook.event).is_none() {
                continue;
            }
            let stat_objective = format!("bs.{namespace}.mine.{index}");
            let prev_objective = format!("bs.{namespace}.mprev.{index}");
            let check = format!("{namespace}:__bs/hooks/{index}_tick");
            let check_lines = vec![
                format!(
                    "scoreboard players operation #delta {prev_objective} = @s {stat_objective}"
                ),
                format!(
                    "scoreboard players operation #delta {prev_objective} -= @s {prev_objective}"
                ),
                format!(
                    "execute if score #delta {prev_objective} matches 1.. run function {}",
                    function_id(namespace, &hook.function)
                ),
                format!("scoreboard players operation @s {prev_objective} = @s {stat_objective}"),
            ];
            self.files.push(file(
                &format!("data/{namespace}/functions/__bs/hooks/{index}_tick.mcfunction"),
                lines_to_text(&check_lines),
            ));
            lines.push(format!("execute as @a run function {check}"));
        }
    }

    fn append_player_stat_checks(&mut self, lines: &mut Vec<String>, namespace: &str) {
        for (index, hook) in self.program.hooks.iter().enumerate() {
            let Some(stat) = &hook.stat else {
                continue;
            };
            let counter_objective = format!("bs.{namespace}.stat.{index}");
            let phase_objective = format!("bs.{namespace}.sstate.{index}");
            let check = format!("{namespace}:__bs/hooks/{index}_stat");
            let handler = function_id(namespace, &hook.function);
            let threshold = stat.threshold;
            let below_threshold = threshold.saturating_sub(1);
            let check_lines = vec![
                format!("scoreboard players add @s {phase_objective} 0"),
                format!(
                    "execute if score @s {phase_objective} matches 0 if score @s {counter_objective} matches {threshold}.. run scoreboard players set @s {phase_objective} 2"
                ),
                format!(
                    "execute if score @s {phase_objective} matches 0 if score @s {counter_objective} matches ..{below_threshold} run scoreboard players set @s {phase_objective} 1"
                ),
                format!(
                    "execute if score @s {phase_objective} matches 1 if score @s {counter_objective} matches {threshold}.. run function {handler}"
                ),
                format!(
                    "execute if score @s {phase_objective} matches 1 if score @s {counter_objective} matches {threshold}.. run scoreboard players set @s {phase_objective} 2"
                ),
            ];
            self.files.push(file(
                &format!("data/{namespace}/functions/__bs/hooks/{index}_stat.mcfunction"),
                lines_to_text(&check_lines),
            ));
            lines.push(format!("execute as @a run function {check}"));
        }
    }

    fn emit_coroutine_main(
        &mut self,
        function: &Function,
        objective: &str,
        vars_objective: &str,
        has_locals: bool,
        has_anchors: bool,
    ) {
        let namespace = self.namespace;
        let mut next_temp = 0_u32;
        let context = BlockContext {
            program: self.program,
            function,
            namespace,
            vars_objective,
            coroutine_main: true,
        };
        let mut main_lines = vec![
            format!("execute unless score #main.state {objective} matches 0 run return 0"),
            format!("scoreboard players set #main.state {objective} -1"),
        ];
        append_operations(
            &mut main_lines,
            self.program,
            function,
            vars_objective,
            &mut next_temp,
            &function.entry().operations,
        );
        append_terminator(
            &mut main_lines,
            function.entry(),
            Some(objective),
            &context,
            &mut next_temp,
        );
        self.files.push(file(
            &function_path(namespace, function),
            lines_to_text(&main_lines),
        ));
        let mut init = init_lines(objective, has_locals.then_some(vars_objective));
        if has_anchors {
            init.extend(anchor_cleanup_lines(self.program, namespace));
        }
        init.extend(hook_init_lines(self.program, namespace, vars_objective));
        self.files.push(file(
            &format!("data/{namespace}/functions/__bs/init.mcfunction"),
            lines_to_text(&init),
        ));
        self.files.push(file(
            &format!("data/{namespace}/functions/__bs/runtime.mcfunction"),
            lines_to_text(&runtime_lines(function, objective, namespace)),
        ));
        for (index, block) in function.blocks.iter().enumerate().skip(1) {
            let mut lines = Vec::new();
            append_loop_exit_guard(&mut lines, function, index, vars_objective);
            append_operations(
                &mut lines,
                self.program,
                function,
                vars_objective,
                &mut next_temp,
                &block.operations,
            );
            append_terminator(&mut lines, block, Some(objective), &context, &mut next_temp);
            self.files.push(file(
                &format!("data/{namespace}/functions/__bs/state/main/{index}.mcfunction"),
                lines_to_text(&lines),
            ));
        }
        self.load.push(format!("{namespace}:__bs/init"));
    }

    fn emit_sync_function(&mut self, function: &Function, vars_objective: &str) {
        let namespace = self.namespace;
        let mut next_temp = 0_u32;
        let context = BlockContext {
            program: self.program,
            function,
            namespace,
            vars_objective,
            coroutine_main: false,
        };
        let mut lines = Vec::new();
        append_operations(
            &mut lines,
            self.program,
            function,
            vars_objective,
            &mut next_temp,
            &function.entry().operations,
        );
        append_terminator(&mut lines, function.entry(), None, &context, &mut next_temp);
        self.files.push(file(
            &function_path(namespace, function),
            lines_to_text(&lines),
        ));
        for (index, block) in function.blocks.iter().enumerate().skip(1) {
            let mut lines = Vec::new();
            append_loop_exit_guard(&mut lines, function, index, vars_objective);
            append_operations(
                &mut lines,
                self.program,
                function,
                vars_objective,
                &mut next_temp,
                &block.operations,
            );
            append_terminator(&mut lines, block, None, &context, &mut next_temp);
            self.files.push(file(
                &block_path(namespace, &function.name, index),
                lines_to_text(&lines),
            ));
        }
    }

    fn emit_event_hook(&mut self, index: usize, hook: &ir::Hook) {
        if hook.event == "player.target_hit" {
            self.emit_target_hit_hook(index, hook);
            return;
        }
        if hook.event == "block.bee_nest_destroyed" {
            self.emit_bee_nest_hook(index, hook);
            return;
        }
        let Some((trigger, requires_location)) = (match hook.event.as_str() {
            "player.hurt" => Some(("minecraft:entity_hurt_player", false)),
            "player.hurt_entity" => Some(("minecraft:player_hurt_entity", false)),
            "player.kill_entity" => Some(("minecraft:player_killed_entity", false)),
            "block.place" => Some(("minecraft:placed_block", true)),
            "block.interact" => Some(("minecraft:item_used_on_block", true)),
            "entity.interact" => Some(("minecraft:player_interacted_with_entity", false)),
            "item.consume" => Some(("minecraft:consume_item", false)),
            "player.using_item" => Some(("minecraft:using_item", false)),
            "player.tame_entity" => Some(("minecraft:tame_animal", false)),
            "player.start_riding" => Some(("minecraft:started_riding", false)),
            "player.shot_crossbow" => Some(("minecraft:shot_crossbow", false)),
            "player.inventory_changed" => Some(("minecraft:inventory_changed", false)),
            "player.changed_dimension" => Some(("minecraft:changed_dimension", false)),
            "player.item_damaged" => Some(("minecraft:item_durability_changed", false)),
            "player.used_totem" => Some(("minecraft:used_totem", false)),
            "player.filled_bucket" => Some(("minecraft:filled_bucket", false)),
            "player.effects_changed" => Some(("minecraft:effects_changed", false)),
            "player.used_ender_eye" => Some(("minecraft:used_ender_eye", false)),
            "block.bee_nest_destroyed" => Some(("minecraft:bee_nest_destroyed", false)),
            "player.fall_from_height" => Some(("minecraft:fall_from_height", false)),
            "player.bred_animals" => Some(("minecraft:bred_animals", false)),
            "player.slept_in_bed" => Some(("minecraft:slept_in_bed", false)),
            "player.traded_with_villager" => Some(("minecraft:villager_trade", false)),
            "player.enchanted_item" => Some(("minecraft:enchanted_item", false)),
            "player.brewed_potion" => Some(("minecraft:brewed_potion", false)),
            "player.target_hit" => Some(("minecraft:target_hit", false)),
            "player.constructed_beacon" => Some(("minecraft:construct_beacon", false)),
            "player.levitation" => Some(("minecraft:levitation", false)),
            "player.channeled_lightning" => Some(("minecraft:channeled_lightning", false)),
            "player.ride_entity_in_lava" => Some(("minecraft:ride_entity_in_lava", false)),
            "player.lightning_strike" => Some(("minecraft:lightning_strike", false)),
            _ => None,
        }) else {
            return;
        };
        let namespace = self.namespace;
        let dispatch_id = format!("{namespace}:__bs/hooks/{index}");
        let handler = function_id(namespace, &hook.function);
        let dispatch = format!("advancement revoke @s only {dispatch_id}\nfunction {handler}\n");
        self.files.push(file(
            &format!("data/{namespace}/functions/__bs/hooks/{index}.mcfunction"),
            dispatch,
        ));
        let criteria = if requires_location {
            format!(
                "{{\"trigger\":\"{trigger}\",\"conditions\":{{\"location\":[{{\"condition\":\"minecraft:location_check\",\"predicate\":{{}}}}]}}}}"
            )
        } else {
            format!("{{\"trigger\":\"{trigger}\"}}")
        };
        let advancement = format!(
            "{{\"criteria\":{{\"event\":{criteria}}},\"rewards\":{{\"function\":{}}}}}\n",
            json_string(&dispatch_id)
        );
        self.files.push(file(
            &format!("data/{namespace}/advancements/__bs/hooks/{index}.json"),
            advancement,
        ));
    }

    fn emit_target_hit_hook(&mut self, index: usize, hook: &ir::Hook) {
        let namespace = self.namespace;
        let vars_objective = format!("bs.{namespace}.vars");
        for power in 1..=15_i32 {
            let dispatch = format!("{namespace}:__bs/hooks/{index}_{power}");
            let mut lines = vec![format!("advancement revoke @s only {dispatch}")];
            if let Some(slot) = hook.payload_slot {
                lines.push(format!(
                    "scoreboard players set {} {vars_objective} {power}",
                    local_holder(&hook.function.name, slot)
                ));
            }
            lines.push(format!(
                "function {}",
                function_id(namespace, &hook.function)
            ));
            self.files.push(file(
                &format!("data/{namespace}/functions/__bs/hooks/{index}_{power}.mcfunction"),
                lines_to_text(&lines),
            ));
            let advancement = format!(
                "{{\"criteria\":{{\"event\":{{\"trigger\":\"minecraft:target_hit\",\"conditions\":{{\"signal_strength\":{power}}}}}}},\"rewards\":{{\"function\":{}}}}}\n",
                json_string(&dispatch)
            );
            self.files.push(file(
                &format!("data/{namespace}/advancements/__bs/hooks/{index}_{power}.json"),
                advancement,
            ));
        }
    }

    fn emit_bee_nest_hook(&mut self, index: usize, hook: &ir::Hook) {
        let namespace = self.namespace;
        let vars_objective = format!("bs.{namespace}.vars");
        for bees in 1..=3_i32 {
            let dispatch = format!("{namespace}:__bs/hooks/{index}_{bees}");
            let mut lines = vec![format!("advancement revoke @s only {dispatch}")];
            if let Some(slot) = hook.payload_slot {
                lines.push(format!(
                    "scoreboard players set {} {vars_objective} {bees}",
                    local_holder(&hook.function.name, slot)
                ));
            }
            lines.push(format!(
                "function {}",
                function_id(namespace, &hook.function)
            ));
            self.files.push(file(
                &format!("data/{namespace}/functions/__bs/hooks/{index}_{bees}.mcfunction"),
                lines_to_text(&lines),
            ));
            let advancement = format!(
                "{{\"criteria\":{{\"event\":{{\"trigger\":\"minecraft:bee_nest_destroyed\",\"conditions\":{{\"num_bees_inside\":{bees}}}}}}},\"rewards\":{{\"function\":{}}}}}\n",
                json_string(&dispatch)
            );
            self.files.push(file(
                &format!("data/{namespace}/advancements/__bs/hooks/{index}_{bees}.json"),
                advancement,
            ));
        }
    }
}

/// Pack-relative path of a function file.
fn function_path(namespace: &str, function: &Function) -> String {
    let name = if function.name == "main" || function.public {
        function.name.clone()
    } else {
        format!("__bs/internal/{}", function.name)
    };
    format!("data/{namespace}/functions/{name}.mcfunction")
}

/// Minecraft function id of a function.
fn function_id(namespace: &str, function: &Function) -> String {
    let name = if function.name == "main" || function.public {
        function.name.clone()
    } else {
        format!("__bs/internal/{}", function.name)
    };
    format!("{namespace}:{name}")
}

fn pack_meta(namespace: &str) -> String {
    format!(
        "{{\n  \"pack\": {{\n    \"pack_format\": {PACK_FORMAT},\n    \"description\": \"{PACK_DESCRIPTION}: {namespace}\"\n  }}\n}}\n"
    )
}

fn tag_json(values: &[String]) -> String {
    let values = values
        .iter()
        .map(|value| format!("\"{value}\""))
        .collect::<Vec<_>>()
        .join(",");
    format!("{{\"values\":[{values}]}}\n")
}

fn file(path: &str, contents: String) -> Artifact {
    Artifact {
        path: path.to_owned(),
        contents,
    }
}

fn lines_to_text(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

fn init_lines(objective: &str, vars_objective: Option<&str>) -> Vec<String> {
    let mut lines = vec![
        format!("scoreboard objectives add {objective} dummy"),
        format!("scoreboard players set #main.state {objective} 0"),
        format!("scoreboard players set #main.due {objective} 0"),
    ];
    if let Some(vars_objective) = vars_objective {
        lines.push(format!("scoreboard objectives add {vars_objective} dummy"));
    }
    lines
}

fn runtime_lines(main: &Function, objective: &str, namespace: &str) -> Vec<String> {
    let mut lines = vec![format!(
        "execute store result score #bs.now {objective} run time query gametime"
    )];
    let resume_targets: BTreeSet<usize> = main
        .blocks
        .iter()
        .filter_map(|block| match &block.terminator {
            Terminator::Suspend { next, .. } => Some(*next),
            _ => None,
        })
        .collect();
    for index in resume_targets {
        lines.push(format!(
            "execute if score #main.state {objective} matches {index} if score #main.due {objective} <= #bs.now {objective} run function {namespace}:__bs/state/main/{index}"
        ));
    }
    lines
}

fn anchor_tag(namespace: &str, function: &str, slot: u32) -> String {
    format!("bs.{namespace}.{function}.a{slot}")
}

fn anchor_selector(tag: &str) -> String {
    format!("@e[type=minecraft:marker,tag={tag},limit=1]")
}

fn anchor_cleanup_lines(program: &Program, namespace: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for function in &program.functions {
        for slot in 0..function.anchor_count {
            let tag = anchor_tag(namespace, &function.name, slot);
            lines.push(format!("kill {}", anchor_selector(&tag)));
        }
    }
    for hook in &program.hooks {
        for slot in 0..hook.function.anchor_count {
            let tag = anchor_tag(namespace, &hook.function.name, slot);
            lines.push(format!("kill {}", anchor_selector(&tag)));
        }
    }
    lines
}

fn uses_player_health(expression: &AnalyzedIntExpr) -> bool {
    match expression {
        AnalyzedIntExpr::PlayerHealth
        | AnalyzedIntExpr::PlayerY
        | AnalyzedIntExpr::AllayDuplicationCooldown { .. }
        | AnalyzedIntExpr::VillagerRestocksToday { .. }
        | AnalyzedIntExpr::EntityNbtInt { .. } => true,
        AnalyzedIntExpr::Literal(_)
        | AnalyzedIntExpr::Local(_)
        | AnalyzedIntExpr::Gossip { .. }
        | AnalyzedIntExpr::EnchantingPower { .. }
        | AnalyzedIntExpr::BeaconLevel { .. }
        | AnalyzedIntExpr::StorageSignal { .. } => false,
        AnalyzedIntExpr::VillagerLevel(inner)
        | AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::EffectInterval {
            amplifier: inner, ..
        }
        | AnalyzedIntExpr::TotalXpForLevel(inner)
        | AnalyzedIntExpr::XpDroppedOnDeath(inner)
        | AnalyzedIntExpr::InstantEffectDelta {
            amplifier: inner, ..
        }
        | AnalyzedIntExpr::AnvilPriorWorkPenalty(inner)
        | AnalyzedIntExpr::WeightedPlateSignal { count: inner, .. }
        | AnalyzedIntExpr::RequiredSlots { amount: inner, .. }
        | AnalyzedIntExpr::NaturalRegenInterval {
            food_level: inner, ..
        }
        | AnalyzedIntExpr::LlamaStorageSlots(inner)
        | AnalyzedIntExpr::MapScaleSpan(inner)
        | AnalyzedIntExpr::BlazePowderNeeded(inner)
        | AnalyzedIntExpr::MendingXpCost(inner)
        | AnalyzedIntExpr::MoonPhase(inner)
        | AnalyzedIntExpr::NetherScaledCoordinate {
            coordinate: inner, ..
        } => uses_player_health(inner),
        AnalyzedIntExpr::SleepersNeeded {
            player_count,
            percentage,
        } => uses_player_health(player_count) || uses_player_health(percentage),
        AnalyzedIntExpr::GrindstoneDurability {
            max_damage,
            remaining_a,
            remaining_b,
        }
        | AnalyzedIntExpr::AnvilMaterialRepair {
            max_damage,
            damage: remaining_a,
            materials: remaining_b,
        } => {
            uses_player_health(max_damage)
                || uses_player_health(remaining_a)
                || uses_player_health(remaining_b)
        }
        AnalyzedIntExpr::Binary { left, right, .. } => {
            uses_player_health(left) || uses_player_health(right)
        }
        AnalyzedIntExpr::Call { arguments, .. } => arguments.iter().any(uses_player_health),
    }
}

fn condition_uses_player_health(condition: &AnalyzedCondition) -> bool {
    match condition {
        AnalyzedCondition::Bool(_) => false,
        AnalyzedCondition::Compare { left, right, .. } => {
            uses_player_health(left) || uses_player_health(right)
        }
    }
}

fn function_uses_player_health(function: &Function) -> bool {
    function.blocks.iter().any(|block| {
        let operation_uses_health = block.operations.iter().any(|operation| match operation {
            Operation::Call { arguments, .. } => arguments.iter().any(uses_player_health),
            Operation::Let { value, .. } | Operation::Assign { value, .. } => {
                uses_player_health(value)
            }
            Operation::TellrawParts { parts, .. } => parts.iter().any(|part| match part {
                AnalyzedTextPart::Text(_) => false,
                AnalyzedTextPart::Score(value) => uses_player_health(value),
            }),
            _ => false,
        });
        let terminator_uses_health = match &block.terminator {
            Terminator::Branch { condition, .. } | Terminator::LoopBranch { condition, .. } => {
                condition_uses_player_health(condition)
            }
            Terminator::ReturnValue { value } => uses_player_health(value),
            _ => false,
        };
        operation_uses_health || terminator_uses_health
    })
}

fn program_uses_player_health(program: &Program) -> bool {
    program
        .functions
        .iter()
        .chain(program.hooks.iter().map(|hook| &hook.function))
        .any(function_uses_player_health)
}

fn hook_timer_holder(index: usize) -> String {
    format!("#__bs_hook_{index}.timer")
}

fn hook_init_lines(program: &Program, namespace: &str, vars_objective: &str) -> Vec<String> {
    let mut lines = Vec::new();
    for (index, hook) in program.hooks.iter().enumerate() {
        for state in &hook.states {
            lines.push(format!(
                "scoreboard players set {} {vars_objective} {}",
                local_holder(&hook.function.name, state.slot),
                state.initial
            ));
        }
        if hook.event == "tick" {
            lines.push(format!(
                "scoreboard players set {} {vars_objective} 0",
                hook_timer_holder(index)
            ));
        }
        if let Some(stat) = &hook.stat {
            let criterion = stat.stat_id.split_once(':').map_or_else(
                || stat.stat_id.clone(),
                |(namespace, path)| format!("minecraft.custom:{namespace}.{path}"),
            );
            lines.push(format!(
                "scoreboard objectives add bs.{namespace}.stat.{index} {criterion}"
            ));
            lines.push(format!(
                "scoreboard objectives add bs.{namespace}.sstate.{index} dummy"
            ));
            lines.push(format!(
                "scoreboard players reset * bs.{namespace}.sstate.{index}"
            ));
        }
        if let Some(block) = mined_stat_block(&hook.event) {
            lines.push(format!(
                "scoreboard objectives add bs.{namespace}.mine.{index} minecraft.mined:{block}"
            ));
            lines.push(format!(
                "scoreboard objectives add bs.{namespace}.mprev.{index} dummy"
            ));
        }
    }
    lines
}

#[allow(clippy::too_many_lines)]
fn append_operations(
    lines: &mut Vec<String>,
    program: &Program,
    function: &Function,
    vars_objective: &str,
    next_temp: &mut u32,
    operations: &[Operation],
) {
    for operation in operations {
        match operation {
            Operation::Tellraw { selector, text } => {
                lines.push(format!(
                    "tellraw {selector} {{\"text\":{}}}",
                    json_string(text)
                ));
            }
            Operation::TellrawParts { selector, parts } => {
                append_tellraw_parts(
                    lines,
                    program,
                    &function.name,
                    vars_objective,
                    next_temp,
                    selector,
                    parts,
                );
            }
            Operation::Raw { command } => lines.push(command.clone()),
            Operation::FillRelative { from, to, block } => {
                lines.push(format!(
                    "fill {} {} {} {} {} {} {block}",
                    relative_coordinate(from[0]),
                    relative_coordinate(from[1]),
                    relative_coordinate(from[2]),
                    relative_coordinate(to[0]),
                    relative_coordinate(to[1]),
                    relative_coordinate(to[2]),
                ));
            }
            Operation::Translate { offset } => {
                lines.push(format!(
                    "tp @s {} {} {}",
                    relative_coordinate(offset[0]),
                    relative_coordinate(offset[1]),
                    relative_coordinate(offset[2]),
                ));
            }
            Operation::Call {
                function: callee,
                arguments,
            } => {
                append_call_operation(
                    lines,
                    program,
                    &function.name,
                    vars_objective,
                    next_temp,
                    callee,
                    arguments,
                );
            }
            Operation::ExecuteBlock {
                selector,
                position,
                at_anchor,
                at_selector,
                function: callee,
            } => append_execute_block(
                lines,
                program,
                function,
                selector.as_deref(),
                *position,
                *at_anchor,
                at_selector.as_deref(),
                callee,
            ),
            Operation::Let { slot, value } | Operation::Assign { slot, value } => {
                let operand = emit_int_expression(
                    lines,
                    program,
                    value,
                    &function.name,
                    vars_objective,
                    next_temp,
                );
                assign_local(lines, &function.name, *slot, operand, vars_objective);
            }
            Operation::ResetLoopCounter { slot, limit } => {
                assign_local(
                    lines,
                    &function.name,
                    *slot,
                    Operand::Literal(i32::try_from(*limit).unwrap_or(i32::MAX)),
                    vars_objective,
                );
            }
            Operation::DecrementLoopCounter { slot } => {
                lines.push(format!(
                    "scoreboard players remove {} {vars_objective} 1",
                    local_holder(&function.name, *slot)
                ));
            }
            Operation::AnchorSpawn {
                slot,
                position: [x, y, z],
            } => {
                let tag = anchor_tag(&program.namespace, &function.name, *slot);
                lines.push(format!("kill {}", anchor_selector(&tag)));
                lines.push(format!(
                    "summon minecraft:marker {x} {y} {z} {{Tags:[\"{tag}\"]}}"
                ));
            }
            Operation::AnchorDestroy { slot } => {
                let tag = anchor_tag(&program.namespace, &function.name, *slot);
                lines.push(format!("kill {}", anchor_selector(&tag)));
            }
        }
    }
}

fn append_call_operation(
    lines: &mut Vec<String>,
    program: &Program,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
    callee: &str,
    arguments: &[AnalyzedIntExpr],
) {
    let Some(target) = program
        .functions
        .iter()
        .find(|candidate| candidate.name == callee)
    else {
        return;
    };
    let operands = arguments
        .iter()
        .map(|argument| {
            emit_int_expression(
                lines,
                program,
                argument,
                function,
                vars_objective,
                next_temp,
            )
        })
        .collect::<Vec<_>>();
    assign_call_arguments(lines, &target.name, operands, vars_objective);
    lines.push(format!(
        "function {}",
        function_id(&program.namespace, target)
    ));
}

#[allow(clippy::too_many_arguments)]
fn append_execute_block(
    lines: &mut Vec<String>,
    program: &Program,
    function: &Function,
    selector: Option<&str>,
    position: Option<[i32; 3]>,
    at_anchor: Option<u32>,
    at_selector: Option<&str>,
    callee: &str,
) {
    let Some(target) = program
        .functions
        .iter()
        .find(|candidate| candidate.name == callee)
    else {
        return;
    };
    let target_id = function_id(&program.namespace, target);
    if selector.is_none() && position.is_none() && at_anchor.is_none() && at_selector.is_none() {
        lines.push(format!("function {target_id}"));
        return;
    }
    let mut prefix = String::from("execute");
    if let Some(selector) = selector {
        let _ = write!(prefix, " as {selector}");
    }
    if let Some([x, y, z]) = position {
        let _ = write!(prefix, " positioned {x} {y} {z}");
    }
    if let Some(slot) = at_anchor {
        let tag = anchor_tag(&program.namespace, &function.name, slot);
        let _ = write!(prefix, " at {}", anchor_selector(&tag));
    }
    if let Some(at_selector) = at_selector {
        let _ = write!(prefix, " at {at_selector}");
    }
    lines.push(format!("{prefix} run function {target_id}"));
}

fn relative_coordinate(value: i32) -> String {
    if value == 0 {
        "~".to_owned()
    } else {
        format!("~{value}")
    }
}

enum Operand {
    Literal(i32),
    Holder(String),
}

fn append_tellraw_parts(
    lines: &mut Vec<String>,
    program: &Program,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
    selector: &str,
    parts: &[AnalyzedTextPart],
) {
    let mut components = Vec::new();
    for part in parts {
        match part {
            AnalyzedTextPart::Text(text) => {
                components.push(format!("{{\"text\":{}}}", json_string(text)));
            }
            AnalyzedTextPart::Score(expression) => {
                let operand = emit_int_expression(
                    lines,
                    program,
                    expression,
                    function,
                    vars_objective,
                    next_temp,
                );
                match operand {
                    Operand::Holder(holder) => components.push(format!(
                        "{{\"score\":{{\"name\":{},\"objective\":{}}}}}",
                        json_string(&holder),
                        json_string(vars_objective)
                    )),
                    Operand::Literal(value) => {
                        components
                            .push(format!("{{\"text\":{}}}", json_string(&value.to_string())));
                    }
                }
            }
        }
    }
    lines.push(format!("tellraw {selector} [{}]", components.join(",")));
}

// The explicit per-expression arms are kept together for readability.
#[allow(clippy::too_many_lines)]
fn emit_int_expression(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    match expression {
        AnalyzedIntExpr::Literal(value) => Operand::Literal(*value),
        AnalyzedIntExpr::Local(slot) => Operand::Holder(local_holder(function, *slot)),
        AnalyzedIntExpr::PlayerHealth | AnalyzedIntExpr::PlayerY => {
            let path = if matches!(expression, AnalyzedIntExpr::PlayerHealth) {
                "Health"
            } else {
                "Pos[1]"
            };
            emit_player_snapshot(lines, path, function, objective, next_temp)
        }
        AnalyzedIntExpr::Gossip {
            villager,
            player,
            kind,
        } => emit_gossip_query(
            lines,
            &GossipEmitContext {
                namespace: &program.namespace,
                function,
                objective,
            },
            villager,
            player,
            *kind,
            next_temp,
        ),
        AnalyzedIntExpr::EntityNbtInt { path } => {
            emit_entity_nbt_int(lines, path, function, objective, next_temp)
        }
        AnalyzedIntExpr::AllayDuplicationCooldown { selector } => {
            emit_allay_duplication_cooldown(lines, selector, function, objective, next_temp)
        }
        AnalyzedIntExpr::VillagerRestocksToday { selector } => {
            emit_villager_restocks_today(lines, selector, function, objective, next_temp)
        }
        AnalyzedIntExpr::EnchantingPower { x, y, z } => {
            emit_enchanting_power(lines, *x, *y, *z, function, objective, next_temp)
        }
        AnalyzedIntExpr::BeaconLevel { x, y, z } => {
            emit_beacon_level(lines, *x, *y, *z, function, objective, next_temp)
        }
        AnalyzedIntExpr::StorageSignal { x, y, z } => {
            emit_storage_signal(lines, *x, *y, *z, function, objective, next_temp)
        }
        AnalyzedIntExpr::VillagerLevel(xp) => {
            emit_villager_level(lines, program, xp, function, objective, next_temp)
        }
        AnalyzedIntExpr::EffectInterval { base, amplifier } => emit_effect_interval(
            lines, *base, amplifier, program, function, objective, next_temp,
        ),
        AnalyzedIntExpr::TotalXpForLevel(level) => {
            emit_total_xp_for_level(lines, program, level, function, objective, next_temp)
        }
        AnalyzedIntExpr::XpDroppedOnDeath(level) => {
            emit_xp_dropped_on_death(lines, program, level, function, objective, next_temp)
        }
        AnalyzedIntExpr::InstantEffectDelta {
            signed_base,
            amplifier,
        } => emit_instant_effect_delta(
            lines,
            *signed_base,
            amplifier,
            program,
            function,
            objective,
            next_temp,
        ),
        AnalyzedIntExpr::AnvilPriorWorkPenalty(operations) => emit_anvil_prior_work_penalty(
            lines, program, operations, function, objective, next_temp,
        ),
        AnalyzedIntExpr::GrindstoneDurability {
            max_damage,
            remaining_a,
            remaining_b,
        } => emit_grindstone_durability(
            lines,
            program,
            [max_damage, remaining_a, remaining_b],
            function,
            objective,
            next_temp,
        ),
        AnalyzedIntExpr::AnvilMaterialRepair {
            max_damage,
            damage,
            materials,
        } => emit_anvil_material_repair(
            lines,
            program,
            [max_damage, damage, materials],
            function,
            objective,
            next_temp,
        ),
        AnalyzedIntExpr::WeightedPlateSignal { count, heavy } => emit_weighted_plate_signal(
            lines, program, count, *heavy, function, objective, next_temp,
        ),
        AnalyzedIntExpr::RequiredSlots { stack, amount } => emit_required_slots(
            lines, program, *stack, amount, function, objective, next_temp,
        ),
        AnalyzedIntExpr::NaturalRegenInterval {
            has_saturation,
            food_level,
            ..
        } => emit_natural_regen_interval(
            lines,
            program,
            food_level,
            *has_saturation,
            function,
            objective,
            next_temp,
        ),
        AnalyzedIntExpr::LlamaStorageSlots(strength) => {
            emit_llama_storage_slots(lines, program, strength, function, objective, next_temp)
        }
        AnalyzedIntExpr::MapScaleSpan(scale) => {
            emit_map_scale_span(lines, program, scale, function, objective, next_temp)
        }
        AnalyzedIntExpr::BlazePowderNeeded(brew_rounds) => {
            emit_blaze_powder_needed(lines, program, brew_rounds, function, objective, next_temp)
        }
        AnalyzedIntExpr::MendingXpCost(durability_missing) => emit_mending_xp_cost(
            lines,
            program,
            durability_missing,
            function,
            objective,
            next_temp,
        ),
        AnalyzedIntExpr::MoonPhase(day_index) => {
            emit_moon_phase(lines, program, day_index, function, objective, next_temp)
        }
        AnalyzedIntExpr::NetherScaledCoordinate {
            coordinate,
            to_nether,
        } => emit_nether_scaled_coordinate(
            lines, program, coordinate, *to_nether, function, objective, next_temp,
        ),
        AnalyzedIntExpr::SleepersNeeded {
            player_count,
            percentage,
        } => emit_sleepers_needed(
            lines,
            program,
            player_count,
            percentage,
            function,
            objective,
            next_temp,
        ),
        AnalyzedIntExpr::Neg(inner) => {
            let inner = emit_int_expression(lines, program, inner, function, objective, next_temp);
            let source = materialize(lines, inner, function, objective, next_temp);
            let destination = allocate_temp(next_temp, function);
            lines.push(format!(
                "scoreboard players set {destination} {objective} 0"
            ));
            lines.push(format!(
                "scoreboard players operation {destination} {objective} -= {source} {objective}"
            ));
            Operand::Holder(destination)
        }
        AnalyzedIntExpr::Binary { op, left, right } => {
            let left = emit_int_expression(lines, program, left, function, objective, next_temp);
            let right = emit_int_expression(lines, program, right, function, objective, next_temp);
            let left = materialize(lines, left, function, objective, next_temp);
            let right = materialize(lines, right, function, objective, next_temp);
            let destination = allocate_temp(next_temp, function);
            lines.push(format!(
                "scoreboard players operation {destination} {objective} = {left} {objective}"
            ));
            match op {
                IntOp::Add => lines.push(format!(
                    "scoreboard players operation {destination} {objective} += {right} {objective}"
                )),
                IntOp::Sub => lines.push(format!(
                    "scoreboard players operation {destination} {objective} -= {right} {objective}"
                )),
                IntOp::Mul => lines.push(format!(
                    "scoreboard players operation {destination} {objective} *= {right} {objective}"
                )),
                IntOp::Div | IntOp::Rem => {
                    let symbol = if *op == IntOp::Div { "/=" } else { "%=" };
                    lines.push(format!(
                        "execute if score {right} {objective} matches 0 run scoreboard players set {destination} {objective} 0"
                    ));
                    lines.push(format!(
                        "execute unless score {right} {objective} matches 0 run scoreboard players operation {destination} {objective} {symbol} {right} {objective}"
                    ));
                }
            }
            Operand::Holder(destination)
        }
        AnalyzedIntExpr::Call {
            function: callee,
            arguments,
            ..
        } => emit_user_call(
            lines, program, callee, arguments, function, objective, next_temp,
        ),
    }
}

fn emit_user_call(
    lines: &mut Vec<String>,
    program: &Program,
    callee: &str,
    arguments: &[AnalyzedIntExpr],
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let Some(target) = program
        .functions
        .iter()
        .find(|candidate| candidate.name == callee)
    else {
        return Operand::Literal(0);
    };
    let operands = arguments
        .iter()
        .map(|argument| {
            emit_int_expression(lines, program, argument, function, objective, next_temp)
        })
        .collect::<Vec<_>>();
    assign_call_arguments(lines, &target.name, operands, objective);
    lines.push(format!(
        "function {}",
        function_id(&program.namespace, target)
    ));
    let result = result_holder(&target.name);
    let destination = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {destination} {objective} = {result} {objective}"
    ));
    Operand::Holder(destination)
}

fn emit_enchanting_power(
    lines: &mut Vec<String>,
    x: i32,
    y: i32,
    z: i32,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    for dy in 0..=1_i32 {
        for dx in -2..=2_i32 {
            for dz in -2..=2_i32 {
                if dx.abs() != 2 && dz.abs() != 2 {
                    continue;
                }
                let shelf_x = x.saturating_add(dx);
                let shelf_y = y.saturating_add(dy);
                let shelf_z = z.saturating_add(dz);
                lines.push(format!(
                    "execute if block {shelf_x} {shelf_y} {shelf_z} minecraft:bookshelf run scoreboard players add {result} {objective} 1"
                ));
            }
        }
    }
    lines.push(format!(
        "execute unless block {x} {y} {z} minecraft:enchanting_table run scoreboard players set {result} {objective} 0"
    ));
    lines.push(format!(
        "execute if score {result} {objective} matches 16.. run scoreboard players set {result} {objective} 15"
    ));
    Operand::Holder(result)
}

fn emit_beacon_level(
    lines: &mut Vec<String>,
    x: i32,
    y: i32,
    z: i32,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    let flag = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    for depth in 1..=4_i32 {
        lines.push(format!("scoreboard players set {flag} {objective} 1"));
        let layer_y = y.saturating_sub(depth);
        for dx in -depth..=depth {
            for dz in -depth..=depth {
                let bx = x.saturating_add(dx);
                let bz = z.saturating_add(dz);
                lines.push(format!(
                    "execute unless block {bx} {layer_y} {bz} minecraft:iron_block unless block {bx} {layer_y} {bz} minecraft:gold_block unless block {bx} {layer_y} {bz} minecraft:diamond_block unless block {bx} {layer_y} {bz} minecraft:emerald_block unless block {bx} {layer_y} {bz} minecraft:netherite_block run scoreboard players set {flag} {objective} 0"
                ));
            }
        }
        lines.push(format!(
            "execute if score {flag} {objective} matches 1 if score {result} {objective} matches {} run scoreboard players set {result} {objective} {depth}",
            depth - 1
        ));
    }
    lines.push(format!(
        "execute unless block {x} {y} {z} minecraft:beacon run scoreboard players set {result} {objective} 0"
    ));
    Operand::Holder(result)
}

fn emit_sleepers_needed(
    lines: &mut Vec<String>,
    program: &Program,
    player_count: &AnalyzedIntExpr,
    percentage: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let player_count =
        emit_int_expression(lines, program, player_count, function, objective, next_temp);
    let player_count = materialize(lines, player_count, function, objective, next_temp);
    let percentage =
        emit_int_expression(lines, program, percentage, function, objective, next_temp);
    let percentage = materialize(lines, percentage, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    let constant = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {result} {objective} = {player_count} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {result} {objective} *= {percentage} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 99"));
    lines.push(format!(
        "scoreboard players operation {result} {objective} += {constant} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 100"));
    lines.push(format!(
        "scoreboard players operation {result} {objective} /= {constant} {objective}"
    ));
    lines.push(format!(
        "execute unless score {player_count} {objective} matches 0.. run scoreboard players set {result} {objective} -1"
    ));
    lines.push(format!(
        "execute unless score {percentage} {objective} matches 1..100 run scoreboard players set {result} {objective} -1"
    ));
    lines.push(format!(
        "execute if score {result} {objective} matches ..-1 run tellraw @a {{\"text\":\"sleepers_needed: player_count must be nonnegative and sleeping_percentage in 1..100\"}}"
    ));
    Operand::Holder(result)
}

fn emit_nether_scaled_coordinate(
    lines: &mut Vec<String>,
    program: &Program,
    coordinate: &AnalyzedIntExpr,
    to_nether: bool,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let coordinate =
        emit_int_expression(lines, program, coordinate, function, objective, next_temp);
    let coordinate = materialize(lines, coordinate, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    let constant = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {result} {objective} = {coordinate} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 8"));
    if to_nether {
        lines.push(format!(
            "execute if score {coordinate} {objective} matches ..-1 run scoreboard players remove {result} {objective} 7"
        ));
        lines.push(format!(
            "scoreboard players operation {result} {objective} /= {constant} {objective}"
        ));
    } else {
        lines.push(format!(
            "scoreboard players operation {result} {objective} *= {constant} {objective}"
        ));
    }
    Operand::Holder(result)
}

fn emit_blaze_powder_needed(
    lines: &mut Vec<String>,
    program: &Program,
    brew_rounds: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let brew_rounds =
        emit_int_expression(lines, program, brew_rounds, function, objective, next_temp);
    let brew_rounds = materialize(lines, brew_rounds, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    let constant = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {result} {objective} = {brew_rounds} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 19"));
    lines.push(format!(
        "scoreboard players operation {result} {objective} += {constant} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 20"));
    lines.push(format!(
        "scoreboard players operation {result} {objective} /= {constant} {objective}"
    ));
    lines.push(format!(
        "execute if score {brew_rounds} {objective} matches ..-1 run scoreboard players set {result} {objective} -1"
    ));
    lines.push(format!(
        "execute if score {brew_rounds} {objective} matches ..-1 run tellraw @a {{\"text\":\"blaze_powder_needed requires nonnegative brew_rounds\"}}"
    ));
    Operand::Holder(result)
}

fn emit_mending_xp_cost(
    lines: &mut Vec<String>,
    program: &Program,
    durability_missing: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let durability_missing = emit_int_expression(
        lines,
        program,
        durability_missing,
        function,
        objective,
        next_temp,
    );
    let durability_missing = materialize(lines, durability_missing, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    let constant = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {result} {objective} = {durability_missing} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 1"));
    lines.push(format!(
        "scoreboard players operation {result} {objective} += {constant} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 2"));
    lines.push(format!(
        "scoreboard players operation {result} {objective} /= {constant} {objective}"
    ));
    lines.push(format!(
        "execute if score {durability_missing} {objective} matches ..-1 run scoreboard players set {result} {objective} -1"
    ));
    lines.push(format!(
        "execute if score {durability_missing} {objective} matches ..-1 run tellraw @a {{\"text\":\"mending_xp_cost requires nonnegative durability_missing\"}}"
    ));
    Operand::Holder(result)
}

fn emit_moon_phase(
    lines: &mut Vec<String>,
    program: &Program,
    day_index: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let day_index = emit_int_expression(lines, program, day_index, function, objective, next_temp);
    let day_index = materialize(lines, day_index, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    let quotient = allocate_temp(next_temp, function);
    let constant = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {result} {objective} = {day_index} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {quotient} {objective} = {result} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 8"));
    lines.push(format!(
        "scoreboard players operation {quotient} {objective} /= {constant} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {quotient} {objective} *= {constant} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {result} {objective} -= {quotient} {objective}"
    ));
    lines.push(format!(
        "execute if score {day_index} {objective} matches ..-1 run scoreboard players set {result} {objective} -1"
    ));
    lines.push(format!(
        "execute if score {day_index} {objective} matches ..-1 run tellraw @a {{\"text\":\"moon_phase requires nonnegative day_index\"}}"
    ));
    Operand::Holder(result)
}

fn emit_map_scale_span(
    lines: &mut Vec<String>,
    program: &Program,
    scale: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let scale = emit_int_expression(lines, program, scale, function, objective, next_temp);
    let scale = materialize(lines, scale, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} -1"));
    for (level, span) in [(0, 128), (1, 256), (2, 512), (3, 1024), (4, 2048)] {
        lines.push(format!(
            "execute if score {scale} {objective} matches {level} run scoreboard players set {result} {objective} {span}"
        ));
    }
    lines.push(format!(
        "execute unless score {result} {objective} matches 0.. run tellraw @a {{\"text\":\"map_scale_span: scale must be in 0..4\"}}"
    ));
    Operand::Holder(result)
}

fn emit_llama_storage_slots(
    lines: &mut Vec<String>,
    program: &Program,
    strength: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let strength = emit_int_expression(lines, program, strength, function, objective, next_temp);
    let strength = materialize(lines, strength, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    let constant = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {result} {objective} = {strength} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 3"));
    lines.push(format!(
        "scoreboard players operation {result} {objective} *= {constant} {objective}"
    ));
    lines.push(format!(
        "execute unless score {strength} {objective} matches 1..5 run scoreboard players set {result} {objective} -1"
    ));
    lines.push(format!(
        "execute unless score {strength} {objective} matches 1..5 run tellraw @a {{\"text\":\"llama_storage_slots: strength must be in 1..5\"}}"
    ));
    Operand::Holder(result)
}

fn emit_natural_regen_interval(
    lines: &mut Vec<String>,
    program: &Program,
    food_level: &AnalyzedIntExpr,
    has_saturation: bool,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let food_level =
        emit_int_expression(lines, program, food_level, function, objective, next_temp);
    let food_level = materialize(lines, food_level, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute if score {food_level} {objective} matches 18.. run scoreboard players set {result} {objective} 80"
    ));
    if has_saturation {
        lines.push(format!(
            "execute if score {food_level} {objective} matches 20.. run scoreboard players set {result} {objective} 10"
        ));
    }
    Operand::Holder(result)
}

fn emit_required_slots(
    lines: &mut Vec<String>,
    program: &Program,
    stack: i32,
    amount: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let amount = emit_int_expression(lines, program, amount, function, objective, next_temp);
    let amount = materialize(lines, amount, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {result} {objective} = {amount} {objective}"
    ));
    if stack != 1 {
        let constant = allocate_temp(next_temp, function);
        lines.push(format!(
            "scoreboard players set {constant} {objective} {}",
            stack - 1
        ));
        lines.push(format!(
            "scoreboard players operation {result} {objective} += {constant} {objective}"
        ));
        lines.push(format!(
            "scoreboard players set {constant} {objective} {stack}"
        ));
        lines.push(format!(
            "scoreboard players operation {result} {objective} /= {constant} {objective}"
        ));
    }
    Operand::Holder(result)
}

fn emit_weighted_plate_signal(
    lines: &mut Vec<String>,
    program: &Program,
    count: &AnalyzedIntExpr,
    heavy: bool,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let count = emit_int_expression(lines, program, count, function, objective, next_temp);
    let count = materialize(lines, count, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    let constant = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {result} {objective} = {count} {objective}"
    ));
    if heavy {
        lines.push(format!("scoreboard players set {constant} {objective} 9"));
        lines.push(format!(
            "scoreboard players operation {result} {objective} += {constant} {objective}"
        ));
        lines.push(format!("scoreboard players set {constant} {objective} 10"));
        lines.push(format!(
            "scoreboard players operation {result} {objective} /= {constant} {objective}"
        ));
    }
    lines.push(format!("scoreboard players set {constant} {objective} 15"));
    lines.push(format!(
        "execute if score {result} {objective} > {constant} {objective} run scoreboard players operation {result} {objective} = {constant} {objective}"
    ));
    Operand::Holder(result)
}

fn emit_anvil_material_repair(
    lines: &mut Vec<String>,
    program: &Program,
    operands: [&AnalyzedIntExpr; 3],
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let max_damage =
        emit_int_expression(lines, program, operands[0], function, objective, next_temp);
    let max_damage = materialize(lines, max_damage, function, objective, next_temp);
    let damage = emit_int_expression(lines, program, operands[1], function, objective, next_temp);
    let damage = materialize(lines, damage, function, objective, next_temp);
    let materials =
        emit_int_expression(lines, program, operands[2], function, objective, next_temp);
    let materials = materialize(lines, materials, function, objective, next_temp);
    let step = allocate_temp(next_temp, function);
    let repaired = allocate_temp(next_temp, function);
    let result = allocate_temp(next_temp, function);
    let constant = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {step} {objective} = {max_damage} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 4"));
    lines.push(format!(
        "scoreboard players operation {step} {objective} /= {constant} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {repaired} {objective} = {materials} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {repaired} {objective} *= {step} {objective}"
    ));
    lines.push(format!(
        "execute if score {repaired} {objective} > {damage} {objective} run scoreboard players operation {repaired} {objective} = {damage} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {result} {objective} = {damage} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {result} {objective} -= {repaired} {objective}"
    ));
    Operand::Holder(result)
}

fn emit_grindstone_durability(
    lines: &mut Vec<String>,
    program: &Program,
    operands: [&AnalyzedIntExpr; 3],
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let max_damage =
        emit_int_expression(lines, program, operands[0], function, objective, next_temp);
    let max_damage = materialize(lines, max_damage, function, objective, next_temp);
    let remaining_a =
        emit_int_expression(lines, program, operands[1], function, objective, next_temp);
    let remaining_a = materialize(lines, remaining_a, function, objective, next_temp);
    let remaining_b =
        emit_int_expression(lines, program, operands[2], function, objective, next_temp);
    let remaining_b = materialize(lines, remaining_b, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    let bonus = allocate_temp(next_temp, function);
    let constant = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {result} {objective} = {remaining_a} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {result} {objective} += {remaining_b} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {bonus} {objective} = {max_damage} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 5"));
    lines.push(format!(
        "scoreboard players operation {bonus} {objective} *= {constant} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 100"));
    lines.push(format!(
        "scoreboard players operation {bonus} {objective} /= {constant} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {result} {objective} += {bonus} {objective}"
    ));
    lines.push(format!(
        "execute if score {result} {objective} > {max_damage} {objective} run scoreboard players operation {result} {objective} = {max_damage} {objective}"
    ));
    Operand::Holder(result)
}

fn emit_anvil_prior_work_penalty(
    lines: &mut Vec<String>,
    program: &Program,
    operations: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let operations =
        emit_int_expression(lines, program, operations, function, objective, next_temp);
    let operations = materialize(lines, operations, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    for count in 1..=30 {
        let penalty = (1_i32 << count) - 1;
        lines.push(format!(
            "execute if score {operations} {objective} matches {count} run scoreboard players set {result} {objective} {penalty}"
        ));
    }
    Operand::Holder(result)
}

fn emit_instant_effect_delta(
    lines: &mut Vec<String>,
    signed_base: i32,
    amplifier: &AnalyzedIntExpr,
    program: &Program,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let amplifier = emit_int_expression(lines, program, amplifier, function, objective, next_temp);
    let amplifier = materialize(lines, amplifier, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    let mut factor = 1_i32;
    for level in 0..=30 {
        let Some(value) = signed_base.checked_mul(factor) else {
            break;
        };
        lines.push(format!(
            "execute if score {amplifier} {objective} matches {level} run scoreboard players set {result} {objective} {value}"
        ));
        let Some(next) = factor.checked_mul(2) else {
            break;
        };
        factor = next;
    }
    Operand::Holder(result)
}

fn emit_xp_dropped_on_death(
    lines: &mut Vec<String>,
    program: &Program,
    level: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let level = emit_int_expression(lines, program, level, function, objective, next_temp);
    let level = materialize(lines, level, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    let constant = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {result} {objective} = {level} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 7"));
    lines.push(format!(
        "scoreboard players operation {result} {objective} *= {constant} {objective}"
    ));
    lines.push(format!("scoreboard players set {constant} {objective} 100"));
    lines.push(format!(
        "execute if score {result} {objective} > {constant} {objective} run scoreboard players operation {result} {objective} = {constant} {objective}"
    ));
    Operand::Holder(result)
}

fn emit_total_xp_for_level(
    lines: &mut Vec<String>,
    program: &Program,
    level: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let level = emit_int_expression(lines, program, level, function, objective, next_temp);
    let level = materialize(lines, level, function, objective, next_temp);
    let square = allocate_temp(next_temp, function);
    let result = allocate_temp(next_temp, function);
    let work = allocate_temp(next_temp, function);
    let constant = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {square} {objective} = {level} {objective}"
    ));
    lines.push(format!(
        "scoreboard players operation {square} {objective} *= {level} {objective}"
    ));
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    for (range, multiply, subtract, add, divisor, linear_add) in [
        ("0..16", 1, 0, 0, 1, 6),
        ("17..31", 5, 81, 720, 2, 0),
        ("32..", 9, 325, 4440, 2, 0),
    ] {
        let guard = format!("execute if score {level} {objective} matches {range} run ");
        lines.push(format!(
            "{guard}scoreboard players operation {result} {objective} = {square} {objective}"
        ));
        if multiply != 1 {
            lines.push(format!(
                "{guard}scoreboard players set {constant} {objective} {multiply}"
            ));
            lines.push(format!(
                "{guard}scoreboard players operation {result} {objective} *= {constant} {objective}"
            ));
        }
        if subtract != 0 {
            lines.push(format!(
                "{guard}scoreboard players set {constant} {objective} {subtract}"
            ));
            lines.push(format!(
                "{guard}scoreboard players operation {work} {objective} = {level} {objective}"
            ));
            lines.push(format!(
                "{guard}scoreboard players operation {work} {objective} *= {constant} {objective}"
            ));
            lines.push(format!(
                "{guard}scoreboard players operation {result} {objective} -= {work} {objective}"
            ));
        }
        if add != 0 {
            lines.push(format!(
                "{guard}scoreboard players set {constant} {objective} {add}"
            ));
            lines.push(format!(
                "{guard}scoreboard players operation {result} {objective} += {constant} {objective}"
            ));
        }
        if linear_add != 0 {
            lines.push(format!(
                "{guard}scoreboard players set {constant} {objective} {linear_add}"
            ));
            lines.push(format!(
                "{guard}scoreboard players operation {work} {objective} = {level} {objective}"
            ));
            lines.push(format!(
                "{guard}scoreboard players operation {work} {objective} *= {constant} {objective}"
            ));
            lines.push(format!(
                "{guard}scoreboard players operation {result} {objective} += {work} {objective}"
            ));
        }
        if divisor != 1 {
            lines.push(format!(
                "{guard}scoreboard players set {constant} {objective} {divisor}"
            ));
            lines.push(format!(
                "{guard}scoreboard players operation {result} {objective} /= {constant} {objective}"
            ));
        }
    }
    Operand::Holder(result)
}

fn emit_effect_interval(
    lines: &mut Vec<String>,
    base: i32,
    amplifier: &AnalyzedIntExpr,
    program: &Program,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let amplifier = emit_int_expression(lines, program, amplifier, function, objective, next_temp);
    let amplifier = materialize(lines, amplifier, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 1"));
    for level in 0..31 {
        let interval = base >> level;
        if interval <= 1 {
            break;
        }
        lines.push(format!(
            "execute if score {amplifier} {objective} matches {level} run scoreboard players set {result} {objective} {interval}"
        ));
    }
    Operand::Holder(result)
}

fn emit_villager_level(
    lines: &mut Vec<String>,
    program: &Program,
    xp: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let xp = emit_int_expression(lines, program, xp, function, objective, next_temp);
    let xp = materialize(lines, xp, function, objective, next_temp);
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 1"));
    for (threshold, level) in [(10, 2), (70, 3), (150, 4), (250, 5)] {
        lines.push(format!(
            "execute if score {xp} {objective} matches {threshold}.. run scoreboard players set {result} {objective} {level}"
        ));
    }
    Operand::Holder(result)
}

struct StorageHolders<'a> {
    objective: &'a str,
    sum: &'a str,
    count: &'a str,
    times_three: &'a str,
    times_sixty_three: &'a str,
    factor_three: &'a str,
    factor_sixty_three: &'a str,
}

fn append_storage_slots(
    lines: &mut Vec<String>,
    x: i32,
    y: i32,
    z: i32,
    prefix: &str,
    holders: &StorageHolders<'_>,
) {
    let StorageHolders {
        objective,
        sum,
        count,
        times_three,
        times_sixty_three,
        factor_three,
        factor_sixty_three,
    } = *holders;
    for slot in 0..27 {
        lines.push(format!("scoreboard players set {count} {objective} 0"));
        let read = format!(
            "execute store result score {count} {objective} run data get block {x} {y} {z} Items[{{Slot:{slot}b}}].Count"
        );
        lines.push(format!("{prefix}{read}"));
        lines.push(format!(
            "scoreboard players operation {sum} {objective} += {count} {objective}"
        ));
        lines.push(format!(
            "scoreboard players operation {times_three} {objective} = {count} {objective}"
        ));
        lines.push(format!(
            "scoreboard players operation {times_three} {objective} *= {factor_three} {objective}"
        ));
        lines.push(format!(
            "scoreboard players operation {times_sixty_three} {objective} = {count} {objective}"
        ));
        lines.push(format!(
            "scoreboard players operation {times_sixty_three} {objective} *= {factor_sixty_three} {objective}"
        ));
        for item in lang_frontend::items::STACK_SIXTEEN_ITEMS {
            lines.push(format!(
                "{prefix}execute if data block {x} {y} {z} Items[{{Slot:{slot}b,id:\"minecraft:{item}\"}}] run scoreboard players operation {sum} {objective} += {times_three} {objective}"
            ));
        }
        for item in lang_frontend::items::STACK_ONE_ITEMS {
            lines.push(format!(
                "{prefix}execute if data block {x} {y} {z} Items[{{Slot:{slot}b,id:\"minecraft:{item}\"}}] run scoreboard players operation {sum} {objective} += {times_sixty_three} {objective}"
            ));
        }
    }
}

// The explicit container list and per-slot formula stay together for auditability.
#[allow(clippy::too_many_lines)]
fn emit_storage_signal(
    lines: &mut Vec<String>,
    x: i32,
    y: i32,
    z: i32,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let names: Vec<String> = (0..10)
        .map(|_| allocate_temp(next_temp, function))
        .collect();
    let (
        sum,
        count,
        times_three,
        times_sixty_three,
        factor_three,
        factor_sixty_three,
        const14,
        slots,
        denominator,
        result,
    ) = (
        &names[0], &names[1], &names[2], &names[3], &names[4], &names[5], &names[6], &names[7],
        &names[8], &names[9],
    );
    for (holder, value) in [
        (sum, 0),
        (count, 0),
        (factor_three, 3),
        (factor_sixty_three, 63),
        (const14, 14),
        (slots, 0),
        (result, 0),
    ] {
        lines.push(format!(
            "scoreboard players set {holder} {objective} {value}"
        ));
    }
    for (block, value) in [
        ("barrel", 27),
        ("hopper", 5),
        ("dispenser", 9),
        ("dropper", 9),
        ("shulker_box", 27),
        ("white_shulker_box", 27),
        ("orange_shulker_box", 27),
        ("magenta_shulker_box", 27),
        ("light_blue_shulker_box", 27),
        ("yellow_shulker_box", 27),
        ("lime_shulker_box", 27),
        ("pink_shulker_box", 27),
        ("gray_shulker_box", 27),
        ("light_gray_shulker_box", 27),
        ("cyan_shulker_box", 27),
        ("purple_shulker_box", 27),
        ("blue_shulker_box", 27),
        ("brown_shulker_box", 27),
        ("green_shulker_box", 27),
        ("red_shulker_box", 27),
        ("black_shulker_box", 27),
    ] {
        lines.push(format!("execute if block {x} {y} {z} minecraft:{block} run scoreboard players set {slots} {objective} {value}"));
    }
    for variant in ["chest", "trapped_chest"] {
        lines.push(format!("execute if block {x} {y} {z} minecraft:{variant} run scoreboard players set {slots} {objective} 27"));
        for side in ["left", "right"] {
            lines.push(format!("execute if block {x} {y} {z} minecraft:{variant}[type={side}] run scoreboard players set {slots} {objective} 54"));
        }
    }
    let context = StorageHolders {
        objective,
        sum,
        count,
        times_three,
        times_sixty_three,
        factor_three,
        factor_sixty_three,
    };
    append_storage_slots(lines, x, y, z, "", &context);
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let nx = x.saturating_add(dx);
        let nz = z.saturating_add(dz);
        for variant in ["chest", "trapped_chest"] {
            let prefix = format!(
                "execute unless block {x} {y} {z} minecraft:{variant}[type=single] if block {nx} {y} {nz} minecraft:{variant} unless block {nx} {y} {nz} minecraft:{variant}[type=single] run "
            );
            append_storage_slots(lines, nx, y, nz, &prefix, &context);
        }
    }
    lines.push(format!(
        "scoreboard players set {denominator} {objective} 64"
    ));
    lines.push(format!(
        "scoreboard players operation {denominator} {objective} *= {slots} {objective}"
    ));
    for command in [
        format!("scoreboard players operation {times_three} {objective} = {sum} {objective}"),
        format!("scoreboard players operation {times_three} {objective} *= {const14} {objective}"),
        format!(
            "scoreboard players operation {times_three} {objective} /= {denominator} {objective}"
        ),
    ] {
        lines.push(format!(
            "execute if score {slots} {objective} matches 1.. run {command}"
        ));
    }
    lines.push(format!("execute if score {slots} {objective} matches 1.. if score {sum} {objective} matches 1.. run scoreboard players operation {result} {objective} = {times_three} {objective}"));
    lines.push(format!("execute if score {slots} {objective} matches 1.. if score {sum} {objective} matches 1.. run scoreboard players add {result} {objective} 1"));
    Operand::Holder(result.clone())
}

struct GossipEmitContext<'a> {
    namespace: &'a str,
    function: &'a str,
    objective: &'a str,
}

fn emit_player_snapshot(
    lines: &mut Vec<String>,
    path: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let destination = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players set {destination} {objective} 0"
    ));
    lines.push(format!(
        "execute store result score {destination} {objective} run data get entity @s {path}"
    ));
    Operand::Holder(destination)
}

fn emit_entity_nbt_int(
    lines: &mut Vec<String>,
    path: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute store result score {result} {objective} run data get entity @s {path}"
    ));
    Operand::Holder(result)
}

fn emit_allay_duplication_cooldown(
    lines: &mut Vec<String>,
    selector: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    let count = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} -1"));
    lines.push(format!("scoreboard players set {count} {objective} 0"));
    lines.push(format!(
        "execute as {selector} run scoreboard players add {count} {objective} 1"
    ));
    lines.push(format!(
        "execute if score {count} {objective} matches 1 as {selector} store result score {result} {objective} run data get entity @s DuplicationCooldown"
    ));
    lines.push(format!(
        "execute unless score {result} {objective} matches 0.. run tellraw @a {{\"text\":\"allay_duplication_cooldown: expected exactly one allay with DuplicationCooldown\"}}"
    ));
    Operand::Holder(result)
}

fn emit_villager_restocks_today(
    lines: &mut Vec<String>,
    selector: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    let count = allocate_temp(next_temp, function);
    let villagers = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} -1"));
    lines.push(format!("scoreboard players set {count} {objective} 0"));
    lines.push(format!("scoreboard players set {villagers} {objective} 0"));
    lines.push(format!(
        "execute as {selector} run scoreboard players add {count} {objective} 1"
    ));
    lines.push(format!(
        "execute as {selector} if entity @s[type=minecraft:villager] run scoreboard players add {villagers} {objective} 1"
    ));
    lines.push(format!(
        "execute if score {count} {objective} matches 1 if score {villagers} {objective} matches 1 as {selector} run scoreboard players set {result} {objective} 0"
    ));
    lines.push(format!(
        "execute if score {count} {objective} matches 1 if score {villagers} {objective} matches 1 as {selector} store result score {result} {objective} run data get entity @s RestocksToday"
    ));
    lines.push(format!(
        "execute unless score {result} {objective} matches 0.. run tellraw @a {{\"text\":\"villager_restocks_today: expected exactly one villager with RestocksToday\"}}"
    ));
    Operand::Holder(result)
}

fn emit_gossip_query(
    lines: &mut Vec<String>,
    context: &GossipEmitContext<'_>,
    villager: &str,
    player: &str,
    kind: GossipKind,
    next_temp: &mut u32,
) -> Operand {
    let GossipEmitContext {
        namespace,
        function,
        objective,
    } = *context;
    let mut player_uuid = Vec::new();
    let mut target_uuid = Vec::new();
    for index in 0..4_u32 {
        let holder = allocate_temp(next_temp, function);
        lines.push(format!("scoreboard players set {holder} {objective} 0"));
        lines.push(format!(
            "execute store result score {holder} {objective} run data get entity {player} UUID[{index}]"
        ));
        player_uuid.push(holder);
        target_uuid.push(allocate_temp(next_temp, function));
    }
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    for index in 0..20_u32 {
        for (part, holder) in target_uuid.iter().enumerate() {
            lines.push(format!(
                "execute as {villager} if data entity @s Gossips[{index}] store result score {holder} {objective} run data get entity @s Gossips[{index}].Target[{part}]"
            ));
        }
        lines.push(format!(
            "execute as {villager} if data entity @s Gossips[{index}] run data modify storage {namespace}:gossip entry set from entity @s Gossips[{index}]"
        ));
        let uuid_match = player_uuid
            .iter()
            .zip(target_uuid.iter())
            .map(|(expected, actual)| {
                format!("if score {actual} {objective} = {expected} {objective}")
            })
            .collect::<Vec<_>>()
            .join(" ");
        lines.push(format!(
            "execute as {villager} if data entity @s Gossips[{index}] if data storage {namespace}:gossip entry{{Type:\"{}\"}} {uuid_match} store result score {result} {objective} run data get storage {namespace}:gossip entry.Value",
            kind.as_str(),
        ));
    }
    Operand::Holder(result)
}

fn materialize(
    lines: &mut Vec<String>,
    operand: Operand,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> String {
    match operand {
        Operand::Holder(holder) => holder,
        Operand::Literal(value) => {
            let holder = allocate_temp(next_temp, function);
            lines.push(format!(
                "scoreboard players set {holder} {objective} {value}"
            ));
            holder
        }
    }
}

fn assign_local(
    lines: &mut Vec<String>,
    function: &str,
    slot: u32,
    operand: Operand,
    objective: &str,
) {
    assign_holder(lines, &local_holder(function, slot), operand, objective);
}

fn assign_call_arguments(
    lines: &mut Vec<String>,
    function: &str,
    operands: Vec<Operand>,
    objective: &str,
) {
    for (index, operand) in operands.into_iter().enumerate() {
        let slot = u32::try_from(index).unwrap_or(u32::MAX);
        assign_holder(lines, &local_holder(function, slot), operand, objective);
    }
}

fn assign_holder(lines: &mut Vec<String>, target: &str, operand: Operand, objective: &str) {
    match operand {
        Operand::Literal(value) => {
            lines.push(format!(
                "scoreboard players set {target} {objective} {value}"
            ));
        }
        Operand::Holder(holder) => {
            lines.push(format!(
                "scoreboard players operation {target} {objective} = {holder} {objective}"
            ));
        }
    }
}

fn local_holder(function: &str, slot: u32) -> String {
    format!("#{function}.__local.{slot}")
}

fn result_holder(function: &str) -> String {
    format!("#{function}.__result")
}

fn allocate_temp(next_temp: &mut u32, function: &str) -> String {
    let holder = format!("#{function}.__tmp.{}", *next_temp);
    *next_temp += 1;
    holder
}

fn append_terminator(
    lines: &mut Vec<String>,
    block: &Block,
    objective: Option<&str>,
    context: &BlockContext<'_>,
    next_temp: &mut u32,
) {
    let function = context.function;
    match &block.terminator {
        Terminator::Return => {
            if let Some(objective) = objective {
                lines.push(format!("scoreboard players set #main.state {objective} 0"));
                lines.push(format!("scoreboard players set #main.due {objective} 0"));
            }
        }
        Terminator::Suspend { ticks, next } => {
            if let Some(objective) = objective {
                append_suspend(lines, objective, *ticks, *next);
            }
        }
        Terminator::Jump { target } => {
            lines.push(format!(
                "function {}",
                block_target_id(context.namespace, function, *target, context.coroutine_main,)
            ));
        }
        Terminator::Branch {
            condition,
            then_block,
            else_block,
        } => append_branch(
            lines,
            condition,
            (*then_block, *else_block),
            context,
            next_temp,
        ),
        Terminator::LoopBranch {
            condition,
            body_block,
            exit_block,
            remaining_slot,
            ..
        } => append_loop_branch(
            lines,
            condition,
            (*body_block, *exit_block),
            *remaining_slot,
            context,
            next_temp,
        ),
        Terminator::ReturnValue { value } => {
            let operand = emit_int_expression(
                lines,
                context.program,
                value,
                &function.name,
                context.vars_objective,
                next_temp,
            );
            assign_holder(
                lines,
                &result_holder(&function.name),
                operand,
                context.vars_objective,
            );
        }
    }
}

struct BlockContext<'a> {
    program: &'a Program,
    function: &'a Function,
    namespace: &'a str,
    vars_objective: &'a str,
    coroutine_main: bool,
}

fn append_branch(
    lines: &mut Vec<String>,
    condition: &AnalyzedCondition,
    targets: (usize, usize),
    context: &BlockContext<'_>,
    next_temp: &mut u32,
) {
    let (then_block, else_block) = targets;
    let function = context.function;
    let objective = context.vars_objective;
    let then_id = block_target_id(
        context.namespace,
        function,
        then_block,
        context.coroutine_main,
    );
    let else_id = block_target_id(
        context.namespace,
        function,
        else_block,
        context.coroutine_main,
    );
    match condition {
        AnalyzedCondition::Bool(true) => lines.push(format!("function {then_id}")),
        AnalyzedCondition::Bool(false) => lines.push(format!("function {else_id}")),
        AnalyzedCondition::Compare { op, left, right } => {
            let left = emit_int_expression(
                lines,
                context.program,
                left,
                &function.name,
                objective,
                next_temp,
            );
            let right = emit_int_expression(
                lines,
                context.program,
                right,
                &function.name,
                objective,
                next_temp,
            );
            let left = materialize(lines, left, &function.name, objective, next_temp);
            let right = materialize(lines, right, &function.name, objective, next_temp);
            let flag = allocate_temp(next_temp, &function.name);
            lines.push(format!("scoreboard players set {flag} {objective} 0"));
            if *op == CompareOp::Ne {
                lines.push(format!(
                    "execute unless score {left} {objective} = {right} {objective} run scoreboard players set {flag} {objective} 1"
                ));
            } else {
                let symbol = match op {
                    CompareOp::Lt => "<",
                    CompareOp::Le => "<=",
                    CompareOp::Gt => ">",
                    CompareOp::Ge => ">=",
                    CompareOp::Eq | CompareOp::Ne => "=",
                };
                lines.push(format!(
                    "execute if score {left} {objective} {symbol} {right} {objective} run scoreboard players set {flag} {objective} 1"
                ));
            }
            lines.push(format!(
                "execute if score {flag} {objective} matches 1 run function {then_id}"
            ));
            lines.push(format!(
                "execute if score {flag} {objective} matches 0 run function {else_id}"
            ));
        }
    }
}

fn append_loop_branch(
    lines: &mut Vec<String>,
    condition: &AnalyzedCondition,
    targets: (usize, usize),
    remaining_slot: u32,
    context: &BlockContext<'_>,
    next_temp: &mut u32,
) {
    let function = context.function;
    let objective = context.vars_objective;
    let (body_block, exit_block) = targets;
    let body_id = block_target_id(
        context.namespace,
        function,
        body_block,
        context.coroutine_main,
    );
    let exit_id = block_target_id(
        context.namespace,
        function,
        exit_block,
        context.coroutine_main,
    );
    let counter = local_holder(&function.name, remaining_slot);
    if matches!(condition, AnalyzedCondition::Bool(false)) {
        lines.push(format!("function {exit_id}"));
        return;
    }
    lines.push(format!(
        "execute if score {counter} {objective} matches ..0 run function {exit_id}"
    ));
    match condition {
        AnalyzedCondition::Bool(_) => {
            lines.push(format!(
                "execute if score {counter} {objective} matches 1.. run function {body_id}"
            ));
        }
        AnalyzedCondition::Compare { op, left, right } => {
            let left = emit_int_expression(
                lines,
                context.program,
                left,
                &function.name,
                objective,
                next_temp,
            );
            let right = emit_int_expression(
                lines,
                context.program,
                right,
                &function.name,
                objective,
                next_temp,
            );
            let left = materialize(lines, left, &function.name, objective, next_temp);
            let right = materialize(lines, right, &function.name, objective, next_temp);
            let flag = allocate_temp(next_temp, &function.name);
            lines.push(format!("scoreboard players set {flag} {objective} 0"));
            let test = if *op == CompareOp::Ne { "unless" } else { "if" };
            let symbol = match op {
                CompareOp::Lt => "<",
                CompareOp::Le => "<=",
                CompareOp::Gt => ">",
                CompareOp::Ge => ">=",
                CompareOp::Eq | CompareOp::Ne => "=",
            };
            lines.push(format!(
                "execute if score {counter} {objective} matches 1.. {test} score {left} {objective} {symbol} {right} {objective} run scoreboard players set {flag} {objective} 1"
            ));
            lines.push(format!(
                "execute if score {counter} {objective} matches 1.. if score {flag} {objective} matches 1 run function {body_id}"
            ));
            lines.push(format!(
                "execute if score {counter} {objective} matches 1.. if score {flag} {objective} matches 0 run function {exit_id}"
            ));
        }
    }
}

fn block_path(namespace: &str, function: &str, index: usize) -> String {
    format!("data/{namespace}/functions/__bs/blocks/{function}/{index}.mcfunction")
}

fn append_loop_exit_guard(
    lines: &mut Vec<String>,
    function: &Function,
    block_index: usize,
    vars_objective: &str,
) {
    let exit_slot = function.blocks.iter().find_map(|block| {
        if let Terminator::LoopBranch {
            exit_block,
            exit_slot,
            ..
        } = &block.terminator
            && *exit_block == block_index
        {
            Some(*exit_slot)
        } else {
            None
        }
    });
    let Some(slot) = exit_slot else {
        return;
    };
    let holder = local_holder(&function.name, slot);
    lines.push(format!(
        "execute if score {holder} {vars_objective} matches 1 run return 0"
    ));
    lines.push(format!(
        "scoreboard players set {holder} {vars_objective} 1"
    ));
}

fn block_target_id(
    namespace: &str,
    function: &Function,
    target: usize,
    coroutine_main: bool,
) -> String {
    if target == 0 {
        function_id(namespace, function)
    } else if coroutine_main {
        format!("{namespace}:__bs/state/main/{target}")
    } else {
        format!("{namespace}:__bs/blocks/{}/{target}", function.name)
    }
}

fn append_suspend(lines: &mut Vec<String>, objective: &str, ticks: u32, next: usize) {
    let latest_start = 2_147_483_647_u32.saturating_sub(ticks);
    let valid_range = format!("0..{latest_start}");
    lines.push(format!(
        "execute store result score #bs.now {objective} run time query gametime"
    ));
    lines.push(format!(
        "execute unless score #bs.now {objective} matches {valid_range} run scoreboard players set #main.state {objective} 0"
    ));
    lines.push(format!(
        "execute unless score #bs.now {objective} matches {valid_range} run scoreboard players set #main.due {objective} 0"
    ));
    lines.push(format!(
        "execute if score #bs.now {objective} matches {valid_range} run scoreboard players operation #main.due {objective} = #bs.now {objective}"
    ));
    lines.push(format!(
        "execute if score #bs.now {objective} matches {valid_range} run scoreboard players add #main.due {objective} {ticks}"
    ));
    lines.push(format!(
        "execute if score #bs.now {objective} matches {valid_range} run scoreboard players set #main.state {objective} {next}"
    ));
}

fn json_string(text: &str) -> String {
    let mut output = String::with_capacity(text.len() + 2);
    output.push('"');
    for character in text.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '\u{08}' => output.push_str("\\b"),
            '\u{0c}' => output.push_str("\\f"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            other if other.is_control() => {
                let _ = write!(&mut output, "\\u{:04x}", u32::from(other));
            }
            other => output.push(other),
        }
    }
    output.push('"');
    output
}

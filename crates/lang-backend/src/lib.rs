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
use lang_frontend::{AnalyzedCondition, AnalyzedIntExpr, AnalyzedTextPart, CompareOp, IntOp};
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
    capabilities.insert_with_payloads("block.bee_nest_destroyed", &[0]);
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
    #[allow(clippy::too_many_lines)]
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
            || program_uses_player_health(self.program)
            || !self.program.entity_score_keys.is_empty()
            || !self.program.location_score_keys.is_empty()
            || !self.program.global_score_keys.is_empty();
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
        for (index, condition) in self.program.predicate_conditions.iter().enumerate() {
            self.files.push(file(
                &predicate_file_path(namespace, index),
                format!("{condition}\n"),
            ));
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
            let mut check_lines = vec![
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
            if stat.rearm {
                check_lines.push(format!(
                    "execute if score @s {phase_objective} matches 2 if score @s {counter_objective} matches ..{below_threshold} run scoreboard players set @s {phase_objective} 1"
                ));
            }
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
        if hook.event == "player.target_hit" && !hook.payloads.is_empty() {
            self.emit_target_hit_hook(index, hook);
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
            let predicate = hook.block_filter.as_deref().map_or_else(
                || "{}".to_owned(),
                |block| format!("{{\"block\":{{\"blocks\":[{}]}}}}", json_string(block)),
            );
            format!(
                "{{\"trigger\":\"{trigger}\",\"conditions\":{{\"location\":[{{\"condition\":\"minecraft:location_check\",\"predicate\":{predicate}}}]}}}}"
            )
        } else if let Some(filter) = &hook.dimension_filter {
            let mut conditions = Vec::new();
            if let Some(from) = &filter.from {
                conditions.push(format!("\"from\":{}", json_string(from)));
            }
            if let Some(to) = &filter.to {
                conditions.push(format!("\"to\":{}", json_string(to)));
            }
            format!(
                "{{\"trigger\":\"{trigger}\",\"conditions\":{{{}}}}}",
                conditions.join(",")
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
        // Advancement reward functions cannot inspect the trigger conditions,
        // so enumerate each signal strength and write the bound payload in its
        // own dispatch function before invoking the shared handler.
        for power in 1..=15_i32 {
            let dispatch = format!("{namespace}:__bs/hooks/{index}_{power}");
            let mut lines = vec![format!("advancement revoke @s only {dispatch}")];
            for payload in &hook.payloads {
                lines.push(format!(
                    "scoreboard players set {} {vars_objective} {power}",
                    local_holder(&hook.function.name, payload.slot)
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
        | AnalyzedIntExpr::EntityNbtInt { .. }
        | AnalyzedIntExpr::BlockNbtInt { .. }
        | AnalyzedIntExpr::EntityScore { .. }
        | AnalyzedIntExpr::EntityCount { .. }
        | AnalyzedIntExpr::BlockMatches { .. }
        | AnalyzedIntExpr::PositionInt { .. }
        | AnalyzedIntExpr::LocationScore { .. }
        | AnalyzedIntExpr::GlobalScore { .. }
        | AnalyzedIntExpr::PredicateMatches { .. }
        | AnalyzedIntExpr::GameTime
        | AnalyzedIntExpr::GameRule { .. } => true,
        AnalyzedIntExpr::Literal(_) | AnalyzedIntExpr::Local(_) => false,
        AnalyzedIntExpr::Neg(inner) => uses_player_health(inner),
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
            Operation::Let { value, .. }
            | Operation::Assign { value, .. }
            | Operation::SetLocationScore { value, .. }
            | Operation::SetEntityScore { value, .. }
            | Operation::SetGlobalScore { value, .. } => uses_player_health(value),
            Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
                parts.iter().any(|part| match part {
                    AnalyzedTextPart::Text(_) | AnalyzedTextPart::EntityNbtText { .. } => false,
                    AnalyzedTextPart::Score(expression) => uses_player_health(expression),
                })
            }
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
    for key in &program.entity_score_keys {
        lines.push(format!(
            "scoreboard objectives add {} dummy",
            entity_score_objective(namespace, key)
        ));
    }
    for key in &program.location_score_keys {
        lines.push(format!(
            "scoreboard objectives add {} dummy",
            location_score_objective(namespace, key)
        ));
    }
    for key in &program.global_score_keys {
        lines.push(format!(
            "scoreboard objectives add {} dummy",
            global_score_objective(namespace, key)
        ));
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
            Operation::Actionbar { selector, parts } => {
                append_actionbar_parts(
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
            Operation::SetLocationScore { key, value } => {
                let operand = emit_int_expression(
                    lines,
                    program,
                    value,
                    &function.name,
                    vars_objective,
                    next_temp,
                );
                append_set_location_score(lines, &program.namespace, key, operand, vars_objective);
            }
            Operation::SetEntityScore { key, value } => {
                let operand = emit_int_expression(
                    lines,
                    program,
                    value,
                    &function.name,
                    vars_objective,
                    next_temp,
                );
                append_set_entity_score(lines, &program.namespace, key, operand, vars_objective);
            }
            Operation::SetGlobalScore { key, value } => {
                let operand = emit_int_expression(
                    lines,
                    program,
                    value,
                    &function.name,
                    vars_objective,
                    next_temp,
                );
                append_set_global_score(lines, &program.namespace, key, operand, vars_objective);
            }
            Operation::PlaySound {
                selector,
                sound,
                source,
                volume,
                pitch,
            } => {
                lines.push(format!(
                    "playsound {sound} {source} {selector} ~ ~ ~ {volume} {pitch}"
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
                dimension,
                at_anchor,
                at_selector,
                function: callee,
            } => append_execute_block(
                lines,
                program,
                function,
                selector.as_deref(),
                *position,
                dimension.as_deref(),
                *at_anchor,
                at_selector.as_deref(),
                callee,
            ),
            Operation::ExecuteAtNearestBlock {
                block,
                radius,
                function: callee,
            } => append_execute_at_nearest_block(lines, program, block, *radius, callee),
            Operation::ExecuteAtEachBlock {
                block,
                radius,
                function: callee,
            } => append_execute_at_each_block(lines, program, block, *radius, callee),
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
    dimension: Option<&str>,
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
    if selector.is_none()
        && position.is_none()
        && dimension.is_none()
        && at_anchor.is_none()
        && at_selector.is_none()
    {
        lines.push(format!("function {target_id}"));
        return;
    }
    let mut prefix = String::from("execute");
    if let Some(dimension) = dimension {
        let _ = write!(prefix, " in {dimension}");
    }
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

fn entity_score_objective(namespace: &str, key: &str) -> String {
    format!("bs.{namespace}.u.{key}")
}

fn location_score_objective(namespace: &str, key: &str) -> String {
    format!("bs.{namespace}.l.{key}")
}

fn global_score_objective(namespace: &str, key: &str) -> String {
    format!("bs.{namespace}.g.{key}")
}

const fn global_score_holder() -> &'static str {
    "#__bs_global"
}

fn predicate_file_path(namespace: &str, index: usize) -> String {
    format!("data/{namespace}/predicates/__bs/predicate_{index}.json")
}

fn predicate_resource_id(namespace: &str, index: usize) -> String {
    format!("{namespace}:__bs/predicate_{index}")
}

fn location_score_tag(namespace: &str, key: &str) -> String {
    format!(
        "bsloc_{}_{}",
        sanitize_tag_part(namespace),
        sanitize_tag_part(key)
    )
}

fn ensure_location_marker(lines: &mut Vec<String>, tag: &str, objective: &str) {
    lines.push(format!(
        "execute unless entity @e[type=minecraft:marker,tag={tag},distance=..0.1,limit=1] run summon minecraft:marker ~ ~ ~ {{Tags:[\"{tag}\"]}}"
    ));
    lines.push(format!(
        "scoreboard players add @e[type=minecraft:marker,tag={tag},distance=..0.1,limit=1] {objective} 0"
    ));
}

fn append_set_location_score(
    lines: &mut Vec<String>,
    namespace: &str,
    key: &str,
    operand: Operand,
    vars_objective: &str,
) {
    let tag = location_score_tag(namespace, key);
    let objective = location_score_objective(namespace, key);
    ensure_location_marker(lines, &tag, &objective);
    match operand {
        Operand::Literal(value) => {
            lines.push(format!(
                "scoreboard players set @e[type=minecraft:marker,tag={tag},distance=..0.1,limit=1] {objective} {value}"
            ));
        }
        Operand::Holder(holder) => {
            lines.push(format!(
                "scoreboard players operation @e[type=minecraft:marker,tag={tag},distance=..0.1,limit=1] {objective} = {holder} {vars_objective}"
            ));
        }
    }
}

fn append_set_entity_score(
    lines: &mut Vec<String>,
    namespace: &str,
    key: &str,
    operand: Operand,
    vars_objective: &str,
) {
    let objective = entity_score_objective(namespace, key);
    match operand {
        Operand::Literal(value) => {
            lines.push(format!("scoreboard players set @s {objective} {value}"));
        }
        Operand::Holder(holder) => {
            lines.push(format!(
                "scoreboard players operation @s {objective} = {holder} {vars_objective}"
            ));
        }
    }
}

fn append_set_global_score(
    lines: &mut Vec<String>,
    namespace: &str,
    key: &str,
    operand: Operand,
    vars_objective: &str,
) {
    let objective = global_score_objective(namespace, key);
    let holder = global_score_holder();
    match operand {
        Operand::Literal(value) => {
            lines.push(format!(
                "scoreboard players set {holder} {objective} {value}"
            ));
        }
        Operand::Holder(source) => {
            lines.push(format!(
                "scoreboard players operation {holder} {objective} = {source} {vars_objective}"
            ));
        }
    }
}

fn sanitize_tag_part(value: &str) -> String {
    value
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect()
}

fn nearest_block_tag(namespace: &str, function: &str) -> String {
    format!(
        "bsnb_{}_{}",
        sanitize_tag_part(namespace),
        sanitize_tag_part(function)
    )
}

fn nearest_block_offsets(radius: i32) -> Vec<(i32, i32, i32)> {
    let limit = i64::from(radius) * 2;
    let limit_squared = limit * limit;
    let mut offsets = Vec::new();
    for x in -radius..=radius {
        for y in -radius..=radius {
            for z in -radius..=radius {
                let twice_min_x = i64::from((x.abs() * 2 - 1).max(0));
                let twice_min_y = i64::from((y.abs() * 2 - 1).max(0));
                let twice_min_z = i64::from((z.abs() * 2 - 1).max(0));
                let minimum_squared = twice_min_x * twice_min_x
                    + twice_min_y * twice_min_y
                    + twice_min_z * twice_min_z;
                if minimum_squared <= limit_squared {
                    offsets.push((x, y, z));
                }
            }
        }
    }
    offsets
}

fn append_execute_at_nearest_block(
    lines: &mut Vec<String>,
    program: &Program,
    block: &str,
    radius: i32,
    callee: &str,
) {
    let Some(target) = program
        .functions
        .iter()
        .find(|candidate| candidate.name == callee)
    else {
        return;
    };
    let tag = nearest_block_tag(&program.namespace, &target.name);
    lines.push(format!("kill @e[type=minecraft:marker,tag={tag}]"));
    for (x, y, z) in nearest_block_offsets(radius) {
        lines.push(format!(
            "execute align xyz positioned {} {} {} if block ~ ~ ~ {block} run summon minecraft:marker ~0.5 ~0.5 ~0.5 {{Tags:[\"{tag}\"]}}",
            relative_coordinate(x),
            relative_coordinate(y),
            relative_coordinate(z),
        ));
    }
    lines.push(format!(
        "execute at @e[type=minecraft:marker,tag={tag},limit=1,sort=nearest,distance=..{radius}] run function {}",
        function_id(&program.namespace, target)
    ));
    lines.push(format!("kill @e[type=minecraft:marker,tag={tag}]"));
}

fn append_execute_at_each_block(
    lines: &mut Vec<String>,
    program: &Program,
    block: &str,
    radius: i32,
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
    for (x, y, z) in nearest_block_offsets(radius) {
        lines.push(format!(
            "execute align xyz positioned {} {} {} if block ~ ~ ~ {block} positioned ~0.5 ~0.5 ~0.5 run function {target_id}",
            relative_coordinate(x),
            relative_coordinate(y),
            relative_coordinate(z),
        ));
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
    let components =
        render_text_components(lines, program, function, vars_objective, next_temp, parts);
    lines.push(format!("tellraw {selector} [{}]", components.join(",")));
}

fn append_actionbar_parts(
    lines: &mut Vec<String>,
    program: &Program,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
    selector: &str,
    parts: &[AnalyzedTextPart],
) {
    let components =
        render_text_components(lines, program, function, vars_objective, next_temp, parts);
    lines.push(format!(
        "title {selector} actionbar [{}]",
        components.join(",")
    ));
}

fn render_text_components(
    lines: &mut Vec<String>,
    program: &Program,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
    parts: &[AnalyzedTextPart],
) -> Vec<String> {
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
            AnalyzedTextPart::EntityNbtText { path } => {
                components.push(format!(
                    "{{\"nbt\":{},\"entity\":\"@s\",\"interpret\":false}}",
                    json_string(path)
                ));
            }
        }
    }
    components
}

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
        AnalyzedIntExpr::PlayerHealth => {
            let destination = allocate_temp(next_temp, function);
            lines.push(format!(
                "scoreboard players set {destination} {objective} 0"
            ));
            lines.push(format!(
                "execute store result score {destination} {objective} run data get entity @s Health"
            ));
            Operand::Holder(destination)
        }
        AnalyzedIntExpr::PlayerY => {
            let destination = allocate_temp(next_temp, function);
            lines.push(format!(
                "scoreboard players set {destination} {objective} 0"
            ));
            lines.push(format!(
                "execute store result score {destination} {objective} run data get entity @s Pos[1]"
            ));
            Operand::Holder(destination)
        }
        AnalyzedIntExpr::EntityNbtInt { path } => {
            emit_entity_nbt_int(lines, path, function, objective, next_temp)
        }
        AnalyzedIntExpr::BlockNbtInt { path } => {
            emit_block_nbt_int(lines, path, function, objective, next_temp)
        }
        AnalyzedIntExpr::EntityScore { key } => emit_entity_score(
            lines,
            &program.namespace,
            key,
            function,
            objective,
            next_temp,
        ),
        AnalyzedIntExpr::EntityCount { selector } => {
            emit_entity_count(lines, selector, function, objective, next_temp)
        }
        AnalyzedIntExpr::BlockMatches { block } => {
            emit_block_matches(lines, block, function, objective, next_temp)
        }
        AnalyzedIntExpr::PositionInt { axis } => emit_position_int(
            lines,
            &program.namespace,
            *axis,
            function,
            objective,
            next_temp,
        ),
        AnalyzedIntExpr::LocationScore { key } => emit_location_score(
            lines,
            &program.namespace,
            key,
            function,
            objective,
            next_temp,
        ),
        AnalyzedIntExpr::GlobalScore { key } => emit_global_score(
            lines,
            &program.namespace,
            key,
            function,
            objective,
            next_temp,
        ),
        AnalyzedIntExpr::PredicateMatches { index } => emit_predicate_matches(
            lines,
            &program.namespace,
            *index,
            function,
            objective,
            next_temp,
        ),
        AnalyzedIntExpr::GameTime => emit_game_time(lines, function, objective, next_temp),
        AnalyzedIntExpr::GameRule { rule } => {
            emit_gamerule_int(lines, rule, function, objective, next_temp)
        }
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
        } => {
            let Some(target) = program
                .functions
                .iter()
                .find(|candidate| &candidate.name == callee)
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
    }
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

fn emit_block_nbt_int(
    lines: &mut Vec<String>,
    path: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute store result score {result} {objective} run data get block ~ ~ ~ {path}"
    ));
    Operand::Holder(result)
}

fn emit_entity_score(
    lines: &mut Vec<String>,
    namespace: &str,
    key: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    let score_objective = entity_score_objective(namespace, key);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute store result score {result} {objective} run scoreboard players get @s {score_objective}"
    ));
    Operand::Holder(result)
}

fn emit_global_score(
    lines: &mut Vec<String>,
    namespace: &str,
    key: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    let score_objective = global_score_objective(namespace, key);
    let holder = global_score_holder();
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute store result score {result} {objective} run scoreboard players get {holder} {score_objective}"
    ));
    Operand::Holder(result)
}

fn emit_predicate_matches(
    lines: &mut Vec<String>,
    namespace: &str,
    index: usize,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute store result score {result} {objective} if predicate {}",
        predicate_resource_id(namespace, index)
    ));
    Operand::Holder(result)
}

fn emit_entity_count(
    lines: &mut Vec<String>,
    selector: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute store result score {result} {objective} if entity {selector}"
    ));
    Operand::Holder(result)
}

fn emit_block_matches(
    lines: &mut Vec<String>,
    block: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute store result score {result} {objective} if block ~ ~ ~ {block}"
    ));
    Operand::Holder(result)
}

fn emit_position_int(
    lines: &mut Vec<String>,
    namespace: &str,
    axis: u8,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    let tag = format!(
        "bspos_{}_{}_{}",
        sanitize_tag_part(namespace),
        sanitize_tag_part(function),
        sanitize_tag_part(&result)
    );
    lines.push(format!(
        "summon minecraft:marker ~ ~ ~ {{Tags:[\"{tag}\"]}}"
    ));
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute store result score {result} {objective} run data get entity @e[type=minecraft:marker,tag={tag},limit=1,sort=nearest,distance=..0.01] Pos[{axis}]"
    ));
    lines.push(format!("kill @e[type=minecraft:marker,tag={tag}]"));
    Operand::Holder(result)
}

fn emit_location_score(
    lines: &mut Vec<String>,
    namespace: &str,
    key: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    let tag = location_score_tag(namespace, key);
    let score_objective = location_score_objective(namespace, key);
    ensure_location_marker(lines, &tag, &score_objective);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute store result score {result} {objective} run scoreboard players get @e[type=minecraft:marker,tag={tag},distance=..0.1,limit=1] {score_objective}"
    ));
    Operand::Holder(result)
}

fn emit_game_time(
    lines: &mut Vec<String>,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute store result score {result} {objective} run time query gametime"
    ));
    Operand::Holder(result)
}

fn emit_gamerule_int(
    lines: &mut Vec<String>,
    rule: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
) -> Operand {
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 0"));
    lines.push(format!(
        "execute store result score {result} {objective} run gamerule {rule}"
    ));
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

#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! v0.1 lowers linear IR functions into the smallest practical Minecraft Java
//! Edition data pack for the selected backend profile. All names are derived from validated namespaces
//! and function names; generated files never contain timestamps or
//! environment-dependent text.

use ir::{Block, Function, Limits, Operation, Program, Terminator};
use lang_frontend::{
    AnalyzedArrayExpr, AnalyzedCompareShape, AnalyzedCondition, AnalyzedExecuteBranch,
    AnalyzedIntExpr, AnalyzedStructExpr, AnalyzedTextPart, AnalyzedValueExpr, CheckedType,
    CompareOp, IntOp,
};
use mc_profile::{BackendProfile, PackFormat, ProfileId};
use std::collections::BTreeSet;
use std::fmt::Write as _;

mod array;
mod optimize;
mod runtime;
mod task;
mod text;

use runtime::{CallResultSource, EmitContext, ResultKind};
use task::{TASK_OBJECTIVE, TASK_STORAGE, TaskRuntimeInfo};
use text::TextComponent;

const PACK_DESCRIPTION: &str = "backslash data pack";
const MAX_TICKS: u32 = 1_000_000;

/// Hook events that the default backend profile can provide exactly.
#[must_use]
pub fn hook_capabilities() -> lang_frontend::HookCapabilities {
    lang_frontend::hook_capabilities_for_profile(ProfileId::default())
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
    /// Backend profile that produced this pack.
    pub profile: ProfileId,
    /// Generated files in deterministic order.
    pub files: Vec<Artifact>,
    /// Pack-relative path of the root main function file.
    pub entry: String,
    /// Effective compile-time limits used for this pack.
    pub limits: Limits,
}

/// Options controlling backend emission.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EmitOptions {
    /// Enables aggressive target-level command and generated-function
    /// optimization. The default emits the conservative pack unchanged.
    pub optimize: bool,
    /// Backend profile used for validation and emission.
    ///
    /// The default profile is Java Edition 1.20.1. A profile must be
    /// selectable; its text-component encoding is selected from the profile.
    pub profile: ProfileId,
    /// Effective compile-time limits that affect generated runtime behavior.
    pub limits: Limits,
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

/// Lowers and renders namespace programs into one data pack.
///
/// The first program must contain `main`, which is exported as the pack entry;
/// module programs in other namespaces need not contain an entry function.
/// Public functions are exported in their own namespace using their public
/// output name; private functions live under `namespace:__bs/internal/name`.
/// An empty program list yields an empty pack and is rejected earlier by the
/// analyzer.
#[must_use]
pub fn emit_many(programs: &[Program]) -> Pack {
    emit_many_with_options(programs, EmitOptions::default())
}

/// Lowers and renders all included namespace programs with explicit emission
/// options.
///
/// With `options.optimize`, the backend emits simplified expressions and
/// branches and then removes redundant generated block functions. The default
/// options produce the same pack as [`emit_many`].
///
/// # Panics
///
/// Panics if the selected profile is not selectable.
#[must_use]
pub fn emit_many_with_options(programs: &[Program], options: EmitOptions) -> Pack {
    let profile = mc_profile::profile(options.profile);
    assert!(
        profile.is_selectable(),
        "backend profile `{}` is not selectable",
        profile.id.canonical()
    );
    let Some(first) = programs.first() else {
        return Pack {
            namespace: String::new(),
            namespaces: Vec::new(),
            profile: options.profile,
            files: Vec::new(),
            entry: String::new(),
            limits: options.limits,
        };
    };
    let task_info = build_task_runtime_info(programs, options.limits.max_concurrent_tasks);
    let tasks_ref = task_info.as_ref();
    let layouts = compute_layouts(
        programs,
        options.optimize,
        options.limits,
        profile,
        tasks_ref,
    );
    let runtime_flags: Vec<bool> = programs
        .iter()
        .map(runtime::program_needs_runtime)
        .collect();
    let bundle_runtime = runtime_flags.iter().any(|enabled| *enabled);
    let mut files = vec![Artifact {
        path: "pack.mcmeta".to_owned(),
        contents: pack_meta(&first.namespace, profile),
    }];
    let mut namespaces = Vec::new();
    let mut load = Vec::new();
    let mut tick = Vec::new();
    let mut entry = String::new();
    for (program_index, program) in programs.iter().enumerate() {
        namespaces.push(program.namespace.clone());
        if program.namespace == first.namespace {
            entry = function_path(&program.namespace, program.main_function(), profile);
        }
        let context = EmitContext {
            layouts: &layouts,
            namespace: &program.namespace,
            max_recursion_depth: options.limits.max_recursion_depth,
            max_concurrent_tasks: options.limits.max_concurrent_tasks,
            runtime_enabled: runtime_flags[program_index],
            tasks: tasks_ref,
        };
        emit_namespace(
            program,
            &mut files,
            &mut load,
            &mut tick,
            options.optimize,
            profile,
            context,
            bundle_runtime,
            program_index == 0,
        );
    }
    if !load.is_empty() {
        files.push(file(
            &format!("data/minecraft/{}/load.json", profile.layout.function_tags),
            tag_json(&load),
        ));
    }
    if !tick.is_empty() {
        files.push(file(
            &format!("data/minecraft/{}/tick.json", profile.layout.function_tags),
            tag_json(&tick),
        ));
    }
    let mut pack = Pack {
        namespace: first.namespace.clone(),
        namespaces,
        profile: options.profile,
        files,
        entry,
        limits: options.limits,
    };
    if options.optimize {
        let raw_functions = raw_function_names(programs);
        optimize::optimize_pack(&mut pack, &raw_functions);
    }
    pack
}

/// Returns whether `ticks` is in the v0.1 wait range.
#[must_use]
pub const fn is_valid_wait(ticks: u32) -> bool {
    ticks >= 1 && ticks <= MAX_TICKS
}

fn raw_function_names(programs: &[Program]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for program in programs {
        for function in &program.functions {
            if function_has_raw(function) {
                names.insert(format!(
                    "{}:{name}",
                    program.namespace,
                    name = function.name
                ));
            }
        }
        for hook in &program.hooks {
            if function_has_raw(&hook.function) {
                names.insert(format!("{}:{}", program.namespace, hook.function.name));
            }
        }
    }
    names
}

fn function_has_raw(function: &Function) -> bool {
    function.blocks.iter().any(|block| {
        block
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::Raw { .. } | Operation::Proc { .. }))
    })
}

#[allow(clippy::too_many_arguments)]
fn emit_namespace<'a>(
    program: &'a Program,
    files: &'a mut Vec<Artifact>,
    load: &'a mut Vec<String>,
    tick: &'a mut Vec<String>,
    optimize: bool,
    profile: &'static BackendProfile,
    context: EmitContext<'_>,
    bundle_runtime: bool,
    creates_shared_runtime: bool,
) {
    NamespaceEmitter {
        program,
        namespace: program.namespace.as_str(),
        files,
        load,
        tick,
        optimize,
        profile,
        context,
        bundle_runtime,
        creates_shared_runtime,
    }
    .emit();
}

fn build_task_runtime_info(
    programs: &[Program],
    max_concurrent_tasks: u32,
) -> Option<TaskRuntimeInfo> {
    let mut functions = Vec::new();
    let mut main_namespaces = Vec::new();
    let mut uses_tasks = false;
    for program in programs {
        for function in &program.functions {
            if function.is_async {
                uses_tasks = true;
                if function.name == "main" {
                    main_namespaces.push(program.namespace.clone());
                }
            }
        }
        for hook in &program.hooks {
            if hook.function.is_async {
                uses_tasks = true;
            }
        }
    }
    for program in programs {
        for function in program
            .functions
            .iter()
            .chain(program.hooks.iter().map(|hook| &hook.function))
        {
            for block in &function.blocks {
                if block.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        Operation::Spawn { .. } | Operation::TaskCancel { .. }
                    )
                }) || matches!(
                    block.terminator,
                    Terminator::WaitUntil { .. }
                        | Terminator::AwaitCall { .. }
                        | Terminator::AwaitTask { .. }
                        | Terminator::Suspend { .. }
                ) {
                    uses_tasks = true;
                }
            }
        }
    }
    if !uses_tasks {
        return None;
    }
    let helper_namespace = programs.first()?.namespace.clone();
    let mut next_id = 0_u32;
    for program in programs {
        for function in &program.functions {
            if !function.is_async {
                continue;
            }
            let mut wait_sites = Vec::new();
            for block in &function.blocks {
                if let Terminator::WaitUntil { site, .. } = &block.terminator {
                    wait_sites.push(*site);
                }
            }
            wait_sites.sort_unstable();
            wait_sites.dedup();
            let id = next_id;
            next_id += 1;
            functions.push(task::AsyncFunctionInfo {
                namespace: program.namespace.clone(),
                name: function.name.clone(),
                id,
                blocks: (0..function.blocks.len()).collect(),
                wait_sites,
                local_types: function.local_types.clone(),
            });
        }
    }
    let shapes = task::TaskShapes::build(programs);
    let mut signatures = std::collections::BTreeMap::new();
    for program in programs {
        for function in program
            .functions
            .iter()
            .chain(program.hooks.iter().map(|hook| &hook.function))
        {
            signatures.insert(
                (program.namespace.clone(), function.name.clone()),
                task::FunctionSignature {
                    parameters: function.parameter_types.clone(),
                    return_type: function.return_type.clone(),
                },
            );
        }
    }
    Some(TaskRuntimeInfo::new(
        helper_namespace,
        max_concurrent_tasks,
        functions,
        main_namespaces,
        shapes,
        signatures,
    ))
}

fn compute_layouts(
    programs: &[Program],
    optimize: bool,
    limits: Limits,
    profile: &'static BackendProfile,
    tasks: Option<&TaskRuntimeInfo>,
) -> runtime::LayoutMap {
    let mut layouts = runtime::analyze_bundle(programs);
    let runtime_flags: Vec<bool> = programs
        .iter()
        .map(runtime::program_needs_runtime)
        .collect();
    let mut updates = Vec::new();
    for (program_index, program) in programs.iter().enumerate() {
        let vars_objective = format!("bs.{}.vars", program.namespace);
        let context = EmitContext {
            layouts: &layouts,
            namespace: &program.namespace,
            max_recursion_depth: limits.max_recursion_depth,
            max_concurrent_tasks: limits.max_concurrent_tasks,
            runtime_enabled: runtime_flags[program_index],
            tasks,
        };
        for function in &program.functions {
            let function_optimize = optimize && !function_has_raw(function);
            let count = count_function_temps(
                program,
                function,
                &vars_objective,
                function_optimize,
                profile,
                &context,
            );
            updates.push(((program.namespace.clone(), function.name.clone()), count));
        }
    }
    for (key, count) in updates {
        if let Some(layout) = layouts.get_mut(&key) {
            layout.temp_count = count;
        }
    }
    layouts
}

fn count_function_temps(
    program: &Program,
    function: &Function,
    vars_objective: &str,
    optimize: bool,
    profile: &BackendProfile,
    context: &EmitContext<'_>,
) -> u32 {
    let async_function = function.is_async;
    let block_context = BlockContext {
        program,
        function,
        namespace: &program.namespace,
        vars_objective,
        async_function,
        optimize,
        context: *context,
    };
    let mut lines = Vec::new();
    let mut next_temp = 0_u32;
    for (index, block) in function.blocks.iter().enumerate() {
        if index > 0 {
            append_loop_exit_guard(&mut lines, function, index, vars_objective);
        }
        append_operations(
            &mut lines,
            program,
            function,
            vars_objective,
            &mut next_temp,
            &block.operations,
            optimize,
            profile,
            context,
        );
        append_terminator(&mut lines, block, None, &block_context, &mut next_temp);
    }
    let mut max_temps = next_temp;
    if async_function {
        for block in &function.blocks {
            if let Terminator::WaitUntil { condition, .. } = &block.terminator {
                let mut wait_temp = 0_u32;
                let mut discard = Vec::new();
                emit_condition_flag_to_score(
                    &mut discard,
                    program,
                    condition,
                    &function.name,
                    vars_objective,
                    &mut wait_temp,
                    optimize,
                    context,
                    task::TASK_COND_HOLDER,
                    TASK_OBJECTIVE,
                );
                max_temps = max_temps.max(wait_temp);
            }
        }
    }
    max_temps
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EntryKind {
    Main,
    Hook,
    Public,
    Normal,
}

struct NamespaceEmitter<'a, 'b> {
    program: &'a Program,
    namespace: &'a str,
    files: &'a mut Vec<Artifact>,
    load: &'a mut Vec<String>,
    tick: &'a mut Vec<String>,
    optimize: bool,
    profile: &'static BackendProfile,
    context: EmitContext<'b>,
    bundle_runtime: bool,
    creates_shared_runtime: bool,
}

impl NamespaceEmitter<'_, '_> {
    #[allow(clippy::too_many_lines)]
    fn emit(&mut self) {
        let namespace = self.namespace;
        let vars_objective = format!("bs.{namespace}.vars");
        let helper_tasks = self.creates_shared_runtime && self.context.tasks.is_some();
        let has_tick_hooks = self.program.hooks.iter().any(|hook| hook.event == "tick");
        let has_mined_stat_hooks = self
            .program
            .hooks
            .iter()
            .any(|hook| self.profile.hooks.mined(&hook.event).is_some());
        let has_stat_hooks = self.program.hooks.iter().any(|hook| hook.event == "stat");
        let has_tick_dispatch = has_tick_hooks || has_mined_stat_hooks || has_stat_hooks;
        let has_hook_vars = self.program.hooks.iter().any(|hook| {
            matches!(hook.event.as_str(), "tick" | "stat")
                || self.profile.hooks.mined(&hook.event).is_some()
                || hook.function.local_count > 0
                || hook.function.returns_value()
        });
        let uses_arrays = array::program_uses_arrays(self.program);
        let has_locals = self.context.runtime_enabled
            || self
                .program
                .functions
                .iter()
                .any(|function| function.local_count > 0 || function.returns_value())
            || has_hook_vars
            || program_uses_player_health(self.program)
            || uses_arrays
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
            if function.is_async {
                self.emit_async_function_states(function, &vars_objective);
                if is_main {
                    self.emit_async_main_entry(function);
                }
            } else {
                let entry_kind = if is_main {
                    EntryKind::Main
                } else if function.public {
                    EntryKind::Public
                } else {
                    EntryKind::Normal
                };
                self.emit_sync_function(function, &vars_objective, entry_kind);
            }
        }
        let hooks = self.program.hooks.clone();
        for (index, hook) in hooks.iter().enumerate() {
            self.emit_sync_function(&hook.function, &vars_objective, EntryKind::Hook);
            self.emit_event_hook(index, hook);
        }
        if uses_arrays {
            self.files.extend(array::helper_files(
                self.program,
                namespace,
                &vars_objective,
                self.profile,
                &self.context,
            ));
        }
        let mut helper_categories = Vec::new();
        if self.context.runtime_enabled {
            if runtime::program_has_calls(self.program) || uses_arrays {
                helper_categories.push(runtime::FAILURE_RECURSION_LIMIT);
            }
            if uses_arrays {
                helper_categories.push(runtime::FAILURE_ARRAY_INDEX);
            }
            if runtime::program_has_enum_cast(self.program) {
                helper_categories.push(runtime::FAILURE_ENUM_CAST);
            }
        }
        if helper_tasks {
            if !helper_categories.contains(&runtime::FAILURE_TASK_LIMIT) {
                helper_categories.push(runtime::FAILURE_TASK_LIMIT);
            }
            if !helper_categories.contains(&runtime::FAILURE_TASK_CANCELLED) {
                helper_categories.push(runtime::FAILURE_TASK_CANCELLED);
            }
        }
        for category in helper_categories {
            let name = runtime::failure_helper_name(category);
            let path = function_file_path(namespace, self.profile, &format!("__bs/fail/{name}"));
            let text = lines_to_text(&runtime::failure_helper_lines(
                category,
                self.context.max_recursion_depth,
            ));
            self.files.push(file(&path, text));
        }
        if helper_tasks {
            let tasks = self
                .context
                .tasks
                .expect("helper task runtime requires metadata");
            self.files.extend(task::runtime_files(tasks, self.profile));
        }
        if has_tick_dispatch || helper_tasks {
            let mut lines = Vec::new();
            if helper_tasks {
                let tasks = self
                    .context
                    .tasks
                    .expect("helper task runtime requires metadata");
                lines.push(format!("function {}", tasks.helper_id("scheduler")));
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
                &function_file_path(namespace, self.profile, "__bs/tick"),
                lines_to_text(&lines),
            ));
            self.tick.push(format!("{namespace}:__bs/tick"));
        }
        let creates_runtime_init = self.creates_shared_runtime && self.bundle_runtime;
        if has_locals || has_anchors || creates_runtime_init || helper_tasks {
            let mut init_lines = Vec::new();
            if has_locals {
                init_lines.push(format!("scoreboard objectives add {vars_objective} dummy"));
            }
            if creates_runtime_init {
                init_lines.extend(runtime::init_lines());
            }
            if helper_tasks {
                let tasks = self
                    .context
                    .tasks
                    .expect("helper task runtime requires metadata");
                init_lines.extend(task::init_lines(tasks));
            }
            init_lines.extend(anchor_cleanup_lines(self.program, namespace));
            init_lines.extend(hook_init_lines(
                self.program,
                namespace,
                &vars_objective,
                self.profile,
            ));
            self.files.push(file(
                &function_file_path(namespace, self.profile, "__bs/init"),
                lines_to_text(&init_lines),
            ));
            self.load.push(format!("{namespace}:__bs/init"));
        }
        for (index, condition) in self.program.predicate_conditions.iter().enumerate() {
            self.files.push(file(
                &predicate_file_path(namespace, index, self.profile),
                format!("{condition}\n"),
            ));
        }
    }

    fn append_mined_stat_checks(&mut self, lines: &mut Vec<String>, namespace: &str) {
        self.append_player_stat_checks(lines, namespace);
        for (index, hook) in self.program.hooks.iter().enumerate() {
            if self.profile.hooks.mined(&hook.event).is_none() {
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
                &function_file_path(namespace, self.profile, &format!("__bs/hooks/{index}_tick")),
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
                &function_file_path(namespace, self.profile, &format!("__bs/hooks/{index}_stat")),
                lines_to_text(&check_lines),
            ));
            lines.push(format!("execute as @a run function {check}"));
        }
    }

    fn async_layout_parts(&self, function: &Function) -> (Vec<u32>, Vec<u32>) {
        let aggregate_slots = self
            .context
            .layout(self.namespace, &function.name)
            .map_or_else(
                || {
                    function
                        .local_types
                        .iter()
                        .enumerate()
                        .filter_map(|(slot, ty)| {
                            if ty.is_scalar() {
                                None
                            } else {
                                Some(u32::try_from(slot).unwrap_or(u32::MAX))
                            }
                        })
                        .collect::<Vec<_>>()
                },
                |layout| layout.aggregate_slots.clone(),
            );
        let aggregate_set: BTreeSet<u32> = aggregate_slots.iter().copied().collect();
        let scalar_slots = (0..function.local_count)
            .filter(|slot| !aggregate_set.contains(slot))
            .collect::<Vec<_>>();
        (scalar_slots, aggregate_slots)
    }

    fn emit_async_function_states(&mut self, function: &Function, vars_objective: &str) {
        let Some(tasks) = self.context.tasks else {
            return;
        };
        if tasks.function_id(self.namespace, &function.name).is_none() {
            return;
        }
        let namespace = self.namespace;
        let optimize = self.optimize && !function_has_raw(function);
        let context = BlockContext {
            program: self.program,
            function,
            namespace,
            vars_objective,
            async_function: true,
            optimize,
            context: self.context,
        };
        let mut next_temp = 0_u32;
        for (index, block) in function.blocks.iter().enumerate() {
            let mut lines = Vec::new();
            if index > 0 {
                append_loop_exit_guard(&mut lines, function, index, vars_objective);
            }
            append_operations(
                &mut lines,
                self.program,
                function,
                vars_objective,
                &mut next_temp,
                &block.operations,
                optimize,
                self.profile,
                &self.context,
            );
            append_terminator(&mut lines, block, None, &context, &mut next_temp);
            self.files.push(file(
                &function_file_path(
                    namespace,
                    self.profile,
                    &format!("__bs/async/{}/{index}", function.name),
                ),
                lines_to_text(&lines),
            ));
        }
        self.emit_async_load_save(function, vars_objective);
        for block in &function.blocks {
            if let Terminator::WaitUntil {
                condition, site, ..
            } = &block.terminator
            {
                let mut lines = Vec::new();
                let mut wait_temp = 0_u32;
                emit_condition_flag_to_score(
                    &mut lines,
                    self.program,
                    condition,
                    &function.name,
                    vars_objective,
                    &mut wait_temp,
                    optimize,
                    &self.context,
                    task::TASK_COND_HOLDER,
                    TASK_OBJECTIVE,
                );
                self.files.push(file(
                    &function_file_path(
                        namespace,
                        self.profile,
                        &format!("__bs/async/{}/wait/{site}", function.name),
                    ),
                    lines_to_text(&lines),
                ));
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn emit_async_load_save(&mut self, function: &Function, vars_objective: &str) {
        let namespace = self.namespace;
        let (scalar_slots, aggregate_slots) = self.async_layout_parts(function);
        let storage = aggregate_storage_id(namespace);
        let mut load = Vec::new();
        for slot in &scalar_slots {
            let holder = local_holder(&function.name, *slot);
            load.push(format!(
                "scoreboard players set {holder} {vars_objective} 0"
            ));
            load.push(format!(
                "execute if data storage {TASK_STORAGE} current.frames[0].scalars.l{slot} run execute store result score {holder} {vars_objective} run data get storage {TASK_STORAGE} current.frames[0].scalars.l{slot}"
            ));
        }
        for slot in &aggregate_slots {
            let destination = aggregate_slot_path(&function.name, *slot);
            load.push(format!("data remove storage {storage} {destination}"));
            load.push(format!(
                "execute if data storage {TASK_STORAGE} current.frames[0].aggregates.s{slot} run data modify storage {storage} {destination} set from storage {TASK_STORAGE} current.frames[0].aggregates.s{slot}"
            ));
        }
        load.push(format!(
            "scoreboard players set {} {TASK_OBJECTIVE} 0",
            task::TASK_DEST_HOLDER
        ));
        load.push(format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].await_dest_slot run execute store result score {} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].await_dest_slot",
            task::TASK_DEST_HOLDER
        ));
        for slot in &scalar_slots {
            let holder = local_holder(&function.name, *slot);
            if let Some(tasks) = self.context.tasks
                && function
                    .local_types
                    .get(usize::try_from(*slot).unwrap_or(usize::MAX))
                    .is_some_and(|ty| matches!(ty, CheckedType::Task(_)))
            {
                let apply_conditions = format!(
                    "if data storage {TASK_STORAGE} current.frames[0].await_scalar if score {} {TASK_OBJECTIVE} matches {slot}",
                    task::TASK_DEST_HOLDER
                );
                emit_task_release_score_guarded(
                    &mut load,
                    &apply_conditions,
                    &holder,
                    vars_objective,
                    tasks,
                );
            }
            load.push(format!(
                "execute if data storage {TASK_STORAGE} current.frames[0].await_scalar if score {} {TASK_OBJECTIVE} matches {slot} run execute store result score {holder} {vars_objective} run data get storage {TASK_STORAGE} current.frames[0].await_scalar",
                task::TASK_DEST_HOLDER
            ));
        }
        for slot in &aggregate_slots {
            let destination = aggregate_slot_path(&function.name, *slot);
            if let Some(tasks) = self.context.tasks
                && let Some(ty) = function
                    .local_types
                    .get(usize::try_from(*slot).unwrap_or(usize::MAX))
            {
                let shape = tasks.shape_of(ty);
                if shape != 0 {
                    let apply_conditions = format!(
                        "if data storage {TASK_STORAGE} current.frames[0].await_aggregate if score {} {TASK_OBJECTIVE} matches {slot}",
                        task::TASK_DEST_HOLDER
                    );
                    emit_task_shape_at_guarded(
                        &mut load,
                        &apply_conditions,
                        &storage,
                        &destination,
                        shape,
                        task::TASK_RELEASE,
                        tasks,
                    );
                }
            }
            load.push(format!(
                "execute if data storage {TASK_STORAGE} current.frames[0].await_aggregate if score {} {TASK_OBJECTIVE} matches {slot} run data modify storage {storage} {destination} set from storage {TASK_STORAGE} current.frames[0].await_aggregate",
                task::TASK_DEST_HOLDER
            ));
        }
        for field in [
            "await_scalar",
            "await_aggregate",
            "await_dest_kind",
            "await_dest_slot",
        ] {
            load.push(format!(
                "data remove storage {TASK_STORAGE} current.frames[0].{field}"
            ));
        }
        self.files.push(file(
            &function_file_path(
                namespace,
                self.profile,
                &format!("__bs/async/{}/load", function.name),
            ),
            lines_to_text(&load),
        ));
        let mut save = vec![
            format!("data modify storage {TASK_STORAGE} current.frames[0].scalars set value {{}}"),
            format!(
                "data modify storage {TASK_STORAGE} current.frames[0].aggregates set value {{}}"
            ),
        ];
        for slot in &scalar_slots {
            let holder = local_holder(&function.name, *slot);
            save.push(format!(
                "scoreboard players add {holder} {vars_objective} 0"
            ));
            save.push(format!(
                "execute store result storage {TASK_STORAGE} current.frames[0].scalars.l{slot} int 1 run scoreboard players get {holder} {vars_objective}"
            ));
        }
        for slot in &aggregate_slots {
            let destination = aggregate_slot_path(&function.name, *slot);
            save.push(format!(
                "execute if data storage {storage} {destination} run data modify storage {TASK_STORAGE} current.frames[0].aggregates.s{slot} set from storage {storage} {destination}"
            ));
        }
        self.files.push(file(
            &function_file_path(
                namespace,
                self.profile,
                &format!("__bs/async/{}/save", function.name),
            ),
            lines_to_text(&save),
        ));
    }

    #[allow(clippy::too_many_lines)]
    fn emit_async_main_entry(&mut self, function: &Function) {
        let Some(tasks) = self.context.tasks else {
            return;
        };
        let namespace = self.namespace;
        let Some(main_id) = tasks.function_id(namespace, &function.name) else {
            return;
        };
        let main_path = format!("mains.{namespace}");
        let marker = TaskRuntimeInfo::main_marker_tag(namespace);
        let executor = TaskRuntimeInfo::main_executor_tag(namespace);
        let mut lines = Vec::new();
        if self.context.runtime_enabled {
            runtime::append_entry_reset(&mut lines);
            runtime::append_failure_guard(&mut lines);
        }
        lines.push(format!(
            "execute if data storage {TASK_STORAGE} {main_path} run return 0"
        ));
        task::push_executor_tag_remove(&mut lines, "", &executor);
        task::push_marker_kill(&mut lines, "", &marker);
        lines.push(format!(
            "summon minecraft:marker ~ ~ ~ {{Tags:[\"bs.task\",\"{marker}\"]}}"
        ));
        lines.push(format!("execute if entity @s run tag @s add {executor}"));
        lines.push(format!(
            "data modify storage {TASK_STORAGE} current set value {{id:0,status:1,main:1,result_kind:0,frames:[{{fn:{main_id},state:0}}]}}"
        ));
        lines.push(format!(
            "data modify storage {TASK_STORAGE} current.frames[0].scalars set value {{}}"
        ));
        lines.push(format!(
            "data modify storage {TASK_STORAGE} current.frames[0].aggregates set value {{}}"
        ));
        lines.push(format!("function {}", tasks.helper_id("drive")));
        lines.push(format!(
            "scoreboard players set {} {TASK_OBJECTIVE} 0",
            task::TASK_STATUS_HOLDER
        ));
        lines.push(format!(
            "execute if data storage {TASK_STORAGE} current.status run execute store result score {} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.status",
            task::TASK_STATUS_HOLDER
        ));
        lines.push(format!(
            "execute if score {} {TASK_OBJECTIVE} matches 1 run data modify storage {TASK_STORAGE} {main_path} set from storage {TASK_STORAGE} current",
            task::TASK_STATUS_HOLDER
        ));
        lines.push(format!(
            "execute if score {} {TASK_OBJECTIVE} matches 2..3 run function {namespace}:__bs/task/main_cleanup",
            task::TASK_STATUS_HOLDER
        ));
        self.files.push(file(
            &function_path(namespace, function, self.profile),
            lines_to_text(&lines),
        ));
        let mut cleanup = Vec::new();
        task::push_marker_kill(&mut cleanup, "", &marker);
        task::push_executor_tag_remove(&mut cleanup, "", &executor);
        cleanup.push(format!("data remove storage {TASK_STORAGE} {main_path}"));
        self.files.push(file(
            &function_file_path(namespace, self.profile, "__bs/task/main_cleanup"),
            lines_to_text(&cleanup),
        ));
        let helper = tasks.helper_namespace.as_str();
        let read_status = [
            format!(
                "scoreboard players set {} {TASK_OBJECTIVE} 0",
                task::TASK_STATUS_HOLDER
            ),
            format!(
                "execute if data storage {TASK_STORAGE} current.status run execute store result score {} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.status",
                task::TASK_STATUS_HOLDER
            ),
        ];
        let mut resume = vec![
            format!("function {helper}:__bs/task/prepare_segment"),
            read_status[0].clone(),
            read_status[1].clone(),
            format!(
                "execute if score {} {TASK_OBJECTIVE} matches 1 if data storage {TASK_STORAGE} current.cancel run function {helper}:__bs/task/cancel_current",
                task::TASK_STATUS_HOLDER
            ),
        ];
        resume.extend(read_status.iter().cloned());
        resume.push(format!(
            "execute if score {} {TASK_OBJECTIVE} matches 1 if data storage {TASK_STORAGE} current.cancel_propagated run function {helper}:__bs/task/cancel_propagated",
            task::TASK_STATUS_HOLDER
        ));
        resume.extend(read_status.iter().cloned());
        resume.push(format!(
            "execute if score {} {TASK_OBJECTIVE} matches 1 if score #__bs_failed bs.__runtime matches 1 run function {helper}:__bs/task/cancel_propagated",
            task::TASK_STATUS_HOLDER
        ));
        resume.extend(read_status.iter().cloned());
        resume.push(format!(
            "execute if score {} {TASK_OBJECTIVE} matches 1 unless data storage {TASK_STORAGE} current.cancel unless data storage {TASK_STORAGE} current.cancel_propagated if score #__bs_failed bs.__runtime matches 0 run function {helper}:__bs/task/drive",
            task::TASK_STATUS_HOLDER
        ));
        resume.extend(read_status.iter().cloned());
        resume.push(format!(
            "execute if score {} {TASK_OBJECTIVE} matches 1 run data modify storage {TASK_STORAGE} {main_path} set from storage {TASK_STORAGE} current",
            task::TASK_STATUS_HOLDER
        ));
        resume.push(format!(
            "execute if score {} {TASK_OBJECTIVE} matches 2..3 run function {namespace}:__bs/task/main_cleanup",
            task::TASK_STATUS_HOLDER
        ));
        self.files.push(file(
            &function_file_path(namespace, self.profile, "__bs/task/main_resume"),
            lines_to_text(&resume),
        ));
    }

    fn emit_sync_function(
        &mut self,
        function: &Function,
        vars_objective: &str,
        entry_kind: EntryKind,
    ) {
        let namespace = self.namespace;
        let mut next_temp = 0_u32;
        let optimize = self.optimize && !function_has_raw(function);
        let context = BlockContext {
            program: self.program,
            function,
            namespace,
            vars_objective,
            async_function: false,
            optimize,
            context: self.context,
        };
        let mut lines = Vec::new();
        if self.context.runtime_enabled {
            match entry_kind {
                EntryKind::Main | EntryKind::Hook => runtime::append_entry_reset(&mut lines),
                EntryKind::Public => runtime::append_public_entry_prologue(&mut lines),
                EntryKind::Normal => {}
            }
            runtime::append_failure_guard(&mut lines);
        }
        append_operations(
            &mut lines,
            self.program,
            function,
            vars_objective,
            &mut next_temp,
            &function.entry().operations,
            optimize,
            self.profile,
            &self.context,
        );
        append_terminator(&mut lines, function.entry(), None, &context, &mut next_temp);
        self.files.push(file(
            &function_path(namespace, function, self.profile),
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
                optimize,
                self.profile,
                &self.context,
            );
            append_terminator(&mut lines, block, None, &context, &mut next_temp);
            self.files.push(file(
                &block_path(namespace, &function.name, index, self.profile),
                lines_to_text(&lines),
            ));
        }
    }

    fn emit_event_hook(&mut self, index: usize, hook: &ir::Hook) {
        if hook.event == "player.target_hit" && !hook.payloads.is_empty() {
            self.emit_target_hit_hook(index, hook);
            return;
        }
        let Some(provider) = self.profile.hooks.advancement(&hook.event) else {
            return;
        };
        let trigger = provider.trigger;
        let requires_location = provider.requires_location;
        let namespace = self.namespace;
        let dispatch_id = format!("{namespace}:__bs/hooks/{index}");
        let handler = function_id(namespace, &hook.function);
        let dispatch = format!("advancement revoke @s only {dispatch_id}\nfunction {handler}\n");
        self.files.push(file(
            &function_file_path(namespace, self.profile, &format!("__bs/hooks/{index}")),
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
            &advancement_file_path(namespace, self.profile, &format!("__bs/hooks/{index}")),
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
                &function_file_path(
                    namespace,
                    self.profile,
                    &format!("__bs/hooks/{index}_{power}"),
                ),
                lines_to_text(&lines),
            ));
            let advancement = format!(
                "{{\"criteria\":{{\"event\":{{\"trigger\":\"minecraft:target_hit\",\"conditions\":{{\"signal_strength\":{power}}}}}}},\"rewards\":{{\"function\":{}}}}}\n",
                json_string(&dispatch)
            );
            self.files.push(file(
                &advancement_file_path(
                    namespace,
                    self.profile,
                    &format!("__bs/hooks/{index}_{power}"),
                ),
                advancement,
            ));
        }
    }
}

/// Pack-relative path of a function file.
fn function_path(namespace: &str, function: &Function, profile: &BackendProfile) -> String {
    let name = function_output_name(function);
    function_file_path(namespace, profile, &name)
}

fn function_file_path(namespace: &str, profile: &BackendProfile, name: &str) -> String {
    format!(
        "data/{namespace}/{}/{name}.mcfunction",
        profile.layout.functions
    )
}

fn advancement_file_path(namespace: &str, profile: &BackendProfile, name: &str) -> String {
    format!(
        "data/{namespace}/{}/{name}.json",
        profile.layout.advancements
    )
}

/// Minecraft function id of a function.
fn function_id(namespace: &str, function: &Function) -> String {
    format!("{namespace}:{}", function_output_name(function))
}

fn function_output_name(function: &Function) -> String {
    if function.name == "main" {
        "main".to_owned()
    } else if function.public {
        function
            .public_name
            .clone()
            .unwrap_or_else(|| function.name.clone())
    } else {
        format!("__bs/internal/{}", function.name)
    }
}

fn call_id(
    program: &Program,
    namespace: &str,
    function: &str,
    public_name: Option<&str>,
) -> String {
    let target_namespace = if namespace.is_empty() {
        &program.namespace
    } else {
        namespace
    };
    if target_namespace == program.namespace
        && let Some(target) = program
            .functions
            .iter()
            .find(|target| target.name == function)
    {
        return function_id(target_namespace, target);
    }
    if let Some(public_name) = public_name
        && !public_name.is_empty()
    {
        return format!("{target_namespace}:{public_name}");
    }
    format!("{target_namespace}:__bs/internal/{function}")
}

fn pack_meta(namespace: &str, profile: &BackendProfile) -> String {
    match profile.pack.format {
        PackFormat::Legacy { data, .. } => format!(
            "{{\n  \"pack\": {{\n    \"pack_format\": {data},\n    \"description\": \"{PACK_DESCRIPTION}: {namespace}\"\n  }}\n}}\n"
        ),
        PackFormat::Versioned {
            data_major,
            data_minor,
            ..
        } => format!(
            "{{\n  \"pack\": {{\n    \"min_format\": [{data_major}, {data_minor}],\n    \"max_format\": [{data_major}, {data_minor}],\n    \"description\": \"{PACK_DESCRIPTION}: {namespace}\"\n  }}\n}}\n"
        ),
    }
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
        | AnalyzedIntExpr::GameRule { .. }
        | AnalyzedIntExpr::StructField { .. }
        | AnalyzedIntExpr::StructCompare { .. }
        | AnalyzedIntExpr::ArrayIndex { .. }
        | AnalyzedIntExpr::ArrayLen { .. }
        | AnalyzedIntExpr::ValueCompare { .. } => true,
        AnalyzedIntExpr::Literal(_) | AnalyzedIntExpr::Local(_) => false,
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => uses_player_health(inner),
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => uses_player_health(left) || uses_player_health(right),
        AnalyzedIntExpr::Call { arguments, .. } => arguments.iter().any(uses_player_health_value),
    }
}

fn uses_player_health_value(value: &AnalyzedValueExpr) -> bool {
    match value {
        AnalyzedValueExpr::Scalar(expression) => uses_player_health(expression),
        AnalyzedValueExpr::Struct(expression) => uses_player_health_struct(expression),
        AnalyzedValueExpr::Array(expression) => uses_player_health_array(expression),
    }
}

fn uses_player_health_struct(expression: &AnalyzedStructExpr) -> bool {
    match expression {
        AnalyzedStructExpr::Local(_) => false,
        AnalyzedStructExpr::Field { base, .. } => uses_player_health_struct(base),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            uses_player_health_array(base) || uses_player_health(index)
        }
        AnalyzedStructExpr::Construct { fields, .. } => fields
            .iter()
            .any(|field| uses_player_health_value(&field.value)),
        AnalyzedStructExpr::Call { arguments, .. } => {
            arguments.iter().any(uses_player_health_value)
        }
    }
}

fn uses_player_health_array(expression: &AnalyzedArrayExpr) -> bool {
    match expression {
        AnalyzedArrayExpr::Local(_) => false,
        AnalyzedArrayExpr::Field { base, .. } => uses_player_health_struct(base),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            uses_player_health_array(base) || uses_player_health(index)
        }
        AnalyzedArrayExpr::Literal(elements) => elements.iter().any(uses_player_health_value),
        AnalyzedArrayExpr::Push { base, value } => {
            uses_player_health_array(base) || uses_player_health_value(value)
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            uses_player_health_array(left) || uses_player_health_array(right)
        }
        AnalyzedArrayExpr::Call { arguments, .. } => arguments.iter().any(uses_player_health_value),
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
            Operation::Call { arguments, .. } => arguments.iter().any(uses_player_health_value),
            Operation::Let { value, .. }
            | Operation::Assign { value, .. }
            | Operation::SetLocationScore { value, .. }
            | Operation::SetEntityScore { value, .. }
            | Operation::SetGlobalScore { value, .. } => uses_player_health(value),
            Operation::LetValue { .. }
            | Operation::AssignValue { .. }
            | Operation::SetField { .. }
            | Operation::SetIndex { .. } => true,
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
            Terminator::ReturnValue { value } => uses_player_health_value(value),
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

fn hook_init_lines(
    program: &Program,
    namespace: &str,
    vars_objective: &str,
    profile: &BackendProfile,
) -> Vec<String> {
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
        if let Some(provider) = profile.hooks.mined(&hook.event) {
            let block = provider.criterion;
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
#[allow(clippy::too_many_arguments)]
fn append_operations(
    lines: &mut Vec<String>,
    program: &Program,
    function: &Function,
    vars_objective: &str,
    next_temp: &mut u32,
    operations: &[Operation],
    optimize: bool,
    profile: &BackendProfile,
    context: &EmitContext<'_>,
) {
    let mut index = 0_usize;
    while index < operations.len() {
        if optimize {
            let mut end = index;
            while end < operations.len() && position_write(&operations[end]).is_some() {
                end += 1;
            }
            if end - index >= 2 {
                append_position_run(
                    lines,
                    program,
                    function,
                    vars_objective,
                    next_temp,
                    &operations[index..end],
                );
                index = end;
                continue;
            }
        }
        let operation = &operations[index];
        match operation {
            Operation::Tellraw { selector, text } => {
                let component = TextComponent::Text(text.clone()).encode(profile);
                lines.push(format!("tellraw {selector} {component}"));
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
                    optimize,
                    profile,
                    context,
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
                    optimize,
                    profile,
                    context,
                );
            }
            Operation::Raw { command } => lines.push(command.clone()),
            Operation::Proc { text } => {
                if !text.is_empty() {
                    lines.extend(text.split('\n').map(str::to_owned));
                }
            }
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
                if optimize
                    && emit_score_store_optimized(
                        lines,
                        program,
                        function,
                        vars_objective,
                        next_temp,
                        ScoreTarget::Location(key),
                        value,
                        context,
                    )
                {
                    index += 1;
                    continue;
                }
                let operand = emit_int_expression(
                    lines,
                    program,
                    value,
                    &function.name,
                    vars_objective,
                    next_temp,
                    optimize,
                    context,
                );
                append_set_location_score(lines, &program.namespace, key, operand, vars_objective);
            }
            Operation::SetEntityScore { key, value } => {
                if optimize
                    && emit_score_store_optimized(
                        lines,
                        program,
                        function,
                        vars_objective,
                        next_temp,
                        ScoreTarget::Entity(key),
                        value,
                        context,
                    )
                {
                    index += 1;
                    continue;
                }
                let operand = emit_int_expression(
                    lines,
                    program,
                    value,
                    &function.name,
                    vars_objective,
                    next_temp,
                    optimize,
                    context,
                );
                append_set_entity_score(lines, &program.namespace, key, operand, vars_objective);
            }
            Operation::SetGlobalScore { key, value } => {
                if optimize
                    && emit_score_store_optimized(
                        lines,
                        program,
                        function,
                        vars_objective,
                        next_temp,
                        ScoreTarget::Global(key),
                        value,
                        context,
                    )
                {
                    index += 1;
                    continue;
                }
                let operand = emit_int_expression(
                    lines,
                    program,
                    value,
                    &function.name,
                    vars_objective,
                    next_temp,
                    optimize,
                    context,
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
                namespace,
                public_name,
                arguments,
            } => {
                append_call_operation(
                    lines,
                    program,
                    &function.name,
                    vars_objective,
                    next_temp,
                    callee,
                    namespace,
                    public_name.as_deref(),
                    arguments,
                    optimize,
                    context,
                );
            }
            Operation::Spawn {
                slot,
                function: callee,
                namespace,
                public_name,
                arguments,
                return_type,
            } => append_spawn_operation(
                lines,
                program,
                function,
                vars_objective,
                next_temp,
                *slot,
                callee,
                namespace,
                public_name.as_deref(),
                arguments,
                return_type.as_ref(),
                optimize,
                context,
            ),
            Operation::TaskCancel { task } => append_task_cancel_operation(
                lines,
                program,
                function,
                vars_objective,
                next_temp,
                task,
                optimize,
                context,
            ),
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
                context,
            ),
            Operation::ExecuteMatrix {
                branches,
                function: callee,
            } => append_execute_matrix(lines, program, function, branches, callee, context),
            Operation::ExecuteAtNearestBlock {
                block,
                radius,
                function: callee,
            } => append_execute_at_nearest_block(lines, program, block, *radius, callee, context),
            Operation::ExecuteAtEachBlock {
                block,
                radius,
                function: callee,
            } => append_execute_at_each_block(lines, program, block, *radius, callee, context),
            Operation::ExecuteAtTargetBlock {
                block,
                function: callee,
            } => append_execute_at_target_block(lines, program, block, callee, context),
            Operation::LetValue { slot, value } | Operation::AssignValue { slot, value } => {
                let storage = aggregate_storage_id(&program.namespace);
                let destination = aggregate_slot_path(&function.name, *slot);
                let target_ty = function
                    .local_types
                    .get(usize::try_from(*slot).unwrap_or(usize::MAX))
                    .cloned();
                let shape = target_ty
                    .as_ref()
                    .map_or(0, |ty| context.tasks.map_or(0, |tasks| tasks.shape_of(ty)));
                if shape != 0 {
                    let scratch = allocate_aggregate_temp(next_temp, &function.name);
                    emit_value_into_storage_typed(
                        lines,
                        program,
                        value,
                        &function.name,
                        vars_objective,
                        next_temp,
                        &storage,
                        &scratch,
                        target_ty.as_ref(),
                        context,
                    );
                    if let Some(ty) = &target_ty {
                        emit_release_storage_value(
                            lines,
                            program,
                            &storage,
                            &destination,
                            ty,
                            context,
                            true,
                        );
                    }
                    emit_move_aggregate(lines, &storage, &destination, &storage, &scratch);
                } else {
                    emit_value_into_storage(
                        lines,
                        program,
                        value,
                        &function.name,
                        vars_objective,
                        next_temp,
                        &storage,
                        &destination,
                        context,
                    );
                }
            }
            Operation::SetField {
                slot,
                fields,
                value,
            } => {
                let storage = aggregate_storage_id(&program.namespace);
                let mut destination = aggregate_slot_path(&function.name, *slot);
                for field in fields {
                    destination.push('.');
                    destination.push_str(field);
                }
                let target_ty = function
                    .local_types
                    .get(usize::try_from(*slot).unwrap_or(usize::MAX))
                    .cloned()
                    .and_then(|ty| field_path_type(program, &ty, fields));
                let shape = target_ty
                    .as_ref()
                    .map_or(0, |ty| context.tasks.map_or(0, |tasks| tasks.shape_of(ty)));
                if shape != 0 {
                    let scratch = allocate_aggregate_temp(next_temp, &function.name);
                    emit_value_into_storage_typed(
                        lines,
                        program,
                        value,
                        &function.name,
                        vars_objective,
                        next_temp,
                        &storage,
                        &scratch,
                        target_ty.as_ref(),
                        context,
                    );
                    if let Some(ty) = &target_ty {
                        emit_release_storage_value(
                            lines,
                            program,
                            &storage,
                            &destination,
                            ty,
                            context,
                            true,
                        );
                    }
                    emit_move_aggregate(lines, &storage, &destination, &storage, &scratch);
                } else {
                    emit_value_into_storage(
                        lines,
                        program,
                        value,
                        &function.name,
                        vars_objective,
                        next_temp,
                        &storage,
                        &destination,
                        context,
                    );
                }
            }
            Operation::SetIndex {
                slot,
                fields,
                index,
                value,
            } => {
                emit_set_index(
                    lines,
                    program,
                    function,
                    vars_objective,
                    next_temp,
                    *slot,
                    fields,
                    index,
                    value,
                    context,
                );
            }
            Operation::Let { slot, value } | Operation::Assign { slot, value } => {
                let local_ty = function
                    .local_types
                    .get(usize::try_from(*slot).unwrap_or(usize::MAX))
                    .cloned();
                if matches!(local_ty, Some(CheckedType::Task(_))) {
                    let holder = local_holder(&function.name, *slot);
                    let new_value = emit_task_scalar_owned(
                        lines,
                        program,
                        value,
                        &function.name,
                        vars_objective,
                        next_temp,
                        optimize,
                        context,
                    );
                    if let Some(tasks) = context.tasks {
                        emit_task_release_score(lines, &holder, vars_objective, tasks);
                    }
                    lines.push(format!(
                        "scoreboard players operation {holder} {vars_objective} = {new_value} {vars_objective}"
                    ));
                    lines.push(format!(
                        "scoreboard players set {new_value} {vars_objective} 0"
                    ));
                    index += 1;
                    continue;
                }
                if optimize
                    && emit_local_store_optimized(
                        lines,
                        program,
                        function,
                        vars_objective,
                        next_temp,
                        *slot,
                        value,
                        context,
                    )
                {
                    index += 1;
                    continue;
                }
                let operand = emit_int_expression(
                    lines,
                    program,
                    value,
                    &function.name,
                    vars_objective,
                    next_temp,
                    optimize,
                    context,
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
        index += 1;
    }
}

enum PositionWriteKind<'a> {
    Local(u32),
    Entity(&'a str),
    Global(&'a str),
    Location(&'a str),
}

struct PositionWrite<'a> {
    kind: PositionWriteKind<'a>,
    axis: u8,
}

fn position_write(operation: &Operation) -> Option<PositionWrite<'_>> {
    match operation {
        Operation::Let {
            slot,
            value: AnalyzedIntExpr::PositionInt { axis },
        }
        | Operation::Assign {
            slot,
            value: AnalyzedIntExpr::PositionInt { axis },
        } => Some(PositionWrite {
            kind: PositionWriteKind::Local(*slot),
            axis: *axis,
        }),
        Operation::SetEntityScore {
            key,
            value: AnalyzedIntExpr::PositionInt { axis },
        } => Some(PositionWrite {
            kind: PositionWriteKind::Entity(key),
            axis: *axis,
        }),
        Operation::SetGlobalScore {
            key,
            value: AnalyzedIntExpr::PositionInt { axis },
        } => Some(PositionWrite {
            kind: PositionWriteKind::Global(key),
            axis: *axis,
        }),
        Operation::SetLocationScore {
            key,
            value: AnalyzedIntExpr::PositionInt { axis },
        } => Some(PositionWrite {
            kind: PositionWriteKind::Location(key),
            axis: *axis,
        }),
        _ => None,
    }
}

fn append_position_run(
    lines: &mut Vec<String>,
    program: &Program,
    function: &Function,
    vars_objective: &str,
    next_temp: &mut u32,
    operations: &[Operation],
) {
    let marker_temp = allocate_temp(next_temp, &function.name);
    let tag = format!(
        "bsposf_{}_{}",
        sanitize_tag_part(&program.namespace),
        sanitize_tag_part(&marker_temp)
    );
    lines.push(format!(
        "summon minecraft:marker ~ ~ ~ {{Tags:[\"{tag}\"]}}"
    ));
    let selector =
        format!("@e[type=minecraft:marker,tag={tag},limit=1,sort=nearest,distance=..0.01]");
    for operation in operations {
        let Some(write) = position_write(operation) else {
            continue;
        };
        let (destination, destination_objective) = match write.kind {
            PositionWriteKind::Local(slot) => (
                local_holder(&function.name, slot),
                vars_objective.to_owned(),
            ),
            PositionWriteKind::Entity(key) => (
                "@s".to_owned(),
                entity_score_objective(&program.namespace, key),
            ),
            PositionWriteKind::Global(key) => (
                global_score_holder().to_owned(),
                global_score_objective(&program.namespace, key),
            ),
            PositionWriteKind::Location(key) => {
                let location_tag = location_score_tag(&program.namespace, key);
                let objective = location_score_objective(&program.namespace, key);
                ensure_location_marker(lines, &location_tag, &objective);
                (
                    format!("@e[type=minecraft:marker,tag={location_tag},distance=..0.1,limit=1]"),
                    objective,
                )
            }
        };
        assign_literal(lines, &destination, &destination_objective, 0);
        lines.push(format!(
            "execute store result score {destination} {destination_objective} run data get entity {selector} Pos[{}]",
            write.axis
        ));
    }
    lines.push(format!("kill @e[type=minecraft:marker,tag={tag}]"));
}

enum EvaluatedArgument {
    Scalar(String),
    Aggregate(String),
    OwnedScalar(String),
    OwnedAggregate(String),
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn emit_runtime_call(
    lines: &mut Vec<String>,
    program: &Program,
    caller_function: &str,
    caller_objective: &str,
    next_temp: &mut u32,
    callee: &str,
    namespace: &str,
    public_name: Option<&str>,
    arguments: &[AnalyzedValueExpr],
    optimize: bool,
    context: &EmitContext<'_>,
) -> CallResultSource {
    let target_namespace = if namespace.is_empty() {
        program.namespace.as_str()
    } else {
        namespace
    };
    let target_objective = format!("bs.{target_namespace}.vars");
    let target_storage = aggregate_storage_id(target_namespace);
    let caller_storage = aggregate_storage_id(&program.namespace);
    let result_shape = context
        .tasks
        .map_or(0, |tasks| tasks.return_shape(target_namespace, callee));
    let result_ty = context
        .tasks
        .and_then(|tasks| tasks.signature(target_namespace, callee))
        .and_then(|signature| signature.return_type.clone());
    if let Some(tasks) = context.tasks
        && result_shape != 0
    {
        if result_ty.as_ref().is_some_and(CheckedType::is_scalar) {
            let holder = result_holder(callee);
            emit_task_release_score(lines, &holder, &target_objective, tasks);
        } else {
            let path = aggregate_result_path(callee);
            emit_task_shape_at(
                lines,
                &target_storage,
                &path,
                result_shape,
                task::TASK_RELEASE,
                tasks,
            );
            lines.push(format!(
                "execute if data storage {target_storage} {path} run data remove storage {target_storage} {path}"
            ));
        }
    }
    let parameter_types = callee_parameter_types(program, namespace, callee, context);
    let mut evaluated = Vec::with_capacity(arguments.len());
    for (argument_index, argument) in arguments.iter().enumerate() {
        let expected = parameter_types.get(argument_index);
        match argument {
            AnalyzedValueExpr::Scalar(expression) => {
                if expected.is_some_and(|ty| matches!(ty, CheckedType::Task(_))) {
                    let owned = emit_task_scalar_owned(
                        lines,
                        program,
                        expression,
                        caller_function,
                        caller_objective,
                        next_temp,
                        optimize,
                        context,
                    );
                    evaluated.push(EvaluatedArgument::OwnedScalar(owned));
                } else {
                    let operand = emit_int_expression(
                        lines,
                        program,
                        expression,
                        caller_function,
                        caller_objective,
                        next_temp,
                        optimize,
                        context,
                    );
                    let temp = allocate_temp(next_temp, caller_function);
                    copy_operand(lines, &temp, caller_objective, operand, caller_objective);
                    evaluated.push(EvaluatedArgument::Scalar(temp));
                }
            }
            AnalyzedValueExpr::Struct(_) | AnalyzedValueExpr::Array(_) => {
                let shape =
                    expected.map_or(0, |ty| context.tasks.map_or(0, |tasks| tasks.shape_of(ty)));
                let temp = allocate_aggregate_temp(next_temp, caller_function);
                if shape != 0 && expected.is_some() {
                    emit_value_into_storage_typed(
                        lines,
                        program,
                        argument,
                        caller_function,
                        caller_objective,
                        next_temp,
                        &caller_storage,
                        &temp,
                        expected,
                        context,
                    );
                    evaluated.push(EvaluatedArgument::OwnedAggregate(temp));
                } else {
                    emit_value_into_storage(
                        lines,
                        program,
                        argument,
                        caller_function,
                        caller_objective,
                        next_temp,
                        &caller_storage,
                        &temp,
                        context,
                    );
                    evaluated.push(EvaluatedArgument::Aggregate(temp));
                }
            }
        }
    }
    let layout = context.layout(target_namespace, callee);
    let cyclic = layout.is_some_and(|layout| layout.cyclic);
    let result_kind = layout.map_or(ResultKind::Scalar, |layout| layout.result_kind);
    let runtime_enabled = context.runtime_enabled;
    if runtime_enabled {
        runtime::append_failure_guard(lines);
        runtime::append_depth_guard(lines, context);
        runtime::append_depth_increment(lines);
        if cyclic && let Some(layout) = layout {
            runtime::append_frame_push(
                lines,
                layout,
                callee,
                target_namespace,
                &target_objective,
                &target_storage,
            );
        }
    }
    for (index, argument) in evaluated.iter().enumerate() {
        let slot = u32::try_from(index).unwrap_or(u32::MAX);
        match argument {
            EvaluatedArgument::Scalar(holder) | EvaluatedArgument::OwnedScalar(holder) => {
                lines.push(format!(
                    "scoreboard players operation {} {target_objective} = {holder} {caller_objective}",
                    local_holder(callee, slot)
                ));
                if matches!(argument, EvaluatedArgument::OwnedScalar(_)) {
                    lines.push(format!(
                        "scoreboard players set {holder} {caller_objective} 0"
                    ));
                }
            }
            EvaluatedArgument::Aggregate(path) => {
                let destination = aggregate_slot_path(callee, slot);
                copy_storage_value_between(
                    lines,
                    &target_storage,
                    &destination,
                    &caller_storage,
                    path,
                );
            }
            EvaluatedArgument::OwnedAggregate(path) => {
                let destination = aggregate_slot_path(callee, slot);
                copy_storage_value_between(
                    lines,
                    &target_storage,
                    &destination,
                    &caller_storage,
                    path,
                );
                lines.push(format!(
                    "execute if data storage {caller_storage} {path} run data remove storage {caller_storage} {path}"
                ));
            }
        }
    }
    lines.push(format!(
        "function {}",
        call_id(program, namespace, callee, public_name)
    ));
    if runtime_enabled {
        runtime::append_depth_decrement(lines);
        match result_kind {
            ResultKind::Scalar => {
                lines.push(format!(
                    "scoreboard players operation {ret} {runtime_obj} = {holder} {target_objective}",
                    ret = runtime::RETURN_HOLDER,
                    runtime_obj = runtime::RUNTIME_OBJECTIVE,
                    holder = result_holder(callee),
                ));
            }
            ResultKind::Aggregate => {
                let source = aggregate_result_path(callee);
                lines.push(format!(
                    "execute unless score {failed} {runtime_obj} matches 1 if data storage {target_storage} {source} run data modify storage {frames} ret set from storage {target_storage} {source}",
                    failed = runtime::FAILED_HOLDER,
                    runtime_obj = runtime::RUNTIME_OBJECTIVE,
                    frames = runtime::FRAMES_STORAGE,
                ));
            }
            ResultKind::Void => {}
        }
        if result_shape != 0 {
            if result_ty.as_ref().is_some_and(CheckedType::is_scalar) {
                lines.push(format!(
                    "scoreboard players set {holder} {target_objective} 0",
                    holder = result_holder(callee),
                ));
            } else {
                let source = aggregate_result_path(callee);
                lines.push(format!(
                    "execute if data storage {target_storage} {source} run data remove storage {target_storage} {source}"
                ));
            }
        }
        if cyclic && let Some(layout) = layout {
            runtime::append_frame_pop(
                lines,
                layout,
                callee,
                target_namespace,
                &target_objective,
                &target_storage,
            );
        }
        runtime::append_failure_guard(lines);
        if result_shape != 0 {
            match result_kind {
                ResultKind::Scalar => {
                    let destination = allocate_temp(next_temp, caller_function);
                    lines.push(format!(
                        "scoreboard players operation {destination} {caller_objective} = {ret} {runtime_obj}",
                        ret = runtime::RETURN_HOLDER,
                        runtime_obj = runtime::RUNTIME_OBJECTIVE,
                    ));
                    return CallResultSource::Scalar {
                        holder: destination,
                        objective: caller_objective.to_owned(),
                    };
                }
                ResultKind::Aggregate => {
                    let destination = allocate_aggregate_temp(next_temp, caller_function);
                    lines.push(format!(
                        "execute if data storage {frames} ret run data modify storage {caller_storage} {destination} set from storage {frames} ret",
                        frames = runtime::FRAMES_STORAGE,
                    ));
                    return CallResultSource::Aggregate {
                        storage: caller_storage,
                        path: destination,
                    };
                }
                ResultKind::Void => return CallResultSource::Void,
            }
        }
        match result_kind {
            ResultKind::Scalar => {
                let destination = allocate_temp(next_temp, caller_function);
                lines.push(format!(
                    "scoreboard players operation {destination} {caller_objective} = {ret} {runtime_obj}",
                    ret = runtime::RETURN_HOLDER,
                    runtime_obj = runtime::RUNTIME_OBJECTIVE,
                ));
                return CallResultSource::Scalar {
                    holder: destination,
                    objective: caller_objective.to_owned(),
                };
            }
            ResultKind::Aggregate => {
                let destination = allocate_aggregate_temp(next_temp, caller_function);
                lines.push(format!(
                    "execute if data storage {frames} ret run data modify storage {caller_storage} {destination} set from storage {frames} ret",
                    frames = runtime::FRAMES_STORAGE,
                ));
                return CallResultSource::Aggregate {
                    storage: caller_storage,
                    path: destination,
                };
            }
            ResultKind::Void => return CallResultSource::Void,
        }
    }
    if result_shape != 0 && context.tasks.is_some() {
        return match result_kind {
            ResultKind::Scalar => {
                let destination = allocate_temp(next_temp, caller_function);
                lines.push(format!(
                    "scoreboard players operation {destination} {caller_objective} = {holder} {target_objective}",
                    holder = result_holder(callee),
                ));
                lines.push(format!(
                    "scoreboard players set {holder} {target_objective} 0",
                    holder = result_holder(callee),
                ));
                CallResultSource::Scalar {
                    holder: destination,
                    objective: caller_objective.to_owned(),
                }
            }
            ResultKind::Aggregate => {
                let destination = allocate_aggregate_temp(next_temp, caller_function);
                let source = aggregate_result_path(callee);
                lines.push(format!(
                    "execute if data storage {target_storage} {source} run data modify storage {caller_storage} {destination} set from storage {target_storage} {source}"
                ));
                lines.push(format!(
                    "execute if data storage {target_storage} {source} run data remove storage {target_storage} {source}"
                ));
                CallResultSource::Aggregate {
                    storage: caller_storage,
                    path: destination,
                }
            }
            ResultKind::Void => CallResultSource::Void,
        };
    }
    match result_kind {
        ResultKind::Scalar => CallResultSource::Scalar {
            holder: result_holder(callee),
            objective: target_objective,
        },
        ResultKind::Aggregate => CallResultSource::Aggregate {
            storage: target_storage,
            path: aggregate_result_path(callee),
        },
        ResultKind::Void => CallResultSource::Void,
    }
}

#[allow(clippy::too_many_arguments)]
fn append_call_operation(
    lines: &mut Vec<String>,
    program: &Program,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
    callee: &str,
    namespace: &str,
    public_name: Option<&str>,
    arguments: &[AnalyzedValueExpr],
    optimize: bool,
    context: &EmitContext<'_>,
) {
    let _ = emit_runtime_call(
        lines,
        program,
        function,
        vars_objective,
        next_temp,
        callee,
        namespace,
        public_name,
        arguments,
        optimize,
        context,
    );
}

#[allow(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    clippy::needless_pass_by_value
)]
fn append_spawn_operation(
    lines: &mut Vec<String>,
    program: &Program,
    function: &Function,
    vars_objective: &str,
    next_temp: &mut u32,
    slot: u32,
    callee: &str,
    namespace: &str,
    _public_name: Option<&str>,
    arguments: &[AnalyzedValueExpr],
    return_type: Option<&CheckedType>,
    optimize: bool,
    context: &EmitContext<'_>,
) {
    let Some(tasks) = context.tasks else {
        return;
    };
    let target_namespace = if namespace.is_empty() {
        program.namespace.as_str()
    } else {
        namespace
    };
    let Some(callee_id) = tasks.function_id(target_namespace, callee) else {
        return;
    };
    let caller_storage = aggregate_storage_id(&program.namespace);
    let parameter_types = callee_parameter_types(program, namespace, callee, context);
    let mut evaluated: Vec<(bool, String, bool)> = Vec::new();
    for (argument_index, argument) in arguments.iter().enumerate() {
        let expected = parameter_types.get(argument_index);
        match argument {
            AnalyzedValueExpr::Scalar(expression) => {
                if expected.is_some_and(|ty| matches!(ty, CheckedType::Task(_))) {
                    let owned = emit_task_scalar_owned(
                        lines,
                        program,
                        expression,
                        &function.name,
                        vars_objective,
                        next_temp,
                        optimize,
                        context,
                    );
                    evaluated.push((true, owned, true));
                } else {
                    let operand = emit_int_expression(
                        lines,
                        program,
                        expression,
                        &function.name,
                        vars_objective,
                        next_temp,
                        optimize,
                        context,
                    );
                    let temp = allocate_temp(next_temp, &function.name);
                    copy_operand(lines, &temp, vars_objective, operand, vars_objective);
                    evaluated.push((true, temp, false));
                }
            }
            AnalyzedValueExpr::Struct(_) | AnalyzedValueExpr::Array(_) => {
                let shape =
                    expected.map_or(0, |ty| context.tasks.map_or(0, |tasks| tasks.shape_of(ty)));
                let temp = allocate_aggregate_temp(next_temp, &function.name);
                if shape != 0 && expected.is_some() {
                    emit_value_into_storage_typed(
                        lines,
                        program,
                        argument,
                        &function.name,
                        vars_objective,
                        next_temp,
                        &caller_storage,
                        &temp,
                        expected,
                        context,
                    );
                    evaluated.push((false, temp, true));
                } else {
                    emit_value_into_storage(
                        lines,
                        program,
                        argument,
                        &function.name,
                        vars_objective,
                        next_temp,
                        &caller_storage,
                        &temp,
                        context,
                    );
                    evaluated.push((false, temp, false));
                }
            }
        }
    }
    let helper = tasks.helper_namespace.as_str();
    let limit = context.max_concurrent_tasks.max(1);
    lines.push(format!(
        "execute if score {} {TASK_OBJECTIVE} matches {limit}.. run function {helper}:__bs/fail/task_limit",
        task::TASK_ACTIVE_HOLDER
    ));
    lines.push(format!(
        "execute if score {} {} matches 1 run return 0",
        runtime::FAILED_HOLDER,
        runtime::RUNTIME_OBJECTIVE
    ));
    lines.push(format!("function {}", tasks.helper_id("alloc")));
    lines.push(format!(
        "execute if score {} {TASK_OBJECTIVE} matches 0 run function {helper}:__bs/fail/task_limit",
        task::TASK_NEW_SLOT_HOLDER
    ));
    lines.push(format!(
        "execute if score {} {TASK_OBJECTIVE} matches 0 run return 0",
        task::TASK_NEW_SLOT_HOLDER
    ));
    lines.push(format!("function {}", tasks.helper_id("capture_context")));
    let sync_saved_handle = if function.is_async {
        let holder = local_holder(&function.name, slot);
        emit_task_release_score(lines, &holder, vars_objective, tasks);
        lines.push(format!(
            "function {}:__bs/async/{}/save",
            program.namespace, function.name
        ));
        lines.push(format!(
            "execute store result storage {TASK_STORAGE} current.frames[0].scalars.l{slot} int 1 run scoreboard players get {} {TASK_OBJECTIVE}",
            task::TASK_NEW_SLOT_HOLDER
        ));
        None
    } else {
        let holder = allocate_temp(next_temp, &function.name);
        lines.push(format!(
            "scoreboard players operation {holder} {vars_objective} = {} {TASK_OBJECTIVE}",
            task::TASK_NEW_SLOT_HOLDER
        ));
        let local = local_holder(&function.name, slot);
        emit_task_release_score(lines, &local, vars_objective, tasks);
        Some(holder)
    };
    lines.push(format!(
        "execute unless data storage {TASK_STORAGE} current run data modify storage {TASK_STORAGE} current set value {{}}"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} saved insert 0 value {{}}"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} saved[0].current set from storage {TASK_STORAGE} current"
    ));
    lines.push(format!(
        "execute store result storage {TASK_STORAGE} saved[0].depth int 1 run scoreboard players get {} {}",
        runtime::DEPTH_HOLDER,
        runtime::RUNTIME_OBJECTIVE
    ));
    lines.push(format!(
        "execute store result storage {TASK_STORAGE} saved[0].failed int 1 run scoreboard players get {} {}",
        runtime::FAILED_HOLDER,
        runtime::RUNTIME_OBJECTIVE
    ));
    lines.push(format!(
        "execute if data storage {} frames run data modify storage {TASK_STORAGE} saved[0].frames set from storage {} frames",
        runtime::FRAMES_STORAGE,
        runtime::FRAMES_STORAGE
    ));
    lines.push(format!(
        "execute unless data storage {} frames run data modify storage {TASK_STORAGE} saved[0].frames set value {{}}",
        runtime::FRAMES_STORAGE
    ));
    lines.push(format!(
        "scoreboard players add {} {TASK_OBJECTIVE} 1",
        task::TASK_ACTIVE_HOLDER
    ));
    let kind = task::result_kind(return_type);
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current set value {{}}"
    ));
    lines.push(format!(
        "execute store result storage {TASK_STORAGE} current.id int 1 run scoreboard players get {} {TASK_OBJECTIVE}",
        task::TASK_NEW_SLOT_HOLDER
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.status set value 1"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.active set value 1b"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.result_kind set value {}",
        kind.as_i32()
    ));
    let result_shape = tasks.return_shape(target_namespace, callee);
    if result_shape != 0 {
        lines.push(format!(
            "data modify storage {TASK_STORAGE} current.result_shape set value {result_shape}"
        ));
    }
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.action set value 0"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames set value [{{}}]"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].fn set value {callee_id}"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].state set value 0"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].scalars set value {{}}"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].aggregates set value {{}}"
    ));
    for (index, (is_scalar, path, owned)) in evaluated.iter().enumerate() {
        if *is_scalar {
            lines.push(format!(
                "execute store result storage {TASK_STORAGE} current.frames[0].scalars.l{index} int 1 run scoreboard players get {path} {vars_objective}"
            ));
            if *owned {
                lines.push(format!("scoreboard players set {path} {vars_objective} 0"));
            }
        } else {
            lines.push(format!(
                "data modify storage {TASK_STORAGE} current.frames[0].aggregates.s{index} set from storage {caller_storage} {path}"
            ));
            if *owned {
                lines.push(format!(
                    "execute if data storage {caller_storage} {path} run data remove storage {caller_storage} {path}"
                ));
            }
        }
    }
    lines.push(format!("function {helper}:__bs/task/prepare_segment"));
    lines.push(format!("function {}", tasks.helper_id("drive")));
    lines.push(format!("function {}", tasks.helper_id("finalize_task")));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current set from storage {TASK_STORAGE} saved[0].current"
    ));
    lines.push(format!(
        "execute store result score {} {} run data get storage {TASK_STORAGE} saved[0].depth",
        runtime::DEPTH_HOLDER,
        runtime::RUNTIME_OBJECTIVE
    ));
    lines.push(format!(
        "execute store result score {} {} run data get storage {TASK_STORAGE} saved[0].failed",
        runtime::FAILED_HOLDER,
        runtime::RUNTIME_OBJECTIVE
    ));
    lines.push(format!(
        "data modify storage {} frames set from storage {TASK_STORAGE} saved[0].frames",
        runtime::FRAMES_STORAGE
    ));
    lines.push(format!("data remove storage {TASK_STORAGE} saved[0]"));
    if function.is_async {
        lines.push(format!(
            "function {}:__bs/async/{}/load",
            program.namespace, function.name
        ));
    } else if let Some(holder) = sync_saved_handle {
        assign_holder(
            lines,
            &local_holder(&function.name, slot),
            Operand::Holder(holder),
            vars_objective,
        );
    }
    lines.push(format!(
        "execute if score {} {} matches 1 run return 0",
        runtime::FAILED_HOLDER,
        runtime::RUNTIME_OBJECTIVE
    ));
}

#[allow(clippy::too_many_arguments)]
fn append_task_cancel_operation(
    lines: &mut Vec<String>,
    program: &Program,
    function: &Function,
    vars_objective: &str,
    next_temp: &mut u32,
    task_expression: &AnalyzedIntExpr,
    optimize: bool,
    context: &EmitContext<'_>,
) {
    let Some(tasks) = context.tasks else {
        return;
    };
    let operand = emit_int_expression(
        lines,
        program,
        task_expression,
        &function.name,
        vars_objective,
        next_temp,
        optimize,
        context,
    );
    let holder = materialize(lines, operand, &function.name, vars_objective, next_temp);
    lines.push(format!(
        "scoreboard players operation {} {TASK_OBJECTIVE} = {holder} {vars_objective}",
        task::TASK_HANDLE_HOLDER
    ));
    lines.push(format!(
        "scoreboard players set {} {TASK_OBJECTIVE} 0",
        task::TASK_CUR_ID_HOLDER
    ));
    lines.push(format!(
        "execute if data storage {TASK_STORAGE} current.id run execute store result score {} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.id",
        task::TASK_CUR_ID_HOLDER
    ));
    lines.push(format!("function {}", tasks.helper_id("request_cancel")));
}

fn append_execute_invocation(
    lines: &mut Vec<String>,
    program: &Program,
    target: &Function,
    body: Vec<String>,
    context: &EmitContext<'_>,
) {
    if !context.runtime_enabled {
        lines.extend(body);
        return;
    }
    let target_objective = format!("bs.{}.vars", program.namespace);
    let target_storage = aggregate_storage_id(&program.namespace);
    let layout = context.layout(&program.namespace, &target.name);
    let cyclic = layout.is_some_and(|layout| layout.cyclic);
    runtime::append_depth_guard(lines, context);
    runtime::append_depth_increment(lines);
    if cyclic && let Some(layout) = layout {
        runtime::append_frame_push(
            lines,
            layout,
            &target.name,
            &program.namespace,
            &target_objective,
            &target_storage,
        );
    }
    lines.extend(body);
    runtime::append_depth_decrement(lines);
    if cyclic && let Some(layout) = layout {
        runtime::append_frame_pop(
            lines,
            layout,
            &target.name,
            &program.namespace,
            &target_objective,
            &target_storage,
        );
    }
    runtime::append_failure_guard(lines);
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
    context: &EmitContext<'_>,
) {
    let Some(target) = program
        .functions
        .iter()
        .find(|candidate| candidate.name == callee)
    else {
        return;
    };
    let body = execute_block_lines(
        program,
        function,
        selector,
        position,
        dimension,
        at_anchor,
        at_selector,
        target,
    );
    append_execute_invocation(lines, program, target, body, context);
}

#[allow(clippy::too_many_arguments)]
fn execute_block_lines(
    program: &Program,
    function: &Function,
    selector: Option<&str>,
    position: Option<[i32; 3]>,
    dimension: Option<&str>,
    at_anchor: Option<u32>,
    at_selector: Option<&str>,
    target: &Function,
) -> Vec<String> {
    let target_id = function_id(&program.namespace, target);
    if selector.is_none()
        && position.is_none()
        && dimension.is_none()
        && at_anchor.is_none()
        && at_selector.is_none()
    {
        return vec![format!("function {target_id}")];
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
    vec![format!("{prefix} run function {target_id}")]
}

fn append_execute_matrix(
    lines: &mut Vec<String>,
    program: &Program,
    function: &Function,
    branches: &[AnalyzedExecuteBranch],
    callee: &str,
    context: &EmitContext<'_>,
) {
    let Some(target) = program
        .functions
        .iter()
        .find(|candidate| candidate.name == callee)
    else {
        return;
    };
    for branch in branches {
        let body = match branch {
            AnalyzedExecuteBranch::Block {
                selector,
                position,
                dimension,
                at_anchor,
                at_selector,
            } => execute_block_lines(
                program,
                function,
                selector.as_deref(),
                *position,
                dimension.as_deref(),
                *at_anchor,
                at_selector.as_deref(),
                target,
            ),
            AnalyzedExecuteBranch::AtNearestBlock { block, radius } => {
                execute_at_nearest_block_lines(program, target, block, *radius)
            }
            AnalyzedExecuteBranch::AtEachBlock { block, radius } => {
                execute_at_each_block_lines(program, target, block, *radius)
            }
            AnalyzedExecuteBranch::AtTargetBlock { block } => {
                execute_at_target_block_lines(program, target, block)
            }
        };
        append_execute_invocation(lines, program, target, body, context);
    }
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

fn predicate_file_path(namespace: &str, index: usize, profile: &BackendProfile) -> String {
    format!(
        "data/{namespace}/{}/__bs/predicate_{index}.json",
        profile.layout.predicates
    )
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
        Operand::Holder(holder) | Operand::Temp(holder) => {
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
        Operand::Holder(holder) | Operand::Temp(holder) => {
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
        Operand::Holder(source) | Operand::Temp(source) => {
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

fn target_block_tag(namespace: &str, function: &str) -> String {
    format!(
        "bstb_{}_{}",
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
    context: &EmitContext<'_>,
) {
    let Some(target) = program
        .functions
        .iter()
        .find(|candidate| candidate.name == callee)
    else {
        return;
    };
    let body = execute_at_nearest_block_lines(program, target, block, radius);
    append_execute_invocation(lines, program, target, body, context);
}

fn execute_at_nearest_block_lines(
    program: &Program,
    target: &Function,
    block: &str,
    radius: i32,
) -> Vec<String> {
    let tag = nearest_block_tag(&program.namespace, &target.name);
    let mut body = vec![format!("kill @e[type=minecraft:marker,tag={tag}]")];
    for (x, y, z) in nearest_block_offsets(radius) {
        body.push(format!(
            "execute align xyz positioned {} {} {} if block ~ ~ ~ {block} run summon minecraft:marker ~0.5 ~0.5 ~0.5 {{Tags:[\"{tag}\"]}}",
            relative_coordinate(x),
            relative_coordinate(y),
            relative_coordinate(z),
        ));
    }
    body.push(format!(
        "execute at @e[type=minecraft:marker,tag={tag},limit=1,sort=nearest,distance=..{radius}] run function {}",
        function_id(&program.namespace, target)
    ));
    body.push(format!("kill @e[type=minecraft:marker,tag={tag}]"));
    body
}

fn append_execute_at_each_block(
    lines: &mut Vec<String>,
    program: &Program,
    block: &str,
    radius: i32,
    callee: &str,
    context: &EmitContext<'_>,
) {
    let Some(target) = program
        .functions
        .iter()
        .find(|candidate| candidate.name == callee)
    else {
        return;
    };
    let body = execute_at_each_block_lines(program, target, block, radius);
    append_execute_invocation(lines, program, target, body, context);
}

fn execute_at_each_block_lines(
    program: &Program,
    target: &Function,
    block: &str,
    radius: i32,
) -> Vec<String> {
    let target_id = function_id(&program.namespace, target);
    let mut body = Vec::new();
    for (x, y, z) in nearest_block_offsets(radius) {
        body.push(format!(
            "execute align xyz positioned {} {} {} if block ~ ~ ~ {block} positioned ~0.5 ~0.5 ~0.5 run function {target_id}",
            relative_coordinate(x),
            relative_coordinate(y),
            relative_coordinate(z),
        ));
    }
    body
}

fn append_execute_at_target_block(
    lines: &mut Vec<String>,
    program: &Program,
    block: &str,
    callee: &str,
    context: &EmitContext<'_>,
) {
    let Some(target) = program
        .functions
        .iter()
        .find(|candidate| candidate.name == callee)
    else {
        return;
    };
    let body = execute_at_target_block_lines(program, target, block);
    append_execute_invocation(lines, program, target, body, context);
}

fn execute_at_target_block_lines(program: &Program, target: &Function, block: &str) -> Vec<String> {
    let tag = target_block_tag(&program.namespace, &target.name);
    let mut body = vec![format!("kill @e[type=minecraft:marker,tag={tag}]")];
    // Markers sit on the eye ray, so sorting from the eye selects the first
    // matching sample; the final align restores the block-center position.
    for step in 1..=TARGET_BLOCK_STEPS {
        let hundredths = step * TARGET_BLOCK_STEP_HUNDREDTHS;
        let distance = format!("{}.{:02}", hundredths / 100, hundredths % 100);
        body.push(format!(
            "execute anchored eyes positioned ^ ^ ^{distance} if block ~ ~ ~ {block} run summon minecraft:marker ~ ~ ~ {{Tags:[\"{tag}\"]}}"
        ));
    }
    body.push(format!(
        "execute anchored eyes positioned ^ ^ ^0 at @e[type=minecraft:marker,tag={tag},limit=1,sort=nearest,distance=..{TARGET_BLOCK_DISTANCE}] align xyz positioned ~0.5 ~0.5 ~0.5 anchored feet run function {}",
        function_id(&program.namespace, target)
    ));
    body.push(format!("kill @e[type=minecraft:marker,tag={tag}]"));
    body
}

const TARGET_BLOCK_STEP_HUNDREDTHS: u32 = 5;
const TARGET_BLOCK_STEPS: u32 = 120;
const TARGET_BLOCK_DISTANCE: u32 = 6;

enum Operand {
    Literal(i32),
    Holder(String),
    Temp(String),
}

#[allow(clippy::too_many_arguments)]
fn append_tellraw_parts(
    lines: &mut Vec<String>,
    program: &Program,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
    selector: &str,
    parts: &[AnalyzedTextPart],
    optimize: bool,
    profile: &BackendProfile,
    context: &EmitContext<'_>,
) {
    let components = render_text_components(
        lines,
        program,
        function,
        vars_objective,
        next_temp,
        parts,
        optimize,
        profile,
        context,
    );
    lines.push(format!("tellraw {selector} [{}]", components.join(",")));
}

#[allow(clippy::too_many_arguments)]
fn append_actionbar_parts(
    lines: &mut Vec<String>,
    program: &Program,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
    selector: &str,
    parts: &[AnalyzedTextPart],
    optimize: bool,
    profile: &BackendProfile,
    context: &EmitContext<'_>,
) {
    let components = render_text_components(
        lines,
        program,
        function,
        vars_objective,
        next_temp,
        parts,
        optimize,
        profile,
        context,
    );
    lines.push(format!(
        "title {selector} actionbar [{}]",
        components.join(",")
    ));
}

#[allow(clippy::too_many_arguments)]
fn render_text_components(
    lines: &mut Vec<String>,
    program: &Program,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
    parts: &[AnalyzedTextPart],
    optimize: bool,
    profile: &BackendProfile,
    context: &EmitContext<'_>,
) -> Vec<String> {
    let mut components = Vec::new();
    for part in parts {
        let component = match part {
            AnalyzedTextPart::Text(text) => TextComponent::Text(text.clone()),
            AnalyzedTextPart::Score(expression) => {
                let operand = emit_int_expression(
                    lines,
                    program,
                    expression,
                    function,
                    vars_objective,
                    next_temp,
                    optimize,
                    context,
                );
                match operand {
                    Operand::Holder(holder) | Operand::Temp(holder) => TextComponent::Score {
                        holder,
                        objective: vars_objective.to_owned(),
                    },
                    Operand::Literal(value) => TextComponent::Text(value.to_string()),
                }
            }
            AnalyzedTextPart::EntityNbtText { path } => TextComponent::Nbt { path: path.clone() },
        };
        components.push(component.encode(profile));
    }
    components
}

#[allow(clippy::too_many_arguments)]
fn emit_condition_flag_to_score(
    lines: &mut Vec<String>,
    program: &Program,
    condition: &AnalyzedCondition,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
    optimize: bool,
    context: &EmitContext<'_>,
    destination: &str,
    destination_objective: &str,
) {
    match condition {
        AnalyzedCondition::Bool(value) => {
            lines.push(format!(
                "scoreboard players set {destination} {destination_objective} {}",
                i32::from(*value)
            ));
        }
        AnalyzedCondition::Compare { op, left, right } => {
            let left = emit_int_expression(
                lines,
                program,
                left,
                function,
                vars_objective,
                next_temp,
                optimize,
                context,
            );
            let right = emit_int_expression(
                lines,
                program,
                right,
                function,
                vars_objective,
                next_temp,
                optimize,
                context,
            );
            if let (Operand::Literal(left), Operand::Literal(right)) = (&left, &right) {
                lines.push(format!(
                    "scoreboard players set {destination} {destination_objective} {}",
                    i32::from(compare_literal_ints(*op, *left, *right))
                ));
                return;
            }
            let left = materialize(lines, left, function, vars_objective, next_temp);
            let right = materialize(lines, right, function, vars_objective, next_temp);
            lines.push(format!(
                "scoreboard players set {destination} {destination_objective} 0"
            ));
            let test = match op {
                CompareOp::Lt => {
                    format!("if score {left} {vars_objective} < {right} {vars_objective}")
                }
                CompareOp::Le => {
                    format!("if score {left} {vars_objective} <= {right} {vars_objective}")
                }
                CompareOp::Gt => {
                    format!("if score {left} {vars_objective} > {right} {vars_objective}")
                }
                CompareOp::Ge => {
                    format!("if score {left} {vars_objective} >= {right} {vars_objective}")
                }
                CompareOp::Eq => {
                    format!("if score {left} {vars_objective} = {right} {vars_objective}")
                }
                CompareOp::Ne => {
                    format!("unless score {left} {vars_objective} = {right} {vars_objective}")
                }
            };
            lines.push(format!(
                "execute {test} run scoreboard players set {destination} {destination_objective} 1"
            ));
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn emit_boolean_expression(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    context: &EmitContext<'_>,
) -> Operand {
    match expression {
        AnalyzedIntExpr::Compare { op, left, right } => {
            let left = emit_int_expression(
                lines, program, left, function, objective, next_temp, false, context,
            );
            let right = emit_int_expression(
                lines, program, right, function, objective, next_temp, false, context,
            );
            if let (Operand::Literal(left), Operand::Literal(right)) = (&left, &right) {
                return Operand::Literal(i32::from(compare_literal_ints(*op, *left, *right)));
            }
            let left = materialize(lines, left, function, objective, next_temp);
            let right = materialize(lines, right, function, objective, next_temp);
            let destination = allocate_temp(next_temp, function);
            lines.push(format!(
                "scoreboard players set {destination} {objective} 0"
            ));
            let test = match op {
                CompareOp::Lt => format!("if score {left} {objective} < {right} {objective}"),
                CompareOp::Le => format!("if score {left} {objective} <= {right} {objective}"),
                CompareOp::Gt => format!("if score {left} {objective} > {right} {objective}"),
                CompareOp::Ge => format!("if score {left} {objective} >= {right} {objective}"),
                CompareOp::Eq => format!("if score {left} {objective} = {right} {objective}"),
                CompareOp::Ne => format!("unless score {left} {objective} = {right} {objective}"),
            };
            lines.push(format!(
                "execute {test} run scoreboard players set {destination} {objective} 1"
            ));
            Operand::Temp(destination)
        }
        AnalyzedIntExpr::Not(inner) => {
            let inner = emit_int_expression(
                lines, program, inner, function, objective, next_temp, false, context,
            );
            if let Operand::Literal(value) = inner {
                return Operand::Literal(i32::from(value == 0));
            }
            let inner = materialize(lines, inner, function, objective, next_temp);
            let destination = allocate_temp(next_temp, function);
            lines.push(format!(
                "scoreboard players set {destination} {objective} 0"
            ));
            lines.push(format!(
                "execute if score {inner} {objective} matches 0 run scoreboard players set {destination} {objective} 1"
            ));
            Operand::Temp(destination)
        }
        AnalyzedIntExpr::And(left, right) | AnalyzedIntExpr::Or(left, right) => {
            let is_and = matches!(expression, AnalyzedIntExpr::And(..));
            let left = emit_int_expression(
                lines, program, left, function, objective, next_temp, false, context,
            );
            let right = emit_int_expression(
                lines, program, right, function, objective, next_temp, false, context,
            );
            if let (Operand::Literal(left), Operand::Literal(right)) = (&left, &right) {
                let value = if is_and {
                    *left != 0 && *right != 0
                } else {
                    *left != 0 || *right != 0
                };
                return Operand::Literal(i32::from(value));
            }
            let left = materialize(lines, left, function, objective, next_temp);
            let right = materialize(lines, right, function, objective, next_temp);
            let destination = allocate_temp(next_temp, function);
            lines.push(format!(
                "scoreboard players set {destination} {objective} 0"
            ));
            if is_and {
                lines.push(format!(
                    "execute if score {left} {objective} matches 1 if score {right} {objective} matches 1 run scoreboard players set {destination} {objective} 1"
                ));
            } else {
                lines.push(format!(
                    "execute if score {left} {objective} matches 1 run scoreboard players set {destination} {objective} 1"
                ));
                lines.push(format!(
                    "execute if score {right} {objective} matches 1 run scoreboard players set {destination} {objective} 1"
                ));
            }
            Operand::Temp(destination)
        }
        _ => unreachable!("emit_boolean_expression only handles boolean expressions"),
    }
}

fn emit_enum_cast_operand(
    lines: &mut Vec<String>,
    inner: Operand,
    discriminants: &[i32],
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    context: &EmitContext<'_>,
) -> Operand {
    let fail = context.failure_helper(runtime::failure_helper_name(runtime::FAILURE_ENUM_CAST));
    if let Operand::Literal(value) = inner {
        if !discriminants.contains(&value) {
            lines.push(format!("function {fail}"));
            runtime::append_failure_guard(lines);
        }
        return Operand::Literal(value);
    }
    let source = materialize(lines, inner, function, objective, next_temp);
    let valid = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {valid} {objective} 0"));
    for discriminant in discriminants {
        lines.push(format!(
            "execute if score {source} {objective} matches {discriminant} run scoreboard players set {valid} {objective} 1"
        ));
    }
    lines.push(format!(
        "execute if score {valid} {objective} matches 0 run function {fail}"
    ));
    runtime::append_failure_guard(lines);
    let destination = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {destination} {objective} = {source} {objective}"
    ));
    Operand::Temp(destination)
}

fn aggregate_storage_id(namespace: &str) -> String {
    format!("bs:__values/{namespace}")
}

fn aggregate_function_key(function: &str) -> String {
    let mut key = String::from("f");
    for byte in function.as_bytes() {
        let _ = write!(key, "{byte:02x}");
    }
    key
}

fn aggregate_slot_path(function: &str, slot: u32) -> String {
    format!("slots.{}.v{slot}", aggregate_function_key(function))
}

fn aggregate_result_path(function: &str) -> String {
    format!("results.{}", aggregate_function_key(function))
}

fn allocate_aggregate_temp(next_temp: &mut u32, function: &str) -> String {
    let index = *next_temp;
    *next_temp += 1;
    format!("tmp.{}.t{index}", aggregate_function_key(function))
}

fn store_operand_to_storage(
    lines: &mut Vec<String>,
    storage: &str,
    path: &str,
    operand: Operand,
    vars_objective: &str,
) {
    match operand {
        Operand::Literal(value) => {
            lines.push(format!(
                "data modify storage {storage} {path} set value {value}"
            ));
        }
        Operand::Holder(holder) | Operand::Temp(holder) => {
            lines.push(format!(
                "execute store result storage {storage} {path} int 1 run scoreboard players get {holder} {vars_objective}"
            ));
        }
    }
}

fn direct_struct_path(expression: &AnalyzedStructExpr, function: &str) -> Option<String> {
    match expression {
        AnalyzedStructExpr::Local(slot) => Some(aggregate_slot_path(function, *slot)),
        AnalyzedStructExpr::Field { base, field } => {
            direct_struct_path(base, function).map(|path| format!("{path}.{field}"))
        }
        AnalyzedStructExpr::ArrayElement { .. }
        | AnalyzedStructExpr::Construct { .. }
        | AnalyzedStructExpr::Call { .. } => None,
    }
}

fn direct_array_path(expression: &AnalyzedArrayExpr, function: &str) -> Option<String> {
    match expression {
        AnalyzedArrayExpr::Local(slot) => Some(aggregate_slot_path(function, *slot)),
        AnalyzedArrayExpr::Field { base, field } => {
            direct_struct_path(base, function).map(|path| format!("{path}.{field}"))
        }
        AnalyzedArrayExpr::Index { .. }
        | AnalyzedArrayExpr::Literal(_)
        | AnalyzedArrayExpr::Push { .. }
        | AnalyzedArrayExpr::Concat { .. }
        | AnalyzedArrayExpr::Remove { .. }
        | AnalyzedArrayExpr::Call { .. } => None,
    }
}

fn copy_storage_value(lines: &mut Vec<String>, storage: &str, destination: &str, source: &str) {
    copy_storage_value_between(lines, storage, destination, storage, source);
}

fn copy_storage_value_between(
    lines: &mut Vec<String>,
    target_storage: &str,
    destination: &str,
    source_storage: &str,
    source: &str,
) {
    if target_storage != source_storage || destination != source {
        lines.push(format!(
            "data modify storage {target_storage} {destination} set from storage {source_storage} {source}"
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_struct_source_path(
    lines: &mut Vec<String>,
    program: &Program,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    storage: &str,
    expression: &AnalyzedStructExpr,
    context: &EmitContext<'_>,
) -> String {
    if let Some(path) = direct_struct_path(expression, function) {
        return path;
    }
    let destination = allocate_aggregate_temp(next_temp, function);
    emit_struct_into(
        lines,
        program,
        expression,
        function,
        objective,
        next_temp,
        storage,
        &destination,
        context,
    );
    destination
}

#[allow(clippy::too_many_arguments)]
fn emit_struct_into(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedStructExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    storage: &str,
    destination: &str,
    context: &EmitContext<'_>,
) {
    match expression {
        AnalyzedStructExpr::Construct { fields, .. } => {
            let built = allocate_aggregate_temp(next_temp, function);
            lines.push(format!(
                "data modify storage {storage} {built} set value {{}}"
            ));
            for field in fields {
                let field_path = format!("{built}.{}", field.name);
                match &field.value {
                    AnalyzedValueExpr::Scalar(value) => {
                        let operand = emit_int_expression(
                            lines, program, value, function, objective, next_temp, false, context,
                        );
                        store_operand_to_storage(lines, storage, &field_path, operand, objective);
                    }
                    AnalyzedValueExpr::Struct(value) => emit_struct_into(
                        lines,
                        program,
                        value,
                        function,
                        objective,
                        next_temp,
                        storage,
                        &field_path,
                        context,
                    ),
                    AnalyzedValueExpr::Array(value) => emit_array_into(
                        lines,
                        program,
                        value,
                        function,
                        objective,
                        next_temp,
                        storage,
                        &field_path,
                        context,
                    ),
                }
            }
            copy_storage_value(lines, storage, destination, &built);
        }
        AnalyzedStructExpr::Local(slot) => {
            let source = aggregate_slot_path(function, *slot);
            copy_storage_value(lines, storage, destination, &source);
        }
        AnalyzedStructExpr::Field { base, field } => {
            let base_path = emit_struct_source_path(
                lines, program, function, objective, next_temp, storage, base, context,
            );
            let source = format!("{base_path}.{field}");
            copy_storage_value(lines, storage, destination, &source);
        }
        AnalyzedStructExpr::ArrayElement { base, index } => {
            let index_operand = emit_int_expression(
                lines, program, index, function, objective, next_temp, false, context,
            );
            let base_path = allocate_aggregate_temp(next_temp, function);
            emit_array_into(
                lines, program, base, function, objective, next_temp, storage, &base_path, context,
            );
            copy_storage_value(lines, storage, array::WORK_PATH, &base_path);
            assign_holder(lines, array::HOLDER_INDEX, index_operand, objective);
            lines.push(format!("function {}:__bs/array/select", program.namespace));
            runtime::append_failure_guard(lines);
            copy_storage_value(lines, storage, destination, array::RESULT_PATH);
        }
        AnalyzedStructExpr::Call {
            function: callee,
            namespace,
            public_name,
            arguments,
            ..
        } => {
            let source = emit_runtime_call(
                lines,
                program,
                function,
                objective,
                next_temp,
                callee,
                namespace,
                public_name.as_deref(),
                arguments,
                false,
                context,
            );
            if let CallResultSource::Aggregate {
                storage: source_storage,
                path,
            } = source
            {
                copy_storage_value_between(lines, storage, destination, &source_storage, &path);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_release_storage_value(
    lines: &mut Vec<String>,
    program: &Program,
    storage: &str,
    path: &str,
    ty: &CheckedType,
    context: &EmitContext<'_>,
    remove: bool,
) {
    let Some(tasks) = context.tasks else {
        return;
    };
    let shape = tasks.shape_of(ty);
    if shape != 0 {
        emit_task_shape_at(lines, storage, path, shape, task::TASK_RELEASE, tasks);
    }
    if remove {
        lines.push(format!(
            "execute if data storage {storage} {path} run data remove storage {storage} {path}"
        ));
    }
    let _ = program;
}

#[allow(clippy::too_many_arguments)]
fn emit_copy_aggregate_owned(
    lines: &mut Vec<String>,
    storage: &str,
    destination: &str,
    source_storage: &str,
    source: &str,
    ty: &CheckedType,
    context: &EmitContext<'_>,
) {
    if storage == source_storage && destination == source {
        return;
    }
    copy_storage_value_between(lines, storage, destination, source_storage, source);
    if let Some(tasks) = context.tasks {
        let shape = tasks.shape_of(ty);
        if shape != 0 {
            emit_task_shape_at(lines, storage, destination, shape, task::TASK_RETAIN, tasks);
        }
    }
}

fn emit_move_aggregate(
    lines: &mut Vec<String>,
    storage: &str,
    destination: &str,
    source_storage: &str,
    source: &str,
) {
    if storage == source_storage && destination == source {
        return;
    }
    copy_storage_value_between(lines, storage, destination, source_storage, source);
    lines.push(format!(
        "execute if data storage {source_storage} {source} run data remove storage {source_storage} {source}"
    ));
}

#[allow(clippy::too_many_arguments)]
fn emit_value_into_storage_typed(
    lines: &mut Vec<String>,
    program: &Program,
    value: &AnalyzedValueExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    storage: &str,
    destination: &str,
    expected: Option<&CheckedType>,
    context: &EmitContext<'_>,
) {
    let inferred = value_expr_type(program, function, value, expected, context);
    let ty = expected.cloned().unwrap_or(inferred);
    if matches!(ty, CheckedType::Task(_))
        && let AnalyzedValueExpr::Scalar(expression) = value
    {
        let owned = emit_task_scalar_owned(
            lines, program, expression, function, objective, next_temp, false, context,
        );
        lines.push(format!(
            "execute store result storage {storage} {destination} int 1 run scoreboard players get {owned} {objective}"
        ));
        lines.push(format!("scoreboard players set {owned} {objective} 0"));
        return;
    }
    let shape = context.tasks.map_or(0, |tasks| tasks.shape_of(&ty));
    if shape == 0 {
        emit_value_into_storage(
            lines,
            program,
            value,
            function,
            objective,
            next_temp,
            storage,
            destination,
            context,
        );
        return;
    }
    match value {
        AnalyzedValueExpr::Scalar(expression) => {
            let owned = emit_task_scalar_owned(
                lines, program, expression, function, objective, next_temp, false, context,
            );
            lines.push(format!(
                "execute store result storage {storage} {destination} int 1 run scoreboard players get {owned} {objective}"
            ));
            lines.push(format!("scoreboard players set {owned} {objective} 0"));
        }
        AnalyzedValueExpr::Struct(expression) => emit_struct_into_typed(
            lines,
            program,
            expression,
            function,
            objective,
            next_temp,
            storage,
            destination,
            &ty,
            context,
        ),
        AnalyzedValueExpr::Array(expression) => emit_array_into_typed(
            lines,
            program,
            expression,
            function,
            objective,
            next_temp,
            storage,
            destination,
            &ty,
            context,
        ),
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn emit_struct_into_typed(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedStructExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    storage: &str,
    destination: &str,
    ty: &CheckedType,
    context: &EmitContext<'_>,
) {
    match expression {
        AnalyzedStructExpr::Construct {
            ty: construct_ty,
            fields,
        } => {
            let built = allocate_aggregate_temp(next_temp, function);
            lines.push(format!(
                "data modify storage {storage} {built} set value {{}}"
            ));
            let construct_type = CheckedType::Struct(construct_ty.clone());
            for field in fields {
                let field_path = format!("{built}.{}", field.name);
                let field_ty = struct_field_type(program, &construct_type, &field.name)
                    .or_else(|| struct_field_type(program, ty, &field.name));
                if let Some(field_ty) = field_ty {
                    emit_value_into_storage_typed(
                        lines,
                        program,
                        &field.value,
                        function,
                        objective,
                        next_temp,
                        storage,
                        &field_path,
                        Some(&field_ty),
                        context,
                    );
                } else {
                    emit_value_into_storage(
                        lines,
                        program,
                        &field.value,
                        function,
                        objective,
                        next_temp,
                        storage,
                        &field_path,
                        context,
                    );
                }
            }
            emit_move_aggregate(lines, storage, destination, storage, &built);
        }
        AnalyzedStructExpr::Local(slot) => {
            let source = aggregate_slot_path(function, *slot);
            emit_copy_aggregate_owned(lines, storage, destination, storage, &source, ty, context);
        }
        AnalyzedStructExpr::Field { base, field } => {
            let (base_storage, base_path, base_owned) = emit_struct_base_typed(
                lines, program, base, function, objective, next_temp, storage, context,
            );
            let field_ty = struct_expr_type(program, function, base, context)
                .and_then(|base_type| struct_field_type(program, &base_type, field))
                .unwrap_or_else(|| ty.clone());
            let source = format!("{base_path}.{field}");
            emit_copy_aggregate_owned(
                lines,
                storage,
                destination,
                &base_storage,
                &source,
                &field_ty,
                context,
            );
            if let Some((owned_path, base_ty)) = base_owned {
                emit_release_storage_value(
                    lines,
                    program,
                    storage,
                    &owned_path,
                    &base_ty,
                    context,
                    true,
                );
            }
        }
        AnalyzedStructExpr::ArrayElement { base, index } => {
            let index_operand = emit_int_expression(
                lines, program, index, function, objective, next_temp, false, context,
            );
            let array_ty = array_expr_type(program, function, base, None, context);
            let (base_path, base_owned) = if let Some(ty) = &array_ty {
                let (path, owned) = emit_array_base_typed(
                    lines, program, base, function, objective, next_temp, storage, ty, context,
                );
                (path, owned)
            } else {
                let temp = allocate_aggregate_temp(next_temp, function);
                emit_array_into(
                    lines, program, base, function, objective, next_temp, storage, &temp, context,
                );
                (temp, None)
            };
            copy_storage_value(lines, storage, array::WORK_PATH, &base_path);
            assign_holder(lines, array::HOLDER_INDEX, index_operand, objective);
            lines.push(format!("function {}:__bs/array/select", program.namespace));
            runtime::append_failure_guard(lines);
            if let Some(element_ty) = array_ty.as_ref().and_then(|ty| match ty {
                CheckedType::Array(inner) => Some((**inner).clone()),
                _ => None,
            }) {
                emit_copy_aggregate_owned(
                    lines,
                    storage,
                    destination,
                    storage,
                    array::RESULT_PATH,
                    &element_ty,
                    context,
                );
            } else {
                copy_storage_value(lines, storage, destination, array::RESULT_PATH);
            }
            if let Some((owned_path, owned_ty)) = base_owned {
                emit_release_storage_value(
                    lines,
                    program,
                    storage,
                    &owned_path,
                    &owned_ty,
                    context,
                    true,
                );
            }
            lines.push(format!(
                "execute if data storage {storage} {} run data remove storage {storage} {}",
                array::RESULT_PATH,
                array::RESULT_PATH
            ));
        }
        AnalyzedStructExpr::Call {
            function: callee,
            namespace,
            public_name,
            arguments,
            ..
        } => {
            let source = emit_runtime_call(
                lines,
                program,
                function,
                objective,
                next_temp,
                callee,
                namespace,
                public_name.as_deref(),
                arguments,
                false,
                context,
            );
            if let CallResultSource::Aggregate {
                storage: source_storage,
                path,
            } = source
            {
                emit_move_aggregate(lines, storage, destination, &source_storage, &path);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_struct_base_typed(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedStructExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    storage: &str,
    context: &EmitContext<'_>,
) -> (String, String, Option<(String, CheckedType)>) {
    if let AnalyzedStructExpr::Local(slot) = expression {
        return (
            storage.to_owned(),
            aggregate_slot_path(function, *slot),
            None,
        );
    }
    let ty = struct_expr_type(program, function, expression, context);
    let temp = allocate_aggregate_temp(next_temp, function);
    if let Some(ty) = ty
        && let Some(tasks) = context.tasks
        && tasks.shape_of(&ty) != 0
    {
        emit_struct_into_typed(
            lines, program, expression, function, objective, next_temp, storage, &temp, &ty,
            context,
        );
        return (storage.to_owned(), temp.clone(), Some((temp, ty)));
    }
    emit_struct_into(
        lines, program, expression, function, objective, next_temp, storage, &temp, context,
    );
    (storage.to_owned(), temp, None)
}

#[allow(clippy::too_many_arguments)]
fn emit_array_base_typed(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedArrayExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    storage: &str,
    ty: &CheckedType,
    context: &EmitContext<'_>,
) -> (String, Option<(String, CheckedType)>) {
    if let AnalyzedArrayExpr::Local(slot) = expression {
        return (aggregate_slot_path(function, *slot), None);
    }
    let temp = allocate_aggregate_temp(next_temp, function);
    let shape = context.tasks.map_or(0, |tasks| tasks.shape_of(ty));
    if shape != 0 {
        emit_array_into_typed(
            lines, program, expression, function, objective, next_temp, storage, &temp, ty, context,
        );
        return (temp.clone(), Some((temp, ty.clone())));
    }
    emit_array_into(
        lines, program, expression, function, objective, next_temp, storage, &temp, context,
    );
    (temp, None)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn emit_array_into_typed(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedArrayExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    storage: &str,
    destination: &str,
    ty: &CheckedType,
    context: &EmitContext<'_>,
) {
    let Some(tasks) = context.tasks else {
        emit_array_into(
            lines,
            program,
            expression,
            function,
            objective,
            next_temp,
            storage,
            destination,
            context,
        );
        return;
    };
    let element_ty = match ty {
        CheckedType::Array(inner) => Some((**inner).clone()),
        _ => None,
    };
    let shape = tasks.shape_of(ty);
    match expression {
        AnalyzedArrayExpr::Local(slot) => {
            let source = aggregate_slot_path(function, *slot);
            if shape != 0 {
                emit_copy_aggregate_owned(
                    lines,
                    storage,
                    destination,
                    storage,
                    &source,
                    ty,
                    context,
                );
            } else {
                copy_storage_value(lines, storage, destination, &source);
            }
        }
        AnalyzedArrayExpr::Field { base, field } => {
            let (base_storage, base_path, base_owned) = emit_struct_base_typed(
                lines, program, base, function, objective, next_temp, storage, context,
            );
            let source = format!("{base_path}.{field}");
            let field_ty = struct_expr_type(program, function, base, context)
                .and_then(|base_type| struct_field_type(program, &base_type, field))
                .unwrap_or_else(|| ty.clone());
            if tasks.shape_of(&field_ty) != 0 {
                emit_copy_aggregate_owned(
                    lines,
                    storage,
                    destination,
                    &base_storage,
                    &source,
                    &field_ty,
                    context,
                );
            } else {
                copy_storage_value_between(lines, storage, destination, &base_storage, &source);
            }
            if let Some((owned_path, base_ty)) = base_owned {
                emit_release_storage_value(
                    lines,
                    program,
                    storage,
                    &owned_path,
                    &base_ty,
                    context,
                    true,
                );
            }
        }
        AnalyzedArrayExpr::Index { base, index } => {
            let index_operand = emit_int_expression(
                lines, program, index, function, objective, next_temp, false, context,
            );
            let base_ty = array_expr_type(program, function, base, None, context);
            let (base_path, base_owned) = if let Some(base_ty) = &base_ty {
                emit_array_base_typed(
                    lines, program, base, function, objective, next_temp, storage, base_ty, context,
                )
            } else {
                let temp = allocate_aggregate_temp(next_temp, function);
                emit_array_into(
                    lines, program, base, function, objective, next_temp, storage, &temp, context,
                );
                (temp, None)
            };
            copy_storage_value(lines, storage, array::WORK_PATH, &base_path);
            assign_holder(lines, array::HOLDER_INDEX, index_operand, objective);
            lines.push(format!("function {}:__bs/array/select", program.namespace));
            runtime::append_failure_guard(lines);
            if shape != 0 {
                emit_copy_aggregate_owned(
                    lines,
                    storage,
                    destination,
                    storage,
                    array::RESULT_PATH,
                    ty,
                    context,
                );
            } else {
                copy_storage_value(lines, storage, destination, array::RESULT_PATH);
            }
            if let Some((owned_path, owned_ty)) = base_owned {
                emit_release_storage_value(
                    lines,
                    program,
                    storage,
                    &owned_path,
                    &owned_ty,
                    context,
                    true,
                );
            }
            lines.push(format!(
                "execute if data storage {storage} {} run data remove storage {storage} {}",
                array::RESULT_PATH,
                array::RESULT_PATH
            ));
        }
        AnalyzedArrayExpr::Literal(elements) => {
            let built = allocate_aggregate_temp(next_temp, function);
            lines.push(format!(
                "data modify storage {storage} {built} set value []"
            ));
            for element in elements {
                let element_path = allocate_aggregate_temp(next_temp, function);
                let element_type = element_ty
                    .clone()
                    .or_else(|| Some(value_expr_type(program, function, element, None, context)));
                emit_value_into_storage_typed(
                    lines,
                    program,
                    element,
                    function,
                    objective,
                    next_temp,
                    storage,
                    &element_path,
                    element_type.as_ref(),
                    context,
                );
                lines.push(format!(
                    "data modify storage {storage} {built} append from storage {storage} {element_path}"
                ));
                lines.push(format!(
                    "execute if data storage {storage} {element_path} run data remove storage {storage} {element_path}"
                ));
            }
            emit_move_aggregate(lines, storage, destination, storage, &built);
        }
        AnalyzedArrayExpr::Push { base, value } => {
            let built = allocate_aggregate_temp(next_temp, function);
            emit_array_into_typed(
                lines, program, base, function, objective, next_temp, storage, &built, ty, context,
            );
            let value_path = allocate_aggregate_temp(next_temp, function);
            emit_value_into_storage_typed(
                lines,
                program,
                value,
                function,
                objective,
                next_temp,
                storage,
                &value_path,
                element_ty.as_ref(),
                context,
            );
            lines.push(format!(
                "data modify storage {storage} {built} append from storage {storage} {value_path}"
            ));
            lines.push(format!(
                "execute if data storage {storage} {value_path} run data remove storage {storage} {value_path}"
            ));
            emit_move_aggregate(lines, storage, destination, storage, &built);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            let left_path = allocate_aggregate_temp(next_temp, function);
            emit_array_into_typed(
                lines, program, left, function, objective, next_temp, storage, &left_path, ty,
                context,
            );
            let right_path = allocate_aggregate_temp(next_temp, function);
            emit_array_into_typed(
                lines,
                program,
                right,
                function,
                objective,
                next_temp,
                storage,
                &right_path,
                ty,
                context,
            );
            copy_storage_value(lines, storage, array::WORK_PATH, &left_path);
            copy_storage_value(lines, storage, array::OTHER_PATH, &right_path);
            lines.push(format!("function {}:__bs/array/concat", program.namespace));
            runtime::append_failure_guard(lines);
            emit_task_shape_at(
                lines,
                storage,
                array::BUILT_PATH,
                shape,
                task::TASK_RETAIN,
                tasks,
            );
            emit_release_storage_value(lines, program, storage, &left_path, ty, context, true);
            emit_release_storage_value(lines, program, storage, &right_path, ty, context, true);
            emit_move_aggregate(lines, storage, destination, storage, array::BUILT_PATH);
        }
        AnalyzedArrayExpr::Remove { base, index } => {
            let index_operand = emit_int_expression(
                lines, program, index, function, objective, next_temp, false, context,
            );
            let base_path = allocate_aggregate_temp(next_temp, function);
            emit_array_into_typed(
                lines, program, base, function, objective, next_temp, storage, &base_path, ty,
                context,
            );
            copy_storage_value(lines, storage, array::WORK_PATH, &base_path);
            assign_holder(lines, array::HOLDER_INDEX, index_operand, objective);
            lines.push(format!("function {}:__bs/array/remove", program.namespace));
            runtime::append_failure_guard(lines);
            emit_task_shape_at(
                lines,
                storage,
                array::BUILT_PATH,
                shape,
                task::TASK_RETAIN,
                tasks,
            );
            emit_release_storage_value(lines, program, storage, &base_path, ty, context, true);
            emit_move_aggregate(lines, storage, destination, storage, array::BUILT_PATH);
        }
        AnalyzedArrayExpr::Call {
            function: callee,
            namespace,
            public_name,
            arguments,
            ..
        } => {
            let source = emit_runtime_call(
                lines,
                program,
                function,
                objective,
                next_temp,
                callee,
                namespace,
                public_name.as_deref(),
                arguments,
                false,
                context,
            );
            if let CallResultSource::Aggregate {
                storage: source_storage,
                path,
            } = source
            {
                emit_move_aggregate(lines, storage, destination, &source_storage, &path);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_value_into_storage(
    lines: &mut Vec<String>,
    program: &Program,
    value: &AnalyzedValueExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    storage: &str,
    destination: &str,
    context: &EmitContext<'_>,
) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => {
            let operand = emit_int_expression(
                lines, program, expression, function, objective, next_temp, false, context,
            );
            store_operand_to_storage(lines, storage, destination, operand, objective);
        }
        AnalyzedValueExpr::Struct(expression) => emit_struct_into(
            lines,
            program,
            expression,
            function,
            objective,
            next_temp,
            storage,
            destination,
            context,
        ),
        AnalyzedValueExpr::Array(expression) => emit_array_into(
            lines,
            program,
            expression,
            function,
            objective,
            next_temp,
            storage,
            destination,
            context,
        ),
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn emit_array_into(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedArrayExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    storage: &str,
    destination: &str,
    context: &EmitContext<'_>,
) {
    match expression {
        AnalyzedArrayExpr::Local(slot) => {
            let source = aggregate_slot_path(function, *slot);
            copy_storage_value(lines, storage, destination, &source);
        }
        AnalyzedArrayExpr::Field { base, field } => {
            let base_path = emit_struct_source_path(
                lines, program, function, objective, next_temp, storage, base, context,
            );
            let source = format!("{base_path}.{field}");
            copy_storage_value(lines, storage, destination, &source);
        }
        AnalyzedArrayExpr::Index { base, index } => {
            let index_operand = emit_int_expression(
                lines, program, index, function, objective, next_temp, false, context,
            );
            let base_path = allocate_aggregate_temp(next_temp, function);
            emit_array_into(
                lines, program, base, function, objective, next_temp, storage, &base_path, context,
            );
            copy_storage_value(lines, storage, array::WORK_PATH, &base_path);
            assign_holder(lines, array::HOLDER_INDEX, index_operand, objective);
            lines.push(format!("function {}:__bs/array/select", program.namespace));
            runtime::append_failure_guard(lines);
            copy_storage_value(lines, storage, destination, array::RESULT_PATH);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            let built = allocate_aggregate_temp(next_temp, function);
            lines.push(format!(
                "data modify storage {storage} {built} set value []"
            ));
            for element in elements {
                let element_path = allocate_aggregate_temp(next_temp, function);
                emit_value_into_storage(
                    lines,
                    program,
                    element,
                    function,
                    objective,
                    next_temp,
                    storage,
                    &element_path,
                    context,
                );
                lines.push(format!(
                    "data modify storage {storage} {built} append from storage {storage} {element_path}"
                ));
            }
            copy_storage_value(lines, storage, destination, &built);
        }
        AnalyzedArrayExpr::Push { base, value } => {
            let built = allocate_aggregate_temp(next_temp, function);
            emit_array_into(
                lines, program, base, function, objective, next_temp, storage, &built, context,
            );
            let value_path = allocate_aggregate_temp(next_temp, function);
            emit_value_into_storage(
                lines,
                program,
                value,
                function,
                objective,
                next_temp,
                storage,
                &value_path,
                context,
            );
            lines.push(format!(
                "data modify storage {storage} {built} append from storage {storage} {value_path}"
            ));
            copy_storage_value(lines, storage, destination, &built);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            let left_path = allocate_aggregate_temp(next_temp, function);
            emit_array_into(
                lines, program, left, function, objective, next_temp, storage, &left_path, context,
            );
            let right_path = allocate_aggregate_temp(next_temp, function);
            emit_array_into(
                lines,
                program,
                right,
                function,
                objective,
                next_temp,
                storage,
                &right_path,
                context,
            );
            copy_storage_value(lines, storage, array::WORK_PATH, &left_path);
            copy_storage_value(lines, storage, array::OTHER_PATH, &right_path);
            lines.push(format!("function {}:__bs/array/concat", program.namespace));
            runtime::append_failure_guard(lines);
            copy_storage_value(lines, storage, destination, array::BUILT_PATH);
        }
        AnalyzedArrayExpr::Remove { base, index } => {
            let index_operand = emit_int_expression(
                lines, program, index, function, objective, next_temp, false, context,
            );
            let base_path = allocate_aggregate_temp(next_temp, function);
            emit_array_into(
                lines, program, base, function, objective, next_temp, storage, &base_path, context,
            );
            copy_storage_value(lines, storage, array::WORK_PATH, &base_path);
            assign_holder(lines, array::HOLDER_INDEX, index_operand, objective);
            lines.push(format!("function {}:__bs/array/remove", program.namespace));
            runtime::append_failure_guard(lines);
            copy_storage_value(lines, storage, destination, array::BUILT_PATH);
        }
        AnalyzedArrayExpr::Call {
            function: callee,
            namespace,
            public_name,
            arguments,
            ..
        } => {
            let source = emit_runtime_call(
                lines,
                program,
                function,
                objective,
                next_temp,
                callee,
                namespace,
                public_name.as_deref(),
                arguments,
                false,
                context,
            );
            if let CallResultSource::Aggregate {
                storage: source_storage,
                path,
            } = source
            {
                copy_storage_value_between(lines, storage, destination, &source_storage, &path);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_array_index_operand(
    lines: &mut Vec<String>,
    program: &Program,
    base: &AnalyzedArrayExpr,
    index: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    context: &EmitContext<'_>,
) -> Operand {
    let storage = aggregate_storage_id(&program.namespace);
    let index_operand = emit_int_expression(
        lines, program, index, function, objective, next_temp, false, context,
    );
    let base_path = allocate_aggregate_temp(next_temp, function);
    emit_array_into(
        lines, program, base, function, objective, next_temp, &storage, &base_path, context,
    );
    copy_storage_value(lines, &storage, array::WORK_PATH, &base_path);
    assign_holder(lines, array::HOLDER_INDEX, index_operand, objective);
    lines.push(format!("function {}:__bs/array/select", program.namespace));
    runtime::append_failure_guard(lines);
    let destination = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players set {destination} {objective} 0"
    ));
    lines.push(format!(
        "execute store result score {destination} {objective} run data get storage {storage} {}",
        array::RESULT_PATH
    ));
    Operand::Temp(destination)
}

fn emit_array_len_operand(
    lines: &mut Vec<String>,
    program: &Program,
    base: &AnalyzedArrayExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    context: &EmitContext<'_>,
) -> Operand {
    let storage = aggregate_storage_id(&program.namespace);
    let path = direct_array_path(base, function).unwrap_or_else(|| {
        let temp = allocate_aggregate_temp(next_temp, function);
        emit_array_into(
            lines, program, base, function, objective, next_temp, &storage, &temp, context,
        );
        temp
    });
    let destination = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players set {destination} {objective} 0"
    ));
    lines.push(format!(
        "execute store result score {destination} {objective} run data get storage {storage} {path}"
    ));
    Operand::Temp(destination)
}

#[allow(clippy::too_many_arguments)]
fn emit_value_compare_operand(
    lines: &mut Vec<String>,
    program: &Program,
    left: &AnalyzedValueExpr,
    right: &AnalyzedValueExpr,
    shape: &AnalyzedCompareShape,
    negated: bool,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    context: &EmitContext<'_>,
) -> Operand {
    let storage = aggregate_storage_id(&program.namespace);
    let left_path = allocate_aggregate_temp(next_temp, function);
    emit_value_into_storage(
        lines, program, left, function, objective, next_temp, &storage, &left_path, context,
    );
    let right_path = allocate_aggregate_temp(next_temp, function);
    emit_value_into_storage(
        lines,
        program,
        right,
        function,
        objective,
        next_temp,
        &storage,
        &right_path,
        context,
    );
    let shape_id = array::compare_shape_id(shape);
    let left_scratch = array::compare_scratch_left(&shape_id);
    let right_scratch = array::compare_scratch_right(&shape_id);
    lines.push(format!(
        "data modify storage {storage} {left_scratch} set from storage {storage} {left_path}"
    ));
    lines.push(format!(
        "data modify storage {storage} {right_scratch} set from storage {storage} {right_path}"
    ));
    lines.push(format!(
        "function {}:__bs/array/cmp_{shape_id}",
        program.namespace
    ));
    runtime::append_failure_guard(lines);
    let helper_result = array::compare_result_holder(&shape_id);
    let destination = allocate_temp(next_temp, function);
    if negated {
        lines.push(format!(
            "scoreboard players set {destination} {objective} 0"
        ));
        lines.push(format!(
            "execute unless score {helper_result} {objective} matches 1 run scoreboard players set {destination} {objective} 1"
        ));
    } else {
        lines.push(format!(
            "scoreboard players operation {destination} {objective} = {helper_result} {objective}"
        ));
    }
    Operand::Temp(destination)
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn emit_set_index(
    lines: &mut Vec<String>,
    program: &Program,
    function: &Function,
    objective: &str,
    next_temp: &mut u32,
    slot: u32,
    fields: &[String],
    index: &AnalyzedIntExpr,
    value: &AnalyzedValueExpr,
    context: &EmitContext<'_>,
) {
    let storage = aggregate_storage_id(&program.namespace);
    let mut target = aggregate_slot_path(&function.name, slot);
    for field in fields {
        target.push('.');
        target.push_str(field);
    }
    let index_operand = emit_int_expression(
        lines,
        program,
        index,
        &function.name,
        objective,
        next_temp,
        false,
        context,
    );
    let slot_type = function
        .local_types
        .get(usize::try_from(slot).unwrap_or(usize::MAX))
        .cloned();
    let container_ty = slot_type
        .as_ref()
        .and_then(|ty| field_path_type(program, ty, fields));
    let element_ty = container_ty.as_ref().and_then(|ty| match ty {
        CheckedType::Array(inner) => Some((**inner).clone()),
        _ => None,
    });
    let element_shape = element_ty
        .as_ref()
        .map_or(0, |ty| context.tasks.map_or(0, |tasks| tasks.shape_of(ty)));
    let value_path = allocate_aggregate_temp(next_temp, &function.name);
    if element_shape != 0 {
        emit_value_into_storage_typed(
            lines,
            program,
            value,
            &function.name,
            objective,
            next_temp,
            &storage,
            &value_path,
            element_ty.as_ref(),
            context,
        );
    } else {
        emit_value_into_storage(
            lines,
            program,
            value,
            &function.name,
            objective,
            next_temp,
            &storage,
            &value_path,
            context,
        );
    }
    lines.push(format!(
        "data modify storage {storage} {} set from storage {storage} {target}",
        array::WORK_PATH
    ));
    assign_holder(lines, array::HOLDER_INDEX, index_operand, objective);
    lines.push(format!(
        "data modify storage {storage} {} set from storage {storage} {value_path}",
        array::VALUE_PATH
    ));
    lines.push(format!("function {}:__bs/array/write", program.namespace));
    runtime::append_failure_guard(lines);
    if element_shape != 0
        && let Some(tasks) = context.tasks
    {
        if let Some(container_ty) = &container_ty {
            let container_shape = tasks.shape_of(container_ty);
            emit_task_shape_at(
                lines,
                &storage,
                array::BUILT_PATH,
                container_shape,
                task::TASK_RETAIN,
                tasks,
            );
            emit_task_shape_at(
                lines,
                &storage,
                &target,
                container_shape,
                task::TASK_RELEASE,
                tasks,
            );
        }
        if let Some(element_ty) = &element_ty {
            emit_release_storage_value(
                lines,
                program,
                &storage,
                &value_path,
                element_ty,
                context,
                true,
            );
        }
        emit_move_aggregate(lines, &storage, &target, &storage, array::BUILT_PATH);
    } else {
        lines.push(format!(
            "data modify storage {storage} {target} set from storage {storage} {}",
            array::BUILT_PATH
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_struct_field_operand(
    lines: &mut Vec<String>,
    program: &Program,
    base: &AnalyzedStructExpr,
    field: &str,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    context: &EmitContext<'_>,
) -> Operand {
    let storage = aggregate_storage_id(&program.namespace);
    let base_path = emit_struct_source_path(
        lines, program, function, objective, next_temp, &storage, base, context,
    );
    let path = format!("{base_path}.{field}");
    let destination = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players set {destination} {objective} 0"
    ));
    lines.push(format!(
        "execute store result score {destination} {objective} run data get storage {storage} {path}"
    ));
    Operand::Temp(destination)
}

#[allow(clippy::too_many_arguments)]
fn emit_struct_compare_operand(
    lines: &mut Vec<String>,
    program: &Program,
    left: &AnalyzedStructExpr,
    right: &AnalyzedStructExpr,
    leaves: &[String],
    negated: bool,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    context: &EmitContext<'_>,
) -> Operand {
    let storage = aggregate_storage_id(&program.namespace);
    let left_path = emit_struct_source_path(
        lines, program, function, objective, next_temp, &storage, left, context,
    );
    let right_path = emit_struct_source_path(
        lines, program, function, objective, next_temp, &storage, right, context,
    );
    let result = allocate_temp(next_temp, function);
    lines.push(format!("scoreboard players set {result} {objective} 1"));
    for leaf in leaves {
        let lhs = allocate_temp(next_temp, function);
        let rhs = allocate_temp(next_temp, function);
        lines.push(format!("scoreboard players set {lhs} {objective} 0"));
        lines.push(format!(
            "execute store result score {lhs} {objective} run data get storage {storage} {left_path}.{leaf}"
        ));
        lines.push(format!("scoreboard players set {rhs} {objective} 0"));
        lines.push(format!(
            "execute store result score {rhs} {objective} run data get storage {storage} {right_path}.{leaf}"
        ));
        lines.push(format!(
            "execute unless score {lhs} {objective} = {rhs} {objective} run scoreboard players set {result} {objective} 0"
        ));
    }
    if negated {
        let flipped = allocate_temp(next_temp, function);
        lines.push(format!("scoreboard players set {flipped} {objective} 0"));
        lines.push(format!(
            "execute if score {result} {objective} matches 0 run scoreboard players set {flipped} {objective} 1"
        ));
        Operand::Temp(flipped)
    } else {
        Operand::Temp(result)
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn emit_int_expression(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    optimize: bool,
    context: &EmitContext<'_>,
) -> Operand {
    if optimize {
        return emit_int_expression_optimized(
            lines, program, expression, function, objective, next_temp, context,
        );
    }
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
            let inner = emit_int_expression(
                lines, program, inner, function, objective, next_temp, false, context,
            );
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
            let left = emit_int_expression(
                lines, program, left, function, objective, next_temp, false, context,
            );
            let right = emit_int_expression(
                lines, program, right, function, objective, next_temp, false, context,
            );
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
            namespace,
            public_name,
            arguments,
            ..
        } => {
            let source = emit_runtime_call(
                lines,
                program,
                function,
                objective,
                next_temp,
                callee,
                namespace,
                public_name.as_deref(),
                arguments,
                false,
                context,
            );
            let destination = allocate_temp(next_temp, function);
            if let CallResultSource::Scalar {
                holder: source,
                objective: source_objective,
            } = source
            {
                lines.push(format!(
                    "scoreboard players operation {destination} {objective} = {source} {source_objective}"
                ));
            }
            Operand::Holder(destination)
        }
        AnalyzedIntExpr::EnumCast {
            value,
            discriminants,
        } => {
            let inner = emit_int_expression(
                lines, program, value, function, objective, next_temp, false, context,
            );
            emit_enum_cast_operand(
                lines,
                inner,
                discriminants,
                function,
                objective,
                next_temp,
                context,
            )
        }
        AnalyzedIntExpr::StructField { base, field } => emit_struct_field_operand(
            lines, program, base, field, function, objective, next_temp, context,
        ),
        AnalyzedIntExpr::StructCompare {
            left,
            right,
            leaves,
            negated,
        } => emit_struct_compare_operand(
            lines, program, left, right, leaves, *negated, function, objective, next_temp, context,
        ),
        AnalyzedIntExpr::ArrayIndex { base, index } => emit_array_index_operand(
            lines, program, base, index, function, objective, next_temp, context,
        ),
        AnalyzedIntExpr::ArrayLen { base } => emit_array_len_operand(
            lines, program, base, function, objective, next_temp, context,
        ),
        AnalyzedIntExpr::ValueCompare {
            left,
            right,
            shape,
            negated,
        } => emit_value_compare_operand(
            lines, program, left, right, shape, *negated, function, objective, next_temp, context,
        ),
        AnalyzedIntExpr::Compare { .. }
        | AnalyzedIntExpr::Not(_)
        | AnalyzedIntExpr::And(_, _)
        | AnalyzedIntExpr::Or(_, _) => emit_boolean_expression(
            lines, program, expression, function, objective, next_temp, context,
        ),
    }
}

fn own_operand(operand: Operand) -> Operand {
    match operand {
        Operand::Holder(holder) | Operand::Temp(holder) => Operand::Temp(holder),
        literal @ Operand::Literal(_) => literal,
    }
}

fn operand_holder(operand: &Operand) -> Option<&str> {
    match operand {
        Operand::Holder(holder) | Operand::Temp(holder) => Some(holder),
        Operand::Literal(_) => None,
    }
}

fn assign_literal(lines: &mut Vec<String>, target: &str, objective: &str, value: i32) {
    lines.push(format!(
        "scoreboard players set {target} {objective} {value}"
    ));
}

fn copy_operand(
    lines: &mut Vec<String>,
    target: &str,
    target_objective: &str,
    operand: Operand,
    vars_objective: &str,
) {
    match operand {
        Operand::Literal(value) => assign_literal(lines, target, target_objective, value),
        Operand::Holder(holder) | Operand::Temp(holder) => lines.push(format!(
            "scoreboard players operation {target} {target_objective} = {holder} {vars_objective}"
        )),
    }
}

fn add_constant(
    lines: &mut Vec<String>,
    holder: &str,
    objective: &str,
    delta: i32,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
) {
    if delta == 0 {
        return;
    }
    if delta > 0 {
        lines.push(format!(
            "scoreboard players add {holder} {objective} {delta}"
        ));
    } else if let Some(magnitude) = delta.checked_neg() {
        lines.push(format!(
            "scoreboard players remove {holder} {objective} {magnitude}"
        ));
    } else {
        let temp = allocate_temp(next_temp, function);
        assign_literal(lines, &temp, vars_objective, delta);
        lines.push(format!(
            "scoreboard players operation {holder} {objective} += {temp} {vars_objective}"
        ));
    }
}

fn materialize_constant(
    lines: &mut Vec<String>,
    value: i32,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
) -> String {
    let temp = allocate_temp(next_temp, function);
    assign_literal(lines, &temp, vars_objective, value);
    temp
}

#[allow(clippy::too_many_arguments)]
fn apply_binary_operator(
    lines: &mut Vec<String>,
    holder: &str,
    holder_objective: &str,
    op: IntOp,
    right: Operand,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
) {
    match op {
        IntOp::Add => match right {
            Operand::Literal(value) => {
                add_constant(
                    lines,
                    holder,
                    holder_objective,
                    value,
                    function,
                    vars_objective,
                    next_temp,
                );
            }
            Operand::Holder(source) | Operand::Temp(source) => lines.push(format!(
                "scoreboard players operation {holder} {holder_objective} += {source} {vars_objective}"
            )),
        },
        IntOp::Sub => match right {
            Operand::Literal(value) => {
                if let Some(delta) = value.checked_neg() {
                    add_constant(
                        lines,
                        holder,
                        holder_objective,
                        delta,
                        function,
                        vars_objective,
                        next_temp,
                    );
                } else {
                    let temp = materialize_constant(lines, value, function, vars_objective, next_temp);
                    lines.push(format!(
                        "scoreboard players operation {holder} {holder_objective} -= {temp} {vars_objective}"
                    ));
                }
            }
            Operand::Holder(source) | Operand::Temp(source) => lines.push(format!(
                "scoreboard players operation {holder} {holder_objective} -= {source} {vars_objective}"
            )),
        },
        IntOp::Mul => match right {
            Operand::Literal(0) => assign_literal(lines, holder, holder_objective, 0),
            Operand::Literal(1) => {}
            Operand::Literal(value) => {
                let temp = materialize_constant(lines, value, function, vars_objective, next_temp);
                lines.push(format!(
                    "scoreboard players operation {holder} {holder_objective} *= {temp} {vars_objective}"
                ));
            }
            Operand::Holder(source) | Operand::Temp(source) => lines.push(format!(
                "scoreboard players operation {holder} {holder_objective} *= {source} {vars_objective}"
            )),
        },
        IntOp::Div | IntOp::Rem => {
            let symbol = if op == IntOp::Div { "/=" } else { "%=" };
            match right {
                Operand::Literal(1) if op == IntOp::Div => {}
                Operand::Literal(0 | 1) => assign_literal(lines, holder, holder_objective, 0),
                Operand::Literal(value) => {
                    let temp = materialize_constant(lines, value, function, vars_objective, next_temp);
                    lines.push(format!(
                        "scoreboard players operation {holder} {holder_objective} {symbol} {temp} {vars_objective}"
                    ));
                }
                Operand::Holder(source) | Operand::Temp(source) => {
                    lines.push(format!(
                        "execute if score {source} {vars_objective} matches 0 run scoreboard players set {holder} {holder_objective} 0"
                    ));
                    lines.push(format!(
                        "execute unless score {source} {vars_objective} matches 0 run scoreboard players operation {holder} {holder_objective} {symbol} {source} {vars_objective}"
                    ));
                }
            }
        }
    }
}

fn fold_literal_binary(op: IntOp, left: i32, right: i32) -> i32 {
    match op {
        IntOp::Add => left.wrapping_add(right),
        IntOp::Sub => left.wrapping_sub(right),
        IntOp::Mul => left.wrapping_mul(right),
        IntOp::Div | IntOp::Rem if right == 0 => 0,
        IntOp::Div => floor_division(left, right),
        IntOp::Rem => floor_remainder(left, right),
    }
}

fn floor_division(left: i32, right: i32) -> i32 {
    let left = i64::from(left);
    let right = i64::from(right);
    let mut quotient = left / right;
    let remainder = left % right;
    if remainder != 0 && ((remainder < 0) != (right < 0)) {
        quotient -= 1;
    }
    i32::try_from(quotient).unwrap_or(i32::MIN)
}

fn floor_remainder(left: i32, right: i32) -> i32 {
    let left = i64::from(left);
    let right = i64::from(right);
    let mut remainder = left % right;
    if remainder != 0 && ((remainder < 0) != (right < 0)) {
        remainder += right;
    }
    i32::try_from(remainder).unwrap_or(0)
}

#[allow(clippy::too_many_lines)]
fn emit_int_expression_optimized(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    context: &EmitContext<'_>,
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
            Operand::Temp(destination)
        }
        AnalyzedIntExpr::PlayerY => {
            let destination = allocate_temp(next_temp, function);
            lines.push(format!(
                "scoreboard players set {destination} {objective} 0"
            ));
            lines.push(format!(
                "execute store result score {destination} {objective} run data get entity @s Pos[1]"
            ));
            Operand::Temp(destination)
        }
        AnalyzedIntExpr::EntityNbtInt { path } => own_operand(emit_entity_nbt_int(
            lines, path, function, objective, next_temp,
        )),
        AnalyzedIntExpr::BlockNbtInt { path } => own_operand(emit_block_nbt_int(
            lines, path, function, objective, next_temp,
        )),
        AnalyzedIntExpr::EntityScore { key } => own_operand(emit_entity_score(
            lines,
            &program.namespace,
            key,
            function,
            objective,
            next_temp,
        )),
        AnalyzedIntExpr::EntityCount { selector } => own_operand(emit_entity_count(
            lines, selector, function, objective, next_temp,
        )),
        AnalyzedIntExpr::BlockMatches { block } => own_operand(emit_block_matches(
            lines, block, function, objective, next_temp,
        )),
        AnalyzedIntExpr::PositionInt { axis } => own_operand(emit_position_int(
            lines,
            &program.namespace,
            *axis,
            function,
            objective,
            next_temp,
        )),
        AnalyzedIntExpr::LocationScore { key } => own_operand(emit_location_score(
            lines,
            &program.namespace,
            key,
            function,
            objective,
            next_temp,
        )),
        AnalyzedIntExpr::GlobalScore { key } => own_operand(emit_global_score(
            lines,
            &program.namespace,
            key,
            function,
            objective,
            next_temp,
        )),
        AnalyzedIntExpr::PredicateMatches { index } => own_operand(emit_predicate_matches(
            lines,
            &program.namespace,
            *index,
            function,
            objective,
            next_temp,
        )),
        AnalyzedIntExpr::GameTime => {
            own_operand(emit_game_time(lines, function, objective, next_temp))
        }
        AnalyzedIntExpr::GameRule { rule } => own_operand(emit_gamerule_int(
            lines, rule, function, objective, next_temp,
        )),
        AnalyzedIntExpr::Neg(inner) => {
            let inner = emit_int_expression_optimized(
                lines, program, inner, function, objective, next_temp, context,
            );
            match inner {
                Operand::Literal(value) => Operand::Literal(value.wrapping_neg()),
                Operand::Holder(source) | Operand::Temp(source) => {
                    let destination = allocate_temp(next_temp, function);
                    lines.push(format!(
                        "scoreboard players set {destination} {objective} 0"
                    ));
                    lines.push(format!(
                        "scoreboard players operation {destination} {objective} -= {source} {objective}"
                    ));
                    Operand::Temp(destination)
                }
            }
        }
        AnalyzedIntExpr::Binary { op, left, right } => {
            let left = emit_int_expression_optimized(
                lines, program, left, function, objective, next_temp, context,
            );
            let right = emit_int_expression_optimized(
                lines, program, right, function, objective, next_temp, context,
            );
            if let (Operand::Literal(left_value), Operand::Literal(right_value)) = (&left, &right) {
                return Operand::Literal(fold_literal_binary(*op, *left_value, *right_value));
            }
            if matches!(op, IntOp::Div | IntOp::Rem)
                && (matches!(left, Operand::Literal(0)) || matches!(right, Operand::Literal(1)))
            {
                return Operand::Literal(0);
            }
            let (destination, right_operand) = match (left, op) {
                (Operand::Temp(holder), _) => (holder, right),
                (Operand::Literal(value), IntOp::Add | IntOp::Mul) => match right {
                    Operand::Temp(holder) => (holder, Operand::Literal(value)),
                    other => {
                        let destination = allocate_temp(next_temp, function);
                        assign_literal(lines, &destination, objective, value);
                        (destination, other)
                    }
                },
                (left, _) => {
                    let destination = allocate_temp(next_temp, function);
                    match left {
                        Operand::Literal(value) => {
                            assign_literal(lines, &destination, objective, value);
                        }
                        Operand::Holder(holder) | Operand::Temp(holder) => lines.push(format!(
                            "scoreboard players operation {destination} {objective} = {holder} {objective}"
                        )),
                    }
                    (destination, right)
                }
            };
            apply_binary_operator(
                lines,
                &destination,
                objective,
                *op,
                right_operand,
                function,
                objective,
                next_temp,
            );
            Operand::Temp(destination)
        }
        AnalyzedIntExpr::Call {
            function: callee,
            namespace,
            public_name,
            arguments,
            ..
        } => {
            let source = emit_runtime_call(
                lines,
                program,
                function,
                objective,
                next_temp,
                callee,
                namespace,
                public_name.as_deref(),
                arguments,
                true,
                context,
            );
            let destination = allocate_temp(next_temp, function);
            if let CallResultSource::Scalar {
                holder: source,
                objective: source_objective,
            } = source
            {
                lines.push(format!(
                    "scoreboard players operation {destination} {objective} = {source} {source_objective}"
                ));
            }
            Operand::Temp(destination)
        }
        AnalyzedIntExpr::EnumCast {
            value,
            discriminants,
        } => {
            let inner = emit_int_expression_optimized(
                lines, program, value, function, objective, next_temp, context,
            );
            own_operand(emit_enum_cast_operand(
                lines,
                inner,
                discriminants,
                function,
                objective,
                next_temp,
                context,
            ))
        }
        AnalyzedIntExpr::StructField { base, field } => emit_struct_field_operand(
            lines, program, base, field, function, objective, next_temp, context,
        ),
        AnalyzedIntExpr::StructCompare {
            left,
            right,
            leaves,
            negated,
        } => emit_struct_compare_operand(
            lines, program, left, right, leaves, *negated, function, objective, next_temp, context,
        ),
        AnalyzedIntExpr::ArrayIndex { base, index } => own_operand(emit_array_index_operand(
            lines, program, base, index, function, objective, next_temp, context,
        )),
        AnalyzedIntExpr::ArrayLen { base } => own_operand(emit_array_len_operand(
            lines, program, base, function, objective, next_temp, context,
        )),
        AnalyzedIntExpr::ValueCompare {
            left,
            right,
            shape,
            negated,
        } => own_operand(emit_value_compare_operand(
            lines, program, left, right, shape, *negated, function, objective, next_temp, context,
        )),
        AnalyzedIntExpr::Compare { .. }
        | AnalyzedIntExpr::Not(_)
        | AnalyzedIntExpr::And(_, _)
        | AnalyzedIntExpr::Or(_, _) => own_operand(emit_boolean_expression(
            lines, program, expression, function, objective, next_temp, context,
        )),
    }
}

fn expression_reads_local(expression: &AnalyzedIntExpr, slot: u32) -> bool {
    match expression {
        AnalyzedIntExpr::Local(candidate) => *candidate == slot,
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => expression_reads_local(inner, slot),
        AnalyzedIntExpr::StructField { base, .. } => struct_reads_local(base, slot),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            struct_reads_local(left, slot) || struct_reads_local(right, slot)
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            array_reads_local(base, slot) || expression_reads_local(index, slot)
        }
        AnalyzedIntExpr::ArrayLen { base } => array_reads_local(base, slot),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            value_reads_local(left, slot) || value_reads_local(right, slot)
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            expression_reads_local(left, slot) || expression_reads_local(right, slot)
        }
        AnalyzedIntExpr::Call { arguments, .. } => arguments
            .iter()
            .any(|argument| value_reads_local(argument, slot)),
        _ => false,
    }
}

fn value_reads_local(value: &AnalyzedValueExpr, slot: u32) -> bool {
    match value {
        AnalyzedValueExpr::Scalar(expression) => expression_reads_local(expression, slot),
        AnalyzedValueExpr::Struct(expression) => struct_reads_local(expression, slot),
        AnalyzedValueExpr::Array(expression) => array_reads_local(expression, slot),
    }
}

fn struct_reads_local(expression: &AnalyzedStructExpr, slot: u32) -> bool {
    match expression {
        AnalyzedStructExpr::Local(candidate) => *candidate == slot,
        AnalyzedStructExpr::Field { base, .. } => struct_reads_local(base, slot),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            array_reads_local(base, slot) || expression_reads_local(index, slot)
        }
        AnalyzedStructExpr::Construct { fields, .. } => fields
            .iter()
            .any(|field| value_reads_local(&field.value, slot)),
        AnalyzedStructExpr::Call { arguments, .. } => arguments
            .iter()
            .any(|argument| value_reads_local(argument, slot)),
    }
}

fn array_reads_local(expression: &AnalyzedArrayExpr, slot: u32) -> bool {
    match expression {
        AnalyzedArrayExpr::Local(candidate) => *candidate == slot,
        AnalyzedArrayExpr::Field { base, .. } => struct_reads_local(base, slot),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            array_reads_local(base, slot) || expression_reads_local(index, slot)
        }
        AnalyzedArrayExpr::Literal(elements) => elements
            .iter()
            .any(|element| value_reads_local(element, slot)),
        AnalyzedArrayExpr::Push { base, value } => {
            array_reads_local(base, slot) || value_reads_local(value, slot)
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            array_reads_local(left, slot) || array_reads_local(right, slot)
        }
        AnalyzedArrayExpr::Call { arguments, .. } => arguments
            .iter()
            .any(|argument| value_reads_local(argument, slot)),
    }
}

fn expression_contains_call(expression: &AnalyzedIntExpr) -> bool {
    match expression {
        AnalyzedIntExpr::Call { .. } => true,
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => expression_contains_call(inner),
        AnalyzedIntExpr::StructField { base, .. } => struct_contains_call(base),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            struct_contains_call(left) || struct_contains_call(right)
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            array_contains_call(base) || expression_contains_call(index)
        }
        AnalyzedIntExpr::ArrayLen { base } => array_contains_call(base),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            value_contains_call(left) || value_contains_call(right)
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            expression_contains_call(left) || expression_contains_call(right)
        }
        _ => false,
    }
}

fn value_contains_call(value: &AnalyzedValueExpr) -> bool {
    match value {
        AnalyzedValueExpr::Scalar(expression) => expression_contains_call(expression),
        AnalyzedValueExpr::Struct(expression) => struct_contains_call(expression),
        AnalyzedValueExpr::Array(expression) => array_contains_call(expression),
    }
}

fn struct_contains_call(expression: &AnalyzedStructExpr) -> bool {
    match expression {
        AnalyzedStructExpr::Local(_) => false,
        AnalyzedStructExpr::Field { base, .. } => struct_contains_call(base),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            array_contains_call(base) || expression_contains_call(index)
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            fields.iter().any(|field| value_contains_call(&field.value))
        }
        AnalyzedStructExpr::Call { .. } => true,
    }
}

fn array_contains_call(expression: &AnalyzedArrayExpr) -> bool {
    match expression {
        AnalyzedArrayExpr::Local(_) => false,
        AnalyzedArrayExpr::Field { base, .. } => struct_contains_call(base),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            array_contains_call(base) || expression_contains_call(index)
        }
        AnalyzedArrayExpr::Literal(elements) => elements.iter().any(value_contains_call),
        AnalyzedArrayExpr::Push { base, value } => {
            array_contains_call(base) || value_contains_call(value)
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            array_contains_call(left) || array_contains_call(right)
        }
        AnalyzedArrayExpr::Call { .. } => true,
    }
}

fn expression_observes_scores(expression: &AnalyzedIntExpr) -> bool {
    match expression {
        AnalyzedIntExpr::PredicateMatches { .. } | AnalyzedIntExpr::EntityCount { .. } => true,
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => expression_observes_scores(inner),
        AnalyzedIntExpr::StructField { base, .. } => struct_observes_scores(base),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            struct_observes_scores(left) || struct_observes_scores(right)
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            array_observes_scores(base) || expression_observes_scores(index)
        }
        AnalyzedIntExpr::ArrayLen { base } => array_observes_scores(base),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            value_observes_scores(left) || value_observes_scores(right)
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            expression_observes_scores(left) || expression_observes_scores(right)
        }
        AnalyzedIntExpr::Call { arguments, .. } => arguments.iter().any(value_observes_scores),
        _ => false,
    }
}

fn value_observes_scores(value: &AnalyzedValueExpr) -> bool {
    match value {
        AnalyzedValueExpr::Scalar(expression) => expression_observes_scores(expression),
        AnalyzedValueExpr::Struct(expression) => struct_observes_scores(expression),
        AnalyzedValueExpr::Array(expression) => array_observes_scores(expression),
    }
}

fn struct_observes_scores(expression: &AnalyzedStructExpr) -> bool {
    match expression {
        AnalyzedStructExpr::Local(_) => false,
        AnalyzedStructExpr::Field { base, .. } => struct_observes_scores(base),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            array_observes_scores(base) || expression_observes_scores(index)
        }
        AnalyzedStructExpr::Construct { fields, .. } => fields
            .iter()
            .any(|field| value_observes_scores(&field.value)),
        AnalyzedStructExpr::Call { arguments, .. } => arguments.iter().any(value_observes_scores),
    }
}

fn array_observes_scores(expression: &AnalyzedArrayExpr) -> bool {
    match expression {
        AnalyzedArrayExpr::Local(_) => false,
        AnalyzedArrayExpr::Field { base, .. } => struct_observes_scores(base),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            array_observes_scores(base) || expression_observes_scores(index)
        }
        AnalyzedArrayExpr::Literal(elements) => elements.iter().any(value_observes_scores),
        AnalyzedArrayExpr::Push { base, value } => {
            array_observes_scores(base) || value_observes_scores(value)
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            array_observes_scores(left) || array_observes_scores(right)
        }
        AnalyzedArrayExpr::Call { arguments, .. } => arguments.iter().any(value_observes_scores),
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn emit_expression_into_holder(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedIntExpr,
    function: &str,
    vars_objective: &str,
    next_temp: &mut u32,
    destination: &str,
    destination_objective: &str,
    context: &EmitContext<'_>,
) {
    if emit_query_into_holder(
        lines,
        program,
        expression,
        function,
        destination,
        destination_objective,
    ) {
        return;
    }
    match expression {
        AnalyzedIntExpr::Literal(value) => {
            assign_literal(lines, destination, destination_objective, *value);
        }
        AnalyzedIntExpr::Local(slot) => {
            let source = local_holder(function, *slot);
            if destination != source || destination_objective != vars_objective {
                lines.push(format!(
                    "scoreboard players operation {destination} {destination_objective} = {source} {vars_objective}"
                ));
            }
        }
        AnalyzedIntExpr::Neg(inner) => {
            let inner = emit_int_expression_optimized(
                lines,
                program,
                inner,
                function,
                vars_objective,
                next_temp,
                context,
            );
            match inner {
                Operand::Literal(value) => {
                    assign_literal(
                        lines,
                        destination,
                        destination_objective,
                        value.wrapping_neg(),
                    );
                }
                Operand::Holder(source) | Operand::Temp(source) => {
                    assign_literal(lines, destination, destination_objective, 0);
                    lines.push(format!(
                        "scoreboard players operation {destination} {destination_objective} -= {source} {vars_objective}"
                    ));
                }
            }
        }
        AnalyzedIntExpr::Binary { op, left, right } => {
            emit_expression_into_holder(
                lines,
                program,
                left,
                function,
                vars_objective,
                next_temp,
                destination,
                destination_objective,
                context,
            );
            let right = emit_int_expression_optimized(
                lines,
                program,
                right,
                function,
                vars_objective,
                next_temp,
                context,
            );
            apply_binary_operator(
                lines,
                destination,
                destination_objective,
                *op,
                right,
                function,
                vars_objective,
                next_temp,
            );
        }
        AnalyzedIntExpr::Call {
            function: callee,
            namespace,
            public_name,
            arguments,
            ..
        } => {
            let source = emit_runtime_call(
                lines,
                program,
                function,
                vars_objective,
                next_temp,
                callee,
                namespace,
                public_name.as_deref(),
                arguments,
                true,
                context,
            );
            if let CallResultSource::Scalar { holder, objective } = source {
                lines.push(format!(
                    "scoreboard players operation {destination} {destination_objective} = {holder} {objective}"
                ));
            }
        }
        _ => {
            let operand = emit_int_expression_optimized(
                lines,
                program,
                expression,
                function,
                vars_objective,
                next_temp,
                context,
            );
            copy_operand(
                lines,
                destination,
                destination_objective,
                operand,
                vars_objective,
            );
        }
    }
}

#[allow(clippy::too_many_lines)]
fn emit_query_into_holder(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedIntExpr,
    function: &str,
    destination: &str,
    destination_objective: &str,
) -> bool {
    match expression {
        AnalyzedIntExpr::PlayerHealth => {
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} run data get entity @s Health"
            ));
        }
        AnalyzedIntExpr::PlayerY => {
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} run data get entity @s Pos[1]"
            ));
        }
        AnalyzedIntExpr::EntityNbtInt { path } => {
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} run data get entity @s {path}"
            ));
        }
        AnalyzedIntExpr::BlockNbtInt { path } => {
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} run data get block ~ ~ ~ {path}"
            ));
        }
        AnalyzedIntExpr::EntityScore { key } => {
            let score_objective = entity_score_objective(&program.namespace, key);
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} run scoreboard players get @s {score_objective}"
            ));
        }
        AnalyzedIntExpr::GlobalScore { key } => {
            let score_objective = global_score_objective(&program.namespace, key);
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} run scoreboard players get {} {score_objective}",
                global_score_holder()
            ));
        }
        AnalyzedIntExpr::LocationScore { key } => {
            let tag = location_score_tag(&program.namespace, key);
            let score_objective = location_score_objective(&program.namespace, key);
            ensure_location_marker(lines, &tag, &score_objective);
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} run scoreboard players get @e[type=minecraft:marker,tag={tag},distance=..0.1,limit=1] {score_objective}"
            ));
        }
        AnalyzedIntExpr::PredicateMatches { index } => {
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} if predicate {}",
                predicate_resource_id(&program.namespace, *index)
            ));
        }
        AnalyzedIntExpr::EntityCount { selector } => {
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} if entity {selector}"
            ));
        }
        AnalyzedIntExpr::BlockMatches { block } => {
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} if block ~ ~ ~ {block}"
            ));
        }
        AnalyzedIntExpr::PositionInt { axis } => {
            let tag = format!(
                "bspos_{}_{}_{}",
                sanitize_tag_part(&program.namespace),
                sanitize_tag_part(function),
                sanitize_tag_part(destination)
            );
            lines.push(format!(
                "summon minecraft:marker ~ ~ ~ {{Tags:[\"{tag}\"]}}"
            ));
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} run data get entity @e[type=minecraft:marker,tag={tag},limit=1,sort=nearest,distance=..0.01] Pos[{axis}]"
            ));
            lines.push(format!("kill @e[type=minecraft:marker,tag={tag}]"));
        }
        AnalyzedIntExpr::GameTime => {
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} run time query gametime"
            ));
        }
        AnalyzedIntExpr::GameRule { rule } => {
            assign_literal(lines, destination, destination_objective, 0);
            lines.push(format!(
                "execute store result score {destination} {destination_objective} run gamerule {rule}"
            ));
        }
        _ => return false,
    }
    true
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn emit_local_store_optimized(
    lines: &mut Vec<String>,
    program: &Program,
    function: &Function,
    vars_objective: &str,
    next_temp: &mut u32,
    slot: u32,
    value: &AnalyzedIntExpr,
    context: &EmitContext<'_>,
) -> bool {
    let destination = local_holder(&function.name, slot);
    if !expression_reads_local(value, slot) {
        emit_expression_into_holder(
            lines,
            program,
            value,
            &function.name,
            vars_objective,
            next_temp,
            &destination,
            vars_objective,
            context,
        );
        return true;
    }
    if let AnalyzedIntExpr::Binary { op, left, right } = value {
        if matches!(**left, AnalyzedIntExpr::Local(candidate) if candidate == slot) {
            let right = emit_int_expression_optimized(
                lines,
                program,
                right,
                &function.name,
                vars_objective,
                next_temp,
                context,
            );
            apply_binary_operator(
                lines,
                &destination,
                vars_objective,
                *op,
                right,
                &function.name,
                vars_objective,
                next_temp,
            );
            return true;
        }
        if matches!(**right, AnalyzedIntExpr::Local(candidate) if candidate == slot) {
            let left = emit_int_expression_optimized(
                lines,
                program,
                left,
                &function.name,
                vars_objective,
                next_temp,
                context,
            );
            match op {
                IntOp::Add | IntOp::Mul => {
                    apply_binary_operator(
                        lines,
                        &destination,
                        vars_objective,
                        *op,
                        left,
                        &function.name,
                        vars_objective,
                        next_temp,
                    );
                    return true;
                }
                IntOp::Sub => {
                    let temp = allocate_temp(next_temp, &function.name);
                    copy_operand(lines, &temp, vars_objective, left, vars_objective);
                    lines.push(format!(
                        "scoreboard players operation {temp} {vars_objective} -= {destination} {vars_objective}"
                    ));
                    lines.push(format!(
                        "scoreboard players operation {destination} {vars_objective} = {temp} {vars_objective}"
                    ));
                    return true;
                }
                IntOp::Div | IntOp::Rem => {}
            }
        }
    }
    if let AnalyzedIntExpr::Neg(inner) = value
        && matches!(**inner, AnalyzedIntExpr::Local(candidate) if candidate == slot)
    {
        let temp = allocate_temp(next_temp, &function.name);
        assign_literal(lines, &temp, vars_objective, 0);
        lines.push(format!(
            "scoreboard players operation {temp} {vars_objective} -= {destination} {vars_objective}"
        ));
        lines.push(format!(
            "scoreboard players operation {destination} {vars_objective} = {temp} {vars_objective}"
        ));
        return true;
    }
    let operand = emit_int_expression_optimized(
        lines,
        program,
        value,
        &function.name,
        vars_objective,
        next_temp,
        context,
    );
    assign_holder(lines, &destination, operand, vars_objective);
    true
}

#[derive(Clone, Copy)]
enum ScoreTarget<'a> {
    Entity(&'a str),
    Global(&'a str),
    Location(&'a str),
}

impl ScoreTarget<'_> {
    fn parts(&self, namespace: &str) -> (String, String, Option<String>) {
        match self {
            Self::Entity(key) => (
                "@s".to_owned(),
                entity_score_objective(namespace, key),
                None,
            ),
            Self::Global(key) => (
                global_score_holder().to_owned(),
                global_score_objective(namespace, key),
                None,
            ),
            Self::Location(key) => (
                format!(
                    "@e[type=minecraft:marker,tag={},distance=..0.1,limit=1]",
                    location_score_tag(namespace, key)
                ),
                location_score_objective(namespace, key),
                Some(location_score_tag(namespace, key)),
            ),
        }
    }

    fn is_self_score(&self, expression: &AnalyzedIntExpr) -> bool {
        match (self, expression) {
            (Self::Entity(key), AnalyzedIntExpr::EntityScore { key: value })
            | (Self::Global(key), AnalyzedIntExpr::GlobalScore { key: value })
            | (Self::Location(key), AnalyzedIntExpr::LocationScore { key: value }) => *key == value,
            _ => false,
        }
    }

    fn expression_reads(&self, expression: &AnalyzedIntExpr) -> bool {
        if self.is_self_score(expression) {
            return true;
        }
        match expression {
            AnalyzedIntExpr::Neg(inner)
            | AnalyzedIntExpr::Not(inner)
            | AnalyzedIntExpr::EnumCast { value: inner, .. } => self.expression_reads(inner),
            AnalyzedIntExpr::StructField { base, .. } => self.struct_reads(base),
            AnalyzedIntExpr::StructCompare { left, right, .. } => {
                self.struct_reads(left) || self.struct_reads(right)
            }
            AnalyzedIntExpr::ArrayIndex { base, index } => {
                self.array_reads(base) || self.expression_reads(index)
            }
            AnalyzedIntExpr::ArrayLen { base } => self.array_reads(base),
            AnalyzedIntExpr::ValueCompare { left, right, .. } => {
                self.value_reads(left) || self.value_reads(right)
            }
            AnalyzedIntExpr::Binary { left, right, .. }
            | AnalyzedIntExpr::Compare { left, right, .. }
            | AnalyzedIntExpr::And(left, right)
            | AnalyzedIntExpr::Or(left, right) => {
                self.expression_reads(left) || self.expression_reads(right)
            }
            AnalyzedIntExpr::Call { arguments, .. } => {
                arguments.iter().any(|argument| self.value_reads(argument))
            }
            _ => false,
        }
    }

    fn value_reads(&self, value: &AnalyzedValueExpr) -> bool {
        match value {
            AnalyzedValueExpr::Scalar(expression) => self.expression_reads(expression),
            AnalyzedValueExpr::Struct(expression) => self.struct_reads(expression),
            AnalyzedValueExpr::Array(expression) => self.array_reads(expression),
        }
    }

    fn struct_reads(&self, expression: &AnalyzedStructExpr) -> bool {
        match expression {
            AnalyzedStructExpr::Local(_) => false,
            AnalyzedStructExpr::Field { base, .. } => self.struct_reads(base),
            AnalyzedStructExpr::ArrayElement { base, index } => {
                self.array_reads(base) || self.expression_reads(index)
            }
            AnalyzedStructExpr::Construct { fields, .. } => {
                fields.iter().any(|field| self.value_reads(&field.value))
            }
            AnalyzedStructExpr::Call { arguments, .. } => {
                arguments.iter().any(|argument| self.value_reads(argument))
            }
        }
    }

    fn array_reads(&self, expression: &AnalyzedArrayExpr) -> bool {
        match expression {
            AnalyzedArrayExpr::Local(_) => false,
            AnalyzedArrayExpr::Field { base, .. } => self.struct_reads(base),
            AnalyzedArrayExpr::Index { base, index }
            | AnalyzedArrayExpr::Remove { base, index } => {
                self.array_reads(base) || self.expression_reads(index)
            }
            AnalyzedArrayExpr::Literal(elements) => {
                elements.iter().any(|element| self.value_reads(element))
            }
            AnalyzedArrayExpr::Push { base, value } => {
                self.array_reads(base) || self.value_reads(value)
            }
            AnalyzedArrayExpr::Concat { left, right } => {
                self.array_reads(left) || self.array_reads(right)
            }
            AnalyzedArrayExpr::Call { arguments, .. } => {
                arguments.iter().any(|argument| self.value_reads(argument))
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_score_store_optimized(
    lines: &mut Vec<String>,
    program: &Program,
    function: &Function,
    vars_objective: &str,
    next_temp: &mut u32,
    target: ScoreTarget<'_>,
    value: &AnalyzedIntExpr,
    context: &EmitContext<'_>,
) -> bool {
    let (destination, destination_objective, location_tag) = target.parts(&program.namespace);
    if let Some(tag) = &location_tag {
        ensure_location_marker(lines, tag, &destination_objective);
    }
    if let AnalyzedIntExpr::Binary { op, left, right } = value {
        let left_is_target = target.is_self_score(left);
        let right_is_target = target.is_self_score(right);
        if left_is_target || (right_is_target && matches!(op, IntOp::Add | IntOp::Mul)) {
            let operand_expression = if left_is_target {
                right.as_ref()
            } else {
                left.as_ref()
            };
            let operand = emit_int_expression_optimized(
                lines,
                program,
                operand_expression,
                &function.name,
                vars_objective,
                next_temp,
                context,
            );
            apply_binary_operator(
                lines,
                &destination,
                &destination_objective,
                *op,
                operand,
                &function.name,
                vars_objective,
                next_temp,
            );
            return true;
        }
        if right_is_target && *op == IntOp::Sub {
            let left = emit_int_expression_optimized(
                lines,
                program,
                left,
                &function.name,
                vars_objective,
                next_temp,
                context,
            );
            let temp = allocate_temp(next_temp, &function.name);
            copy_operand(lines, &temp, vars_objective, left, vars_objective);
            lines.push(format!(
                "scoreboard players operation {temp} {vars_objective} -= {destination} {destination_objective}"
            ));
            lines.push(format!(
                "scoreboard players operation {destination} {destination_objective} = {temp} {vars_objective}"
            ));
            return true;
        }
    }
    let direct = !target.expression_reads(value)
        && !expression_contains_call(value)
        && !expression_observes_scores(value)
        && !matches!(
            value,
            AnalyzedIntExpr::Local(_) | AnalyzedIntExpr::Literal(_)
        );
    if direct {
        emit_expression_into_holder(
            lines,
            program,
            value,
            &function.name,
            vars_objective,
            next_temp,
            &destination,
            &destination_objective,
            context,
        );
        return true;
    }
    let operand = emit_int_expression_optimized(
        lines,
        program,
        value,
        &function.name,
        vars_objective,
        next_temp,
        context,
    );
    copy_operand(
        lines,
        &destination,
        &destination_objective,
        operand,
        vars_objective,
    );
    true
}

enum ConditionTests {
    Always(bool),
    Test { positive: String, negative: String },
}

#[allow(clippy::too_many_arguments)]
fn build_condition_tests(
    lines: &mut Vec<String>,
    program: &Program,
    condition: &AnalyzedCondition,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    context: &EmitContext<'_>,
) -> ConditionTests {
    match condition {
        AnalyzedCondition::Bool(value) => ConditionTests::Always(*value),
        AnalyzedCondition::Compare { op, left, right } => {
            let left = emit_int_expression_optimized(
                lines, program, left, function, objective, next_temp, context,
            );
            let right = emit_int_expression_optimized(
                lines, program, right, function, objective, next_temp, context,
            );
            match (&left, &right) {
                (Operand::Literal(left_value), Operand::Literal(right_value)) => {
                    ConditionTests::Always(compare_literal_ints(*op, *left_value, *right_value))
                }
                (Operand::Literal(value), Operand::Holder(_) | Operand::Temp(_)) => {
                    let flipped = flip_compare_op(*op);
                    build_holder_literal_tests(flipped, right_holder(&right), objective, *value)
                }
                (Operand::Holder(_) | Operand::Temp(_), Operand::Literal(value)) => {
                    build_holder_literal_tests(*op, right_holder(&left), objective, *value)
                }
                (Operand::Holder(_) | Operand::Temp(_), Operand::Holder(_) | Operand::Temp(_)) => {
                    let left_holder = right_holder(&left);
                    let right_holder = right_holder(&right);
                    let symbol = match op {
                        CompareOp::Lt => "<",
                        CompareOp::Le => "<=",
                        CompareOp::Gt => ">",
                        CompareOp::Ge => ">=",
                        CompareOp::Eq | CompareOp::Ne => "=",
                    };
                    let positive = if *op == CompareOp::Ne {
                        format!(
                            "unless score {left_holder} {objective} {symbol} {right_holder} {objective}"
                        )
                    } else {
                        format!(
                            "if score {left_holder} {objective} {symbol} {right_holder} {objective}"
                        )
                    };
                    let negative = if *op == CompareOp::Ne {
                        format!(
                            "if score {left_holder} {objective} {symbol} {right_holder} {objective}"
                        )
                    } else {
                        format!(
                            "unless score {left_holder} {objective} {symbol} {right_holder} {objective}"
                        )
                    };
                    ConditionTests::Test { positive, negative }
                }
            }
        }
    }
}

const fn compare_literal_ints(op: CompareOp, left: i32, right: i32) -> bool {
    match op {
        CompareOp::Lt => left < right,
        CompareOp::Le => left <= right,
        CompareOp::Gt => left > right,
        CompareOp::Ge => left >= right,
        CompareOp::Eq => left == right,
        CompareOp::Ne => left != right,
    }
}

const fn flip_compare_op(op: CompareOp) -> CompareOp {
    match op {
        CompareOp::Lt => CompareOp::Gt,
        CompareOp::Le => CompareOp::Ge,
        CompareOp::Gt => CompareOp::Lt,
        CompareOp::Ge => CompareOp::Le,
        CompareOp::Eq => CompareOp::Eq,
        CompareOp::Ne => CompareOp::Ne,
    }
}

fn right_holder(operand: &Operand) -> &str {
    operand_holder(operand).unwrap_or("#__bs_missing")
}

fn build_holder_literal_tests(
    op: CompareOp,
    holder: &str,
    objective: &str,
    value: i32,
) -> ConditionTests {
    match op {
        CompareOp::Eq => ConditionTests::Test {
            positive: format!("if score {holder} {objective} matches {value}"),
            negative: format!("unless score {holder} {objective} matches {value}"),
        },
        CompareOp::Ne => ConditionTests::Test {
            positive: format!("unless score {holder} {objective} matches {value}"),
            negative: format!("if score {holder} {objective} matches {value}"),
        },
        CompareOp::Le => {
            if value == i32::MAX {
                ConditionTests::Always(true)
            } else {
                let range = format!("..{value}");
                ConditionTests::Test {
                    positive: format!("if score {holder} {objective} matches {range}"),
                    negative: format!("unless score {holder} {objective} matches {range}"),
                }
            }
        }
        CompareOp::Ge => {
            if value == i32::MIN {
                ConditionTests::Always(true)
            } else {
                let range = format!("{value}..");
                ConditionTests::Test {
                    positive: format!("if score {holder} {objective} matches {range}"),
                    negative: format!("unless score {holder} {objective} matches {range}"),
                }
            }
        }
        CompareOp::Lt => {
            if value == i32::MIN {
                ConditionTests::Always(false)
            } else {
                let range = format!("..{}", value - 1);
                ConditionTests::Test {
                    positive: format!("if score {holder} {objective} matches {range}"),
                    negative: format!("unless score {holder} {objective} matches {range}"),
                }
            }
        }
        CompareOp::Gt => {
            if value == i32::MAX {
                ConditionTests::Always(false)
            } else {
                let range = format!("{}..", value + 1);
                ConditionTests::Test {
                    positive: format!("if score {holder} {objective} matches {range}"),
                    negative: format!("unless score {holder} {objective} matches {range}"),
                }
            }
        }
    }
}

fn is_noop_block(function: &Function, index: usize, async_function: bool) -> bool {
    if async_function {
        return false;
    }
    let is_loop_exit = function.blocks.iter().any(|block| {
        matches!(
            &block.terminator,
            Terminator::LoopBranch { exit_block, .. } if *exit_block == index
        )
    });
    !is_loop_exit
        && function.blocks.get(index).is_some_and(|block| {
            block.operations.is_empty() && matches!(block.terminator, Terminator::Return)
        })
}

fn append_branch_optimized(
    lines: &mut Vec<String>,
    condition: &AnalyzedCondition,
    targets: (usize, usize),
    context: &BlockContext<'_, '_>,
    next_temp: &mut u32,
) {
    let (then_block, else_block) = targets;
    let function = context.function;
    let objective = context.vars_objective;
    let then_noop = is_noop_block(function, then_block, context.async_function);
    let else_noop = is_noop_block(function, else_block, context.async_function);
    if then_noop && else_noop {
        return;
    }
    let then_id = block_target_id(
        context.namespace,
        function,
        then_block,
        context.async_function,
    );
    let else_id = block_target_id(
        context.namespace,
        function,
        else_block,
        context.async_function,
    );
    let tests = build_condition_tests(
        lines,
        context.program,
        condition,
        &function.name,
        objective,
        next_temp,
        &context.context,
    );
    if then_noop || else_noop {
        let (call, run_when_true) = if then_noop {
            (else_id, false)
        } else {
            (then_id, true)
        };
        match tests {
            ConditionTests::Always(value) => {
                if value == run_when_true {
                    lines.push(format!("function {call}"));
                }
            }
            ConditionTests::Test { positive, negative } => {
                let clause = if run_when_true { positive } else { negative };
                lines.push(format!("execute {clause} run function {call}"));
            }
        }
        return;
    }
    match tests {
        ConditionTests::Always(true) => lines.push(format!("function {then_id}")),
        ConditionTests::Always(false) => lines.push(format!("function {else_id}")),
        ConditionTests::Test { positive, .. } => {
            let flag = allocate_temp(next_temp, &function.name);
            lines.push(format!("scoreboard players set {flag} {objective} 0"));
            lines.push(format!(
                "execute {positive} run scoreboard players set {flag} {objective} 1"
            ));
            lines.push(format!(
                "execute if score {flag} {objective} matches 1 run function {then_id}"
            ));
            lines.push(format!(
                "execute if score {flag} {objective} matches 0 run function {else_id}"
            ));
        }
    }
}

fn append_loop_branch_optimized(
    lines: &mut Vec<String>,
    condition: &AnalyzedCondition,
    targets: (usize, usize),
    remaining_slot: u32,
    context: &BlockContext<'_, '_>,
    next_temp: &mut u32,
) {
    let function = context.function;
    let objective = context.vars_objective;
    let (body_block, exit_block) = targets;
    let body_id = block_target_id(
        context.namespace,
        function,
        body_block,
        context.async_function,
    );
    let exit_id = block_target_id(
        context.namespace,
        function,
        exit_block,
        context.async_function,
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
        AnalyzedCondition::Compare { .. } => {
            let tests = build_condition_tests(
                lines,
                context.program,
                condition,
                &function.name,
                objective,
                next_temp,
                &context.context,
            );
            match tests {
                ConditionTests::Always(false) => lines.push(format!(
                    "execute if score {counter} {objective} matches 1.. run function {exit_id}"
                )),
                ConditionTests::Always(true) => lines.push(format!(
                    "execute if score {counter} {objective} matches 1.. run function {body_id}"
                )),
                ConditionTests::Test { positive, .. } => {
                    let flag = allocate_temp(next_temp, &function.name);
                    lines.push(format!("scoreboard players set {flag} {objective} 0"));
                    lines.push(format!(
                        "execute if score {counter} {objective} matches 1.. {positive} run scoreboard players set {flag} {objective} 1"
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
        Operand::Holder(holder) | Operand::Temp(holder) => holder,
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

fn assign_holder(lines: &mut Vec<String>, target: &str, operand: Operand, objective: &str) {
    assign_holder_from(lines, target, operand, objective, objective);
}

fn assign_holder_from(
    lines: &mut Vec<String>,
    target: &str,
    operand: Operand,
    target_objective: &str,
    source_objective: &str,
) {
    match operand {
        Operand::Literal(value) => {
            lines.push(format!(
                "scoreboard players set {target} {target_objective} {value}"
            ));
        }
        Operand::Holder(holder) | Operand::Temp(holder) => {
            lines.push(format!(
                "scoreboard players operation {target} {target_objective} = {holder} {source_objective}"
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

#[allow(clippy::too_many_lines)]
fn append_terminator(
    lines: &mut Vec<String>,
    block: &Block,
    objective: Option<&str>,
    context: &BlockContext<'_, '_>,
    next_temp: &mut u32,
) {
    let _ = objective;
    let function = context.function;
    match &block.terminator {
        Terminator::Return => {
            emit_task_local_cleanup(
                lines,
                context.program,
                &function.name,
                context.vars_objective,
                &context.context,
            );
            if context.async_function {
                lines.push(format!(
                    "data modify storage {TASK_STORAGE} current.action set value 1"
                ));
            }
        }
        Terminator::Suspend { ticks, next } => {
            if context.async_function {
                append_async_suspend(lines, context, *ticks, *next);
            }
        }
        Terminator::WaitUntil {
            condition: _,
            next,
            site,
        } => {
            if context.async_function {
                append_async_wait_until(lines, context, *next, *site);
            }
        }
        Terminator::AwaitCall {
            function: callee,
            namespace,
            public_name: _,
            arguments,
            result,
            next,
        } => {
            if context.async_function {
                append_async_await_call(
                    lines,
                    context,
                    next_temp,
                    callee,
                    namespace,
                    arguments,
                    result.as_ref(),
                    *next,
                );
            }
        }
        Terminator::AwaitTask { task, result, next } => {
            if context.async_function {
                append_async_await_task(lines, context, next_temp, task, result.as_ref(), *next);
            }
        }
        Terminator::Jump { target } => {
            lines.push(format!(
                "function {}",
                block_target_id(context.namespace, function, *target, context.async_function,)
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
            let return_type = function.return_type.clone();
            match (&return_type, value) {
                (Some(CheckedType::Task(_)), AnalyzedValueExpr::Scalar(expression)) => {
                    let tasks = context
                        .context
                        .tasks
                        .expect("task return requires task runtime metadata");
                    let new_value = emit_task_scalar_owned(
                        lines,
                        context.program,
                        expression,
                        &function.name,
                        context.vars_objective,
                        next_temp,
                        context.optimize,
                        &context.context,
                    );
                    if context.async_function {
                        emit_task_release_nbt(
                            lines,
                            TASK_STORAGE,
                            "current.frames[0].result_scalar",
                            tasks,
                        );
                        lines.push(format!(
                            "execute store result storage {TASK_STORAGE} current.frames[0].result_scalar int 1 run scoreboard players get {new_value} {}",
                            context.vars_objective
                        ));
                    } else {
                        let target = result_holder(&function.name);
                        emit_task_release_score(lines, &target, context.vars_objective, tasks);
                        lines.push(format!(
                            "scoreboard players operation {target} {} = {new_value} {}",
                            context.vars_objective, context.vars_objective
                        ));
                    }
                    lines.push(format!(
                        "scoreboard players set {new_value} {} 0",
                        context.vars_objective
                    ));
                }
                (Some(ty), AnalyzedValueExpr::Scalar(expression)) if ty.is_scalar() => {
                    let operand = emit_int_expression(
                        lines,
                        context.program,
                        expression,
                        &function.name,
                        context.vars_objective,
                        next_temp,
                        context.optimize,
                        &context.context,
                    );
                    assign_holder(
                        lines,
                        &result_holder(&function.name),
                        operand,
                        context.vars_objective,
                    );
                    if context.async_function {
                        lines.push(format!(
                            "execute store result storage {TASK_STORAGE} current.frames[0].result_scalar int 1 run scoreboard players get {} {}",
                            result_holder(&function.name),
                            context.vars_objective
                        ));
                    }
                }
                (Some(ty), _) if !ty.is_scalar() => {
                    let storage = aggregate_storage_id(context.namespace);
                    let destination = aggregate_result_path(&function.name);
                    if let Some(tasks) = context.context.tasks {
                        let shape = tasks.shape_of(ty);
                        if shape != 0 {
                            let scratch = allocate_aggregate_temp(next_temp, &function.name);
                            emit_value_into_storage_typed(
                                lines,
                                context.program,
                                value,
                                &function.name,
                                context.vars_objective,
                                next_temp,
                                &storage,
                                &scratch,
                                Some(ty),
                                &context.context,
                            );
                            emit_task_shape_at(
                                lines,
                                &storage,
                                &destination,
                                shape,
                                task::TASK_RELEASE,
                                tasks,
                            );
                            lines.push(format!(
                                "execute if data storage {storage} {destination} run data remove storage {storage} {destination}"
                            ));
                            copy_storage_value(lines, &storage, &destination, &scratch);
                            lines.push(format!(
                                "execute if data storage {storage} {scratch} run data remove storage {storage} {scratch}"
                            ));
                            if context.async_function {
                                lines.push(format!(
                                    "execute if data storage {storage} {destination} run data modify storage {TASK_STORAGE} current.frames[0].result_aggregate set from storage {storage} {destination}"
                                ));
                                lines.push(format!(
                                    "execute if data storage {storage} {destination} run data remove storage {storage} {destination}"
                                ));
                            }
                            emit_task_local_cleanup(
                                lines,
                                context.program,
                                &function.name,
                                context.vars_objective,
                                &context.context,
                            );
                            if context.async_function {
                                lines.push(format!(
                                    "data modify storage {TASK_STORAGE} current.action set value 1"
                                ));
                            }
                            return;
                        }
                    }
                    emit_value_into_storage(
                        lines,
                        context.program,
                        value,
                        &function.name,
                        context.vars_objective,
                        next_temp,
                        &storage,
                        &destination,
                        &context.context,
                    );
                    if context.async_function {
                        lines.push(format!(
                            "execute if data storage {storage} {destination} run data modify storage {TASK_STORAGE} current.frames[0].result_aggregate set from storage {storage} {destination}"
                        ));
                    }
                }
                _ => {}
            }
            emit_task_local_cleanup(
                lines,
                context.program,
                &function.name,
                context.vars_objective,
                &context.context,
            );
            if context.async_function {
                lines.push(format!(
                    "data modify storage {TASK_STORAGE} current.action set value 1"
                ));
            }
        }
    }
}

fn emit_task_set_direction(lines: &mut Vec<String>, direction: u8) {
    lines.push(format!(
        "scoreboard players set {} {TASK_OBJECTIVE} {direction}",
        task::TASK_DIRECTION_HOLDER
    ));
}

fn emit_task_retain_score(
    lines: &mut Vec<String>,
    holder: &str,
    objective: &str,
    tasks: &TaskRuntimeInfo,
) {
    lines.push(format!(
        "scoreboard players operation {} {TASK_OBJECTIVE} = {holder} {objective}",
        task::TASK_HANDLE_HOLDER
    ));
    lines.push(format!("function {}", tasks.helper_id("retain_handle")));
}

fn emit_task_release_score(
    lines: &mut Vec<String>,
    holder: &str,
    objective: &str,
    tasks: &TaskRuntimeInfo,
) {
    lines.push(format!(
        "scoreboard players operation {} {TASK_OBJECTIVE} = {holder} {objective}",
        task::TASK_HANDLE_HOLDER
    ));
    lines.push(format!("function {}", tasks.helper_id("release_handle")));
    lines.push(format!("scoreboard players set {holder} {objective} 0"));
}

fn emit_task_retain_score_guarded(
    lines: &mut Vec<String>,
    conditions: &str,
    holder: &str,
    objective: &str,
    tasks: &TaskRuntimeInfo,
) {
    lines.push(format!(
        "execute {conditions} run scoreboard players operation {} {TASK_OBJECTIVE} = {holder} {objective}",
        task::TASK_HANDLE_HOLDER
    ));
    lines.push(format!(
        "execute {conditions} run function {}",
        tasks.helper_id("retain_handle")
    ));
}

fn emit_task_release_score_guarded(
    lines: &mut Vec<String>,
    conditions: &str,
    holder: &str,
    objective: &str,
    tasks: &TaskRuntimeInfo,
) {
    lines.push(format!(
        "execute {conditions} run scoreboard players operation {} {TASK_OBJECTIVE} = {holder} {objective}",
        task::TASK_HANDLE_HOLDER
    ));
    lines.push(format!(
        "execute {conditions} run function {}",
        tasks.helper_id("release_handle")
    ));
    lines.push(format!(
        "execute {conditions} run scoreboard players set {holder} {objective} 0"
    ));
}

fn emit_task_shape_at_guarded(
    lines: &mut Vec<String>,
    conditions: &str,
    storage: &str,
    path: &str,
    shape_id: u32,
    direction: u8,
    tasks: &TaskRuntimeInfo,
) {
    if shape_id == 0 {
        return;
    }
    lines.push(format!(
        "execute {conditions} run scoreboard players set {} {TASK_OBJECTIVE} {direction}",
        task::TASK_DIRECTION_HOLDER
    ));
    lines.push(format!(
        "execute {conditions} run scoreboard players set {} {TASK_OBJECTIVE} {shape_id}",
        task::TASK_SHAPE_HOLDER
    ));
    let source_cond = format!("{conditions} if data storage {storage} {path}");
    lines.push(format!(
        "execute {source_cond} run data modify storage {} {} set from storage {storage} {path}",
        task::TASK_WORK_STORAGE,
        task::TASK_ITEM_PATH
    ));
    lines.push(format!(
        "execute {source_cond} run function {}",
        tasks.apply_shape_helper_id()
    ));
}

fn emit_task_release_nbt(
    lines: &mut Vec<String>,
    storage: &str,
    path: &str,
    tasks: &TaskRuntimeInfo,
) {
    lines.push(format!(
        "scoreboard players set {} {TASK_OBJECTIVE} 0",
        task::TASK_HANDLE_HOLDER
    ));
    lines.push(format!(
        "execute if data storage {storage} {path} run execute store result score {} {TASK_OBJECTIVE} run data get storage {storage} {path}",
        task::TASK_HANDLE_HOLDER
    ));
    lines.push(format!("function {}", tasks.helper_id("release_handle")));
}

/// Applies a shape walker operation to a value stored in NBT storage at
/// `storage path`. `direction` is `TASK_RELEASE` or `TASK_RETAIN`.
fn emit_task_shape_at(
    lines: &mut Vec<String>,
    storage: &str,
    path: &str,
    shape_id: u32,
    direction: u8,
    tasks: &TaskRuntimeInfo,
) {
    if shape_id == 0 {
        return;
    }
    emit_task_set_direction(lines, direction);
    lines.push(format!(
        "scoreboard players set {} {TASK_OBJECTIVE} {shape_id}",
        task::TASK_SHAPE_HOLDER
    ));
    lines.push(format!(
        "execute if data storage {storage} {path} run data modify storage {} {} set from storage {storage} {path}",
        task::TASK_WORK_STORAGE,
        task::TASK_ITEM_PATH
    ));
    lines.push(format!(
        "execute if data storage {storage} {path} run function {}",
        tasks.apply_shape_helper_id()
    ));
}

fn function_definition<'a>(program: &'a Program, function_name: &str) -> Option<&'a Function> {
    program
        .functions
        .iter()
        .chain(program.hooks.iter().map(|hook| &hook.function))
        .find(|function| function.name == function_name)
}

fn function_local_type(program: &Program, function_name: &str, slot: u32) -> Option<CheckedType> {
    let slot_index = usize::try_from(slot).ok()?;
    function_definition(program, function_name)
        .and_then(|function| function.local_types.get(slot_index))
        .cloned()
}

fn callee_return_type(
    program: &Program,
    namespace: &str,
    callee: &str,
    context: &EmitContext<'_>,
) -> Option<CheckedType> {
    let target_namespace = if namespace.is_empty() {
        program.namespace.as_str()
    } else {
        namespace
    };
    if let Some(tasks) = context.tasks
        && let Some(signature) = tasks.signature(target_namespace, callee)
    {
        return signature.return_type.clone();
    }
    if target_namespace == program.namespace {
        program
            .functions
            .iter()
            .find(|function| function.name == callee)
            .and_then(|function| function.return_type.clone())
    } else {
        None
    }
}

fn callee_parameter_types(
    program: &Program,
    namespace: &str,
    callee: &str,
    context: &EmitContext<'_>,
) -> Vec<CheckedType> {
    let target_namespace = if namespace.is_empty() {
        program.namespace.as_str()
    } else {
        namespace
    };
    if let Some(tasks) = context.tasks
        && let Some(signature) = tasks.signature(target_namespace, callee)
    {
        return signature.parameters.clone();
    }
    if target_namespace == program.namespace {
        program
            .functions
            .iter()
            .find(|function| function.name == callee)
            .map_or_else(Vec::new, |function| function.parameter_types.clone())
    } else {
        Vec::new()
    }
}

fn struct_field_type(program: &Program, ty: &CheckedType, field: &str) -> Option<CheckedType> {
    let CheckedType::Struct(name) = ty else {
        return None;
    };
    program
        .structs
        .get(name)
        .and_then(|fields| fields.iter().find(|(name, _)| name == field))
        .map(|(_, ty)| ty.clone())
}

fn field_path_type(program: &Program, ty: &CheckedType, fields: &[String]) -> Option<CheckedType> {
    let mut current = ty.clone();
    for field in fields {
        current = struct_field_type(program, &current, field)?;
    }
    Some(current)
}

fn struct_expr_type(
    program: &Program,
    function: &str,
    expression: &AnalyzedStructExpr,
    context: &EmitContext<'_>,
) -> Option<CheckedType> {
    match expression {
        AnalyzedStructExpr::Construct { ty, .. } => Some(CheckedType::Struct(ty.clone())),
        AnalyzedStructExpr::Local(slot) => function_local_type(program, function, *slot),
        AnalyzedStructExpr::Field { base, field } => {
            let base_type = struct_expr_type(program, function, base, context)?;
            struct_field_type(program, &base_type, field)
        }
        AnalyzedStructExpr::ArrayElement { base, .. } => {
            let base_type = array_expr_type(program, function, base, None, context)?;
            let CheckedType::Array(inner) = base_type else {
                return None;
            };
            Some(*inner)
        }
        AnalyzedStructExpr::Call {
            function: callee,
            namespace,
            ..
        } => callee_return_type(program, namespace, callee, context),
    }
}

fn array_expr_type(
    program: &Program,
    function: &str,
    expression: &AnalyzedArrayExpr,
    expected: Option<&CheckedType>,
    context: &EmitContext<'_>,
) -> Option<CheckedType> {
    match expression {
        AnalyzedArrayExpr::Local(slot) => function_local_type(program, function, *slot),
        AnalyzedArrayExpr::Field { base, field } => {
            let base_type = struct_expr_type(program, function, base, context)?;
            struct_field_type(program, &base_type, field)
        }
        AnalyzedArrayExpr::Index { base, .. } => {
            let base_type = array_expr_type(program, function, base, None, context)?;
            let CheckedType::Array(inner) = base_type else {
                return None;
            };
            Some(*inner)
        }
        AnalyzedArrayExpr::Call {
            function: callee,
            namespace,
            ..
        } => callee_return_type(program, namespace, callee, context),
        AnalyzedArrayExpr::Literal(_) => expected.cloned(),
        AnalyzedArrayExpr::Push { base, .. } | AnalyzedArrayExpr::Remove { base, .. } => {
            array_expr_type(program, function, base, expected, context)
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            array_expr_type(program, function, left, expected, context)
                .or_else(|| array_expr_type(program, function, right, expected, context))
        }
    }
}

fn int_expr_type(
    program: &Program,
    function: &str,
    expression: &AnalyzedIntExpr,
    context: &EmitContext<'_>,
) -> CheckedType {
    match expression {
        AnalyzedIntExpr::Local(slot) => {
            function_local_type(program, function, *slot).unwrap_or(CheckedType::Int)
        }
        AnalyzedIntExpr::StructField { base, field } => {
            struct_expr_type(program, function, base, context)
                .and_then(|base_type| struct_field_type(program, &base_type, field))
                .unwrap_or(CheckedType::Int)
        }
        AnalyzedIntExpr::ArrayIndex { base, .. } => {
            array_expr_type(program, function, base, None, context)
                .and_then(|base_type| match base_type {
                    CheckedType::Array(inner) => Some(*inner),
                    _ => None,
                })
                .unwrap_or(CheckedType::Int)
        }
        AnalyzedIntExpr::Call {
            namespace,
            function: callee,
            ..
        } => callee_return_type(program, namespace, callee, context).unwrap_or(CheckedType::Int),
        _ => CheckedType::Int,
    }
}

fn value_expr_type(
    program: &Program,
    function: &str,
    expression: &AnalyzedValueExpr,
    expected: Option<&CheckedType>,
    context: &EmitContext<'_>,
) -> CheckedType {
    match expression {
        AnalyzedValueExpr::Scalar(value) => int_expr_type(program, function, value, context),
        AnalyzedValueExpr::Struct(value) => struct_expr_type(program, function, value, context)
            .or_else(|| expected.cloned())
            .unwrap_or(CheckedType::Int),
        AnalyzedValueExpr::Array(value) => {
            array_expr_type(program, function, value, expected, context)
                .or_else(|| expected.cloned())
                .unwrap_or(CheckedType::Int)
        }
    }
}

/// Evaluates a scalar `Task<T>` expression into a fresh temporary score that
/// owns one task reference.
#[allow(clippy::too_many_arguments)]
fn emit_task_scalar_owned(
    lines: &mut Vec<String>,
    program: &Program,
    expression: &AnalyzedIntExpr,
    function: &str,
    objective: &str,
    next_temp: &mut u32,
    optimize: bool,
    context: &EmitContext<'_>,
) -> String {
    let tasks = context
        .tasks
        .expect("task ownership helpers require task runtime metadata");
    if let AnalyzedIntExpr::Call {
        function: callee,
        namespace,
        public_name,
        arguments,
        ..
    } = expression
    {
        let target_namespace = if namespace.is_empty() {
            program.namespace.as_str()
        } else {
            namespace
        };
        if tasks.return_shape(target_namespace, callee) != 0 {
            let source = emit_runtime_call(
                lines,
                program,
                function,
                objective,
                next_temp,
                callee,
                namespace,
                public_name.as_deref(),
                arguments,
                optimize,
                context,
            );
            if let CallResultSource::Scalar {
                holder: source,
                objective: source_objective,
            } = source
            {
                if source_objective == objective {
                    return source;
                }
                let destination = allocate_temp(next_temp, function);
                lines.push(format!(
                    "scoreboard players operation {destination} {objective} = {source} {source_objective}"
                ));
                lines.push(format!(
                    "scoreboard players set {source} {source_objective} 0"
                ));
                return destination;
            }
        }
    }
    let operand = emit_int_expression(
        lines, program, expression, function, objective, next_temp, optimize, context,
    );
    let holder = materialize(lines, operand, function, objective, next_temp);
    let destination = allocate_temp(next_temp, function);
    lines.push(format!(
        "scoreboard players operation {destination} {objective} = {holder} {objective}"
    ));
    emit_task_retain_score(lines, &destination, objective, tasks);
    destination
}

fn emit_task_local_cleanup(
    lines: &mut Vec<String>,
    program: &Program,
    function: &str,
    objective: &str,
    context: &EmitContext<'_>,
) {
    let Some(tasks) = context.tasks else {
        return;
    };
    let Some(found) = program
        .functions
        .iter()
        .chain(program.hooks.iter().map(|hook| &hook.function))
        .find(|candidate| candidate.name == function)
    else {
        return;
    };
    let storage = aggregate_storage_id(&program.namespace);
    for slot in 0..found.local_count {
        let Some(ty) = found
            .local_types
            .get(usize::try_from(slot).unwrap_or(usize::MAX))
        else {
            continue;
        };
        if matches!(ty, CheckedType::Task(_)) {
            let holder = local_holder(function, slot);
            emit_task_release_score(lines, &holder, objective, tasks);
            continue;
        }
        let shape = tasks.shape_of(ty);
        if shape == 0 {
            continue;
        }
        let path = aggregate_slot_path(function, slot);
        emit_task_shape_at(lines, &storage, &path, shape, task::TASK_RELEASE, tasks);
        lines.push(format!(
            "execute if data storage {storage} {path} run data remove storage {storage} {path}"
        ));
    }
}

fn append_async_cancel_guard(lines: &mut Vec<String>, tasks: &TaskRuntimeInfo) {
    let helper = tasks.helper_namespace.as_str();
    let read_status = [
        format!(
            "scoreboard players set {} {TASK_OBJECTIVE} 0",
            task::TASK_STATUS_HOLDER
        ),
        format!(
            "execute if data storage {TASK_STORAGE} current.status run execute store result score {} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.status",
            task::TASK_STATUS_HOLDER
        ),
    ];
    lines.extend(read_status.iter().cloned());
    lines.push(format!(
        "execute if score {} {TASK_OBJECTIVE} matches 1 if data storage {TASK_STORAGE} current.cancel run function {helper}:__bs/task/save_dispatch",
        task::TASK_STATUS_HOLDER
    ));
    lines.push(format!(
        "execute if score {} {TASK_OBJECTIVE} matches 1 if data storage {TASK_STORAGE} current.cancel run function {helper}:__bs/task/cancel_current",
        task::TASK_STATUS_HOLDER
    ));
    lines.extend(read_status.iter().cloned());
    lines.push(format!(
        "execute unless score {} {TASK_OBJECTIVE} matches 1 run return 0",
        task::TASK_STATUS_HOLDER
    ));
    lines.push(format!(
        "execute if score {} {TASK_OBJECTIVE} matches 1 if data storage {TASK_STORAGE} current.cancel_propagated run function {helper}:__bs/task/save_dispatch",
        task::TASK_STATUS_HOLDER
    ));
    lines.push(format!(
        "execute if score {} {TASK_OBJECTIVE} matches 1 if data storage {TASK_STORAGE} current.cancel_propagated run function {helper}:__bs/task/cancel_propagated",
        task::TASK_STATUS_HOLDER
    ));
    lines.extend(read_status.iter().cloned());
    lines.push(format!(
        "execute unless score {} {TASK_OBJECTIVE} matches 1 run return 0",
        task::TASK_STATUS_HOLDER
    ));
}

fn append_async_suspend(
    lines: &mut Vec<String>,
    context: &BlockContext<'_, '_>,
    ticks: u32,
    next: usize,
) {
    let Some(tasks) = context.context.tasks else {
        return;
    };
    append_async_cancel_guard(lines, tasks);
    lines.push(format!(
        "execute store result score {} {TASK_OBJECTIVE} run time query gametime",
        task::TASK_NOW_HOLDER
    ));
    lines.push(format!(
        "scoreboard players operation {} {TASK_OBJECTIVE} = {} {TASK_OBJECTIVE}",
        task::TASK_DUE_HOLDER,
        task::TASK_NOW_HOLDER
    ));
    lines.push(format!(
        "scoreboard players add {} {TASK_OBJECTIVE} {ticks}",
        task::TASK_DUE_HOLDER
    ));
    lines.push(format!(
        "execute store result storage {TASK_STORAGE} current.frames[0].due int 1 run scoreboard players get {} {TASK_OBJECTIVE}",
        task::TASK_DUE_HOLDER
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].wait_kind set value 1"
    ));
    lines.push(format!(
        "data remove storage {TASK_STORAGE} current.frames[0].wait_site"
    ));
    lines.push(format!(
        "data remove storage {TASK_STORAGE} current.frames[0].wait_handle"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].state set value {next}"
    ));
    lines.push(format!(
        "function {}:__bs/async/{}/save",
        context.namespace, context.function.name
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.action set value 2"
    ));
}

fn append_async_wait_until(
    lines: &mut Vec<String>,
    context: &BlockContext<'_, '_>,
    next: usize,
    site: u32,
) {
    let Some(tasks) = context.context.tasks else {
        return;
    };
    append_async_cancel_guard(lines, tasks);
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].wait_kind set value 2"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].wait_site set value {site}"
    ));
    lines.push(format!(
        "data remove storage {TASK_STORAGE} current.frames[0].wait_handle"
    ));
    lines.push(format!(
        "data remove storage {TASK_STORAGE} current.frames[0].due"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].state set value {next}"
    ));
    lines.push(format!(
        "function {}:__bs/async/{}/save",
        context.namespace, context.function.name
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.action set value 2"
    ));
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn append_async_await_call(
    lines: &mut Vec<String>,
    context: &BlockContext<'_, '_>,
    next_temp: &mut u32,
    callee: &str,
    namespace: &str,
    arguments: &[AnalyzedValueExpr],
    result: Option<&ir::AwaitResult>,
    next: usize,
) {
    let Some(tasks) = context.context.tasks else {
        return;
    };
    let target_namespace = if namespace.is_empty() {
        context.program.namespace.as_str()
    } else {
        namespace
    };
    let Some(callee_id) = tasks.function_id(target_namespace, callee) else {
        return;
    };
    append_async_cancel_guard(lines, tasks);
    let caller_storage = aggregate_storage_id(context.namespace);
    let parameter_types =
        callee_parameter_types(context.program, namespace, callee, &context.context);
    let mut evaluated: Vec<(bool, String, bool)> = Vec::new();
    for (argument_index, argument) in arguments.iter().enumerate() {
        let expected = parameter_types.get(argument_index);
        match argument {
            AnalyzedValueExpr::Scalar(expression) => {
                if expected.is_some_and(|ty| matches!(ty, CheckedType::Task(_))) {
                    let owned = emit_task_scalar_owned(
                        lines,
                        context.program,
                        expression,
                        &context.function.name,
                        context.vars_objective,
                        next_temp,
                        context.optimize,
                        &context.context,
                    );
                    evaluated.push((true, owned, true));
                } else {
                    let operand = emit_int_expression(
                        lines,
                        context.program,
                        expression,
                        &context.function.name,
                        context.vars_objective,
                        next_temp,
                        context.optimize,
                        &context.context,
                    );
                    let temp = allocate_temp(next_temp, &context.function.name);
                    copy_operand(
                        lines,
                        &temp,
                        context.vars_objective,
                        operand,
                        context.vars_objective,
                    );
                    evaluated.push((true, temp, false));
                }
            }
            AnalyzedValueExpr::Struct(_) | AnalyzedValueExpr::Array(_) => {
                let shape = expected.map_or(0, |ty| {
                    context.context.tasks.map_or(0, |tasks| tasks.shape_of(ty))
                });
                let temp = allocate_aggregate_temp(next_temp, &context.function.name);
                if shape != 0 && expected.is_some() {
                    emit_value_into_storage_typed(
                        lines,
                        context.program,
                        argument,
                        &context.function.name,
                        context.vars_objective,
                        next_temp,
                        &caller_storage,
                        &temp,
                        expected,
                        &context.context,
                    );
                    evaluated.push((false, temp, true));
                } else {
                    emit_value_into_storage(
                        lines,
                        context.program,
                        argument,
                        &context.function.name,
                        context.vars_objective,
                        next_temp,
                        &caller_storage,
                        &temp,
                        &context.context,
                    );
                    evaluated.push((false, temp, false));
                }
            }
        }
    }
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].state set value {next}"
    ));
    lines.push(format!(
        "data remove storage {TASK_STORAGE} current.frames[0].wait_kind"
    ));
    lines.push(format!(
        "function {}:__bs/async/{}/save",
        context.namespace, context.function.name
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} new_frame set value {{}}"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} new_frame.fn set value {callee_id}"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} new_frame.state set value 0"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} new_frame.scalars set value {{}}"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} new_frame.aggregates set value {{}}"
    ));
    for (index, (is_scalar, path, owned)) in evaluated.iter().enumerate() {
        if *is_scalar {
            lines.push(format!(
                "execute store result storage {TASK_STORAGE} new_frame.scalars.l{index} int 1 run scoreboard players get {path} {}",
                context.vars_objective
            ));
            if *owned {
                lines.push(format!(
                    "scoreboard players set {path} {} 0",
                    context.vars_objective
                ));
            }
        } else {
            lines.push(format!(
                "data modify storage {TASK_STORAGE} new_frame.aggregates.s{index} set from storage {caller_storage} {path}"
            ));
            if *owned {
                lines.push(format!(
                    "execute if data storage {caller_storage} {path} run data remove storage {caller_storage} {path}"
                ));
            }
        }
    }
    if let Some(result) = result {
        let kind = if result.ty.is_scalar() { 1 } else { 2 };
        lines.push(format!(
            "data modify storage {TASK_STORAGE} new_frame.dest_kind set value {kind}"
        ));
        lines.push(format!(
            "data modify storage {TASK_STORAGE} new_frame.dest_slot set value {}",
            result.slot
        ));
    }
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames insert 0 from storage {TASK_STORAGE} new_frame"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} new_frame set value {{}}"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.action set value 3"
    ));
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn append_async_await_task(
    lines: &mut Vec<String>,
    context: &BlockContext<'_, '_>,
    next_temp: &mut u32,
    task_expression: &AnalyzedIntExpr,
    result: Option<&ir::AwaitResult>,
    next: usize,
) {
    let Some(tasks) = context.context.tasks else {
        return;
    };
    append_async_cancel_guard(lines, tasks);
    let owned = emit_task_scalar_owned(
        lines,
        context.program,
        task_expression,
        &context.function.name,
        context.vars_objective,
        next_temp,
        context.optimize,
        &context.context,
    );
    lines.push(format!(
        "scoreboard players operation {} {TASK_OBJECTIVE} = {owned} {}",
        task::TASK_HANDLE_HOLDER,
        context.vars_objective
    ));
    lines.push(format!("function {}", tasks.helper_id("probe_handle")));
    lines.push(format!(
        "scoreboard players set {} {TASK_OBJECTIVE} 0",
        task::TASK_STATUS_HOLDER
    ));
    lines.push(format!(
        "execute if data storage {TASK_STORAGE} peek.status run execute store result score {} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} peek.status",
        task::TASK_STATUS_HOLDER
    ));
    let status = format!(
        "if score {} {TASK_OBJECTIVE} matches",
        task::TASK_STATUS_HOLDER
    );
    if let Some(result) = result {
        let storage = aggregate_storage_id(context.namespace);
        let status_two = format!("{status} 2");
        let dest_type = context
            .function
            .local_types
            .get(usize::try_from(result.slot).unwrap_or(usize::MAX))
            .cloned();
        if result.ty.is_scalar() {
            let destination = local_holder(&context.function.name, result.slot);
            if dest_type
                .as_ref()
                .is_some_and(|ty| matches!(ty, CheckedType::Task(_)))
            {
                emit_task_release_score_guarded(
                    lines,
                    &status_two,
                    &destination,
                    context.vars_objective,
                    tasks,
                );
                lines.push(format!(
                    "execute {status_two} run scoreboard players set {destination} {} 0",
                    context.vars_objective
                ));
                let source = format!("if data storage {TASK_STORAGE} peek.result_scalar");
                lines.push(format!(
                    "execute {status_two} {source} run execute store result score {destination} {} run data get storage {TASK_STORAGE} peek.result_scalar",
                    context.vars_objective
                ));
                emit_task_retain_score_guarded(
                    lines,
                    &format!("{status_two} {source}"),
                    &destination,
                    context.vars_objective,
                    tasks,
                );
            } else {
                lines.push(format!(
                    "execute {status_two} if data storage {TASK_STORAGE} peek.result_scalar run execute store result score {destination} {} run data get storage {TASK_STORAGE} peek.result_scalar",
                    context.vars_objective
                ));
            }
        } else {
            let destination = aggregate_slot_path(&context.function.name, result.slot);
            let shape = tasks.shape_of(&result.ty);
            if shape != 0 {
                emit_task_shape_at_guarded(
                    lines,
                    &status_two,
                    &storage,
                    &destination,
                    shape,
                    task::TASK_RELEASE,
                    tasks,
                );
                let source = format!("if data storage {TASK_STORAGE} peek.result_aggregate");
                lines.push(format!(
                    "execute {status_two} {source} run data modify storage {storage} {destination} set from storage {TASK_STORAGE} peek.result_aggregate"
                ));
                emit_task_shape_at_guarded(
                    lines,
                    &format!("{status_two} {source}"),
                    &storage,
                    &destination,
                    shape,
                    task::TASK_RETAIN,
                    tasks,
                );
            } else {
                lines.push(format!(
                    "execute {status_two} if data storage {TASK_STORAGE} peek.result_aggregate run data modify storage {storage} {destination} set from storage {TASK_STORAGE} peek.result_aggregate"
                ));
            }
        }
    }
    // Completed child: result copied above, release the temporary pin.
    emit_task_release_score_guarded(
        lines,
        &format!("{status} 2"),
        &owned,
        context.vars_objective,
        tasks,
    );
    lines.push(format!(
        "execute {status} 2 run data modify storage {TASK_STORAGE} current.frames[0].state set value {next}"
    ));
    lines.push(format!(
        "execute {status} 2 run function {}:__bs/async/{}/save",
        context.namespace, context.function.name
    ));
    lines.push(format!(
        "execute {status} 2 run data modify storage {TASK_STORAGE} current.action set value 5"
    ));
    lines.push(format!("execute {status} 2 run return 0"));
    // Missing task slot: cancel the current task.
    lines.push(format!(
        "execute {status} 0 run function {}:__bs/task/save_dispatch",
        tasks.helper_namespace
    ));
    emit_task_release_score_guarded(
        lines,
        &format!("{status} 0"),
        &owned,
        context.vars_objective,
        tasks,
    );
    lines.push(format!(
        "execute {status} 0 run function {}:__bs/task/cancel_current",
        tasks.helper_namespace
    ));
    lines.push(format!("execute {status} 0 run return 0"));
    // Cancelled child task: propagate cancellation.
    lines.push(format!(
        "execute {status} 3 run function {}:__bs/task/save_dispatch",
        tasks.helper_namespace
    ));
    emit_task_release_score_guarded(
        lines,
        &format!("{status} 3"),
        &owned,
        context.vars_objective,
        tasks,
    );
    lines.push(format!(
        "execute {status} 3 run function {}:__bs/task/cancel_propagated",
        tasks.helper_namespace
    ));
    lines.push(format!("execute {status} 3 run return 0"));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].state set value {next}"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.frames[0].wait_kind set value 3"
    ));
    lines.push(format!(
        "data remove storage {TASK_STORAGE} current.frames[0].wait_site"
    ));
    lines.push(format!(
        "data remove storage {TASK_STORAGE} current.frames[0].due"
    ));
    lines.push(format!(
        "execute store result storage {TASK_STORAGE} current.frames[0].wait_handle int 1 run scoreboard players get {owned} {}",
        context.vars_objective
    ));
    lines.push(format!(
        "scoreboard players set {owned} {} 0",
        context.vars_objective
    ));
    if let Some(result) = result {
        let kind = if result.ty.is_scalar() { 1 } else { 2 };
        lines.push(format!(
            "data modify storage {TASK_STORAGE} current.frames[0].await_dest_kind set value {kind}"
        ));
        lines.push(format!(
            "data modify storage {TASK_STORAGE} current.frames[0].await_dest_slot set value {}",
            result.slot
        ));
    }
    lines.push(format!(
        "function {}:__bs/async/{}/save",
        context.namespace, context.function.name
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current.action set value 2"
    ));
}

struct BlockContext<'a, 'b> {
    program: &'a Program,
    function: &'a Function,
    namespace: &'a str,
    vars_objective: &'a str,
    async_function: bool,
    optimize: bool,
    context: EmitContext<'b>,
}

fn append_branch(
    lines: &mut Vec<String>,
    condition: &AnalyzedCondition,
    targets: (usize, usize),
    context: &BlockContext<'_, '_>,
    next_temp: &mut u32,
) {
    let (then_block, else_block) = targets;
    let function = context.function;
    let objective = context.vars_objective;
    let then_id = block_target_id(
        context.namespace,
        function,
        then_block,
        context.async_function,
    );
    let else_id = block_target_id(
        context.namespace,
        function,
        else_block,
        context.async_function,
    );
    if context.optimize {
        append_branch_optimized(lines, condition, targets, context, next_temp);
        return;
    }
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
                false,
                &context.context,
            );
            let right = emit_int_expression(
                lines,
                context.program,
                right,
                &function.name,
                objective,
                next_temp,
                false,
                &context.context,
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
    context: &BlockContext<'_, '_>,
    next_temp: &mut u32,
) {
    if context.optimize {
        append_loop_branch_optimized(
            lines,
            condition,
            targets,
            remaining_slot,
            context,
            next_temp,
        );
        return;
    }
    let function = context.function;
    let objective = context.vars_objective;
    let (body_block, exit_block) = targets;
    let body_id = block_target_id(
        context.namespace,
        function,
        body_block,
        context.async_function,
    );
    let exit_id = block_target_id(
        context.namespace,
        function,
        exit_block,
        context.async_function,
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
                false,
                &context.context,
            );
            let right = emit_int_expression(
                lines,
                context.program,
                right,
                &function.name,
                objective,
                next_temp,
                false,
                &context.context,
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

fn block_path(namespace: &str, function: &str, index: usize, profile: &BackendProfile) -> String {
    function_file_path(
        namespace,
        profile,
        &format!("__bs/blocks/{function}/{index}"),
    )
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
    async_function: bool,
) -> String {
    if async_function {
        format!("{namespace}:__bs/async/{}/{target}", function.name)
    } else if target == 0 {
        function_id(namespace, function)
    } else {
        format!("{namespace}:__bs/blocks/{}/{target}", function.name)
    }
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

#[cfg(test)]
mod tests {
    use super::{
        EmitContext, EmitOptions, advancement_file_path, append_actionbar_parts,
        append_tellraw_parts, block_path, emit_many_with_options, function_file_path, pack_meta,
        predicate_file_path,
    };
    use ir::Program;
    use lang_frontend::AnalyzedTextPart;
    use mc_profile::ProfileId;
    use std::collections::BTreeSet;

    fn empty_program() -> Program {
        Program {
            namespace: "demo".to_owned(),
            functions: Vec::new(),
            hooks: Vec::new(),
            entity_score_keys: BTreeSet::new(),
            location_score_keys: BTreeSet::new(),
            global_score_keys: BTreeSet::new(),
            predicate_conditions: Vec::new(),
            structs: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn pack_manifest_uses_the_profile_format_era() {
        let baseline = pack_meta("demo", mc_profile::profile(ProfileId::V1_20_1));
        assert_eq!(
            baseline,
            "{\n  \"pack\": {\n    \"pack_format\": 15,\n    \"description\": \"backslash data pack: demo\"\n  }\n}\n"
        );
        let preview = pack_meta("demo", mc_profile::profile(ProfileId::V1_20_3));
        assert!(preview.contains("\"pack_format\": 26"));
        let preview_1202 = pack_meta("demo", mc_profile::profile(ProfileId::V1_20_2));
        assert!(preview_1202.contains("\"pack_format\": 18"));
        let preview_1205 = pack_meta("demo", mc_profile::profile(ProfileId::V1_20_5));
        assert!(preview_1205.contains("\"pack_format\": 41"));
        let preview_121 = pack_meta("demo", mc_profile::profile(ProfileId::V1_21));
        assert!(preview_121.contains("\"pack_format\": 48"));
        let versioned = pack_meta("demo", mc_profile::profile(ProfileId::V1_21_9));
        assert!(versioned.contains("\"min_format\": [88, 0]"));
        assert!(versioned.contains("\"max_format\": [88, 0]"));
        assert!(!versioned.contains("pack_format"));
    }

    #[test]
    fn profile_layout_controls_generated_resource_paths() {
        let baseline = mc_profile::profile(ProfileId::V1_20_1);
        assert_eq!(
            function_file_path("demo", baseline, "main"),
            "data/demo/functions/main.mcfunction"
        );
        assert_eq!(
            predicate_file_path("demo", 0, baseline),
            "data/demo/predicates/__bs/predicate_0.json"
        );
        assert_eq!(
            advancement_file_path("demo", baseline, "__bs/hooks/0"),
            "data/demo/advancements/__bs/hooks/0.json"
        );
        assert_eq!(
            block_path("demo", "helper", 2, baseline),
            "data/demo/functions/__bs/blocks/helper/2.mcfunction"
        );

        let singular = mc_profile::profile(ProfileId::V1_21);
        assert_eq!(
            function_file_path("demo", singular, "main"),
            "data/demo/function/main.mcfunction"
        );
        assert_eq!(
            predicate_file_path("demo", 0, singular),
            "data/demo/predicate/__bs/predicate_0.json"
        );
        assert_eq!(
            advancement_file_path("demo", singular, "__bs/hooks/0"),
            "data/demo/advancement/__bs/hooks/0.json"
        );
        assert_eq!(
            block_path("demo", "helper", 2, singular),
            "data/demo/function/__bs/blocks/helper/2.mcfunction"
        );
    }

    #[test]
    fn text_command_lists_follow_the_profile_text_encoding() {
        let program = empty_program();
        let parts = [
            AnalyzedTextPart::Text("hello".to_owned()),
            AnalyzedTextPart::EntityNbtText {
                path: "Health".to_owned(),
            },
        ];
        let mut next_temp = 0;
        let layouts = super::runtime::LayoutMap::new();
        let context = EmitContext {
            layouts: &layouts,
            namespace: "demo",
            max_recursion_depth: 64,
            max_concurrent_tasks: 64,
            runtime_enabled: false,
            tasks: None,
        };

        let mut json_lines = Vec::new();
        append_tellraw_parts(
            &mut json_lines,
            &program,
            "main",
            "now",
            &mut next_temp,
            "@s",
            &parts,
            false,
            mc_profile::profile(ProfileId::V1_20_1),
            &context,
        );
        assert_eq!(
            json_lines,
            vec![
                "tellraw @s [{\"text\":\"hello\"},{\"nbt\":\"Health\",\"entity\":\"@s\",\"interpret\":false}]"
                    .to_owned()
            ]
        );

        let mut snbt_lines = Vec::new();
        append_actionbar_parts(
            &mut snbt_lines,
            &program,
            "main",
            "now",
            &mut next_temp,
            "@a",
            &parts,
            false,
            mc_profile::profile(ProfileId::V1_21_5),
            &context,
        );
        assert_eq!(
            snbt_lines,
            vec![
                "title @a actionbar [{text:\"hello\"},{nbt:\"Health\",entity:\"@s\",interpret:false}]"
                    .to_owned()
            ]
        );
    }

    #[test]
    fn singular_profile_emits_singular_resource_paths_end_to_end() {
        let source = r#"namespace singularemit;
use std.exe;
const PATTERN = { CustomName: '"diamond"' };
hook block.interact("minecraft:chest", player, _) {
    if block_nbt_matches(PATTERN) > 0 {
        tellraw(self, "matched");
    };
}
fn main() {}
"#;
        let analysis = lang_frontend::analyze_source_with_profile(source, ProfileId::V1_21);
        assert!(
            analysis.diagnostics.is_empty(),
            "{:?}",
            analysis.diagnostics
        );
        let analyzed = analysis
            .analyzed
            .unwrap_or_else(|| unreachable!("analyzed program"));
        let program = ir::lower(&analyzed);
        let pack = emit_many_with_options(
            &[program],
            EmitOptions {
                optimize: false,
                profile: ProfileId::V1_21,
                limits: ir::Limits::default(),
            },
        );
        assert_eq!(pack.profile, ProfileId::V1_21);
        let paths: Vec<&str> = pack
            .files
            .iter()
            .map(|artifact| artifact.path.as_str())
            .collect();
        assert!(paths.contains(&"data/singularemit/function/main.mcfunction"));
        assert!(
            paths
                .iter()
                .any(|path| path.starts_with("data/singularemit/advancement/"))
        );
        assert!(
            paths
                .iter()
                .any(|path| path.starts_with("data/singularemit/predicate/"))
        );
        assert!(
            paths
                .iter()
                .any(|path| path.starts_with("data/minecraft/tags/function/"))
        );
        assert!(
            !paths.iter().any(|path| {
                path.contains("/functions/")
                    || path.contains("/advancements/")
                    || path.contains("/predicates/")
                    || path.contains("tags/functions/")
            }),
            "{paths:?}"
        );
    }

    #[test]
    #[should_panic(expected = "backend profile `1.21.5` is not selectable")]
    fn planned_snbt_profile_remains_unselectable_for_emission() {
        let _ = emit_many_with_options(
            &[],
            EmitOptions {
                optimize: false,
                profile: ProfileId::V1_21_5,
                limits: ir::Limits::default(),
            },
        );
    }
}

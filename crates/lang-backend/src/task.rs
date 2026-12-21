//! Fixed-slot task runtime helpers for explicit async functions.
//!
//! The runtime stores per-task records in NBT storage `bs:__tasks`, with one
//! literal slot path per concurrent task slot so commands can address task
//! state without function macros. Scalar locals of the currently executing
//! frame live in the function scoreboard slots and are copied into the task
//! record on suspension.

use crate::{Artifact, function_file_path, lines_to_text};
use ir::Program;
use lang_frontend::CheckedType;
use mc_profile::BackendProfile;
use std::collections::{BTreeMap, BTreeSet};

pub const TASK_STORAGE: &str = "bs:__tasks";
pub const TASK_OBJECTIVE: &str = "bs.__tasks";
pub const TASK_ACTIVE_HOLDER: &str = "#__bs_active";
pub const TASK_READY_HOLDER: &str = "#__bs_ready";
pub const TASK_NOW_HOLDER: &str = "#__bs_now";
pub const TASK_HANDLE_HOLDER: &str = "#__bs_handle";
pub const TASK_NEW_SLOT_HOLDER: &str = "#__bs_new_slot";
pub const TASK_DYN_SLOT_HOLDER: &str = "#__bs_dyn_slot";
pub const TASK_COND_HOLDER: &str = "#__bs_cond";
pub const TASK_FN_HOLDER: &str = "#__bs_fn";
pub const TASK_STATE_HOLDER: &str = "#__bs_state";
pub const TASK_SITE_HOLDER: &str = "#__bs_site";
pub const TASK_DEST_HOLDER: &str = "#__bs_dest";
pub const TASK_STATUS_HOLDER: &str = "#__bs_status";
pub const TASK_ACTION_HOLDER: &str = "#__bs_action";
pub const TASK_DUE_HOLDER: &str = "#__bs_due";
pub const TASK_KIND_HOLDER: &str = "#__bs_kind";
pub const TASK_REFS_HOLDER: &str = "#__bs_refs";
pub const TASK_CUR_ID_HOLDER: &str = "#__bs_cur_id";
pub const TASK_DIRECTION_HOLDER: &str = "#__bs_dir";

const TASK_LEN_HOLDER: &str = "#__bs_len";
pub const TASK_SHAPE_HOLDER: &str = "#__bs_shape";
pub const TASK_WORK_STORAGE: &str = "bs:__task_work";
pub const TASK_ITEM_PATH: &str = "item";
const TASK_CUR_PATH: &str = "cur";
const TASK_QUEUE_PATH: &str = "q";
const TASK_ENTRY_PATH: &str = "w";
const TASK_ITER_PATH: &str = "iter";
const TASK_SAVED_PATH: &str = "saved";
const TASK_DROP_PATH: &str = "drop";

/// Direction for task handle reference adjustment.
pub const TASK_RELEASE: u8 = 0;
/// Direction for task handle reference adjustment.
pub const TASK_RETAIN: u8 = 1;

/// Extra finished-handle slots kept above the active-task limit so completed
/// handles retain results without occupying active concurrency capacity.
const EXTRA_FINISHED_SLOTS: u32 = 32;

/// One async function known to the bundle-wide task dispatcher.
#[derive(Clone, Debug)]
pub struct AsyncFunctionInfo {
    pub namespace: String,
    pub name: String,
    pub id: u32,
    pub blocks: Vec<usize>,
    pub wait_sites: Vec<u32>,
    pub local_types: Vec<CheckedType>,
}

/// Numeric result kind stored in task records.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResultKindCode {
    Void = 0,
    Scalar = 1,
    Aggregate = 2,
}

impl ResultKindCode {
    pub const fn as_i32(self) -> i32 {
        self as i32
    }
}

/// One node of a task-handle walk shape.
#[derive(Clone, Debug)]
enum ShapeNode {
    /// An aggregate value that contains a single `Task` handle.
    Task,
    /// A struct with task-bearing fields in declaration order.
    Struct(Vec<(String, u32)>),
    /// An array whose elements have the referenced shape.
    Array(u32),
}

/// Shape table for walking task handles nested in aggregate values.
#[derive(Clone, Debug, Default)]
pub struct TaskShapes {
    nodes: BTreeMap<u32, ShapeNode>,
    ids: BTreeMap<String, u32>,
}

impl TaskShapes {
    fn raw_key(ty: &CheckedType) -> String {
        match ty {
            CheckedType::Task(_) => "task".to_owned(),
            CheckedType::Int => "i".to_owned(),
            CheckedType::Bool => "b".to_owned(),
            CheckedType::Enum(name) => format!("e:{name}"),
            CheckedType::Struct(name) => format!("s:{name}"),
            CheckedType::Array(inner) => format!("a({})", Self::raw_key(inner)),
        }
    }

    /// Returns the shape id for a type, or `0` when the type holds no task
    /// handles.
    pub fn shape_of(&self, ty: &CheckedType) -> u32 {
        self.ids.get(&Self::raw_key(ty)).copied().unwrap_or(0)
    }

    fn contains_task(
        ty: &CheckedType,
        structs: &BTreeMap<String, Vec<(String, CheckedType)>>,
        visiting: &mut BTreeSet<String>,
    ) -> bool {
        match ty {
            CheckedType::Task(_) => true,
            CheckedType::Int | CheckedType::Bool | CheckedType::Enum(_) => false,
            CheckedType::Array(inner) => Self::contains_task(inner, structs, visiting),
            CheckedType::Struct(name) => {
                if !visiting.insert(name.clone()) {
                    return false;
                }
                structs.get(name).is_some_and(|fields| {
                    fields
                        .iter()
                        .any(|(_, field)| Self::contains_task(field, structs, visiting))
                })
            }
        }
    }

    fn collect_keys(
        ty: &CheckedType,
        structs: &BTreeMap<String, Vec<(String, CheckedType)>>,
        keys: &mut BTreeMap<String, CheckedType>,
    ) {
        let mut visiting = BTreeSet::new();
        if !Self::contains_task(ty, structs, &mut visiting) {
            return;
        }
        let key = Self::raw_key(ty);
        if keys.contains_key(&key) {
            return;
        }
        keys.insert(key, ty.clone());
        match ty {
            CheckedType::Task(_) | CheckedType::Int | CheckedType::Bool | CheckedType::Enum(_) => {}
            CheckedType::Struct(name) => {
                if let Some(fields) = structs.get(name) {
                    for (_, field) in fields {
                        Self::collect_keys(field, structs, keys);
                    }
                }
            }
            CheckedType::Array(inner) => Self::collect_keys(inner, structs, keys),
        }
    }

    /// Builds the shape table from all task-bearing runtime types in the
    /// bundle.
    pub fn build(programs: &[Program]) -> Self {
        let mut structs: BTreeMap<String, Vec<(String, CheckedType)>> = BTreeMap::new();
        for program in programs {
            for (name, fields) in &program.structs {
                structs
                    .entry(name.clone())
                    .or_insert_with(|| fields.clone());
            }
        }
        let mut keys = BTreeMap::new();
        for program in programs {
            for function in program
                .functions
                .iter()
                .chain(program.hooks.iter().map(|hook| &hook.function))
            {
                for ty in function.parameter_types.iter().chain(&function.local_types) {
                    Self::collect_keys(ty, &structs, &mut keys);
                }
                if let Some(ty) = &function.return_type {
                    Self::collect_keys(ty, &structs, &mut keys);
                }
            }
        }
        for fields in structs.values() {
            for (_, ty) in fields {
                Self::collect_keys(ty, &structs, &mut keys);
            }
        }
        let mut ids = BTreeMap::new();
        let mut next_id = 1_u32;
        if keys.contains_key("task") {
            ids.insert("task".to_owned(), next_id);
            next_id += 1;
        }
        for key in keys.keys() {
            if key == "task" {
                continue;
            }
            ids.insert(key.clone(), next_id);
            next_id += 1;
        }
        let mut shapes = Self {
            nodes: BTreeMap::new(),
            ids,
        };
        for (key, ty) in &keys {
            let Some(id) = shapes.ids.get(key).copied() else {
                continue;
            };
            let node = match ty {
                CheckedType::Task(_) => ShapeNode::Task,
                CheckedType::Struct(name) => {
                    let fields = structs.get(name).map_or_else(Vec::new, |fields| {
                        fields
                            .iter()
                            .filter_map(|(field, field_ty)| {
                                let child = shapes.ids.get(&Self::raw_key(field_ty)).copied()?;
                                Some((field.clone(), child))
                            })
                            .collect()
                    });
                    ShapeNode::Struct(fields)
                }
                CheckedType::Array(inner) => {
                    ShapeNode::Array(shapes.ids.get(&Self::raw_key(inner)).copied().unwrap_or(0))
                }
                CheckedType::Int | CheckedType::Bool | CheckedType::Enum(_) => continue,
            };
            shapes.nodes.insert(id, node);
        }
        shapes
    }
}

/// Bundle-wide function signature metadata used for task ownership decisions.
#[derive(Clone, Debug)]
pub struct FunctionSignature {
    pub parameters: Vec<CheckedType>,
    pub return_type: Option<CheckedType>,
}

/// Bundle-wide async/task metadata shared by all namespace emitters.
#[derive(Clone, Debug)]
pub struct TaskRuntimeInfo {
    pub helper_namespace: String,
    pub pool_size: u32,
    pub functions: Vec<AsyncFunctionInfo>,
    pub main_namespaces: Vec<String>,
    pub shapes: TaskShapes,
    pub signatures: BTreeMap<(String, String), FunctionSignature>,
}

impl TaskRuntimeInfo {
    pub fn new(
        helper_namespace: String,
        max_concurrent_tasks: u32,
        functions: Vec<AsyncFunctionInfo>,
        main_namespaces: Vec<String>,
        shapes: TaskShapes,
        signatures: BTreeMap<(String, String), FunctionSignature>,
    ) -> Self {
        let pool_size = max_concurrent_tasks.saturating_add(EXTRA_FINISHED_SLOTS);
        let pool_size = pool_size.max(64);
        Self {
            helper_namespace,
            pool_size,
            functions,
            main_namespaces,
            shapes,
            signatures,
        }
    }

    /// Looks up the declared signature of a function for task handling.
    pub fn signature(&self, namespace: &str, name: &str) -> Option<&FunctionSignature> {
        self.signatures
            .get(&(namespace.to_owned(), name.to_owned()))
    }

    /// Returns the shape id for a type, or `0` when it holds no task handles.
    pub fn shape_of(&self, ty: &CheckedType) -> u32 {
        self.shapes.shape_of(ty)
    }

    /// Returns the shared shape-walker entry point.
    pub fn apply_shape_helper_id(&self) -> String {
        self.helper_id("apply_shape")
    }

    /// Returns the shape id for a function return type, or `0` when the
    /// return value holds no task handles.
    pub fn return_shape(&self, namespace: &str, name: &str) -> u32 {
        self.signature(namespace, name)
            .and_then(|signature| signature.return_type.as_ref())
            .map_or(0, |ty| self.shape_of(ty))
    }

    pub fn helper_id(&self, path: &str) -> String {
        format!("{}:__bs/task/{path}", self.helper_namespace)
    }

    pub fn function_id(&self, namespace: &str, name: &str) -> Option<u32> {
        self.functions
            .iter()
            .find(|function| function.namespace == namespace && function.name == name)
            .map(|function| function.id)
    }

    pub fn slot_path(slot: u32) -> String {
        format!("t{slot}")
    }

    pub fn marker_tag(slot: u32) -> String {
        format!("bs.tm.{slot}")
    }

    pub fn executor_tag(slot: u32) -> String {
        format!("bs.te.{slot}")
    }

    pub fn main_marker_tag(namespace: &str) -> String {
        format!("bs.mm.{namespace}")
    }

    pub fn main_executor_tag(namespace: &str) -> String {
        format!("bs.me.{namespace}")
    }
}

fn guard_prefix(conditions: &str) -> String {
    if conditions.is_empty() {
        "execute".to_owned()
    } else {
        format!("execute {conditions}")
    }
}

/// Emits context-restoring calls that run `target` as the captured executor
/// at the captured position and dimension when present, falling back to the
/// scheduled default context when no marker exists.
///
/// Unconstrained `@e` selectors search loaded entities across dimensions on
/// vanilla 1.20.1, and `at` copies the marker's position and dimension, so one
/// command restores an executor and marker captured in any dimension.
pub fn push_context_run(
    lines: &mut Vec<String>,
    conditions: &str,
    marker: &str,
    executor: &str,
    target: &str,
) {
    let prefix = guard_prefix(conditions);
    lines.push(format!(
        "{prefix} if entity @e[tag={executor}] if entity @e[type=minecraft:marker,tag={marker}] run execute as @e[tag={executor},limit=1] at @e[type=minecraft:marker,tag={marker},limit=1] run function {target}"
    ));
    lines.push(format!(
        "{prefix} unless entity @e[tag={executor}] if entity @e[type=minecraft:marker,tag={marker}] run execute at @e[type=minecraft:marker,tag={marker},limit=1] run function {target}"
    ));
    lines.push(format!(
        "{prefix} unless entity @e[type=minecraft:marker,tag={marker}] run function {target}"
    ));
}

/// Emits `tag remove` for an executor tag; unconstrained selectors find the
/// tagged entity in any loaded dimension.
pub fn push_executor_tag_remove(lines: &mut Vec<String>, conditions: &str, tag: &str) {
    let prefix = guard_prefix(conditions);
    lines.push(format!(
        "{prefix} if entity @e[tag={tag}] run tag @e[tag={tag},limit=1] remove {tag}"
    ));
}

/// Emits marker cleanup for a marker tag; unconstrained selectors find the
/// marker in any loaded dimension.
pub fn push_marker_kill(lines: &mut Vec<String>, conditions: &str, tag: &str) {
    let prefix = guard_prefix(conditions);
    lines.push(format!(
        "{prefix} if entity @e[type=minecraft:marker,tag={tag}] run kill @e[type=minecraft:marker,tag={tag}]"
    ));
}

/// Initializes task objectives, clears task state, and removes task markers.
pub fn init_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = vec![
        format!("scoreboard objectives add {TASK_OBJECTIVE} dummy"),
        format!("scoreboard players set {TASK_ACTIVE_HOLDER} {TASK_OBJECTIVE} 0"),
        format!("data modify storage {TASK_STORAGE} current set value {{}}"),
        format!("data modify storage {TASK_STORAGE} peek set value {{}}"),
        format!("data modify storage {TASK_STORAGE} new_frame set value {{}}"),
        format!("data modify storage {TASK_STORAGE} saved set value []"),
        format!("data modify storage {TASK_STORAGE} mains set value {{}}"),
        format!("scoreboard players set {TASK_DIRECTION_HOLDER} {TASK_OBJECTIVE} 0"),
        format!("scoreboard players set {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} 0"),
        format!("scoreboard players set {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} 0"),
        format!("scoreboard players set {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} 0"),
        format!("data remove storage {TASK_WORK_STORAGE} {TASK_ITEM_PATH}"),
        format!("data remove storage {TASK_WORK_STORAGE} {TASK_CUR_PATH}"),
        format!("data modify storage {TASK_WORK_STORAGE} {TASK_QUEUE_PATH} set value []"),
        format!("data remove storage {TASK_WORK_STORAGE} {TASK_ITER_PATH}"),
        format!("data modify storage {TASK_WORK_STORAGE} {TASK_SAVED_PATH} set value []"),
        format!("data remove storage {TASK_WORK_STORAGE} {TASK_DROP_PATH}"),
    ];
    push_marker_kill(&mut lines, "", "bs.task");
    for slot in 1..=info.pool_size {
        let tag = TaskRuntimeInfo::executor_tag(slot);
        push_executor_tag_remove(&mut lines, "", &tag);
        let discard = format!("t{slot}");
        lines.push(format!("data remove storage {TASK_STORAGE} {discard}"));
        lines.push(format!(
            "scoreboard players set {} {TASK_OBJECTIVE} 0",
            ref_holder(slot)
        ));
    }
    for namespace in &info.main_namespaces {
        let tag = TaskRuntimeInfo::main_executor_tag(namespace);
        push_executor_tag_remove(&mut lines, "", &tag);
    }
    lines
}

/// Generates the tick scheduler and shared task runtime helper functions in
/// the helper namespace.
pub fn runtime_files(info: &TaskRuntimeInfo, profile: &BackendProfile) -> Vec<Artifact> {
    let mut files = Vec::new();
    let helper = info.helper_namespace.as_str();
    let mut push = |name: &str, lines: Vec<String>| {
        files.push(Artifact {
            path: function_file_path(helper, profile, &format!("__bs/task/{name}")),
            contents: lines_to_text(&lines),
        });
    };
    push("alloc", alloc_lines(info));
    push("save_slot", save_slot_lines(info));
    push("remove_slot", remove_slot_lines(info));
    push("cleanup_context", cleanup_context_lines(info));
    push("capture_context", capture_context_lines(info));
    push("probe_handle", probe_handle_lines(info));
    push("request_cancel", request_cancel_lines(info));
    push("retain_handle", retain_handle_lines(info));
    push("release_handle", release_handle_lines(info));
    push("drop_slot", drop_slot_lines(info));
    push("release_drop_result", release_drop_result_lines(info));
    push("apply_shape", apply_shape_lines(info));
    push("walk", walk_lines(info));
    for (id, node) in &info.shapes.nodes {
        push(&format!("shape/{id}"), shape_lines(info, *id, node));
        if let ShapeNode::Array(child) = node {
            push(
                &format!("shape/{id}_step"),
                shape_array_step_lines(info, *id, *child),
            );
        }
    }
    push("prepare_segment", prepare_segment_lines());
    push("cancel_current", cancel_current_lines(info));
    push("cancel_propagated", cancel_propagated_lines(info));
    push("release_frames", release_frames_lines(info));
    push("save_dispatch", save_dispatch_lines(info));
    for function in &info.functions {
        push(
            &format!("release_frame/{}", function.id),
            release_frame_lines(info, function),
        );
    }
    push("finalize_task", finalize_task_lines(info));
    push("run_task_current", run_task_current_lines(info));
    push("load_dispatch", load_dispatch_lines(info));
    push(
        "wait_condition_dispatch",
        wait_condition_dispatch_lines(info),
    );
    push("drive", drive_lines(info));
    push("drive_frame_complete", drive_frame_complete_lines(info));
    push("drive_pop_frame", drive_pop_frame_lines(info));
    push("drive_root_complete", drive_root_complete_lines());
    push("drive_run_child", drive_run_child_lines(info));
    push("check_ready_raw", check_ready_raw_lines(info));
    push("check_wait", check_wait_lines(info));
    push("check_wait_ticks", check_wait_ticks_lines());
    push("check_wait_until", check_wait_until_lines(info));
    push("check_wait_task", check_wait_task_lines(info));
    push("check_wait_task_done", check_wait_task_done_lines(info));
    push("scheduler", scheduler_lines(info));
    files
}

fn alloc_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = vec![format!(
        "scoreboard players set {TASK_NEW_SLOT_HOLDER} {TASK_OBJECTIVE} 0"
    )];
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        lines.push(format!(
            "execute if score {TASK_NEW_SLOT_HOLDER} {TASK_OBJECTIVE} matches 0 unless data storage {TASK_STORAGE} {path} run scoreboard players set {TASK_NEW_SLOT_HOLDER} {TASK_OBJECTIVE} {slot}"
        ));
    }
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        lines.push(format!(
            "execute if score {TASK_NEW_SLOT_HOLDER} {TASK_OBJECTIVE} matches {slot} run data modify storage {TASK_STORAGE} {path} set value {{id:{slot},status:1,active:1b}}"
        ));
        lines.push(format!(
            "execute if score {TASK_NEW_SLOT_HOLDER} {TASK_OBJECTIVE} matches {slot} run scoreboard players set {} {TASK_OBJECTIVE} 1",
            ref_holder(slot)
        ));
    }
    lines
}

fn save_slot_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = Vec::new();
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        lines.push(format!(
            "execute if score {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} matches {slot} run data modify storage {TASK_STORAGE} {path} set from storage {TASK_STORAGE} current"
        ));
    }
    lines
}

fn remove_slot_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = Vec::new();
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        let refs = ref_holder(slot);
        lines.push(format!(
            "execute if score {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} matches {slot} run data remove storage {TASK_STORAGE} {path}"
        ));
        lines.push(format!(
            "execute if score {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} matches {slot} run scoreboard players set {refs} {TASK_OBJECTIVE} 0"
        ));
    }
    lines
}

fn cleanup_context_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = Vec::new();
    for slot in 1..=info.pool_size {
        let marker = TaskRuntimeInfo::marker_tag(slot);
        let executor = TaskRuntimeInfo::executor_tag(slot);
        let conditions = format!("if score {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} matches {slot}");
        push_marker_kill(&mut lines, &conditions, &marker);
        push_executor_tag_remove(&mut lines, &conditions, &executor);
    }
    lines
}

fn capture_context_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = Vec::new();
    for slot in 1..=info.pool_size {
        let marker = TaskRuntimeInfo::marker_tag(slot);
        let executor = TaskRuntimeInfo::executor_tag(slot);
        let conditions = format!("if score {TASK_NEW_SLOT_HOLDER} {TASK_OBJECTIVE} matches {slot}");
        lines.push(format!(
            "{} run summon minecraft:marker ~ ~ ~ {{Tags:[\"bs.task\",\"{marker}\"]}}",
            guard_prefix(&conditions)
        ));
        lines.push(format!(
            "{} if entity @s run tag @s add {executor}",
            guard_prefix(&conditions)
        ));
    }
    lines
}

fn probe_handle_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = vec![format!(
        "data modify storage {TASK_STORAGE} peek set value {{}}"
    )];
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        lines.push(format!(
            "execute if score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} matches {slot} run data modify storage {TASK_STORAGE} peek set from storage {TASK_STORAGE} {path}"
        ));
    }
    lines
}

fn request_cancel_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = Vec::new();
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        lines.push(format!(
            "execute if score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} matches {slot} if score {TASK_CUR_ID_HOLDER} {TASK_OBJECTIVE} matches {slot} run data modify storage {TASK_STORAGE} current.cancel set value 1b"
        ));
        lines.push(format!(
            "execute if score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} matches {slot} if data storage {TASK_STORAGE} {path}.active run data modify storage {TASK_STORAGE} {path}.cancel set value 1b"
        ));
    }
    lines
}

fn ref_holder(slot: u32) -> String {
    format!("#__bs_ref.{slot}")
}

fn retain_handle_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = Vec::new();
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        lines.push(format!(
            "execute if score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} matches {slot} if data storage {TASK_STORAGE} {path}.status run scoreboard players add {} {TASK_OBJECTIVE} 1",
            ref_holder(slot)
        ));
    }
    lines
}

fn release_handle_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    let mut lines = vec![format!(
        "scoreboard players set {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} 0"
    )];
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        let refs = ref_holder(slot);
        lines.push(format!(
            "execute if score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} matches {slot} if score {refs} {TASK_OBJECTIVE} matches 1.. run scoreboard players remove {refs} {TASK_OBJECTIVE} 1"
        ));
        lines.push(format!(
            "execute if score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} matches {slot} if score {refs} {TASK_OBJECTIVE} matches ..0 if data storage {TASK_STORAGE} {path}.status unless data storage {TASK_STORAGE} {path}.active run scoreboard players set {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} {slot}"
        ));
    }
    lines.push(format!(
        "execute if score {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} matches 1.. run function {helper}:__bs/task/drop_slot"
    ));
    lines
}

fn drop_slot_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    let work = TASK_WORK_STORAGE;
    let mut lines = vec![format!(
        "data modify storage {work} {TASK_DROP_PATH} set value {{}}"
    )];
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        lines.push(format!(
            "execute if score {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} matches {slot} run data modify storage {work} {TASK_DROP_PATH} set from storage {TASK_STORAGE} {path}"
        ));
    }
    lines.push(format!("function {helper}:__bs/task/release_drop_result"));
    lines.push(format!("function {helper}:__bs/task/cleanup_context"));
    lines.push(format!("function {helper}:__bs/task/remove_slot"));
    lines
}

fn release_drop_result_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let work = TASK_WORK_STORAGE;
    let helper = info.helper_namespace.as_str();
    let record = TASK_DROP_PATH;
    let mut lines = vec![
        format!("scoreboard players set {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {work} {record}.result_shape run execute store result score {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} run data get storage {work} {record}.result_shape"
        ),
        format!("execute if score {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} matches 0 run return 0"),
    ];
    save_work_lines(&mut lines, "");
    lines.push(format!("data remove storage {work} {TASK_ITEM_PATH}"));
    lines.push(format!(
        "scoreboard players set {TASK_DIRECTION_HOLDER} {TASK_OBJECTIVE} 0"
    ));
    lines.push(format!(
        "execute if data storage {work} {record}.result_scalar run data modify storage {work} {TASK_ITEM_PATH} set from storage {work} {record}.result_scalar"
    ));
    lines.push(format!(
        "execute if data storage {work} {record}.result_aggregate run data modify storage {work} {TASK_ITEM_PATH} set from storage {work} {record}.result_aggregate"
    ));
    lines.push(format!("function {helper}:__bs/task/apply_shape"));
    restore_work_lines(&mut lines, "");
    lines
}

/// Emits the shared shape-walker entry point. The caller stores the shape id
/// in `#__bs_shape`, the handle direction in `#__bs_dir`, and the value in
/// the work storage `item` path.
fn apply_shape_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let work = TASK_WORK_STORAGE;
    let helper = info.helper_namespace.as_str();
    vec![
        format!("data modify storage {work} {TASK_QUEUE_PATH} set value []"),
        format!("data modify storage {work} {TASK_CUR_PATH} set value {{k:0}}"),
        format!(
            "execute store result storage {work} {TASK_CUR_PATH}.k int 1 run scoreboard players get {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE}"
        ),
        format!(
            "data modify storage {work} {TASK_CUR_PATH}.v set from storage {work} {TASK_ITEM_PATH}"
        ),
        format!("function {helper}:__bs/task/walk"),
    ]
}

fn walk_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let work = TASK_WORK_STORAGE;
    let helper = info.helper_namespace.as_str();
    let mut lines = vec![
        format!("scoreboard players set {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {work} {TASK_CUR_PATH}.k run execute store result score {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} run data get storage {work} {TASK_CUR_PATH}.k"
        ),
    ];
    let mut ids: Vec<u32> = info.shapes.nodes.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        lines.push(format!(
            "execute if score {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} matches {id} run function {helper}:__bs/task/shape/{id}"
        ));
    }
    lines.push(format!(
        "execute if data storage {work} {TASK_CUR_PATH} run data remove storage {work} {TASK_CUR_PATH}"
    ));
    lines.push(format!(
        "execute if data storage {work} {TASK_QUEUE_PATH}[0] run data modify storage {work} {TASK_CUR_PATH} set from storage {work} {TASK_QUEUE_PATH}[0]"
    ));
    lines.push(format!(
        "execute if data storage {work} {TASK_QUEUE_PATH}[0] run data remove storage {work} {TASK_QUEUE_PATH}[0]"
    ));
    lines.push(format!(
        "execute if data storage {work} {TASK_CUR_PATH} run function {helper}:__bs/task/walk"
    ));
    lines
}

fn shape_lines(info: &TaskRuntimeInfo, id: u32, node: &ShapeNode) -> Vec<String> {
    let work = TASK_WORK_STORAGE;
    let helper = info.helper_namespace.as_str();
    match node {
        ShapeNode::Task => vec![
            format!(
                "execute store result score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} run data get storage {work} {TASK_CUR_PATH}.v"
            ),
            format!(
                "execute if score {TASK_DIRECTION_HOLDER} {TASK_OBJECTIVE} matches 0 run function {helper}:__bs/task/release_handle"
            ),
            format!(
                "execute if score {TASK_DIRECTION_HOLDER} {TASK_OBJECTIVE} matches 1 run function {helper}:__bs/task/retain_handle"
            ),
        ],
        ShapeNode::Struct(fields) => {
            let mut lines = Vec::new();
            for (field, child) in fields {
                let source = format!("{TASK_CUR_PATH}.v.{field}");
                lines.push(format!(
                    "execute if data storage {work} {source} run data modify storage {work} {TASK_ENTRY_PATH} set value {{k:{child}}}"
                ));
                lines.push(format!(
                    "execute if data storage {work} {source} run data modify storage {work} {TASK_ENTRY_PATH}.v set from storage {work} {source}"
                ));
                lines.push(format!(
                    "execute if data storage {work} {source} run data modify storage {work} {TASK_QUEUE_PATH} append from storage {work} {TASK_ENTRY_PATH}"
                ));
            }
            lines
        }
        ShapeNode::Array(_child) => vec![
            format!(
                "execute if data storage {work} {TASK_CUR_PATH}.v run data modify storage {work} {TASK_ITER_PATH} set from storage {work} {TASK_CUR_PATH}.v"
            ),
            format!("scoreboard players set {TASK_LEN_HOLDER} {TASK_OBJECTIVE} 0"),
            format!(
                "execute if data storage {work} {TASK_CUR_PATH}.v run execute store result score {TASK_LEN_HOLDER} {TASK_OBJECTIVE} run data get storage {work} {TASK_ITER_PATH}"
            ),
            format!(
                "execute if score {TASK_LEN_HOLDER} {TASK_OBJECTIVE} matches 1.. run function {helper}:__bs/task/shape/{id}_step"
            ),
        ],
    }
}

fn shape_array_step_lines(info: &TaskRuntimeInfo, id: u32, child: u32) -> Vec<String> {
    let work = TASK_WORK_STORAGE;
    let helper = info.helper_namespace.as_str();
    vec![
        format!(
            "execute if data storage {work} {TASK_ITER_PATH}[0] run data modify storage {work} {TASK_ENTRY_PATH} set value {{k:{child}}}"
        ),
        format!(
            "execute if data storage {work} {TASK_ITER_PATH}[0] run data modify storage {work} {TASK_ENTRY_PATH}.v set from storage {work} {TASK_ITER_PATH}[0]"
        ),
        format!(
            "execute if data storage {work} {TASK_ITER_PATH}[0] run data modify storage {work} {TASK_QUEUE_PATH} append from storage {work} {TASK_ENTRY_PATH}"
        ),
        format!(
            "execute if data storage {work} {TASK_ITER_PATH}[0] run data remove storage {work} {TASK_ITER_PATH}[0]"
        ),
        format!("scoreboard players remove {TASK_LEN_HOLDER} {TASK_OBJECTIVE} 1"),
        format!(
            "execute if score {TASK_LEN_HOLDER} {TASK_OBJECTIVE} matches 1.. run function {helper}:__bs/task/shape/{id}_step"
        ),
    ]
}

fn guarded(conditions: &str, command: &str) -> String {
    if conditions.is_empty() {
        command.to_owned()
    } else {
        format!("execute {conditions} run {command}")
    }
}

fn join_conditions(first: &str, second: &str) -> String {
    if first.is_empty() {
        second.to_owned()
    } else if second.is_empty() {
        first.to_owned()
    } else {
        format!("{first} {second}")
    }
}

fn save_work_lines(lines: &mut Vec<String>, conditions: &str) {
    let work = TASK_WORK_STORAGE;
    let saved = format!("{TASK_SAVED_PATH}[0]");
    lines.push(guarded(
        conditions,
        &format!("data modify storage {work} {TASK_SAVED_PATH} insert 0 value {{}}"),
    ));
    lines.push(guarded(
        &join_conditions(
            conditions,
            &format!("if data storage {work} {TASK_CUR_PATH}"),
        ),
        &format!("data modify storage {work} {saved}.cur set from storage {work} {TASK_CUR_PATH}"),
    ));
    lines.push(guarded(
        &join_conditions(
            conditions,
            &format!("if data storage {work} {TASK_QUEUE_PATH}"),
        ),
        &format!("data modify storage {work} {saved}.q set from storage {work} {TASK_QUEUE_PATH}"),
    ));
    lines.push(guarded(
        conditions,
        &format!(
            "execute store result storage {work} {saved}.dir int 1 run scoreboard players get {TASK_DIRECTION_HOLDER} {TASK_OBJECTIVE}"
        ),
    ));
    lines.push(guarded(
        conditions,
        &format!(
            "execute store result storage {work} {saved}.dyn int 1 run scoreboard players get {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE}"
        ),
    ));
}

fn restore_work_lines(lines: &mut Vec<String>, conditions: &str) {
    let work = TASK_WORK_STORAGE;
    let saved = format!("{TASK_SAVED_PATH}[0]");
    lines.push(guarded(
        conditions,
        &format!("data remove storage {work} {TASK_CUR_PATH}"),
    ));
    lines.push(guarded(
        &join_conditions(conditions, &format!("if data storage {work} {saved}.cur")),
        &format!("data modify storage {work} {TASK_CUR_PATH} set from storage {work} {saved}.cur"),
    ));
    lines.push(guarded(
        conditions,
        &format!("data modify storage {work} {TASK_QUEUE_PATH} set value []"),
    ));
    lines.push(guarded(
        &join_conditions(conditions, &format!("if data storage {work} {saved}.q")),
        &format!("data modify storage {work} {TASK_QUEUE_PATH} set from storage {work} {saved}.q"),
    ));
    lines.push(guarded(
        conditions,
        &format!("scoreboard players set {TASK_DIRECTION_HOLDER} {TASK_OBJECTIVE} 0"),
    ));
    lines.push(guarded(
        &join_conditions(
            conditions,
            &format!("if data storage {work} {saved}.dir"),
        ),
        &format!(
            "execute store result score {TASK_DIRECTION_HOLDER} {TASK_OBJECTIVE} run data get storage {work} {saved}.dir"
        ),
    ));
    lines.push(guarded(
        conditions,
        &format!("scoreboard players set {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} 0"),
    ));
    lines.push(guarded(
        &join_conditions(
            conditions,
            &format!("if data storage {work} {saved}.dyn"),
        ),
        &format!(
            "execute store result score {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} run data get storage {work} {saved}.dyn"
        ),
    ));
    lines.push(guarded(
        conditions,
        &format!("data remove storage {work} {saved}"),
    ));
}

fn release_shape_lines(
    info: &TaskRuntimeInfo,
    lines: &mut Vec<String>,
    conditions: &str,
    storage: &str,
    path: &str,
    shape_id: u32,
) {
    let work = TASK_WORK_STORAGE;
    let helper = info.helper_namespace.as_str();
    lines.push(guarded(
        conditions,
        &format!("data remove storage {work} {TASK_ITEM_PATH}"),
    ));
    lines.push(guarded(
        conditions,
        &format!("scoreboard players set {TASK_DIRECTION_HOLDER} {TASK_OBJECTIVE} 0"),
    ));
    lines.push(guarded(
        conditions,
        &format!("scoreboard players set {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} {shape_id}"),
    ));
    let data_cond = join_conditions(conditions, &format!("if data storage {storage} {path}"));
    lines.push(guarded(
        &data_cond,
        &format!("data modify storage {work} {TASK_ITEM_PATH} set from storage {storage} {path}"),
    ));
    let apply_cond = join_conditions(
        &data_cond,
        &format!("if data storage {work} {TASK_ITEM_PATH}"),
    );
    lines.push(guarded(
        &apply_cond,
        &format!("function {helper}:__bs/task/apply_shape"),
    ));
}

fn release_result_lines(
    info: &TaskRuntimeInfo,
    lines: &mut Vec<String>,
    conditions: &str,
    record: &str,
) {
    let work = TASK_WORK_STORAGE;
    let helper = info.helper_namespace.as_str();
    let shape_path = format!("{record}.result_shape");
    let scalar_path = format!("{record}.result_scalar");
    let aggregate_path = format!("{record}.result_aggregate");
    let with_shape = join_conditions(
        conditions,
        &format!("if data storage {TASK_STORAGE} {shape_path}"),
    );
    save_work_lines(lines, &with_shape);
    lines.push(guarded(
        &with_shape,
        &format!("data remove storage {work} {TASK_ITEM_PATH}"),
    ));
    lines.push(guarded(
        &with_shape,
        &format!("scoreboard players set {TASK_DIRECTION_HOLDER} {TASK_OBJECTIVE} 0"),
    ));
    lines.push(guarded(
        &with_shape,
        &format!("scoreboard players set {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} 0"),
    ));
    lines.push(guarded(
        &with_shape,
        &format!(
            "execute store result score {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} {shape_path}"
        ),
    ));
    let scalar_cond = join_conditions(
        &with_shape,
        &format!("if data storage {TASK_STORAGE} {scalar_path}"),
    );
    lines.push(guarded(
        &scalar_cond,
        &format!(
            "data modify storage {work} {TASK_ITEM_PATH} set from storage {TASK_STORAGE} {scalar_path}"
        ),
    ));
    let aggregate_cond = join_conditions(
        &with_shape,
        &format!("if data storage {TASK_STORAGE} {aggregate_path}"),
    );
    lines.push(guarded(
        &aggregate_cond,
        &format!(
            "data modify storage {work} {TASK_ITEM_PATH} set from storage {TASK_STORAGE} {aggregate_path}"
        ),
    ));
    let apply_cond = join_conditions(
        &with_shape,
        &format!("if data storage {work} {TASK_ITEM_PATH}"),
    );
    lines.push(guarded(
        &apply_cond,
        &format!("function {helper}:__bs/task/apply_shape"),
    ));
    restore_work_lines(lines, &with_shape);
}

fn release_frames_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    let mut lines = vec![
        format!("scoreboard players set {TASK_FN_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].fn run execute store result score {TASK_FN_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].fn"
        ),
    ];
    for function in &info.functions {
        lines.push(format!(
            "execute if score {TASK_FN_HOLDER} {TASK_OBJECTIVE} matches {} run function {helper}:__bs/task/release_frame/{}",
            function.id, function.id
        ));
    }
    lines.push(format!(
        "data remove storage {TASK_STORAGE} current.frames[0]"
    ));
    lines.push(format!(
        "execute if data storage {TASK_STORAGE} current.frames[0] run function {helper}:__bs/task/release_frames"
    ));
    lines
}

fn save_dispatch_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = vec![
        format!("scoreboard players set {TASK_FN_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].fn run execute store result score {TASK_FN_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].fn"
        ),
    ];
    for function in &info.functions {
        lines.push(format!(
            "execute if score {TASK_FN_HOLDER} {TASK_OBJECTIVE} matches {} run function {}:__bs/async/{}/save",
            function.id, function.namespace, function.name
        ));
    }
    lines
}

fn release_frame_lines(info: &TaskRuntimeInfo, function: &AsyncFunctionInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    let frame = "current.frames[0]";
    let mut lines = vec![
        format!("scoreboard players set {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} {frame}.wait_handle run execute store result score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} {frame}.wait_handle"
        ),
        format!("function {helper}:__bs/task/release_handle"),
        format!("scoreboard players set {TASK_DEST_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} {frame}.await_dest_slot run execute store result score {TASK_DEST_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} {frame}.await_dest_slot"
        ),
    ];
    for (slot, ty) in function.local_types.iter().enumerate() {
        let slot = u32::try_from(slot).unwrap_or(u32::MAX);
        if matches!(ty, CheckedType::Task(_)) {
            let dest_cond = format!("if score {TASK_DEST_HOLDER} {TASK_OBJECTIVE} matches {slot}");
            let scalar = format!("{frame}.await_scalar");
            lines.push(guarded(
                &dest_cond,
                &format!("scoreboard players set {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} 0"),
            ));
            lines.push(guarded(
                &join_conditions(
                    &dest_cond,
                    &format!("if data storage {TASK_STORAGE} {scalar}"),
                ),
                &format!(
                    "execute store result score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} {scalar}"
                ),
            ));
            lines.push(guarded(
                &dest_cond,
                &format!("function {helper}:__bs/task/release_handle"),
            ));
            let local = format!("{frame}.scalars.l{slot}");
            lines.push(format!(
                "scoreboard players set {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} 0"
            ));
            lines.push(format!(
                "execute if data storage {TASK_STORAGE} {local} run execute store result score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} {local}"
            ));
            lines.push(format!("function {helper}:__bs/task/release_handle"));
        } else {
            let shape = info.shape_of(ty);
            if shape == 0 {
                continue;
            }
            let dest_cond = format!("if score {TASK_DEST_HOLDER} {TASK_OBJECTIVE} matches {slot}");
            let await_path = format!("{frame}.await_aggregate");
            release_shape_lines(
                info,
                &mut lines,
                &dest_cond,
                TASK_STORAGE,
                &await_path,
                shape,
            );
            let local = format!("{frame}.aggregates.s{slot}");
            release_shape_lines(info, &mut lines, "", TASK_STORAGE, &local, shape);
        }
    }
    lines
}

fn prepare_segment_lines() -> Vec<String> {
    vec![
        "scoreboard players set #__bs_depth bs.__runtime 1".to_owned(),
        "scoreboard players set #__bs_failed bs.__runtime 0".to_owned(),
        "data modify storage bs:__frames frames set value {}".to_owned(),
    ]
}

fn mark_cancelled_lines() -> Vec<String> {
    vec![
        format!("data remove storage {TASK_STORAGE} current.active"),
        format!("data modify storage {TASK_STORAGE} current.status set value 3"),
        format!("data modify storage {TASK_STORAGE} current.frames set value []"),
        format!("data remove storage {TASK_STORAGE} current.result_scalar"),
        format!("data remove storage {TASK_STORAGE} current.result_aggregate"),
        format!("data remove storage {TASK_STORAGE} current.ready"),
        format!("data remove storage {TASK_STORAGE} current.cancel"),
        format!("data remove storage {TASK_STORAGE} current.cancel_propagated"),
        format!("data remove storage {TASK_STORAGE} current.result_shape"),
        format!("data modify storage {TASK_STORAGE} current.action set value 4"),
    ]
}

fn cancel_current_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    let mut lines = vec![
        format!("function {helper}:__bs/fail/task_cancelled"),
        format!("function {helper}:__bs/task/release_frames"),
    ];
    lines.extend(mark_cancelled_lines());
    lines
}

fn cancel_propagated_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    let mut lines = vec![format!("function {helper}:__bs/task/release_frames")];
    lines.extend(mark_cancelled_lines());
    lines
}

fn finalize_task_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    let mut lines = vec![
        format!("data remove storage {TASK_STORAGE} current.ready"),
        format!("scoreboard players set {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.status run execute store result score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.status"
        ),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 1 run execute store result score {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.id"
        ),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 1 run function {helper}:__bs/task/save_slot"
        ),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 2..3 run scoreboard players remove {TASK_ACTIVE_HOLDER} {TASK_OBJECTIVE} 1"
        ),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 2..3 run execute store result score {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.id"
        ),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 2..3 run function {helper}:__bs/task/cleanup_context"
        ),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 2..3 run scoreboard players set {TASK_REFS_HOLDER} {TASK_OBJECTIVE} 0"
        ),
    ];
    for slot in 1..=info.pool_size {
        lines.push(format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 2..3 if score {TASK_DYN_SLOT_HOLDER} {TASK_OBJECTIVE} matches {slot} run scoreboard players operation {TASK_REFS_HOLDER} {TASK_OBJECTIVE} = {} {TASK_OBJECTIVE}",
            ref_holder(slot)
        ));
    }
    lines.push(format!(
        "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 2..3 if score {TASK_REFS_HOLDER} {TASK_OBJECTIVE} matches 1.. run function {helper}:__bs/task/save_slot"
    ));
    let release_condition = format!(
        "if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 2..3 if score {TASK_REFS_HOLDER} {TASK_OBJECTIVE} matches ..0 if data storage {TASK_STORAGE} current.result_shape"
    );
    release_result_lines(info, &mut lines, &release_condition, "current");
    lines.push(format!(
        "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 2..3 if score {TASK_REFS_HOLDER} {TASK_OBJECTIVE} matches ..0 run function {helper}:__bs/task/remove_slot"
    ));
    lines.push(format!(
        "data modify storage {TASK_STORAGE} current set value {{}}"
    ));
    lines
}

fn run_task_current_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    let read_status = [
        format!("scoreboard players set {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.status run execute store result score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.status"
        ),
    ];
    let mut lines = vec![
        format!("function {helper}:__bs/task/prepare_segment"),
        read_status[0].clone(),
        read_status[1].clone(),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 1 if data storage {TASK_STORAGE} current.cancel run function {helper}:__bs/task/cancel_current"
        ),
    ];
    lines.extend(read_status.iter().cloned());
    lines.push(format!(
        "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 1 if data storage {TASK_STORAGE} current.cancel_propagated run function {helper}:__bs/task/cancel_propagated"
    ));
    lines.extend(read_status.iter().cloned());
    lines.push(format!(
        "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 1 if score #__bs_failed bs.__runtime matches 1 run function {helper}:__bs/task/cancel_propagated"
    ));
    lines.extend(read_status.iter().cloned());
    lines.push(format!(
        "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 1 unless data storage {TASK_STORAGE} current.cancel unless data storage {TASK_STORAGE} current.cancel_propagated if score #__bs_failed bs.__runtime matches 0 run function {helper}:__bs/task/drive"
    ));
    lines.push(format!("function {helper}:__bs/task/finalize_task"));
    lines
}

fn load_dispatch_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = vec![
        format!("scoreboard players set {TASK_FN_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].fn run execute store result score {TASK_FN_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].fn"
        ),
        format!("scoreboard players set {TASK_STATE_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].state run execute store result score {TASK_STATE_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].state"
        ),
    ];
    for function in &info.functions {
        lines.push(format!(
            "execute if score {TASK_FN_HOLDER} {TASK_OBJECTIVE} matches {} run function {}:__bs/async/{}/load",
            function.id, function.namespace, function.name
        ));
    }
    for function in &info.functions {
        for block in &function.blocks {
            lines.push(format!(
                "execute if score {TASK_FN_HOLDER} {TASK_OBJECTIVE} matches {} if score {TASK_STATE_HOLDER} {TASK_OBJECTIVE} matches {block} run function {}:__bs/async/{}/{block}",
                function.id, function.namespace, function.name
            ));
        }
    }
    lines
}

fn wait_condition_dispatch_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let mut lines = vec![
        format!("scoreboard players set {TASK_FN_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].fn run execute store result score {TASK_FN_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].fn"
        ),
        format!("scoreboard players set {TASK_SITE_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].wait_site run execute store result score {TASK_SITE_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].wait_site"
        ),
    ];
    for function in &info.functions {
        for site in &function.wait_sites {
            lines.push(format!(
                "execute if score {TASK_FN_HOLDER} {TASK_OBJECTIVE} matches {} if score {TASK_SITE_HOLDER} {TASK_OBJECTIVE} matches {site} run function {}:__bs/async/{}/wait/{site}",
                function.id, function.namespace, function.name
            ));
        }
    }
    lines
}

fn drive_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    vec![
        format!("function {helper}:__bs/task/load_dispatch"),
        format!("scoreboard players set {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.status run execute store result score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.status"
        ),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 1 if score #__bs_failed bs.__runtime matches 1 run function {helper}:__bs/task/save_dispatch"
        ),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 1 if score #__bs_failed bs.__runtime matches 1 run function {helper}:__bs/task/cancel_propagated"
        ),
        format!("scoreboard players set {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.status run execute store result score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.status"
        ),
        format!(
            "execute unless score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 1 run return 0"
        ),
        format!("scoreboard players set {TASK_ACTION_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.action run execute store result score {TASK_ACTION_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.action"
        ),
        format!(
            "execute if score {TASK_ACTION_HOLDER} {TASK_OBJECTIVE} matches 1 run function {helper}:__bs/task/drive_frame_complete"
        ),
        format!(
            "execute if score {TASK_ACTION_HOLDER} {TASK_OBJECTIVE} matches 3 run function {helper}:__bs/task/drive_run_child"
        ),
        format!(
            "execute if score {TASK_ACTION_HOLDER} {TASK_OBJECTIVE} matches 5 run data modify storage {TASK_STORAGE} current.action set value 0"
        ),
        format!(
            "execute if score {TASK_ACTION_HOLDER} {TASK_OBJECTIVE} matches 5 run function {helper}:__bs/task/drive"
        ),
    ]
}

fn drive_frame_complete_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    // Test for a child caller before popping: popping removes frame 0, after
    // which the surviving root frame is addressed as frames[1] no longer.
    vec![
        format!(
            "execute unless data storage {TASK_STORAGE} current.frames[1] run function {helper}:__bs/task/drive_root_complete"
        ),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[1] run function {helper}:__bs/task/drive_pop_frame"
        ),
    ]
}

fn drive_pop_frame_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    vec![
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].result_scalar run data modify storage {TASK_STORAGE} current.frames[1].await_scalar set from storage {TASK_STORAGE} current.frames[0].result_scalar"
        ),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].result_aggregate run data modify storage {TASK_STORAGE} current.frames[1].await_aggregate set from storage {TASK_STORAGE} current.frames[0].result_aggregate"
        ),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].dest_kind run data modify storage {TASK_STORAGE} current.frames[1].await_dest_kind set from storage {TASK_STORAGE} current.frames[0].dest_kind"
        ),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].dest_slot run data modify storage {TASK_STORAGE} current.frames[1].await_dest_slot set from storage {TASK_STORAGE} current.frames[0].dest_slot"
        ),
        format!("data remove storage {TASK_STORAGE} current.frames[0]"),
        format!("data modify storage {TASK_STORAGE} current.action set value 0"),
        format!("function {helper}:__bs/task/drive"),
    ]
}

fn drive_root_complete_lines() -> Vec<String> {
    vec![
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].result_scalar run data modify storage {TASK_STORAGE} current.result_scalar set from storage {TASK_STORAGE} current.frames[0].result_scalar"
        ),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].result_aggregate run data modify storage {TASK_STORAGE} current.result_aggregate set from storage {TASK_STORAGE} current.frames[0].result_aggregate"
        ),
        format!("data modify storage {TASK_STORAGE} current.frames set value []"),
        format!("data remove storage {TASK_STORAGE} current.active"),
        format!("data modify storage {TASK_STORAGE} current.status set value 2"),
        format!("data remove storage {TASK_STORAGE} current.wait_kind"),
        format!("data modify storage {TASK_STORAGE} current.action set value 4"),
    ]
}

fn drive_run_child_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    vec![
        format!("data modify storage {TASK_STORAGE} current.action set value 0"),
        format!("function {helper}:__bs/task/drive"),
    ]
}

fn check_ready_raw_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    vec![
        format!("function {helper}:__bs/task/prepare_segment"),
        format!("scoreboard players set {TASK_READY_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.cancel run scoreboard players set {TASK_READY_HOLDER} {TASK_OBJECTIVE} 1"
        ),
        format!(
            "execute if data storage {TASK_STORAGE} current.cancel_propagated run scoreboard players set {TASK_READY_HOLDER} {TASK_OBJECTIVE} 1"
        ),
        format!(
            "execute if score {TASK_READY_HOLDER} {TASK_OBJECTIVE} matches 0 if data storage {TASK_STORAGE} current.frames[0] run function {helper}:__bs/task/check_wait"
        ),
        format!(
            "execute if data storage {TASK_STORAGE} current.status if score #__bs_failed bs.__runtime matches 1 run data modify storage {TASK_STORAGE} current.cancel_propagated set value 1b"
        ),
        format!(
            "execute if data storage {TASK_STORAGE} current.status if score #__bs_failed bs.__runtime matches 1 run scoreboard players set {TASK_READY_HOLDER} {TASK_OBJECTIVE} 1"
        ),
        format!("data remove storage {TASK_STORAGE} current.ready"),
        format!(
            "execute if score {TASK_READY_HOLDER} {TASK_OBJECTIVE} matches 1 run data modify storage {TASK_STORAGE} current.ready set value 1b"
        ),
    ]
}

fn check_wait_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    vec![
        format!("scoreboard players set {TASK_KIND_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].wait_kind run execute store result score {TASK_KIND_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].wait_kind"
        ),
        format!(
            "execute if score {TASK_KIND_HOLDER} {TASK_OBJECTIVE} matches 1 run function {helper}:__bs/task/check_wait_ticks"
        ),
        format!(
            "execute if score {TASK_KIND_HOLDER} {TASK_OBJECTIVE} matches 2 run function {helper}:__bs/task/check_wait_until"
        ),
        format!(
            "execute if score {TASK_KIND_HOLDER} {TASK_OBJECTIVE} matches 3 run function {helper}:__bs/task/check_wait_task"
        ),
    ]
}

fn check_wait_ticks_lines() -> Vec<String> {
    vec![
        format!(
            "execute store result score {TASK_DUE_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].due"
        ),
        format!(
            "execute if score {TASK_DUE_HOLDER} {TASK_OBJECTIVE} <= {TASK_NOW_HOLDER} {TASK_OBJECTIVE} run scoreboard players set {TASK_READY_HOLDER} {TASK_OBJECTIVE} 1"
        ),
    ]
}

fn check_wait_until_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    let mut lines = vec![
        format!("scoreboard players set {TASK_FN_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].fn run execute store result score {TASK_FN_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].fn"
        ),
    ];
    for function in &info.functions {
        lines.push(format!(
            "execute if score {TASK_FN_HOLDER} {TASK_OBJECTIVE} matches {} run function {}:__bs/async/{}/load",
            function.id, function.namespace, function.name
        ));
    }
    lines.push(format!(
        "scoreboard players set {TASK_COND_HOLDER} {TASK_OBJECTIVE} 0"
    ));
    lines.push(format!(
        "function {helper}:__bs/task/wait_condition_dispatch"
    ));
    lines.push(format!(
        "execute if score {TASK_COND_HOLDER} {TASK_OBJECTIVE} matches 1 run scoreboard players set {TASK_READY_HOLDER} {TASK_OBJECTIVE} 1"
    ));
    lines
}

fn check_wait_task_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    vec![
        format!("scoreboard players set {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].wait_handle run execute store result score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].wait_handle"
        ),
        format!("function {helper}:__bs/task/probe_handle"),
        format!("scoreboard players set {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} peek.status run execute store result score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} peek.status"
        ),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 2 run function {helper}:__bs/task/check_wait_task_done"
        ),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 3 run data modify storage {TASK_STORAGE} current.cancel_propagated set value 1b"
        ),
        format!(
            "execute if score {TASK_STATUS_HOLDER} {TASK_OBJECTIVE} matches 3 run scoreboard players set {TASK_READY_HOLDER} {TASK_OBJECTIVE} 1"
        ),
    ]
}

fn check_wait_task_done_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let work = TASK_WORK_STORAGE;
    let helper = info.helper_namespace.as_str();
    let mut lines = vec![
        format!(
            "execute if data storage {TASK_STORAGE} peek.result_scalar run data modify storage {TASK_STORAGE} current.frames[0].await_scalar set from storage {TASK_STORAGE} peek.result_scalar"
        ),
        format!(
            "execute if data storage {TASK_STORAGE} peek.result_aggregate run data modify storage {TASK_STORAGE} current.frames[0].await_aggregate set from storage {TASK_STORAGE} peek.result_aggregate"
        ),
        format!("scoreboard players set {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} peek.result_shape run execute store result score {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} peek.result_shape"
        ),
        format!(
            "execute if score {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} matches 1.. run scoreboard players set {TASK_DIRECTION_HOLDER} {TASK_OBJECTIVE} {TASK_RETAIN}"
        ),
        format!(
            "execute if score {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} matches 1.. run data remove storage {work} {TASK_ITEM_PATH}"
        ),
        format!(
            "execute if score {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} matches 1.. if data storage {TASK_STORAGE} current.frames[0].await_scalar run data modify storage {work} {TASK_ITEM_PATH} set from storage {TASK_STORAGE} current.frames[0].await_scalar"
        ),
        format!(
            "execute if score {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} matches 1.. if data storage {TASK_STORAGE} current.frames[0].await_aggregate run data modify storage {work} {TASK_ITEM_PATH} set from storage {TASK_STORAGE} current.frames[0].await_aggregate"
        ),
        format!(
            "execute if score {TASK_SHAPE_HOLDER} {TASK_OBJECTIVE} matches 1.. if data storage {work} {TASK_ITEM_PATH} run function {helper}:__bs/task/apply_shape"
        ),
        format!("scoreboard players set {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} 0"),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].wait_handle run execute store result score {TASK_HANDLE_HOLDER} {TASK_OBJECTIVE} run data get storage {TASK_STORAGE} current.frames[0].wait_handle"
        ),
        format!(
            "execute if data storage {TASK_STORAGE} current.frames[0].wait_handle run function {helper}:__bs/task/release_handle"
        ),
        format!("data remove storage {TASK_STORAGE} current.frames[0].wait_kind"),
        format!("data remove storage {TASK_STORAGE} current.frames[0].wait_handle"),
        format!("scoreboard players set {TASK_READY_HOLDER} {TASK_OBJECTIVE} 1"),
    ];
    // The direction holder is restored by the next shape operation.
    let _ = &mut lines;
    lines
}

fn scheduler_lines(info: &TaskRuntimeInfo) -> Vec<String> {
    let helper = info.helper_namespace.as_str();
    let mut lines = vec![format!(
        "execute store result score {TASK_NOW_HOLDER} {TASK_OBJECTIVE} run time query gametime"
    )];
    // Mark the task set active at the start of the tick so wait conditions
    // cannot add newly spawned tasks to this tick's readiness snapshot.
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        lines.push(format!(
            "execute if data storage {TASK_STORAGE} {path} if data storage {TASK_STORAGE} {path}.active run data modify storage {TASK_STORAGE} {path}.snap set value 1b"
        ));
    }
    // Snapshot task readiness before any main or task resumes this tick.
    let check_ready = format!("{helper}:__bs/task/check_ready_raw");
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        let marker = TaskRuntimeInfo::marker_tag(slot);
        let executor = TaskRuntimeInfo::executor_tag(slot);
        let active = format!(
            "if data storage {TASK_STORAGE} {path} if data storage {TASK_STORAGE} {path}.active if data storage {TASK_STORAGE} {path}.snap"
        );
        lines.push(format!(
            "execute {active} run data modify storage {TASK_STORAGE} current set from storage {TASK_STORAGE} {path}"
        ));
        push_context_run(&mut lines, &active, &marker, &executor, &check_ready);
        lines.push(format!(
            "execute {active} run data remove storage {TASK_STORAGE} current.snap"
        ));
        lines.push(format!(
            "execute {active} run data modify storage {TASK_STORAGE} {path} set from storage {TASK_STORAGE} current"
        ));
    }
    // Async main records run before spawned tasks in program order.
    for namespace in &info.main_namespaces {
        let main_path = format!("mains.{namespace}");
        let marker = TaskRuntimeInfo::main_marker_tag(namespace);
        let executor = TaskRuntimeInfo::main_executor_tag(namespace);
        let has_main = format!("if data storage {TASK_STORAGE} {main_path}");
        let resume = format!("{namespace}:__bs/task/main_resume");
        lines.push(format!(
            "execute {has_main} run data modify storage {TASK_STORAGE} current set from storage {TASK_STORAGE} {main_path}"
        ));
        push_context_run(&mut lines, &has_main, &marker, &executor, &check_ready);
        let ready = format!("{has_main} if score {TASK_READY_HOLDER} {TASK_OBJECTIVE} matches 1");
        push_context_run(&mut lines, &ready, &marker, &executor, &resume);
    }
    // Resume ready spawned tasks in ascending slot order.
    for slot in 1..=info.pool_size {
        let path = TaskRuntimeInfo::slot_path(slot);
        let marker = TaskRuntimeInfo::marker_tag(slot);
        let executor = TaskRuntimeInfo::executor_tag(slot);
        let ready = format!(
            "if data storage {TASK_STORAGE} {path} if data storage {TASK_STORAGE} {path}.active if data storage {TASK_STORAGE} {path}.ready"
        );
        let resume = format!("{helper}:__bs/task/run_task_current");
        lines.push(format!(
            "execute {ready} run data modify storage {TASK_STORAGE} current set from storage {TASK_STORAGE} {path}"
        ));
        push_context_run(&mut lines, &ready, &marker, &executor, &resume);
    }
    lines
}

/// Formats a result kind from a declared return type.
pub const fn result_kind(return_type: Option<&CheckedType>) -> ResultKindCode {
    match return_type {
        None => ResultKindCode::Void,
        Some(ty) if ty.is_scalar() => ResultKindCode::Scalar,
        Some(_) => ResultKindCode::Aggregate,
    }
}

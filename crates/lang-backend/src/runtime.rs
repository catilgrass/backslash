//! Runtime call frames, failure feedback, and recursion-limit lowering.
//!
//! Recursive runtime functions use per-function frame stacks in NBT storage.
//! A call to a function that can be re-entered pushes the callee's scoreboard
//! and aggregate state before overwriting parameters and restores it after the
//! call returns. Every runtime function call also updates a shared call-depth
//! counter in the `bs.__runtime` objective.

use crate::{
    aggregate_function_key, aggregate_result_path, aggregate_slot_path, local_holder, result_holder,
};
use ir::{Function, Operation, Program, Terminator};
use lang_frontend::{
    AnalyzedArrayExpr, AnalyzedCondition, AnalyzedIntExpr, AnalyzedStructExpr, AnalyzedTextPart,
    AnalyzedValueExpr, CheckedType,
};
use std::collections::{BTreeMap, BTreeSet};

pub const RUNTIME_OBJECTIVE: &str = "bs.__runtime";
pub const FRAMES_STORAGE: &str = "bs:__frames";
pub const DEPTH_HOLDER: &str = "#__bs_depth";
pub const FAILED_HOLDER: &str = "#__bs_failed";
pub const RETURN_HOLDER: &str = "#__bs_ret";

pub const FAILURE_RECURSION_LIMIT: &str = "recursion-limit";
pub const FAILURE_ARRAY_INDEX: &str = "array-index";
pub const FAILURE_ENUM_CAST: &str = "enum-cast";
pub const FAILURE_TASK_LIMIT: &str = "task-limit";
pub const FAILURE_TASK_CANCELLED: &str = "task-cancelled";

/// Whether a function returns no value, a scoreboard scalar, or an aggregate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResultKind {
    /// Void function.
    Void,
    /// Scalar (integer-compatible) return value.
    Scalar,
    /// Struct or array return value in aggregate storage.
    Aggregate,
}

impl ResultKind {
    const fn from_return_type(ty: Option<&CheckedType>) -> Self {
        match ty {
            None => Self::Void,
            Some(ty) if ty.is_scalar() => Self::Scalar,
            Some(_) => Self::Aggregate,
        }
    }
}

/// Static emission metadata for one generated runtime function.
#[derive(Clone, Debug)]
pub struct FunctionLayout {
    /// Total scalar/aggregate local slots.
    pub local_count: u32,
    /// Total scalar/aggregate temporary slots allocated during emission.
    pub temp_count: u32,
    /// Local slots that hold aggregate values.
    pub aggregate_slots: Vec<u32>,
    /// Whether the function may use aggregate storage paths at all.
    pub has_aggregates: bool,
    /// Shape of the function return value.
    pub result_kind: ResultKind,
    /// Whether the function is part of a runtime call-graph cycle.
    pub cyclic: bool,
}

/// Function layout table keyed by namespace and canonical function name.
pub type LayoutMap = BTreeMap<(String, String), FunctionLayout>;

/// Per-namespace emission context shared by all lowering functions.
#[derive(Clone, Copy, Debug)]
pub struct EmitContext<'a> {
    /// Function layouts for the whole bundle, including other namespaces.
    pub layouts: &'a LayoutMap,
    /// Current program namespace.
    pub namespace: &'a str,
    /// Effective maximum active call-frame depth.
    pub max_recursion_depth: u32,
    /// Effective maximum number of active spawned tasks.
    pub max_concurrent_tasks: u32,
    /// Whether this program contains calls or failure-capable operations.
    pub runtime_enabled: bool,
    /// Bundle-wide async function index when the bundle uses async tasks.
    pub tasks: Option<&'a crate::task::TaskRuntimeInfo>,
}

impl<'a> EmitContext<'a> {
    /// Looks up the layout of a function in the same bundle.
    #[must_use]
    pub fn layout(&self, namespace: &str, function: &str) -> Option<&'a FunctionLayout> {
        self.layouts
            .get(&(namespace.to_owned(), function.to_owned()))
    }

    /// Returns the function id of one generated failure reporter.
    #[must_use]
    pub fn failure_helper(&self, helper: &str) -> String {
        format!("{}:__bs/fail/{helper}", self.namespace)
    }

    /// Effective depth limit as a positive scoreboard value.
    #[must_use]
    pub fn depth_limit(&self) -> i32 {
        i32::try_from(self.max_recursion_depth.max(1)).unwrap_or(i32::MAX)
    }
}

/// Result location returned by a lowered runtime call.
#[derive(Clone, Debug)]
pub enum CallResultSource {
    /// Scalar result holder and its scoreboard objective.
    Scalar {
        /// Scoreboard holder.
        holder: String,
        /// Objective holding the scoreboard value.
        objective: String,
    },
    /// Aggregate result storage and path.
    Aggregate {
        /// Storage id holding the result.
        storage: String,
        /// NBT path inside the storage.
        path: String,
    },
    /// Void call result.
    Void,
}

/// Failure categories and their frozen single-line messages.
#[must_use]
pub fn failure_message(category: &str, max_recursion_depth: u32) -> String {
    match category {
        FAILURE_RECURSION_LIMIT => format!(
            "[bsc] runtime failure: {FAILURE_RECURSION_LIMIT} (max_recursion_depth={max_recursion_depth})"
        ),
        other => format!("[bsc] runtime failure: {other}"),
    }
}

/// Returns the function file name for one failure reporter category.
#[must_use]
pub fn failure_helper_name(category: &str) -> &'static str {
    match category {
        FAILURE_RECURSION_LIMIT => "recursion_limit",
        FAILURE_ARRAY_INDEX => "array_index",
        FAILURE_ENUM_CAST => "enum_cast",
        FAILURE_TASK_LIMIT => "task_limit",
        FAILURE_TASK_CANCELLED => "task_cancelled",
        _ => "internal",
    }
}

/// Builds the command lines of one failure reporter function.
#[must_use]
pub fn failure_helper_lines(category: &str, max_recursion_depth: u32) -> Vec<String> {
    let message = failure_message(category, max_recursion_depth);
    vec![
        format!("execute if score {FAILED_HOLDER} {RUNTIME_OBJECTIVE} matches 0 run say {message}"),
        format!(
            "execute if score {FAILED_HOLDER} {RUNTIME_OBJECTIVE} matches 0 run data modify storage {FRAMES_STORAGE} frames set value {{}}"
        ),
        format!(
            "execute if score {FAILED_HOLDER} {RUNTIME_OBJECTIVE} matches 0 run scoreboard players set {FAILED_HOLDER} {RUNTIME_OBJECTIVE} 1"
        ),
    ]
}

/// Emits a guard that stops the current function after a reported failure.
pub fn append_failure_guard(lines: &mut Vec<String>) {
    lines.push(format!(
        "execute if score {FAILED_HOLDER} {RUNTIME_OBJECTIVE} matches 1 run return 0"
    ));
}

/// Emits a conditional call to one failure reporter.
pub fn append_failure_report(lines: &mut Vec<String>, helper: &str, condition: &str) {
    lines.push(format!("execute if {condition} run function {helper}"));
}

/// Runtime-objective initialization lines for a load function.
#[must_use]
pub fn init_lines() -> Vec<String> {
    vec![
        format!("scoreboard objectives add {RUNTIME_OBJECTIVE} dummy"),
        format!("scoreboard players set {DEPTH_HOLDER} {RUNTIME_OBJECTIVE} 0"),
        format!("scoreboard players set {FAILED_HOLDER} {RUNTIME_OBJECTIVE} 0"),
    ]
}

/// Entry prologue that resets the shared runtime state for a sync entry.
pub fn append_entry_reset(lines: &mut Vec<String>) {
    lines.push(format!(
        "scoreboard players set {DEPTH_HOLDER} {RUNTIME_OBJECTIVE} 1"
    ));
    lines.push(format!(
        "scoreboard players set {FAILED_HOLDER} {RUNTIME_OBJECTIVE} 0"
    ));
    lines.push(format!(
        "data modify storage {FRAMES_STORAGE} frames set value {{}}"
    ));
}

/// Prologue for a public function invoked directly by Minecraft commands.
///
/// Internal callers enter with a depth of at least two because the call site
/// increments the depth before invoking the callee. A depth of at most one
/// therefore identifies a fresh external entry and resets the shared state.
pub fn append_public_entry_prologue(lines: &mut Vec<String>) {
    lines.push(format!(
        "execute if score {DEPTH_HOLDER} {RUNTIME_OBJECTIVE} matches ..1 run scoreboard players set {FAILED_HOLDER} {RUNTIME_OBJECTIVE} 0"
    ));
    lines.push(format!(
        "execute if score {DEPTH_HOLDER} {RUNTIME_OBJECTIVE} matches ..1 run scoreboard players set {DEPTH_HOLDER} {RUNTIME_OBJECTIVE} 1"
    ));
    lines.push(format!(
        "execute if score {DEPTH_HOLDER} {RUNTIME_OBJECTIVE} matches 1 run data modify storage {FRAMES_STORAGE} frames set value {{}}"
    ));
}

/// Checks whether a program needs runtime bookkeeping, failure helpers, or
/// shared runtime resources.
#[must_use]
pub fn program_needs_runtime(program: &Program) -> bool {
    let mut needs = false;
    for function in program
        .functions
        .iter()
        .chain(program.hooks.iter().map(|hook| &hook.function))
    {
        scan_function(function, &mut |operation| {
            if operation_needs_runtime(operation) {
                needs = true;
            }
        });
        if function.is_async {
            needs = true;
        }
        for block in &function.blocks {
            if terminator_has_call(&block.terminator) || terminator_has_enum_cast(&block.terminator)
            {
                needs = true;
            }
        }
    }
    needs || crate::array::program_uses_arrays(program)
}

/// Checks whether a program contains any user or execute-block calls.
#[must_use]
pub fn program_has_calls(program: &Program) -> bool {
    let mut found = false;
    for function in program
        .functions
        .iter()
        .chain(program.hooks.iter().map(|hook| &hook.function))
    {
        scan_function(function, &mut |operation| {
            if operation_has_call(operation) {
                found = true;
            }
        });
        if function
            .blocks
            .iter()
            .any(|block| terminator_has_call(&block.terminator))
        {
            found = true;
        }
    }
    found
}

/// Checks whether a program contains an enum cast expression.
#[must_use]
pub fn program_has_enum_cast(program: &Program) -> bool {
    let mut found = false;
    for function in program
        .functions
        .iter()
        .chain(program.hooks.iter().map(|hook| &hook.function))
    {
        scan_function(function, &mut |operation| {
            if operation_has_enum_cast(operation) {
                found = true;
            }
        });
        if function
            .blocks
            .iter()
            .any(|block| terminator_has_enum_cast(&block.terminator))
        {
            found = true;
        }
    }
    found
}

/// Collects the initial function layouts for a bundle and detects cycles.
#[must_use]
pub fn analyze_bundle(programs: &[Program]) -> LayoutMap {
    let mut layouts = LayoutMap::new();
    let mut edges: BTreeMap<(String, String), BTreeSet<(String, String)>> = BTreeMap::new();
    for program in programs {
        for function in &program.functions {
            let key = (program.namespace.clone(), function.name.clone());
            let (aggregate_slots, has_aggregates) = aggregate_usage(function);
            layouts.insert(
                key.clone(),
                FunctionLayout {
                    local_count: function.local_count,
                    temp_count: 0,
                    aggregate_slots,
                    has_aggregates,
                    result_kind: ResultKind::from_return_type(function.return_type.as_ref()),
                    cyclic: false,
                },
            );
            let mut targets = BTreeSet::new();
            collect_function_calls(&program.namespace, function, &mut targets);
            edges.insert(key, targets);
        }
    }
    // Hooks and execute-block bodies can also call functions, but hooks are
    // entry points and cannot be call targets. Their outgoing edges still
    // matter for reachability into cycles via execute-block bodies, which are
    // ordinary functions in `program.functions`.
    let keys: Vec<(String, String)> = layouts.keys().cloned().collect();
    for key in keys {
        let cyclic = reaches_itself(&key, &edges);
        if let Some(layout) = layouts.get_mut(&key) {
            layout.cyclic = cyclic;
        }
    }
    layouts
}

fn reaches_itself(
    start: &(String, String),
    edges: &BTreeMap<(String, String), BTreeSet<(String, String)>>,
) -> bool {
    let mut visited = BTreeSet::new();
    let mut stack = Vec::new();
    if let Some(neighbors) = edges.get(start) {
        stack.extend(neighbors.iter().cloned());
    }
    while let Some(next) = stack.pop() {
        if &next == start {
            return true;
        }
        if !visited.insert(next.clone()) {
            continue;
        }
        if let Some(neighbors) = edges.get(&next) {
            stack.extend(neighbors.iter().cloned());
        }
    }
    false
}

fn aggregate_usage(function: &Function) -> (Vec<u32>, bool) {
    let mut slots = BTreeSet::new();
    let mut has_aggregates = false;
    for (index, ty) in function.parameter_types.iter().enumerate() {
        if !ty.is_scalar() {
            has_aggregates = true;
            slots.insert(u32::try_from(index).unwrap_or(u32::MAX));
        }
    }
    for (index, ty) in function.local_types.iter().enumerate() {
        if !ty.is_scalar() {
            has_aggregates = true;
            slots.insert(u32::try_from(index).unwrap_or(u32::MAX));
        }
    }
    if function
        .return_type
        .as_ref()
        .is_some_and(|ty| !ty.is_scalar())
    {
        has_aggregates = true;
    }
    for block in &function.blocks {
        for operation in &block.operations {
            match operation {
                Operation::LetValue { slot, value }
                | Operation::AssignValue { slot, value }
                | Operation::SetField { slot, value, .. } => {
                    has_aggregates = true;
                    slots.insert(*slot);
                    scan_value_aggregates(value, &mut slots);
                }
                Operation::SetIndex {
                    slot, index, value, ..
                } => {
                    has_aggregates = true;
                    slots.insert(*slot);
                    scan_expression_aggregates(index, &mut slots);
                    scan_value_aggregates(value, &mut slots);
                }
                Operation::Call { arguments, .. } | Operation::Spawn { arguments, .. } => {
                    for argument in arguments {
                        scan_value_aggregates(argument, &mut slots);
                    }
                }
                Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
                    for part in parts {
                        if let AnalyzedTextPart::Score(expression) = part {
                            scan_expression_aggregates(expression, &mut slots);
                        }
                    }
                }
                Operation::SetLocationScore { value, .. }
                | Operation::SetEntityScore { value, .. }
                | Operation::SetGlobalScore { value, .. }
                | Operation::Let { value, .. }
                | Operation::Assign { value, .. } => scan_expression_aggregates(value, &mut slots),
                Operation::TaskCancel { task } => scan_expression_aggregates(task, &mut slots),
                _ => {}
            }
        }
        match &block.terminator {
            Terminator::Branch { condition, .. }
            | Terminator::LoopBranch { condition, .. }
            | Terminator::WaitUntil { condition, .. } => {
                if let AnalyzedCondition::Compare { left, right, .. } = condition {
                    scan_expression_aggregates(left, &mut slots);
                    scan_expression_aggregates(right, &mut slots);
                }
            }
            Terminator::ReturnValue { value } => scan_value_aggregates(value, &mut slots),
            Terminator::AwaitCall { arguments, .. } => {
                for argument in arguments {
                    scan_value_aggregates(argument, &mut slots);
                }
            }
            Terminator::AwaitTask { task, .. } => scan_expression_aggregates(task, &mut slots),
            Terminator::Return | Terminator::Suspend { .. } | Terminator::Jump { .. } => {}
        }
    }
    if !slots.is_empty() {
        has_aggregates = true;
    }
    (slots.into_iter().collect(), has_aggregates)
}

fn scan_value_aggregates(value: &AnalyzedValueExpr, slots: &mut BTreeSet<u32>) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => scan_expression_aggregates(expression, slots),
        AnalyzedValueExpr::Struct(expression) => scan_struct_aggregates(expression, slots),
        AnalyzedValueExpr::Array(expression) => scan_array_aggregates(expression, slots),
    }
}

fn scan_expression_aggregates(expression: &AnalyzedIntExpr, slots: &mut BTreeSet<u32>) {
    match expression {
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => {
            scan_expression_aggregates(inner, slots);
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            scan_expression_aggregates(left, slots);
            scan_expression_aggregates(right, slots);
        }
        AnalyzedIntExpr::StructField { base, .. } => scan_struct_aggregates(base, slots),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            scan_struct_aggregates(left, slots);
            scan_struct_aggregates(right, slots);
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            scan_array_aggregates(base, slots);
            scan_expression_aggregates(index, slots);
        }
        AnalyzedIntExpr::ArrayLen { base } => scan_array_aggregates(base, slots),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            scan_value_aggregates(left, slots);
            scan_value_aggregates(right, slots);
        }
        AnalyzedIntExpr::Call { arguments, .. } => {
            for argument in arguments {
                scan_value_aggregates(argument, slots);
            }
        }
        _ => {}
    }
}

fn scan_struct_aggregates(expression: &AnalyzedStructExpr, slots: &mut BTreeSet<u32>) {
    match expression {
        AnalyzedStructExpr::Local(slot) => {
            slots.insert(*slot);
        }
        AnalyzedStructExpr::Field { base, .. } => scan_struct_aggregates(base, slots),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            scan_array_aggregates(base, slots);
            scan_expression_aggregates(index, slots);
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                scan_value_aggregates(&field.value, slots);
            }
        }
        AnalyzedStructExpr::Call { arguments, .. } => {
            for argument in arguments {
                scan_value_aggregates(argument, slots);
            }
        }
    }
}

fn scan_array_aggregates(expression: &AnalyzedArrayExpr, slots: &mut BTreeSet<u32>) {
    match expression {
        AnalyzedArrayExpr::Local(slot) => {
            slots.insert(*slot);
        }
        AnalyzedArrayExpr::Field { base, .. } => scan_struct_aggregates(base, slots),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            scan_array_aggregates(base, slots);
            scan_expression_aggregates(index, slots);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                scan_value_aggregates(element, slots);
            }
        }
        AnalyzedArrayExpr::Push { base, value } => {
            scan_array_aggregates(base, slots);
            scan_value_aggregates(value, slots);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            scan_array_aggregates(left, slots);
            scan_array_aggregates(right, slots);
        }
        AnalyzedArrayExpr::Call { arguments, .. } => {
            for argument in arguments {
                scan_value_aggregates(argument, slots);
            }
        }
    }
}

fn scan_function(function: &Function, visit: &mut impl FnMut(&Operation)) {
    for block in &function.blocks {
        for operation in &block.operations {
            visit(operation);
        }
    }
}

fn operation_needs_runtime(operation: &Operation) -> bool {
    operation_has_call(operation) || operation_has_enum_cast(operation)
}

fn operation_has_call(operation: &Operation) -> bool {
    match operation {
        Operation::Call { .. } | Operation::Spawn { .. } => true,
        Operation::Let { value, .. }
        | Operation::Assign { value, .. }
        | Operation::SetLocationScore { value, .. }
        | Operation::SetEntityScore { value, .. }
        | Operation::SetGlobalScore { value, .. } => expression_has_call(value),
        Operation::LetValue { value, .. }
        | Operation::AssignValue { value, .. }
        | Operation::SetField { value, .. } => value_has_call(value),
        Operation::SetIndex { index, value, .. } => {
            expression_has_call(index) || value_has_call(value)
        }
        Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
            parts.iter().any(|part| match part {
                AnalyzedTextPart::Score(expression) => expression_has_call(expression),
                _ => false,
            })
        }
        Operation::TaskCancel { task } => expression_has_call(task),
        _ => false,
    }
}

fn operation_has_enum_cast(operation: &Operation) -> bool {
    match operation {
        Operation::Let { value, .. }
        | Operation::Assign { value, .. }
        | Operation::SetLocationScore { value, .. }
        | Operation::SetEntityScore { value, .. }
        | Operation::SetGlobalScore { value, .. } => expression_has_enum_cast(value),
        Operation::LetValue { value, .. }
        | Operation::AssignValue { value, .. }
        | Operation::SetField { value, .. } => value_has_enum_cast(value),
        Operation::SetIndex { index, value, .. } => {
            expression_has_enum_cast(index) || value_has_enum_cast(value)
        }
        Operation::Call { arguments, .. } | Operation::Spawn { arguments, .. } => {
            arguments.iter().any(value_has_enum_cast)
        }
        Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
            parts.iter().any(|part| match part {
                AnalyzedTextPart::Score(expression) => expression_has_enum_cast(expression),
                _ => false,
            })
        }
        Operation::TaskCancel { task } => expression_has_enum_cast(task),
        _ => false,
    }
}

fn terminator_has_call(terminator: &Terminator) -> bool {
    match terminator {
        Terminator::Branch { condition, .. } | Terminator::LoopBranch { condition, .. } => {
            match condition {
                AnalyzedCondition::Compare { left, right, .. } => {
                    expression_has_call(left) || expression_has_call(right)
                }
                AnalyzedCondition::Bool(_) => false,
            }
        }
        Terminator::ReturnValue { value } => value_has_call(value),
        Terminator::WaitUntil { condition, .. } => match condition {
            AnalyzedCondition::Compare { left, right, .. } => {
                expression_has_call(left) || expression_has_call(right)
            }
            AnalyzedCondition::Bool(_) => false,
        },
        Terminator::AwaitCall { arguments, .. } => arguments.iter().any(value_has_call),
        Terminator::AwaitTask { task, .. } => expression_has_call(task),
        _ => false,
    }
}

fn terminator_has_enum_cast(terminator: &Terminator) -> bool {
    match terminator {
        Terminator::Branch { condition, .. } | Terminator::LoopBranch { condition, .. } => {
            match condition {
                AnalyzedCondition::Compare { left, right, .. } => {
                    expression_has_enum_cast(left) || expression_has_enum_cast(right)
                }
                AnalyzedCondition::Bool(_) => false,
            }
        }
        Terminator::ReturnValue { value } => value_has_enum_cast(value),
        Terminator::WaitUntil { condition, .. } => match condition {
            AnalyzedCondition::Compare { left, right, .. } => {
                expression_has_enum_cast(left) || expression_has_enum_cast(right)
            }
            AnalyzedCondition::Bool(_) => false,
        },
        Terminator::AwaitCall { arguments, .. } => arguments.iter().any(value_has_enum_cast),
        Terminator::AwaitTask { task, .. } => expression_has_enum_cast(task),
        _ => false,
    }
}

fn expression_has_call(expression: &AnalyzedIntExpr) -> bool {
    match expression {
        AnalyzedIntExpr::Call { .. } => true,
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => expression_has_call(inner),
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            expression_has_call(left) || expression_has_call(right)
        }
        AnalyzedIntExpr::StructField { base, .. } => struct_has_call(base),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            struct_has_call(left) || struct_has_call(right)
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            array_has_call(base) || expression_has_call(index)
        }
        AnalyzedIntExpr::ArrayLen { base } => array_has_call(base),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            value_has_call(left) || value_has_call(right)
        }
        _ => false,
    }
}

fn expression_has_enum_cast(expression: &AnalyzedIntExpr) -> bool {
    match expression {
        AnalyzedIntExpr::EnumCast { .. } => true,
        AnalyzedIntExpr::Neg(inner) | AnalyzedIntExpr::Not(inner) => {
            expression_has_enum_cast(inner)
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            expression_has_enum_cast(left) || expression_has_enum_cast(right)
        }
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            value_has_enum_cast(left) || value_has_enum_cast(right)
        }
        AnalyzedIntExpr::StructField { base, .. } => struct_has_enum_cast(base),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            struct_has_enum_cast(left) || struct_has_enum_cast(right)
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            array_has_enum_cast(base) || expression_has_enum_cast(index)
        }
        AnalyzedIntExpr::ArrayLen { base } => array_has_enum_cast(base),
        AnalyzedIntExpr::Call { arguments, .. } => arguments.iter().any(value_has_enum_cast),
        _ => false,
    }
}

fn value_has_call(value: &AnalyzedValueExpr) -> bool {
    match value {
        AnalyzedValueExpr::Scalar(expression) => expression_has_call(expression),
        AnalyzedValueExpr::Struct(expression) => struct_has_call(expression),
        AnalyzedValueExpr::Array(expression) => array_has_call(expression),
    }
}

fn value_has_enum_cast(value: &AnalyzedValueExpr) -> bool {
    match value {
        AnalyzedValueExpr::Scalar(expression) => expression_has_enum_cast(expression),
        AnalyzedValueExpr::Struct(expression) => struct_has_enum_cast(expression),
        AnalyzedValueExpr::Array(expression) => array_has_enum_cast(expression),
    }
}

fn struct_has_call(expression: &AnalyzedStructExpr) -> bool {
    match expression {
        AnalyzedStructExpr::Local(_) => false,
        AnalyzedStructExpr::Field { base, .. } => struct_has_call(base),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            array_has_call(base) || expression_has_call(index)
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            fields.iter().any(|field| value_has_call(&field.value))
        }
        AnalyzedStructExpr::Call { .. } => true,
    }
}

fn struct_has_enum_cast(expression: &AnalyzedStructExpr) -> bool {
    match expression {
        AnalyzedStructExpr::Local(_) => false,
        AnalyzedStructExpr::Field { base, .. } => struct_has_enum_cast(base),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            array_has_enum_cast(base) || expression_has_enum_cast(index)
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            fields.iter().any(|field| value_has_enum_cast(&field.value))
        }
        AnalyzedStructExpr::Call { arguments, .. } => arguments.iter().any(value_has_enum_cast),
    }
}

fn array_has_call(expression: &AnalyzedArrayExpr) -> bool {
    match expression {
        AnalyzedArrayExpr::Local(_) => false,
        AnalyzedArrayExpr::Field { base, .. } => struct_has_call(base),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            array_has_call(base) || expression_has_call(index)
        }
        AnalyzedArrayExpr::Literal(elements) => elements.iter().any(value_has_call),
        AnalyzedArrayExpr::Push { base, value } => array_has_call(base) || value_has_call(value),
        AnalyzedArrayExpr::Concat { left, right } => array_has_call(left) || array_has_call(right),
        AnalyzedArrayExpr::Call { .. } => true,
    }
}

fn array_has_enum_cast(expression: &AnalyzedArrayExpr) -> bool {
    match expression {
        AnalyzedArrayExpr::Local(_) => false,
        AnalyzedArrayExpr::Field { base, .. } => struct_has_enum_cast(base),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            array_has_enum_cast(base) || expression_has_enum_cast(index)
        }
        AnalyzedArrayExpr::Literal(elements) => elements.iter().any(value_has_enum_cast),
        AnalyzedArrayExpr::Push { base, value } => {
            array_has_enum_cast(base) || value_has_enum_cast(value)
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            array_has_enum_cast(left) || array_has_enum_cast(right)
        }
        AnalyzedArrayExpr::Call { arguments, .. } => arguments.iter().any(value_has_enum_cast),
    }
}

fn collect_function_calls(
    namespace: &str,
    function: &Function,
    targets: &mut BTreeSet<(String, String)>,
) {
    for block in &function.blocks {
        for operation in &block.operations {
            collect_operation_calls(namespace, operation, targets);
        }
        match &block.terminator {
            Terminator::Branch { condition, .. } | Terminator::LoopBranch { condition, .. } => {
                if let AnalyzedCondition::Compare { left, right, .. } = condition {
                    collect_expression_calls(namespace, left, targets);
                    collect_expression_calls(namespace, right, targets);
                }
            }
            Terminator::ReturnValue { value } => {
                collect_value_calls(namespace, value, targets);
            }
            Terminator::WaitUntil { condition, .. } => {
                if let AnalyzedCondition::Compare { left, right, .. } = condition {
                    collect_expression_calls(namespace, left, targets);
                    collect_expression_calls(namespace, right, targets);
                }
            }
            Terminator::AwaitCall {
                function,
                namespace: target_namespace,
                arguments,
                ..
            } => {
                let target = if target_namespace.is_empty() {
                    namespace.to_owned()
                } else {
                    target_namespace.clone()
                };
                targets.insert((target, function.clone()));
                for argument in arguments {
                    collect_value_calls(namespace, argument, targets);
                }
            }
            Terminator::AwaitTask { task, .. } => {
                collect_expression_calls(namespace, task, targets);
            }
            Terminator::Return | Terminator::Suspend { .. } | Terminator::Jump { .. } => {}
        }
    }
}

fn collect_operation_calls(
    namespace: &str,
    operation: &Operation,
    targets: &mut BTreeSet<(String, String)>,
) {
    match operation {
        Operation::Call {
            function,
            namespace: target_namespace,
            arguments,
            ..
        }
        | Operation::Spawn {
            function,
            namespace: target_namespace,
            arguments,
            ..
        } => {
            let target = if target_namespace.is_empty() {
                namespace.to_owned()
            } else {
                target_namespace.clone()
            };
            targets.insert((target, function.clone()));
            for argument in arguments {
                collect_value_calls(namespace, argument, targets);
            }
        }
        Operation::ExecuteBlock { function, .. }
        | Operation::ExecuteMatrix { function, .. }
        | Operation::ExecuteAtNearestBlock { function, .. }
        | Operation::ExecuteAtEachBlock { function, .. }
        | Operation::ExecuteAtTargetBlock { function, .. } => {
            targets.insert((namespace.to_owned(), function.clone()));
        }
        Operation::SetLocationScore { value, .. }
        | Operation::SetEntityScore { value, .. }
        | Operation::SetGlobalScore { value, .. }
        | Operation::Let { value, .. }
        | Operation::Assign { value, .. } => collect_expression_calls(namespace, value, targets),
        Operation::LetValue { value, .. }
        | Operation::AssignValue { value, .. }
        | Operation::SetField { value, .. } => collect_value_calls(namespace, value, targets),
        Operation::SetIndex { index, value, .. } => {
            collect_expression_calls(namespace, index, targets);
            collect_value_calls(namespace, value, targets);
        }
        Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
            for part in parts {
                if let AnalyzedTextPart::Score(expression) = part {
                    collect_expression_calls(namespace, expression, targets);
                }
            }
        }
        Operation::TaskCancel { task } => {
            collect_expression_calls(namespace, task, targets);
        }
        _ => {}
    }
}

fn collect_expression_calls(
    namespace: &str,
    expression: &AnalyzedIntExpr,
    targets: &mut BTreeSet<(String, String)>,
) {
    match expression {
        AnalyzedIntExpr::Call {
            function,
            namespace: target_namespace,
            arguments,
            ..
        } => {
            let target = if target_namespace.is_empty() {
                namespace.to_owned()
            } else {
                target_namespace.clone()
            };
            targets.insert((target, function.clone()));
            for argument in arguments {
                collect_value_calls(namespace, argument, targets);
            }
        }
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => {
            collect_expression_calls(namespace, inner, targets);
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            collect_expression_calls(namespace, left, targets);
            collect_expression_calls(namespace, right, targets);
        }
        AnalyzedIntExpr::StructField { base, .. } => {
            collect_struct_calls(namespace, base, targets);
        }
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            collect_struct_calls(namespace, left, targets);
            collect_struct_calls(namespace, right, targets);
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            collect_array_calls(namespace, base, targets);
            collect_expression_calls(namespace, index, targets);
        }
        AnalyzedIntExpr::ArrayLen { base } => collect_array_calls(namespace, base, targets),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            collect_value_calls(namespace, left, targets);
            collect_value_calls(namespace, right, targets);
        }
        _ => {}
    }
}

fn collect_value_calls(
    namespace: &str,
    value: &AnalyzedValueExpr,
    targets: &mut BTreeSet<(String, String)>,
) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => {
            collect_expression_calls(namespace, expression, targets);
        }
        AnalyzedValueExpr::Struct(expression) => {
            collect_struct_calls(namespace, expression, targets);
        }
        AnalyzedValueExpr::Array(expression) => collect_array_calls(namespace, expression, targets),
    }
}

fn collect_struct_calls(
    namespace: &str,
    expression: &AnalyzedStructExpr,
    targets: &mut BTreeSet<(String, String)>,
) {
    match expression {
        AnalyzedStructExpr::Local(_) => {}
        AnalyzedStructExpr::Field { base, .. } => collect_struct_calls(namespace, base, targets),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            collect_array_calls(namespace, base, targets);
            collect_expression_calls(namespace, index, targets);
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                collect_value_calls(namespace, &field.value, targets);
            }
        }
        AnalyzedStructExpr::Call {
            function,
            namespace: target_namespace,
            arguments,
            ..
        } => {
            let target = if target_namespace.is_empty() {
                namespace.to_owned()
            } else {
                target_namespace.clone()
            };
            targets.insert((target, function.clone()));
            for argument in arguments {
                collect_value_calls(namespace, argument, targets);
            }
        }
    }
}

fn collect_array_calls(
    namespace: &str,
    expression: &AnalyzedArrayExpr,
    targets: &mut BTreeSet<(String, String)>,
) {
    match expression {
        AnalyzedArrayExpr::Local(_) => {}
        AnalyzedArrayExpr::Field { base, .. } => collect_struct_calls(namespace, base, targets),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            collect_array_calls(namespace, base, targets);
            collect_expression_calls(namespace, index, targets);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                collect_value_calls(namespace, element, targets);
            }
        }
        AnalyzedArrayExpr::Push { base, value } => {
            collect_array_calls(namespace, base, targets);
            collect_value_calls(namespace, value, targets);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            collect_array_calls(namespace, left, targets);
            collect_array_calls(namespace, right, targets);
        }
        AnalyzedArrayExpr::Call {
            function,
            namespace: target_namespace,
            arguments,
            ..
        } => {
            let target = if target_namespace.is_empty() {
                namespace.to_owned()
            } else {
                target_namespace.clone()
            };
            targets.insert((target, function.clone()));
            for argument in arguments {
                collect_value_calls(namespace, argument, targets);
            }
        }
    }
}

fn frame_key(namespace: &str, function: &str) -> String {
    aggregate_function_key(&format!("{namespace}:{function}"))
}

#[allow(clippy::too_many_arguments)]
fn append_scalar_save(lines: &mut Vec<String>, holder: &str, objective: &str, path: &str) {
    lines.push(format!("scoreboard players add {holder} {objective} 0"));
    lines.push(format!(
        "execute store result storage {FRAMES_STORAGE} {path} int 1 run scoreboard players get {holder} {objective}"
    ));
}

/// Pushes the callee's current runtime state onto its frame stack.
#[allow(clippy::too_many_arguments)]
pub fn append_frame_push(
    lines: &mut Vec<String>,
    layout: &FunctionLayout,
    callee: &str,
    target_namespace: &str,
    target_objective: &str,
    target_storage: &str,
) {
    let key = frame_key(target_namespace, callee);
    let scratch = "scratch";
    lines.push(format!(
        "data modify storage {FRAMES_STORAGE} {scratch} set value {{}}"
    ));
    lines.push(format!(
        "data modify storage {FRAMES_STORAGE} {scratch}.scalar set value {{}}"
    ));
    let aggregate_slots: BTreeSet<u32> = layout.aggregate_slots.iter().copied().collect();
    for slot in 0..layout.local_count {
        if aggregate_slots.contains(&slot) {
            continue;
        }
        let holder = local_holder(callee, slot);
        let path = format!("{scratch}.scalar.l{slot}");
        append_scalar_save(lines, &holder, target_objective, &path);
    }
    for index in 0..layout.temp_count {
        let holder = format!("#{callee}.__tmp.{index}");
        let path = format!("{scratch}.scalar.t{index}");
        append_scalar_save(lines, &holder, target_objective, &path);
    }
    if layout.result_kind == ResultKind::Scalar {
        let holder = result_holder(callee);
        let path = format!("{scratch}.scalar.r");
        append_scalar_save(lines, &holder, target_objective, &path);
    }
    if layout.has_aggregates {
        lines.push(format!(
            "data modify storage {FRAMES_STORAGE} {scratch}.aggregate set value {{}}"
        ));
        for slot in &layout.aggregate_slots {
            let source = aggregate_slot_path(callee, *slot);
            lines.push(format!(
                "execute if data storage {target_storage} {source} run data modify storage {FRAMES_STORAGE} {scratch}.aggregate.s{slot} set from storage {target_storage} {source}"
            ));
        }
        let function_key = aggregate_function_key(callee);
        for index in 0..layout.temp_count {
            let source = format!("tmp.{function_key}.t{index}");
            lines.push(format!(
                "execute if data storage {target_storage} {source} run data modify storage {FRAMES_STORAGE} {scratch}.aggregate.t{index} set from storage {target_storage} {source}"
            ));
        }
        let source = aggregate_result_path(callee);
        lines.push(format!(
            "execute if data storage {target_storage} {source} run data modify storage {FRAMES_STORAGE} {scratch}.aggregate.r set from storage {target_storage} {source}"
        ));
    }
    lines.push(format!(
        "execute unless data storage {FRAMES_STORAGE} frames.{key}.stack run data modify storage {FRAMES_STORAGE} frames.{key}.stack set value []"
    ));
    lines.push(format!(
        "data modify storage {FRAMES_STORAGE} frames.{key}.stack insert 0 from storage {FRAMES_STORAGE} {scratch}"
    ));
}

/// Restores the callee's previous runtime state from its frame stack.
///
/// Every restore is conditioned on the frame still existing, so frame cleanup
/// after a runtime failure makes later pops harmless no-ops.
#[allow(clippy::too_many_arguments)]
pub fn append_frame_pop(
    lines: &mut Vec<String>,
    layout: &FunctionLayout,
    callee: &str,
    target_namespace: &str,
    target_objective: &str,
    target_storage: &str,
) {
    let key = frame_key(target_namespace, callee);
    let frame = format!("frames.{key}.stack[0]");
    let aggregate_slots: BTreeSet<u32> = layout.aggregate_slots.iter().copied().collect();
    for slot in 0..layout.local_count {
        if aggregate_slots.contains(&slot) {
            continue;
        }
        let holder = local_holder(callee, slot);
        lines.push(format!(
            "execute if data storage {FRAMES_STORAGE} {frame} store result score {holder} {target_objective} run data get storage {FRAMES_STORAGE} {frame}.scalar.l{slot}"
        ));
    }
    for index in 0..layout.temp_count {
        let holder = format!("#{callee}.__tmp.{index}");
        lines.push(format!(
            "execute if data storage {FRAMES_STORAGE} {frame} store result score {holder} {target_objective} run data get storage {FRAMES_STORAGE} {frame}.scalar.t{index}"
        ));
    }
    if layout.result_kind == ResultKind::Scalar {
        let holder = result_holder(callee);
        lines.push(format!(
            "execute if data storage {FRAMES_STORAGE} {frame} store result score {holder} {target_objective} run data get storage {FRAMES_STORAGE} {frame}.scalar.r"
        ));
    }
    if layout.has_aggregates {
        let function_key = aggregate_function_key(callee);
        for slot in &layout.aggregate_slots {
            let source = format!("{frame}.aggregate.s{slot}");
            let destination = aggregate_slot_path(callee, *slot);
            lines.push(format!(
                "execute if data storage {FRAMES_STORAGE} {frame} if data storage {FRAMES_STORAGE} {source} run data modify storage {target_storage} {destination} set from storage {FRAMES_STORAGE} {source}"
            ));
            lines.push(format!(
                "execute if data storage {FRAMES_STORAGE} {frame} unless data storage {FRAMES_STORAGE} {source} if data storage {target_storage} {destination} run data remove storage {target_storage} {destination}"
            ));
        }
        for index in 0..layout.temp_count {
            let source = format!("{frame}.aggregate.t{index}");
            let destination = format!("tmp.{function_key}.t{index}");
            lines.push(format!(
                "execute if data storage {FRAMES_STORAGE} {frame} if data storage {FRAMES_STORAGE} {source} run data modify storage {target_storage} {destination} set from storage {FRAMES_STORAGE} {source}"
            ));
        }
        let source = format!("{frame}.aggregate.r");
        let destination = aggregate_result_path(callee);
        lines.push(format!(
            "execute if data storage {FRAMES_STORAGE} {frame} if data storage {FRAMES_STORAGE} {source} run data modify storage {target_storage} {destination} set from storage {FRAMES_STORAGE} {source}"
        ));
        lines.push(format!(
            "execute if data storage {FRAMES_STORAGE} {frame} unless data storage {FRAMES_STORAGE} {source} if data storage {target_storage} {destination} run data remove storage {target_storage} {destination}"
        ));
    }
    lines.push(format!(
        "execute if data storage {FRAMES_STORAGE} {frame} run data remove storage {FRAMES_STORAGE} {frame}"
    ));
}

/// Emits a depth check and abort before entering a callee.
pub fn append_depth_guard(lines: &mut Vec<String>, context: &EmitContext<'_>) {
    if !context.runtime_enabled {
        return;
    }
    let limit = context.depth_limit();
    let helper = context.failure_helper(failure_helper_name(FAILURE_RECURSION_LIMIT));
    append_failure_report(
        lines,
        &helper,
        &format!("score {DEPTH_HOLDER} {RUNTIME_OBJECTIVE} matches {limit}.."),
    );
    lines.push(format!(
        "execute if score {DEPTH_HOLDER} {RUNTIME_OBJECTIVE} matches {limit}.. run return 0"
    ));
}

/// Emits shared depth increment, decrement, and comparator depth helpers.
pub fn append_depth_increment(lines: &mut Vec<String>) {
    lines.push(format!(
        "scoreboard players add {DEPTH_HOLDER} {RUNTIME_OBJECTIVE} 1"
    ));
}

/// Emits the decrement paired with [`append_depth_increment`].
pub fn append_depth_decrement(lines: &mut Vec<String>) {
    lines.push(format!(
        "scoreboard players remove {DEPTH_HOLDER} {RUNTIME_OBJECTIVE} 1"
    ));
}

#[cfg(test)]
mod tests {
    use super::{
        DEPTH_HOLDER, FAILED_HOLDER, FAILURE_ARRAY_INDEX, FAILURE_ENUM_CAST,
        FAILURE_RECURSION_LIMIT, FAILURE_TASK_CANCELLED, FAILURE_TASK_LIMIT, FRAMES_STORAGE,
        RUNTIME_OBJECTIVE, failure_helper_lines, failure_helper_name, failure_message,
    };

    #[test]
    fn failure_messages_use_the_frozen_single_line_format() {
        assert_eq!(
            failure_message(FAILURE_RECURSION_LIMIT, 12),
            "[bsc] runtime failure: recursion-limit (max_recursion_depth=12)"
        );
        assert_eq!(
            failure_message(FAILURE_ARRAY_INDEX, 64),
            "[bsc] runtime failure: array-index"
        );
        assert_eq!(
            failure_message(FAILURE_ENUM_CAST, 64),
            "[bsc] runtime failure: enum-cast"
        );
        assert_eq!(
            failure_message(FAILURE_TASK_LIMIT, 64),
            "[bsc] runtime failure: task-limit"
        );
        assert_eq!(
            failure_message(FAILURE_TASK_CANCELLED, 64),
            "[bsc] runtime failure: task-cancelled"
        );
        assert_eq!(
            failure_helper_name(FAILURE_RECURSION_LIMIT),
            "recursion_limit"
        );
        assert_eq!(failure_helper_name(FAILURE_ARRAY_INDEX), "array_index");
        assert_eq!(failure_helper_name(FAILURE_ENUM_CAST), "enum_cast");
        assert_eq!(failure_helper_name(FAILURE_TASK_LIMIT), "task_limit");
        assert_eq!(
            failure_helper_name(FAILURE_TASK_CANCELLED),
            "task_cancelled"
        );
        assert_eq!(failure_helper_name("internal"), "internal");
    }

    #[test]
    fn failure_helpers_report_once_and_clear_frames() {
        let lines = failure_helper_lines(FAILURE_ARRAY_INDEX, 64);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with(&format!(
            "execute if score {FAILED_HOLDER} {RUNTIME_OBJECTIVE} matches 0 run say "
        )));
        assert!(lines[1].contains(&format!(
            "data modify storage {FRAMES_STORAGE} frames set value {{}}"
        )));
        assert!(lines[2].contains(&format!(
            "scoreboard players set {FAILED_HOLDER} {RUNTIME_OBJECTIVE} 1"
        )));
    }

    #[test]
    fn depth_guard_uses_the_effective_limit() {
        let layouts = super::LayoutMap::new();
        let context = super::EmitContext {
            layouts: &layouts,
            namespace: "demo",
            max_recursion_depth: 7,
            max_concurrent_tasks: 64,
            runtime_enabled: true,
            tasks: None,
        };
        let mut lines = Vec::new();
        super::append_depth_guard(&mut lines, &context);
        assert!(lines.iter().any(|line| line.contains(&format!(
            "score {DEPTH_HOLDER} {RUNTIME_OBJECTIVE} matches 7.."
        ))));
        assert!(
            lines
                .iter()
                .any(|line| line.contains("demo:__bs/fail/recursion_limit"))
        );
        assert!(lines.iter().any(|line| line.contains("run return 0")));
    }
}

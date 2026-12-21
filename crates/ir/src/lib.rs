#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! The IR keeps effects explicit and models `await` as a terminator that leaves
//! one basic block and resumes at another. Every analyzed function lowers to
//! its own block list; only `main` may suspend in v0.1.

use lang_frontend::{
    AnalyzedCondition, AnalyzedDimensionFilter, AnalyzedExecuteBranch, AnalyzedFunction,
    AnalyzedHook, AnalyzedHookPayloadSlot, AnalyzedIntExpr, AnalyzedProgram, AnalyzedStatHook,
    AnalyzedStmt, AnalyzedTextPart, AnalyzedValueExpr, CheckedType,
};
use std::collections::{BTreeMap, BTreeSet};

pub mod bslir;
mod link;
mod optimize;

pub use link::{
    instantiate_std_functions, prune_module_functions, split_namespaces, validate_bundle,
};
pub use optimize::{
    has_opaque_function_calls, inline_template_specializations, optimize, optimize_bundle,
};

/// Iterations allowed by a generated `while` loop before it exits silently.
pub const DEFAULT_WHILE_LIMIT: u32 = 1_000;

/// Default maximum active call-frame depth in one call chain.
pub const DEFAULT_MAX_RECURSION_DEPTH: u32 = 64;

/// Default maximum number of started, unfinished spawned tasks.
pub const DEFAULT_MAX_CONCURRENT_TASKS: u32 = 64;

/// Default maximum number of results produced by one `execute` matrix.
pub const DEFAULT_MAX_MATRIX_EXPANSION: u32 = 4096;

/// Compile-time limits carried through textual IR metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    /// Maximum active call-frame depth in one call chain.
    pub max_recursion_depth: u32,
    /// Maximum number of started, unfinished spawned tasks.
    pub max_concurrent_tasks: u32,
    /// Maximum number of results produced by one `execute` matrix.
    pub max_matrix_expansion: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_recursion_depth: DEFAULT_MAX_RECURSION_DEPTH,
            max_concurrent_tasks: DEFAULT_MAX_CONCURRENT_TASKS,
            max_matrix_expansion: DEFAULT_MAX_MATRIX_EXPANSION,
        }
    }
}

impl Limits {
    /// Checks that every limit is a positive integer.
    ///
    /// # Errors
    ///
    /// Returns the name of the first zero-valued limit.
    pub fn validate(&self) -> Result<(), String> {
        for (name, value) in [
            ("max_recursion_depth", self.max_recursion_depth),
            ("max_concurrent_tasks", self.max_concurrent_tasks),
            ("max_matrix_expansion", self.max_matrix_expansion),
        ] {
            if value == 0 {
                return Err(format!("`{name}` must be a positive integer"));
            }
        }
        Ok(())
    }
}

/// Checks that every lowered execute matrix fits the effective expansion limit.
///
/// # Errors
///
/// Returns a human-readable message naming the first program, function, and
/// expansion count that exceeds `max_matrix_expansion`.
pub fn validate_matrix_expansion(
    programs: &[Program],
    max_matrix_expansion: u32,
) -> Result<(), String> {
    let limit = max_matrix_expansion as usize;
    for program in programs {
        for function in program
            .functions
            .iter()
            .chain(program.hooks.iter().map(|hook| &hook.function))
        {
            for block in &function.blocks {
                for operation in &block.operations {
                    if let Operation::ExecuteMatrix { branches, .. } = operation
                        && branches.len() > limit
                    {
                        return Err(format!(
                            "execute matrix in `{}.{}` expands to {} branches, exceeding max_matrix_expansion={max_matrix_expansion}",
                            program.namespace,
                            function.name,
                            branches.len()
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

/// Target-independent namespace program ready for backend lowering.
///
/// A multi-namespace module bundle contains one program per namespace. The
/// root namespace program comes first and owns `main` and all hooks; other
/// namespace programs may omit `main`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Program {
    /// Validated data-pack namespace.
    pub namespace: String,
    /// Functions in declaration order.
    ///
    /// Standalone programs and the root program of a module bundle contain
    /// exactly one `main`; other namespace programs may have no `main`.
    pub functions: Vec<Function>,
    /// Tick and event hook declarations in source order.
    pub hooks: Vec<Hook>,
    /// Compiler-managed entity scoreboard keys used by the program.
    pub entity_score_keys: BTreeSet<String>,
    /// Compiler-managed position scoreboard keys used by the program.
    pub location_score_keys: BTreeSet<String>,
    /// Compiler-managed global scoreboard keys used by the program.
    pub global_score_keys: BTreeSet<String>,
    /// Inline vanilla predicate JSON definitions in first-use order.
    pub predicate_conditions: Vec<String>,
    /// Concrete struct declarations by canonical type name, with fields in
    /// declaration order. Used by the backend to retain and release task
    /// handles stored inside aggregate values.
    pub structs: BTreeMap<String, Vec<(String, CheckedType)>>,
}

/// One lowered hook declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hook {
    /// Canonical event name.
    pub event: String,
    /// Effective tick period.
    pub period: u32,
    /// Optional compile-time block id filter on the provider location.
    pub block_filter: Option<String>,
    /// Optional dimension transition filters for `player.changed_dimension`.
    pub dimension_filter: Option<AnalyzedDimensionFilter>,
    /// Statistic threshold watcher specification for `hook stat`.
    pub stat: Option<AnalyzedStatHook>,
    /// Named non-primary payload bindings and their local slots.
    pub payloads: Vec<AnalyzedHookPayloadSlot>,
    /// Persistent state initializers.
    pub states: Vec<HookState>,
    /// Generated handler function.
    pub function: Function,
}

/// One persistent hook state initializer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookState {
    /// Local slot in the hook function.
    pub slot: u32,
    /// Initial value written on load.
    pub initial: i32,
}

impl Program {
    /// Returns the entry function.
    ///
    /// # Panics
    ///
    /// Panics if this namespace program has no `fn main`.
    #[must_use]
    pub fn main_function(&self) -> &Function {
        // UNWRAP: standalone programs and root bundle programs have fn main.
        self.functions
            .iter()
            .find(|function| function.name == "main")
            .expect("an IR program always has fn main")
    }

    /// Returns whether the main function suspends at an `await`.
    ///
    /// # Panics
    ///
    /// Panics if this namespace program has no `fn main`.
    #[must_use]
    pub fn is_coroutine(&self) -> bool {
        self.main_function().is_coroutine()
    }

    /// Checks structural invariants for a standalone program with one `main`.
    ///
    /// Use [`validate_bundle`] for multi-namespace module bundles, whose
    /// non-root programs need not contain an entry function.
    ///
    /// # Errors
    ///
    /// Returns the first broken invariant.
    pub fn validate(&self) -> Result<(), ValidationError> {
        let main_count = self
            .functions
            .iter()
            .filter(|function| function.name == "main")
            .count();
        if main_count != 1 {
            return Err(ValidationError {
                block: 0,
                message: format!(
                    "a program must have exactly one main function, found {main_count}"
                ),
            });
        }
        self.validate_module()
    }

    /// Validates one namespace module without requiring an entry function.
    pub(crate) fn validate_module(&self) -> Result<(), ValidationError> {
        let mut function_names = BTreeSet::new();
        for function in self
            .functions
            .iter()
            .chain(self.hooks.iter().map(|hook| &hook.function))
        {
            if !function_names.insert(function.name.as_str()) {
                return Err(ValidationError {
                    block: 0,
                    message: format!("duplicate function name `{}`", function.name),
                });
            }
        }
        for (function_index, function) in self.functions.iter().enumerate() {
            self.validate_function(function, function_index)?;
        }
        for hook in &self.hooks {
            self.validate_function(&hook.function, 0)?;
        }
        Ok(())
    }

    fn validate_function(
        &self,
        function: &Function,
        entry_error_block: usize,
    ) -> Result<(), ValidationError> {
        if function.blocks.is_empty() {
            return Err(ValidationError {
                block: entry_error_block,
                message: format!("function `{}` has no entry block", function.name),
            });
        }
        let parameter_types = u32::try_from(function.parameter_types.len()).unwrap_or(u32::MAX);
        if parameter_types != function.parameter_count {
            return Err(ValidationError {
                block: 0,
                message: format!(
                    "function `{}` declares {} parameter type(s) for {} parameter slot(s)",
                    function.name,
                    function.parameter_types.len(),
                    function.parameter_count
                ),
            });
        }
        for (block_index, block) in function.blocks.iter().enumerate() {
            self.validate_terminator(function, block_index, &block.terminator)?;
            for operation in &block.operations {
                self.validate_operation(function, block_index, operation)?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    fn validate_terminator(
        &self,
        function: &Function,
        block_index: usize,
        terminator: &Terminator,
    ) -> Result<(), ValidationError> {
        let targets: Vec<usize> = match terminator {
            Terminator::Suspend { next, .. }
            | Terminator::WaitUntil { next, .. }
            | Terminator::AwaitCall { next, .. }
            | Terminator::AwaitTask { next, .. } => vec![*next],
            Terminator::Jump { target } => vec![*target],
            Terminator::Branch {
                then_block,
                else_block,
                ..
            } => vec![*then_block, *else_block],
            Terminator::LoopBranch {
                body_block,
                exit_block,
                ..
            } => vec![*body_block, *exit_block],
            Terminator::Return | Terminator::ReturnValue { .. } => Vec::new(),
        };
        if let Terminator::ReturnValue { value } = terminator {
            let matches_type = match (&function.return_type, value) {
                (Some(ty), AnalyzedValueExpr::Scalar(_)) if ty.is_scalar() => true,
                (Some(CheckedType::Struct(_)), AnalyzedValueExpr::Struct(_))
                | (Some(CheckedType::Array(_)), AnalyzedValueExpr::Array(_)) => true,
                _ => false,
            };
            if !matches_type {
                return Err(ValidationError {
                    block: block_index,
                    message: format!(
                        "return value in `{}` does not match its declared return type",
                        function.name
                    ),
                });
            }
        }
        if let Terminator::AwaitCall {
            namespace,
            function: callee,
            ..
        } = terminator
            && namespace.is_empty()
            && !self
                .functions
                .iter()
                .any(|candidate| &candidate.name == callee)
        {
            return Err(ValidationError {
                block: block_index,
                message: format!(
                    "function `{}` awaits unknown function `{callee}`",
                    function.name
                ),
            });
        }
        let result_slot = match terminator {
            Terminator::AwaitCall { result, .. } | Terminator::AwaitTask { result, .. } => {
                result.as_ref().map(|result| result.slot)
            }
            _ => None,
        };
        if let Some(slot) = result_slot
            && slot >= function.local_count
        {
            return Err(ValidationError {
                block: block_index,
                message: format!(
                    "await result slot {slot} in `{}` is outside its {} slots",
                    function.name, function.local_count
                ),
            });
        }
        for target in targets {
            if target >= function.blocks.len() {
                return Err(ValidationError {
                    block: block_index,
                    message: format!(
                        "target block {target} in `{}` is outside the function",
                        function.name
                    ),
                });
            }
        }
        if let Terminator::LoopBranch {
            remaining_slot,
            exit_slot,
            ..
        } = terminator
        {
            for slot in [*remaining_slot, *exit_slot] {
                if slot >= function.local_count {
                    return Err(ValidationError {
                        block: block_index,
                        message: format!(
                            "loop slot {slot} in `{}` is outside its {} slots",
                            function.name, function.local_count
                        ),
                    });
                }
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    fn validate_operation(
        &self,
        function: &Function,
        block_index: usize,
        operation: &Operation,
    ) -> Result<(), ValidationError> {
        if let Operation::Call {
            function: callee,
            namespace,
            ..
        } = operation
            && namespace.is_empty()
            && !self
                .functions
                .iter()
                .any(|candidate| &candidate.name == callee)
        {
            return Err(ValidationError {
                block: block_index,
                message: format!(
                    "function `{}` calls unknown function `{callee}`",
                    function.name
                ),
            });
        }
        if let Operation::Spawn {
            function: callee,
            namespace,
            ..
        } = operation
            && namespace.is_empty()
            && !self
                .functions
                .iter()
                .any(|candidate| &candidate.name == callee)
        {
            return Err(ValidationError {
                block: block_index,
                message: format!(
                    "function `{}` spawns unknown function `{callee}`",
                    function.name
                ),
            });
        }
        if let Operation::ExecuteBlock {
            function: callee, ..
        } = operation
            && !self
                .functions
                .iter()
                .any(|candidate| &candidate.name == callee)
        {
            return Err(ValidationError {
                block: block_index,
                message: format!(
                    "execute block in `{}` names unknown function `{callee}`",
                    function.name
                ),
            });
        }
        if let Operation::ExecuteMatrix {
            function: callee,
            branches,
        } = operation
        {
            if !self
                .functions
                .iter()
                .any(|candidate| &candidate.name == callee)
            {
                return Err(ValidationError {
                    block: block_index,
                    message: format!(
                        "execute matrix in `{}` names unknown function `{callee}`",
                        function.name
                    ),
                });
            }
            for branch in branches {
                if let AnalyzedExecuteBranch::Block {
                    at_anchor: Some(slot),
                    ..
                } = branch
                    && *slot >= function.anchor_count
                {
                    return Err(ValidationError {
                        block: block_index,
                        message: format!(
                            "anchor slot {slot} in `{}` is outside its {} slots",
                            function.name, function.anchor_count
                        ),
                    });
                }
            }
        }
        if let Operation::ExecuteAtNearestBlock {
            function: callee, ..
        }
        | Operation::ExecuteAtEachBlock {
            function: callee, ..
        }
        | Operation::ExecuteAtTargetBlock {
            function: callee, ..
        } = operation
            && !self
                .functions
                .iter()
                .any(|candidate| &candidate.name == callee)
        {
            return Err(ValidationError {
                block: block_index,
                message: format!(
                    "block search in `{}` names unknown target `{callee}`",
                    function.name
                ),
            });
        }
        if let Operation::Let { slot, .. }
        | Operation::Assign { slot, .. }
        | Operation::LetValue { slot, .. }
        | Operation::AssignValue { slot, .. }
        | Operation::SetField { slot, .. }
        | Operation::SetIndex { slot, .. }
        | Operation::ResetLoopCounter { slot, .. }
        | Operation::DecrementLoopCounter { slot }
        | Operation::Spawn { slot, .. } = operation
            && *slot >= function.local_count
        {
            return Err(ValidationError {
                block: block_index,
                message: format!(
                    "local slot {slot} in `{}` is outside its {} slots",
                    function.name, function.local_count
                ),
            });
        }
        let anchor_slot = match operation {
            Operation::AnchorSpawn { slot, .. }
            | Operation::AnchorDestroy { slot }
            | Operation::ExecuteBlock {
                at_anchor: Some(slot),
                ..
            } => Some(*slot),
            _ => None,
        };
        if let Some(slot) = anchor_slot
            && slot >= function.anchor_count
        {
            return Err(ValidationError {
                block: block_index,
                message: format!(
                    "anchor slot {slot} in `{}` is outside its {} slots",
                    function.name, function.anchor_count
                ),
            });
        }
        Ok(())
    }
}

/// One lowered function and its visibility.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Function {
    /// Canonical function name within its namespace.
    pub name: String,
    /// Source-level public name when it differs from the canonical name.
    pub public_name: Option<String>,
    /// Canonical source-level group name when this function is an overload
    /// member, or `None` for an unoverloaded declaration.
    pub overload_group: Option<String>,
    /// Whether the backend exports the function as a public Minecraft function.
    ///
    /// Public module functions use `public_name` in their namespace. `main` is
    /// always exported as the namespace entry even when written without `pub`.
    pub public: bool,
    /// Number of runtime local slots allocated for this function.
    pub local_count: u32,
    /// Number of leading local slots that hold parameters.
    pub parameter_count: u32,
    /// Runtime parameter types in slot order.
    pub parameter_types: Vec<CheckedType>,
    /// Number of runtime anchor slots allocated for this function.
    pub anchor_count: u32,
    /// Declared runtime return type, or `None` for a `Void` function.
    pub return_type: Option<CheckedType>,
    /// Runtime types of local slots in slot order, including loop slots.
    pub local_types: Vec<CheckedType>,
    /// Whether this is an explicit `async fn`.
    pub is_async: bool,
    /// Basic blocks in allocation order. Block zero is the entry block.
    pub blocks: Vec<Block>,
}

impl Function {
    /// Returns whether the function returns a value.
    #[must_use]
    pub const fn returns_value(&self) -> bool {
        self.return_type.is_some()
    }

    /// Returns whether the function returns a scalar scoreboard value.
    #[must_use]
    pub fn has_scalar_return(&self) -> bool {
        self.return_type
            .as_ref()
            .is_some_and(CheckedType::is_scalar)
    }

    /// Returns whether the function has an aggregate parameter or return type.
    #[must_use]
    pub fn has_aggregate_values(&self) -> bool {
        self.return_type.as_ref().is_some_and(|ty| !ty.is_scalar())
            || self.parameter_types.iter().any(|ty| !ty.is_scalar())
    }

    /// Returns whether this function is explicitly declared `async`.
    #[must_use]
    pub const fn is_coroutine(&self) -> bool {
        self.is_async
    }

    /// Returns the entry block.
    ///
    /// # Panics
    ///
    /// Panics if called on an invalid function with no blocks.
    #[must_use]
    pub fn entry(&self) -> &Block {
        &self.blocks[0]
    }

    /// Returns a block by its index.
    #[must_use]
    pub fn block(&self, index: usize) -> Option<&Block> {
        self.blocks.get(index)
    }
}

/// One basic block: ordered effects followed by one terminator.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Block {
    /// Effects in source order.
    pub operations: Vec<Operation>,
    /// How control leaves the block.
    pub terminator: Terminator,
}

/// A target-neutral effect.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Operation {
    /// Send a text component to a selector.
    Tellraw {
        /// Selector literal.
        selector: String,
        /// Plain text payload, not yet JSON-escaped.
        text: String,
    },
    /// Send an ordered text and scoreboard-component message to a selector.
    TellrawParts {
        /// Selector literal.
        selector: String,
        /// Text and runtime scoreboard components.
        parts: Vec<AnalyzedTextPart>,
    },
    /// A verbatim command that must be emitted without reordering.
    Raw {
        /// Single command line without leading slash or newlines.
        command: String,
    },
    /// Literal backend text injected at this position without target checks.
    Proc {
        /// Exact decoded backend text, including any line breaks.
        text: String,
    },
    /// Fill or clear a relative block region around the current entity.
    FillRelative {
        /// First corner offsets.
        from: [i32; 3],
        /// Second corner offsets.
        to: [i32; 3],
        /// Block state to place.
        block: String,
    },
    /// Translate the current entity relative to the execution position.
    Translate {
        /// Relative offsets in blocks.
        offset: [i32; 3],
    },
    /// Write a persistent integer value keyed by the current execution position.
    SetLocationScore {
        /// Compiler-managed score key.
        key: String,
        /// Runtime integer value.
        value: AnalyzedIntExpr,
    },
    /// Write a compiler-managed entity scoreboard value.
    SetEntityScore {
        /// Compiler-managed score key.
        key: String,
        /// Runtime integer value.
        value: AnalyzedIntExpr,
    },
    /// Write a compiler-managed global scoreboard value.
    SetGlobalScore {
        /// Compiler-managed score key.
        key: String,
        /// Runtime integer value.
        value: AnalyzedIntExpr,
    },
    /// Send an actionbar message.
    Actionbar {
        /// Resolved selector.
        selector: String,
        /// Text and runtime scoreboard components.
        parts: Vec<AnalyzedTextPart>,
    },
    /// Play a sound at the current execution position.
    PlaySound {
        /// Resolved target selector.
        selector: String,
        /// Sound resource location.
        sound: String,
        /// Sound source category.
        source: String,
        /// Compile-time volume.
        volume: i32,
        /// Compile-time pitch.
        pitch: i32,
    },
    /// Execute a generated function at the nearest matching block.
    ExecuteAtNearestBlock {
        /// Block id to find.
        block: String,
        /// Search radius in blocks.
        radius: i32,
        /// Generated body function.
        function: String,
    },
    /// Execute a generated function at every matching block in a radius.
    ExecuteAtEachBlock {
        /// Block id to find.
        block: String,
        /// Search radius in blocks.
        radius: i32,
        /// Generated body function.
        function: String,
    },
    /// Execute a generated function at the first matching block on the current view ray.
    ExecuteAtTargetBlock {
        /// Block id to find.
        block: String,
        /// Generated body function.
        function: String,
    },
    /// Call another function in the same or another namespace.
    Call {
        /// Callee canonical name.
        function: String,
        /// Target namespace; empty means the owning program's namespace.
        namespace: String,
        /// Public output name of the callee when the callee is public.
        public_name: Option<String>,
        /// Checked arguments in source order.
        arguments: Vec<AnalyzedValueExpr>,
    },
    /// Invoke a separately generated execute block function.
    ExecuteBlock {
        /// Optional selector for `execute as`.
        selector: Option<String>,
        /// Optional compile-time coordinates for `execute positioned`.
        position: Option<[i32; 3]>,
        /// Optional compile-time dimension id for `execute in`.
        dimension: Option<String>,
        /// Optional runtime anchor slot for `execute at`.
        at_anchor: Option<u32>,
        /// Optional entity selector for `execute at`.
        at_selector: Option<String>,
        /// Generated block function name.
        function: String,
    },
    /// Invoke one generated execute block function once per expanded matrix
    /// branch in deterministic chain order.
    ExecuteMatrix {
        /// Expanded execute branches in chain order.
        branches: Vec<AnalyzedExecuteBranch>,
        /// Generated block function name.
        function: String,
    },
    /// Spawn an async function as a new task and store its handle in a local slot.
    Spawn {
        /// Local slot receiving the `Task<T>` handle.
        slot: u32,
        /// Callee canonical name.
        function: String,
        /// Target namespace; empty means the owning program's namespace.
        namespace: String,
        /// Public output name of the callee when the callee is public.
        public_name: Option<String>,
        /// Checked arguments in source order.
        arguments: Vec<AnalyzedValueExpr>,
        /// Declared return type of the spawned async function.
        return_type: Option<CheckedType>,
    },
    /// Request cooperative cancellation of a task handle.
    TaskCancel {
        /// Task handle expression.
        task: AnalyzedIntExpr,
    },
    /// Spawn a runtime position anchor at compile-time coordinates.
    AnchorSpawn {
        /// Anchor slot.
        slot: u32,
        /// Compile-time coordinates.
        position: [i32; 3],
    },
    /// Destroy a runtime position anchor.
    AnchorDestroy {
        /// Anchor slot.
        slot: u32,
    },
    /// Declare and initialize a runtime integer local.
    Let {
        /// Local slot index.
        slot: u32,
        /// Runtime integer initializer.
        value: AnalyzedIntExpr,
    },
    /// Assign a runtime integer local.
    Assign {
        /// Local slot index.
        slot: u32,
        /// Runtime integer value.
        value: AnalyzedIntExpr,
    },
    /// Declare and initialize an aggregate runtime local.
    LetValue {
        /// Local slot index.
        slot: u32,
        /// Runtime aggregate value.
        value: AnalyzedValueExpr,
    },
    /// Assign a runtime aggregate local.
    AssignValue {
        /// Local slot index.
        slot: u32,
        /// Runtime aggregate value.
        value: AnalyzedValueExpr,
    },
    /// Write one field below a runtime aggregate local.
    SetField {
        /// Local slot index.
        slot: u32,
        /// Field path below the local.
        fields: Vec<String>,
        /// Runtime field value.
        value: AnalyzedValueExpr,
    },
    /// Write one indexed element below a runtime array field or local.
    SetIndex {
        /// Local slot index.
        slot: u32,
        /// Field path below the local selecting the array field.
        fields: Vec<String>,
        /// Runtime integer element index.
        index: AnalyzedIntExpr,
        /// Runtime element value.
        value: AnalyzedValueExpr,
    },
    /// Initialize one generated loop counter.
    ResetLoopCounter {
        /// Counter slot.
        slot: u32,
        /// Initial remaining iterations.
        limit: u32,
    },
    /// Decrement one generated loop counter after a loop body completes.
    DecrementLoopCounter {
        /// Counter slot.
        slot: u32,
    },
}

/// Destination slot receiving an awaited result.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AwaitResult {
    /// Local slot receiving the result.
    pub slot: u32,
    /// Declared result type.
    pub ty: CheckedType,
}

/// How a basic block ends.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Terminator {
    /// Suspend for `ticks` and resume at block `next`.
    Suspend {
        /// Tick count in `1..=1_000_000`.
        ticks: u32,
        /// Resume block index.
        next: usize,
    },
    /// Suspend until a runtime condition first becomes true in a scheduler round.
    WaitUntil {
        /// Condition re-evaluated each tick by the scheduler.
        condition: AnalyzedCondition,
        /// Resume block index.
        next: usize,
        /// Unique wait-site identifier within the function.
        site: u32,
    },
    /// Directly await an async function call in the current task chain.
    AwaitCall {
        /// Callee canonical name.
        function: String,
        /// Target namespace; empty means the owning program's namespace.
        namespace: String,
        /// Public output name of the callee when the callee is public.
        public_name: Option<String>,
        /// Checked arguments in source order.
        arguments: Vec<AnalyzedValueExpr>,
        /// Optional destination slot for the awaited result.
        result: Option<AwaitResult>,
        /// Continuation block after the awaited call completes.
        next: usize,
    },
    /// Suspend until a `Task<T>` handle completes.
    AwaitTask {
        /// Task handle expression.
        task: AnalyzedIntExpr,
        /// Optional destination slot for the task result.
        result: Option<AwaitResult>,
        /// Continuation block after the task completes.
        next: usize,
    },
    /// Continue at another block in the same function.
    Jump {
        /// Target block index.
        target: usize,
    },
    /// Choose one of two blocks using a runtime condition.
    Branch {
        /// Condition to test.
        condition: AnalyzedCondition,
        /// Target when the condition is true.
        then_block: usize,
        /// Target when the condition is false.
        else_block: usize,
    },
    /// Check one loop condition and its remaining-iteration counter.
    LoopBranch {
        /// Loop condition.
        condition: AnalyzedCondition,
        /// Block entered for a true iteration.
        body_block: usize,
        /// Block entered when the condition is false or the budget is exhausted.
        exit_block: usize,
        /// Slot holding the remaining-iteration count.
        remaining_slot: u32,
        /// Hidden slot recording that the loop exit block has already run.
        exit_slot: u32,
    },
    /// Return a runtime value from a function.
    ReturnValue {
        /// Value written to the function result location.
        value: AnalyzedValueExpr,
    },
    /// Finish the program.
    #[default]
    Return,
}

/// A broken structural invariant in an IR program.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ValidationError {
    /// Block involved in the failure.
    pub block: usize,
    /// Human-readable explanation.
    pub message: String,
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "IR block {}: {}", self.block, self.message)
    }
}

impl std::error::Error for ValidationError {}

/// Lowers an analyzed program into one block graph per function.
#[must_use]
pub fn lower(analyzed: &AnalyzedProgram) -> Program {
    Program {
        namespace: analyzed.namespace.clone(),
        functions: analyzed.functions.iter().map(lower_function).collect(),
        hooks: analyzed
            .hooks
            .iter()
            .map(|hook| lower_hook(hook, &analyzed.namespace))
            .collect(),
        entity_score_keys: analyzed.entity_score_keys.clone(),
        location_score_keys: analyzed.location_score_keys.clone(),
        global_score_keys: analyzed.global_score_keys.clone(),
        predicate_conditions: analyzed.predicate_conditions.clone(),
        structs: analyzed.structs.clone(),
    }
}

fn lower_hook(analyzed: &AnalyzedHook, namespace: &str) -> Hook {
    let mut builder = BlockBuilder::new(analyzed.local_count, namespace.to_owned());
    let (current, terminated) = builder.lower_statements(&analyzed.body, 0);
    if !terminated {
        builder.blocks[current].terminator = Terminator::Return;
    }
    let local_count = builder.next_slot;
    let mut local_types = analyzed.local_types.clone();
    local_types.resize(usize::try_from(local_count).unwrap_or(0), CheckedType::Int);
    Hook {
        event: analyzed.event.clone(),
        period: analyzed.period,
        block_filter: analyzed.block_filter.clone(),
        dimension_filter: analyzed.dimension_filter.clone(),
        stat: analyzed.stat.clone(),
        payloads: analyzed.payloads.clone(),
        states: analyzed
            .states
            .iter()
            .map(|state| HookState {
                slot: state.slot,
                initial: state.initial,
            })
            .collect(),
        function: Function {
            name: analyzed.function_name.clone(),
            public_name: None,
            overload_group: None,
            public: false,
            local_count,
            parameter_count: 0,
            parameter_types: Vec::new(),
            anchor_count: analyzed.anchor_count,
            return_type: None,
            local_types,
            is_async: false,
            blocks: builder.blocks,
        },
    }
}

fn lower_function(analyzed: &AnalyzedFunction) -> Function {
    let mut builder = BlockBuilder::new(analyzed.local_count, analyzed.namespace.clone());
    let (current, terminated) = builder.lower_statements(&analyzed.statements, 0);
    if !terminated {
        builder.blocks[current].terminator = Terminator::Return;
    }
    let local_count = builder.next_slot;
    let mut local_types = analyzed.local_types.clone();
    local_types.resize(usize::try_from(local_count).unwrap_or(0), CheckedType::Int);
    let overload_group = analyzed
        .name
        .split_once(".__bs_ov_")
        .map(|(group, _)| group.to_owned());
    Function {
        name: analyzed.name.clone(),
        public_name: analyzed.public_name.clone(),
        overload_group,
        public: analyzed.public,
        local_count,
        parameter_count: analyzed.parameter_count,
        parameter_types: analyzed.parameter_types.clone(),
        anchor_count: analyzed.anchor_count,
        return_type: analyzed.return_type.clone(),
        local_types,
        is_async: analyzed.is_async,
        blocks: builder.blocks,
    }
}

struct BlockBuilder {
    blocks: Vec<Block>,
    next_slot: u32,
    next_wait_site: u32,
    namespace: String,
}

impl BlockBuilder {
    fn new(next_slot: u32, namespace: String) -> Self {
        Self {
            blocks: vec![Block::default()],
            next_slot,
            next_wait_site: 0,
            namespace,
        }
    }

    fn new_block(&mut self) -> usize {
        let index = self.blocks.len();
        self.blocks.push(Block::default());
        index
    }

    #[allow(clippy::too_many_lines)]
    fn lower_statements(
        &mut self,
        statements: &[AnalyzedStmt],
        mut current: usize,
    ) -> (usize, bool) {
        let mut terminated = false;
        for statement in statements {
            match statement {
                AnalyzedStmt::Tellraw { selector, text, .. } => {
                    self.blocks[current].operations.push(Operation::Tellraw {
                        selector: selector.clone(),
                        text: text.clone(),
                    });
                }
                AnalyzedStmt::TellrawParts {
                    selector, parts, ..
                } => {
                    let operation = Operation::TellrawParts {
                        selector: selector.clone(),
                        parts: parts.clone(),
                    };
                    self.blocks[current].operations.push(operation);
                }
                AnalyzedStmt::Raw { command, .. }
                | AnalyzedStmt::VanillaCommand { command, .. } => {
                    self.blocks[current].operations.push(Operation::Raw {
                        command: command.clone(),
                    });
                }
                AnalyzedStmt::Proc { text, .. } => {
                    self.blocks[current]
                        .operations
                        .push(Operation::Proc { text: text.clone() });
                }
                AnalyzedStmt::FillRelative {
                    from, to, block, ..
                } => {
                    self.blocks[current]
                        .operations
                        .push(Operation::FillRelative {
                            from: *from,
                            to: *to,
                            block: block.clone(),
                        });
                }
                AnalyzedStmt::Translate { offset, .. } => {
                    self.blocks[current]
                        .operations
                        .push(Operation::Translate { offset: *offset });
                }
                AnalyzedStmt::SetLocationScore { key, value, .. } => {
                    self.blocks[current]
                        .operations
                        .push(Operation::SetLocationScore {
                            key: key.clone(),
                            value: value.clone(),
                        });
                }
                AnalyzedStmt::SetEntityScore { key, value, .. } => {
                    self.blocks[current]
                        .operations
                        .push(Operation::SetEntityScore {
                            key: key.clone(),
                            value: value.clone(),
                        });
                }
                AnalyzedStmt::SetGlobalScore { key, value, .. } => {
                    self.blocks[current]
                        .operations
                        .push(Operation::SetGlobalScore {
                            key: key.clone(),
                            value: value.clone(),
                        });
                }
                AnalyzedStmt::Actionbar {
                    selector, parts, ..
                } => {
                    self.blocks[current].operations.push(Operation::Actionbar {
                        selector: selector.clone(),
                        parts: parts.clone(),
                    });
                }
                AnalyzedStmt::PlaySound {
                    selector,
                    sound,
                    source,
                    volume,
                    pitch,
                    ..
                } => {
                    self.blocks[current].operations.push(Operation::PlaySound {
                        selector: selector.clone(),
                        sound: sound.clone(),
                        source: source.clone(),
                        volume: *volume,
                        pitch: *pitch,
                    });
                }
                AnalyzedStmt::Call {
                    function,
                    namespace,
                    public_name,
                    arguments,
                    ..
                } => {
                    self.blocks[current].operations.push(Operation::Call {
                        function: function.clone(),
                        namespace: if *namespace == self.namespace {
                            String::new()
                        } else {
                            namespace.clone()
                        },
                        public_name: public_name.clone(),
                        arguments: arguments.clone(),
                    });
                }
                AnalyzedStmt::Spawn {
                    slot,
                    function,
                    namespace,
                    public_name,
                    arguments,
                    return_type,
                    ..
                } => {
                    self.blocks[current].operations.push(Operation::Spawn {
                        slot: *slot,
                        function: function.clone(),
                        namespace: if *namespace == self.namespace {
                            String::new()
                        } else {
                            namespace.clone()
                        },
                        public_name: public_name.clone(),
                        arguments: arguments.clone(),
                        return_type: return_type.clone(),
                    });
                }
                AnalyzedStmt::TaskCancel { task, .. } => {
                    self.blocks[current]
                        .operations
                        .push(Operation::TaskCancel { task: task.clone() });
                }
                AnalyzedStmt::Execute {
                    selector,
                    position,
                    dimension,
                    at_anchor,
                    at_selector,
                    function,
                    at_nearest,
                    at_each_block,
                    at_target_block,
                    ..
                } => {
                    if let Some(target) = at_nearest {
                        self.blocks[current]
                            .operations
                            .push(Operation::ExecuteAtNearestBlock {
                                block: target.block.clone(),
                                radius: target.radius,
                                function: function.clone(),
                            });
                    } else if let Some(target) = at_each_block {
                        self.blocks[current]
                            .operations
                            .push(Operation::ExecuteAtEachBlock {
                                block: target.block.clone(),
                                radius: target.radius,
                                function: function.clone(),
                            });
                    } else if let Some(target) = at_target_block {
                        self.blocks[current]
                            .operations
                            .push(Operation::ExecuteAtTargetBlock {
                                block: target.block.clone(),
                                function: function.clone(),
                            });
                    } else {
                        self.blocks[current]
                            .operations
                            .push(Operation::ExecuteBlock {
                                selector: selector.clone(),
                                position: *position,
                                dimension: dimension.clone(),
                                at_anchor: *at_anchor,
                                at_selector: at_selector.clone(),
                                function: function.clone(),
                            });
                    }
                }
                AnalyzedStmt::ExecuteMatrix {
                    branches, function, ..
                } => {
                    self.blocks[current]
                        .operations
                        .push(Operation::ExecuteMatrix {
                            branches: branches.clone(),
                            function: function.clone(),
                        });
                }
                AnalyzedStmt::AnchorSpawn { slot, position, .. } => {
                    self.blocks[current]
                        .operations
                        .push(Operation::AnchorSpawn {
                            slot: *slot,
                            position: *position,
                        });
                }
                AnalyzedStmt::AnchorDestroy { slot, .. } => {
                    self.blocks[current]
                        .operations
                        .push(Operation::AnchorDestroy { slot: *slot });
                }
                AnalyzedStmt::Let { slot, value, .. } => {
                    self.blocks[current].operations.push(Operation::Let {
                        slot: *slot,
                        value: value.clone(),
                    });
                }
                AnalyzedStmt::Assign { slot, value, .. } => {
                    self.blocks[current].operations.push(Operation::Assign {
                        slot: *slot,
                        value: value.clone(),
                    });
                }
                AnalyzedStmt::LetValue { slot, value, .. } => {
                    self.blocks[current].operations.push(Operation::LetValue {
                        slot: *slot,
                        value: value.clone(),
                    });
                }
                AnalyzedStmt::AssignValue { slot, value, .. } => {
                    self.blocks[current]
                        .operations
                        .push(Operation::AssignValue {
                            slot: *slot,
                            value: value.clone(),
                        });
                }
                AnalyzedStmt::SetField {
                    slot,
                    fields,
                    value,
                    ..
                } => {
                    self.blocks[current].operations.push(Operation::SetField {
                        slot: *slot,
                        fields: fields.clone(),
                        value: value.clone(),
                    });
                }
                AnalyzedStmt::SetIndex {
                    slot,
                    fields,
                    index,
                    value,
                    ..
                } => {
                    self.blocks[current].operations.push(Operation::SetIndex {
                        slot: *slot,
                        fields: fields.clone(),
                        index: index.clone(),
                        value: value.clone(),
                    });
                }
                AnalyzedStmt::Wait { ticks, .. } => {
                    let next = self.new_block();
                    self.blocks[current].terminator = Terminator::Suspend {
                        ticks: *ticks,
                        next,
                    };
                    current = next;
                }
                AnalyzedStmt::WaitUntil { condition, .. } => {
                    let next = self.new_block();
                    let site = self.next_wait_site;
                    self.next_wait_site += 1;
                    self.blocks[current].terminator = Terminator::WaitUntil {
                        condition: condition.clone(),
                        next,
                        site,
                    };
                    current = next;
                }
                AnalyzedStmt::AwaitCall {
                    function,
                    namespace,
                    public_name,
                    arguments,
                    result,
                    ..
                } => {
                    let next = self.new_block();
                    self.blocks[current].terminator = Terminator::AwaitCall {
                        function: function.clone(),
                        namespace: if *namespace == self.namespace {
                            String::new()
                        } else {
                            namespace.clone()
                        },
                        public_name: public_name.clone(),
                        arguments: arguments.clone(),
                        result: result.as_ref().map(|result| AwaitResult {
                            slot: result.slot,
                            ty: result.ty.clone(),
                        }),
                        next,
                    };
                    current = next;
                }
                AnalyzedStmt::AwaitTask { task, result, .. } => {
                    let next = self.new_block();
                    self.blocks[current].terminator = Terminator::AwaitTask {
                        task: task.clone(),
                        result: result.as_ref().map(|result| AwaitResult {
                            slot: result.slot,
                            ty: result.ty.clone(),
                        }),
                        next,
                    };
                    current = next;
                }
                AnalyzedStmt::If {
                    condition,
                    then_branch,
                    else_branch,
                    ..
                } => {
                    let (next, branch_terminated) =
                        self.lower_if(condition, then_branch, else_branch, current);
                    current = next;
                    if branch_terminated {
                        terminated = true;
                        break;
                    }
                }
                AnalyzedStmt::While {
                    condition, body, ..
                } => current = self.lower_while(condition, body, current),
                AnalyzedStmt::Return { value, .. } => {
                    self.blocks[current].terminator =
                        value.as_ref().map_or(Terminator::Return, |value| {
                            Terminator::ReturnValue {
                                value: value.clone(),
                            }
                        });
                    terminated = true;
                    break;
                }
            }
        }
        (current, terminated)
    }

    fn lower_if(
        &mut self,
        condition: &AnalyzedCondition,
        then_branch: &[AnalyzedStmt],
        else_branch: &[AnalyzedStmt],
        current: usize,
    ) -> (usize, bool) {
        let then_block = self.new_block();
        let else_block = self.new_block();
        let merge_block = self.new_block();
        self.blocks[current].terminator = Terminator::Branch {
            condition: condition.clone(),
            then_block,
            else_block,
        };
        let (then_end, then_terminated) = self.lower_statements(then_branch, then_block);
        if !then_terminated {
            self.blocks[then_end].terminator = Terminator::Jump {
                target: merge_block,
            };
        }
        let (else_end, else_terminated) = self.lower_statements(else_branch, else_block);
        if !else_terminated {
            self.blocks[else_end].terminator = Terminator::Jump {
                target: merge_block,
            };
        }
        (merge_block, then_terminated && else_terminated)
    }

    fn lower_while(
        &mut self,
        condition: &AnalyzedCondition,
        body: &[AnalyzedStmt],
        current: usize,
    ) -> usize {
        let slot = self.next_slot;
        self.next_slot += 1;
        let exit_slot = self.next_slot;
        self.next_slot += 1;
        let condition_block = self.new_block();
        let body_block = self.new_block();
        let exit_block = self.new_block();
        self.blocks[current]
            .operations
            .push(Operation::ResetLoopCounter {
                slot,
                limit: DEFAULT_WHILE_LIMIT,
            });
        self.blocks[current].operations.push(Operation::Let {
            slot: exit_slot,
            value: AnalyzedIntExpr::Literal(0),
        });
        self.blocks[current].terminator = Terminator::Jump {
            target: condition_block,
        };
        self.blocks[condition_block].terminator = Terminator::LoopBranch {
            condition: condition.clone(),
            body_block,
            exit_block,
            remaining_slot: slot,
            exit_slot,
        };
        let (body_end, body_terminated) = self.lower_statements(body, body_block);
        if !body_terminated {
            self.blocks[body_end]
                .operations
                .push(Operation::DecrementLoopCounter { slot });
            self.blocks[body_end].terminator = Terminator::Jump {
                target: condition_block,
            };
        }
        exit_block
    }
}

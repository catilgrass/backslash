//! Name resolution, type checks, and compile-time evaluation for v0.1.

use crate::TEMPLATE_FUNCTION_PREFIX;
use crate::ast::{
    AssignStmt, AwaitStmt, Block, CallArg, CallArgValue, CallStmt, CompareOp, Condition, ConstDecl,
    ConstExpr, ExecuteClause, ExecuteStmt, FnDecl, HookDecl, IfStmt, ImplDecl, IntExpr, IntOp,
    LetStmt, LetTextStmt, Name, NbtExpr, ParamType, Path, PredicateExpr, ProcStmt, Program,
    RawBlock, RawBlockItem, RawCommand, RawCommandPart, ReturnStmt, SelectExpr, SelectorOperand,
    SelectorValue, SpawnStmt, StateDecl, Stmt, StructDecl, StructFieldInit, TextExpr, TextOperand,
    TraitDecl, TypeParamDecl, TypeRef, ValueExpr, ValueType, WhileStmt,
};
use crate::commands;
use crate::diagnostic::{Diagnostic, codes};
use crate::nbt::{NbtKind, NbtValue};
use crate::span::Span;
use mc_profile::{BackendProfile, BlockVocabulary, ProfileId, TextEncoding};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// A fully checked v0.1 program.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedProgram {
    /// Validated data-pack namespace.
    pub namespace: String,
    /// Functions in declaration order.
    pub functions: Vec<AnalyzedFunction>,
    /// Tick and event hook declarations in source order.
    pub hooks: Vec<AnalyzedHook>,
    /// Compiler-managed entity scoreboard keys used by the program.
    pub entity_score_keys: BTreeSet<String>,
    /// Compiler-managed position scoreboard keys used by the program.
    pub location_score_keys: BTreeSet<String>,
    /// Compiler-managed global scoreboard keys used by the program.
    pub global_score_keys: BTreeSet<String>,
    /// Inline vanilla predicate JSON definitions in first-use order.
    pub predicate_conditions: Vec<String>,
    /// Concrete struct declarations by canonical type name, with fields in
    /// declaration order. Generic instantiations are included under their
    /// instantiated canonical names.
    pub structs: BTreeMap<String, Vec<(String, CheckedType)>>,
}

impl AnalyzedProgram {
    /// Returns the required entry function.
    ///
    /// # Panics
    ///
    /// Panics only if called on an analyzed program without `fn main`, which
    /// semantic analysis rejects.
    #[must_use]
    pub fn main_function(&self) -> &AnalyzedFunction {
        // UNWRAP: semantic analysis rejects a program without fn main.
        self.functions
            .iter()
            .find(|function| function.name == "main")
            .expect("an analyzed program always has fn main")
    }
}

/// One checked event/tick hook.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedHook {
    /// Generated backend function name.
    pub function_name: String,
    /// Canonical event name.
    pub event: String,
    /// Effective tick period.
    pub period: u32,
    /// Optional compile-time block id filter on the trigger location.
    pub block_filter: Option<String>,
    /// Optional dimension transition filters for `player.changed_dimension`.
    pub dimension_filter: Option<AnalyzedDimensionFilter>,
    /// Statistic threshold watcher specification for `hook stat`.
    pub stat: Option<AnalyzedStatHook>,
    /// Named non-primary payload bindings and their local slots.
    pub payloads: Vec<AnalyzedHookPayloadSlot>,
    /// Persistent hook state declarations.
    pub states: Vec<AnalyzedState>,
    /// Hook body statements.
    pub body: Vec<AnalyzedStmt>,
    /// Total local slots including state slots.
    pub local_count: u32,
    /// Runtime types of all local slots in slot order.
    pub local_types: Vec<CheckedType>,
    /// Runtime anchor slots allocated by this hook.
    pub anchor_count: u32,
    /// Source span.
    pub span: Span,
}

/// Checked source and target dimension filters for a dimension change hook.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedDimensionFilter {
    /// Optional source dimension id.
    pub from: Option<String>,
    /// Optional target dimension id.
    pub to: Option<String>,
}

/// One named hook payload bound to a runtime integer local slot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedHookPayloadSlot {
    /// Payload field index in the hook binding list.
    pub index: usize,
    /// Local slot in the hook function.
    pub slot: u32,
}

/// A checked per-player vanilla statistic threshold hook.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedStatHook {
    /// Statistic resource location, such as `minecraft:tune_noteblock`.
    pub stat_id: String,
    /// Threshold which fires the body when a player first reaches it.
    pub threshold: i32,
    /// Whether observing the statistic below the threshold re-arms the hook.
    pub rearm: bool,
}

/// One persistent hook state slot and its initial value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedState {
    /// Local slot index.
    pub slot: u32,
    /// Initial Int value written on load.
    pub initial: i32,
    /// Source span.
    pub span: Span,
}

/// A checked nearest-block search target for an execute block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedNearestBlock {
    /// Block id to find.
    pub block: String,
    /// Search radius in blocks.
    pub radius: i32,
}

/// A checked view-ray target for an execute block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedTargetBlock {
    /// Block id to find along the current executor's view ray.
    pub block: String,
}

/// One checked branch produced by a compile-time execute matrix.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalyzedExecuteBranch {
    /// An execute block selector/position/dimension/at context.
    Block {
        /// Optional selector for `execute as`.
        selector: Option<String>,
        /// Optional coordinates for `execute positioned`.
        position: Option<[i32; 3]>,
        /// Optional dimension id for `execute in`.
        dimension: Option<String>,
        /// Optional local anchor slot for `execute at`.
        at_anchor: Option<u32>,
        /// Optional entity selector for `execute at`.
        at_selector: Option<String>,
    },
    /// A nearest-block search branch.
    AtNearestBlock {
        /// Block id or block tag to find.
        block: String,
        /// Search radius in blocks.
        radius: i32,
    },
    /// An all-block search branch.
    AtEachBlock {
        /// Block id or block tag to find.
        block: String,
        /// Search radius in blocks.
        radius: i32,
    },
    /// A view-ray search branch.
    AtTargetBlock {
        /// Block id or block tag to find.
        block: String,
    },
}

#[derive(Clone, Debug)]
enum ExecuteAxisValue {
    Selector(String),
    AtSelector(String),
    AtAnchor(u32),
    Position(usize, i32),
    Dimension(String),
    NearestBlock(String),
    NearestRadius(i32),
    EachBlock(String),
    EachRadius(i32),
    TargetBlock(String),
}

#[derive(Clone, Debug, Default)]
struct ExecuteCombinationFields {
    selector: Option<String>,
    position: [Option<i32>; 3],
    dimension: Option<String>,
    at_anchor: Option<u32>,
    at_selector: Option<String>,
    nearest_block: Option<String>,
    nearest_radius: Option<i32>,
    each_block: Option<String>,
    each_radius: Option<i32>,
    target_block: Option<String>,
}

impl ExecuteCombinationFields {
    fn from_values(values: &[ExecuteAxisValue]) -> Self {
        let mut fields = Self::default();
        for value in values {
            match value {
                ExecuteAxisValue::Selector(value) => fields.selector = Some(value.clone()),
                ExecuteAxisValue::AtSelector(value) => fields.at_selector = Some(value.clone()),
                ExecuteAxisValue::AtAnchor(slot) => fields.at_anchor = Some(*slot),
                ExecuteAxisValue::Position(index, value) => {
                    fields.position[*index] = Some(*value);
                }
                ExecuteAxisValue::Dimension(value) => fields.dimension = Some(value.clone()),
                ExecuteAxisValue::NearestBlock(value) => fields.nearest_block = Some(value.clone()),
                ExecuteAxisValue::NearestRadius(value) => fields.nearest_radius = Some(*value),
                ExecuteAxisValue::EachBlock(value) => fields.each_block = Some(value.clone()),
                ExecuteAxisValue::EachRadius(value) => fields.each_radius = Some(*value),
                ExecuteAxisValue::TargetBlock(value) => fields.target_block = Some(value.clone()),
            }
        }
        fields
    }

    fn position(&self) -> Option<[i32; 3]> {
        Some([self.position[0]?, self.position[1]?, self.position[2]?])
    }

    fn branch(&self) -> Option<AnalyzedExecuteBranch> {
        if self.nearest_block.is_some() || self.nearest_radius.is_some() {
            return Some(AnalyzedExecuteBranch::AtNearestBlock {
                block: self.nearest_block.clone()?,
                radius: self.nearest_radius?,
            });
        }
        if self.each_block.is_some() || self.each_radius.is_some() {
            return Some(AnalyzedExecuteBranch::AtEachBlock {
                block: self.each_block.clone()?,
                radius: self.each_radius?,
            });
        }
        if let Some(block) = &self.target_block {
            return Some(AnalyzedExecuteBranch::AtTargetBlock {
                block: block.clone(),
            });
        }
        Some(AnalyzedExecuteBranch::Block {
            selector: self.selector.clone(),
            position: self.position(),
            dimension: self.dimension.clone(),
            at_anchor: self.at_anchor,
            at_selector: self.at_selector.clone(),
        })
    }
}

fn execute_axis_product(axes: &[Vec<ExecuteAxisValue>]) -> Vec<Vec<ExecuteAxisValue>> {
    let mut combinations = vec![Vec::new()];
    for axis in axes {
        let mut next = Vec::with_capacity(combinations.len().saturating_mul(axis.len()));
        for combination in &combinations {
            for value in axis {
                let mut extended = combination.clone();
                extended.push(value.clone());
                next.push(extended);
            }
        }
        combinations = next;
    }
    combinations
}

/// One checked function and its compile-time choices.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedFunction {
    /// Function name, without the namespace prefix.
    pub name: String,
    /// Namespace that owns this function's generated file and static frame.
    pub namespace: String,
    /// Source-level public name when it differs from the canonical name.
    pub public_name: Option<String>,
    /// Whether the function is exported at `namespace:name`.
    pub public: bool,
    /// Whether this is an explicit `async fn`.
    pub is_async: bool,
    /// Statements in source order.
    pub statements: Vec<AnalyzedStmt>,
    /// Number of runtime local slots allocated for this function.
    pub local_count: u32,
    /// Number of leading local slots that are function parameters.
    pub parameter_count: u32,
    /// Runtime types of the leading parameter local slots in source order.
    pub parameter_types: Vec<CheckedType>,
    /// Runtime types of all local slots in slot order.
    pub local_types: Vec<CheckedType>,
    /// Number of runtime anchor slots allocated for this function.
    pub anchor_count: u32,
    /// Runtime return type, or `None` for a function without a return value.
    pub return_type: Option<CheckedType>,
    /// Span of the declaration.
    pub span: Span,
}

/// A checked statement with compile-time choices resolved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalyzedStmt {
    /// `tellraw <selector> <json text>;`
    Tellraw {
        /// Selector literal without arguments.
        selector: String,
        /// Decoded plain text.
        text: String,
        /// Source span.
        span: Span,
    },
    /// `tellraw <selector> <text parts with runtime score components>;`
    TellrawParts {
        /// Selector literal without arguments.
        selector: String,
        /// Ordered text and scoreboard-value components.
        parts: Vec<AnalyzedTextPart>,
        /// Source span.
        span: Span,
    },
    /// Verbatim single-line Minecraft command.
    Raw {
        /// Trimmed command text.
        command: String,
        /// Source span.
        span: Span,
    },
    /// Literal backend text injected at the current function position.
    Proc {
        /// Decoded backend text.
        text: String,
        /// Source span.
        span: Span,
    },
    /// A validated call to a generated vanilla command wrapper.
    VanillaCommand {
        /// Single command line without leading slash or newlines.
        command: String,
        /// Source span.
        span: Span,
    },
    /// Fill or clear a relative block region around the current entity.
    FillRelative {
        /// First corner offsets.
        from: [i32; 3],
        /// Second corner offsets.
        to: [i32; 3],
        /// Block state to place.
        block: String,
        /// Source span.
        span: Span,
    },
    /// Translate the current entity relative to the execution position.
    Translate {
        /// Relative offsets in blocks.
        offset: [i32; 3],
        /// Source span.
        span: Span,
    },
    /// Write a persistent integer value keyed by the current execution position.
    SetLocationScore {
        /// Compiler-managed score key.
        key: String,
        /// Runtime integer value.
        value: AnalyzedIntExpr,
        /// Source span.
        span: Span,
    },
    /// Write a compiler-managed entity scoreboard value.
    SetEntityScore {
        /// Compiler-managed score key.
        key: String,
        /// Runtime integer value.
        value: AnalyzedIntExpr,
        /// Source span.
        span: Span,
    },
    /// Write a compiler-managed global scoreboard value.
    SetGlobalScore {
        /// Compiler-managed score key.
        key: String,
        /// Runtime integer value.
        value: AnalyzedIntExpr,
        /// Source span.
        span: Span,
    },
    /// Send an actionbar message.
    Actionbar {
        /// Resolved selector.
        selector: String,
        /// Ordered text and scoreboard-value components.
        parts: Vec<AnalyzedTextPart>,
        /// Source span.
        span: Span,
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
        /// Source span.
        span: Span,
    },
    /// Suspend the main coroutine for a compile-time number of ticks.
    Wait {
        /// Tick count in `1..=1_000_000`.
        ticks: u32,
        /// Source span.
        span: Span,
    },
    /// Wait until a runtime `Bool` condition first becomes true.
    WaitUntil {
        /// Condition re-evaluated each tick in the scheduler stage.
        condition: AnalyzedCondition,
        /// Source span.
        span: Span,
    },
    /// Directly await an async function call in the current task chain.
    AwaitCall {
        /// Callee function name.
        function: String,
        /// Namespace that owns the callee.
        namespace: String,
        /// Public output name of the callee when the callee is public.
        public_name: Option<String>,
        /// Checked arguments in source order.
        arguments: Vec<AnalyzedValueExpr>,
        /// Optional local slot receiving the result.
        result: Option<AnalyzedAwaitResult>,
        /// Source span.
        span: Span,
    },
    /// Await a `Task<T>` handle.
    AwaitTask {
        /// Task handle expression.
        task: AnalyzedIntExpr,
        /// Optional local slot receiving the result.
        result: Option<AnalyzedAwaitResult>,
        /// Source span.
        span: Span,
    },
    /// Start an async function as a new task.
    Spawn {
        /// Local slot receiving the task handle.
        slot: u32,
        /// Callee function name.
        function: String,
        /// Namespace that owns the callee.
        namespace: String,
        /// Public output name of the callee when the callee is public.
        public_name: Option<String>,
        /// Checked arguments in source order.
        arguments: Vec<AnalyzedValueExpr>,
        /// Declared return type of the spawned async function.
        return_type: Option<CheckedType>,
        /// Source span.
        span: Span,
    },
    /// Request cooperative cancellation of a task handle.
    TaskCancel {
        /// Task handle expression.
        task: AnalyzedIntExpr,
        /// Source span.
        span: Span,
    },
    /// Call another function with runtime value arguments.
    Call {
        /// Callee function name.
        function: String,
        /// Namespace that owns the callee's static frame and function file.
        namespace: String,
        /// Public output name of the callee when the callee is public.
        public_name: Option<String>,
        /// Checked arguments in source order.
        arguments: Vec<AnalyzedValueExpr>,
        /// Source span.
        span: Span,
    },
    /// Declare and initialize a runtime integer local.
    Let {
        /// Local slot index within the function.
        slot: u32,
        /// Runtime integer initializer.
        value: AnalyzedIntExpr,
        /// Source span.
        span: Span,
    },
    /// Assign to a declared runtime integer local.
    Assign {
        /// Local slot index within the function.
        slot: u32,
        /// Runtime integer value.
        value: AnalyzedIntExpr,
        /// Source span.
        span: Span,
    },
    /// Declare and initialize an aggregate runtime local.
    LetValue {
        /// Local slot index within the function.
        slot: u32,
        /// Runtime value.
        value: AnalyzedValueExpr,
        /// Source span.
        span: Span,
    },
    /// Assign to a declared aggregate runtime local.
    AssignValue {
        /// Local slot index within the function.
        slot: u32,
        /// Runtime value.
        value: AnalyzedValueExpr,
        /// Source span.
        span: Span,
    },
    /// Assign one field below a declared aggregate local.
    SetField {
        /// Local slot index within the function.
        slot: u32,
        /// Field path below the local.
        fields: Vec<String>,
        /// Runtime field value.
        value: AnalyzedValueExpr,
        /// Source span.
        span: Span,
    },
    /// Assign one indexed array element below a declared aggregate local.
    SetIndex {
        /// Local slot index within the function.
        slot: u32,
        /// Field path below the local selecting the array field.
        fields: Vec<String>,
        /// Runtime integer element index.
        index: AnalyzedIntExpr,
        /// Runtime element value.
        value: AnalyzedValueExpr,
        /// Source span.
        span: Span,
    },
    /// A conditional branch executed inside the current function.
    If {
        /// Checked condition.
        condition: AnalyzedCondition,
        /// Statements executed on the true path.
        then_branch: Vec<Self>,
        /// Statements executed on the false path.
        else_branch: Vec<Self>,
        /// Source span.
        span: Span,
    },
    /// A bounded conditional loop.
    While {
        /// Checked loop condition.
        condition: AnalyzedCondition,
        /// Loop body statements.
        body: Vec<Self>,
        /// Source span.
        span: Span,
    },
    /// Return from the current function, optionally with a value.
    Return {
        /// Checked return expression, absent for `return;`.
        value: Option<AnalyzedValueExpr>,
        /// Source span.
        span: Span,
    },
    /// Invoke a separately generated execute-context block function.
    Execute {
        /// Optional selector for `execute as`.
        selector: Option<String>,
        /// Optional compile-time coordinates for `execute positioned`.
        position: Option<[i32; 3]>,
        /// Optional compile-time dimension id for `execute in`.
        dimension: Option<String>,
        /// Optional local anchor slot for `execute at`.
        at_anchor: Option<u32>,
        /// Optional entity selector for `execute at`.
        at_selector: Option<String>,
        /// Optional nearest-block search target for `execute at nearest_block(...)`.
        at_nearest: Option<AnalyzedNearestBlock>,
        /// Optional all-block search target for `execute at each_block(...)`.
        at_each_block: Option<AnalyzedNearestBlock>,
        /// Optional view-ray search target for `execute at target_block(...)`.
        at_target_block: Option<AnalyzedTargetBlock>,
        /// Generated block function name.
        function: String,
        /// Source span.
        span: Span,
    },
    /// Invoke a separately generated execute-context block function once for
    /// each compile-time matrix expansion branch.
    ExecuteMatrix {
        /// Expanded branches in deterministic chain order.
        branches: Vec<AnalyzedExecuteBranch>,
        /// Generated block function name.
        function: String,
        /// Source span.
        span: Span,
    },
    /// Spawn a runtime position anchor at compile-time coordinates.
    AnchorSpawn {
        /// Anchor slot within the function.
        slot: u32,
        /// Compile-time coordinates.
        position: [i32; 3],
        /// Source span.
        span: Span,
    },
    /// Destroy a runtime position anchor.
    AnchorDestroy {
        /// Anchor slot within the function.
        slot: u32,
        /// Source span.
        span: Span,
    },
}

impl AnalyzedStmt {
    /// Returns the source span of the statement.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Tellraw { span, .. }
            | Self::TellrawParts { span, .. }
            | Self::Raw { span, .. }
            | Self::Proc { span, .. }
            | Self::VanillaCommand { span, .. }
            | Self::FillRelative { span, .. }
            | Self::Translate { span, .. }
            | Self::SetLocationScore { span, .. }
            | Self::SetEntityScore { span, .. }
            | Self::SetGlobalScore { span, .. }
            | Self::Actionbar { span, .. }
            | Self::PlaySound { span, .. }
            | Self::Wait { span, .. }
            | Self::WaitUntil { span, .. }
            | Self::AwaitCall { span, .. }
            | Self::AwaitTask { span, .. }
            | Self::Spawn { span, .. }
            | Self::TaskCancel { span, .. }
            | Self::Call { span, .. }
            | Self::Let { span, .. }
            | Self::Assign { span, .. }
            | Self::LetValue { span, .. }
            | Self::AssignValue { span, .. }
            | Self::SetField { span, .. }
            | Self::SetIndex { span, .. }
            | Self::If { span, .. }
            | Self::While { span, .. }
            | Self::Return { span, .. }
            | Self::Execute { span, .. }
            | Self::ExecuteMatrix { span, .. }
            | Self::AnchorSpawn { span, .. }
            | Self::AnchorDestroy { span, .. } => *span,
        }
    }
}

/// Result slot written by an awaited operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedAwaitResult {
    /// Local slot receiving the result.
    pub slot: u32,
    /// Result value type.
    pub ty: CheckedType,
}

/// One component of a runtime mixed `tellraw` message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalyzedTextPart {
    /// Constant text rendered as `{"text":...}`.
    Text(String),
    /// Runtime integer snapshot rendered as a scoreboard text component.
    Score(AnalyzedIntExpr),
    /// Runtime entity NBT string rendered as an NBT text component.
    EntityNbtText {
        /// NBT path in the current execution entity.
        path: String,
    },
}

/// One checked runtime value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalyzedValueExpr {
    /// A scalar value.
    Scalar(AnalyzedIntExpr),
    /// An aggregate struct value.
    Struct(AnalyzedStructExpr),
    /// An aggregate array value.
    Array(AnalyzedArrayExpr),
}

/// One checked aggregate struct value expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalyzedStructExpr {
    /// An aggregate local slot.
    Local(u32),
    /// A field of another struct value.
    Field {
        /// Struct value whose field is selected.
        base: Box<Self>,
        /// Selected field name.
        field: String,
    },
    /// A struct element read from an array.
    ArrayElement {
        /// Array value being indexed.
        base: Box<AnalyzedArrayExpr>,
        /// Runtime integer index.
        index: Box<AnalyzedIntExpr>,
    },
    /// A function call returning a struct value.
    Call {
        /// Callee function name.
        function: String,
        /// Namespace that owns the callee's static frame and function file.
        namespace: String,
        /// Public output name of the callee when the callee is public.
        public_name: Option<String>,
        /// Checked arguments in source order.
        arguments: Vec<AnalyzedValueExpr>,
        /// Source span of the call.
        span: Span,
    },
    /// A struct literal with fields in declaration order.
    Construct {
        /// Canonical struct type name.
        ty: String,
        /// Constructed fields in declaration order.
        fields: Vec<AnalyzedStructField>,
    },
}

/// One checked aggregate array value expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalyzedArrayExpr {
    /// An aggregate local slot holding an array.
    Local(u32),
    /// An array field of a struct value.
    Field {
        /// Struct value containing the field.
        base: Box<AnalyzedStructExpr>,
        /// Selected field name.
        field: String,
    },
    /// A nested array element read from an outer array.
    Index {
        /// Array value being indexed.
        base: Box<Self>,
        /// Runtime integer index.
        index: Box<AnalyzedIntExpr>,
    },
    /// A function call returning an array value.
    Call {
        /// Callee function name.
        function: String,
        /// Namespace that owns the callee's static frame and function file.
        namespace: String,
        /// Public output name of the callee when the callee is public.
        public_name: Option<String>,
        /// Checked arguments in source order.
        arguments: Vec<AnalyzedValueExpr>,
        /// Source span of the call.
        span: Span,
    },
    /// An array literal with elements in source order.
    Literal(Vec<AnalyzedValueExpr>),
    /// An array with one appended element.
    Push {
        /// Original array value.
        base: Box<Self>,
        /// Appended element value.
        value: Box<AnalyzedValueExpr>,
    },
    /// Two arrays concatenated in order.
    Concat {
        /// Left array value.
        left: Box<Self>,
        /// Right array value.
        right: Box<Self>,
    },
    /// An array without the element at the given index.
    Remove {
        /// Original array value.
        base: Box<Self>,
        /// Runtime integer index to remove.
        index: Box<AnalyzedIntExpr>,
    },
}

/// Compile-time description of how to compare an aggregate runtime value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalyzedCompareShape {
    /// A scalar value stored as one NBT integer.
    Scalar,
    /// A struct compared field by field in declaration order.
    Struct(Vec<(String, Self)>),
    /// A recursive struct declaration compared field by field.
    NamedStruct {
        /// Canonical struct type name.
        name: String,
        /// Fields compared in declaration order.
        fields: Vec<(String, Self)>,
    },
    /// A back-reference to a recursive struct declaration in the same shape.
    StructRef(String),
    /// An array compared by length and element order.
    Array(Box<Self>),
}

/// One field initializer of a checked struct construction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedStructField {
    /// Field name.
    pub name: String,
    /// Field value.
    pub value: AnalyzedValueExpr,
}

/// A checked conditional expression.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalyzedCondition {
    /// A compile-time constant condition.
    Bool(bool),
    /// A runtime integer comparison.
    Compare {
        /// Comparison operator.
        op: CompareOp,
        /// Left operand.
        left: AnalyzedIntExpr,
        /// Right operand.
        right: AnalyzedIntExpr,
    },
}

/// A checked runtime integer expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalyzedIntExpr {
    /// Compile-time constant folded to a literal.
    Literal(i32),
    /// A local runtime slot.
    Local(u32),
    /// The current primary player's vanilla health snapshot.
    PlayerHealth,
    /// The current primary player's vanilla Y-coordinate snapshot.
    PlayerY,
    /// Runtime integer NBT query for the current execution entity.
    EntityNbtInt {
        /// NBT path in the current entity.
        path: String,
    },
    /// Runtime integer NBT query for the block at the current execution position.
    BlockNbtInt {
        /// NBT path in the current block entity.
        path: String,
    },
    /// Runtime integer scoreboard value for the current execution entity.
    EntityScore {
        /// Compiler-managed score key.
        key: String,
    },
    /// Number of entities matched by a selector at the current context.
    EntityCount {
        /// Compiled selector.
        selector: String,
    },
    /// Whether the block at the current position matches a block predicate.
    BlockMatches {
        /// Block id with optional state properties.
        block: String,
    },
    /// Floor of one current execution-position coordinate.
    PositionInt {
        /// Coordinate axis index: 0 for x, 1 for y, 2 for z.
        axis: u8,
    },
    /// Persistent integer value keyed by the current execution position.
    LocationScore {
        /// Compiler-managed score key.
        key: String,
    },
    /// Persistent integer value independent of the execution entity and position.
    GlobalScore {
        /// Compiler-managed score key.
        key: String,
    },
    /// Runtime test of an inline vanilla data-pack predicate.
    PredicateMatches {
        /// Index into the program's generated predicate definitions.
        index: usize,
    },
    /// Current vanilla world game time in ticks.
    GameTime,
    /// Runtime numeric query for a game rule.
    GameRule {
        /// Game rule name.
        rule: String,
    },
    /// Wrapping unary minus.
    Neg(Box<Self>),
    /// Comparison producing `1` for true and `0` for false.
    Compare {
        /// Comparison operator.
        op: CompareOp,
        /// Left operand.
        left: Box<Self>,
        /// Right operand.
        right: Box<Self>,
    },
    /// Logical negation of a `Bool` value (`0` or `1`).
    Not(Box<Self>),
    /// Logical conjunction of two `Bool` values.
    And(Box<Self>, Box<Self>),
    /// Logical disjunction of two `Bool` values.
    Or(Box<Self>, Box<Self>),
    /// Runtime `Int` to unit-enum conversion with discriminant validation.
    EnumCast {
        /// Source integer expression.
        value: Box<Self>,
        /// Sorted valid discriminants of the target enum.
        discriminants: Vec<i32>,
    },
    /// Scalar field read from a struct value.
    StructField {
        /// Struct value containing the field.
        base: Box<AnalyzedStructExpr>,
        /// Scalar field name.
        field: String,
    },
    /// Structural equality comparison of two struct values.
    StructCompare {
        /// Left struct value.
        left: Box<AnalyzedStructExpr>,
        /// Right struct value.
        right: Box<AnalyzedStructExpr>,
        /// Flattened scalar field paths in declaration order.
        leaves: Vec<String>,
        /// Whether the comparison tests inequality.
        negated: bool,
    },
    /// Scalar element read from an array value.
    ArrayIndex {
        /// Array value being indexed.
        base: Box<AnalyzedArrayExpr>,
        /// Runtime integer index.
        index: Box<Self>,
    },
    /// Runtime length of an array value.
    ArrayLen {
        /// Array value whose length is read.
        base: Box<AnalyzedArrayExpr>,
    },
    /// Structural equality comparison of aggregate values containing arrays.
    ValueCompare {
        /// Left aggregate value.
        left: Box<AnalyzedValueExpr>,
        /// Right aggregate value.
        right: Box<AnalyzedValueExpr>,
        /// Compile-time comparison shape for the operand type.
        shape: AnalyzedCompareShape,
        /// Whether the comparison tests inequality.
        negated: bool,
    },
    /// Wrapping arithmetic or guarded floor division/remainder.
    Binary {
        /// Operator.
        op: IntOp,
        /// Left operand.
        left: Box<Self>,
        /// Right operand.
        right: Box<Self>,
    },
    /// Call another function returning a scalar value.
    Call {
        /// Callee function name.
        function: String,
        /// Namespace that owns the callee's static frame and function file.
        namespace: String,
        /// Public output name of the callee when the callee is public.
        public_name: Option<String>,
        /// Checked runtime arguments in source order.
        arguments: Vec<AnalyzedValueExpr>,
        /// Source span.
        span: Span,
    },
}

/// Result of semantic analysis.
#[derive(Clone, Debug, Default)]
pub struct AnalyzeOutput {
    /// Present only when there are no diagnostics.
    pub analyzed: Option<AnalyzedProgram>,
    /// Semantic errors in source order.
    pub diagnostics: Vec<Diagnostic>,
}

/// Standard-library imports applied per declaration of a linked source program.
///
/// A linked program normally has its file-level `use` declarations removed by
/// the module linker. The plan restores the imports that apply while a
/// function, template specialization, or hook is analyzed. Top-level
/// constants are evaluated without a declaration import set, so their standard
/// library references must already be fully qualified.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct DeclarationImports {
    /// Standard-library imports keyed by top-level function name.
    pub function_imports: BTreeMap<String, BTreeSet<String>>,
    /// Standard-library imports keyed by top-level template name.
    pub template_imports: BTreeMap<String, BTreeSet<String>>,
    /// Standard-library imports for hook declarations in the root module.
    pub hook_imports: BTreeSet<String>,
    /// Standard-library imports keyed by canonical trait name.
    pub trait_imports: BTreeMap<String, BTreeSet<String>>,
    /// Visible trait names keyed by declaration key (function, template, or method).
    pub declaration_traits: BTreeMap<String, BTreeSet<String>>,
    /// Visible trait names in the defining module of each trait.
    pub trait_module_traits: BTreeMap<String, BTreeSet<String>>,
    /// Visible trait names for hook declarations in the root module.
    pub hook_traits: BTreeSet<String>,
}

/// Set of event names a backend can provide exactly.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HookCapabilities {
    supported: BTreeMap<String, BTreeSet<usize>>,
}

impl HookCapabilities {
    /// No event hooks are supported.
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }

    /// Only the native periodic tick hook is supported.
    #[must_use]
    pub fn only_tick() -> Self {
        let mut capabilities = Self::none();
        capabilities.insert("tick");
        capabilities
    }

    /// Add one supported event name.
    pub fn insert(&mut self, event: &str) {
        let binding_count = hook_binding_count(event).unwrap_or(0);
        self.supported
            .insert(event.to_owned(), (0..binding_count).collect());
    }

    /// Add one supported event whose payload fields are all unavailable.
    pub fn insert_without_payload(&mut self, event: &str) {
        self.supported.insert(event.to_owned(), BTreeSet::new());
    }

    /// Add one supported event with explicit payload field indices.
    ///
    /// A supported non-primary payload is exposed to scripts as a runtime
    /// integer local when its hook binding is named.
    pub fn insert_with_payloads(&mut self, event: &str, payloads: &[usize]) {
        self.supported
            .insert(event.to_owned(), payloads.iter().copied().collect());
    }

    /// Returns whether the backend supports one event name.
    #[must_use]
    pub fn supports(&self, event: &str) -> bool {
        self.supported.contains_key(event)
    }

    /// Returns whether the backend supports one payload field index.
    #[must_use]
    pub fn supports_payload(&self, event: &str, index: usize) -> bool {
        self.supported
            .get(event)
            .is_some_and(|payloads| payloads.contains(&index))
    }

    /// Returns supported event names in deterministic lexicographic order.
    pub fn event_names(&self) -> impl Iterator<Item = &str> {
        self.supported.keys().map(String::as_str)
    }
}

/// Checks a parsed v0.1 program.
#[must_use]
pub fn analyze(program: &Program) -> AnalyzeOutput {
    analyze_with_hook_capabilities(program, &HookCapabilities::only_tick())
}

/// Checks a parsed program against a backend's supported hook events.
#[must_use]
pub fn analyze_with_hook_capabilities(
    program: &Program,
    capabilities: &HookCapabilities,
) -> AnalyzeOutput {
    let profile = mc_profile::profile(mc_profile::DEFAULT_PROFILE);
    let mut analyzer = Analyzer::new(profile, capabilities.clone());
    analyzer.run(program)
}

/// Checks a parsed program for one backend profile.
#[must_use]
pub fn analyze_with_profile(program: &Program, profile_id: ProfileId) -> AnalyzeOutput {
    analyze_with_profile_and_limits(program, profile_id, crate::DEFAULT_MAX_MATRIX_EXPANSION)
}

/// Checks a parsed program for one backend profile and matrix expansion limit.
#[must_use]
pub fn analyze_with_profile_and_limits(
    program: &Program,
    profile_id: ProfileId,
    max_matrix_expansion: u32,
) -> AnalyzeOutput {
    let profile = mc_profile::profile(profile_id);
    let mut analyzer = Analyzer::new(profile, hook_capabilities(profile));
    analyzer.max_matrix_expansion = max_matrix_expansion.max(1);
    analyzer.run(program)
}

/// Checks a linked source program with per-declaration standard-library imports.
///
/// Program-level `use` declarations are not consulted when an import plan is
/// supplied. The plan is authoritative for standard-library availability.
#[must_use]
pub fn analyze_with_import_plan(
    program: &Program,
    declaration_imports: DeclarationImports,
) -> AnalyzeOutput {
    let profile = mc_profile::profile(mc_profile::DEFAULT_PROFILE);
    let mut analyzer = Analyzer::new(profile, HookCapabilities::only_tick());
    analyzer.declaration_imports = Some(declaration_imports);
    analyzer.run(program)
}

/// Checks a linked source program for one backend profile with declaration imports.
///
/// Program-level `use` declarations are not consulted when an import plan is
/// supplied. The plan is authoritative for standard-library availability.
#[must_use]
pub fn analyze_with_profile_and_import_plan(
    program: &Program,
    profile_id: ProfileId,
    declaration_imports: DeclarationImports,
) -> AnalyzeOutput {
    let profile = mc_profile::profile(profile_id);
    let mut analyzer = Analyzer::new(profile, hook_capabilities(profile));
    analyzer.declaration_imports = Some(declaration_imports);
    analyzer.run(program)
}

/// Checks a linked module program with per-declaration standard-library imports.
///
/// The linker has already validated the module graph and source-level top-level
/// declaration names, so compiler-internal top-level names are accepted.
/// Program-level `use` declarations are not consulted; the import plan is
/// authoritative for standard-library availability.
#[must_use]
pub fn analyze_linked(program: &Program, declaration_imports: DeclarationImports) -> AnalyzeOutput {
    let profile = mc_profile::profile(mc_profile::DEFAULT_PROFILE);
    let mut analyzer = Analyzer::new(profile, HookCapabilities::only_tick());
    analyzer.declaration_imports = Some(declaration_imports);
    analyzer.prevalidated_declarations = true;
    analyzer.run(program)
}

/// Checks a linked module program for one backend profile.
///
/// The linker has already validated the module graph and source-level top-level
/// declaration names, so compiler-internal top-level names are accepted.
/// Program-level `use` declarations are not consulted; the import plan is
/// authoritative for standard-library availability.
#[must_use]
pub fn analyze_linked_with_profile(
    program: &Program,
    profile_id: ProfileId,
    declaration_imports: DeclarationImports,
) -> AnalyzeOutput {
    let profile = mc_profile::profile(profile_id);
    let mut analyzer = Analyzer::new(profile, hook_capabilities(profile));
    analyzer.declaration_imports = Some(declaration_imports);
    analyzer.prevalidated_declarations = true;
    analyzer.run(program)
}

/// Checks a linked module program with explicit standard-library policy.
///
/// `allow_builtin_std` is false for `--no-std`; private intrinsics remain
/// available to functions whose canonical module namespace is `std`.
#[must_use]
pub fn analyze_linked_with_std(
    program: &Program,
    profile_id: ProfileId,
    declaration_imports: DeclarationImports,
    allow_builtin_std: bool,
) -> AnalyzeOutput {
    analyze_linked_with_std_and_limits(
        program,
        profile_id,
        declaration_imports,
        allow_builtin_std,
        crate::DEFAULT_MAX_MATRIX_EXPANSION,
    )
}

/// Checks a linked module program with explicit standard-library policy and
/// matrix expansion limit.
#[must_use]
pub fn analyze_linked_with_std_and_limits(
    program: &Program,
    profile_id: ProfileId,
    declaration_imports: DeclarationImports,
    allow_builtin_std: bool,
    max_matrix_expansion: u32,
) -> AnalyzeOutput {
    let profile = mc_profile::profile(profile_id);
    let mut analyzer = Analyzer::new(profile, hook_capabilities(profile));
    analyzer.declaration_imports = Some(declaration_imports);
    analyzer.prevalidated_declarations = true;
    analyzer.allow_builtin_std = allow_builtin_std;
    analyzer.max_matrix_expansion = max_matrix_expansion.max(1);
    analyzer.run(program)
}

/// Builds the hook gate for one backend profile.
#[must_use]
pub fn hook_capabilities_for_profile(profile_id: ProfileId) -> HookCapabilities {
    hook_capabilities(mc_profile::profile(profile_id))
}

fn hook_capabilities(profile: &BackendProfile) -> HookCapabilities {
    let mut capabilities = HookCapabilities::none();
    if profile.hooks.tick {
        capabilities.insert("tick");
    }
    if profile.hooks.stat {
        capabilities.insert_with_payloads("stat", &[0]);
    }
    for hook in profile.hooks.advancements {
        capabilities.insert_with_payloads(hook.event, hook.payloads);
    }
    for hook in profile.hooks.mined {
        capabilities.insert_with_payloads(hook.event, hook.payloads);
    }
    capabilities
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Clone)]
struct Analyzer {
    imports: BTreeSet<String>,
    declaration_imports: Option<DeclarationImports>,
    prevalidated_declarations: bool,
    allow_builtin_std: bool,
    diagnostics: Vec<Diagnostic>,
    enums: BTreeMap<String, EnumInfo>,
    structs: BTreeMap<String, StructInfo>,
    generic_enums: BTreeMap<String, GenericEnumTemplate>,
    generic_structs: BTreeMap<String, GenericStructTemplate>,
    invalid_generic_structs: BTreeSet<String>,
    traits: BTreeMap<String, TraitInfo>,
    trait_impls: Vec<TraitImplEntry>,
    trait_impl_indices: BTreeMap<usize, usize>,
    associated_types: BTreeMap<String, CheckedType>,
    self_type_binding: Option<CheckedType>,
    current_trait_name: Option<String>,
    visible_traits: BTreeSet<String>,
    specialization_traits: BTreeMap<String, BTreeSet<String>>,
    checking_bounds: BTreeSet<String>,
    enum_instances: BTreeMap<String, (String, Vec<CheckedType>)>,
    struct_instances: BTreeMap<String, (String, Vec<CheckedType>)>,
    type_bindings: BTreeMap<String, CheckedType>,
    generic_functions: BTreeMap<String, Vec<GenericFunctionTemplate>>,
    overload_groups: BTreeMap<String, Vec<String>>,
    public_name_overrides: BTreeMap<String, String>,
    generic_methods: BTreeMap<(String, String), Vec<GenericMethodTemplate>>,
    generic_specializations: BTreeMap<(String, String), (String, FunctionSignature)>,
    specialization_imports: BTreeMap<String, BTreeSet<String>>,
    generic_analysis_stack: Vec<String>,
    pending_generic_functions: Vec<PendingGenericFunction>,
    local_constants: BTreeMap<String, ConstValue>,
    local_texts: BTreeMap<String, String>,
    local_selectors: BTreeMap<String, String>,
    local_nbt: BTreeMap<String, NbtValue>,
    template_bindings: BTreeMap<String, TemplateBinding>,
    top_constants: BTreeMap<String, ConstDecl>,
    top_constant_values: BTreeMap<String, ConstValue>,
    top_constant_state: BTreeMap<String, u8>,
    top_texts: BTreeMap<String, TextExpr>,
    top_text_values: BTreeMap<String, String>,
    top_text_state: BTreeMap<String, u8>,
    top_selectors: BTreeMap<String, SelectorValue>,
    top_selector_values: BTreeMap<String, String>,
    top_nbt: BTreeMap<String, NbtExpr>,
    top_nbt_values: BTreeMap<String, NbtValue>,
    top_nbt_state: BTreeMap<String, u8>,
    variables: BTreeMap<String, LocalVariable>,
    local_types: BTreeMap<u32, CheckedType>,
    next_local: u32,
    current_function: String,
    current_function_is_async: bool,
    return_type: Option<CheckedType>,
    control_depth: usize,
    in_while_condition: bool,
    await_prelude: Vec<AnalyzedStmt>,
    signatures: BTreeMap<String, FunctionSignature>,
    methods: BTreeMap<(String, String), Vec<MethodEntry>>,
    method_declarations: Vec<MethodDeclaration>,
    declared_functions: BTreeMap<String, bool>,
    templates: BTreeMap<String, FnDecl>,
    invalid_templates: BTreeSet<String>,
    template_stack: Vec<String>,
    next_template_specialization: u32,
    anchors: BTreeMap<String, u32>,
    next_anchor: u32,
    block_counter: u32,
    generated_functions: Vec<AnalyzedFunction>,
    in_execute_block: bool,
    profile: &'static BackendProfile,
    hook_capabilities: HookCapabilities,
    hook_self_available: bool,
    hook_entity_bindings: BTreeSet<String>,
    namespace: String,
    root_namespace: String,
    definition_namespace: String,
    entity_score_keys: BTreeSet<String>,
    location_score_keys: BTreeSet<String>,
    global_score_keys: BTreeSet<String>,
    predicate_conditions: Vec<String>,
    predicate_indices: BTreeMap<String, usize>,
    max_matrix_expansion: u32,
}

/// Returns the canonical identity key for a runtime value type.
#[must_use]
pub fn type_identity_key(ty: &CheckedType) -> String {
    match ty {
        CheckedType::Int => "Int".to_owned(),
        CheckedType::Bool => "Bool".to_owned(),
        CheckedType::Enum(name) | CheckedType::Struct(name) => name.clone(),
        CheckedType::Array(inner) => format!("Array<{}>", type_identity_key(inner)),
        CheckedType::Task(Some(inner)) => format!("Task<{}>", type_identity_key(inner)),
        CheckedType::Task(None) => "Task<Void>".to_owned(),
    }
}

fn instance_type_name(base: &str, args: &[CheckedType]) -> String {
    format!(
        "{}<{}>",
        base,
        args.iter()
            .map(type_identity_key)
            .collect::<Vec<_>>()
            .join(",")
    )
}

fn type_ref_name(ty: &TypeRef) -> String {
    display_type_name(&ty.name())
}

fn is_builtin_type_name(name: &str) -> bool {
    matches!(
        name,
        "Int" | "Bool" | "Void" | "Selector" | "Text" | "Array" | "Task"
    )
}

fn substitute_type_ref(ty: &TypeRef, bindings: &BTreeMap<String, TypeRef>) -> TypeRef {
    match ty {
        TypeRef::Named(path) if path.segments.len() == 1 => bindings
            .get(&path.segments[0].text)
            .map_or_else(|| ty.clone(), Clone::clone),
        TypeRef::Generic { path, args } => TypeRef::Generic {
            path: path.clone(),
            args: args
                .iter()
                .map(|argument| substitute_type_ref(argument, bindings))
                .collect(),
        },
        TypeRef::Associated {
            base,
            trait_ref,
            name,
            span,
        } => TypeRef::Associated {
            base: Box::new(substitute_type_ref(base, bindings)),
            trait_ref: trait_ref
                .as_ref()
                .map(|trait_ref| Box::new(substitute_type_ref(trait_ref, bindings))),
            name: name.clone(),
            span: *span,
        },
        TypeRef::Array(inner) => TypeRef::Array(Box::new(substitute_type_ref(inner, bindings))),
        TypeRef::Named(_) | TypeRef::Int | TypeRef::Bool => ty.clone(),
    }
}

fn type_ref_mentions_name(ty: &TypeRef, name: &str) -> bool {
    match ty {
        TypeRef::Named(path) => path.segments.len() == 1 && path.segments[0].text == name,
        TypeRef::Generic { args, .. } => args
            .iter()
            .any(|argument| type_ref_mentions_name(argument, name)),
        TypeRef::Associated {
            base, trait_ref, ..
        } => {
            type_ref_mentions_name(base, name)
                || trait_ref
                    .as_ref()
                    .is_some_and(|trait_ref| type_ref_mentions_name(trait_ref, name))
        }
        TypeRef::Array(inner) => type_ref_mentions_name(inner, name),
        TypeRef::Int | TypeRef::Bool => false,
    }
}

const fn bound_span(ty: &TypeRef) -> Span {
    match ty {
        TypeRef::Named(path) | TypeRef::Generic { path, .. } => path.span,
        TypeRef::Associated { span, .. } => *span,
        TypeRef::Int | TypeRef::Bool | TypeRef::Array(_) => Span::point(0),
    }
}

fn implementation_target_type_ref(implementation: &ImplDecl) -> TypeRef {
    if implementation.target_args.is_empty() {
        if implementation.target.segments.len() == 1 {
            match implementation.target.segments[0].text.as_str() {
                "Int" => return TypeRef::Int,
                "Bool" => return TypeRef::Bool,
                _ => {}
            }
        }
        TypeRef::Named(implementation.target.clone())
    } else if implementation.target.segments.len() == 1
        && implementation.target.segments[0].text == "Array"
        && implementation.target_args.len() == 1
    {
        TypeRef::Array(Box::new(implementation.target_args[0].clone()))
    } else {
        TypeRef::Generic {
            path: implementation.target.clone(),
            args: implementation.target_args.clone(),
        }
    }
}

fn method_type_key(ty: &CheckedType) -> String {
    match ty {
        CheckedType::Struct(name) | CheckedType::Enum(name) => name.clone(),
        CheckedType::Int => "Int".to_owned(),
        CheckedType::Bool => "Bool".to_owned(),
        CheckedType::Array(inner) => format!("Array<{}>", type_identity_key(inner)),
        CheckedType::Task(Some(inner)) => format!("Task<{}>", type_identity_key(inner)),
        CheckedType::Task(None) => "Task<Void>".to_owned(),
    }
}

fn implementation_target_display(implementation: &ImplDecl) -> String {
    let base = display_type_name(&implementation.target.joined());
    if implementation.target_args.is_empty() {
        base
    } else {
        format!(
            "{base}<{}>",
            implementation
                .target_args
                .iter()
                .map(|argument| display_type_name(&argument.name()))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn implementation_target_display_from_ref(target: &TypeRef) -> String {
    match target {
        TypeRef::Int => "Int".to_owned(),
        TypeRef::Bool => "Bool".to_owned(),
        TypeRef::Named(path) => display_type_name(&path.joined()),
        TypeRef::Generic { path, args } => format!(
            "{}<{}>",
            display_type_name(&path.joined()),
            args.iter()
                .map(|argument| display_type_name(&argument.name()))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypeRef::Array(inner) => format!("Array<{}>", display_type_name(&inner.name())),
        TypeRef::Associated { .. } => target.name(),
    }
}

fn trait_reference_parts(ty: &TypeRef) -> Option<(String, Vec<TypeRef>)> {
    match ty {
        TypeRef::Named(path) => Some((path.joined(), Vec::new())),
        TypeRef::Generic { path, args } => Some((path.joined(), args.clone())),
        TypeRef::Int | TypeRef::Bool | TypeRef::Array(_) | TypeRef::Associated { .. } => None,
    }
}

fn signature_substitute_type_ref(
    ty: &TypeRef,
    type_params: &BTreeMap<String, TypeRef>,
    self_type: &TypeRef,
    associated_types: &BTreeMap<String, TypeRef>,
    trait_name: Option<&str>,
) -> TypeRef {
    match ty {
        TypeRef::Named(path) if path.segments.len() == 1 => {
            let name = &path.segments[0].text;
            if name == "Self" {
                return self_type.clone();
            }
            if let Some(replacement) = type_params.get(name) {
                return replacement.clone();
            }
            ty.clone()
        }
        TypeRef::Generic { path, args } => TypeRef::Generic {
            path: path.clone(),
            args: args
                .iter()
                .map(|argument| {
                    signature_substitute_type_ref(
                        argument,
                        type_params,
                        self_type,
                        associated_types,
                        trait_name,
                    )
                })
                .collect(),
        },
        TypeRef::Array(inner) => TypeRef::Array(Box::new(signature_substitute_type_ref(
            inner,
            type_params,
            self_type,
            associated_types,
            trait_name,
        ))),
        TypeRef::Associated {
            base,
            trait_ref,
            name,
            span,
        } => {
            let is_self = matches!(
                base.as_ref(),
                TypeRef::Named(path)
                    if path.segments.len() == 1 && path.segments[0].text == "Self"
            );
            let matching_trait = trait_ref.as_ref().is_none_or(|trait_ref| {
                trait_reference_parts(trait_ref).is_some_and(|(name, _)| {
                    trait_name.is_some_and(|trait_name| trait_name == name)
                })
            });
            if is_self
                && matching_trait
                && let Some(replacement) = associated_types.get(&name.text)
            {
                return replacement.clone();
            }
            if let TypeRef::Named(path) = base.as_ref()
                && path.segments.len() == 1
                && let Some(replacement) = type_params.get(&path.segments[0].text)
            {
                return TypeRef::Associated {
                    base: Box::new(replacement.clone()),
                    trait_ref: trait_ref.as_ref().map(|trait_ref| {
                        Box::new(signature_substitute_type_ref(
                            trait_ref,
                            type_params,
                            self_type,
                            associated_types,
                            trait_name,
                        ))
                    }),
                    name: name.clone(),
                    span: *span,
                };
            }
            TypeRef::Associated {
                base: Box::new(signature_substitute_type_ref(
                    base,
                    type_params,
                    self_type,
                    associated_types,
                    trait_name,
                )),
                trait_ref: trait_ref.as_ref().map(|trait_ref| {
                    Box::new(signature_substitute_type_ref(
                        trait_ref,
                        type_params,
                        self_type,
                        associated_types,
                        trait_name,
                    ))
                }),
                name: name.clone(),
                span: *span,
            }
        }
        TypeRef::Int | TypeRef::Bool | TypeRef::Named(_) => ty.clone(),
    }
}

fn signature_type_string(ty: &TypeRef) -> String {
    match ty {
        TypeRef::Int => "Int".to_owned(),
        TypeRef::Bool => "Bool".to_owned(),
        TypeRef::Named(path) => path.joined(),
        TypeRef::Generic { path, args } => format!(
            "{}<{}>",
            path.joined(),
            args.iter()
                .map(signature_type_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        TypeRef::Array(inner) => format!("Array<{}>", signature_type_string(inner)),
        TypeRef::Associated {
            base,
            trait_ref,
            name,
            ..
        } => trait_ref.as_ref().map_or_else(
            || format!("{}::{}", signature_type_string(base), name.text),
            |trait_ref| {
                format!(
                    "<{} as {}>::{}",
                    signature_type_string(base),
                    signature_type_string(trait_ref),
                    name.text
                )
            },
        ),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum TypePattern {
    Variable(String),
    Named(String, Vec<Self>),
    Int,
    Bool,
    Array(Box<Self>),
    Associated(Box<Self>, Option<Box<Self>>, String),
}

fn type_pattern_from_ref(ty: &TypeRef, params: &[String], prefix: &str) -> TypePattern {
    match ty {
        TypeRef::Int => TypePattern::Int,
        TypeRef::Bool => TypePattern::Bool,
        TypeRef::Named(path) => {
            if path.segments.len() == 1 && params.contains(&path.segments[0].text) {
                TypePattern::Variable(format!("{prefix}{}", path.segments[0].text))
            } else {
                TypePattern::Named(path.joined(), Vec::new())
            }
        }
        TypeRef::Generic { path, args } => TypePattern::Named(
            path.joined(),
            args.iter()
                .map(|argument| type_pattern_from_ref(argument, params, prefix))
                .collect(),
        ),
        TypeRef::Array(inner) => {
            TypePattern::Array(Box::new(type_pattern_from_ref(inner, params, prefix)))
        }
        TypeRef::Associated {
            base,
            trait_ref,
            name,
            ..
        } => TypePattern::Associated(
            Box::new(type_pattern_from_ref(base, params, prefix)),
            trait_ref
                .as_ref()
                .map(|trait_ref| Box::new(type_pattern_from_ref(trait_ref, params, prefix))),
            name.text.clone(),
        ),
    }
}

fn type_pattern_substitute(
    pattern: &TypePattern,
    bindings: &BTreeMap<String, TypePattern>,
) -> TypePattern {
    match pattern {
        TypePattern::Variable(name) => bindings
            .get(name)
            .cloned()
            .unwrap_or_else(|| pattern.clone()),
        TypePattern::Named(base, args) => TypePattern::Named(
            base.clone(),
            args.iter()
                .map(|argument| type_pattern_substitute(argument, bindings))
                .collect(),
        ),
        TypePattern::Int => TypePattern::Int,
        TypePattern::Bool => TypePattern::Bool,
        TypePattern::Array(inner) => {
            TypePattern::Array(Box::new(type_pattern_substitute(inner, bindings)))
        }
        TypePattern::Associated(base, trait_ref, name) => TypePattern::Associated(
            Box::new(type_pattern_substitute(base, bindings)),
            trait_ref
                .as_ref()
                .map(|trait_ref| Box::new(type_pattern_substitute(trait_ref, bindings))),
            name.clone(),
        ),
    }
}

fn unify_type_patterns(
    left: &TypePattern,
    right: &TypePattern,
    bindings: &mut BTreeMap<String, TypePattern>,
) -> bool {
    let left = type_pattern_substitute(left, bindings);
    let right = type_pattern_substitute(right, bindings);
    match (&left, &right) {
        (TypePattern::Variable(name), other) | (other, TypePattern::Variable(name)) => {
            bindings.insert(name.clone(), other.clone());
            true
        }
        (TypePattern::Int, TypePattern::Int) | (TypePattern::Bool, TypePattern::Bool) => true,
        (TypePattern::Array(left), TypePattern::Array(right)) => {
            unify_type_patterns(left, right, bindings)
        }
        (TypePattern::Named(left_base, left_args), TypePattern::Named(right_base, right_args)) => {
            left_base == right_base
                && left_args.len() == right_args.len()
                && left_args
                    .iter()
                    .zip(right_args)
                    .all(|(left, right)| unify_type_patterns(left, right, bindings))
        }
        (
            TypePattern::Associated(left_base, left_trait, left_name),
            TypePattern::Associated(right_base, right_trait, right_name),
        ) => {
            left_name == right_name
                && unify_type_patterns(left_base, right_base, bindings)
                && match (left_trait, right_trait) {
                    (None, None) => true,
                    (Some(left), Some(right)) => unify_type_patterns(left, right, bindings),
                    _ => false,
                }
        }
        _ => false,
    }
}

fn type_patterns_overlap(
    left: &TypeRef,
    left_params: &[String],
    right: &TypeRef,
    right_params: &[String],
) -> bool {
    let left = type_pattern_from_ref(left, left_params, "L:");
    let right = type_pattern_from_ref(right, right_params, "R:");
    let mut bindings = BTreeMap::new();
    unify_type_patterns(&left, &right, &mut bindings)
}

fn display_type_name(name: &str) -> String {
    let mut result = String::new();
    let mut index = 0;
    while index < name.len() {
        let rest = &name[index..];
        if let Some(after_prefix) = rest.strip_prefix("__bs_m_") {
            let first = after_prefix.find('.');
            let second = first.and_then(|first| after_prefix[first + 1..].find('.'));
            if let (Some(first), Some(second)) = (first, second) {
                index += "__bs_m_".len() + first + 1 + second + 1;
                continue;
            }
        }
        let Some(character) = rest.chars().next() else {
            break;
        };
        result.push(character);
        index += character.len_utf8();
    }
    result
}

/// A checked runtime value type.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CheckedType {
    /// Runtime 32-bit integer.
    Int,
    /// Runtime boolean.
    Bool,
    /// A declared unit enum type identified by its canonical name.
    Enum(String),
    /// A declared struct type identified by its canonical name.
    Struct(String),
    /// A runtime array with the given element type.
    Array(Box<Self>),
    /// A runtime task handle; `None` is a task whose async function returns
    /// `Void`.
    Task(Option<Box<Self>>),
}

impl CheckedType {
    /// Returns the source spelling of this type.
    #[must_use]
    pub fn display(&self) -> String {
        match self {
            Self::Int => "Int".to_owned(),
            Self::Bool => "Bool".to_owned(),
            Self::Enum(name) | Self::Struct(name) => display_type_name(name),
            Self::Array(inner) => format!("Array<{}>", inner.display()),
            Self::Task(Some(inner)) => format!("Task<{}>", inner.display()),
            Self::Task(None) => "Task<Void>".to_owned(),
        }
    }

    /// Returns the awaited result type of a task handle.
    #[must_use]
    pub fn task_result(&self) -> Option<&Self> {
        match self {
            Self::Task(inner) => inner.as_deref(),
            _ => None,
        }
    }

    const fn is_enum_like(&self) -> bool {
        matches!(self, Self::Bool | Self::Enum(_))
    }

    const fn struct_name(&self) -> Option<&str> {
        match self {
            Self::Struct(name) => Some(name.as_str()),
            _ => None,
        }
    }

    /// Returns whether this type is represented by one scalar scoreboard value.
    #[must_use]
    pub const fn is_scalar(&self) -> bool {
        matches!(self, Self::Int | Self::Bool | Self::Enum(_) | Self::Task(_))
    }
}

#[derive(Clone, Debug)]
struct LocalVariable {
    slot: u32,
    ty: CheckedType,
}

#[derive(Clone, Debug)]
struct ScalarConstant {
    value: i32,
    ty: CheckedType,
}

#[derive(Clone, Debug)]
enum ConstValue {
    Scalar(ScalarConstant),
    Struct {
        name: String,
        fields: Vec<(String, Self)>,
    },
    Array {
        element: CheckedType,
        elements: Vec<Self>,
    },
}

impl ConstValue {
    const fn scalar(value: i32, ty: CheckedType) -> Self {
        Self::Scalar(ScalarConstant { value, ty })
    }

    fn ty(&self) -> CheckedType {
        match self {
            Self::Scalar(scalar) => scalar.ty.clone(),
            Self::Struct { name, .. } => CheckedType::Struct(name.clone()),
            Self::Array { element, .. } => CheckedType::Array(Box::new(element.clone())),
        }
    }
}

#[derive(Clone, Debug)]
struct EnumInfo {
    variants: BTreeMap<String, i32>,
    discriminants: Vec<i32>,
}

#[derive(Clone, Debug)]
struct StructInfo {
    fields: Vec<StructFieldInfo>,
}

#[derive(Clone, Debug)]
struct StructFieldInfo {
    name: String,
    ty: CheckedType,
}

#[derive(Clone, Debug)]
struct GenericEnumTemplate {
    params: Vec<String>,
    type_params: Vec<TypeParamDecl>,
    info: EnumInfo,
}

#[derive(Clone, Debug)]
struct GenericStructTemplate {
    params: Vec<String>,
    type_params: Vec<TypeParamDecl>,
    fields: Vec<(String, TypeRef)>,
    span: Span,
}

#[derive(Clone, Debug)]
struct TraitInfo {
    type_params: Vec<TypeParamDecl>,
    supertraits: Vec<TypeRef>,
    associated_types: Vec<String>,
    methods: BTreeMap<String, Vec<FnDecl>>,
    span: Span,
}

#[derive(Clone, Debug)]
struct TraitImplEntry {
    trait_name: String,
    trait_args: Vec<TypeRef>,
    impl_params: Vec<String>,
    impl_type_params: Vec<TypeParamDecl>,
    target: TypeRef,
    associated_types: BTreeMap<String, TypeRef>,
    span: Span,
}

#[derive(Clone, Debug)]
struct GenericFunctionTemplate {
    function: FnDecl,
    canonical_name: String,
}

#[derive(Clone, Debug)]
struct GenericMethodTemplate {
    base_type: String,
    self_type: Option<CheckedType>,
    impl_params: Vec<String>,
    impl_type_params: Vec<TypeParamDecl>,
    target_args: Vec<TypeRef>,
    method: FnDecl,
    has_receiver: bool,
    declaration_key: String,
    signature_key: String,
    trait_origin: Option<String>,
    trait_args: Vec<TypeRef>,
    associated_types: BTreeMap<String, TypeRef>,
    trait_type_params: Vec<TypeParamDecl>,
    is_default: bool,
}

#[derive(Clone, Debug)]
struct PendingGenericFunction {
    name: String,
    function: FnDecl,
    bindings: BTreeMap<String, CheckedType>,
    receiver_type: Option<CheckedType>,
    origin: String,
    caller_stack: Vec<String>,
    associated_types: BTreeMap<String, CheckedType>,
    self_type: Option<CheckedType>,
    trait_origin: Option<String>,
}

enum StructAccess {
    Scalar {
        value: AnalyzedIntExpr,
        ty: CheckedType,
    },
    Struct {
        value: AnalyzedStructExpr,
        ty: CheckedType,
    },
    Array {
        value: AnalyzedArrayExpr,
        ty: CheckedType,
    },
    Error,
}

#[derive(Clone, Debug)]
struct FunctionSignature {
    is_async: bool,
    parameter_types: Vec<SignatureParameter>,
    return_type: Option<CheckedType>,
    template: bool,
    namespace: String,
    public_name: Option<String>,
}

#[derive(Clone, Debug)]
struct MethodEntry {
    function: String,
    has_receiver: bool,
    signature_key: String,
    trait_origin: Option<String>,
}

#[derive(Clone, Debug)]
struct MethodDeclaration {
    function: FnDecl,
    canonical_name: String,
    receiver_type: Option<CheckedType>,
    self_type: Option<CheckedType>,
    type_bindings: BTreeMap<String, CheckedType>,
    associated_types: BTreeMap<String, CheckedType>,
    trait_origin: Option<String>,
    type_display: String,
}

#[derive(Clone, Debug, Default)]
struct DeclarationContext {
    receiver_type: Option<CheckedType>,
    self_type: Option<CheckedType>,
    associated_types: BTreeMap<String, CheckedType>,
    type_bindings: BTreeMap<String, CheckedType>,
    trait_origin: Option<String>,
}

#[derive(Clone, Debug)]
enum SignatureParameter {
    Runtime(CheckedType),
    Selector,
    Text,
    ConstInt,
}

enum TemplateArgument {
    RuntimeValue {
        value: AnalyzedValueExpr,
        ty: CheckedType,
    },
    ConstInt(i32),
    Selector(String),
    Text(String),
}

#[derive(Clone, Copy, Debug)]
struct TemplateBinding {
    span: Span,
    literal_text: bool,
}

struct TemplateCall {
    function: String,
    namespace: String,
    public_name: Option<String>,
    arguments: Vec<AnalyzedValueExpr>,
}

struct ResolvedCall {
    function: String,
    namespace: String,
    public_name: Option<String>,
    arguments: Vec<AnalyzedValueExpr>,
    return_type: Option<CheckedType>,
}

#[derive(Clone, Debug)]
enum TopLevelCandidate {
    Signature(String, FunctionSignature),
    Generic(GenericFunctionTemplate),
}

#[derive(Clone, Debug)]
enum MethodCandidate {
    Concrete {
        entry: MethodEntry,
        signature: FunctionSignature,
    },
    Generic {
        template: Box<GenericMethodTemplate>,
    },
}

#[derive(Clone, Debug)]
enum AssociatedCandidate {
    Concrete {
        entry: MethodEntry,
        signature: FunctionSignature,
        receiver_type: CheckedType,
    },
    Generic {
        template: Box<GenericMethodTemplate>,
        bindings: BTreeMap<String, CheckedType>,
        self_type: Option<CheckedType>,
        display_target: String,
    },
}

fn statements_always_return(statements: &[AnalyzedStmt]) -> bool {
    for statement in statements {
        match statement {
            AnalyzedStmt::Return { .. } => return true,
            AnalyzedStmt::If {
                then_branch,
                else_branch,
                ..
            } if !else_branch.is_empty()
                && statements_always_return(then_branch)
                && statements_always_return(else_branch) =>
            {
                return true;
            }
            _ => {}
        }
    }
    false
}

const fn call_value_expression(
    function: String,
    namespace: String,
    public_name: Option<String>,
    arguments: Vec<AnalyzedValueExpr>,
    return_type: &CheckedType,
    span: Span,
) -> AnalyzedValueExpr {
    match return_type {
        CheckedType::Int | CheckedType::Bool | CheckedType::Enum(_) | CheckedType::Task(_) => {
            AnalyzedValueExpr::Scalar(AnalyzedIntExpr::Call {
                function,
                namespace,
                public_name,
                arguments,
                span,
            })
        }
        CheckedType::Struct(_) => AnalyzedValueExpr::Struct(AnalyzedStructExpr::Call {
            function,
            namespace,
            public_name,
            arguments,
            span,
        }),
        CheckedType::Array(_) => AnalyzedValueExpr::Array(AnalyzedArrayExpr::Call {
            function,
            namespace,
            public_name,
            arguments,
            span,
        }),
    }
}

const fn value_from_slot(slot: u32, ty: &CheckedType) -> AnalyzedValueExpr {
    match ty {
        CheckedType::Struct(_) => AnalyzedValueExpr::Struct(AnalyzedStructExpr::Local(slot)),
        CheckedType::Array(_) => AnalyzedValueExpr::Array(AnalyzedArrayExpr::Local(slot)),
        CheckedType::Int | CheckedType::Bool | CheckedType::Enum(_) | CheckedType::Task(_) => {
            AnalyzedValueExpr::Scalar(AnalyzedIntExpr::Local(slot))
        }
    }
}

fn condition_from_bool_value(value: AnalyzedIntExpr) -> AnalyzedCondition {
    match value {
        AnalyzedIntExpr::Literal(value) => AnalyzedCondition::Bool(value != 0),
        other => AnalyzedCondition::Compare {
            op: CompareOp::Eq,
            left: other,
            right: AnalyzedIntExpr::Literal(1),
        },
    }
}

fn function_is_template(function: &FnDecl) -> bool {
    function
        .params
        .iter()
        .any(|parameter| parameter.ty.is_compile_time())
}

/// Builds the deterministic private function name for an inherent method.
pub(crate) fn method_function_name(type_name: &str, method: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in type_name
        .bytes()
        .chain(b"::".iter().copied())
        .chain(method.bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    type_name
        .strip_prefix("__bs_m_")
        .and_then(|rest| {
            let mut parts = rest.splitn(3, '.');
            let namespace = parts.next()?;
            let stem = parts.next()?;
            parts.next()?;
            Some(format!("{namespace}.{stem}"))
        })
        .map_or_else(
            || format!("__bs_method_{method}_{hash:016x}"),
            |module| format!("__bs_m_{module}.__bs_method_{method}_{hash:016x}"),
        )
}

fn method_canonical_name(type_name: &str, method: &str, signature_key: &str) -> String {
    let hash = stable_hash(signature_key);
    format!(
        "{}.__bs_ov_{hash:016x}",
        method_function_name(type_name, method)
    )
}

fn generic_specialization_name(base: &str, args: &[CheckedType], method: Option<&str>) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in base.bytes().chain(b"|".iter().copied()).chain(
        args.iter()
            .flat_map(|argument| type_identity_key(argument).into_bytes()),
    ) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let module = base.strip_prefix("__bs_m_").and_then(|rest| {
        let mut parts = rest.splitn(3, '.');
        let namespace = parts.next()?;
        let stem = parts.next()?;
        parts.next()?;
        Some(format!("{namespace}.{stem}"))
    });
    let suffix = method.map_or_else(String::new, |method| format!("_{method}"));
    module.map_or_else(
        || format!("__bs_generic{suffix}_{hash:016x}"),
        |module| format!("__bs_m_{module}.__bs_generic{suffix}_{hash:016x}"),
    )
}

fn type_args_cache_key(args: &[CheckedType]) -> String {
    args.iter()
        .map(type_identity_key)
        .collect::<Vec<_>>()
        .join("|")
}

fn canonical_module_prefix(name: &str) -> Option<String> {
    let rest = name.strip_prefix("__bs_m_")?;
    let first = rest.find('.')?;
    let second = rest[first + 1..].find('.')? + first + 1;
    Some(name[..="__bs_m_".len() + second].to_owned())
}

fn canonical_namespace(name: &str, fallback: &str) -> String {
    name.strip_prefix("__bs_m_")
        .and_then(|rest| rest.split('.').next())
        .filter(|namespace| !namespace.is_empty())
        .unwrap_or(fallback)
        .to_owned()
}

fn canonical_public_name(name: &str, public: bool) -> Option<String> {
    (public && name.starts_with("__bs_m_"))
        .then(|| name.rsplit('.').next().unwrap_or(name).to_owned())
}

fn public_output_name(name: &str, public: bool) -> Option<String> {
    public.then(|| source_function_name_from_group(name))
}

fn source_function_name_from_group(name: &str) -> String {
    if name.starts_with("__bs_m_") {
        name.rsplit('.').next().unwrap_or(name).to_owned()
    } else {
        name.to_owned()
    }
}

fn overload_base_name(name: &str) -> &str {
    name.split_once(".__bs_ov_").map_or(name, |(base, _)| base)
}

fn stable_hash(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn normalized_type_ref_key(ty: &TypeRef, params: &BTreeMap<String, String>) -> String {
    match ty {
        TypeRef::Int => "Int".to_owned(),
        TypeRef::Bool => "Bool".to_owned(),
        TypeRef::Named(path) => {
            if path.segments.len() == 1
                && let Some(placeholder) = params.get(&path.segments[0].text)
            {
                return placeholder.clone();
            }
            path.joined()
        }
        TypeRef::Generic { path, args } => format!(
            "{}<{}>",
            path.joined(),
            args.iter()
                .map(|argument| normalized_type_ref_key(argument, params))
                .collect::<Vec<_>>()
                .join(",")
        ),
        TypeRef::Associated {
            base,
            trait_ref,
            name,
            ..
        } => {
            let base = normalized_type_ref_key(base, params);
            trait_ref.as_ref().map_or_else(
                || format!("{base}::{}", name.text),
                |trait_ref| {
                    format!(
                        "<{} as {}>::{}",
                        base,
                        normalized_type_ref_key(trait_ref, params),
                        name.text
                    )
                },
            )
        }
        TypeRef::Array(inner) => {
            format!("Array<{}>", normalized_type_ref_key(inner, params))
        }
    }
}

fn function_signature_key(function: &FnDecl, outer_params: &[String]) -> String {
    let mut params = BTreeMap::new();
    for (index, parameter) in outer_params.iter().enumerate() {
        params.insert(parameter.clone(), format!("#i{index}"));
    }
    for (index, parameter) in function.type_params.iter().enumerate() {
        params.insert(parameter.name.text.clone(), format!("#m{index}"));
    }
    let mut key = String::new();
    let _ = write!(
        key,
        "outer{}:recv{}:tp[",
        outer_params.len(),
        usize::from(function.receiver.is_some())
    );
    for (index, parameter) in function.type_params.iter().enumerate() {
        let _ = write!(key, "#{index}:");
        for bound in &parameter.bounds {
            key.push_str(&normalized_type_ref_key(bound, &params));
            key.push(',');
        }
        key.push(';');
    }
    key.push_str("]:params[");
    for parameter in &function.params {
        match &parameter.ty {
            ParamType::Value(ty) => {
                key.push_str("v:");
                key.push_str(&normalized_type_ref_key(ty, &params));
            }
            ParamType::Selector => key.push_str("selector"),
            ParamType::Text => key.push_str("text"),
            ParamType::ConstInt => key.push_str("const_int"),
        }
        key.push(';');
    }
    key.push(']');
    key
}

fn signature_parameter_key(parameter: &SignatureParameter) -> String {
    match parameter {
        SignatureParameter::Runtime(ty) => format!("v:{}", type_identity_key(ty)),
        SignatureParameter::Selector => "selector".to_owned(),
        SignatureParameter::Text => "text".to_owned(),
        SignatureParameter::ConstInt => "const_int".to_owned(),
    }
}

fn signature_parameter_list_key(parameters: &[SignatureParameter]) -> String {
    parameters
        .iter()
        .map(signature_parameter_key)
        .collect::<Vec<_>>()
        .join(";")
}

fn signature_parameter_display(parameter: &SignatureParameter) -> String {
    match parameter {
        SignatureParameter::Runtime(ty) => ty.display(),
        SignatureParameter::Selector => "Selector".to_owned(),
        SignatureParameter::Text => "Text".to_owned(),
        SignatureParameter::ConstInt => "const Int".to_owned(),
    }
}

fn sanitize_public_type_name(name: &str) -> String {
    let mut result = String::new();
    for character in name.to_ascii_lowercase().chars() {
        if character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_' {
            result.push(character);
        } else {
            result.push('_');
        }
    }
    if result.is_empty() {
        "type".to_owned()
    } else {
        result
    }
}

fn public_type_token(ty: &CheckedType) -> String {
    match ty {
        CheckedType::Int => "int".to_owned(),
        CheckedType::Bool => "bool".to_owned(),
        CheckedType::Enum(name) => {
            format!("e_{}", sanitize_public_type_name(&display_type_name(name)))
        }
        CheckedType::Struct(name) => {
            format!("s_{}", sanitize_public_type_name(&display_type_name(name)))
        }
        CheckedType::Array(inner) => format!("array_{}", public_type_token(inner)),
        CheckedType::Task(Some(inner)) => format!("task_{}", public_type_token(inner)),
        CheckedType::Task(None) => "task_void".to_owned(),
    }
}

fn public_overload_name(
    source_name: &str,
    parameters: &[SignatureParameter],
    signature_key: &str,
) -> String {
    let readable = if parameters.is_empty() {
        "void".to_owned()
    } else {
        parameters
            .iter()
            .map(|parameter| match parameter {
                SignatureParameter::Runtime(ty) => public_type_token(ty),
                SignatureParameter::Selector => "selector".to_owned(),
                SignatureParameter::Text => "text".to_owned(),
                SignatureParameter::ConstInt => "const_int".to_owned(),
            })
            .collect::<Vec<_>>()
            .join("_")
    };
    let mut readable = readable;
    if readable.len() > 64 {
        readable.truncate(64);
    }
    let hash = stable_hash(&format!("pub|{signature_key}"));
    format!("{source_name}__{readable}_{hash:016x}")
}

/// Computes the deterministic Minecraft public name for a `pub` function
/// whose source name has multiple public overloads.
#[must_use]
pub fn public_overload_name_for_types(source_name: &str, parameters: &[CheckedType]) -> String {
    let parameters: Vec<SignatureParameter> = parameters
        .iter()
        .cloned()
        .map(SignatureParameter::Runtime)
        .collect();
    let signature_key = signature_parameter_list_key(&parameters);
    public_overload_name(source_name, &parameters, &signature_key)
}

struct TemplateBodyScan<'a> {
    template_targets: &'a BTreeMap<String, Vec<String>>,
    caller: &'a str,
    edges: Vec<CallEdge>,
    await_span: Option<Span>,
    spawn_span: Option<Span>,
}

impl<'a> TemplateBodyScan<'a> {
    const fn new(template_targets: &'a BTreeMap<String, Vec<String>>, caller: &'a str) -> Self {
        Self {
            template_targets,
            caller,
            edges: Vec::new(),
            await_span: None,
            spawn_span: None,
        }
    }

    fn scan_block(&mut self, block: &Block) {
        for statement in &block.statements {
            self.scan_statement(statement);
        }
    }

    fn scan_statement(&mut self, statement: &Stmt) {
        match statement {
            Stmt::Await(statement) => {
                if self.await_span.is_none() {
                    self.await_span = Some(statement.span);
                }
                self.scan_value_expr(&statement.value);
            }
            Stmt::Spawn(statement) => {
                if self.spawn_span.is_none() {
                    self.spawn_span = Some(statement.span);
                }
                self.scan_int_expr(&statement.value);
            }
            Stmt::Call(statement) => {
                self.record_call(&statement.callee, statement.span);
                self.scan_call_args(&statement.args);
            }
            Stmt::Const(declaration) => self.scan_const_expr(&declaration.value),
            Stmt::Let(statement) => self.scan_value_expr(&statement.value),
            Stmt::LetText(statement) => self.scan_text_expr(&statement.value),
            Stmt::Assign(statement) => self.scan_value_expr(&statement.value),
            Stmt::If(statement) => {
                self.scan_condition(&statement.condition);
                self.scan_block(&statement.then_branch);
                if let Some(else_branch) = &statement.else_branch {
                    self.scan_block(else_branch);
                }
            }
            Stmt::While(statement) => {
                self.scan_condition(&statement.condition);
                self.scan_block(&statement.body);
            }
            Stmt::Return(statement) => {
                if let Some(value) = &statement.value {
                    self.scan_value_expr(value);
                }
            }
            Stmt::State(declaration) => self.scan_int_expr(&declaration.value),
            Stmt::Execute(statement) => {
                for clause in &statement.clauses {
                    match clause {
                        ExecuteClause::As(_) | ExecuteClause::At(_) => {}
                        ExecuteClause::In(operand) => self.scan_text_operand(operand),
                        ExecuteClause::Positioned { coordinates, .. } => {
                            for coordinate in coordinates {
                                self.scan_int_expr(coordinate);
                            }
                        }
                        ExecuteClause::AtNearestBlock(target)
                        | ExecuteClause::AtEachBlock(target) => {
                            self.scan_text_operand(&target.block);
                            self.scan_int_expr(&target.radius);
                        }
                        ExecuteClause::AtTargetBlock(target) => {
                            self.scan_text_operand(&target.block);
                        }
                    }
                }
                self.scan_block(&statement.body);
            }
            Stmt::Raw(block) => {
                for item in &block.items {
                    if let RawBlockItem::Command(command) = item {
                        for part in &command.parts {
                            if let RawCommandPart::Interpolation { argument, .. } = part {
                                self.scan_call_arg(argument);
                            }
                        }
                    }
                }
            }
            Stmt::Proc(_) => {}
        }
    }

    fn scan_const_expr(&mut self, expression: &ConstExpr) {
        match expression {
            ConstExpr::Int(expression) => self.scan_int_expr(expression),
            ConstExpr::Bool(condition) => self.scan_condition(condition),
            ConstExpr::Text(expression) => self.scan_text_expr(expression),
            ConstExpr::Selector(_) | ConstExpr::Nbt(_) => {}
        }
    }

    fn scan_value_expr(&mut self, expression: &ValueExpr) {
        match expression {
            ValueExpr::Int(expression) => self.scan_int_expr(expression),
            ValueExpr::Bool(condition) => self.scan_condition(condition),
        }
    }

    fn scan_condition(&mut self, condition: &Condition) {
        match condition {
            Condition::Bool { .. } => {}
            Condition::Compare { left, right, .. } => {
                self.scan_int_expr(left);
                self.scan_int_expr(right);
            }
            Condition::Value { expression, .. } => self.scan_int_expr(expression),
            Condition::Not { operand, .. } => self.scan_condition(operand),
            Condition::And { left, right, .. } | Condition::Or { left, right, .. } => {
                self.scan_condition(left);
                self.scan_condition(right);
            }
        }
    }

    fn scan_call_args(&mut self, args: &[CallArg]) {
        for argument in args {
            self.scan_call_arg(argument);
        }
    }

    fn scan_call_arg(&mut self, argument: &CallArg) {
        match &argument.value {
            CallArgValue::Int(expression) => self.scan_int_expr(expression),
            CallArgValue::Bool(condition) => self.scan_condition(condition),
            CallArgValue::TextExpr(expression) => self.scan_text_expr(expression),
            CallArgValue::Selector(_)
            | CallArgValue::Text(_)
            | CallArgValue::SelfValue
            | CallArgValue::Select(_)
            | CallArgValue::Nbt(_) => {}
        }
    }

    fn scan_text_operand(&mut self, operand: &TextOperand) {
        if let TextOperand::List { elements, .. } = operand {
            for expression in elements {
                self.scan_text_expr(expression);
            }
        }
    }

    fn scan_text_expr(&mut self, expression: &TextExpr) {
        match expression {
            TextExpr::Interpolate { value, .. } => self.scan_int_expr(value),
            TextExpr::Concat { left, right, .. } => {
                self.scan_text_expr(left);
                self.scan_text_expr(right);
            }
            TextExpr::Literal { .. } | TextExpr::EntityNbtText { .. } => {}
        }
    }

    fn scan_int_expr(&mut self, expression: &IntExpr) {
        match expression {
            IntExpr::Await { value, span } => {
                if self.await_span.is_none() {
                    self.await_span = Some(*span);
                }
                self.scan_int_expr(value);
            }
            IntExpr::Spawn {
                callee, args, span, ..
            } => {
                if self.spawn_span.is_none() {
                    self.spawn_span = Some(*span);
                }
                self.record_call(callee, *span);
                self.scan_call_args(args);
            }
            IntExpr::Call {
                callee, args, span, ..
            } => {
                self.record_call(callee, *span);
                self.scan_call_args(args);
            }
            IntExpr::AssociatedCall { args, .. } => self.scan_call_args(args),
            IntExpr::Neg { operand, .. }
            | IntExpr::Group { inner: operand, .. }
            | IntExpr::Cast { value: operand, .. } => {
                self.scan_int_expr(operand);
            }
            IntExpr::Binary { left, right, .. } => {
                self.scan_int_expr(left);
                self.scan_int_expr(right);
            }
            IntExpr::PredicateMatches { condition, .. } => self.scan_text_expr(condition),
            IntExpr::StructLiteral { fields, .. } => {
                for field in fields {
                    self.scan_value_expr(&field.value);
                }
            }
            IntExpr::ArrayLiteral { elements, .. } => {
                for element in elements {
                    self.scan_value_expr(element);
                }
            }
            IntExpr::Index { base, index, .. } => {
                self.scan_int_expr(base);
                self.scan_int_expr(index);
            }
            IntExpr::Field { base, .. } => self.scan_int_expr(base),
            IntExpr::MethodCall { receiver, args, .. } => {
                self.scan_int_expr(receiver);
                for argument in args {
                    self.scan_value_expr(argument);
                }
            }
            IntExpr::Literal { .. }
            | IntExpr::BoolLiteral { .. }
            | IntExpr::EnumVariant { .. }
            | IntExpr::Constant(_)
            | IntExpr::EntityNbtInt { .. }
            | IntExpr::BlockNbtInt { .. }
            | IntExpr::EntityScore { .. }
            | IntExpr::BlockMatches { .. }
            | IntExpr::PositionInt { .. }
            | IntExpr::EntityCount { .. }
            | IntExpr::LocationScore { .. }
            | IntExpr::GlobalScore { .. }
            | IntExpr::BlockNbtMatches { .. }
            | IntExpr::GameTime { .. }
            | IntExpr::GameRule { .. } => {}
        }
    }

    fn record_call(&mut self, callee: &Path, span: Span) {
        if callee.segments.len() != 1 {
            return;
        }
        let name = callee.segments[0].text.as_str();
        if let Some(targets) = self.template_targets.get(name) {
            for target in targets {
                self.edges.push(CallEdge {
                    caller: self.caller.to_owned(),
                    callee: target.clone(),
                    span,
                });
            }
        }
    }
}

fn functions_in_cycles(edges: &[CallEdge]) -> BTreeSet<String> {
    let mut adjacency: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for edge in edges {
        adjacency
            .entry(edge.caller.as_str())
            .or_default()
            .push(edge.callee.as_str());
    }
    let mut cyclic = BTreeSet::new();
    for start in adjacency.keys().copied() {
        let mut seen = BTreeSet::new();
        let Some(neighbors) = adjacency.get(start) else {
            continue;
        };
        let mut stack = neighbors.clone();
        while let Some(node) = stack.pop() {
            if node == start {
                cyclic.insert(start.to_owned());
                break;
            }
            if !seen.insert(node) {
                continue;
            }
            if let Some(next) = adjacency.get(node) {
                stack.extend(next.iter().copied());
            }
        }
    }
    cyclic
}

#[derive(Default)]
struct SelectorParts {
    entity_type: Option<String>,
    excluded_types: BTreeSet<String>,
    tags: BTreeSet<String>,
    scores: BTreeMap<String, (Option<i64>, Option<i64>)>,
    nbt: Option<String>,
    distance: Option<(Option<i64>, Option<i64>)>,
    gamemode: Option<(String, bool)>,
}

fn format_score_range(low: Option<i64>, high: Option<i64>) -> String {
    match (low, high) {
        (Some(low), Some(high)) if low == high => low.to_string(),
        (Some(low), Some(high)) => format!("{low}..{high}"),
        (Some(low), None) => format!("{low}.."),
        (None, Some(high)) => format!("..{high}"),
        (None, None) => String::new(),
    }
}

fn is_safe_selector_token(value: &str, allow_uppercase: bool) -> bool {
    !value.is_empty()
        && value.chars().all(|character| {
            character.is_ascii_digit()
                || matches!(character, '_' | '-' | '.' | ':' | '/')
                || character.is_ascii_lowercase()
                || (allow_uppercase && character.is_ascii_uppercase())
        })
}

fn is_safe_objective_name(value: &str) -> bool {
    !value.is_empty()
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.' | '+' | ':')
        })
}

fn is_valid_gamerule_name(value: &str) -> bool {
    !value.is_empty()
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '-' | ':')
        })
}

fn hook_binding_count(event: &str) -> Option<usize> {
    match event {
        "tick" => Some(0),
        "player.hurt"
        | "player.hurt_entity"
        | "player.kill_entity"
        | "player.using_item"
        | "player.tame_entity"
        | "player.start_riding"
        | "player.shot_crossbow"
        | "player.inventory_changed"
        | "player.changed_dimension"
        | "player.item_damaged"
        | "player.used_totem"
        | "player.filled_bucket"
        | "player.effects_changed"
        | "player.used_ender_eye"
        | "block.bee_nest_destroyed"
        | "player.fall_from_height"
        | "player.bred_animals"
        | "player.slept_in_bed"
        | "player.traded_with_villager"
        | "player.enchanted_item"
        | "player.brewed_potion"
        | "player.target_hit"
        | "player.constructed_beacon"
        | "player.levitation"
        | "player.channeled_lightning"
        | "player.ride_entity_in_lava"
        | "player.lightning_strike"
        | "player.mined_stone"
        | "player.mined_cobblestone"
        | "player.mined_deepslate"
        | "player.mined_dirt"
        | "player.mined_grass_block"
        | "player.mined_sand"
        | "player.mined_gravel"
        | "player.mined_oak_log"
        | "player.mined_iron_ore"
        | "player.mined_coal_ore"
        | "player.mined_copper_ore"
        | "player.mined_gold_ore"
        | "player.mined_diamond_ore"
        | "player.mined_redstone_ore"
        | "player.mined_emerald_ore"
        | "player.mined_lapis_ore"
        | "player.mined_netherrack"
        | "player.mined_granite"
        | "player.mined_diorite"
        | "player.mined_andesite"
        | "player.mined_tuff"
        | "player.mined_basalt"
        | "player.mined_blackstone"
        | "player.mined_end_stone"
        | "player.mined_obsidian"
        | "entity.hurt"
        | "entity.interact"
        | "item.consume"
        | "block.break"
        | "block.place"
        | "block.interact" => Some(2),
        "stat" | "entity.death" | "player.join" | "player.leave" | "item.use" => Some(1),
        _ => None,
    }
}

/// Validation diagnostic for a source-level top-level function name.
pub(crate) fn function_name_diagnostic(name: &Name) -> Option<Diagnostic> {
    let text = &name.text;
    let mut characters = text.chars();
    let valid_start = characters
        .next()
        .is_some_and(|character| character.is_ascii_lowercase() || character == '_');
    let valid_rest = characters.all(|character| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || character == '_'
            || character == '-'
    });
    let reserved = matches!(text.as_str(), "std" | "minecraft" | "bs")
        || text.starts_with("__bs")
        || text.starts_with("mc_");
    if valid_start && valid_rest && !reserved {
        return None;
    }
    let message = if reserved {
        format!("function name `{text}` is reserved")
    } else {
        format!("invalid function name `{text}`")
    };
    Some(
        Diagnostic::error(codes::INVALID_FUNCTION_NAME, "name", name.span, message).with_note(
            "use lowercase ASCII letters, digits, `_`, or `-`; start with a lowercase letter or `_`, and do not use the reserved `mc_` command-wrapper prefix",
        ),
    )
}

/// Validation diagnostic for an inherent method name.
pub(crate) fn method_name_diagnostic(name: &Name) -> Option<Diagnostic> {
    let text = &name.text;
    let mut characters = text.chars();
    let valid_start = characters
        .next()
        .is_some_and(|character| character.is_ascii_lowercase() || character == '_');
    let valid_rest = characters.all(|character| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || character == '_'
            || character == '-'
    });
    let reserved = matches!(text.as_str(), "std" | "minecraft" | "bs" | "main")
        || text.starts_with("__bs")
        || text.starts_with("mc_");
    if valid_start && valid_rest && !reserved {
        return None;
    }
    let message = if reserved {
        format!("method name `{text}` is reserved")
    } else {
        format!("invalid method name `{text}`")
    };
    Some(
        Diagnostic::error(codes::INVALID_FUNCTION_NAME, "name", name.span, message).with_note(
            "use lowercase ASCII letters, digits, `_`, or `-`; start with a lowercase letter or `_`, and do not use the reserved `main`, `mc_`, or `__bs` prefixes",
        ),
    )
}

/// Validation diagnostic for a source-level constant name.
pub(crate) fn constant_name_diagnostic(name: &Name) -> Option<Diagnostic> {
    let text = &name.text;
    let mut characters = text.chars();
    let valid_start = characters
        .next()
        .is_some_and(|character| character.is_ascii_alphabetic() || character == '_');
    let valid_rest = characters
        .all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '-');
    let reserved = matches!(text.as_str(), "std" | "minecraft" | "bs") || text.starts_with("__bs");
    if valid_start && valid_rest && !reserved {
        return None;
    }
    let message = if reserved {
        format!("constant name `{text}` is reserved")
    } else {
        format!("invalid constant name `{text}`")
    };
    Some(Diagnostic::error(
        codes::INVALID_CONSTANT_NAME,
        "name",
        name.span,
        message,
    ))
}

impl Analyzer {
    const fn new(profile: &'static BackendProfile, hook_capabilities: HookCapabilities) -> Self {
        Self {
            imports: BTreeSet::new(),
            declaration_imports: None,
            prevalidated_declarations: false,
            allow_builtin_std: true,
            diagnostics: Vec::new(),
            enums: BTreeMap::new(),
            structs: BTreeMap::new(),
            generic_enums: BTreeMap::new(),
            generic_structs: BTreeMap::new(),
            invalid_generic_structs: BTreeSet::new(),
            traits: BTreeMap::new(),
            trait_impls: Vec::new(),
            trait_impl_indices: BTreeMap::new(),
            associated_types: BTreeMap::new(),
            self_type_binding: None,
            current_trait_name: None,
            visible_traits: BTreeSet::new(),
            specialization_traits: BTreeMap::new(),
            checking_bounds: BTreeSet::new(),
            enum_instances: BTreeMap::new(),
            struct_instances: BTreeMap::new(),
            type_bindings: BTreeMap::new(),
            generic_functions: BTreeMap::new(),
            overload_groups: BTreeMap::new(),
            public_name_overrides: BTreeMap::new(),
            generic_methods: BTreeMap::new(),
            generic_specializations: BTreeMap::new(),
            specialization_imports: BTreeMap::new(),
            generic_analysis_stack: Vec::new(),
            pending_generic_functions: Vec::new(),
            local_constants: BTreeMap::new(),
            local_texts: BTreeMap::new(),
            local_selectors: BTreeMap::new(),
            local_nbt: BTreeMap::new(),
            template_bindings: BTreeMap::new(),
            top_constants: BTreeMap::new(),
            top_constant_values: BTreeMap::new(),
            top_constant_state: BTreeMap::new(),
            top_texts: BTreeMap::new(),
            top_text_values: BTreeMap::new(),
            top_text_state: BTreeMap::new(),
            top_selectors: BTreeMap::new(),
            top_selector_values: BTreeMap::new(),
            top_nbt: BTreeMap::new(),
            top_nbt_values: BTreeMap::new(),
            top_nbt_state: BTreeMap::new(),
            variables: BTreeMap::new(),
            local_types: BTreeMap::new(),
            next_local: 0,
            current_function: String::new(),
            current_function_is_async: false,
            return_type: None,
            control_depth: 0,
            in_while_condition: false,
            await_prelude: Vec::new(),
            signatures: BTreeMap::new(),
            methods: BTreeMap::new(),
            method_declarations: Vec::new(),
            declared_functions: BTreeMap::new(),
            templates: BTreeMap::new(),
            invalid_templates: BTreeSet::new(),
            template_stack: Vec::new(),
            next_template_specialization: 0,
            anchors: BTreeMap::new(),
            next_anchor: 0,
            block_counter: 0,
            generated_functions: Vec::new(),
            in_execute_block: false,
            profile,
            hook_capabilities,
            hook_self_available: false,
            hook_entity_bindings: BTreeSet::new(),
            namespace: String::new(),
            root_namespace: String::new(),
            definition_namespace: String::new(),
            entity_score_keys: BTreeSet::new(),
            location_score_keys: BTreeSet::new(),
            global_score_keys: BTreeSet::new(),
            predicate_conditions: Vec::new(),
            predicate_indices: BTreeMap::new(),
            max_matrix_expansion: crate::DEFAULT_MAX_MATRIX_EXPANSION,
        }
    }

    fn error(
        &mut self,
        code: &'static str,
        phase: &'static str,
        span: Span,
        message: impl Into<String>,
    ) {
        self.diagnostics
            .push(Diagnostic::error(code, phase, span, message));
    }

    #[allow(clippy::too_many_lines)]
    fn run(&mut self, program: &Program) -> AnalyzeOutput {
        let namespace = self.check_namespace(program.namespace.as_ref());
        if let Some(namespace) = &namespace {
            self.namespace.clone_from(namespace);
        }
        let root_namespace = self.namespace.clone();
        self.root_namespace.clone_from(&root_namespace);
        if self.declaration_imports.is_some() {
            self.imports.clear();
        } else {
            self.collect_imports(program);
        }
        let declared = self.collect_functions(&program.functions, program.namespace.as_ref());
        self.declared_functions = declared.clone();
        self.register_top_constants(&program.constants, &declared);
        self.collect_traits(&program.traits);
        self.register_trait_impl_heads(&program.impls);
        self.collect_enums(&program.enums);
        self.collect_structs(&program.structs);
        self.collect_impls(&program.impls, &root_namespace);
        let canonical_names = self.prepare_top_level_functions(&program.functions);
        let function_signatures = self.build_signatures(
            &program.functions,
            &canonical_names,
            &declared,
            &root_namespace,
        );
        self.signatures.extend(function_signatures);
        self.assign_public_names(&program.functions, &canonical_names, &root_namespace);
        self.resolve_top_constants();
        self.collect_templates(&program.functions, &canonical_names, &declared);
        self.collect_generic_functions(&program.functions, &canonical_names);
        let mut functions = Vec::new();
        for (function, canonical_name) in program.functions.iter().zip(&canonical_names) {
            if function_is_template(function) || !function.type_params.is_empty() {
                continue;
            }
            let label = format!(
                "function `{}`",
                source_function_name_from_group(&function.name.text)
            );
            if let Some(analyzed) = self.analyze_declaration(
                function,
                canonical_name,
                &label,
                &root_namespace,
                &declared,
                DeclarationContext::default(),
            ) {
                functions.push(analyzed);
            }
        }
        let method_declarations = std::mem::take(&mut self.method_declarations);
        for declaration in method_declarations {
            let label = format!(
                "method `{}::{}`",
                declaration.type_display, declaration.function.name.text
            );
            let context = DeclarationContext {
                receiver_type: declaration.receiver_type,
                self_type: declaration.self_type,
                associated_types: declaration.associated_types,
                type_bindings: declaration.type_bindings,
                trait_origin: declaration.trait_origin,
            };
            if let Some(analyzed) = self.analyze_declaration(
                &declaration.function,
                &declaration.canonical_name,
                &label,
                &root_namespace,
                &declared,
                context,
            ) {
                functions.push(analyzed);
            }
        }
        let mut hooks = Vec::new();
        self.namespace.clone_from(&root_namespace);
        self.definition_namespace.clone_from(&root_namespace);
        self.type_bindings.clear();
        self.associated_types.clear();
        self.self_type_binding = None;
        self.current_trait_name = None;
        if let Some(imports) = self.declaration_imports.as_ref() {
            self.imports = imports.hook_imports.clone();
            self.visible_traits = imports.hook_traits.clone();
        } else {
            self.visible_traits = self.traits.keys().cloned().collect();
        }
        for (index, hook) in program.hooks.iter().enumerate() {
            if let Some(checked) = self.check_hook(hook, index, &declared) {
                hooks.push(checked);
            }
        }
        let mut pending_index = 0;
        while pending_index < self.pending_generic_functions.len() {
            let pending = self.pending_generic_functions[pending_index].clone();
            pending_index += 1;
            self.generic_analysis_stack.clear();
            self.generic_analysis_stack
                .extend(pending.caller_stack.iter().cloned());
            self.generic_analysis_stack.push(pending.origin.clone());
            let label = format!("generic function `{}`", display_type_name(&pending.name));
            let context = DeclarationContext {
                receiver_type: pending.receiver_type,
                self_type: pending.self_type,
                associated_types: pending.associated_types,
                type_bindings: pending.bindings,
                trait_origin: pending.trait_origin,
            };
            if let Some(analyzed) = self.analyze_declaration(
                &pending.function,
                &pending.name,
                &label,
                &root_namespace,
                &declared,
                context,
            ) {
                functions.push(analyzed);
            }
            self.type_bindings.clear();
            self.generic_analysis_stack.clear();
        }
        self.pending_generic_functions.clear();
        self.generic_analysis_stack.clear();
        functions.extend(std::mem::take(&mut self.generated_functions));
        let structs = self
            .structs
            .iter()
            .map(|(name, info)| {
                (
                    name.clone(),
                    info.fields
                        .iter()
                        .map(|field| (field.name.clone(), field.ty.clone()))
                        .collect(),
                )
            })
            .collect();
        let analyzed = if self.diagnostics.is_empty() {
            namespace.map(|namespace| AnalyzedProgram {
                namespace,
                functions,
                hooks,
                entity_score_keys: std::mem::take(&mut self.entity_score_keys),
                location_score_keys: std::mem::take(&mut self.location_score_keys),
                global_score_keys: std::mem::take(&mut self.global_score_keys),
                predicate_conditions: std::mem::take(&mut self.predicate_conditions),
                structs,
            })
        } else {
            None
        };
        AnalyzeOutput {
            analyzed,
            diagnostics: std::mem::take(&mut self.diagnostics),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn prepare_top_level_functions(&mut self, functions: &[FnDecl]) -> Vec<String> {
        let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (index, function) in functions.iter().enumerate() {
            groups
                .entry(function.name.text.clone())
                .or_default()
                .push(index);
        }
        let mut canonical_names = vec![String::new(); functions.len()];
        let mut used = BTreeSet::new();
        for (group, indices) in groups {
            if source_function_name_from_group(&group) == "main" {
                for &index in &indices {
                    canonical_names[index].clone_from(&group);
                }
                self.overload_groups.insert(group.clone(), vec![group]);
                continue;
            }
            if indices.len() == 1 {
                let index = indices[0];
                let canonical = group.clone();
                used.insert(canonical.clone());
                canonical_names[index].clone_from(&canonical);
                self.overload_groups.insert(group, vec![canonical]);
                continue;
            }
            let source_name = source_function_name_from_group(&group);
            let mut entries = Vec::with_capacity(indices.len());
            let mut seen_signatures: BTreeMap<String, usize> = BTreeMap::new();
            for &index in &indices {
                let signature_key = function_signature_key(&functions[index], &[]);
                if let Some(&first_index) = seen_signatures.get(&signature_key) {
                    let _ = first_index;
                    self.error(
                        codes::DUPLICATE_FUNCTION,
                        "name",
                        functions[index].name.span,
                        format!("duplicate function signature for `{source_name}`"),
                    );
                } else {
                    seen_signatures.insert(signature_key.clone(), index);
                }
                entries.push((signature_key, index));
            }
            entries.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
            let mut group_canonicals = Vec::with_capacity(entries.len());
            for (signature_key, index) in entries {
                let hash = stable_hash(&signature_key);
                let base = format!("{group}.__bs_ov_{hash:016x}");
                let mut canonical = base.clone();
                let mut suffix = 2_usize;
                while !used.insert(canonical.clone()) {
                    canonical = format!("{base}_{suffix}");
                    suffix += 1;
                }
                canonical_names[index].clone_from(&canonical);
                group_canonicals.push(canonical);
            }
            group_canonicals.sort();
            self.overload_groups.insert(group, group_canonicals);
        }
        canonical_names
    }

    #[allow(clippy::too_many_lines)]
    fn assign_public_names(
        &mut self,
        functions: &[FnDecl],
        canonical_names: &[String],
        root_namespace: &str,
    ) {
        let mut groups: BTreeMap<(String, String), Vec<(usize, String)>> = BTreeMap::new();
        for (index, (function, canonical_name)) in functions.iter().zip(canonical_names).enumerate()
        {
            if function.public && function.is_async {
                self.error(
                    codes::UNSUPPORTED,
                    "name",
                    function.span,
                    "async functions cannot be `pub`; use `export` to share an async function",
                );
                continue;
            }
            if !function.public
                || function_is_template(function)
                || !function.type_params.is_empty()
            {
                continue;
            }
            let Some(signature) = self.signatures.get(canonical_name) else {
                continue;
            };
            let namespace = signature.namespace.clone();
            let source_name = source_function_name_from_group(&function.name.text);
            let parameter_key = signature_parameter_list_key(&signature.parameter_types);
            groups
                .entry((namespace, source_name))
                .or_default()
                .push((index, parameter_key));
        }
        let _ = root_namespace;
        for ((_namespace, source_name), entries) in groups {
            if entries.len() < 2 {
                for (index, _) in entries {
                    let canonical_name = &canonical_names[index];
                    if canonical_name.contains(".__bs_ov_") {
                        if let Some(signature) = self.signatures.get_mut(canonical_name) {
                            signature.public_name = Some(source_name.clone());
                        }
                        self.public_name_overrides
                            .insert(canonical_name.clone(), source_name.clone());
                    }
                }
                continue;
            }
            let mut seen = BTreeMap::new();
            for &(index, ref parameter_key) in &entries {
                let function = &functions[index];
                if let Some(previous) = seen.get(parameter_key) {
                    let _ = previous;
                    self.error(
                        codes::DUPLICATE_FUNCTION,
                        "name",
                        function.name.span,
                        format!("duplicate public function signature for `{source_name}`"),
                    );
                } else {
                    seen.insert(parameter_key.clone(), index);
                }
            }
            for (index, parameter_key) in entries {
                let function = &functions[index];
                let canonical_name = &canonical_names[index];
                let Some(signature) = self.signatures.get(canonical_name) else {
                    continue;
                };
                let parameters = signature.parameter_types.clone();
                let public_name = public_overload_name(&source_name, &parameters, &parameter_key);
                if let Some(signature) = self.signatures.get_mut(canonical_name) {
                    signature.public_name = Some(public_name.clone());
                }
                self.public_name_overrides
                    .insert(canonical_name.clone(), public_name);
                let _ = function;
            }
        }
    }

    fn build_signatures(
        &mut self,
        functions: &[FnDecl],
        canonical_names: &[String],
        declared: &BTreeMap<String, bool>,
        root_namespace: &str,
    ) -> BTreeMap<String, FunctionSignature> {
        let mut signatures = BTreeMap::new();
        for (function, canonical_name) in functions.iter().zip(canonical_names) {
            if !declared.contains_key(&function.name.text) || !function.type_params.is_empty() {
                continue;
            }
            let mut parameter_types = Vec::with_capacity(function.params.len());
            for parameter in &function.params {
                let parameter_type = match &parameter.ty {
                    ParamType::Selector => SignatureParameter::Selector,
                    ParamType::Text => SignatureParameter::Text,
                    ParamType::ConstInt => SignatureParameter::ConstInt,
                    ParamType::Value(ty) => {
                        SignatureParameter::Runtime(self.resolve_type_ref_or_placeholder(ty))
                    }
                };
                parameter_types.push(parameter_type);
            }
            let return_type = match &function.return_type {
                ValueType::Void => None,
                ValueType::Value(ty) => Some(self.resolve_type_ref_or_placeholder(ty)),
            };
            signatures.insert(
                canonical_name.clone(),
                FunctionSignature {
                    is_async: function.is_async,
                    parameter_types,
                    return_type,
                    template: function_is_template(function),
                    namespace: canonical_namespace(canonical_name, root_namespace),
                    public_name: if function.public && !function.is_async {
                        public_output_name(&function.name.text, function.public)
                    } else {
                        None
                    },
                },
            );
        }
        signatures
    }

    fn resolve_type_ref_or_placeholder(&mut self, ty: &TypeRef) -> CheckedType {
        self.resolve_type_ref(ty).unwrap_or(CheckedType::Int)
    }

    fn collect_templates(
        &mut self,
        functions: &[FnDecl],
        canonical_names: &[String],
        declared: &BTreeMap<String, bool>,
    ) {
        self.templates.clear();
        self.invalid_templates.clear();
        let mut targets: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (function, canonical_name) in functions.iter().zip(canonical_names) {
            if !function_is_template(function) || !function.type_params.is_empty() {
                continue;
            }
            let source_name = source_function_name_from_group(&function.name.text);
            let invalid = function.public || function.name.text == "main" || function.is_async;
            if function.is_async {
                self.error(
                    codes::UNSUPPORTED,
                    "type",
                    function.span,
                    format!("template function `{source_name}` cannot be declared `async`"),
                );
            }
            if function.public {
                self.error(
                    codes::UNSUPPORTED,
                    "name",
                    function.span,
                    format!("template function `{source_name}` cannot be `pub`"),
                );
            }
            if function.name.text == "main" {
                self.error(
                    codes::INVALID_RETURN,
                    "type",
                    function.name.span,
                    "`main` must be `fn main()` returning Void with no parameters",
                );
            }
            if declared.contains_key(&function.name.text) {
                if invalid {
                    self.invalid_templates.insert(canonical_name.clone());
                }
                self.templates
                    .entry(canonical_name.clone())
                    .or_insert_with(|| function.clone());
                targets
                    .entry(function.name.text.clone())
                    .or_default()
                    .push(canonical_name.clone());
            }
        }

        let mut edges = Vec::new();
        for (function, canonical_name) in functions.iter().zip(canonical_names) {
            if !function_is_template(function) || !self.templates.contains_key(canonical_name) {
                continue;
            }
            let mut scan = TemplateBodyScan::new(&targets, canonical_name);
            scan.scan_block(&function.body);
            if let Some(span) = scan.await_span {
                self.error(
                    codes::INVALID_AWAIT,
                    "type",
                    span,
                    "template functions cannot contain `await`",
                );
                self.invalid_templates.insert(canonical_name.clone());
            }
            if let Some(span) = scan.spawn_span {
                self.error(
                    codes::UNSUPPORTED,
                    "type",
                    span,
                    "template functions cannot contain `spawn`",
                );
                self.invalid_templates.insert(canonical_name.clone());
            }
            edges.extend(scan.edges);
        }
        if !edges.is_empty() {
            self.check_recursion(&edges);
            self.invalid_templates.extend(functions_in_cycles(&edges));
        }
    }

    fn collect_generic_functions(&mut self, functions: &[FnDecl], canonical_names: &[String]) {
        self.generic_functions.clear();
        for (function, canonical_name) in functions.iter().zip(canonical_names) {
            if function.type_params.is_empty() {
                continue;
            }
            let source_name = source_function_name_from_group(&function.name.text);
            if function_is_template(function) {
                self.error(
                    codes::UNSUPPORTED,
                    "type",
                    function.span,
                    "generic template functions are not supported yet",
                );
                self.invalid_templates.insert(canonical_name.clone());
                continue;
            }
            if function.public {
                self.error(
                    codes::UNSUPPORTED,
                    "name",
                    function.span,
                    "generic functions cannot be `pub`",
                );
            }
            if function.name.text == "main" {
                self.error(
                    codes::INVALID_RETURN,
                    "type",
                    function.name.span,
                    "`main` cannot declare type parameters",
                );
            }
            if self
                .validate_type_params(&function.type_params, &format!("function `{source_name}`"))
                .is_none()
            {
                continue;
            }
            self.generic_functions
                .entry(function.name.text.clone())
                .or_default()
                .push(GenericFunctionTemplate {
                    function: function.clone(),
                    canonical_name: canonical_name.clone(),
                });
        }
    }

    fn check_namespace(&mut self, declaration: Option<&Name>) -> Option<String> {
        let name = declaration?;
        let text = &name.text;
        let mut characters = text.chars();
        let valid_start = characters
            .next()
            .is_some_and(|character| character.is_ascii_lowercase() || character == '_');
        let valid_rest = characters.all(|character| {
            character.is_ascii_lowercase()
                || character.is_ascii_digit()
                || character == '_'
                || character == '-'
        });
        let reserved =
            matches!(text.as_str(), "std" | "minecraft" | "bs") || text.starts_with("__bs");
        if !valid_start || !valid_rest || reserved {
            let message = if reserved {
                format!("namespace `{text}` is reserved")
            } else {
                format!("invalid namespace `{text}`")
            };
            let diagnostic =
                Diagnostic::error(codes::INVALID_NAMESPACE, "name", name.span, message).with_note(
                    "use lowercase ASCII letters, digits, `_`, or `-`; start with a letter or `_`",
                );
            self.diagnostics.push(diagnostic);
            return None;
        }
        Some(text.clone())
    }

    fn collect_imports(&mut self, program: &Program) {
        for declaration in &program.uses {
            let path = declaration.path.joined();
            let module = if path == "std.time" || path == "std.exe" || path == "std.anchor" {
                Some(path.clone())
            } else {
                None
            };
            let Some(module) = module else {
                let diagnostic = Diagnostic::error(
                    codes::UNKNOWN_IMPORT,
                    "name",
                    declaration.span,
                    format!("module `{path}` is not available in v0.1"),
                )
                .with_note("available modules are `std.time`, `std.exe`, and `std.anchor`");
                self.diagnostics.push(diagnostic);
                continue;
            };
            if !self.imports.insert(module.clone()) {
                self.error(
                    codes::DUPLICATE_IMPORT,
                    "name",
                    declaration.span,
                    format!("duplicate import of `{module}`"),
                );
            }
        }
    }

    fn collect_functions(
        &mut self,
        functions: &[FnDecl],
        namespace: Option<&Name>,
    ) -> BTreeMap<String, bool> {
        let mut declared = BTreeMap::new();
        let mut has_main = false;
        for function in functions {
            let valid_name =
                self.prevalidated_declarations || self.validate_function_name(&function.name);
            if !declared.contains_key(&function.name.text) && valid_name {
                declared.insert(function.name.text.clone(), function.public);
            }
            if function.name.text == "main" {
                if has_main {
                    self.error(
                        codes::ONLY_MAIN,
                        "name",
                        function.name.span,
                        "only one `fn main()` is allowed",
                    );
                } else {
                    has_main = true;
                }
            }
        }
        if !has_main {
            let span = namespace.map_or_else(Span::default, |name| name.span);
            self.error(
                codes::ONLY_MAIN,
                "name",
                span,
                "missing `fn main()` entry function",
            );
        }
        declared
    }

    fn validate_function_name(&mut self, name: &Name) -> bool {
        if let Some(diagnostic) = function_name_diagnostic(name) {
            self.diagnostics.push(diagnostic);
            false
        } else {
            true
        }
    }

    fn register_top_constants(
        &mut self,
        constants: &[ConstDecl],
        functions: &BTreeMap<String, bool>,
    ) {
        self.top_constants.clear();
        self.top_constant_values.clear();
        self.top_constant_state.clear();
        self.top_texts.clear();
        self.top_text_values.clear();
        self.top_text_state.clear();
        self.top_selectors.clear();
        self.top_selector_values.clear();
        self.top_nbt.clear();
        self.top_nbt_values.clear();
        self.top_nbt_state.clear();
        for declaration in constants {
            let name = declaration.name.text.clone();
            if !self.prevalidated_declarations && !self.validate_constant_name(&declaration.name) {
                continue;
            }
            if self.top_constants.contains_key(&name)
                || self.top_texts.contains_key(&name)
                || self.top_selectors.contains_key(&name)
                || self.top_nbt.contains_key(&name)
                || functions.contains_key(&name)
            {
                self.error(
                    codes::DUPLICATE_CONSTANT,
                    "name",
                    declaration.name.span,
                    format!("constant `{name}` conflicts with an existing declaration"),
                );
                continue;
            }
            match &declaration.value {
                ConstExpr::Int(_) | ConstExpr::Bool(_) => {
                    self.top_constants.insert(name, declaration.clone());
                }
                ConstExpr::Text(expression) => {
                    self.top_texts.insert(name, expression.clone());
                }
                ConstExpr::Selector(selector) => {
                    self.top_selectors.insert(name, selector.clone());
                }
                ConstExpr::Nbt(value) => {
                    self.top_nbt.insert(name, value.clone());
                }
            }
        }
    }

    fn resolve_top_constants(&mut self) {
        let names: Vec<String> = self.top_constants.keys().cloned().collect();
        for name in names {
            let span = Span::point(0);
            let _ = self.resolve_top_constant(&name, span);
        }
        let selectors = self.top_selectors.clone();
        for (name, selector) in selectors {
            if let Some(value) = self.resolve_selector(&selector) {
                self.top_selector_values.insert(name, value);
            }
        }
        let nbt_names: Vec<String> = self.top_nbt.keys().cloned().collect();
        for name in nbt_names {
            let span = Span::point(0);
            let _ = self.resolve_top_nbt(&name, span);
        }
        let text_entries: Vec<(String, Span)> = self
            .top_texts
            .iter()
            .map(|(name, expression)| (name.clone(), expression.span()))
            .collect();
        for (name, span) in text_entries {
            let _ = self.resolve_top_text(&name, span);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn collect_enums(&mut self, declarations: &[crate::ast::EnumDecl]) {
        self.enums.clear();
        self.generic_enums.clear();
        self.enum_instances.clear();
        for declaration in declarations {
            let name = declaration.name.text.clone();
            if is_builtin_type_name(&name) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    declaration.name.span,
                    format!("the built-in type `{name}` cannot be redeclared as an enum"),
                );
                continue;
            }
            let Some(type_params) = self.validate_type_params(&declaration.type_params, &name)
            else {
                continue;
            };
            if self.enums.contains_key(&name)
                || self.generic_enums.contains_key(&name)
                || self.structs.contains_key(&name)
                || self.generic_structs.contains_key(&name)
                || self.traits.contains_key(&name)
            {
                self.error(
                    codes::DUPLICATE_CONSTANT,
                    "name",
                    declaration.name.span,
                    format!("duplicate enum type `{name}`"),
                );
                continue;
            }
            let mut variants = BTreeMap::new();
            let mut discriminants = Vec::new();
            let mut next = 0_i32;
            for variant in &declaration.variants {
                let variant_name = variant.name.text.clone();
                if variants.contains_key(&variant_name) {
                    self.error(
                        codes::DUPLICATE_CONSTANT,
                        "name",
                        variant.name.span,
                        format!("duplicate variant `{variant_name}` in enum `{name}`"),
                    );
                    continue;
                }
                let value = if let Some(expression) = &variant.discriminant {
                    match self.evaluate_int_compile_time(expression, None) {
                        Some(ConstValue::Scalar(ScalarConstant {
                            value,
                            ty: CheckedType::Int,
                        })) => value,
                        Some(other) => {
                            self.error(
                                codes::INVALID_ARGUMENT,
                                "type",
                                expression.span(),
                                format!(
                                    "enum discriminants must be `Int`, found `{}`",
                                    other.ty().display()
                                ),
                            );
                            continue;
                        }
                        None => continue,
                    }
                } else {
                    next
                };
                if discriminants.contains(&value) {
                    self.error(
                        codes::DUPLICATE_CONSTANT,
                        "name",
                        variant.name.span,
                        format!(
                            "enum variant `{name}::{variant_name}` reuses discriminant {value}"
                        ),
                    );
                    continue;
                }
                variants.insert(variant_name, value);
                discriminants.push(value);
                next = value.wrapping_add(1);
            }
            discriminants.sort_unstable();
            let info = EnumInfo {
                variants,
                discriminants,
            };
            if type_params.is_empty() {
                self.enums.insert(name, info);
            } else {
                self.generic_enums.insert(
                    name.clone(),
                    GenericEnumTemplate {
                        params: type_params,
                        type_params: declaration.type_params.clone(),
                        info,
                    },
                );
            }
        }
    }

    fn validate_type_params(
        &mut self,
        parameters: &[TypeParamDecl],
        owner: &str,
    ) -> Option<Vec<String>> {
        let mut names = Vec::new();
        let mut seen = BTreeSet::new();
        let mut valid = true;
        for parameter in parameters {
            let name = parameter.name.text.clone();
            if !seen.insert(name.clone()) {
                self.error(
                    codes::DUPLICATE_VARIABLE,
                    "name",
                    parameter.name.span,
                    format!("duplicate type parameter `{name}` on `{owner}`"),
                );
                valid = false;
                continue;
            }
            if is_builtin_type_name(&name) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    parameter.name.span,
                    format!("the built-in type `{name}` cannot be used as a type parameter"),
                );
                valid = false;
                continue;
            }
            for bound in &parameter.bounds {
                let Some((trait_name, trait_args)) = trait_reference_parts(bound) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        bound_span(bound),
                        "a trait bound must name a trait",
                    );
                    valid = false;
                    continue;
                };
                match self.traits.get(&trait_name) {
                    Some(info) if info.type_params.len() == trait_args.len() => {}
                    Some(info) => {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            bound_span(bound),
                            format!(
                                "trait `{}` expects {} type argument(s), found {}",
                                display_type_name(&trait_name),
                                info.type_params.len(),
                                trait_args.len()
                            ),
                        );
                        valid = false;
                    }
                    None => {
                        self.error(
                            codes::UNKNOWN_NAME,
                            "name",
                            bound_span(bound),
                            format!(
                                "unknown trait `{}` in bound",
                                display_type_name(&trait_name)
                            ),
                        );
                        valid = false;
                    }
                }
            }
            names.push(name);
        }
        valid.then_some(names)
    }

    #[allow(clippy::too_many_lines)]
    fn collect_traits(&mut self, declarations: &[TraitDecl]) {
        self.traits.clear();
        let mut accepted = Vec::new();
        for declaration in declarations {
            let name = declaration.name.text.clone();
            if is_builtin_type_name(&name) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    declaration.name.span,
                    format!("the built-in type `{name}` cannot be redeclared as a trait"),
                );
                continue;
            }
            if let Some(previous) = self.traits.get(&name) {
                let span = previous.span;
                let _ = span;
                self.error(
                    codes::DUPLICATE_CONSTANT,
                    "name",
                    declaration.name.span,
                    format!("duplicate trait `{name}`"),
                );
                continue;
            }
            self.traits.insert(
                name.clone(),
                TraitInfo {
                    type_params: declaration.type_params.clone(),
                    supertraits: Vec::new(),
                    associated_types: Vec::new(),
                    methods: BTreeMap::new(),
                    span: declaration.span,
                },
            );
            accepted.push((declaration.clone(), name));
        }
        for (declaration, name) in accepted {
            let Some(type_params) =
                self.validate_type_params(&declaration.type_params, &format!("trait `{name}`"))
            else {
                self.traits.remove(&name);
                continue;
            };
            let _ = type_params;
            let mut valid = true;
            let mut supertraits = Vec::with_capacity(declaration.supertraits.len());
            for supertrait in &declaration.supertraits {
                let Some((trait_name, trait_args)) = trait_reference_parts(supertrait) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        bound_span(supertrait),
                        "a supertrait must name a trait",
                    );
                    valid = false;
                    continue;
                };
                match self.traits.get(&trait_name) {
                    Some(info) if info.type_params.len() == trait_args.len() => {
                        supertraits.push(supertrait.clone());
                    }
                    Some(info) => {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            bound_span(supertrait),
                            format!(
                                "supertrait `{}` expects {} type argument(s), found {}",
                                display_type_name(&trait_name),
                                info.type_params.len(),
                                trait_args.len()
                            ),
                        );
                        valid = false;
                    }
                    None => {
                        self.error(
                            codes::UNKNOWN_NAME,
                            "name",
                            bound_span(supertrait),
                            format!("unknown supertrait `{}`", display_type_name(&trait_name)),
                        );
                        valid = false;
                    }
                }
            }
            let mut associated_types = Vec::new();
            let mut associated_seen = BTreeSet::new();
            for associated in &declaration.associated_types {
                if !associated_seen.insert(associated.name.text.clone()) {
                    self.error(
                        codes::DUPLICATE_CONSTANT,
                        "name",
                        associated.name.span,
                        format!(
                            "duplicate associated type `{}` in trait `{name}`",
                            associated.name.text
                        ),
                    );
                    valid = false;
                    continue;
                }
                associated_types.push(associated.name.text.clone());
            }
            let trait_type_param_names: Vec<String> = declaration
                .type_params
                .iter()
                .map(|parameter| parameter.name.text.clone())
                .collect();
            let mut methods: BTreeMap<String, Vec<FnDecl>> = BTreeMap::new();
            let mut method_signatures: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
            for method in &declaration.methods {
                if method.public {
                    self.error(
                        codes::UNSUPPORTED,
                        "name",
                        method.span,
                        "trait methods cannot be `pub`; `pub` only marks top-level Minecraft functions",
                    );
                    valid = false;
                    continue;
                }
                if !self.prevalidated_declarations && method_name_diagnostic(&method.name).is_some()
                {
                    self.error(
                        codes::INVALID_FUNCTION_NAME,
                        "name",
                        method.name.span,
                        format!(
                            "method name `{}` cannot be used as a runtime function name",
                            method.name.text
                        ),
                    );
                    valid = false;
                    continue;
                }
                if method.params.iter().any(|parameter| {
                    matches!(
                        parameter.ty,
                        ParamType::Selector | ParamType::Text | ParamType::ConstInt
                    )
                }) {
                    self.error(
                        codes::UNSUPPORTED,
                        "type",
                        method.span,
                        "trait methods do not support compile-time parameters",
                    );
                    valid = false;
                    continue;
                }
                if self
                    .validate_type_params(
                        &method.type_params,
                        &format!("method `{name}::{}`", method.name.text),
                    )
                    .is_none()
                {
                    valid = false;
                    continue;
                }
                let signature_key = function_signature_key(method, &trait_type_param_names);
                if !method_signatures
                    .entry(method.name.text.clone())
                    .or_default()
                    .insert(signature_key)
                {
                    self.error(
                        codes::DUPLICATE_FUNCTION,
                        "name",
                        method.name.span,
                        format!(
                            "duplicate method signature `{}` in trait `{name}`",
                            method.name.text
                        ),
                    );
                    valid = false;
                    continue;
                }
                methods
                    .entry(method.name.text.clone())
                    .or_default()
                    .push(method.clone());
            }
            if valid && let Some(trait_info) = self.traits.get_mut(&name) {
                trait_info.supertraits = supertraits;
                trait_info.associated_types = associated_types;
                trait_info.methods = methods;
            }
        }
        self.check_trait_supertrait_cycles(declarations);
    }

    fn check_trait_supertrait_cycles(&mut self, declarations: &[TraitDecl]) {
        let mut spans = BTreeMap::new();
        for declaration in declarations {
            spans
                .entry(declaration.name.text.clone())
                .or_insert(declaration.span);
        }
        let names: Vec<String> = self.traits.keys().cloned().collect();
        for name in names {
            let mut stack = vec![(name.clone(), Vec::new())];
            let mut visited = BTreeSet::new();
            while let Some((current, mut path)) = stack.pop() {
                if !path.contains(&current) {
                    path.push(current.clone());
                }
                if let Some(info) = self.traits.get(&current) {
                    for supertrait in &info.supertraits {
                        let Some((super_name, _)) = trait_reference_parts(supertrait) else {
                            continue;
                        };
                        if super_name == name {
                            let span = spans.get(&name).copied().unwrap_or(info.span);
                            self.error(
                                codes::INVALID_ARGUMENT,
                                "type",
                                span,
                                format!("trait `{name}` has a supertrait cycle"),
                            );
                            return;
                        }
                        if visited.insert(super_name.clone()) {
                            stack.push((super_name, path.clone()));
                        }
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn collect_structs(&mut self, declarations: &[StructDecl]) {
        self.structs.clear();
        self.generic_structs.clear();
        self.invalid_generic_structs.clear();
        self.struct_instances.clear();
        let mut accepted = Vec::new();
        for declaration in declarations {
            let name = declaration.name.text.clone();
            if is_builtin_type_name(&name) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    declaration.name.span,
                    format!("the built-in type `{name}` cannot be redeclared as a struct"),
                );
                continue;
            }
            let Some(type_params) = self.validate_type_params(&declaration.type_params, &name)
            else {
                continue;
            };
            if self.enums.contains_key(&name)
                || self.generic_enums.contains_key(&name)
                || self.structs.contains_key(&name)
                || self.generic_structs.contains_key(&name)
                || self.traits.contains_key(&name)
            {
                self.error(
                    codes::DUPLICATE_CONSTANT,
                    "name",
                    declaration.name.span,
                    format!("duplicate type `{name}`"),
                );
                continue;
            }
            if declaration.fields.is_empty() {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    declaration.name.span,
                    format!("struct `{name}` must declare at least one field"),
                );
                continue;
            }
            let mut fields = Vec::new();
            let mut field_names = BTreeSet::new();
            let mut valid = true;
            for field in &declaration.fields {
                let field_name = field.name.text.clone();
                if !field_names.insert(field_name.clone()) {
                    self.error(
                        codes::DUPLICATE_VARIABLE,
                        "name",
                        field.name.span,
                        format!("duplicate field `{field_name}` in struct `{name}`"),
                    );
                    valid = false;
                    continue;
                }
                fields.push((field_name, field.ty.clone()));
            }
            if !valid {
                continue;
            }
            if type_params.is_empty() {
                self.structs.insert(name, StructInfo { fields: Vec::new() });
                accepted.push((declaration.clone(), fields));
            } else {
                self.generic_structs.insert(
                    name.clone(),
                    GenericStructTemplate {
                        params: type_params,
                        type_params: declaration.type_params.clone(),
                        fields,
                        span: declaration.span,
                    },
                );
            }
        }
        let generic_names: Vec<String> = self.generic_structs.keys().cloned().collect();
        for name in generic_names {
            if self.generic_struct_reaches_itself(&name)
                && let Some(declaration) = declarations
                    .iter()
                    .find(|declaration| declaration.name.text == name)
            {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    declaration.name.span,
                    format!(
                        "struct `{}` recursively contains itself without an `Array<T>` field",
                        display_type_name(&name)
                    ),
                );
                self.invalid_generic_structs.insert(name);
            }
        }
        for (declaration, raw_fields) in accepted {
            let name = declaration.name.text;
            let mut fields = Vec::with_capacity(raw_fields.len());
            for (field_name, ty_ref) in raw_fields {
                let Some(ty) = self.resolve_field_type(&ty_ref) else {
                    continue;
                };
                fields.push(StructFieldInfo {
                    name: field_name,
                    ty,
                });
            }
            self.structs.insert(name, StructInfo { fields });
        }
        let struct_names: Vec<String> = self.structs.keys().cloned().collect();
        for name in struct_names {
            if self.struct_reaches_itself(&name, false)
                && let Some(declaration) = declarations
                    .iter()
                    .find(|declaration| declaration.name.text == name)
            {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    declaration.name.span,
                    format!(
                        "struct `{name}` recursively contains itself without an `Array<T>` field"
                    ),
                );
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn generic_struct_reaches_itself(&self, target: &str) -> bool {
        let Some(template) = self.generic_structs.get(target) else {
            return false;
        };
        let mut stack = vec![target.to_owned()];
        template
            .fields
            .iter()
            .any(|(_, ty)| self.type_ref_reaches_generic_struct(ty, target, &mut stack))
    }

    fn type_ref_reaches_generic_struct(
        &self,
        ty: &TypeRef,
        target: &str,
        stack: &mut Vec<String>,
    ) -> bool {
        match ty {
            TypeRef::Array(_) | TypeRef::Named(_) | TypeRef::Int | TypeRef::Bool => false,
            TypeRef::Associated {
                base, trait_ref, ..
            } => {
                self.type_ref_reaches_generic_struct(base, target, stack)
                    || trait_ref.as_ref().is_some_and(|trait_ref| {
                        self.type_ref_reaches_generic_struct(trait_ref, target, stack)
                    })
            }
            TypeRef::Generic { path, args } => {
                let base = path.joined();
                if base == target {
                    return true;
                }
                let Some(template) = self.generic_structs.get(&base) else {
                    return false;
                };
                if stack.contains(&base) {
                    return false;
                }
                stack.push(base.clone());
                let mut bindings = BTreeMap::new();
                for (parameter, argument) in template.params.iter().zip(args) {
                    bindings.insert(parameter.clone(), argument.clone());
                }
                let reached = template.fields.iter().any(|(_, field_ty)| {
                    let substituted = substitute_type_ref(field_ty, &bindings);
                    self.type_ref_reaches_generic_struct(&substituted, target, stack)
                });
                stack.pop();
                reached
            }
        }
    }

    fn instantiate_struct(
        &mut self,
        base: &str,
        args: &[CheckedType],
        span: Span,
    ) -> Option<String> {
        if self.invalid_generic_structs.contains(base) {
            return None;
        }
        let template = self.generic_structs.get(base).cloned()?;
        if args.len() != template.params.len() {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                format!(
                    "generic type `{}` expects {} type argument(s), found {}",
                    display_type_name(base),
                    template.params.len(),
                    args.len()
                ),
            );
            return None;
        }
        let bindings: BTreeMap<String, CheckedType> = template
            .params
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        if !self.check_type_param_bounds(&template.type_params, &bindings, span) {
            return None;
        }
        let key = instance_type_name(base, args);
        if self.structs.contains_key(&key) {
            return Some(key);
        }
        self.structs
            .insert(key.clone(), StructInfo { fields: Vec::new() });
        self.struct_instances
            .insert(key.clone(), (base.to_owned(), args.to_vec()));
        let mut fields = Vec::with_capacity(template.fields.len());
        for (field_name, ty_ref) in &template.fields {
            let Some(ty) = self.resolve_type_ref_with(ty_ref, &bindings) else {
                continue;
            };
            fields.push(StructFieldInfo {
                name: field_name.clone(),
                ty,
            });
        }
        self.structs.insert(key.clone(), StructInfo { fields });
        if self.struct_reaches_itself(&key, false) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                template.span,
                format!(
                    "struct `{}` recursively contains itself without an `Array<T>` field",
                    display_type_name(&key)
                ),
            );
            return None;
        }
        Some(key)
    }

    fn instantiate_enum(
        &mut self,
        base: &str,
        args: Vec<CheckedType>,
        span: Span,
    ) -> Option<String> {
        let template = self.generic_enums.get(base).cloned()?;
        if args.len() != template.params.len() {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                format!(
                    "generic type `{}` expects {} type argument(s), found {}",
                    display_type_name(base),
                    template.params.len(),
                    args.len()
                ),
            );
            return None;
        }
        let bindings: BTreeMap<String, CheckedType> = template
            .params
            .iter()
            .cloned()
            .zip(args.iter().cloned())
            .collect();
        if !self.check_type_param_bounds(&template.type_params, &bindings, span) {
            return None;
        }
        let key = instance_type_name(base, &args);
        if !self.enums.contains_key(&key) {
            self.enums.insert(key.clone(), template.info);
            self.enum_instances
                .insert(key.clone(), (base.to_owned(), args));
        }
        Some(key)
    }

    fn resolve_field_type(&mut self, ty: &TypeRef) -> Option<CheckedType> {
        self.resolve_type_ref(ty)
    }

    fn struct_reaches_itself(&self, name: &str, through_arrays: bool) -> bool {
        let mut visited = BTreeSet::new();
        visited.insert(name.to_owned());
        self.struct_fields_reach(name, name, through_arrays, &mut visited)
    }

    fn struct_fields_reach(
        &self,
        current: &str,
        target: &str,
        through_arrays: bool,
        visited: &mut BTreeSet<String>,
    ) -> bool {
        let Some(info) = self.structs.get(current) else {
            return false;
        };
        info.fields
            .iter()
            .any(|field| self.type_reaches_struct(&field.ty, target, through_arrays, visited))
    }

    fn type_reaches_struct(
        &self,
        ty: &CheckedType,
        target: &str,
        through_arrays: bool,
        visited: &mut BTreeSet<String>,
    ) -> bool {
        match ty {
            CheckedType::Struct(child) => {
                if child == target {
                    return true;
                }
                if !visited.insert(child.clone()) {
                    return false;
                }
                self.struct_fields_reach(child, target, through_arrays, visited)
            }
            CheckedType::Array(inner) if through_arrays => {
                self.type_reaches_struct(inner, target, through_arrays, visited)
            }
            CheckedType::Array(_)
            | CheckedType::Int
            | CheckedType::Bool
            | CheckedType::Enum(_)
            | CheckedType::Task(_) => false,
        }
    }

    fn struct_leaves(&self, name: &str) -> Vec<String> {
        let mut leaves = Vec::new();
        self.collect_struct_leaves(name, "", &mut leaves);
        leaves
    }

    fn collect_struct_leaves(&self, name: &str, prefix: &str, leaves: &mut Vec<String>) {
        let Some(info) = self.structs.get(name) else {
            return;
        };
        for field in &info.fields {
            let path = if prefix.is_empty() {
                field.name.clone()
            } else {
                format!("{prefix}.{}", field.name)
            };
            match &field.ty {
                CheckedType::Struct(child) => {
                    self.collect_struct_leaves(child, &path, leaves);
                }
                CheckedType::Int
                | CheckedType::Bool
                | CheckedType::Enum(_)
                | CheckedType::Task(_) => leaves.push(path),
                CheckedType::Array(_) => {}
            }
        }
    }

    fn compare_shape(&self, ty: &CheckedType) -> Option<AnalyzedCompareShape> {
        self.compare_shape_with_stack(ty, &mut Vec::new())
    }

    fn compare_shape_with_stack(
        &self,
        ty: &CheckedType,
        stack: &mut Vec<String>,
    ) -> Option<AnalyzedCompareShape> {
        match ty {
            CheckedType::Int | CheckedType::Bool | CheckedType::Enum(_) => {
                Some(AnalyzedCompareShape::Scalar)
            }
            CheckedType::Task(_) => None,
            CheckedType::Struct(name) => {
                if stack.contains(name) {
                    return Some(AnalyzedCompareShape::StructRef(name.clone()));
                }
                let info = self.structs.get(name)?;
                let recursive = self.struct_reaches_itself(name, true);
                if recursive {
                    stack.push(name.clone());
                }
                let mut fields = Vec::with_capacity(info.fields.len());
                for field in &info.fields {
                    fields.push((
                        field.name.clone(),
                        self.compare_shape_with_stack(&field.ty, stack)?,
                    ));
                }
                if recursive {
                    stack.pop();
                    Some(AnalyzedCompareShape::NamedStruct {
                        name: name.clone(),
                        fields,
                    })
                } else {
                    Some(AnalyzedCompareShape::Struct(fields))
                }
            }
            CheckedType::Array(inner) => Some(AnalyzedCompareShape::Array(Box::new(
                self.compare_shape_with_stack(inner, stack)?,
            ))),
        }
    }

    fn compare_shape_has_array(shape: &AnalyzedCompareShape) -> bool {
        match shape {
            AnalyzedCompareShape::Scalar => false,
            AnalyzedCompareShape::Struct(fields)
            | AnalyzedCompareShape::NamedStruct { fields, .. } => fields
                .iter()
                .any(|(_, field)| Self::compare_shape_has_array(field)),
            AnalyzedCompareShape::StructRef(_) | AnalyzedCompareShape::Array(_) => true,
        }
    }

    fn validate_constant_name(&mut self, name: &Name) -> bool {
        if let Some(diagnostic) = constant_name_diagnostic(name) {
            self.diagnostics.push(diagnostic);
            false
        } else {
            true
        }
    }

    fn check_local_constant(
        &mut self,
        declaration: &ConstDecl,
        functions: &BTreeMap<String, bool>,
    ) {
        let name = declaration.name.text.clone();
        if !self.validate_constant_name(&declaration.name) {
            return;
        }
        if self.local_constants.contains_key(&name)
            || self.local_texts.contains_key(&name)
            || self.local_selectors.contains_key(&name)
            || self.local_nbt.contains_key(&name)
            || self.variables.contains_key(&name)
            || self.anchors.contains_key(&name)
            || self.top_constants.contains_key(&name)
            || self.top_texts.contains_key(&name)
            || self.top_selectors.contains_key(&name)
            || self.top_nbt.contains_key(&name)
            || functions.contains_key(&name)
        {
            self.error(
                codes::DUPLICATE_CONSTANT,
                "name",
                declaration.name.span,
                format!("constant `{name}` conflicts with an existing declaration"),
            );
            return;
        }
        match &declaration.value {
            ConstExpr::Int(_) | ConstExpr::Bool(_) => {
                if let Some(value) = self.evaluate_value_const_declaration(declaration) {
                    self.local_constants.insert(name, value);
                }
            }
            ConstExpr::Text(expression) => {
                if let Some(value) = self.evaluate_text_expr(expression) {
                    self.local_texts.insert(name, value);
                }
            }
            ConstExpr::Selector(selector) => {
                if self.hook_entity_bindings.contains(&name) {
                    self.error(
                        codes::DUPLICATE_CONSTANT,
                        "name",
                        declaration.name.span,
                        format!("selector constant `{name}` conflicts with a hook entity binding"),
                    );
                    return;
                }
                if let Some(value) = self.resolve_selector(selector) {
                    self.local_selectors.insert(name, value);
                }
            }
            ConstExpr::Nbt(value) => {
                if self.hook_entity_bindings.contains(&name) {
                    self.error(
                        codes::DUPLICATE_CONSTANT,
                        "name",
                        declaration.name.span,
                        format!("NBT constant `{name}` conflicts with a hook entity binding"),
                    );
                    return;
                }
                if let Some(value) = self.resolve_nbt_expr(value) {
                    self.local_nbt.insert(name, value);
                }
            }
        }
    }

    fn declaration_traits_for(&self, canonical_name: &str) -> BTreeSet<String> {
        let Some(imports) = self.declaration_imports.as_ref() else {
            return self.traits.keys().cloned().collect();
        };
        let base_name = overload_base_name(canonical_name);
        if let Some(found) = imports.declaration_traits.get(canonical_name) {
            return found.clone();
        }
        if let Some(found) = imports.declaration_traits.get(base_name) {
            return found.clone();
        }
        if let Some(found) = self.specialization_traits.get(canonical_name) {
            return found.clone();
        }
        if let Some(prefix) = canonical_module_prefix(canonical_name) {
            if let Some((_, found)) = imports
                .declaration_traits
                .iter()
                .find(|(name, _)| name.starts_with(&prefix))
            {
                return found.clone();
            }
            if let Some((_, found)) = self
                .specialization_traits
                .iter()
                .find(|(name, _)| name.starts_with(&prefix))
            {
                return found.clone();
            }
        }
        self.traits.keys().cloned().collect()
    }

    fn declaration_imports_for(&self, canonical_name: &str) -> Option<BTreeSet<String>> {
        let imports = self.declaration_imports.as_ref()?;
        let base_name = overload_base_name(canonical_name);
        if let Some(found) = imports.function_imports.get(canonical_name) {
            return Some(found.clone());
        }
        if let Some(found) = imports.function_imports.get(base_name) {
            return Some(found.clone());
        }
        if let Some(found) = imports.template_imports.get(canonical_name) {
            return Some(found.clone());
        }
        if let Some(found) = imports.template_imports.get(base_name) {
            return Some(found.clone());
        }
        if let Some(found) = self.specialization_imports.get(canonical_name) {
            return Some(found.clone());
        }
        if let Some(prefix) = canonical_module_prefix(canonical_name) {
            for (name, found) in &imports.function_imports {
                if name.starts_with(&prefix) {
                    return Some(found.clone());
                }
            }
            for (name, found) in &imports.template_imports {
                if name.starts_with(&prefix) {
                    return Some(found.clone());
                }
            }
        }
        Some(BTreeSet::new())
    }

    #[allow(clippy::too_many_arguments)]
    fn analyze_declaration(
        &mut self,
        function: &FnDecl,
        canonical_name: &str,
        label: &str,
        root_namespace: &str,
        declared: &BTreeMap<String, bool>,
        context: DeclarationContext,
    ) -> Option<AnalyzedFunction> {
        self.visible_traits = self.declaration_traits_for(canonical_name);
        self.type_bindings = context.type_bindings;
        self.associated_types = context.associated_types;
        self.self_type_binding = context.self_type;
        self.current_trait_name = context.trait_origin;
        let receiver_type = context.receiver_type;
        self.local_constants.clear();
        self.local_texts.clear();
        self.local_selectors.clear();
        self.local_nbt.clear();
        self.variables.clear();
        self.local_types.clear();
        self.next_local = 0;
        self.anchors.clear();
        self.next_anchor = 0;
        self.current_function.clear();
        self.current_function.push_str(canonical_name);
        self.current_function_is_async = function.is_async;
        self.in_while_condition = false;
        self.await_prelude.clear();
        self.namespace = canonical_namespace(canonical_name, root_namespace);
        self.definition_namespace.clone_from(&self.namespace);
        if let Some(imports) = self.declaration_imports_for(canonical_name) {
            self.imports = imports;
        }
        let signature = self.signatures.get(canonical_name).cloned()?;
        self.return_type.clone_from(&signature.return_type);
        self.control_depth = 0;
        if canonical_name == "main" && (!function.params.is_empty() || self.return_type.is_some()) {
            self.error(
                codes::INVALID_RETURN,
                "type",
                function.name.span,
                "`main` must be `fn main()` returning Void with no parameters",
            );
        }
        let offset = usize::from(receiver_type.is_some());
        if let Some(receiver_type) = receiver_type {
            let slot = self.next_local;
            self.next_local += 1;
            self.local_types.insert(slot, receiver_type.clone());
            self.variables.insert(
                "self".to_owned(),
                LocalVariable {
                    slot,
                    ty: receiver_type,
                },
            );
        }
        self.bind_parameters(function, &signature, declared, offset);
        let statements = self.check_statements(&function.body.statements, declared);
        if self.return_type.is_some() && !statements_always_return(&statements) {
            self.error(
                codes::MISSING_RETURN,
                "type",
                function.name.span,
                format!("{label} must return a value on every path"),
            );
        }
        let parameter_types = signature
            .parameter_types
            .iter()
            .filter_map(|parameter| match parameter {
                SignatureParameter::Runtime(ty) => Some(ty.clone()),
                SignatureParameter::Selector
                | SignatureParameter::Text
                | SignatureParameter::ConstInt => None,
            })
            .collect::<Vec<_>>();
        Some(AnalyzedFunction {
            name: canonical_name.to_owned(),
            namespace: self.namespace.clone(),
            public_name: self
                .public_name_overrides
                .get(canonical_name)
                .cloned()
                .or_else(|| canonical_public_name(canonical_name, function.public)),
            public: function.public,
            is_async: function.is_async,
            statements,
            local_count: self.next_local,
            parameter_count: u32::try_from(parameter_types.len()).unwrap_or(u32::MAX),
            parameter_types,
            local_types: self.collect_local_types(),
            anchor_count: self.next_anchor,
            return_type: self.return_type.clone(),
            span: function.span,
        })
    }

    fn collect_local_types(&self) -> Vec<CheckedType> {
        (0..self.next_local)
            .map(|slot| {
                self.local_types
                    .get(&slot)
                    .cloned()
                    .unwrap_or(CheckedType::Int)
            })
            .collect()
    }

    fn type_base_name(&self, name: &str) -> String {
        if let Some((base, _)) = self.struct_instances.get(name) {
            return base.clone();
        }
        if let Some((base, _)) = self.enum_instances.get(name) {
            return base.clone();
        }
        if name.starts_with("Array<") {
            return "Array".to_owned();
        }
        name.to_owned()
    }

    fn concrete_method_signature_conflict(
        &self,
        type_name: &str,
        method: &str,
        signature_key: &str,
    ) -> bool {
        self.methods
            .get(&(type_name.to_owned(), method.to_owned()))
            .is_some_and(|entries| {
                entries
                    .iter()
                    .any(|entry| entry.signature_key == signature_key)
            })
    }

    fn generic_method_signature_conflict(
        &self,
        type_name: &str,
        method: &str,
        signature_key: &str,
    ) -> bool {
        self.generic_methods
            .get(&(type_name.to_owned(), method.to_owned()))
            .is_some_and(|templates| {
                templates
                    .iter()
                    .any(|template| template.signature_key == signature_key)
            })
    }

    fn validate_impl_method_header(
        &mut self,
        method: &FnDecl,
        impl_params: &[String],
        owner: &str,
    ) -> Option<Vec<String>> {
        if method.public {
            self.error(
                codes::UNSUPPORTED,
                "name",
                method.span,
                "impl methods cannot be `pub`; `pub` only marks top-level Minecraft functions",
            );
            return None;
        }
        if !self.prevalidated_declarations && !self.validate_method_name(&method.name) {
            return None;
        }
        if function_is_template(method) {
            self.error(
                codes::UNSUPPORTED,
                "type",
                method.span,
                "impl methods do not support compile-time parameters yet",
            );
            return None;
        }
        let method_params = self.validate_type_params(
            &method.type_params,
            &format!("method `{owner}::{}`", method.name.text),
        )?;
        let mut valid = true;
        for parameter in &method_params {
            if impl_params.contains(parameter) {
                self.error(
                    codes::DUPLICATE_VARIABLE,
                    "name",
                    method.name.span,
                    format!(
                        "type parameter `{parameter}` on `{}` shadows an impl type parameter",
                        method.name.text
                    ),
                );
                valid = false;
            }
        }
        valid.then_some(method_params)
    }

    #[allow(clippy::too_many_lines)]
    fn register_trait_impl_heads(&mut self, impls: &[ImplDecl]) {
        self.trait_impls.clear();
        self.trait_impl_indices.clear();
        for (impl_index, implementation) in impls.iter().enumerate() {
            let Some(trait_ref) = &implementation.trait_ref else {
                continue;
            };
            let Some((trait_name, trait_args)) = trait_reference_parts(trait_ref) else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    bound_span(trait_ref),
                    "trait impl must name a trait",
                );
                continue;
            };
            let Some(trait_info) = self.traits.get(&trait_name).cloned() else {
                self.error(
                    codes::UNKNOWN_NAME,
                    "name",
                    bound_span(trait_ref),
                    format!("unknown trait `{}`", display_type_name(&trait_name)),
                );
                continue;
            };
            if trait_info.type_params.len() != trait_args.len() {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    bound_span(trait_ref),
                    format!(
                        "trait `{}` expects {} type argument(s), found {}",
                        display_type_name(&trait_name),
                        trait_info.type_params.len(),
                        trait_args.len()
                    ),
                );
                continue;
            }
            let target_display = implementation_target_display(implementation);
            let Some(impl_params) = self.validate_type_params(
                &implementation.type_params,
                &format!(
                    "impl `{} for {target_display}`",
                    display_type_name(&trait_name)
                ),
            ) else {
                continue;
            };
            let mut associated_types = BTreeMap::new();
            let mut valid = true;
            for associated in &implementation.associated_types {
                if !trait_info.associated_types.contains(&associated.name.text) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        associated.span,
                        format!(
                            "trait `{}` has no associated type `{}`",
                            display_type_name(&trait_name),
                            associated.name.text
                        ),
                    );
                    valid = false;
                    continue;
                }
                if associated_types
                    .insert(associated.name.text.clone(), associated.ty.clone())
                    .is_some()
                {
                    self.error(
                        codes::DUPLICATE_CONSTANT,
                        "name",
                        associated.name.span,
                        format!(
                            "duplicate associated type `{}` in impl of trait `{}`",
                            associated.name.text,
                            display_type_name(&trait_name)
                        ),
                    );
                    valid = false;
                }
            }
            for required in &trait_info.associated_types {
                if !associated_types.contains_key(required) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        implementation.span,
                        format!(
                            "impl of trait `{}` for `{target_display}` must define associated type `{required}`",
                            display_type_name(&trait_name)
                        ),
                    );
                    valid = false;
                }
            }
            if !valid {
                continue;
            }
            let target = implementation_target_type_ref(implementation);
            let entry_index = self.trait_impls.len();
            self.trait_impls.push(TraitImplEntry {
                trait_name,
                trait_args,
                impl_params,
                impl_type_params: implementation.type_params.clone(),
                target,
                associated_types,
                span: implementation.span,
            });
            self.trait_impl_indices.insert(impl_index, entry_index);
        }
        self.check_trait_impl_overlaps();
    }

    fn check_trait_impl_overlaps(&mut self) {
        let entries = self.trait_impls.clone();
        for left_index in 0..entries.len() {
            for right_index in (left_index + 1)..entries.len() {
                let left = &entries[left_index];
                let right = &entries[right_index];
                if left.trait_name != right.trait_name {
                    continue;
                }
                if !type_patterns_overlap(
                    &left.target,
                    &left.impl_params,
                    &right.target,
                    &right.impl_params,
                ) {
                    continue;
                }
                if left.trait_args.len() != right.trait_args.len()
                    || !left.trait_args.iter().zip(&right.trait_args).all(
                        |(left_args, right_args)| {
                            type_patterns_overlap(
                                left_args,
                                &left.impl_params,
                                right_args,
                                &right.impl_params,
                            )
                        },
                    )
                {
                    continue;
                }
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    right.span,
                    format!(
                        "conflicting trait impl of `{}` overlaps another implementation",
                        display_type_name(&left.trait_name)
                    ),
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    fn validate_trait_method_signature(
        &mut self,
        entry: &TraitImplEntry,
        trait_info: &TraitInfo,
        trait_method: &FnDecl,
        impl_method: &FnDecl,
        target_ref: &TypeRef,
    ) -> bool {
        if trait_method.is_async != impl_method.is_async {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                impl_method.span,
                format!(
                    "method `{}` must match the async marker of trait `{}`",
                    impl_method.name.text,
                    display_type_name(&entry.trait_name)
                ),
            );
            return false;
        }
        if trait_method.receiver.is_some() != impl_method.receiver.is_some() {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                impl_method.span,
                format!(
                    "method `{}` must match the `self` receiver of trait `{}`",
                    impl_method.name.text,
                    display_type_name(&entry.trait_name)
                ),
            );
            return false;
        }
        if trait_method.type_params.len() != impl_method.type_params.len() {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                impl_method.span,
                format!(
                    "method `{}` has the wrong number of type parameters for trait `{}`",
                    impl_method.name.text,
                    display_type_name(&entry.trait_name)
                ),
            );
            return false;
        }
        if trait_method.params.len() != impl_method.params.len() {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                impl_method.span,
                format!(
                    "method `{}` has the wrong number of parameters for trait `{}`",
                    impl_method.name.text,
                    display_type_name(&entry.trait_name)
                ),
            );
            return false;
        }
        let mut trait_type_params: BTreeMap<String, TypeRef> = trait_info
            .type_params
            .iter()
            .map(|parameter| parameter.name.text.clone())
            .zip(entry.trait_args.iter().cloned())
            .collect();
        for (trait_parameter, impl_parameter) in trait_method
            .type_params
            .iter()
            .zip(&impl_method.type_params)
        {
            let text = impl_parameter.name.text.clone();
            let span = impl_parameter.name.span;
            trait_type_params.insert(
                trait_parameter.name.text.clone(),
                TypeRef::Named(Path {
                    segments: vec![Name { text, span }],
                    span,
                }),
            );
        }
        let impl_type_params = BTreeMap::new();
        let mut valid = true;
        for (trait_parameter, impl_parameter) in trait_method.params.iter().zip(&impl_method.params)
        {
            let (ParamType::Value(trait_ty), ParamType::Value(impl_ty)) =
                (&trait_parameter.ty, &impl_parameter.ty)
            else {
                valid = false;
                continue;
            };
            let trait_ty = signature_substitute_type_ref(
                trait_ty,
                &trait_type_params,
                target_ref,
                &entry.associated_types,
                Some(&entry.trait_name),
            );
            let impl_ty = signature_substitute_type_ref(
                impl_ty,
                &impl_type_params,
                target_ref,
                &entry.associated_types,
                Some(&entry.trait_name),
            );
            if signature_type_string(&trait_ty) != signature_type_string(&impl_ty) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    impl_parameter.span,
                    format!(
                        "method `{}` parameter `{}` does not match trait `{}`",
                        impl_method.name.text,
                        impl_parameter.name.text,
                        display_type_name(&entry.trait_name)
                    ),
                );
                valid = false;
            }
        }
        let trait_return = match &trait_method.return_type {
            ValueType::Void => None,
            ValueType::Value(ty) => Some(signature_substitute_type_ref(
                ty,
                &trait_type_params,
                target_ref,
                &entry.associated_types,
                Some(&entry.trait_name),
            )),
        };
        let impl_return = match &impl_method.return_type {
            ValueType::Void => None,
            ValueType::Value(ty) => Some(signature_substitute_type_ref(
                ty,
                &impl_type_params,
                target_ref,
                &entry.associated_types,
                Some(&entry.trait_name),
            )),
        };
        let trait_return = trait_return.as_ref().map(signature_type_string);
        let impl_return = impl_return.as_ref().map(signature_type_string);
        if trait_return != impl_return {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                impl_method.span,
                format!(
                    "method `{}` return type does not match trait `{}`",
                    impl_method.name.text,
                    display_type_name(&entry.trait_name)
                ),
            );
            valid = false;
        }
        for (trait_parameter, impl_parameter) in trait_method
            .type_params
            .iter()
            .zip(&impl_method.type_params)
        {
            if trait_parameter.bounds.len() != impl_parameter.bounds.len() {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    impl_method.span,
                    format!(
                        "type parameter `{}` on method `{}` does not match trait `{}`",
                        impl_parameter.name.text,
                        impl_method.name.text,
                        display_type_name(&entry.trait_name)
                    ),
                );
                valid = false;
                continue;
            }
            for (trait_bound, impl_bound) in
                trait_parameter.bounds.iter().zip(&impl_parameter.bounds)
            {
                let trait_bound = signature_substitute_type_ref(
                    trait_bound,
                    &trait_type_params,
                    target_ref,
                    &entry.associated_types,
                    Some(&entry.trait_name),
                );
                let impl_bound = signature_substitute_type_ref(
                    impl_bound,
                    &impl_type_params,
                    target_ref,
                    &entry.associated_types,
                    Some(&entry.trait_name),
                );
                if signature_type_string(&trait_bound) != signature_type_string(&impl_bound) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        impl_method.span,
                        format!(
                            "type parameter `{}` bounds on method `{}` do not match trait `{}`",
                            impl_parameter.name.text,
                            impl_method.name.text,
                            display_type_name(&entry.trait_name)
                        ),
                    );
                    valid = false;
                }
            }
        }
        valid
    }

    #[allow(clippy::too_many_lines)]
    fn collect_trait_impl(
        &mut self,
        implementation: &ImplDecl,
        entry: &TraitImplEntry,
        root_namespace: &str,
    ) {
        let Some(trait_info) = self.traits.get(&entry.trait_name).cloned() else {
            return;
        };
        let impl_params = entry.impl_params.clone();
        let target_base = implementation.target.joined();
        let target_display = implementation_target_display(implementation);
        let mut provided: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (index, method) in implementation.methods.iter().enumerate() {
            if !trait_info.methods.contains_key(&method.name.text) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    method.name.span,
                    format!(
                        "method `{}` is not a member of trait `{}`",
                        method.name.text,
                        display_type_name(&entry.trait_name)
                    ),
                );
                continue;
            }
            if self
                .validate_impl_method_header(method, &impl_params, &target_display)
                .is_none()
            {
                continue;
            }
            let signature_key = function_signature_key(method, &impl_params);
            let duplicate = provided.get(&method.name.text).is_some_and(|indices| {
                indices.iter().any(|&existing| {
                    function_signature_key(&implementation.methods[existing], &impl_params)
                        == signature_key
                })
            });
            if duplicate {
                self.error(
                    codes::DUPLICATE_FUNCTION,
                    "name",
                    method.name.span,
                    format!("duplicate method signature `{}`", method.name.text),
                );
                continue;
            }
            provided
                .entry(method.name.text.clone())
                .or_default()
                .push(index);
        }
        let mut used = vec![false; implementation.methods.len()];
        let mut method_defs = Vec::new();
        for (method_name, trait_methods) in &trait_info.methods {
            for trait_method in trait_methods {
                let mut matched = None;
                if let Some(indices) = provided.get(method_name) {
                    for &index in indices {
                        if used[index] {
                            continue;
                        }
                        let impl_method = &implementation.methods[index];
                        let mut probe = self.clone();
                        let before = probe.diagnostics.len();
                        let valid = probe.validate_trait_method_signature(
                            entry,
                            &trait_info,
                            trait_method,
                            impl_method,
                            &entry.target,
                        );
                        if valid && probe.diagnostics.len() == before {
                            matched = Some(index);
                            break;
                        }
                    }
                }
                if let Some(index) = matched {
                    used[index] = true;
                    method_defs.push((implementation.methods[index].clone(), false));
                } else if trait_method.has_body {
                    if self
                        .validate_impl_method_header(trait_method, &impl_params, &target_display)
                        .is_none()
                    {
                        continue;
                    }
                    method_defs.push((trait_method.clone(), true));
                } else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        implementation.span,
                        format!(
                            "missing required method `{method_name}` in impl of trait `{}` for `{target_display}`",
                            display_type_name(&entry.trait_name)
                        ),
                    );
                }
            }
        }
        for indices in provided.values() {
            for &index in indices {
                if used[index] {
                    continue;
                }
                let impl_method = &implementation.methods[index];
                if let Some(trait_method) = trait_info
                    .methods
                    .get(&impl_method.name.text)
                    .and_then(|methods| methods.first())
                {
                    let _ = self.validate_trait_method_signature(
                        entry,
                        &trait_info,
                        trait_method,
                        impl_method,
                        &entry.target,
                    );
                }
            }
        }
        if !impl_params.is_empty() {
            let is_array_target = target_base == "Array";
            let is_generic_target = self.generic_structs.contains_key(&target_base)
                || self.generic_enums.contains_key(&target_base)
                || is_array_target;
            if !is_generic_target {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    implementation.target.span,
                    format!(
                        "type parameters on `impl` require a generic target type, found `{target_display}`"
                    ),
                );
                return;
            }
            let expected_arity = self
                .generic_structs
                .get(&target_base)
                .map(|template| template.params.len())
                .or_else(|| {
                    self.generic_enums
                        .get(&target_base)
                        .map(|template| template.params.len())
                })
                .or_else(|| is_array_target.then_some(1));
            if expected_arity != Some(implementation.target_args.len()) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    implementation.target.span,
                    format!(
                        "generic type `{target_display}` expects {} type argument(s), found {}",
                        expected_arity.unwrap_or(0),
                        implementation.target_args.len()
                    ),
                );
                return;
            }
            let mut valid = true;
            for parameter in &impl_params {
                if !implementation
                    .target_args
                    .iter()
                    .any(|argument| type_ref_mentions_name(argument, parameter))
                {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        implementation.span,
                        format!(
                            "type parameter `{parameter}` is not used in the impl target `{target_display}`"
                        ),
                    );
                    valid = false;
                }
            }
            if !valid {
                return;
            }
            for (method, is_default) in method_defs {
                let signature_key = function_signature_key(&method, &impl_params);
                if self.generic_method_signature_conflict(
                    &target_base,
                    &method.name.text,
                    &signature_key,
                ) {
                    self.error(
                        codes::DUPLICATE_FUNCTION,
                        "name",
                        method.name.span,
                        format!(
                            "duplicate method signature `{}` on type `{target_display}`",
                            method.name.text
                        ),
                    );
                    continue;
                }
                let has_receiver = method.receiver.is_some();
                let declaration_key = method_function_name(&target_base, &method.name.text);
                self.generic_methods
                    .entry((target_base.clone(), method.name.text.clone()))
                    .or_default()
                    .push(GenericMethodTemplate {
                        base_type: target_base.clone(),
                        self_type: None,
                        impl_params: impl_params.clone(),
                        impl_type_params: entry.impl_type_params.clone(),
                        target_args: implementation.target_args.clone(),
                        method,
                        has_receiver,
                        declaration_key,
                        signature_key,
                        trait_origin: Some(entry.trait_name.clone()),
                        trait_args: entry.trait_args.clone(),
                        associated_types: entry.associated_types.clone(),
                        trait_type_params: trait_info.type_params.clone(),
                        is_default,
                    });
            }
            return;
        }
        let Some(receiver_type) = self.resolve_type_ref(&entry.target) else {
            return;
        };
        let type_name = method_type_key(&receiver_type);
        let type_display = receiver_type.display();
        let mut trait_param_bindings = BTreeMap::new();
        for (parameter, argument) in trait_info.type_params.iter().zip(&entry.trait_args) {
            let Some(resolved) = self.resolve_type_ref(argument) else {
                return;
            };
            trait_param_bindings.insert(parameter.name.text.clone(), resolved);
        }
        if !self.check_type_param_bounds(
            &trait_info.type_params,
            &trait_param_bindings,
            implementation.span,
        ) {
            return;
        }
        let saved_self = self.self_type_binding.replace(receiver_type.clone());
        let saved_associated = std::mem::take(&mut self.associated_types);
        let saved_trait = self.current_trait_name.replace(entry.trait_name.clone());
        let saved_bindings = std::mem::take(&mut self.type_bindings);
        let mut associated_resolved = BTreeMap::new();
        let mut associated_ok = true;
        for (name, definition) in &entry.associated_types {
            match self.resolve_type_ref(definition) {
                Some(resolved) => {
                    associated_resolved.insert(name.clone(), resolved);
                }
                None => associated_ok = false,
            }
        }
        self.self_type_binding = saved_self;
        self.associated_types = saved_associated;
        self.current_trait_name = saved_trait;
        self.type_bindings = saved_bindings;
        if !associated_ok {
            return;
        }
        for (method, is_default) in method_defs {
            let has_receiver = method.receiver.is_some();
            if !method.type_params.is_empty() {
                let signature_key = function_signature_key(&method, &[]);
                if self.generic_method_signature_conflict(
                    &type_name,
                    &method.name.text,
                    &signature_key,
                ) {
                    self.error(
                        codes::DUPLICATE_FUNCTION,
                        "name",
                        method.name.span,
                        format!(
                            "duplicate method signature `{}` on type `{type_display}`",
                            method.name.text
                        ),
                    );
                    continue;
                }
                let declaration_key = method_function_name(&target_base, &method.name.text);
                self.generic_methods
                    .entry((type_name.clone(), method.name.text.clone()))
                    .or_default()
                    .push(GenericMethodTemplate {
                        base_type: target_base.clone(),
                        self_type: Some(receiver_type.clone()),
                        impl_params: Vec::new(),
                        impl_type_params: implementation.type_params.clone(),
                        target_args: Vec::new(),
                        method,
                        has_receiver,
                        declaration_key,
                        signature_key,
                        trait_origin: Some(entry.trait_name.clone()),
                        trait_args: entry.trait_args.clone(),
                        associated_types: entry.associated_types.clone(),
                        trait_type_params: trait_info.type_params.clone(),
                        is_default,
                    });
                continue;
            }
            let saved_self = self.self_type_binding.replace(receiver_type.clone());
            let saved_associated =
                std::mem::replace(&mut self.associated_types, associated_resolved.clone());
            let saved_trait = self.current_trait_name.replace(entry.trait_name.clone());
            let saved_bindings = std::mem::replace(
                &mut self.type_bindings,
                if is_default {
                    trait_param_bindings.clone()
                } else {
                    BTreeMap::new()
                },
            );
            let mut parameter_types = Vec::with_capacity(method.params.len() + 1);
            if has_receiver {
                parameter_types.push(SignatureParameter::Runtime(receiver_type.clone()));
            }
            let mut valid = true;
            for parameter in &method.params {
                match &parameter.ty {
                    ParamType::Value(ty) => {
                        if let Some(checked) = self.resolve_type_ref(ty) {
                            parameter_types.push(SignatureParameter::Runtime(checked));
                        } else {
                            valid = false;
                            break;
                        }
                    }
                    ParamType::Selector | ParamType::Text | ParamType::ConstInt => {
                        self.error(
                            codes::UNSUPPORTED,
                            "type",
                            parameter.span,
                            "trait impl methods do not support compile-time parameter types",
                        );
                        valid = false;
                        break;
                    }
                }
            }
            let return_type = if valid {
                match &method.return_type {
                    ValueType::Void => None,
                    ValueType::Value(ty) => self.resolve_type_ref(ty).map_or_else(
                        || {
                            valid = false;
                            None
                        },
                        Some,
                    ),
                }
            } else {
                None
            };
            self.self_type_binding = saved_self;
            self.associated_types = saved_associated;
            self.current_trait_name = saved_trait;
            self.type_bindings = saved_bindings;
            if !valid {
                continue;
            }
            let signature_key = format!(
                "recv{}:{}",
                usize::from(has_receiver),
                signature_parameter_list_key(&parameter_types)
            );
            if self.concrete_method_signature_conflict(
                &type_name,
                &method.name.text,
                &signature_key,
            ) || self.generic_method_signature_conflict(
                &type_name,
                &method.name.text,
                &signature_key,
            ) {
                self.error(
                    codes::DUPLICATE_FUNCTION,
                    "name",
                    method.name.span,
                    format!(
                        "duplicate method signature `{}` on type `{type_display}`",
                        method.name.text
                    ),
                );
                continue;
            }
            let canonical_name =
                method_canonical_name(&type_name, &method.name.text, &signature_key);
            let declaration_key = method_function_name(&target_base, &method.name.text);
            self.methods
                .entry((type_name.clone(), method.name.text.clone()))
                .or_default()
                .push(MethodEntry {
                    function: canonical_name.clone(),
                    has_receiver,
                    signature_key,
                    trait_origin: Some(entry.trait_name.clone()),
                });
            if let Some(imports) = self.declaration_imports.as_ref() {
                let found_imports = if is_default {
                    imports.trait_imports.get(&entry.trait_name).cloned()
                } else {
                    imports
                        .function_imports
                        .get(&declaration_key)
                        .cloned()
                        .or_else(|| imports.template_imports.get(&declaration_key).cloned())
                };
                if let Some(found) = found_imports {
                    self.specialization_imports
                        .insert(canonical_name.clone(), found);
                }
                let found_traits = if is_default {
                    imports.trait_module_traits.get(&entry.trait_name).cloned()
                } else {
                    imports.declaration_traits.get(&declaration_key).cloned()
                };
                if let Some(found) = found_traits {
                    self.specialization_traits
                        .insert(canonical_name.clone(), found);
                }
            }
            self.signatures.insert(
                canonical_name.clone(),
                FunctionSignature {
                    is_async: method.is_async,
                    parameter_types,
                    return_type,
                    template: false,
                    namespace: canonical_namespace(&canonical_name, root_namespace),
                    public_name: None,
                },
            );
            self.method_declarations.push(MethodDeclaration {
                function: method,
                canonical_name,
                receiver_type: has_receiver.then(|| receiver_type.clone()),
                self_type: Some(receiver_type.clone()),
                type_bindings: if is_default {
                    trait_param_bindings.clone()
                } else {
                    BTreeMap::new()
                },
                associated_types: associated_resolved.clone(),
                trait_origin: Some(entry.trait_name.clone()),
                type_display: type_display.clone(),
            });
        }
    }

    #[allow(clippy::too_many_lines)]
    fn validate_trait_impl_supertraits(&mut self) {
        let entries = self.trait_impls.clone();
        for entry in &entries {
            let Some(trait_info) = self.traits.get(&entry.trait_name).cloned() else {
                continue;
            };
            let trait_type_params: BTreeMap<String, TypeRef> = trait_info
                .type_params
                .iter()
                .map(|parameter| parameter.name.text.clone())
                .zip(entry.trait_args.iter().cloned())
                .collect();
            for supertrait in &trait_info.supertraits {
                let Some((super_name, super_args)) = trait_reference_parts(supertrait) else {
                    continue;
                };
                let substituted_args: Vec<TypeRef> = super_args
                    .iter()
                    .map(|argument| {
                        signature_substitute_type_ref(
                            argument,
                            &trait_type_params,
                            &entry.target,
                            &entry.associated_types,
                            Some(&entry.trait_name),
                        )
                    })
                    .collect();
                if entry.impl_params.is_empty() {
                    let Some(target_type) = self.resolve_type_ref(&entry.target) else {
                        continue;
                    };
                    let mut resolved_args = Vec::with_capacity(substituted_args.len());
                    let mut resolved = true;
                    for argument in &substituted_args {
                        let Some(value) = self.resolve_type_ref(argument) else {
                            resolved = false;
                            break;
                        };
                        resolved_args.push(value);
                    }
                    if resolved
                        && !self.type_satisfies_trait(&target_type, &super_name, &resolved_args)
                    {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            entry.span,
                            format!(
                                "`impl {} for {}` requires `{}` to implement supertrait `{}`",
                                display_type_name(&entry.trait_name),
                                target_type.display(),
                                target_type.display(),
                                display_type_name(&super_name)
                            ),
                        );
                    }
                } else {
                    let mut satisfied = false;
                    for candidate in &entries {
                        if candidate.trait_name != super_name
                            || candidate.trait_args.len() != substituted_args.len()
                        {
                            continue;
                        }
                        if !type_patterns_overlap(
                            &entry.target,
                            &entry.impl_params,
                            &candidate.target,
                            &candidate.impl_params,
                        ) {
                            continue;
                        }
                        if candidate.trait_args.iter().zip(&substituted_args).all(
                            |(candidate_arg, requested)| {
                                type_patterns_overlap(
                                    candidate_arg,
                                    &candidate.impl_params,
                                    requested,
                                    &entry.impl_params,
                                )
                            },
                        ) {
                            satisfied = true;
                            break;
                        }
                    }
                    if !satisfied {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            entry.span,
                            format!(
                                "`impl {} for {}` requires the target type to implement supertrait `{}`",
                                display_type_name(&entry.trait_name),
                                implementation_target_display_from_ref(&entry.target),
                                display_type_name(&super_name)
                            ),
                        );
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn collect_impls(&mut self, impls: &[ImplDecl], root_namespace: &str) {
        self.methods.clear();
        self.method_declarations.clear();
        self.generic_methods.clear();
        self.generic_specializations.clear();
        self.specialization_imports.clear();
        for (impl_index, implementation) in impls.iter().enumerate() {
            if implementation.trait_ref.is_some() {
                let Some(&entry_index) = self.trait_impl_indices.get(&impl_index) else {
                    continue;
                };
                let entry = self.trait_impls[entry_index].clone();
                self.collect_trait_impl(implementation, &entry, root_namespace);
                continue;
            }
            if !implementation.associated_types.is_empty() {
                self.error(
                    codes::UNSUPPORTED,
                    "type",
                    implementation.span,
                    "inherent impl blocks cannot define associated types",
                );
            }
            let target_base = implementation.target.joined();
            let target_display = display_type_name(&target_base);
            let is_generic_target = self.generic_structs.contains_key(&target_base)
                || self.generic_enums.contains_key(&target_base);
            let Some(impl_params) = self.validate_type_params(
                &implementation.type_params,
                &format!("impl `{target_display}`"),
            ) else {
                continue;
            };
            if !impl_params.is_empty() {
                if !is_generic_target {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        implementation.target.span,
                        format!(
                            "type parameters on `impl` require a generic target type, found `{target_display}`"
                        ),
                    );
                    continue;
                }
                let expected_arity = self
                    .generic_structs
                    .get(&target_base)
                    .map(|template| template.params.len())
                    .or_else(|| {
                        self.generic_enums
                            .get(&target_base)
                            .map(|template| template.params.len())
                    });
                if expected_arity != Some(implementation.target_args.len()) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        implementation.target.span,
                        format!(
                            "generic type `{target_display}` expects {} type argument(s), found {}",
                            expected_arity.unwrap_or(0),
                            implementation.target_args.len()
                        ),
                    );
                    continue;
                }
                let mut valid = true;
                for parameter in &impl_params {
                    if !implementation
                        .target_args
                        .iter()
                        .any(|argument| type_ref_mentions_name(argument, parameter))
                    {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            implementation.span,
                            format!(
                                "type parameter `{parameter}` is not used in the impl target `{target_display}`"
                            ),
                        );
                        valid = false;
                    }
                }
                if !valid {
                    continue;
                }
                for method in &implementation.methods {
                    let Some(method_params) =
                        self.validate_impl_method_header(method, &impl_params, &target_display)
                    else {
                        continue;
                    };
                    let _ = method_params;
                    let signature_key = function_signature_key(method, &impl_params);
                    if self.generic_method_signature_conflict(
                        &target_base,
                        &method.name.text,
                        &signature_key,
                    ) {
                        self.error(
                            codes::DUPLICATE_FUNCTION,
                            "name",
                            method.name.span,
                            format!(
                                "duplicate method signature `{}` on type `{target_display}`",
                                method.name.text
                            ),
                        );
                        continue;
                    }
                    self.generic_methods
                        .entry((target_base.clone(), method.name.text.clone()))
                        .or_default()
                        .push(GenericMethodTemplate {
                            base_type: target_base.clone(),
                            self_type: None,
                            impl_params: impl_params.clone(),
                            impl_type_params: implementation.type_params.clone(),
                            target_args: implementation.target_args.clone(),
                            method: method.clone(),
                            has_receiver: method.receiver.is_some(),
                            declaration_key: method_function_name(&target_base, &method.name.text),
                            signature_key,
                            trait_origin: None,
                            trait_args: Vec::new(),
                            associated_types: BTreeMap::new(),
                            trait_type_params: Vec::new(),
                            is_default: false,
                        });
                }
                continue;
            }
            let receiver_type = if implementation.target_args.is_empty() {
                self.resolve_type_path(&implementation.target)
            } else {
                self.resolve_type_ref(&TypeRef::Generic {
                    path: implementation.target.clone(),
                    args: implementation.target_args.clone(),
                })
            };
            let Some(receiver_type) = receiver_type else {
                continue;
            };
            let type_name = match &receiver_type {
                CheckedType::Struct(name) | CheckedType::Enum(name) => name.clone(),
                CheckedType::Int
                | CheckedType::Bool
                | CheckedType::Array(_)
                | CheckedType::Task(_) => {
                    self.error(
                        codes::UNSUPPORTED,
                        "type",
                        implementation.target.span,
                        format!(
                            "inherent impl is not supported for built-in type `{}`",
                            receiver_type.display()
                        ),
                    );
                    continue;
                }
            };
            let type_display = receiver_type.display();
            for method in &implementation.methods {
                let Some(method_params) =
                    self.validate_impl_method_header(method, &impl_params, &type_display)
                else {
                    continue;
                };
                if !method_params.is_empty() {
                    let signature_key = function_signature_key(method, &[]);
                    if self.generic_method_signature_conflict(
                        &type_name,
                        &method.name.text,
                        &signature_key,
                    ) {
                        self.error(
                            codes::DUPLICATE_FUNCTION,
                            "name",
                            method.name.span,
                            format!(
                                "duplicate method signature `{}` on type `{type_display}`",
                                method.name.text
                            ),
                        );
                        continue;
                    }
                    self.generic_methods
                        .entry((type_name.clone(), method.name.text.clone()))
                        .or_default()
                        .push(GenericMethodTemplate {
                            base_type: target_base.clone(),
                            self_type: Some(receiver_type.clone()),
                            impl_params: impl_params.clone(),
                            impl_type_params: implementation.type_params.clone(),
                            target_args: Vec::new(),
                            method: method.clone(),
                            has_receiver: method.receiver.is_some(),
                            declaration_key: method_function_name(&target_base, &method.name.text),
                            signature_key,
                            trait_origin: None,
                            trait_args: Vec::new(),
                            associated_types: BTreeMap::new(),
                            trait_type_params: Vec::new(),
                            is_default: false,
                        });
                    continue;
                }
                let mut parameter_types = Vec::with_capacity(method.params.len() + 1);
                if method.receiver.is_some() {
                    parameter_types.push(SignatureParameter::Runtime(receiver_type.clone()));
                }
                let mut valid = true;
                for parameter in &method.params {
                    match &parameter.ty {
                        ParamType::Value(ty) => {
                            if let Some(checked) = self.resolve_type_ref(ty) {
                                parameter_types.push(SignatureParameter::Runtime(checked));
                            } else {
                                valid = false;
                                break;
                            }
                        }
                        ParamType::Selector | ParamType::Text | ParamType::ConstInt => {
                            self.error(
                                codes::UNSUPPORTED,
                                "type",
                                parameter.span,
                                "impl methods do not support compile-time parameter types yet",
                            );
                            valid = false;
                            break;
                        }
                    }
                }
                if !valid {
                    continue;
                }
                let return_type = match &method.return_type {
                    ValueType::Void => None,
                    ValueType::Value(ty) => match self.resolve_type_ref(ty) {
                        Some(checked) => Some(checked),
                        None => continue,
                    },
                };
                let has_receiver = method.receiver.is_some();
                let signature_key = format!(
                    "recv{}:{}",
                    usize::from(has_receiver),
                    signature_parameter_list_key(&parameter_types)
                );
                if self.concrete_method_signature_conflict(
                    &type_name,
                    &method.name.text,
                    &signature_key,
                ) || self.generic_method_signature_conflict(
                    &type_name,
                    &method.name.text,
                    &signature_key,
                ) {
                    self.error(
                        codes::DUPLICATE_FUNCTION,
                        "name",
                        method.name.span,
                        format!(
                            "duplicate method signature `{}` on type `{type_display}`",
                            method.name.text
                        ),
                    );
                    continue;
                }
                let canonical_name =
                    method_canonical_name(&type_name, &method.name.text, &signature_key);
                self.methods
                    .entry((type_name.clone(), method.name.text.clone()))
                    .or_default()
                    .push(MethodEntry {
                        function: canonical_name.clone(),
                        has_receiver,
                        signature_key,
                        trait_origin: None,
                    });
                if let Some(imports) = self.declaration_imports.as_ref() {
                    let declaration_key = method_function_name(&target_base, &method.name.text);
                    if let Some(found) = imports
                        .function_imports
                        .get(&declaration_key)
                        .or_else(|| imports.template_imports.get(&declaration_key))
                    {
                        self.specialization_imports
                            .insert(canonical_name.clone(), found.clone());
                    }
                }
                self.signatures.insert(
                    canonical_name.clone(),
                    FunctionSignature {
                        is_async: method.is_async,
                        parameter_types,
                        return_type,
                        template: false,
                        namespace: canonical_namespace(&canonical_name, root_namespace),
                        public_name: None,
                    },
                );
                self.method_declarations.push(MethodDeclaration {
                    function: method.clone(),
                    canonical_name,
                    receiver_type: method.receiver.map(|_| receiver_type.clone()),
                    self_type: Some(receiver_type.clone()),
                    type_bindings: BTreeMap::new(),
                    associated_types: BTreeMap::new(),
                    trait_origin: None,
                    type_display: type_display.clone(),
                });
            }
        }
        self.validate_trait_impl_supertraits();
    }

    fn validate_method_name(&mut self, name: &Name) -> bool {
        if let Some(diagnostic) = method_name_diagnostic(name) {
            self.diagnostics.push(diagnostic);
            false
        } else {
            true
        }
    }

    fn bind_parameters(
        &mut self,
        function: &FnDecl,
        signature: &FunctionSignature,
        declared: &BTreeMap<String, bool>,
        offset: usize,
    ) {
        for (index, parameter) in function.params.iter().enumerate() {
            let parameter_type = if let Some(SignatureParameter::Runtime(ty)) =
                signature.parameter_types.get(index + offset)
            {
                ty.clone()
            } else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    parameter.span,
                    "compile-time parameter types require a template function",
                );
                CheckedType::Int
            };
            let name = parameter.name.text.as_str();
            if !self.validate_variable_name(&parameter.name) {
                continue;
            }
            if self.variables.contains_key(name)
                || self.anchors.contains_key(name)
                || self.local_constants.contains_key(name)
                || self.local_selectors.contains_key(name)
                || self.local_nbt.contains_key(name)
                || self.top_constants.contains_key(name)
                || self.top_texts.contains_key(name)
                || self.top_selectors.contains_key(name)
                || self.top_nbt.contains_key(name)
                || declared.contains_key(name)
            {
                self.error(
                    codes::DUPLICATE_VARIABLE,
                    "name",
                    parameter.name.span,
                    format!("parameter `{name}` conflicts with an existing declaration"),
                );
                continue;
            }
            let slot = self.next_local;
            self.next_local += 1;
            self.local_types.insert(slot, parameter_type.clone());
            self.variables.insert(
                name.to_owned(),
                LocalVariable {
                    slot,
                    ty: parameter_type,
                },
            );
        }
    }

    fn check_statements(
        &mut self,
        statements: &[Stmt],
        declared: &BTreeMap<String, bool>,
    ) -> Vec<AnalyzedStmt> {
        let mut checked = Vec::new();
        for statement in statements {
            let prelude_start = self.await_prelude.len();
            let before = checked.len();
            match statement {
                Stmt::Const(declaration) => self.check_local_constant(declaration, declared),
                Stmt::Let(statement) => {
                    if let Some(statement) = self.check_let(statement, declared) {
                        checked.push(statement);
                    }
                }
                Stmt::LetText(statement) => {
                    self.check_let_text(statement, declared);
                }
                Stmt::Assign(statement) => {
                    if let Some(statement) = self.check_assign(statement) {
                        checked.push(statement);
                    }
                }
                Stmt::Await(await_statement) => {
                    self.check_await_statement(await_statement);
                }
                Stmt::Spawn(spawn_statement) => {
                    self.check_spawn_statement(spawn_statement);
                }
                Stmt::Call(call) => {
                    let caller = self.current_function.clone();
                    if let Some(statement) = self.check_call(call, &caller, declared) {
                        checked.push(statement);
                    }
                }
                Stmt::If(statement) => {
                    if let Some(statement) = self.check_if(statement, declared) {
                        checked.push(statement);
                    }
                }
                Stmt::While(statement) => {
                    if let Some(statement) = self.check_while(statement, declared) {
                        checked.push(statement);
                    }
                }
                Stmt::Return(statement) => {
                    if let Some(statement) = self.check_return(statement) {
                        checked.push(statement);
                    }
                }
                Stmt::Execute(statement) => {
                    if let Some(statement) = self.check_execute(statement, declared) {
                        checked.push(statement);
                    }
                }
                Stmt::Raw(block) => {
                    checked.extend(self.check_raw_block(block));
                }
                Stmt::Proc(statement) => {
                    checked.push(Self::check_proc(statement));
                }
                Stmt::State(declaration) => {
                    self.error(
                        codes::INVALID_HOOK,
                        "name",
                        declaration.span,
                        "`state` declarations must appear before executable statements at the start of a hook body",
                    );
                }
            }
            let added = checked.split_off(before);
            let preludes: Vec<AnalyzedStmt> = self.await_prelude.drain(prelude_start..).collect();
            checked.extend(preludes);
            checked.extend(added);
        }
        checked
    }

    #[allow(clippy::too_many_lines)]
    fn check_hook(
        &mut self,
        hook: &HookDecl,
        index: usize,
        declared: &BTreeMap<String, bool>,
    ) -> Option<AnalyzedHook> {
        let event = hook.event.joined();
        let (period, block_filter) = self.validate_hook_declaration(hook)?;
        let dimension_filter = self.validate_hook_dimension_filter(hook, &event).ok()?;
        let stat = if event == "stat" {
            Some(self.analyze_stat_hook(hook)?)
        } else {
            None
        };
        let function_name = format!("__bs_hook_{index}");
        let saved_variables = self.variables.clone();
        let saved_constants = self.local_constants.clone();
        let saved_texts = self.local_texts.clone();
        let saved_selectors = self.local_selectors.clone();
        let saved_nbt = self.local_nbt.clone();
        let saved_anchors = self.anchors.clone();
        let saved_next_local = self.next_local;
        let saved_local_types = std::mem::take(&mut self.local_types);
        let saved_next_anchor = self.next_anchor;
        let saved_current_function = self.current_function.clone();
        let saved_return_type = self.return_type.clone();
        let saved_control_depth = self.control_depth;
        let saved_in_execute_block = self.in_execute_block;
        let saved_current_function_is_async = self.current_function_is_async;
        let saved_in_while_condition = self.in_while_condition;
        let saved_await_prelude = std::mem::take(&mut self.await_prelude);
        let saved_hook_self_available = self.hook_self_available;
        let saved_hook_entity_bindings = self.hook_entity_bindings.clone();
        self.local_constants.clear();
        self.local_texts.clear();
        self.local_selectors.clear();
        self.local_nbt.clear();
        self.variables.clear();
        self.anchors.clear();
        self.next_local = 0;
        self.next_anchor = 0;
        self.current_function.clone_from(&function_name);
        self.return_type = None;
        self.control_depth = 0;
        self.in_execute_block = false;
        self.current_function_is_async = false;
        self.in_while_condition = false;
        self.hook_self_available = event != "tick";
        self.hook_entity_bindings.clear();
        if let Some(binding) = hook.bindings.first()
            && let Some(name) = &binding.name
        {
            self.hook_entity_bindings.insert(name.text.clone());
        }
        let mut payloads = Vec::new();
        for (index, binding) in hook.bindings.iter().enumerate().skip(1) {
            if let Some(name) = &binding.name {
                let slot = self.next_local;
                self.variables.insert(
                    name.text.clone(),
                    LocalVariable {
                        slot,
                        ty: CheckedType::Int,
                    },
                );
                self.next_local += 1;
                payloads.push(AnalyzedHookPayloadSlot { index, slot });
            }
        }
        let mut states = Vec::new();
        let mut first_body = 0_usize;
        while let Some(Stmt::State(declaration)) = hook.body.statements.get(first_body) {
            self.check_hook_state(declaration, declared, &mut states);
            first_body += 1;
        }
        let body = self.check_statements(&hook.body.statements[first_body..], declared);
        let local_count = self.next_local;
        let local_types = self.collect_local_types();
        let anchor_count = self.next_anchor;
        self.variables = saved_variables;
        self.local_constants = saved_constants;
        self.local_texts = saved_texts;
        self.local_selectors = saved_selectors;
        self.local_nbt = saved_nbt;
        self.anchors = saved_anchors;
        self.next_local = saved_next_local;
        self.local_types = saved_local_types;
        self.next_anchor = saved_next_anchor;
        self.current_function = saved_current_function;
        self.return_type = saved_return_type;
        self.control_depth = saved_control_depth;
        self.in_execute_block = saved_in_execute_block;
        self.current_function_is_async = saved_current_function_is_async;
        self.in_while_condition = saved_in_while_condition;
        self.await_prelude = saved_await_prelude;
        self.hook_self_available = saved_hook_self_available;
        self.hook_entity_bindings = saved_hook_entity_bindings;
        Some(AnalyzedHook {
            function_name,
            event,
            period,
            block_filter,
            dimension_filter,
            stat,
            payloads,
            states,
            body,
            local_count,
            local_types,
            anchor_count,
            span: hook.span,
        })
    }

    fn analyze_stat_hook(&mut self, hook: &HookDecl) -> Option<AnalyzedStatHook> {
        let Some(spec) = &hook.stat else {
            self.error(
                codes::INVALID_HOOK,
                "type",
                hook.span,
                "a stat hook requires a statistic id and threshold; use `hook stat(\"minecraft:tune_noteblock\", reaches = 3, player) { ... }`",
            );
            return None;
        };
        let valid = spec.id.split_once(':').is_some_and(|(namespace, path)| {
            !namespace.is_empty()
                && !path.is_empty()
                && namespace.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || matches!(byte, b'_' | b'-' | b'.')
                })
                && path.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || matches!(byte, b'_' | b'-' | b'.' | b'/')
                })
        });
        if !valid {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                spec.id_span,
                "statistic id must be a lowercase `namespace:path` resource location",
            );
            return None;
        }
        let threshold = self.evaluate(&spec.threshold)?;
        if threshold < 1 {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                spec.threshold.span(),
                "statistic threshold must be at least 1",
            );
            return None;
        }
        Some(AnalyzedStatHook {
            stat_id: spec.id.clone(),
            threshold,
            rearm: spec.rearm,
        })
    }

    fn validate_hook_block_filter(
        &mut self,
        hook: &HookDecl,
        event: &str,
    ) -> Result<Option<String>, ()> {
        let Some(filter) = &hook.block_filter else {
            return Ok(None);
        };
        if event != "block.interact" {
            self.error(
                codes::INVALID_HOOK,
                "type",
                filter.span,
                "a block filter is only supported on `hook block.interact`",
            );
            return Err(());
        }
        let Some(block) = canonical_hook_block_filter(&filter.block, self.profile) else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                filter.span,
                "block.interact filter expects a block id without states or tags",
            );
            return Err(());
        };
        Ok(Some(block))
    }

    fn validate_hook_dimension_filter(
        &mut self,
        hook: &HookDecl,
        event: &str,
    ) -> Result<Option<AnalyzedDimensionFilter>, ()> {
        let Some(filter) = &hook.dimension_filter else {
            return Ok(None);
        };
        let filter_span = filter
            .from
            .as_ref()
            .or(filter.to.as_ref())
            .map_or(hook.span, |value| value.span);
        if event != "player.changed_dimension" {
            self.error(
                codes::INVALID_HOOK,
                "type",
                filter_span,
                "dimension filters are only supported on `hook player.changed_dimension`",
            );
            return Err(());
        }
        let from = if let Some(value) = &filter.from {
            if !is_valid_resource_location(&value.value) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    value.span,
                    "dimension filter expects a lowercase `namespace:path` resource location",
                );
                return Err(());
            }
            Some(value.value.clone())
        } else {
            None
        };
        let to = if let Some(value) = &filter.to {
            if !is_valid_resource_location(&value.value) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    value.span,
                    "dimension filter expects a lowercase `namespace:path` resource location",
                );
                return Err(());
            }
            Some(value.value.clone())
        } else {
            None
        };
        if from.is_none() && to.is_none() {
            self.error(
                codes::INVALID_HOOK,
                "type",
                hook.span,
                "a dimension filter requires at least `from =` or `to =`",
            );
            return Err(());
        }
        Ok(Some(AnalyzedDimensionFilter { from, to }))
    }

    fn validate_hook_declaration(&mut self, hook: &HookDecl) -> Option<(u32, Option<String>)> {
        if hook.before {
            self.error(
                codes::HOOK_UNSUPPORTED,
                "type",
                hook.span,
                "`hook before` interception requires a backend with native pre-event support; the current backend only provides post-event observation hooks",
            );
            return None;
        }
        let event = hook.event.joined();
        let Some(expected_bindings) = hook_binding_count(&event) else {
            self.error(
                codes::HOOK_UNSUPPORTED,
                "type",
                hook.span,
                format!("unknown hook event `{event}`"),
            );
            return None;
        };
        if hook.bindings.len() != expected_bindings {
            self.error(
                codes::INVALID_HOOK,
                "type",
                hook.span,
                format!(
                    "hook event `{event}` expects {expected_bindings} payload binding(s), found {}",
                    hook.bindings.len()
                ),
            );
            return None;
        }
        if !self.validate_hook_bindings(hook) {
            return None;
        }
        if !self.hook_capabilities.supports(&event) {
            self.error(
                codes::HOOK_UNSUPPORTED,
                "type",
                hook.span,
                format!("hook event `{event}` is not supported by the current backend"),
            );
            return None;
        }
        let block_filter = self.validate_hook_block_filter(hook, &event).ok()?;
        for (index, binding) in hook.bindings.iter().enumerate() {
            if let Some(name) = &binding.name
                && !self.hook_capabilities.supports_payload(&event, index)
            {
                self.error(
                    codes::HOOK_UNSUPPORTED,
                    "type",
                    binding.span,
                    format!(
                        "payload binding `{}` of `{event}` is not supported by the current backend; use `_` to ignore it (the primary entity is available as `self`)",
                        name.text
                    ),
                );
                return None;
            }
        }
        if event != "tick" && hook.period.is_some() {
            self.error(
                codes::INVALID_HOOK,
                "type",
                hook.span,
                "`period` is only valid for `tick` hooks",
            );
            return None;
        }
        let period = if event == "tick"
            && let Some(expression) = &hook.period
        {
            let value = self.evaluate(expression)?;
            if !(1..=1_000_000).contains(&value) {
                self.error(
                    codes::INVALID_HOOK,
                    "const",
                    expression.span(),
                    "tick period must be an integer from 1 through 1,000,000",
                );
                return None;
            }
            u32::try_from(value).unwrap_or(1)
        } else {
            1
        };
        Some((period, block_filter))
    }

    fn validate_hook_bindings(&mut self, hook: &HookDecl) -> bool {
        let mut seen_bindings = BTreeSet::new();
        for binding in &hook.bindings {
            if let Some(name) = &binding.name
                && !seen_bindings.insert(name.text.clone())
            {
                self.error(
                    codes::INVALID_HOOK,
                    "name",
                    binding.span,
                    format!("duplicate hook binding `{}`", name.text),
                );
                return false;
            }
        }
        if let Some(binding) = hook.bindings.first()
            && let Some(name) = &binding.name
            && self.top_selectors.contains_key(&name.text)
        {
            self.error(
                codes::INVALID_HOOK,
                "name",
                binding.span,
                format!(
                    "hook binding `{}` conflicts with a selector constant",
                    name.text
                ),
            );
            return false;
        }
        if let Some(binding) = hook.bindings.first()
            && let Some(name) = &binding.name
            && self.top_nbt.contains_key(&name.text)
        {
            self.error(
                codes::INVALID_HOOK,
                "name",
                binding.span,
                format!(
                    "hook binding `{}` conflicts with an NBT constant",
                    name.text
                ),
            );
            return false;
        }
        true
    }

    fn check_hook_state(
        &mut self,
        declaration: &StateDecl,
        declared: &BTreeMap<String, bool>,
        states: &mut Vec<AnalyzedState>,
    ) {
        let name = declaration.name.text.as_str();
        if !self.validate_variable_name(&declaration.name) {
            return;
        }
        if self.variables.contains_key(name)
            || self.anchors.contains_key(name)
            || self.local_constants.contains_key(name)
            || self.local_texts.contains_key(name)
            || self.local_selectors.contains_key(name)
            || self.local_nbt.contains_key(name)
            || self.top_constants.contains_key(name)
            || self.top_texts.contains_key(name)
            || self.top_selectors.contains_key(name)
            || self.top_nbt.contains_key(name)
            || declared.contains_key(name)
        {
            self.error(
                codes::DUPLICATE_VARIABLE,
                "name",
                declaration.name.span,
                format!("state `{name}` conflicts with an existing declaration"),
            );
            return;
        }
        let Some(initial) = self.evaluate(&declaration.value) else {
            return;
        };
        let slot = self.next_local;
        self.next_local += 1;
        self.variables.insert(
            name.to_owned(),
            LocalVariable {
                slot,
                ty: CheckedType::Int,
            },
        );
        states.push(AnalyzedState {
            slot,
            initial,
            span: declaration.span,
        });
    }

    fn check_if(
        &mut self,
        statement: &IfStmt,
        declared: &BTreeMap<String, bool>,
    ) -> Option<AnalyzedStmt> {
        let condition = self.analyze_condition(&statement.condition)?;
        let outer_variables = self.variables.clone();
        let outer_constants = self.local_constants.clone();
        let outer_texts = self.local_texts.clone();
        let outer_selectors = self.local_selectors.clone();
        let outer_nbt = self.local_nbt.clone();
        let outer_anchors = self.anchors.clone();
        self.control_depth += 1;
        let then_branch = self.check_statements(&statement.then_branch.statements, declared);
        self.variables = outer_variables.clone();
        self.local_constants = outer_constants.clone();
        self.local_texts = outer_texts.clone();
        self.local_selectors = outer_selectors.clone();
        self.local_nbt = outer_nbt.clone();
        self.anchors = outer_anchors.clone();
        let else_branch = statement
            .else_branch
            .as_ref()
            .map_or_else(Vec::new, |branch| {
                self.check_statements(&branch.statements, declared)
            });
        self.control_depth -= 1;
        self.variables = outer_variables;
        self.local_constants = outer_constants;
        self.local_texts = outer_texts;
        self.local_selectors = outer_selectors;
        self.local_nbt = outer_nbt;
        self.anchors = outer_anchors;
        Some(AnalyzedStmt::If {
            condition,
            then_branch,
            else_branch,
            span: statement.span,
        })
    }

    fn check_while(
        &mut self,
        statement: &WhileStmt,
        declared: &BTreeMap<String, bool>,
    ) -> Option<AnalyzedStmt> {
        let saved_in_while_condition = self.in_while_condition;
        self.in_while_condition = true;
        let condition = self.analyze_condition(&statement.condition);
        self.in_while_condition = saved_in_while_condition;
        let condition = condition?;
        let outer_variables = self.variables.clone();
        let outer_constants = self.local_constants.clone();
        let outer_texts = self.local_texts.clone();
        let outer_selectors = self.local_selectors.clone();
        let outer_nbt = self.local_nbt.clone();
        let outer_anchors = self.anchors.clone();
        self.control_depth += 1;
        let body = self.check_statements(&statement.body.statements, declared);
        self.control_depth -= 1;
        self.variables = outer_variables;
        self.local_constants = outer_constants;
        self.local_texts = outer_texts;
        self.local_selectors = outer_selectors;
        self.local_nbt = outer_nbt;
        self.anchors = outer_anchors;
        Some(AnalyzedStmt::While {
            condition,
            body,
            span: statement.span,
        })
    }

    fn check_return(&mut self, statement: &ReturnStmt) -> Option<AnalyzedStmt> {
        if self.in_execute_block {
            self.error(
                codes::INVALID_RETURN,
                "type",
                statement.span,
                "`return` cannot leave an execute block",
            );
            return None;
        }
        match (&statement.value, self.return_type.clone()) {
            (None, None) => Some(AnalyzedStmt::Return {
                value: None,
                span: statement.span,
            }),
            (Some(_), None) => {
                self.error(
                    codes::INVALID_RETURN,
                    "type",
                    statement.span,
                    "a `Void` function cannot return a value",
                );
                None
            }
            (None, Some(ty)) => {
                self.error(
                    codes::INVALID_RETURN,
                    "type",
                    statement.span,
                    format!("function must return a value of type `{}`", ty.display()),
                );
                None
            }
            (Some(expression), Some(expected)) => {
                let (value, actual) =
                    self.analyze_value_expr_with_expected(expression, Some(&expected))?;
                if actual != expected {
                    self.error(
                        codes::INVALID_RETURN,
                        "type",
                        statement.span,
                        format!(
                            "function returns `{}`, found `{}`",
                            expected.display(),
                            actual.display()
                        ),
                    );
                    return None;
                }
                Some(AnalyzedStmt::Return {
                    value: Some(value),
                    span: statement.span,
                })
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn check_execute(
        &mut self,
        statement: &ExecuteStmt,
        declared: &BTreeMap<String, bool>,
    ) -> Option<AnalyzedStmt> {
        let selector_clause = statement.clauses.iter().find_map(|clause| match clause {
            ExecuteClause::As(operand) => Some(operand),
            _ => None,
        });
        let position_clause = statement.clauses.iter().find_map(|clause| match clause {
            ExecuteClause::Positioned { coordinates, .. } => Some(coordinates),
            _ => None,
        });
        let at_clause = statement.clauses.iter().find_map(|clause| match clause {
            ExecuteClause::At(operand) => Some(operand),
            _ => None,
        });
        let in_clause = statement.clauses.iter().find_map(|clause| match clause {
            ExecuteClause::In(operand) => Some(operand),
            _ => None,
        });
        let nearest_clause = statement.clauses.iter().find_map(|clause| match clause {
            ExecuteClause::AtNearestBlock(target) => Some(target),
            _ => None,
        });
        let each_clause = statement.clauses.iter().find_map(|clause| match clause {
            ExecuteClause::AtEachBlock(target) => Some(target),
            _ => None,
        });
        let target_clause = statement.clauses.iter().find_map(|clause| match clause {
            ExecuteClause::AtTargetBlock(target) => Some(target),
            _ => None,
        });
        if let Some(target) = nearest_clause
            && (selector_clause.is_some()
                || position_clause.is_some()
                || in_clause.is_some()
                || at_clause.is_some()
                || target_clause.is_some()
                || each_clause.is_some())
        {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                target.span,
                "`at nearest_block` cannot be combined with `in`, `as`, `positioned`, or another `at` clause",
            );
            return None;
        }
        if let Some(target) = each_clause
            && (selector_clause.is_some()
                || position_clause.is_some()
                || in_clause.is_some()
                || at_clause.is_some()
                || target_clause.is_some()
                || nearest_clause.is_some())
        {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                target.span,
                "`at each_block` cannot be combined with `in`, `as`, `positioned`, or another `at` clause",
            );
            return None;
        }
        if let Some(target) = target_clause
            && (selector_clause.is_some()
                || position_clause.is_some()
                || in_clause.is_some()
                || at_clause.is_some()
                || nearest_clause.is_some()
                || each_clause.is_some())
        {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                target.span,
                "`at target_block` cannot be combined with `in`, `as`, `positioned`, or another `at` clause",
            );
            return None;
        }

        let mut axes = Vec::new();
        let mut is_matrix = false;
        for clause in &statement.clauses {
            match clause {
                ExecuteClause::As(operand) => {
                    let (values, matrix) = self.evaluate_selector_axis(operand)?;
                    is_matrix |= matrix;
                    axes.push(values.into_iter().map(ExecuteAxisValue::Selector).collect());
                }
                ExecuteClause::Positioned { coordinates, .. } => {
                    for (index, coordinate) in coordinates.iter().enumerate() {
                        let (values, matrix) =
                            self.evaluate_int_matrix_operand(coordinate, "`positioned`")?;
                        is_matrix |= matrix;
                        axes.push(
                            values
                                .into_iter()
                                .map(|value| ExecuteAxisValue::Position(index, value))
                                .collect(),
                        );
                    }
                }
                ExecuteClause::At(operand) => {
                    if let SelectorOperand::Single(SelectorValue::Binding(name)) = operand
                        && let Some(slot) = self.anchors.get(&name.text).copied()
                    {
                        axes.push(vec![ExecuteAxisValue::AtAnchor(slot)]);
                    } else {
                        let (values, matrix) = self.evaluate_selector_axis(operand)?;
                        is_matrix |= matrix;
                        axes.push(
                            values
                                .into_iter()
                                .map(ExecuteAxisValue::AtSelector)
                                .collect(),
                        );
                    }
                }
                ExecuteClause::In(operand) => {
                    let (values, matrix) = self.evaluate_text_axis(operand)?;
                    for dimension in &values {
                        if !is_valid_resource_location(dimension) {
                            self.error(
                                codes::INVALID_ARGUMENT,
                                "type",
                                operand.span(),
                                "dimension id must be a lowercase `namespace:path` resource location",
                            );
                            return None;
                        }
                    }
                    is_matrix |= matrix;
                    axes.push(
                        values
                            .into_iter()
                            .map(ExecuteAxisValue::Dimension)
                            .collect(),
                    );
                }
                ExecuteClause::AtNearestBlock(target) => {
                    let (blocks, block_matrix) = self.evaluate_block_search_axis(&target.block)?;
                    let (radii, radius_matrix) =
                        self.evaluate_block_radius_axis(&target.radius, "nearest_block")?;
                    is_matrix |= block_matrix || radius_matrix;
                    axes.push(
                        blocks
                            .into_iter()
                            .map(ExecuteAxisValue::NearestBlock)
                            .collect(),
                    );
                    axes.push(
                        radii
                            .into_iter()
                            .map(ExecuteAxisValue::NearestRadius)
                            .collect(),
                    );
                }
                ExecuteClause::AtEachBlock(target) => {
                    let (blocks, block_matrix) = self.evaluate_block_search_axis(&target.block)?;
                    let (radii, radius_matrix) =
                        self.evaluate_block_radius_axis(&target.radius, "each_block")?;
                    is_matrix |= block_matrix || radius_matrix;
                    axes.push(
                        blocks
                            .into_iter()
                            .map(ExecuteAxisValue::EachBlock)
                            .collect(),
                    );
                    axes.push(
                        radii
                            .into_iter()
                            .map(ExecuteAxisValue::EachRadius)
                            .collect(),
                    );
                }
                ExecuteClause::AtTargetBlock(target) => {
                    let (blocks, matrix) = self.evaluate_block_search_axis(&target.block)?;
                    is_matrix |= matrix;
                    axes.push(
                        blocks
                            .into_iter()
                            .map(ExecuteAxisValue::TargetBlock)
                            .collect(),
                    );
                }
            }
        }
        let limit = self.max_matrix_expansion;
        let limit_u64 = u64::from(limit);
        let total = if axes.iter().any(Vec::is_empty) {
            Some(0)
        } else {
            let mut total = 1_u64;
            let mut exceeded = false;
            for axis in &axes {
                match total.checked_mul(axis.len() as u64) {
                    Some(next) if next <= limit_u64 => total = next,
                    _ => {
                        exceeded = true;
                        break;
                    }
                }
            }
            (!exceeded).then_some(total)
        };
        if total.is_none_or(|total| total > limit_u64) {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                statement.span,
                format!("execute matrix expansion exceeds max_matrix_expansion={limit}"),
            );
            return None;
        }
        let combinations = if total == Some(0) {
            Vec::new()
        } else {
            execute_axis_product(&axes)
        };

        let function = format!("__bs_block_{}", self.block_counter);
        self.block_counter += 1;
        let saved_variables = self.variables.clone();
        let saved_constants = self.local_constants.clone();
        let saved_texts = self.local_texts.clone();
        let saved_selectors = self.local_selectors.clone();
        let saved_nbt = self.local_nbt.clone();
        let saved_anchors = self.anchors.clone();
        let saved_next_local = self.next_local;
        let saved_local_types = std::mem::take(&mut self.local_types);
        let saved_next_anchor = self.next_anchor;
        let saved_current_function = self.current_function.clone();
        let saved_return_type = self.return_type.clone();
        let saved_control_depth = self.control_depth;
        let saved_in_execute_block = self.in_execute_block;
        let saved_current_function_is_async = self.current_function_is_async;
        let saved_in_while_condition = self.in_while_condition;
        let saved_await_prelude = std::mem::take(&mut self.await_prelude);
        self.variables.clear();
        self.anchors.clear();
        self.next_local = 0;
        self.next_anchor = 0;
        self.current_function.clone_from(&function);
        self.return_type = None;
        self.control_depth = 0;
        self.in_execute_block = true;
        self.current_function_is_async = false;
        self.in_while_condition = false;
        let body = self.check_statements(&statement.body.statements, declared);
        let local_count = self.next_local;
        let local_types = self.collect_local_types();
        let anchor_count = self.next_anchor;
        self.generated_functions.push(AnalyzedFunction {
            name: function.clone(),
            namespace: self.namespace.clone(),
            public_name: None,
            public: false,
            is_async: false,
            statements: body,
            local_count,
            parameter_count: 0,
            parameter_types: Vec::new(),
            local_types,
            anchor_count,
            return_type: None,
            span: statement.span,
        });
        self.variables = saved_variables;
        self.local_constants = saved_constants;
        self.local_texts = saved_texts;
        self.local_selectors = saved_selectors;
        self.local_nbt = saved_nbt;
        self.anchors = saved_anchors;
        self.next_local = saved_next_local;
        self.local_types = saved_local_types;
        self.next_anchor = saved_next_anchor;
        self.current_function = saved_current_function;
        self.return_type = saved_return_type;
        self.control_depth = saved_control_depth;
        self.in_execute_block = saved_in_execute_block;
        self.current_function_is_async = saved_current_function_is_async;
        self.in_while_condition = saved_in_while_condition;
        self.await_prelude = saved_await_prelude;

        if is_matrix {
            let mut branches = Vec::with_capacity(combinations.len());
            for combination in &combinations {
                let fields = ExecuteCombinationFields::from_values(combination);
                branches.push(fields.branch()?);
            }
            return Some(AnalyzedStmt::ExecuteMatrix {
                branches,
                function,
                span: statement.span,
            });
        }
        let fields = combinations
            .first()
            .map_or_else(ExecuteCombinationFields::default, |values| {
                ExecuteCombinationFields::from_values(values)
            });
        let position = fields.position();
        let at_nearest = fields
            .nearest_block
            .clone()
            .zip(fields.nearest_radius)
            .map(|(block, radius)| AnalyzedNearestBlock { block, radius });
        let at_each_block = fields
            .each_block
            .clone()
            .zip(fields.each_radius)
            .map(|(block, radius)| AnalyzedNearestBlock { block, radius });
        let at_target_block = fields
            .target_block
            .clone()
            .map(|block| AnalyzedTargetBlock { block });
        Some(AnalyzedStmt::Execute {
            selector: fields.selector,
            position,
            dimension: fields.dimension,
            at_anchor: fields.at_anchor,
            at_selector: fields.at_selector,
            at_nearest,
            at_each_block,
            at_target_block,
            function,
            span: statement.span,
        })
    }

    fn evaluate_selector_axis(&mut self, operand: &SelectorOperand) -> Option<(Vec<String>, bool)> {
        match operand {
            SelectorOperand::Single(value) => Some((vec![self.resolve_selector(value)?], false)),
            SelectorOperand::List { elements, .. } => {
                let mut values = Vec::with_capacity(elements.len());
                for element in elements {
                    values.push(self.resolve_selector(element)?);
                }
                values.sort();
                values.dedup();
                Some((values, true))
            }
        }
    }

    fn evaluate_text_axis(&mut self, operand: &TextOperand) -> Option<(Vec<String>, bool)> {
        match operand {
            TextOperand::Single { value, .. } => Some((vec![value.clone()], false)),
            TextOperand::List { elements, .. } => {
                let mut values = Vec::with_capacity(elements.len());
                for expression in elements {
                    values.push(self.evaluate_text_expr(expression)?);
                }
                values.sort();
                values.dedup();
                Some((values, true))
            }
        }
    }

    fn evaluate_block_search_axis(&mut self, operand: &TextOperand) -> Option<(Vec<String>, bool)> {
        let (values, matrix) = self.evaluate_text_axis(operand)?;
        for block in &values {
            if !is_valid_block_search_target(block, self.profile) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    operand.span(),
                    format!("invalid block id or block tag `{block}`"),
                );
                return None;
            }
        }
        Some((values, matrix))
    }

    fn evaluate_block_radius_axis(
        &mut self,
        expression: &IntExpr,
        clause: &str,
    ) -> Option<(Vec<i32>, bool)> {
        let (values, matrix) =
            self.evaluate_int_matrix_operand(expression, &format!("`{clause}` radius"))?;
        if values.iter().any(|radius| !(1..=16).contains(radius)) {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                expression.span(),
                format!("{clause} radius must be an integer from 1 through 16"),
            );
            return None;
        }
        Some((values, matrix))
    }

    fn evaluate_int_matrix_operand(
        &mut self,
        expression: &IntExpr,
        operand: &str,
    ) -> Option<(Vec<i32>, bool)> {
        if matches!(expression, IntExpr::ArrayLiteral { elements, .. } if elements.is_empty()) {
            return Some((Vec::new(), true));
        }
        if let Some((name, span)) = self.runtime_matrix_local_in_int(expression) {
            self.report_runtime_matrix_local(&name, span, operand);
            return None;
        }
        let value = self.evaluate_int_compile_time(expression, None)?;
        match value {
            ConstValue::Scalar(ScalarConstant {
                value,
                ty: CheckedType::Int,
            }) => Some((vec![value], false)),
            ConstValue::Array {
                element: CheckedType::Int,
                elements,
            } => {
                let mut values = Vec::with_capacity(elements.len());
                for element in elements {
                    let ConstValue::Scalar(ScalarConstant {
                        value,
                        ty: CheckedType::Int,
                    }) = element
                    else {
                        return None;
                    };
                    values.push(value);
                }
                values.sort_unstable();
                values.dedup();
                Some((values, true))
            }
            other => {
                let ty = other.ty();
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    expression.span(),
                    format!(
                        "expected a compile-time `Int` or `Array<Int>` for {operand}, found `{}`",
                        ty.display()
                    ),
                );
                None
            }
        }
    }

    fn runtime_matrix_local_in_int(&self, expression: &IntExpr) -> Option<(String, Span)> {
        match expression {
            IntExpr::Constant(path) if path.segments.len() == 1 => {
                let name = &path.segments[0].text;
                self.variables
                    .contains_key(name)
                    .then(|| (name.clone(), path.span))
            }
            IntExpr::ArrayLiteral { elements, .. } => elements
                .iter()
                .find_map(|element| self.runtime_matrix_local_in_value(element)),
            IntExpr::Index { base, index, .. } => self
                .runtime_matrix_local_in_int(base)
                .or_else(|| self.runtime_matrix_local_in_int(index)),
            IntExpr::Field { base, .. } => self.runtime_matrix_local_in_int(base),
            IntExpr::MethodCall { receiver, args, .. } => {
                self.runtime_matrix_local_in_int(receiver).or_else(|| {
                    args.iter()
                        .find_map(|argument| self.runtime_matrix_local_in_value(argument))
                })
            }
            IntExpr::Cast { value, .. } => self.runtime_matrix_local_in_int(value),
            IntExpr::Neg { operand, .. } | IntExpr::Group { inner: operand, .. } => {
                self.runtime_matrix_local_in_int(operand)
            }
            IntExpr::Binary { left, right, .. } => self
                .runtime_matrix_local_in_int(left)
                .or_else(|| self.runtime_matrix_local_in_int(right)),
            _ => None,
        }
    }

    fn runtime_matrix_local_in_value(&self, value: &ValueExpr) -> Option<(String, Span)> {
        match value {
            ValueExpr::Int(expression) => self.runtime_matrix_local_in_int(expression),
            ValueExpr::Bool(condition) => self.runtime_matrix_local_in_condition(condition),
        }
    }

    fn runtime_matrix_local_in_condition(&self, condition: &Condition) -> Option<(String, Span)> {
        match condition {
            Condition::Bool { .. } => None,
            Condition::Compare { left, right, .. } => self
                .runtime_matrix_local_in_int(left)
                .or_else(|| self.runtime_matrix_local_in_int(right)),
            Condition::Value { expression, .. } => self.runtime_matrix_local_in_int(expression),
            Condition::Not { operand, .. } => self.runtime_matrix_local_in_condition(operand),
            Condition::And { left, right, .. } | Condition::Or { left, right, .. } => self
                .runtime_matrix_local_in_condition(left)
                .or_else(|| self.runtime_matrix_local_in_condition(right)),
        }
    }

    fn report_runtime_matrix_local(&mut self, name: &str, span: Span, operand: &str) {
        let is_array = self
            .variables
            .get(name)
            .is_some_and(|local| matches!(local.ty, CheckedType::Array(_)));
        if is_array {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                format!(
                    "runtime array `{name}` cannot be used as an execute matrix; use a compile-time `const Array<Int>`"
                ),
            );
        } else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                format!("runtime local `{name}` is not a compile-time {operand} value"),
            );
        }
    }

    fn resolve_selector(&mut self, value: &SelectorValue) -> Option<String> {
        match value {
            SelectorValue::Literal { value, .. } => Some(value.clone()),
            SelectorValue::Binding(name) => self.resolve_selector_binding(name),
            SelectorValue::Qualified(path) => {
                self.error(
                    codes::UNKNOWN_VARIABLE,
                    "name",
                    path.span,
                    format!(
                        "unknown selector constant or hook entity binding `{}`",
                        path.joined()
                    ),
                );
                None
            }
            SelectorValue::Select(select) => self.compile_select(select),
        }
    }

    fn resolve_selector_binding(&mut self, name: &Name) -> Option<String> {
        if let Some(selector) = self.local_selectors.get(&name.text) {
            return Some(selector.clone());
        }
        if let Some(selector) = self.top_selector_values.get(&name.text) {
            return Some(selector.clone());
        }
        if self.top_selectors.contains_key(&name.text) {
            return None;
        }
        if let Some(local) = self.variables.get(&name.text) {
            if matches!(local.ty, CheckedType::Array(_)) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    name.span,
                    format!("runtime array `{}` cannot be used as a selector", name.text),
                );
            } else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    name.span,
                    format!(
                        "runtime local `{}` is not a compile-time selector value",
                        name.text
                    ),
                );
            }
            return None;
        }
        if self.local_nbt.contains_key(&name.text) || self.top_nbt.contains_key(&name.text) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                name.span,
                format!("NBT constant `{}` cannot be used as a selector", name.text),
            );
            return None;
        }
        if self.hook_entity_bindings.contains(&name.text) {
            return Some("@s".to_owned());
        }
        if self.local_texts.contains_key(&name.text) || self.top_texts.contains_key(&name.text) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                name.span,
                format!(
                    "compile-time text `{}` cannot be used as a selector",
                    name.text
                ),
            );
            return None;
        }
        if self.local_constants.contains_key(&name.text)
            || self.top_constants.contains_key(&name.text)
        {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                name.span,
                format!(
                    "integer constant `{}` cannot be used as a selector",
                    name.text
                ),
            );
            return None;
        }
        self.error(
            codes::UNKNOWN_VARIABLE,
            "name",
            name.span,
            format!(
                "unknown selector constant or hook entity binding `{}`",
                name.text
            ),
        );
        None
    }

    fn compile_select(&mut self, select: &SelectExpr) -> Option<String> {
        if !matches!(select.base.as_str(), "@a" | "@e" | "@p" | "@r" | "@s") {
            self.error(
                codes::SELECT_UNSUPPORTED,
                "type",
                select.span,
                "`select` requires a bare `@a`, `@e`, `@p`, `@r`, or `@s` base selector",
            );
            return None;
        }
        let mut parts = SelectorParts::default();
        self.apply_selector_predicate(&select.predicate, &mut parts)?;
        let mut arguments = Vec::new();
        if let Some(entity_type) = &parts.entity_type {
            arguments.push(format!("type={entity_type}"));
        }
        for excluded_type in &parts.excluded_types {
            arguments.push(format!("type=!{excluded_type}"));
        }
        let mut tags = parts.tags.iter().collect::<Vec<_>>();
        tags.sort_by_key(|tag| (tag.starts_with('!'), tag.as_str()));
        for tag in tags {
            arguments.push(format!("tag={tag}"));
        }
        if !parts.scores.is_empty() {
            let ranges = parts
                .scores
                .iter()
                .map(|(objective, (low, high))| {
                    format!("{objective}={}", format_score_range(*low, *high))
                })
                .collect::<Vec<_>>()
                .join(",");
            arguments.push(format!("scores={{{ranges}}}"));
        }
        if let Some(nbt) = &parts.nbt {
            arguments.push(format!("nbt={nbt}"));
        }
        if let Some((low, high)) = parts.distance {
            arguments.push(format!("distance={}", format_score_range(low, high)));
        }
        if let Some((gamemode, negated)) = &parts.gamemode {
            arguments.push(format!(
                "gamemode={}{gamemode}",
                if *negated { "!" } else { "" }
            ));
        }
        if arguments.is_empty() {
            Some(select.base.clone())
        } else {
            Some(format!("{}[{}]", select.base, arguments.join(",")))
        }
    }

    #[allow(clippy::literal_string_with_formatting_args)]
    fn apply_selector_predicate(
        &mut self,
        predicate: &PredicateExpr,
        parts: &mut SelectorParts,
    ) -> Option<()> {
        match predicate {
            PredicateExpr::TypeEq { value, span } => {
                self.apply_type_predicate(value, false, *span, parts)?;
            }
            PredicateExpr::TypeNe { value, span } => {
                self.apply_type_predicate(value, true, *span, parts)?;
            }
            PredicateExpr::TagEq { value, span } => {
                self.apply_tag_predicate(value, false, *span, parts)?;
            }
            PredicateExpr::TagNe { value, span } => {
                self.apply_tag_predicate(value, true, *span, parts)?;
            }
            PredicateExpr::Score {
                objective,
                objective_span,
                op,
                value,
                span,
            } => {
                self.apply_score_predicate(objective, *objective_span, *op, value, *span, parts)?;
            }
            PredicateExpr::Distance { op, value, span } => {
                self.apply_distance_predicate(*op, value, *span, parts)?;
            }
            PredicateExpr::GamemodeEq { value, span } => {
                self.apply_gamemode_predicate(value, false, *span, parts)?;
            }
            PredicateExpr::GamemodeNe { value, span } => {
                self.apply_gamemode_predicate(value, true, *span, parts)?;
            }
            PredicateExpr::EntityScore {
                key,
                key_span,
                op,
                value,
                span,
            } => {
                if !is_valid_state_key(key) {
                    self.error(
                        codes::SELECT_UNSUPPORTED,
                        "type",
                        *key_span,
                        "entity score key must be lowercase letters, digits, or `_`",
                    );
                    return None;
                }
                self.entity_score_keys.insert(key.clone());
                let objective = format!("bs.{}.u.{}", self.namespace, key);
                self.apply_score_predicate(&objective, *key_span, *op, value, *span, parts)?;
            }
            PredicateExpr::NbtEq { value, span } => {
                if !is_valid_nbt_selector_pattern(value) {
                    self.error(
                        codes::SELECT_UNSUPPORTED,
                        "type",
                        *span,
                        "entity NBT selectors require a compound pattern such as `{Health:0.0f}` using letters, digits, `_`, `.`, brackets, braces, colons, commas, quotes, and `-`",
                    );
                    return None;
                }
                if parts.nbt.is_some() {
                    self.error(
                        codes::SELECT_UNSUPPORTED,
                        "type",
                        *span,
                        "only one entity NBT selector pattern is allowed in a selector",
                    );
                    return None;
                }
                parts.nbt = Some(value.clone());
            }
            PredicateExpr::And { left, right, .. } => {
                self.apply_selector_predicate(left, parts)?;
                self.apply_selector_predicate(right, parts)?;
            }
        }
        Some(())
    }

    fn apply_type_predicate(
        &mut self,
        value: &str,
        negated: bool,
        span: Span,
        parts: &mut SelectorParts,
    ) -> Option<()> {
        if !is_safe_selector_token(value, false) {
            self.error(
                codes::SELECT_UNSUPPORTED,
                "type",
                span,
                "entity type must be a lowercase resource location",
            );
            return None;
        }
        if negated {
            if parts.entity_type.as_deref() == Some(value)
                || parts.excluded_types.contains(value)
                || parts.entity_type.is_some()
            {
                if parts.entity_type.as_deref() == Some(value) {
                    self.error(
                        codes::SELECT_UNSATISFIABLE,
                        "type",
                        span,
                        "conjoined positive and negative entity type predicates select no entity",
                    );
                    return None;
                }
                return Some(());
            }
            parts.excluded_types.insert(value.to_owned());
            return Some(());
        }
        if parts.entity_type.as_deref() == Some(value) {
            return Some(());
        }
        if parts.entity_type.is_some() || parts.excluded_types.contains(value) {
            self.error(
                codes::SELECT_UNSATISFIABLE,
                "type",
                span,
                "conjoined entity type predicates select no entity",
            );
            return None;
        }
        parts.entity_type = Some(value.to_owned());
        parts.excluded_types.clear();
        Some(())
    }

    fn apply_tag_predicate(
        &mut self,
        value: &str,
        negated: bool,
        span: Span,
        parts: &mut SelectorParts,
    ) -> Option<()> {
        if !is_safe_selector_token(value, true) {
            self.error(
                codes::SELECT_UNSUPPORTED,
                "type",
                span,
                "entity tag must be a non-empty tag token",
            );
            return None;
        }
        let candidate = if negated {
            format!("!{value}")
        } else {
            value.to_owned()
        };
        let opposite = if negated {
            value.to_owned()
        } else {
            format!("!{value}")
        };
        if parts.tags.contains(&opposite) {
            self.error(
                codes::SELECT_UNSATISFIABLE,
                "type",
                span,
                "conjoined positive and negative tag predicates select no entity",
            );
            return None;
        }
        parts.tags.insert(candidate);
        Some(())
    }

    fn apply_score_predicate(
        &mut self,
        objective: &str,
        objective_span: Span,
        op: CompareOp,
        value: &IntExpr,
        span: Span,
        parts: &mut SelectorParts,
    ) -> Option<()> {
        if matches!(op, CompareOp::Ne) {
            self.error(
                codes::SELECT_UNSUPPORTED,
                "type",
                span,
                "`!=` cannot be represented as one positive score interval",
            );
            return None;
        }
        if !is_safe_objective_name(objective) {
            self.error(
                codes::SELECT_UNSUPPORTED,
                "type",
                objective_span,
                "scoreboard objective name contains unsupported characters",
            );
            return None;
        }
        if self.selector_bound_uses_runtime_local(value) {
            self.error(
                codes::SELECT_UNSUPPORTED,
                "type",
                span,
                "runtime locals cannot be used in a select predicate",
            );
            return None;
        }
        let boundary = i64::from(self.evaluate(value)?);
        let (mut low, mut high) = parts.scores.get(objective).copied().unwrap_or((None, None));
        match op {
            CompareOp::Lt => {
                high = Some(high.map_or(boundary - 1, |existing| existing.min(boundary - 1)));
            }
            CompareOp::Le => {
                high = Some(high.map_or(boundary, |existing| existing.min(boundary)));
            }
            CompareOp::Gt => {
                low = Some(low.map_or(boundary + 1, |existing| existing.max(boundary + 1)));
            }
            CompareOp::Ge => {
                low = Some(low.map_or(boundary, |existing| existing.max(boundary)));
            }
            CompareOp::Eq => {
                low = Some(low.map_or(boundary, |existing| existing.max(boundary)));
                high = Some(high.map_or(boundary, |existing| existing.min(boundary)));
            }
            CompareOp::Ne => return None,
        }
        if high.is_some_and(|value| value < i64::from(i32::MIN))
            || low.is_some_and(|value| value > i64::from(i32::MAX))
            || matches!((low, high), (Some(low), Some(high)) if low > high)
        {
            self.error(
                codes::SELECT_UNSATISFIABLE,
                "type",
                span,
                "conjoined score predicates leave no representable interval",
            );
            return None;
        }
        parts.scores.insert(objective.to_owned(), (low, high));
        Some(())
    }

    fn apply_distance_predicate(
        &mut self,
        op: CompareOp,
        value: &IntExpr,
        span: Span,
        parts: &mut SelectorParts,
    ) -> Option<()> {
        if self.selector_bound_uses_runtime_local(value) {
            self.error(
                codes::SELECT_UNSUPPORTED,
                "type",
                span,
                "runtime locals cannot be used in a select predicate",
            );
            return None;
        }
        let boundary = i64::from(self.evaluate(value)?);
        let (mut low, mut high) = parts.distance.unwrap_or((None, None));
        match op {
            CompareOp::Le => {
                high = Some(high.map_or(boundary, |existing| existing.min(boundary)));
            }
            CompareOp::Ge => {
                low = Some(low.map_or(boundary, |existing| existing.max(boundary)));
            }
            CompareOp::Lt | CompareOp::Gt | CompareOp::Eq | CompareOp::Ne => {
                self.error(
                    codes::SELECT_UNSUPPORTED,
                    "type",
                    span,
                    "`distance` currently supports only `<=` and `>=`",
                );
                return None;
            }
        }
        if matches!((low, high), (Some(low), Some(high)) if low > high) {
            self.error(
                codes::SELECT_UNSATISFIABLE,
                "type",
                span,
                "conjoined distance predicates leave no representable interval",
            );
            return None;
        }
        parts.distance = Some((low, high));
        Some(())
    }

    fn apply_gamemode_predicate(
        &mut self,
        value: &str,
        negated: bool,
        span: Span,
        parts: &mut SelectorParts,
    ) -> Option<()> {
        if !matches!(value, "survival" | "creative" | "adventure" | "spectator") {
            self.error(
                codes::SELECT_UNSUPPORTED,
                "type",
                span,
                "gamemode must be `survival`, `creative`, `adventure`, or `spectator`",
            );
            return None;
        }
        if parts.gamemode.is_some() {
            self.error(
                codes::SELECT_UNSUPPORTED,
                "type",
                span,
                "only one gamemode predicate is supported in one selector",
            );
            return None;
        }
        parts.gamemode = Some((value.to_owned(), negated));
        Some(())
    }

    fn selector_bound_uses_runtime_local(&self, value: &IntExpr) -> bool {
        match value {
            IntExpr::Constant(path) => {
                path.segments.len() == 1 && self.variables.contains_key(&path.segments[0].text)
            }
            IntExpr::Neg { operand, .. }
            | IntExpr::Group { inner: operand, .. }
            | IntExpr::Cast { value: operand, .. } => {
                self.selector_bound_uses_runtime_local(operand)
            }
            IntExpr::Binary { left, right, .. } => {
                self.selector_bound_uses_runtime_local(left)
                    || self.selector_bound_uses_runtime_local(right)
            }
            IntExpr::Literal { .. }
            | IntExpr::BoolLiteral { .. }
            | IntExpr::EnumVariant { .. }
            | IntExpr::StructLiteral { .. }
            | IntExpr::Await { .. }
            | IntExpr::Spawn { .. }
            | IntExpr::Call { .. }
            | IntExpr::AssociatedCall { .. }
            | IntExpr::EntityNbtInt { .. }
            | IntExpr::BlockNbtInt { .. }
            | IntExpr::EntityScore { .. }
            | IntExpr::EntityCount { .. }
            | IntExpr::BlockMatches { .. }
            | IntExpr::PositionInt { .. }
            | IntExpr::LocationScore { .. }
            | IntExpr::GlobalScore { .. }
            | IntExpr::PredicateMatches { .. }
            | IntExpr::BlockNbtMatches { .. }
            | IntExpr::GameTime { .. }
            | IntExpr::GameRule { .. } => false,
            IntExpr::ArrayLiteral { .. }
            | IntExpr::Index { .. }
            | IntExpr::Field { .. }
            | IntExpr::MethodCall { .. } => true,
        }
    }

    fn analyze_condition(&mut self, condition: &Condition) -> Option<AnalyzedCondition> {
        match condition {
            Condition::Bool { value, .. } => Some(AnalyzedCondition::Bool(*value)),
            Condition::Compare {
                left,
                op,
                right,
                span,
            } => {
                let value = self.analyze_comparison_value(left, *op, right, *span)?;
                match value {
                    AnalyzedIntExpr::Literal(value) => Some(AnalyzedCondition::Bool(value != 0)),
                    AnalyzedIntExpr::Compare { op, left, right } => {
                        Some(AnalyzedCondition::Compare {
                            op,
                            left: *left,
                            right: *right,
                        })
                    }
                    other => Some(AnalyzedCondition::Compare {
                        op: CompareOp::Eq,
                        left: other,
                        right: AnalyzedIntExpr::Literal(1),
                    }),
                }
            }
            _ => {
                let value = self.analyze_bool_value(condition)?;
                if let AnalyzedIntExpr::Literal(value) = value {
                    Some(AnalyzedCondition::Bool(value != 0))
                } else {
                    Some(AnalyzedCondition::Compare {
                        op: CompareOp::Eq,
                        left: value,
                        right: AnalyzedIntExpr::Literal(1),
                    })
                }
            }
        }
    }

    fn analyze_comparison_value(
        &mut self,
        left: &IntExpr,
        op: CompareOp,
        right: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let (left_value, left_type) = self.analyze_value_int_expr(left, None)?;
        let (right_value, right_type) = self.analyze_value_int_expr(right, Some(&left_type))?;
        if left_type != right_type {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                format!(
                    "comparison operands must have the same type, found `{}` and `{}`",
                    left_type.display(),
                    right_type.display()
                ),
            );
            return None;
        }
        if self.type_contains_task(&left_type) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                "values containing `Task` handles do not support `==` or `!=`",
            );
            return None;
        }
        match (left_value, right_value) {
            (AnalyzedValueExpr::Scalar(left), AnalyzedValueExpr::Scalar(right)) => {
                if let (
                    AnalyzedIntExpr::Literal(left_literal),
                    AnalyzedIntExpr::Literal(right_literal),
                ) = (&left, &right)
                {
                    return Some(AnalyzedIntExpr::Literal(i32::from(compare_ints(
                        op,
                        *left_literal,
                        *right_literal,
                    ))));
                }
                Some(AnalyzedIntExpr::Compare {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                })
            }
            (AnalyzedValueExpr::Struct(left), AnalyzedValueExpr::Struct(right)) => {
                if !matches!(op, CompareOp::Eq | CompareOp::Ne) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        span,
                        "struct values support only `==` and `!=` comparisons",
                    );
                    return None;
                }
                let shape = self.compare_shape(&left_type)?;
                if Self::compare_shape_has_array(&shape) {
                    return Some(AnalyzedIntExpr::ValueCompare {
                        left: Box::new(AnalyzedValueExpr::Struct(left)),
                        right: Box::new(AnalyzedValueExpr::Struct(right)),
                        shape,
                        negated: op == CompareOp::Ne,
                    });
                }
                let leaves = left_type
                    .struct_name()
                    .map_or_else(Vec::new, |name| self.struct_leaves(name));
                Some(AnalyzedIntExpr::StructCompare {
                    left: Box::new(left),
                    right: Box::new(right),
                    leaves,
                    negated: op == CompareOp::Ne,
                })
            }
            (AnalyzedValueExpr::Array(left), AnalyzedValueExpr::Array(right)) => {
                if !matches!(op, CompareOp::Eq | CompareOp::Ne) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        span,
                        "array values support only `==` and `!=` comparisons",
                    );
                    return None;
                }
                let shape = self.compare_shape(&left_type)?;
                Some(AnalyzedIntExpr::ValueCompare {
                    left: Box::new(AnalyzedValueExpr::Array(left)),
                    right: Box::new(AnalyzedValueExpr::Array(right)),
                    shape,
                    negated: op == CompareOp::Ne,
                })
            }
            _ => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    span,
                    "comparison operands must have the same type",
                );
                None
            }
        }
    }

    fn analyze_bool_value(&mut self, condition: &Condition) -> Option<AnalyzedIntExpr> {
        match condition {
            Condition::Bool { value, .. } => Some(AnalyzedIntExpr::Literal(i32::from(*value))),
            Condition::Value { expression, span } => {
                let (value, ty) = self.analyze_scalar_expr(expression)?;
                if ty != CheckedType::Bool {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        format!(
                            "condition must be a `Bool` expression, found `{}`",
                            ty.display()
                        ),
                    );
                    return None;
                }
                Some(value)
            }
            Condition::Compare {
                left,
                op,
                right,
                span,
            } => self.analyze_comparison_value(left, *op, right, *span),
            Condition::Not { operand, span: _ } => {
                let operand = self.analyze_bool_value(operand)?;
                if let AnalyzedIntExpr::Literal(value) = operand {
                    Some(AnalyzedIntExpr::Literal(i32::from(value == 0)))
                } else {
                    Some(AnalyzedIntExpr::Not(Box::new(operand)))
                }
            }
            Condition::And { left, right, .. } => {
                let left = self.analyze_bool_value(left)?;
                let right = self.analyze_bool_value(right)?;
                if let (
                    AnalyzedIntExpr::Literal(left_value),
                    AnalyzedIntExpr::Literal(right_value),
                ) = (&left, &right)
                {
                    return Some(AnalyzedIntExpr::Literal(i32::from(
                        *left_value != 0 && *right_value != 0,
                    )));
                }
                Some(AnalyzedIntExpr::And(Box::new(left), Box::new(right)))
            }
            Condition::Or { left, right, .. } => {
                let left = self.analyze_bool_value(left)?;
                let right = self.analyze_bool_value(right)?;
                if let (
                    AnalyzedIntExpr::Literal(left_value),
                    AnalyzedIntExpr::Literal(right_value),
                ) = (&left, &right)
                {
                    return Some(AnalyzedIntExpr::Literal(i32::from(
                        *left_value != 0 || *right_value != 0,
                    )));
                }
                Some(AnalyzedIntExpr::Or(Box::new(left), Box::new(right)))
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn analyze_scalar_expr(
        &mut self,
        expression: &IntExpr,
    ) -> Option<(AnalyzedIntExpr, CheckedType)> {
        match expression {
            IntExpr::Literal { value, .. } => {
                Some((AnalyzedIntExpr::Literal(*value), CheckedType::Int))
            }
            IntExpr::StructLiteral { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    *span,
                    "a struct value cannot be used as a scalar expression",
                );
                None
            }
            IntExpr::ArrayLiteral { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    *span,
                    "an array value cannot be used as a scalar expression",
                );
                None
            }
            IntExpr::Index { span, .. }
            | IntExpr::Field { span, .. }
            | IntExpr::MethodCall { span, .. } => {
                let (value, ty) = self.analyze_value_int_expr(expression, None)?;
                self.expect_scalar_value(value, ty, *span)
            }
            IntExpr::BoolLiteral { value, .. } => Some((
                AnalyzedIntExpr::Literal(i32::from(*value)),
                CheckedType::Bool,
            )),
            IntExpr::EnumVariant {
                path,
                type_args,
                variant,
                span: _,
            } => self
                .resolve_enum_variant_discriminant(path, variant, type_args, None)
                .map(|(value, ty)| (AnalyzedIntExpr::Literal(value), ty)),
            IntExpr::Cast { value, ty, span } => self.analyze_cast(value, ty, *span),
            IntExpr::Await { value, span } => {
                let (value, ty) = self.analyze_await_expression(value, *span, true)??;
                let (scalar, ty) = self.expect_scalar_value(value, ty, *span)?;
                Some((scalar, ty))
            }
            IntExpr::Spawn {
                callee,
                type_args,
                method_type_args,
                args,
                associated,
                span,
            } => self.analyze_spawn_expression(
                callee,
                type_args,
                method_type_args,
                args,
                *associated,
                *span,
            ),
            IntExpr::Constant(path) => {
                if path
                    .segments
                    .first()
                    .is_some_and(|first| first.text == "self")
                    && !self.variables.contains_key("self")
                {
                    self.error(
                        codes::UNKNOWN_VARIABLE,
                        "name",
                        path.span,
                        "`self` is only available in methods with a `self` receiver",
                    );
                    return None;
                }
                if path.segments.len() >= 2 && self.path_starts_with_struct_local(path) {
                    let access = self.resolve_struct_field_path(path)?;
                    return match access {
                        StructAccess::Scalar { value, ty } => Some((value, ty)),
                        StructAccess::Struct { ty, .. } => {
                            self.error(
                                codes::INVALID_ARGUMENT,
                                "type",
                                path.span,
                                format!(
                                    "expected a scalar expression, found struct `{}`",
                                    ty.display()
                                ),
                            );
                            None
                        }
                        StructAccess::Array { ty, .. } => {
                            self.error(
                                codes::INVALID_ARGUMENT,
                                "type",
                                path.span,
                                format!(
                                    "expected a scalar expression, found array `{}`",
                                    ty.display()
                                ),
                            );
                            None
                        }
                        StructAccess::Error => None,
                    };
                }
                if path.segments.len() == 1
                    && let Some(local) = self.variables.get(&path.segments[0].text).cloned()
                {
                    if matches!(local.ty, CheckedType::Struct(_)) {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            path.span,
                            format!(
                                "variable `{}` has struct type `{}` and cannot be used as a scalar expression",
                                path.segments[0].text,
                                local.ty.display()
                            ),
                        );
                        return None;
                    }
                    if matches!(local.ty, CheckedType::Array(_)) {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            path.span,
                            format!(
                                "variable `{}` has array type `{}` and cannot be used as a scalar expression",
                                path.segments[0].text,
                                local.ty.display()
                            ),
                        );
                        return None;
                    }
                    return Some((AnalyzedIntExpr::Local(local.slot), local.ty));
                }
                if path.segments.len() == 2
                    && path.segments[0].text == "player"
                    && path.segments[1].text == "health"
                    && (self.in_execute_block || self.hook_self_available)
                {
                    return Some((AnalyzedIntExpr::PlayerHealth, CheckedType::Int));
                }
                if path.segments.len() == 2
                    && path.segments[0].text == "player"
                    && path.segments[1].text == "y"
                    && (self.in_execute_block || self.hook_self_available)
                {
                    return Some((AnalyzedIntExpr::PlayerY, CheckedType::Int));
                }
                let (value, ty) = self.resolve_scalar_constant(path)?;
                Some((AnalyzedIntExpr::Literal(value), ty))
            }
            IntExpr::Neg { operand, .. } => {
                let (inner, ty) = self.analyze_scalar_expr(operand)?;
                if ty != CheckedType::Int {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        operand.span(),
                        format!("unary `-` expects `Int`, found `{}`", ty.display()),
                    );
                    return None;
                }
                Some((
                    match inner {
                        AnalyzedIntExpr::Literal(value) => {
                            AnalyzedIntExpr::Literal(value.wrapping_neg())
                        }
                        other => AnalyzedIntExpr::Neg(Box::new(other)),
                    },
                    CheckedType::Int,
                ))
            }
            IntExpr::Group { inner, .. } => self.analyze_scalar_expr(inner),
            IntExpr::Binary {
                op,
                left,
                right,
                span,
            } => {
                let (left_value, left_ty) = self.analyze_scalar_expr(left)?;
                if left_ty != CheckedType::Int {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        left.span(),
                        format!(
                            "arithmetic expects `Int` operands, found `{}`",
                            left_ty.display()
                        ),
                    );
                    return None;
                }
                let (right_value, right_ty) = self.analyze_scalar_expr(right)?;
                if right_ty != CheckedType::Int {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        right.span(),
                        format!(
                            "arithmetic expects `Int` operands, found `{}`",
                            right_ty.display()
                        ),
                    );
                    return None;
                }
                if let (
                    AnalyzedIntExpr::Literal(left_literal),
                    AnalyzedIntExpr::Literal(right_literal),
                ) = (&left_value, &right_value)
                {
                    return self
                        .apply_binary(*op, *left_literal, *right_literal, *span)
                        .map(|value| (AnalyzedIntExpr::Literal(value), CheckedType::Int));
                }
                if matches!(op, IntOp::Div | IntOp::Rem)
                    && matches!(&right_value, AnalyzedIntExpr::Literal(0))
                {
                    self.error(
                        codes::DIVISION_BY_ZERO,
                        "const",
                        right.span(),
                        "division by zero in integer expression",
                    );
                    return None;
                }
                Some((
                    AnalyzedIntExpr::Binary {
                        op: *op,
                        left: Box::new(left_value),
                        right: Box::new(right_value),
                    },
                    CheckedType::Int,
                ))
            }
            IntExpr::EntityNbtInt { path, span } => {
                if !is_valid_nbt_path(path) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        "entity_nbt_int expects a nonempty NBT path using letters, digits, `_`, `.`, brackets, quotes, and simple `{...}` filters",
                    );
                    return None;
                }
                Some((
                    AnalyzedIntExpr::EntityNbtInt { path: path.clone() },
                    CheckedType::Int,
                ))
            }
            IntExpr::BlockNbtInt { path, span } => {
                if !is_valid_nbt_path(path) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        "block_nbt_int expects a nonempty NBT path using letters, digits, `_`, `.`, brackets, quotes, and simple `{...}` filters",
                    );
                    return None;
                }
                Some((
                    AnalyzedIntExpr::BlockNbtInt { path: path.clone() },
                    CheckedType::Int,
                ))
            }
            IntExpr::EntityScore { key, span } => {
                if !is_valid_state_key(key) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        "entity_score expects a nonempty key of lowercase letters, digits, and `_`",
                    );
                    return None;
                }
                self.entity_score_keys.insert(key.clone());
                Some((
                    AnalyzedIntExpr::EntityScore { key: key.clone() },
                    CheckedType::Int,
                ))
            }
            IntExpr::EntityCount { selector, .. } => {
                let selector = self.resolve_selector(selector)?;
                Some((AnalyzedIntExpr::EntityCount { selector }, CheckedType::Int))
            }
            IntExpr::BlockMatches { block, span } => {
                if !is_valid_block_predicate(block, self.profile) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        "block_matches expects a valid block id with optional `property=value` states",
                    );
                    return None;
                }
                Some((
                    AnalyzedIntExpr::BlockMatches {
                        block: block.clone(),
                    },
                    CheckedType::Int,
                ))
            }
            IntExpr::PositionInt { axis, span } => {
                let index = match axis.as_str() {
                    "x" => 0,
                    "y" => 1,
                    "z" => 2,
                    _ => {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            *span,
                            "position_int expects `\"x\"`, `\"y\"`, or `\"z\"`",
                        );
                        return None;
                    }
                };
                Some((
                    AnalyzedIntExpr::PositionInt { axis: index },
                    CheckedType::Int,
                ))
            }
            IntExpr::LocationScore { key, span } => {
                if !is_valid_state_key(key) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        "location_score expects a nonempty key of lowercase letters, digits, and `_`",
                    );
                    return None;
                }
                self.location_score_keys.insert(key.clone());
                Some((
                    AnalyzedIntExpr::LocationScore { key: key.clone() },
                    CheckedType::Int,
                ))
            }
            IntExpr::GlobalScore { key, span } => {
                if !is_valid_state_key(key) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        "global_score expects a nonempty key of lowercase letters, digits, and `_`",
                    );
                    return None;
                }
                self.global_score_keys.insert(key.clone());
                Some((
                    AnalyzedIntExpr::GlobalScore { key: key.clone() },
                    CheckedType::Int,
                ))
            }
            IntExpr::PredicateMatches { condition, span } => {
                let condition = self.evaluate_text_expr(condition)?;
                let index = self.register_predicate(condition, *span)?;
                Some((
                    AnalyzedIntExpr::PredicateMatches { index },
                    CheckedType::Int,
                ))
            }
            IntExpr::BlockNbtMatches { nbt, span } => {
                let index = self.block_nbt_predicate(nbt, *span)?;
                Some((
                    AnalyzedIntExpr::PredicateMatches { index },
                    CheckedType::Int,
                ))
            }
            IntExpr::GameTime { .. } => Some((AnalyzedIntExpr::GameTime, CheckedType::Int)),
            IntExpr::GameRule { rule, span } => {
                if !is_valid_gamerule_name(rule) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        "gamerule_int expects a nonempty rule name using letters, digits, `_`, `.`, `-`, and `:`",
                    );
                    return None;
                }
                Some((
                    AnalyzedIntExpr::GameRule { rule: rule.clone() },
                    CheckedType::Int,
                ))
            }
            IntExpr::Call {
                callee,
                type_args,
                args,
                span,
            } => {
                let (value, ty) =
                    self.analyze_call_expression(callee, type_args, args, *span, None)?;
                self.expect_scalar_value(value, ty, *span)
            }
            IntExpr::AssociatedCall {
                type_path,
                type_args,
                method_type_args,
                name,
                args,
                span,
            } => {
                let (value, ty) = self.analyze_associated_call_expression(
                    type_path,
                    name,
                    type_args,
                    method_type_args,
                    args,
                    *span,
                    None,
                )?;
                self.expect_scalar_value(value, ty, *span)
            }
        }
    }

    fn resolve_bound_arguments(
        &mut self,
        bound: &TypeRef,
        bindings: &BTreeMap<String, CheckedType>,
    ) -> Option<(String, Vec<CheckedType>)> {
        let Some((trait_name, trait_args)) = trait_reference_parts(bound) else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                bound_span(bound),
                "a trait bound must name a trait",
            );
            return None;
        };
        let Some(info) = self.traits.get(&trait_name).cloned() else {
            self.error(
                codes::UNKNOWN_NAME,
                "name",
                bound_span(bound),
                format!("unknown trait `{}`", display_type_name(&trait_name)),
            );
            return None;
        };
        if info.type_params.len() != trait_args.len() {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                bound_span(bound),
                format!(
                    "trait `{}` expects {} type argument(s), found {}",
                    display_type_name(&trait_name),
                    info.type_params.len(),
                    trait_args.len()
                ),
            );
            return None;
        }
        let mut resolved = Vec::with_capacity(trait_args.len());
        for argument in &trait_args {
            resolved.push(self.resolve_type_ref_with(argument, bindings)?);
        }
        Some((trait_name, resolved))
    }

    fn check_type_param_bounds(
        &mut self,
        parameters: &[TypeParamDecl],
        bindings: &BTreeMap<String, CheckedType>,
        span: Span,
    ) -> bool {
        let mut valid = true;
        for parameter in parameters {
            let Some(value_type) = bindings.get(&parameter.name.text).cloned() else {
                continue;
            };
            for bound in &parameter.bounds {
                let Some((trait_name, trait_args)) = self.resolve_bound_arguments(bound, bindings)
                else {
                    valid = false;
                    continue;
                };
                if !self.type_satisfies_trait(&value_type, &trait_name, &trait_args) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        span,
                        format!(
                            "type `{}` does not implement trait `{}`",
                            value_type.display(),
                            display_type_name(&trait_name)
                        ),
                    );
                    valid = false;
                }
            }
        }
        valid
    }

    fn type_params_satisfied(
        &mut self,
        parameters: &[TypeParamDecl],
        bindings: &BTreeMap<String, CheckedType>,
    ) -> bool {
        for parameter in parameters {
            let Some(value_type) = bindings.get(&parameter.name.text).cloned() else {
                continue;
            };
            for bound in &parameter.bounds {
                let Some((trait_name, trait_args)) = self.resolve_bound_arguments(bound, bindings)
                else {
                    return false;
                };
                if !self.type_satisfies_trait(&value_type, &trait_name, &trait_args) {
                    return false;
                }
            }
        }
        true
    }

    fn find_trait_impl_for(
        &mut self,
        ty: &CheckedType,
        trait_name: &str,
        trait_args: &[CheckedType],
    ) -> Option<(TraitImplEntry, BTreeMap<String, CheckedType>)> {
        let entries = self.trait_impls.clone();
        for entry in entries {
            if entry.trait_name != trait_name || entry.trait_args.len() != trait_args.len() {
                continue;
            }
            let mut bindings = BTreeMap::new();
            let mut matched =
                self.unify_type_pattern(&entry.target, ty, &entry.impl_params, &mut bindings);
            if matched {
                for (pattern, actual) in entry.trait_args.iter().zip(trait_args) {
                    if !self.unify_type_pattern(pattern, actual, &entry.impl_params, &mut bindings)
                    {
                        matched = false;
                        break;
                    }
                }
            }
            if !matched {
                continue;
            }
            let key = format!(
                "{}:{}:{}",
                trait_name,
                type_identity_key(ty),
                type_args_cache_key(trait_args)
            );
            if !self.checking_bounds.insert(key.clone()) {
                return Some((entry, bindings));
            }
            let satisfied = self.type_params_satisfied(&entry.impl_type_params, &bindings);
            self.checking_bounds.remove(&key);
            if satisfied {
                return Some((entry, bindings));
            }
        }
        None
    }

    fn type_satisfies_trait(
        &mut self,
        ty: &CheckedType,
        trait_name: &str,
        trait_args: &[CheckedType],
    ) -> bool {
        self.find_trait_impl_for(ty, trait_name, trait_args)
            .is_some()
    }

    fn trait_is_supertrait(&self, sub_trait: &str, target: &str) -> bool {
        if sub_trait == target {
            return true;
        }
        let mut stack = vec![sub_trait.to_owned()];
        let mut visited = BTreeSet::new();
        while let Some(current) = stack.pop() {
            if !visited.insert(current.clone()) {
                continue;
            }
            let Some(info) = self.traits.get(&current) else {
                continue;
            };
            for supertrait in &info.supertraits {
                let Some((name, _)) = trait_reference_parts(supertrait) else {
                    continue;
                };
                if name == target {
                    return true;
                }
                stack.push(name);
            }
        }
        false
    }

    fn trait_is_visible(&self, trait_name: &str) -> bool {
        self.visible_traits
            .iter()
            .any(|visible| self.trait_is_supertrait(visible, trait_name))
    }

    fn resolve_associated_type_lookup(
        &mut self,
        base: &CheckedType,
        trait_name: Option<&str>,
        trait_args: Option<&[CheckedType]>,
        associated: &str,
        span: Span,
    ) -> Option<CheckedType> {
        let entries = self.trait_impls.clone();
        let mut matches = Vec::new();
        for entry in entries {
            if let Some(trait_name) = trait_name
                && entry.trait_name != trait_name
            {
                continue;
            }
            let Some(definition) = entry.associated_types.get(associated).cloned() else {
                continue;
            };
            if let Some(trait_args) = trait_args
                && entry.trait_args.len() != trait_args.len()
            {
                continue;
            }
            let mut bindings = BTreeMap::new();
            if !self.unify_type_pattern(&entry.target, base, &entry.impl_params, &mut bindings) {
                continue;
            }
            if let Some(trait_args) = trait_args {
                let mut all_bound = true;
                for (pattern, actual) in entry.trait_args.iter().zip(trait_args) {
                    if !self.unify_type_pattern(pattern, actual, &entry.impl_params, &mut bindings)
                    {
                        all_bound = false;
                        break;
                    }
                }
                if !all_bound {
                    continue;
                }
            }
            if !self.type_params_satisfied(&entry.impl_type_params, &bindings) {
                continue;
            }
            matches.push((entry, bindings, definition));
        }
        if matches.is_empty() {
            let trait_label = trait_name.map_or_else(String::new, |trait_name| {
                format!(" from trait `{}`", display_type_name(trait_name))
            });
            self.error(
                codes::UNKNOWN_NAME,
                "name",
                span,
                format!(
                    "type `{}` has no associated type `{associated}`{trait_label}",
                    base.display()
                ),
            );
            return None;
        }
        if matches.len() > 1 {
            let traits: Vec<String> = matches
                .iter()
                .map(|(entry, _, _)| display_type_name(&entry.trait_name))
                .collect();
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                format!(
                    "associated type `{associated}` on `{}` is ambiguous between traits {}",
                    base.display(),
                    traits.join(", ")
                ),
            );
            return None;
        }
        let (_, bindings, definition) = matches.remove(0);
        let saved_self = self.self_type_binding.replace(base.clone());
        let saved_associated = std::mem::take(&mut self.associated_types);
        let saved_trait = self.current_trait_name.take();
        let result = self.resolve_type_ref_with(&definition, &bindings);
        self.self_type_binding = saved_self;
        self.associated_types = saved_associated;
        self.current_trait_name = saved_trait;
        result
    }

    fn resolve_type_ref(&mut self, ty: &TypeRef) -> Option<CheckedType> {
        let bindings = self.type_bindings.clone();
        self.resolve_type_ref_with(ty, &bindings)
    }

    #[allow(clippy::too_many_lines)]
    fn resolve_type_ref_with(
        &mut self,
        ty: &TypeRef,
        bindings: &BTreeMap<String, CheckedType>,
    ) -> Option<CheckedType> {
        match ty {
            TypeRef::Int => Some(CheckedType::Int),
            TypeRef::Bool => Some(CheckedType::Bool),
            TypeRef::Named(path) => self.resolve_type_path_with(path, bindings),
            TypeRef::Associated {
                base,
                trait_ref,
                name,
                ..
            } => {
                let trait_parts = if let Some(trait_ref) = trait_ref {
                    let Some((trait_name, trait_args)) = trait_reference_parts(trait_ref) else {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            name.span,
                            "associated type projection must name a trait",
                        );
                        return None;
                    };
                    let mut resolved_args = Vec::with_capacity(trait_args.len());
                    for argument in &trait_args {
                        resolved_args.push(self.resolve_type_ref_with(argument, bindings)?);
                    }
                    Some((trait_name, resolved_args))
                } else {
                    None
                };
                let trait_name = trait_parts
                    .as_ref()
                    .map(|(trait_name, _)| trait_name.as_str());
                let trait_args = trait_parts
                    .as_ref()
                    .map(|(_, trait_args)| trait_args.as_slice());
                if matches!(
                    base.as_ref(),
                    TypeRef::Named(path)
                        if path.segments.len() == 1 && path.segments[0].text == "Self"
                ) {
                    let matches_current =
                        trait_name.is_none() || trait_name == self.current_trait_name.as_deref();
                    if matches_current && let Some(found) = self.associated_types.get(&name.text) {
                        return Some(found.clone());
                    }
                    if let Some(self_type) = self.self_type_binding.clone() {
                        return self.resolve_associated_type_lookup(
                            &self_type, trait_name, trait_args, &name.text, name.span,
                        );
                    }
                    self.error(
                        codes::UNKNOWN_NAME,
                        "name",
                        name.span,
                        format!("unknown associated type `Self::{}`", name.text),
                    );
                    return None;
                }
                let base_type = self.resolve_type_ref_with(base, bindings)?;
                self.resolve_associated_type_lookup(
                    &base_type, trait_name, trait_args, &name.text, name.span,
                )
            }
            TypeRef::Generic { path, args } => {
                if path.segments.len() == 1 && path.segments[0].text == "Task" {
                    if args.len() != 1 {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            path.span,
                            "`Task` requires one result type argument: write `Task<T>` or `Task<Void>`",
                        );
                        return None;
                    }
                    if matches!(
                        &args[0],
                        TypeRef::Named(void)
                            if void.segments.len() == 1 && void.segments[0].text == "Void"
                    ) {
                        return Some(CheckedType::Task(None));
                    }
                    let inner = self.resolve_type_ref_with(&args[0], bindings)?;
                    return Some(CheckedType::Task(Some(Box::new(inner))));
                }
                let mut resolved = Vec::with_capacity(args.len());
                for argument in args {
                    resolved.push(self.resolve_type_ref_with(argument, bindings)?);
                }
                let base = self.resolve_generic_base(path, bindings)?;
                if self.generic_structs.contains_key(&base) {
                    let key = self.instantiate_struct(&base, &resolved, path.span)?;
                    return Some(CheckedType::Struct(key));
                }
                if self.generic_enums.contains_key(&base) {
                    let key = self.instantiate_enum(&base, resolved, path.span)?;
                    return Some(CheckedType::Enum(key));
                }
                if self.enums.contains_key(&base)
                    || self.structs.contains_key(&base)
                    || matches!(base.as_str(), "Int" | "Bool")
                {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        path.span,
                        format!(
                            "type `{}` does not take type arguments",
                            display_type_name(&base)
                        ),
                    );
                    return None;
                }
                let display = path.joined();
                self.error(
                    codes::UNKNOWN_NAME,
                    "name",
                    path.span,
                    format!("unknown type `{display}`"),
                );
                None
            }
            TypeRef::Array(inner) => Some(CheckedType::Array(Box::new(
                self.resolve_type_ref_with(inner, bindings)?,
            ))),
        }
    }

    fn resolve_generic_base(
        &mut self,
        path: &Path,
        bindings: &BTreeMap<String, CheckedType>,
    ) -> Option<String> {
        if path.segments.len() == 1 {
            let name = path.segments[0].text.clone();
            if bindings.contains_key(&name) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    path.span,
                    format!("type parameter `{name}` cannot take type arguments"),
                );
                return None;
            }
            return Some(name);
        }
        let display = path.joined();
        self.error(
            codes::UNKNOWN_NAME,
            "name",
            path.span,
            format!("unknown type `{display}`"),
        );
        None
    }

    fn resolve_type_path(&mut self, path: &Path) -> Option<CheckedType> {
        let bindings = self.type_bindings.clone();
        self.resolve_type_path_with(path, &bindings)
    }

    fn resolve_type_path_with(
        &mut self,
        path: &Path,
        bindings: &BTreeMap<String, CheckedType>,
    ) -> Option<CheckedType> {
        if path.segments.len() == 1 {
            let name = path.segments[0].text.clone();
            if name == "Self" {
                if let Some(self_type) = self.self_type_binding.clone() {
                    return Some(self_type);
                }
                self.error(
                    codes::UNKNOWN_NAME,
                    "name",
                    path.span,
                    "`Self` is only available inside trait and impl declarations",
                );
                return None;
            }
            if let Some(bound) = bindings.get(&name) {
                return Some(bound.clone());
            }
            match name.as_str() {
                "Int" => return Some(CheckedType::Int),
                "Bool" => return Some(CheckedType::Bool),
                "Array" => {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        path.span,
                        "`Array` requires an element type: write `Array<T>`",
                    );
                    return None;
                }
                "Task" => {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        path.span,
                        "`Task` requires a result type: write `Task<T>` or `Task<Void>`",
                    );
                    return None;
                }
                _ => {}
            }
            if self.enums.contains_key(&name) {
                return Some(CheckedType::Enum(name));
            }
            if self.structs.contains_key(&name) {
                return Some(CheckedType::Struct(name));
            }
            if self.generic_enums.contains_key(&name) || self.generic_structs.contains_key(&name) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    path.span,
                    format!(
                        "generic type `{}` requires type arguments",
                        display_type_name(&name)
                    ),
                );
                return None;
            }
        }
        let display = display_type_name(&path.joined());
        self.error(
            codes::UNKNOWN_NAME,
            "name",
            path.span,
            format!("unknown type `{display}`"),
        );
        None
    }

    #[allow(clippy::too_many_lines)]
    fn resolve_enum_variant_discriminant(
        &mut self,
        path: &Path,
        variant: &Name,
        type_args: &[TypeRef],
        expected: Option<&CheckedType>,
    ) -> Option<(i32, CheckedType)> {
        if path.segments.len() == 1 && path.segments[0].text == "Bool" {
            if !type_args.is_empty() {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    path.span,
                    "type `Bool` does not take type arguments",
                );
                return None;
            }
            let value = match variant.text.as_str() {
                "False" => 0,
                "True" => 1,
                _ => {
                    self.error(
                        codes::UNKNOWN_NAME,
                        "name",
                        variant.span,
                        format!("enum `Bool` has no variant `{}`", variant.text),
                    );
                    return None;
                }
            };
            return Some((value, CheckedType::Bool));
        }
        let base = path.joined();
        if let Some(template) = self.generic_enums.get(&base).cloned() {
            let key = if type_args.is_empty() {
                if let Some(CheckedType::Enum(expected_name)) = expected
                    && let Some((expected_base, _)) = self.enum_instance_info(expected_name)
                    && expected_base == base
                {
                    expected_name.clone()
                } else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        path.span,
                        format!(
                            "cannot infer type arguments for `{}`; add explicit type arguments",
                            display_type_name(&base)
                        ),
                    );
                    return None;
                }
            } else {
                let mut args = Vec::with_capacity(type_args.len());
                for argument in type_args {
                    args.push(self.resolve_type_ref(argument)?);
                }
                if args.len() != template.params.len() {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        path.span,
                        format!(
                            "generic type `{}` expects {} type argument(s), found {}",
                            display_type_name(&base),
                            template.params.len(),
                            args.len()
                        ),
                    );
                    return None;
                }
                self.instantiate_enum(&base, args, path.span)?
            };
            let Some(value) = self
                .enums
                .get(&key)
                .and_then(|info| info.variants.get(&variant.text).copied())
            else {
                self.error(
                    codes::UNKNOWN_NAME,
                    "name",
                    variant.span,
                    format!(
                        "enum `{}` has no variant `{}`",
                        display_type_name(&base),
                        variant.text
                    ),
                );
                return None;
            };
            return Some((value, CheckedType::Enum(key)));
        }
        if !type_args.is_empty()
            && (self.enums.contains_key(&base) || self.structs.contains_key(&base))
        {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                path.span,
                format!(
                    "type `{}` does not take type arguments",
                    display_type_name(&base)
                ),
            );
            return None;
        }
        let name = base;
        let Some(value) = self
            .enums
            .get(&name)
            .and_then(|info| info.variants.get(&variant.text).copied())
        else {
            if self.enums.contains_key(&name) {
                self.error(
                    codes::UNKNOWN_NAME,
                    "name",
                    variant.span,
                    format!("enum `{name}` has no variant `{}`", variant.text),
                );
            } else {
                self.error(
                    codes::UNKNOWN_NAME,
                    "name",
                    path.span,
                    format!("unknown enum type `{name}`"),
                );
            }
            return None;
        };
        Some((value, CheckedType::Enum(name)))
    }

    fn analyze_cast(
        &mut self,
        value: &IntExpr,
        ty: &TypeRef,
        span: Span,
    ) -> Option<(AnalyzedIntExpr, CheckedType)> {
        let (inner, source) = self.analyze_scalar_expr(value)?;
        let target = self.resolve_type_ref(ty)?;
        self.convert_cast(inner, &source, &target, span)
    }

    fn convert_cast(
        &mut self,
        value: AnalyzedIntExpr,
        source: &CheckedType,
        target: &CheckedType,
        span: Span,
    ) -> Option<(AnalyzedIntExpr, CheckedType)> {
        if *target == CheckedType::Int && source.is_enum_like() {
            return Some((value, CheckedType::Int));
        }
        if *source == CheckedType::Int && target.is_enum_like() {
            let Some(discriminants) = self.enum_discriminants(target) else {
                self.error(
                    codes::UNKNOWN_NAME,
                    "type",
                    span,
                    format!("unknown enum type `{}`", target.display()),
                );
                return None;
            };
            if let AnalyzedIntExpr::Literal(inner) = &value {
                if discriminants.contains(inner) {
                    return Some((AnalyzedIntExpr::Literal(*inner), target.clone()));
                }
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    span,
                    format!(
                        "value {inner} is not a valid discriminant of `{}`",
                        target.display()
                    ),
                );
                return None;
            }
            return Some((
                AnalyzedIntExpr::EnumCast {
                    value: Box::new(value),
                    discriminants,
                },
                target.clone(),
            ));
        }
        let message = if source.is_enum_like() && target.is_enum_like() {
            "`as` cannot convert directly between enum types; convert to `Int` first"
        } else if source == target {
            "identity `as` conversions are not supported; `as` converts only between `Int` and a unit enum"
        } else {
            "`as` converts only between `Int` and a unit enum"
        };
        self.error(codes::INVALID_ARGUMENT, "type", span, message);
        None
    }

    fn enum_discriminants(&self, ty: &CheckedType) -> Option<Vec<i32>> {
        match ty {
            CheckedType::Bool => Some(vec![0, 1]),
            CheckedType::Enum(name) => self.enums.get(name).map(|info| info.discriminants.clone()),
            CheckedType::Int
            | CheckedType::Struct(_)
            | CheckedType::Array(_)
            | CheckedType::Task(_) => None,
        }
    }

    fn resolve_scalar_constant(&mut self, path: &Path) -> Option<(i32, CheckedType)> {
        let value = self.resolve_constant_value(path)?;
        self.const_scalar_result(&path.joined(), value, path.span)
    }

    fn resolve_constant_value(&mut self, path: &Path) -> Option<ConstValue> {
        if path.segments.len() == 1 {
            let name = path.segments[0].text.clone();
            if let Some(constant) = self.local_constants.get(&name) {
                return Some(constant.clone());
            }
            if self.top_constants.contains_key(&name) {
                return self.resolve_top_constant(&name, path.span);
            }
            if self.local_texts.contains_key(&name) || self.top_texts.contains_key(&name) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    path.span,
                    format!("compile-time text `{name}` cannot be used as an integer"),
                );
                return None;
            }
            if self.local_nbt.contains_key(&name) || self.top_nbt.contains_key(&name) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    path.span,
                    format!("NBT constant `{name}` cannot be used as an integer"),
                );
                return None;
            }
            if self.local_selectors.contains_key(&name) || self.top_selectors.contains_key(&name) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    path.span,
                    format!("selector constant `{name}` cannot be used as an integer"),
                );
                return None;
            }
        }
        if path.segments.len() >= 2 {
            let first = path.segments[0].clone();
            if self.local_constants.contains_key(&first.text)
                || self.top_constants.contains_key(&first.text)
            {
                let single = Path {
                    segments: vec![first.clone()],
                    span: first.span,
                };
                let mut value = self.resolve_constant_value(&single)?;
                for segment in &path.segments[1..] {
                    value = self.const_field_access(&value, segment)?;
                }
                return Some(value);
            }
        }
        let segments: Vec<&str> = path
            .segments
            .iter()
            .map(|name| name.text.as_str())
            .collect();
        let value = match segments.as_slice() {
            ["TICK"] if self.allow_builtin_std && self.imports.contains("std.time") => Some(1),
            ["SECOND"] if self.allow_builtin_std && self.imports.contains("std.time") => Some(20),
            ["std", "time", "TICK"] if self.allow_builtin_std => Some(1),
            ["std", "time", "SECOND"] if self.allow_builtin_std => Some(20),
            _ => None,
        };
        if let Some(value) = value {
            return Some(ConstValue::scalar(value, CheckedType::Int));
        }
        let joined = path.joined();
        let diagnostic = Diagnostic::error(
            codes::UNKNOWN_NAME,
            "name",
            path.span,
            format!("unknown constant `{joined}`"),
        )
        .with_note("declare a `const` name or use `std.time.TICK` and `std.time.SECOND`");
        self.diagnostics.push(diagnostic);
        None
    }

    fn const_scalar_result(
        &mut self,
        name: &str,
        value: ConstValue,
        span: Span,
    ) -> Option<(i32, CheckedType)> {
        match value {
            ConstValue::Scalar(scalar) => Some((scalar.value, scalar.ty)),
            other => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    span,
                    format!(
                        "constant `{name}` has type `{}` and cannot be used as a scalar value",
                        other.ty().display()
                    ),
                );
                None
            }
        }
    }

    fn const_raw_interpolation(
        &mut self,
        name: &str,
        value: ConstValue,
        span: Span,
    ) -> Option<String> {
        match value {
            ConstValue::Scalar(scalar) => Some(scalar.value.to_string()),
            other => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    format!(
                        "constant `{name}` has type `{}` and cannot be interpolated into raw commands",
                        other.ty().display()
                    ),
                );
                None
            }
        }
    }

    fn const_field_access(&mut self, value: &ConstValue, field: &Name) -> Option<ConstValue> {
        match value {
            ConstValue::Struct { name, fields } => {
                if let Some((_, value)) = fields
                    .iter()
                    .find(|(field_name, _)| *field_name == field.text)
                {
                    return Some(value.clone());
                }
                self.error(
                    codes::UNKNOWN_NAME,
                    "name",
                    field.span,
                    format!(
                        "struct `{}` has no field `{}`",
                        name.rsplit('.').next().unwrap_or(name),
                        field.text
                    ),
                );
            }
            other => {
                let ty = other.ty();
                let message = if matches!(ty, CheckedType::Array(_)) {
                    format!(
                        "field access requires a struct value, found `{}`; index the array with `[...]` first",
                        ty.display()
                    )
                } else {
                    format!(
                        "field access requires a struct value, found `{}`",
                        ty.display()
                    )
                };
                self.error(codes::INVALID_ARGUMENT, "const", field.span, message);
            }
        }
        None
    }

    fn path_starts_with_struct_local(&self, path: &Path) -> bool {
        path.segments.len() >= 2
            && self
                .variables
                .get(&path.segments[0].text)
                .is_some_and(|local| matches!(local.ty, CheckedType::Struct(_)))
    }

    fn resolve_struct_field_path(&mut self, path: &Path) -> Option<StructAccess> {
        let first = path.segments.first()?;
        let local = self.variables.get(&first.text).cloned()?;
        let CheckedType::Struct(mut struct_name) = local.ty else {
            return None;
        };
        let mut base = AnalyzedStructExpr::Local(local.slot);
        let mut index = 1_usize;
        while index < path.segments.len() {
            let segment = &path.segments[index];
            let Some(info) = self.structs.get(&struct_name).cloned() else {
                self.error(
                    codes::UNKNOWN_NAME,
                    "type",
                    segment.span,
                    format!("unknown struct type `{struct_name}`"),
                );
                return Some(StructAccess::Error);
            };
            let Some(field) = info
                .fields
                .iter()
                .find(|field| field.name == segment.text)
                .cloned()
            else {
                self.error(
                    codes::UNKNOWN_NAME,
                    "name",
                    segment.span,
                    format!(
                        "struct `{}` has no field `{}`",
                        struct_name.rsplit('.').next().unwrap_or(&struct_name),
                        segment.text
                    ),
                );
                return Some(StructAccess::Error);
            };
            let is_last = index + 1 == path.segments.len();
            if is_last {
                return Some(match field.ty {
                    CheckedType::Struct(_) => StructAccess::Struct {
                        value: AnalyzedStructExpr::Field {
                            base: Box::new(base),
                            field: field.name,
                        },
                        ty: field.ty,
                    },
                    CheckedType::Array(_) => StructAccess::Array {
                        value: AnalyzedArrayExpr::Field {
                            base: Box::new(base),
                            field: field.name,
                        },
                        ty: field.ty,
                    },
                    CheckedType::Int
                    | CheckedType::Bool
                    | CheckedType::Enum(_)
                    | CheckedType::Task(_) => StructAccess::Scalar {
                        value: AnalyzedIntExpr::StructField {
                            base: Box::new(base),
                            field: field.name,
                        },
                        ty: field.ty,
                    },
                });
            }
            let CheckedType::Struct(child) = field.ty else {
                let message = if matches!(field.ty, CheckedType::Array(_)) {
                    format!(
                        "field `{}` has array type `{}` and cannot be accessed with `.`; index it with `[...]` first",
                        field.name,
                        field.ty.display()
                    )
                } else {
                    format!(
                        "field `{}` has scalar type `{}` and cannot be indexed further",
                        field.name,
                        field.ty.display()
                    )
                };
                self.error(codes::INVALID_ARGUMENT, "type", segment.span, message);
                return Some(StructAccess::Error);
            };
            base = AnalyzedStructExpr::Field {
                base: Box::new(base),
                field: field.name,
            };
            struct_name = child;
            index += 1;
        }
        Some(StructAccess::Error)
    }

    #[allow(clippy::too_many_lines)]
    fn analyze_struct_literal(
        &mut self,
        expression: &IntExpr,
        expected: Option<&CheckedType>,
    ) -> Option<(AnalyzedStructExpr, CheckedType)> {
        let IntExpr::StructLiteral {
            path,
            type_args,
            fields,
            span,
        } = expression
        else {
            return None;
        };
        let base = if path.segments.len() == 1 {
            path.segments[0].text.clone()
        } else {
            let display = display_type_name(&path.joined());
            self.error(
                codes::UNKNOWN_NAME,
                "name",
                path.span,
                format!("unknown type `{display}`"),
            );
            return None;
        };
        if !type_args.is_empty() && !self.generic_structs.contains_key(&base) {
            if self.structs.contains_key(&base)
                || self.enums.contains_key(&base)
                || self.generic_enums.contains_key(&base)
            {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    path.span,
                    format!(
                        "type `{}` does not take type arguments",
                        display_type_name(&base)
                    ),
                );
            } else {
                self.error(
                    codes::UNKNOWN_NAME,
                    "name",
                    path.span,
                    format!("unknown type `{}`", display_type_name(&base)),
                );
            }
            return None;
        }
        if let Some(template) = self.generic_structs.get(&base).cloned() {
            if type_args.is_empty()
                && let Some(CheckedType::Struct(expected_name)) = expected
                && let Some((expected_base, _)) = self.struct_instance_info(expected_name)
                && expected_base == base
            {
                let resolved = CheckedType::Struct(expected_name.clone());
                return self.analyze_struct_fields(&base, fields, *span, resolved, None);
            }
            let explicit_args = if type_args.is_empty() {
                None
            } else {
                let mut args = Vec::with_capacity(type_args.len());
                for argument in type_args {
                    args.push(self.resolve_type_ref(argument)?);
                }
                Some(args)
            };
            let mut bindings = BTreeMap::new();
            if let Some(args) = &explicit_args {
                if args.len() != template.params.len() {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        path.span,
                        format!(
                            "generic type `{}` expects {} type argument(s), found {}",
                            display_type_name(&base),
                            template.params.len(),
                            args.len()
                        ),
                    );
                    return None;
                }
                for (param, arg) in template.params.iter().zip(args) {
                    bindings.insert(param.clone(), arg.clone());
                }
            } else {
                let mut inits: BTreeMap<String, &StructFieldInit> = BTreeMap::new();
                for init in fields {
                    if inits.contains_key(&init.name.text) {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            init.name.span,
                            format!("duplicate initializer for field `{}`", init.name.text),
                        );
                        return None;
                    }
                    inits.insert(init.name.text.clone(), init);
                }
                let mut analyzed_actuals: Vec<(String, AnalyzedValueExpr, CheckedType)> =
                    Vec::new();
                for (field_name, ty_ref) in &template.fields {
                    let Some(init) = inits.get(field_name) else {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            *span,
                            format!(
                                "struct literal for `{}` is missing field `{field_name}`",
                                display_type_name(&base)
                            ),
                        );
                        return None;
                    };
                    let expected_field = if self.type_ref_resolvable(ty_ref, &bindings) {
                        self.resolve_type_ref_with(ty_ref, &bindings)
                    } else {
                        None
                    };
                    let (value, actual) = self
                        .analyze_value_expr_with_expected(&init.value, expected_field.as_ref())?;
                    if !self.unify_type_pattern(ty_ref, &actual, &template.params, &mut bindings) {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            init.value.span(),
                            format!(
                                "field `{field_name}` of struct `{}` expects `{}`, found `{}`",
                                display_type_name(&base),
                                type_ref_name(ty_ref),
                                actual.display()
                            ),
                        );
                        return None;
                    }
                    analyzed_actuals.push((field_name.clone(), value, actual));
                }
                let mut args = Vec::with_capacity(template.params.len());
                for param in &template.params {
                    let Some(bound) = bindings.get(param) else {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            path.span,
                            format!(
                                "cannot infer type parameter `{param}` for `{}`; add explicit type arguments",
                                display_type_name(&base)
                            ),
                        );
                        return None;
                    };
                    args.push(bound.clone());
                }
                let key = self.instantiate_struct(&base, &args, path.span)?;
                let resolved = CheckedType::Struct(key.clone());
                let info = self.structs.get(&key).cloned()?;
                let mut analyzed_fields = Vec::new();
                for field in &info.fields {
                    let (_, value, actual) = analyzed_actuals
                        .iter()
                        .find(|(name, _, _)| *name == field.name)?;
                    if *actual != field.ty {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            path.span,
                            format!(
                                "field `{}` of struct `{}` expects `{}`, found `{}`",
                                field.name,
                                resolved.display(),
                                field.ty.display(),
                                actual.display()
                            ),
                        );
                        return None;
                    }
                    analyzed_fields.push(AnalyzedStructField {
                        name: field.name.clone(),
                        value: value.clone(),
                    });
                }
                return Some((
                    AnalyzedStructExpr::Construct {
                        ty: key,
                        fields: analyzed_fields,
                    },
                    resolved,
                ));
            }
            let mut args = Vec::with_capacity(template.params.len());
            for param in &template.params {
                let Some(bound) = bindings.get(param) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        path.span,
                        format!(
                            "cannot infer type parameter `{param}` for `{}`; add explicit type arguments",
                            display_type_name(&base)
                        ),
                    );
                    return None;
                };
                args.push(bound.clone());
            }
            let key = self.instantiate_struct(&base, &args, path.span)?;
            let resolved = CheckedType::Struct(key);
            return self.analyze_struct_fields(&base, fields, *span, resolved, None);
        }
        let resolved = self.resolve_type_path(path)?;
        if !matches!(resolved, CheckedType::Struct(_)) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                path.span,
                format!("`{}` is not a struct type", path.joined()),
            );
            return None;
        }
        self.analyze_struct_fields(&base, fields, *span, resolved, None)
    }

    fn analyze_struct_fields(
        &mut self,
        base: &str,
        fields: &[StructFieldInit],
        span: Span,
        resolved: CheckedType,
        _expected: Option<&CheckedType>,
    ) -> Option<(AnalyzedStructExpr, CheckedType)> {
        let CheckedType::Struct(struct_name) = resolved.clone() else {
            return None;
        };
        let info = self.structs.get(&struct_name).cloned()?;
        let mut inits: BTreeMap<String, &StructFieldInit> = BTreeMap::new();
        let mut failed = false;
        for init in fields {
            if !info.fields.iter().any(|field| field.name == init.name.text) {
                self.error(
                    codes::UNKNOWN_NAME,
                    "name",
                    init.name.span,
                    format!(
                        "struct `{}` has no field `{}`",
                        resolved.display(),
                        init.name.text
                    ),
                );
                failed = true;
                continue;
            }
            if inits.contains_key(&init.name.text) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    init.name.span,
                    format!("duplicate initializer for field `{}`", init.name.text),
                );
                failed = true;
                continue;
            }
            inits.insert(init.name.text.clone(), init);
        }
        let mut analyzed_fields = Vec::new();
        for field in &info.fields {
            let Some(init) = inits.get(&field.name) else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    span,
                    format!(
                        "struct literal for `{}` is missing field `{}`",
                        resolved.display(),
                        field.name
                    ),
                );
                failed = true;
                continue;
            };
            let Some((value, actual)) =
                self.analyze_value_expr_with_expected(&init.value, Some(&field.ty))
            else {
                failed = true;
                continue;
            };
            if actual != field.ty {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    init.value.span(),
                    format!(
                        "field `{}` of struct `{}` expects `{}`, found `{}`",
                        field.name,
                        resolved.display(),
                        field.ty.display(),
                        actual.display()
                    ),
                );
                failed = true;
                continue;
            }
            analyzed_fields.push(AnalyzedStructField {
                name: field.name.clone(),
                value,
            });
        }
        if failed {
            return None;
        }
        let _ = base;
        Some((
            AnalyzedStructExpr::Construct {
                ty: struct_name,
                fields: analyzed_fields,
            },
            resolved,
        ))
    }

    fn struct_instance_info(&self, name: &str) -> Option<(String, Vec<CheckedType>)> {
        if let Some(info) = self.struct_instances.get(name) {
            return Some(info.clone());
        }
        self.structs
            .contains_key(name)
            .then(|| (name.to_owned(), Vec::new()))
    }

    fn enum_instance_info(&self, name: &str) -> Option<(String, Vec<CheckedType>)> {
        if let Some(info) = self.enum_instances.get(name) {
            return Some(info.clone());
        }
        self.enums
            .contains_key(name)
            .then(|| (name.to_owned(), Vec::new()))
    }

    fn type_ref_resolvable(&self, ty: &TypeRef, bindings: &BTreeMap<String, CheckedType>) -> bool {
        match ty {
            TypeRef::Int | TypeRef::Bool => true,
            TypeRef::Array(inner) => self.type_ref_resolvable(inner, bindings),
            TypeRef::Associated { base, .. } => match base.as_ref() {
                TypeRef::Named(path)
                    if path.segments.len() == 1 && path.segments[0].text == "Self" =>
                {
                    self.self_type_binding.is_some() && !self.associated_types.is_empty()
                }
                _ => self.type_ref_resolvable(base, bindings),
            },
            TypeRef::Named(path) => {
                let name = path.joined();
                bindings.contains_key(&name)
                    || self.enums.contains_key(&name)
                    || self.structs.contains_key(&name)
                    || matches!(name.as_str(), "Int" | "Bool")
            }
            TypeRef::Generic { path, args } => {
                let name = path.joined();
                if name == "Task" {
                    return args.len() == 1
                        && (matches!(
                            &args[0],
                            TypeRef::Named(void)
                                if void.segments.len() == 1 && void.segments[0].text == "Void"
                        ) || self.type_ref_resolvable(&args[0], bindings));
                }
                (self.generic_structs.contains_key(&name) || self.generic_enums.contains_key(&name))
                    && args
                        .iter()
                        .all(|argument| self.type_ref_resolvable(argument, bindings))
            }
        }
    }

    fn unify_type_pattern(
        &mut self,
        pattern: &TypeRef,
        actual: &CheckedType,
        params: &[String],
        bindings: &mut BTreeMap<String, CheckedType>,
    ) -> bool {
        match pattern {
            TypeRef::Named(path) if path.segments.len() == 1 => {
                let name = &path.segments[0].text;
                if params.contains(name) {
                    if let Some(bound) = bindings.get(name) {
                        return bound == actual;
                    }
                    bindings.insert(name.clone(), actual.clone());
                    return true;
                }
                self.resolve_type_ref_with(pattern, bindings)
                    .is_some_and(|resolved| resolved == *actual)
            }
            TypeRef::Generic { path, args } => {
                let base = path.joined();
                if base == "Task" {
                    let CheckedType::Task(actual_inner) = actual else {
                        return false;
                    };
                    if args.len() != 1 {
                        return false;
                    }
                    if matches!(
                        &args[0],
                        TypeRef::Named(void)
                            if void.segments.len() == 1 && void.segments[0].text == "Void"
                    ) {
                        return actual_inner.is_none();
                    }
                    let Some(actual_inner) = actual_inner else {
                        return false;
                    };
                    return self.unify_type_pattern(&args[0], actual_inner, params, bindings);
                }
                let actual_args = match actual {
                    CheckedType::Struct(name) => self.struct_instance_info(name),
                    CheckedType::Enum(name) => self.enum_instance_info(name),
                    _ => None,
                };
                let Some((actual_base, actual_args)) = actual_args else {
                    return false;
                };
                if actual_base != base || actual_args.len() != args.len() {
                    return false;
                }
                args.iter()
                    .zip(actual_args.iter())
                    .all(|(pattern, actual)| {
                        self.unify_type_pattern(pattern, actual, params, bindings)
                    })
            }
            TypeRef::Array(inner) => match actual {
                CheckedType::Array(actual_inner) => {
                    self.unify_type_pattern(inner, actual_inner, params, bindings)
                }
                _ => false,
            },
            _ => self
                .resolve_type_ref_with(pattern, bindings)
                .is_some_and(|resolved| resolved == *actual),
        }
    }

    fn expect_scalar_value(
        &mut self,
        value: AnalyzedValueExpr,
        ty: CheckedType,
        span: Span,
    ) -> Option<(AnalyzedIntExpr, CheckedType)> {
        match value {
            AnalyzedValueExpr::Scalar(expression) => Some((expression, ty)),
            AnalyzedValueExpr::Struct(_) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    span,
                    format!(
                        "expected a scalar expression, found struct `{}`",
                        ty.display()
                    ),
                );
                None
            }
            AnalyzedValueExpr::Array(_) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    span,
                    format!(
                        "expected a scalar expression, found array `{}`",
                        ty.display()
                    ),
                );
                None
            }
        }
    }

    fn analyze_array_literal_expr(
        &mut self,
        elements: &[ValueExpr],
        span: Span,
        expected: Option<&CheckedType>,
    ) -> Option<(AnalyzedArrayExpr, CheckedType)> {
        let expected_element = match expected {
            Some(CheckedType::Array(inner)) => Some(inner.as_ref()),
            _ => None,
        };
        if elements.is_empty() {
            let Some(inner) = expected_element else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    span,
                    "cannot infer the element type of an empty array literal; add an `Array<T>` type annotation",
                );
                return None;
            };
            return Some((
                AnalyzedArrayExpr::Literal(Vec::new()),
                CheckedType::Array(Box::new(inner.clone())),
            ));
        }
        let mut element_ty = expected_element.cloned();
        let mut analyzed = Vec::with_capacity(elements.len());
        for element in elements {
            let (value, actual) = match &element_ty {
                Some(expected) => self.analyze_value_expr_with_expected(element, Some(expected))?,
                None => self.analyze_value_expr(element)?,
            };
            if let Some(expected) = &element_ty {
                if actual != *expected {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        element.span(),
                        format!(
                            "array literal expects `{}` elements, found `{}`",
                            expected.display(),
                            actual.display()
                        ),
                    );
                    return None;
                }
            } else {
                element_ty = Some(actual);
            }
            analyzed.push(value);
        }
        let element_ty = element_ty?;
        Some((
            AnalyzedArrayExpr::Literal(analyzed),
            CheckedType::Array(Box::new(element_ty)),
        ))
    }

    fn analyze_index_value(
        &mut self,
        base: &IntExpr,
        index: &IntExpr,
        span: Span,
    ) -> Option<(AnalyzedValueExpr, CheckedType)> {
        let (base_value, base_ty) = self.analyze_value_int_expr(base, None)?;
        let CheckedType::Array(element) = base_ty else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                format!(
                    "cannot index a value of type `{}`; only `Array<T>` values support indexing",
                    base_ty.display()
                ),
            );
            return None;
        };
        let element = (*element).clone();
        let index_value = self.analyze_int_runtime_expr(index)?;
        let AnalyzedValueExpr::Array(array) = base_value else {
            return None;
        };
        match element {
            ty @ (CheckedType::Int
            | CheckedType::Bool
            | CheckedType::Enum(_)
            | CheckedType::Task(_)) => Some((
                AnalyzedValueExpr::Scalar(AnalyzedIntExpr::ArrayIndex {
                    base: Box::new(array),
                    index: Box::new(index_value),
                }),
                ty,
            )),
            ty @ CheckedType::Struct(_) => Some((
                AnalyzedValueExpr::Struct(AnalyzedStructExpr::ArrayElement {
                    base: Box::new(array),
                    index: Box::new(index_value),
                }),
                ty,
            )),
            ty @ CheckedType::Array(_) => Some((
                AnalyzedValueExpr::Array(AnalyzedArrayExpr::Index {
                    base: Box::new(array),
                    index: Box::new(index_value),
                }),
                ty,
            )),
        }
    }

    fn analyze_field_value(
        &mut self,
        base: &IntExpr,
        field: &Name,
    ) -> Option<(AnalyzedValueExpr, CheckedType)> {
        let (base_value, base_ty) = self.analyze_value_int_expr(base, None)?;
        let CheckedType::Struct(struct_name) = base_ty else {
            let message = if matches!(base_ty, CheckedType::Array(_)) {
                format!(
                    "field access requires a struct value, found `{}`; index the array with `[...]` first",
                    base_ty.display()
                )
            } else {
                format!(
                    "field access requires a struct value, found `{}`",
                    base_ty.display()
                )
            };
            self.error(codes::INVALID_ARGUMENT, "type", field.span, message);
            return None;
        };
        let info = self.structs.get(&struct_name).cloned()?;
        let Some(field_info) = info
            .fields
            .iter()
            .find(|candidate| candidate.name == field.text)
            .cloned()
        else {
            self.error(
                codes::UNKNOWN_NAME,
                "name",
                field.span,
                format!(
                    "struct `{}` has no field `{}`",
                    struct_name.rsplit('.').next().unwrap_or(&struct_name),
                    field.text
                ),
            );
            return None;
        };
        let AnalyzedValueExpr::Struct(base_struct) = base_value else {
            return None;
        };
        let name = field_info.name.clone();
        let ty = field_info.ty;
        match ty.clone() {
            CheckedType::Int | CheckedType::Bool | CheckedType::Enum(_) | CheckedType::Task(_) => {
                Some((
                    AnalyzedValueExpr::Scalar(AnalyzedIntExpr::StructField {
                        base: Box::new(base_struct),
                        field: name,
                    }),
                    ty,
                ))
            }
            CheckedType::Struct(_) => Some((
                AnalyzedValueExpr::Struct(AnalyzedStructExpr::Field {
                    base: Box::new(base_struct),
                    field: name,
                }),
                ty,
            )),
            CheckedType::Array(_) => Some((
                AnalyzedValueExpr::Array(AnalyzedArrayExpr::Field {
                    base: Box::new(base_struct),
                    field: name,
                }),
                ty,
            )),
        }
    }

    fn analyze_method_value(
        &mut self,
        receiver: &IntExpr,
        method: &Name,
        type_args: &[TypeRef],
        args: &[ValueExpr],
        expected_return: Option<&CheckedType>,
    ) -> Option<(AnalyzedValueExpr, CheckedType)> {
        let (receiver_value, receiver_type) = self.analyze_value_int_expr(receiver, None)?;
        if matches!(receiver_type, CheckedType::Array(_)) {
            if !type_args.is_empty() {
                self.error(
                    codes::INVALID_CALL,
                    "type",
                    method.span,
                    "array methods do not take type arguments",
                );
                return None;
            }
            return self.analyze_array_method_value(receiver_value, receiver_type, method, args);
        }
        if matches!(receiver_type, CheckedType::Task(_)) && method.text == "cancel" {
            self.error(
                codes::INVALID_CALL,
                "type",
                method.span,
                "`cancel()` returns Void and cannot be used as a value",
            );
            return None;
        }
        let call_args = Self::value_args_to_call_args(args);
        let call = self.resolve_user_method_call(
            receiver_value,
            &receiver_type,
            method,
            type_args,
            &call_args,
            method.span,
            expected_return,
        )?;
        if !self.ensure_sync_call(&call.function, method.span) {
            return None;
        }
        let Some(return_type) = call.return_type else {
            self.error(
                codes::INVALID_CALL,
                "type",
                method.span,
                format!(
                    "method `{}::{}` returns Void and cannot be used as a value",
                    receiver_type.display(),
                    method.text
                ),
            );
            return None;
        };
        let value = call_value_expression(
            call.function,
            call.namespace,
            call.public_name,
            call.arguments,
            &return_type,
            method.span,
        );
        Some((value, return_type))
    }

    #[allow(clippy::too_many_lines)]
    fn analyze_array_method_value(
        &mut self,
        receiver_value: AnalyzedValueExpr,
        receiver_ty: CheckedType,
        method: &Name,
        args: &[ValueExpr],
    ) -> Option<(AnalyzedValueExpr, CheckedType)> {
        let name = method.text.as_str();
        if !matches!(name, "len" | "push" | "concat" | "remove") {
            self.error(
                codes::UNKNOWN_CALL,
                "name",
                method.span,
                format!(
                    "unknown method `{name}`; array methods are `len()`, `push(value)`, `concat(other)`, and `remove(index)`"
                ),
            );
            return None;
        }
        let CheckedType::Array(element) = receiver_ty.clone() else {
            return None;
        };
        let AnalyzedValueExpr::Array(array) = receiver_value else {
            return None;
        };
        match name {
            "len" => {
                if !args.is_empty() {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        method.span,
                        format!("`len()` expects no arguments, found {}", args.len()),
                    );
                    return None;
                }
                Some((
                    AnalyzedValueExpr::Scalar(AnalyzedIntExpr::ArrayLen {
                        base: Box::new(array),
                    }),
                    CheckedType::Int,
                ))
            }
            "push" => {
                if args.len() != 1 {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        method.span,
                        format!("`push` expects one value argument, found {}", args.len()),
                    );
                    return None;
                }
                let (value, actual) =
                    self.analyze_value_expr_with_expected(&args[0], Some(&element))?;
                if actual != *element {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        args[0].span(),
                        format!(
                            "`push` expects a value of type `{}`, found `{}`",
                            element.display(),
                            actual.display()
                        ),
                    );
                    return None;
                }
                Some((
                    AnalyzedValueExpr::Array(AnalyzedArrayExpr::Push {
                        base: Box::new(array),
                        value: Box::new(value),
                    }),
                    receiver_ty,
                ))
            }
            "concat" => {
                if args.len() != 1 {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        method.span,
                        format!("`concat` expects one array argument, found {}", args.len()),
                    );
                    return None;
                }
                let (other, actual) =
                    self.analyze_value_expr_with_expected(&args[0], Some(&receiver_ty))?;
                if actual != receiver_ty {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        args[0].span(),
                        format!(
                            "`concat` expects a value of type `{}`, found `{}`",
                            receiver_ty.display(),
                            actual.display()
                        ),
                    );
                    return None;
                }
                let AnalyzedValueExpr::Array(other) = other else {
                    return None;
                };
                Some((
                    AnalyzedValueExpr::Array(AnalyzedArrayExpr::Concat {
                        left: Box::new(array),
                        right: Box::new(other),
                    }),
                    receiver_ty,
                ))
            }
            "remove" => {
                if args.len() != 1 {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        method.span,
                        format!(
                            "`remove` expects one integer index argument, found {}",
                            args.len()
                        ),
                    );
                    return None;
                }
                let (index_value, index_ty) = self.analyze_value_expr(&args[0])?;
                let AnalyzedValueExpr::Scalar(index) = index_value else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        args[0].span(),
                        format!(
                            "`remove` expects an `Int` index, found `{}`",
                            index_ty.display()
                        ),
                    );
                    return None;
                };
                if index_ty != CheckedType::Int {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        args[0].span(),
                        format!(
                            "`remove` expects an `Int` index, found `{}`",
                            index_ty.display()
                        ),
                    );
                    return None;
                }
                Some((
                    AnalyzedValueExpr::Array(AnalyzedArrayExpr::Remove {
                        base: Box::new(array),
                        index: Box::new(index),
                    }),
                    receiver_ty,
                ))
            }
            _ => None,
        }
    }

    #[allow(clippy::too_many_lines)]
    fn analyze_value_int_expr(
        &mut self,
        expression: &IntExpr,
        expected: Option<&CheckedType>,
    ) -> Option<(AnalyzedValueExpr, CheckedType)> {
        match expression {
            IntExpr::Group { inner, .. } => self.analyze_value_int_expr(inner, expected),
            IntExpr::Await { value, span } => {
                let (value, ty) = self.analyze_await_expression(value, *span, true)??;
                Some((value, ty))
            }
            IntExpr::StructLiteral { .. } => {
                let (value, ty) = self.analyze_struct_literal(expression, expected)?;
                Some((AnalyzedValueExpr::Struct(value), ty))
            }
            IntExpr::EnumVariant {
                path,
                type_args,
                variant,
                ..
            } => {
                let (value, ty) =
                    self.resolve_enum_variant_discriminant(path, variant, type_args, expected)?;
                Some((
                    AnalyzedValueExpr::Scalar(AnalyzedIntExpr::Literal(value)),
                    ty,
                ))
            }
            IntExpr::ArrayLiteral { elements, span } => {
                let (value, ty) = self.analyze_array_literal_expr(elements, *span, expected)?;
                Some((AnalyzedValueExpr::Array(value), ty))
            }
            IntExpr::Index { base, index, span } => self.analyze_index_value(base, index, *span),
            IntExpr::Field { base, field, .. } => self.analyze_field_value(base, field),
            IntExpr::MethodCall {
                receiver,
                method,
                type_args,
                args,
                ..
            } => self.analyze_method_value(receiver, method, type_args, args, expected),
            IntExpr::Call {
                callee,
                type_args,
                args,
                span,
            } => self.analyze_call_expression(callee, type_args, args, *span, expected),
            IntExpr::AssociatedCall {
                type_path,
                type_args,
                method_type_args,
                name,
                args,
                span,
            } => self.analyze_associated_call_expression(
                type_path,
                name,
                type_args,
                method_type_args,
                args,
                *span,
                expected,
            ),
            IntExpr::Constant(path) if path.segments.len() >= 2 => {
                if let Some(access) = self.resolve_struct_field_path(path) {
                    return match access {
                        StructAccess::Scalar { value, ty } => {
                            Some((AnalyzedValueExpr::Scalar(value), ty))
                        }
                        StructAccess::Struct { value, ty } => {
                            Some((AnalyzedValueExpr::Struct(value), ty))
                        }
                        StructAccess::Array { value, ty } => {
                            Some((AnalyzedValueExpr::Array(value), ty))
                        }
                        StructAccess::Error => None,
                    };
                }
                let (value, ty) = self.analyze_scalar_expr(expression)?;
                Some((AnalyzedValueExpr::Scalar(value), ty))
            }
            IntExpr::Constant(path) if path.segments.len() == 1 => {
                if let Some(local) = self.variables.get(&path.segments[0].text).cloned() {
                    match local.ty {
                        CheckedType::Struct(_) => {
                            return Some((
                                AnalyzedValueExpr::Struct(AnalyzedStructExpr::Local(local.slot)),
                                local.ty,
                            ));
                        }
                        CheckedType::Array(_) => {
                            return Some((
                                AnalyzedValueExpr::Array(AnalyzedArrayExpr::Local(local.slot)),
                                local.ty,
                            ));
                        }
                        _ => {}
                    }
                }
                let (value, ty) = self.analyze_scalar_expr(expression)?;
                Some((AnalyzedValueExpr::Scalar(value), ty))
            }
            _ => {
                let (value, ty) = self.analyze_scalar_expr(expression)?;
                Some((AnalyzedValueExpr::Scalar(value), ty))
            }
        }
    }

    fn analyze_value_expr(
        &mut self,
        expression: &ValueExpr,
    ) -> Option<(AnalyzedValueExpr, CheckedType)> {
        self.analyze_value_expr_with_expected(expression, None)
    }

    fn analyze_value_expr_with_expected(
        &mut self,
        expression: &ValueExpr,
        expected: Option<&CheckedType>,
    ) -> Option<(AnalyzedValueExpr, CheckedType)> {
        match expression {
            ValueExpr::Int(expression) => self.analyze_value_int_expr(expression, expected),
            ValueExpr::Bool(condition) => self
                .analyze_bool_value(condition)
                .map(|value| (AnalyzedValueExpr::Scalar(value), CheckedType::Bool)),
        }
    }

    fn validate_variable_name(&mut self, name: &Name) -> bool {
        let text = &name.text;
        let mut characters = text.chars();
        let valid_start = characters
            .next()
            .is_some_and(|character| character.is_ascii_alphabetic() || character == '_');
        let valid_rest = characters.all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        });
        let reserved =
            matches!(text.as_str(), "std" | "minecraft" | "bs") || text.starts_with("__bs");
        if valid_start && valid_rest && !reserved {
            return true;
        }
        let message = if reserved {
            format!("variable name `{text}` is reserved")
        } else {
            format!("invalid variable name `{text}`")
        };
        self.error(codes::INVALID_VARIABLE_NAME, "name", name.span, message);
        false
    }

    fn check_let(
        &mut self,
        statement: &LetStmt,
        functions: &BTreeMap<String, bool>,
    ) -> Option<AnalyzedStmt> {
        let name = statement.name.text.as_str();
        if !self.validate_variable_name(&statement.name) {
            return None;
        }
        if self.variables.contains_key(name)
            || self.anchors.contains_key(name)
            || self.local_constants.contains_key(name)
            || self.local_texts.contains_key(name)
            || self.local_selectors.contains_key(name)
            || self.local_nbt.contains_key(name)
            || self.top_constants.contains_key(name)
            || self.top_texts.contains_key(name)
            || self.top_selectors.contains_key(name)
            || self.top_nbt.contains_key(name)
            || functions.contains_key(name)
        {
            self.error(
                codes::DUPLICATE_VARIABLE,
                "name",
                statement.name.span,
                format!("variable `{name}` conflicts with an existing declaration"),
            );
            return None;
        }
        if let ValueExpr::Int(IntExpr::Call { callee, args, .. }) = &statement.value
            && matches!(self.anchor_builtin(callee), Some(AnchorBuiltin::Spawn))
        {
            return self.check_anchor_spawn(statement, args);
        }
        let expected_annotation = match &statement.ty {
            Some(ty) => Some(self.resolve_type_ref(ty)?),
            None => None,
        };
        let (value, actual) =
            self.analyze_value_expr_with_expected(&statement.value, expected_annotation.as_ref())?;
        let expected = expected_annotation.unwrap_or_else(|| actual.clone());
        if expected != actual {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                statement.span,
                format!(
                    "variable `{name}` expects `{}`, found `{}`",
                    expected.display(),
                    actual.display()
                ),
            );
            return None;
        }
        let slot = self.next_local;
        self.next_local += 1;
        self.local_types.insert(slot, expected.clone());
        self.variables
            .insert(name.to_owned(), LocalVariable { slot, ty: expected });
        Some(match value {
            AnalyzedValueExpr::Scalar(value) => AnalyzedStmt::Let {
                slot,
                value,
                span: statement.span,
            },
            value @ (AnalyzedValueExpr::Struct(_) | AnalyzedValueExpr::Array(_)) => {
                AnalyzedStmt::LetValue {
                    slot,
                    value,
                    span: statement.span,
                }
            }
        })
    }

    fn evaluate_text_expr(&mut self, expression: &TextExpr) -> Option<String> {
        match expression {
            TextExpr::Literal { value, .. } => Some(value.clone()),
            TextExpr::Concat { left, right, .. } => {
                let left = self.evaluate_text_expr(left)?;
                let right = self.evaluate_text_expr(right)?;
                Some(format!("{left}{right}"))
            }
            TextExpr::Interpolate { value, span } => {
                if let IntExpr::Constant(path) = value.as_ref()
                    && path.segments.len() == 1
                {
                    let name = path.segments[0].text.as_str();
                    if let Some(text) = self.local_texts.get(name) {
                        return Some(text.clone());
                    }
                    if self.top_texts.contains_key(name) {
                        return self.resolve_top_text(name, *span);
                    }
                    if let Some(value) = self.local_nbt.get(name) {
                        return Some(value.to_snbt());
                    }
                    if self.top_nbt.contains_key(name) {
                        let value = self.resolve_top_nbt(name, *span)?;
                        return Some(value.to_snbt());
                    }
                    if self.variables.contains_key(name) || self.anchors.contains_key(name) {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            *span,
                            format!(
                                "string concatenation requires compile-time values; runtime local `{name}` cannot be converted to text because Minecraft data packs have no mutable string variables"
                            ),
                        );
                        return None;
                    }
                }
                self.evaluate(value).map(|number| number.to_string())
            }
            TextExpr::EntityNbtText { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    *span,
                    "`entity_nbt_text(...)` is a runtime entity query and cannot be used in compile-time text expressions",
                );
                None
            }
        }
    }

    fn check_let_text(
        &mut self,
        statement: &LetTextStmt,
        functions: &BTreeMap<String, bool>,
    ) -> Option<()> {
        let name = statement.name.text.as_str();
        if !self.validate_variable_name(&statement.name) {
            return None;
        }
        if self.variables.contains_key(name)
            || self.anchors.contains_key(name)
            || self.local_constants.contains_key(name)
            || self.local_texts.contains_key(name)
            || self.local_selectors.contains_key(name)
            || self.local_nbt.contains_key(name)
            || self.top_constants.contains_key(name)
            || self.top_texts.contains_key(name)
            || self.top_selectors.contains_key(name)
            || self.top_nbt.contains_key(name)
            || functions.contains_key(name)
        {
            self.error(
                codes::DUPLICATE_VARIABLE,
                "name",
                statement.name.span,
                format!("variable `{name}` conflicts with an existing declaration"),
            );
            return None;
        }
        let value = self.evaluate_text_expr(&statement.value)?;
        self.local_texts.insert(name.to_owned(), value);
        Some(())
    }

    fn check_anchor_spawn(
        &mut self,
        statement: &LetStmt,
        args: &[CallArg],
    ) -> Option<AnalyzedStmt> {
        if args.len() != 3 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`anchor.spawn` expects three compile-time integer coordinates",
            );
            return None;
        }
        let mut coordinates = Vec::with_capacity(3);
        for argument in args {
            let CallArgValue::Int(expression) = &argument.value else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    "`anchor.spawn` coordinates must be compile-time integer expressions",
                );
                return None;
            };
            coordinates.push(self.evaluate(expression)?);
        }
        let x = coordinates[0];
        let y = coordinates[1];
        let z = coordinates[2];
        let slot = self.next_anchor;
        self.next_anchor += 1;
        self.anchors.insert(statement.name.text.clone(), slot);
        Some(AnalyzedStmt::AnchorSpawn {
            slot,
            position: [x, y, z],
            span: statement.span,
        })
    }

    fn anchor_builtin(&self, path: &Path) -> Option<AnchorBuiltin> {
        if !self.allow_builtin_std {
            return None;
        }
        let segments: Vec<&str> = path
            .segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect();
        match segments.as_slice() {
            ["std", "anchor", "spawn"] => Some(AnchorBuiltin::Spawn),
            ["std", "anchor", "destroy"] => Some(AnchorBuiltin::Destroy),
            ["anchor", "spawn"] if self.imports.contains("std.anchor") => {
                Some(AnchorBuiltin::Spawn)
            }
            ["anchor", "destroy"] if self.imports.contains("std.anchor") => {
                Some(AnchorBuiltin::Destroy)
            }
            _ => None,
        }
    }

    #[allow(clippy::too_many_lines)]
    fn check_assign(&mut self, statement: &AssignStmt) -> Option<AnalyzedStmt> {
        if self.local_texts.contains_key(&statement.name.text)
            || self.top_texts.contains_key(&statement.name.text)
        {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                statement.name.span,
                format!(
                    "compile-time text `{}` cannot be assigned at runtime; Minecraft data packs have no mutable string variables",
                    statement.name.text
                ),
            );
            return None;
        }
        let Some(local) = self.variables.get(&statement.name.text).cloned() else {
            self.error(
                codes::UNKNOWN_VARIABLE,
                "name",
                statement.name.span,
                format!("unknown runtime local `{}`", statement.name.text),
            );
            return None;
        };
        let target_type = if statement.fields.is_empty() {
            local.ty.clone()
        } else {
            let CheckedType::Struct(mut struct_name) = local.ty.clone() else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    statement.fields[0].span,
                    format!(
                        "cannot assign a field of `{}` because it has type `{}`",
                        statement.name.text,
                        local.ty.display()
                    ),
                );
                return None;
            };
            for (index, segment) in statement.fields.iter().enumerate() {
                let Some(info) = self.structs.get(&struct_name).cloned() else {
                    self.error(
                        codes::UNKNOWN_NAME,
                        "type",
                        segment.span,
                        format!("unknown struct type `{struct_name}`"),
                    );
                    return None;
                };
                let Some(field) = info
                    .fields
                    .iter()
                    .find(|field| field.name == segment.text)
                    .cloned()
                else {
                    self.error(
                        codes::UNKNOWN_NAME,
                        "name",
                        segment.span,
                        format!(
                            "struct `{}` has no field `{}`",
                            struct_name.rsplit('.').next().unwrap_or(&struct_name),
                            segment.text
                        ),
                    );
                    return None;
                };
                let is_last = index + 1 == statement.fields.len();
                if is_last {
                    break;
                }
                let CheckedType::Struct(child) = field.ty else {
                    let message = if matches!(field.ty, CheckedType::Array(_)) {
                        format!(
                            "field `{}` has array type `{}` and cannot be accessed with `.`; index it with `[...]` first",
                            field.name,
                            field.ty.display()
                        )
                    } else {
                        format!(
                            "field `{}` has scalar type `{}` and cannot be indexed further",
                            field.name,
                            field.ty.display()
                        )
                    };
                    self.error(codes::INVALID_ARGUMENT, "type", segment.span, message);
                    return None;
                };
                struct_name = child;
            }
            let info = self.structs.get(&struct_name).cloned()?;
            let last = statement.fields.last()?;
            let field = info.fields.iter().find(|field| field.name == last.text)?;
            field.ty.clone()
        };
        if let Some(index_expr) = &statement.index {
            let CheckedType::Array(element) = target_type.clone() else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    index_expr.span(),
                    format!(
                        "cannot assign an indexed element of type `{}`; indexing requires `Array<T>`",
                        target_type.display()
                    ),
                );
                return None;
            };
            let index = self.analyze_int_runtime_expr(index_expr)?;
            let (value, actual) =
                self.analyze_value_expr_with_expected(&statement.value, Some(&element))?;
            if actual != *element {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    statement.span,
                    format!(
                        "assignment expects `{}`, found `{}`",
                        element.display(),
                        actual.display()
                    ),
                );
                return None;
            }
            return Some(AnalyzedStmt::SetIndex {
                slot: local.slot,
                fields: statement
                    .fields
                    .iter()
                    .map(|segment| segment.text.clone())
                    .collect(),
                index,
                value,
                span: statement.span,
            });
        }
        let (value, actual) =
            self.analyze_value_expr_with_expected(&statement.value, Some(&target_type))?;
        if target_type != actual {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                statement.span,
                format!(
                    "assignment expects `{}`, found `{}`",
                    target_type.display(),
                    actual.display()
                ),
            );
            return None;
        }
        if statement.fields.is_empty() {
            return Some(match value {
                AnalyzedValueExpr::Scalar(value) => AnalyzedStmt::Assign {
                    slot: local.slot,
                    value,
                    span: statement.span,
                },
                value @ (AnalyzedValueExpr::Struct(_) | AnalyzedValueExpr::Array(_)) => {
                    AnalyzedStmt::AssignValue {
                        slot: local.slot,
                        value,
                        span: statement.span,
                    }
                }
            });
        }
        Some(AnalyzedStmt::SetField {
            slot: local.slot,
            fields: statement
                .fields
                .iter()
                .map(|segment| segment.text.clone())
                .collect(),
            value,
            span: statement.span,
        })
    }

    fn analyze_int_runtime_expr(&mut self, expression: &IntExpr) -> Option<AnalyzedIntExpr> {
        let (value, ty) = self.analyze_scalar_expr(expression)?;
        if ty != CheckedType::Int {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                expression.span(),
                format!("expected an `Int` expression, found `{}`", ty.display()),
            );
            return None;
        }
        Some(value)
    }

    fn value_args_to_call_args(args: &[ValueExpr]) -> Vec<CallArg> {
        args.iter()
            .map(|argument| CallArg {
                value: match argument {
                    ValueExpr::Int(expression) => CallArgValue::Int(expression.clone()),
                    ValueExpr::Bool(condition) => CallArgValue::Bool(condition.clone()),
                },
                span: argument.span(),
            })
            .collect()
    }

    fn analyze_call_parameters(
        &mut self,
        label: &str,
        parameters: &[SignatureParameter],
        args: &[CallArg],
        span: Span,
    ) -> Option<Vec<AnalyzedValueExpr>> {
        if args.len() != parameters.len() {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "{label} expects {} argument(s), found {}",
                    parameters.len(),
                    args.len()
                ),
            );
            return None;
        }
        let mut arguments = Vec::with_capacity(args.len());
        for (index, (argument, parameter)) in args.iter().zip(parameters).enumerate() {
            let SignatureParameter::Runtime(expected) = parameter else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    format!(
                        "{label} parameter {} is compile-time and requires a template call",
                        index + 1
                    ),
                );
                return None;
            };
            arguments.push(self.analyze_call_argument(argument, expected, label, index)?);
        }
        Some(arguments)
    }

    fn report_missing_method(&mut self, receiver_type: &CheckedType, method: &Name) {
        if matches!(receiver_type, CheckedType::Array(_))
            && matches!(method.text.as_str(), "len" | "push" | "concat" | "remove")
        {
            self.error(
                codes::INVALID_CALL,
                "type",
                method.span,
                format!(
                    "array method `{}` returns a new value and must be used in an expression",
                    method.text
                ),
            );
        } else if matches!(receiver_type, CheckedType::Array(_)) {
            self.error(
                codes::UNKNOWN_CALL,
                "name",
                method.span,
                format!(
                    "unknown method `{}` on `{}`; array methods are `len()`, `push(value)`, `concat(other)`, and `remove(index)`",
                    method.text,
                    receiver_type.display()
                ),
            );
        } else if matches!(receiver_type, CheckedType::Struct(_) | CheckedType::Enum(_)) {
            self.error(
                codes::UNKNOWN_CALL,
                "name",
                method.span,
                format!(
                    "type `{}` has no method `{}`",
                    receiver_type.display(),
                    method.text
                ),
            );
        } else {
            self.error(
                codes::UNKNOWN_CALL,
                "name",
                method.span,
                format!(
                    "method `{}` is not available on `{}`; only struct and enum types have inherent methods",
                    method.text,
                    receiver_type.display()
                ),
            );
        }
    }

    fn report_method_is_associated(&mut self, receiver_type: &CheckedType, method: &Name) {
        self.error(
            codes::INVALID_CALL,
            "type",
            method.span,
            format!(
                "`{}` is an associated function of `{}`; call it as `{}::{}()`",
                method.text,
                receiver_type.display(),
                receiver_type.display(),
                method.text
            ),
        );
    }

    fn report_missing_associated(&mut self, receiver_type: &CheckedType, name: &Name) {
        let type_name = match receiver_type {
            CheckedType::Struct(name) | CheckedType::Enum(name) => Some(name.as_str()),
            _ => None,
        };
        if matches!(receiver_type, CheckedType::Enum(_))
            && type_name
                .and_then(|type_name| self.enums.get(type_name))
                .is_some_and(|info| info.variants.contains_key(&name.text))
        {
            self.error(
                codes::INVALID_CALL,
                "type",
                name.span,
                "enum variants are unit values and cannot be called",
            );
        } else {
            self.error(
                codes::UNKNOWN_CALL,
                "name",
                name.span,
                format!(
                    "type `{}` has no associated function `{}`",
                    receiver_type.display(),
                    name.text
                ),
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn concrete_method_call(
        &mut self,
        receiver_value: AnalyzedValueExpr,
        receiver_type: &CheckedType,
        method: &Name,
        type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        function: String,
        signature: FunctionSignature,
    ) -> Option<ResolvedCall> {
        if !type_args.is_empty() {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "method `{}::{}` does not take type arguments",
                    receiver_type.display(),
                    method.text
                ),
            );
            return None;
        }
        let label = format!("method `{}::{}`", receiver_type.display(), method.text);
        let parameters = signature.parameter_types.get(1..).unwrap_or_default();
        let arguments = self.analyze_call_parameters(&label, parameters, args, span)?;
        let mut combined = Vec::with_capacity(arguments.len() + 1);
        combined.push(receiver_value);
        combined.extend(arguments);
        Some(ResolvedCall {
            function,
            namespace: signature.namespace,
            public_name: signature.public_name,
            arguments: combined,
            return_type: signature.return_type,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn concrete_associated_call(
        &mut self,
        receiver_type: &CheckedType,
        name: &Name,
        method_type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        function: String,
        signature: FunctionSignature,
    ) -> Option<ResolvedCall> {
        if !method_type_args.is_empty() {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "associated function `{}::{}` does not take type arguments",
                    receiver_type.display(),
                    name.text
                ),
            );
            return None;
        }
        let label = format!(
            "associated function `{}::{}`",
            receiver_type.display(),
            name.text
        );
        let arguments =
            self.analyze_call_parameters(&label, &signature.parameter_types, args, span)?;
        Some(ResolvedCall {
            function,
            namespace: signature.namespace,
            public_name: signature.public_name,
            arguments,
            return_type: signature.return_type,
        })
    }

    fn bind_explicit_type_arguments(
        &mut self,
        type_params: &[String],
        explicit: &[TypeRef],
        bindings: &mut BTreeMap<String, CheckedType>,
        label: &str,
        span: Span,
    ) -> Option<()> {
        if explicit.is_empty() {
            return Some(());
        }
        if explicit.len() != type_params.len() {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "{label} expects {} type argument(s), found {}",
                    type_params.len(),
                    explicit.len()
                ),
            );
            return None;
        }
        for (parameter, argument) in type_params.iter().zip(explicit) {
            let resolved = self.resolve_type_ref(argument)?;
            if let Some(existing) = bindings.get(parameter)
                && *existing != resolved
            {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    span,
                    format!("conflicting type argument for `{parameter}`"),
                );
                return None;
            }
            bindings.insert(parameter.clone(), resolved);
        }
        Some(())
    }

    fn deduce_generic_method_self_type(
        &mut self,
        template: &GenericMethodTemplate,
        bindings: &BTreeMap<String, CheckedType>,
        span: Span,
    ) -> Option<CheckedType> {
        if let Some(ty) = &template.self_type {
            return Some(ty.clone());
        }
        let mut args = Vec::with_capacity(template.target_args.len());
        for ty in &template.target_args {
            args.push(self.resolve_type_ref_with(ty, bindings)?);
        }
        if template.base_type == "Array" {
            let [inner] = args.as_slice() else {
                return None;
            };
            return Some(CheckedType::Array(Box::new(inner.clone())));
        }
        if self.generic_structs.contains_key(&template.base_type) {
            let key = self.instantiate_struct(&template.base_type, &args, span)?;
            Some(CheckedType::Struct(key))
        } else if self.generic_enums.contains_key(&template.base_type) {
            let key = self.instantiate_enum(&template.base_type, args, span)?;
            Some(CheckedType::Enum(key))
        } else {
            None
        }
    }

    #[allow(clippy::too_many_lines)]
    fn specialize_generic_method(
        &mut self,
        template: &GenericMethodTemplate,
        bindings: &BTreeMap<String, CheckedType>,
        self_type: &CheckedType,
        span: Span,
    ) -> Option<(String, FunctionSignature)> {
        let origin = Self::generic_method_origin(template);
        let method_params: Vec<String> = template
            .method
            .type_params
            .iter()
            .map(|parameter| parameter.name.text.clone())
            .collect();
        let mut method_type_args = Vec::with_capacity(method_params.len());
        for parameter in &method_params {
            let Some(bound) = bindings.get(parameter) else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    span,
                    format!(
                        "cannot infer type parameter `{parameter}` for method `{}`; add explicit type arguments",
                        template.method.name.text
                    ),
                );
                return None;
            };
            method_type_args.push(bound.clone());
        }
        let cache_key = (
            origin.clone(),
            format!(
                "{}|{}",
                type_identity_key(self_type),
                type_args_cache_key(&method_type_args)
            ),
        );
        if let Some(existing) = self.generic_specializations.get(&cache_key).cloned() {
            return Some(existing);
        }
        if self.generic_analysis_stack.contains(&origin) {
            self.error(
                codes::RECURSION,
                "type",
                span,
                "recursive generic specialization requires fixed type arguments",
            );
            return None;
        }
        if !self.check_type_param_bounds(&template.impl_type_params, bindings, span) {
            return None;
        }
        if !self.check_type_param_bounds(&template.method.type_params, bindings, span) {
            return None;
        }
        let mut all_bindings = bindings.clone();
        if !template.trait_type_params.is_empty() {
            let mut trait_bindings = BTreeMap::new();
            for (parameter, argument) in template.trait_type_params.iter().zip(&template.trait_args)
            {
                let resolved = self.resolve_type_ref_with(argument, bindings)?;
                trait_bindings.insert(parameter.name.text.clone(), resolved);
            }
            if !self.check_type_param_bounds(&template.trait_type_params, &trait_bindings, span) {
                return None;
            }
            if template.is_default {
                for (name, resolved) in trait_bindings {
                    all_bindings.insert(name, resolved);
                }
            }
        }
        let saved_self = self.self_type_binding.replace(self_type.clone());
        let saved_associated = std::mem::take(&mut self.associated_types);
        let saved_trait = self
            .current_trait_name
            .replace(template.trait_origin.clone().unwrap_or_default());
        if template.trait_origin.is_none() {
            self.current_trait_name = None;
        }
        let saved_bindings = std::mem::replace(&mut self.type_bindings, all_bindings.clone());
        let mut associated_types = BTreeMap::new();
        let mut associated_ok = true;
        for (name, definition) in &template.associated_types {
            match self.resolve_type_ref_with(definition, &all_bindings) {
                Some(resolved) => {
                    associated_types.insert(name.clone(), resolved);
                }
                None => associated_ok = false,
            }
        }
        if !associated_ok {
            self.self_type_binding = saved_self;
            self.associated_types = saved_associated;
            self.current_trait_name = saved_trait;
            self.type_bindings = saved_bindings;
            return None;
        }
        self.associated_types.clone_from(&associated_types);
        let mut parameter_types = Vec::with_capacity(template.method.params.len() + 1);
        if template.has_receiver {
            parameter_types.push(SignatureParameter::Runtime(self_type.clone()));
        }
        let mut valid = true;
        for parameter in &template.method.params {
            let ParamType::Value(ty) = &parameter.ty else {
                self.self_type_binding = saved_self;
                self.associated_types = saved_associated;
                self.current_trait_name = saved_trait;
                self.type_bindings = saved_bindings;
                return None;
            };
            let Some(resolved) = self.resolve_type_ref_with(ty, &all_bindings) else {
                valid = false;
                break;
            };
            parameter_types.push(SignatureParameter::Runtime(resolved));
        }
        let return_type = if valid {
            match &template.method.return_type {
                ValueType::Void => None,
                ValueType::Value(ty) => self.resolve_type_ref_with(ty, &all_bindings).map_or_else(
                    || {
                        valid = false;
                        None
                    },
                    Some,
                ),
            }
        } else {
            None
        };
        self.self_type_binding = saved_self;
        self.associated_types = saved_associated;
        self.current_trait_name = saved_trait;
        self.type_bindings = saved_bindings;
        if !valid {
            return None;
        }
        let owner_key = if method_type_args.is_empty() {
            type_identity_key(self_type)
        } else {
            format!(
                "{}::<{}>",
                type_identity_key(self_type),
                type_args_cache_key(&method_type_args)
            )
        };
        let canonical_name = method_canonical_name(
            &owner_key,
            &template.method.name.text,
            &template.signature_key,
        );
        let signature = FunctionSignature {
            is_async: template.method.is_async,
            parameter_types,
            return_type,
            template: false,
            namespace: canonical_namespace(&canonical_name, &self.root_namespace),
            public_name: None,
        };
        self.signatures
            .insert(canonical_name.clone(), signature.clone());
        self.generic_specializations
            .insert(cache_key, (canonical_name.clone(), signature.clone()));
        if let Some(imports) = self.declaration_imports.as_ref() {
            if let Some(found) = imports
                .function_imports
                .get(&template.declaration_key)
                .or_else(|| imports.template_imports.get(&template.declaration_key))
            {
                self.specialization_imports
                    .insert(canonical_name.clone(), found.clone());
            }
            let found_traits = imports
                .declaration_traits
                .get(&template.declaration_key)
                .cloned()
                .or_else(|| {
                    template
                        .trait_origin
                        .as_ref()
                        .and_then(|trait_name| imports.trait_module_traits.get(trait_name).cloned())
                });
            if let Some(found) = found_traits {
                self.specialization_traits
                    .insert(canonical_name.clone(), found);
            }
        }
        self.pending_generic_functions.push(PendingGenericFunction {
            name: canonical_name.clone(),
            function: template.method.clone(),
            bindings: all_bindings,
            receiver_type: template.has_receiver.then(|| self_type.clone()),
            origin,
            caller_stack: self.generic_analysis_stack.clone(),
            associated_types,
            self_type: Some(self_type.clone()),
            trait_origin: template.trait_origin.clone(),
        });
        Some((canonical_name, signature))
    }

    #[allow(clippy::too_many_arguments)]
    fn analyze_template_call_arguments(
        &mut self,
        template: &GenericMethodTemplate,
        parameters: &[ParamType],
        symbolic: &[String],
        bindings: &mut BTreeMap<String, CheckedType>,
        args: &[CallArg],
        label: &str,
        expected_return: Option<&CheckedType>,
        span: Span,
        self_type: Option<&CheckedType>,
    ) -> Option<Vec<AnalyzedValueExpr>> {
        let saved_self = self.self_type_binding.clone();
        let saved_associated = std::mem::take(&mut self.associated_types);
        let saved_trait = self.current_trait_name.clone();
        let saved_bindings = self.type_bindings.clone();
        self.self_type_binding = self_type.cloned();
        self.current_trait_name.clone_from(&template.trait_origin);
        self.type_bindings = bindings.clone();
        let mut associated_types = BTreeMap::new();
        let mut associated_ok = true;
        for (name, definition) in &template.associated_types {
            match self.resolve_type_ref_with(definition, bindings) {
                Some(resolved) => {
                    associated_types.insert(name.clone(), resolved);
                }
                None => associated_ok = false,
            }
        }
        if associated_ok {
            self.associated_types = associated_types;
        }
        let return_ty = match &template.method.return_type {
            ValueType::Value(ty) => Some(ty),
            ValueType::Void => None,
        };
        let result = if associated_ok {
            self.analyze_generic_call_arguments(
                parameters,
                symbolic,
                bindings,
                args,
                label,
                return_ty,
                expected_return,
                span,
            )
        } else {
            None
        };
        self.self_type_binding = saved_self;
        self.associated_types = saved_associated;
        self.current_trait_name = saved_trait;
        self.type_bindings = saved_bindings;
        result
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_generic_method_associated_call(
        &mut self,
        template: &GenericMethodTemplate,
        mut bindings: BTreeMap<String, CheckedType>,
        self_type: Option<CheckedType>,
        display_target: &str,
        name: &Name,
        method_type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<ResolvedCall> {
        let label = format!("associated function `{display_target}::{}`", name.text);
        let method_params: Vec<String> = template
            .method
            .type_params
            .iter()
            .map(|parameter| parameter.name.text.clone())
            .collect();
        self.bind_explicit_type_arguments(
            &method_params,
            method_type_args,
            &mut bindings,
            &label,
            span,
        )?;
        let mut symbolic = template.impl_params.clone();
        symbolic.extend(method_params);
        if template.is_default && !template.trait_type_params.is_empty() {
            for (parameter, argument) in template.trait_type_params.iter().zip(&template.trait_args)
            {
                let resolved = self.resolve_type_ref_with(argument, &bindings)?;
                bindings.insert(parameter.name.text.clone(), resolved);
                symbolic.push(parameter.name.text.clone());
            }
        }
        let mut parameters =
            Vec::with_capacity(template.method.params.len() + usize::from(template.has_receiver));
        if template.has_receiver {
            let self_pattern = if let Some(ty) = &self_type {
                Self::concrete_type_ref(ty, span)?
            } else {
                Self::generic_method_self_pattern(template, span)?
            };
            parameters.push(ParamType::Value(self_pattern));
        }
        parameters.extend(
            template
                .method
                .params
                .iter()
                .map(|parameter| parameter.ty.clone()),
        );
        let arguments = self.analyze_template_call_arguments(
            template,
            &parameters,
            &symbolic,
            &mut bindings,
            args,
            &label,
            expected_return,
            span,
            self_type.as_ref(),
        )?;
        let self_type = if let Some(ty) = self_type {
            ty
        } else {
            self.deduce_generic_method_self_type(template, &bindings, span)?
        };
        let (function, signature) =
            self.specialize_generic_method(template, &bindings, &self_type, span)?;
        Some(ResolvedCall {
            function,
            namespace: signature.namespace,
            public_name: signature.public_name,
            arguments,
            return_type: signature.return_type,
        })
    }

    fn generic_method_templates_for(
        &self,
        type_name: &str,
        base_name: &str,
        method: &str,
    ) -> Vec<GenericMethodTemplate> {
        let mut templates = self
            .generic_methods
            .get(&(type_name.to_owned(), method.to_owned()))
            .cloned()
            .unwrap_or_default();
        if base_name != type_name {
            templates.extend(
                self.generic_methods
                    .get(&(base_name.to_owned(), method.to_owned()))
                    .cloned()
                    .unwrap_or_default(),
            );
        }
        templates
    }

    fn method_candidates_for(
        &self,
        type_name: &str,
        base_name: &str,
        method: &str,
    ) -> Vec<MethodCandidate> {
        let mut candidates = Vec::new();
        if let Some(entries) = self.methods.get(&(type_name.to_owned(), method.to_owned())) {
            for entry in entries {
                if let Some(signature) = self.signatures.get(&entry.function).cloned() {
                    candidates.push(MethodCandidate::Concrete {
                        entry: entry.clone(),
                        signature,
                    });
                }
            }
        }
        for template in self.generic_method_templates_for(type_name, base_name, method) {
            candidates.push(MethodCandidate::Generic {
                template: Box::new(template),
            });
        }
        candidates
    }

    fn type_instance_info(&self, ty: &CheckedType) -> Option<(String, Vec<CheckedType>)> {
        match ty {
            CheckedType::Struct(name) => self.struct_instance_info(name),
            CheckedType::Enum(name) => self.enum_instance_info(name),
            CheckedType::Array(inner) => Some(("Array".to_owned(), vec![inner.as_ref().clone()])),
            CheckedType::Int | CheckedType::Bool | CheckedType::Task(_) => None,
        }
    }

    fn concrete_type_ref(ty: &CheckedType, span: Span) -> Option<TypeRef> {
        match ty {
            CheckedType::Struct(name) | CheckedType::Enum(name) => Some(TypeRef::Named(Path {
                segments: vec![Name {
                    text: name.clone(),
                    span,
                }],
                span,
            })),
            CheckedType::Int => Some(TypeRef::Int),
            CheckedType::Bool => Some(TypeRef::Bool),
            CheckedType::Array(inner) => Some(TypeRef::Array(Box::new(Self::concrete_type_ref(
                inner, span,
            )?))),
            CheckedType::Task(inner) => Some(TypeRef::Generic {
                path: Path {
                    segments: vec![Name {
                        text: "Task".to_owned(),
                        span,
                    }],
                    span,
                },
                args: vec![inner.as_ref().map_or_else(
                    || {
                        Some(TypeRef::Named(Path {
                            segments: vec![Name {
                                text: "Void".to_owned(),
                                span,
                            }],
                            span,
                        }))
                    },
                    |inner| Self::concrete_type_ref(inner, span),
                )?],
            }),
        }
    }

    fn generic_method_self_pattern(
        template: &GenericMethodTemplate,
        span: Span,
    ) -> Option<TypeRef> {
        if let Some(ty) = &template.self_type {
            return Self::concrete_type_ref(ty, span);
        }
        if template.target_args.is_empty() {
            return None;
        }
        if template.base_type == "Array" {
            return Some(TypeRef::Array(Box::new(template.target_args[0].clone())));
        }
        Some(TypeRef::Generic {
            path: Path {
                segments: vec![Name {
                    text: template.base_type.clone(),
                    span,
                }],
                span,
            },
            args: template.target_args.clone(),
        })
    }

    fn generic_method_origin(template: &GenericMethodTemplate) -> String {
        let hash = stable_hash(&template.signature_key);
        template.self_type.as_ref().map_or_else(
            || {
                format!(
                    "method:{}::{}#{hash:016x}",
                    template.base_type, template.method.name.text
                )
            },
            |ty| {
                format!(
                    "method:{}::{}#{hash:016x}",
                    type_identity_key(ty),
                    template.method.name.text
                )
            },
        )
    }

    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    fn method_trait_is_visible(&mut self, trait_origin: Option<&String>, method: &Name) -> bool {
        if let Some(trait_name) = trait_origin
            && !self.trait_is_visible(trait_name)
        {
            self.error(
                codes::UNKNOWN_CALL,
                "name",
                method.span,
                format!(
                    "method `{}` comes from trait `{}` which is not in scope; import the trait or call the method with an explicit type path",
                    method.text,
                    display_type_name(trait_name)
                ),
            );
            return false;
        }
        true
    }

    fn bind_generic_method_receiver(
        &mut self,
        template: &GenericMethodTemplate,
        receiver_type: &CheckedType,
        bindings: &mut BTreeMap<String, CheckedType>,
    ) -> bool {
        if let Some(fixed) = &template.self_type
            && fixed != receiver_type
        {
            return false;
        }
        if template.target_args.is_empty() {
            return true;
        }
        let Some((_, instance_args)) = self.type_instance_info(receiver_type) else {
            return false;
        };
        if instance_args.len() != template.target_args.len() {
            return false;
        }
        let impl_params = template.impl_params.clone();
        let before = self.diagnostics.len();
        let matched =
            template
                .target_args
                .iter()
                .zip(instance_args.iter())
                .all(|(pattern, actual)| {
                    self.unify_type_pattern(pattern, actual, &impl_params, bindings)
                });
        self.diagnostics.truncate(before);
        matched
    }

    fn candidate_trait_is_visible(&self, trait_origin: Option<&String>) -> bool {
        trait_origin.is_none_or(|trait_name| self.trait_is_visible(trait_name))
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_generic_method_call_candidate(
        &mut self,
        receiver_value: &AnalyzedValueExpr,
        receiver_type: &CheckedType,
        template: &GenericMethodTemplate,
        method: &Name,
        type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<ResolvedCall> {
        if !template.has_receiver {
            self.report_method_is_associated(receiver_type, method);
            return None;
        }
        let mut bindings = BTreeMap::new();
        if !self.bind_generic_method_receiver(template, receiver_type, &mut bindings) {
            return None;
        }
        let label = format!("method `{}::{}`", receiver_type.display(), method.text);
        let method_param_names: Vec<String> = template
            .method
            .type_params
            .iter()
            .map(|parameter| parameter.name.text.clone())
            .collect();
        self.bind_explicit_type_arguments(
            &method_param_names,
            type_args,
            &mut bindings,
            &label,
            span,
        )?;
        let mut symbolic = template.impl_params.clone();
        symbolic.extend(method_param_names);
        if template.is_default && !template.trait_type_params.is_empty() {
            for (parameter, argument) in template.trait_type_params.iter().zip(&template.trait_args)
            {
                let resolved = self.resolve_type_ref_with(argument, &bindings)?;
                bindings.insert(parameter.name.text.clone(), resolved);
                symbolic.push(parameter.name.text.clone());
            }
        }
        let parameters: Vec<ParamType> = template
            .method
            .params
            .iter()
            .map(|parameter| parameter.ty.clone())
            .collect();
        let arguments = self.analyze_template_call_arguments(
            template,
            &parameters,
            &symbolic,
            &mut bindings,
            args,
            &label,
            expected_return,
            span,
            Some(receiver_type),
        )?;
        let (function, signature) =
            self.specialize_generic_method(template, &bindings, receiver_type, span)?;
        let mut combined = Vec::with_capacity(arguments.len() + 1);
        combined.push(receiver_value.clone());
        combined.extend(arguments);
        Some(ResolvedCall {
            function,
            namespace: signature.namespace,
            public_name: signature.public_name,
            arguments: combined,
            return_type: signature.return_type,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_method_call_candidate(
        &mut self,
        candidate: &MethodCandidate,
        receiver_value: AnalyzedValueExpr,
        receiver_type: &CheckedType,
        method: &Name,
        type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<ResolvedCall> {
        match candidate {
            MethodCandidate::Concrete { entry, signature } => {
                if !entry.has_receiver {
                    self.report_method_is_associated(receiver_type, method);
                    return None;
                }
                if !self.method_trait_is_visible(entry.trait_origin.as_ref(), method) {
                    return None;
                }
                self.concrete_method_call(
                    receiver_value,
                    receiver_type,
                    method,
                    type_args,
                    args,
                    span,
                    entry.function.clone(),
                    signature.clone(),
                )
            }
            MethodCandidate::Generic { template } => {
                if !template.has_receiver {
                    self.report_method_is_associated(receiver_type, method);
                    return None;
                }
                if !self.method_trait_is_visible(template.trait_origin.as_ref(), method) {
                    return None;
                }
                self.resolve_generic_method_call_candidate(
                    &receiver_value,
                    receiver_type,
                    template,
                    method,
                    type_args,
                    args,
                    span,
                    expected_return,
                )
            }
        }
    }

    const fn method_candidate_arity(candidate: &MethodCandidate) -> usize {
        match candidate {
            MethodCandidate::Concrete { signature, .. } => {
                signature.parameter_types.len().saturating_sub(1)
            }
            MethodCandidate::Generic { template } => template.method.params.len(),
        }
    }

    fn method_candidate_display(candidate: &MethodCandidate) -> String {
        match candidate {
            MethodCandidate::Concrete { signature, .. } => {
                let parameters = signature
                    .parameter_types
                    .iter()
                    .map(signature_parameter_display)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("fn({parameters})")
            }
            MethodCandidate::Generic { template } => {
                let parameters = template
                    .method
                    .params
                    .iter()
                    .map(|parameter| parameter.ty.name())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("fn<{}>({})", template.method.type_params.len(), parameters)
            }
        }
    }

    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    fn resolve_user_method_call(
        &mut self,
        receiver_value: AnalyzedValueExpr,
        receiver_type: &CheckedType,
        method: &Name,
        type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<ResolvedCall> {
        let receiver_key = method_type_key(receiver_type);
        let base_name = self.type_base_name(&receiver_key);
        let candidates = self.method_candidates_for(&receiver_key, &base_name, &method.text);
        if candidates.is_empty() {
            self.report_missing_method(receiver_type, method);
            return None;
        }
        let receiver_candidates: Vec<usize> = candidates
            .iter()
            .enumerate()
            .filter_map(|(index, candidate)| match candidate {
                MethodCandidate::Concrete { entry, .. } if !entry.has_receiver => None,
                MethodCandidate::Generic { template } if !template.has_receiver => None,
                _ => Some(index),
            })
            .collect();
        if receiver_candidates.is_empty() {
            self.report_method_is_associated(receiver_type, method);
            return None;
        }
        if receiver_candidates.len() == 1 {
            let candidate = &candidates[receiver_candidates[0]];
            return self.execute_method_call_candidate(
                candidate,
                receiver_value,
                receiver_type,
                method,
                type_args,
                args,
                span,
                expected_return,
            );
        }
        let any_method_type_params = receiver_candidates.iter().any(|&index| {
            matches!(
                &candidates[index],
                MethodCandidate::Generic { template } if !template.method.type_params.is_empty()
            )
        });
        let mut matches = Vec::new();
        let mut hidden = Vec::new();
        let mut arity_matches = 0_usize;
        let mut type_arg_eligible = 0_usize;
        for &index in &receiver_candidates {
            let candidate = &candidates[index];
            let trait_origin = match candidate {
                MethodCandidate::Concrete { entry, .. } => entry.trait_origin.as_ref(),
                MethodCandidate::Generic { template } => template.trait_origin.as_ref(),
            };
            let accepts_type_args = match candidate {
                MethodCandidate::Concrete { .. } => type_args.is_empty(),
                MethodCandidate::Generic { template } => {
                    type_args.is_empty() || type_args.len() == template.method.type_params.len()
                }
            };
            if accepts_type_args {
                type_arg_eligible += 1;
                if Self::method_candidate_arity(candidate) == args.len() {
                    arity_matches += 1;
                }
            }
            if !accepts_type_args {
                continue;
            }
            if !self.candidate_trait_is_visible(trait_origin) {
                hidden.push(index);
                continue;
            }
            let mut probe = self.clone();
            let before = probe.diagnostics.len();
            let success = match candidate {
                MethodCandidate::Concrete { entry, signature } => probe
                    .concrete_method_call(
                        receiver_value.clone(),
                        receiver_type,
                        method,
                        type_args,
                        args,
                        span,
                        entry.function.clone(),
                        signature.clone(),
                    )
                    .is_some(),
                MethodCandidate::Generic { template } => probe
                    .resolve_generic_method_call_candidate(
                        &receiver_value,
                        receiver_type,
                        template,
                        method,
                        type_args,
                        args,
                        span,
                        None,
                    )
                    .is_some(),
            };
            if success && probe.diagnostics.len() == before {
                matches.push(candidate.clone());
            }
        }
        if matches.len() == 1 {
            return self.execute_method_call_candidate(
                &matches[0],
                receiver_value,
                receiver_type,
                method,
                type_args,
                args,
                span,
                expected_return,
            );
        }
        let display = receiver_type.display();
        let signatures = receiver_candidates
            .iter()
            .map(|&index| Self::method_candidate_display(&candidates[index]))
            .collect::<Vec<_>>()
            .join(", ");
        if matches.len() > 1 {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "call to overloaded method `{display}::{}` is ambiguous",
                    method.text
                ),
            );
            if let Some(diagnostic) = self.diagnostics.last_mut() {
                diagnostic
                    .notes
                    .push(format!("matching overloads: {signatures}"));
            }
            return None;
        }
        if let Some(&index) = hidden.first() {
            let candidate = &candidates[index];
            if Self::method_candidate_arity(candidate) == args.len() {
                let trait_origin = match candidate {
                    MethodCandidate::Concrete { entry, .. } => entry.trait_origin.clone(),
                    MethodCandidate::Generic { template } => template.trait_origin.clone(),
                };
                let _ = self.method_trait_is_visible(trait_origin.as_ref(), method);
                return None;
            }
        }
        if !type_args.is_empty() && type_arg_eligible == 0 {
            if any_method_type_params {
                self.error(
                    codes::INVALID_CALL,
                    "type",
                    span,
                    format!(
                        "no overload of method `{display}::{}` accepts {} type argument(s)",
                        method.text,
                        type_args.len()
                    ),
                );
            } else {
                self.error(
                    codes::INVALID_CALL,
                    "type",
                    span,
                    format!(
                        "method `{display}::{}` does not take type arguments",
                        method.text
                    ),
                );
            }
        } else if arity_matches == 0 {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "no overload of method `{display}::{}` accepts {} argument(s)",
                    method.text,
                    args.len()
                ),
            );
            if let Some(diagnostic) = self.diagnostics.last_mut() {
                diagnostic.notes.push(format!("overloads: {signatures}"));
            }
        } else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                format!(
                    "no overload of method `{display}::{}` matches the argument types",
                    method.text
                ),
            );
            if let Some(diagnostic) = self.diagnostics.last_mut() {
                diagnostic.notes.push(format!("overloads: {signatures}"));
            }
        }
        None
    }

    fn associated_candidates_for_type(
        &mut self,
        receiver_type: &CheckedType,
        method: &str,
    ) -> Vec<AssociatedCandidate> {
        let type_name = method_type_key(receiver_type);
        let base_name = self.type_base_name(&type_name);
        let mut target_keys = vec![type_name.clone()];
        if base_name != type_name {
            target_keys.push(base_name);
        }
        let mut candidates = Vec::new();
        if let Some(entries) = self.methods.get(&(type_name, method.to_owned())).cloned() {
            for entry in entries {
                if let Some(signature) = self.signatures.get(&entry.function).cloned() {
                    candidates.push(AssociatedCandidate::Concrete {
                        entry,
                        signature,
                        receiver_type: receiver_type.clone(),
                    });
                }
            }
        }
        for key in target_keys {
            let templates = self
                .generic_methods
                .get(&(key, method.to_owned()))
                .cloned()
                .unwrap_or_default();
            for template in templates {
                let mut bindings = BTreeMap::new();
                if !self.bind_generic_method_receiver(&template, receiver_type, &mut bindings) {
                    continue;
                }
                candidates.push(AssociatedCandidate::Generic {
                    template: Box::new(template),
                    bindings,
                    self_type: Some(receiver_type.clone()),
                    display_target: receiver_type.display(),
                });
            }
        }
        candidates
    }

    fn generic_base_associated_candidates(
        &mut self,
        target_base: &str,
        resolved_args: &[CheckedType],
        self_type: &CheckedType,
        type_key: &str,
        method: &str,
    ) -> Vec<AssociatedCandidate> {
        let mut candidates = Vec::new();
        if let Some(entries) = self
            .methods
            .get(&(type_key.to_owned(), method.to_owned()))
            .cloned()
        {
            for entry in entries {
                if let Some(signature) = self.signatures.get(&entry.function).cloned() {
                    candidates.push(AssociatedCandidate::Concrete {
                        entry,
                        signature,
                        receiver_type: self_type.clone(),
                    });
                }
            }
        }
        let templates = self
            .generic_methods
            .get(&(type_key.to_owned(), method.to_owned()))
            .cloned()
            .unwrap_or_default();
        for template in templates {
            let mut bindings = BTreeMap::new();
            if !self.bind_generic_method_receiver(&template, self_type, &mut bindings) {
                continue;
            }
            candidates.push(AssociatedCandidate::Generic {
                template: Box::new(template),
                bindings,
                self_type: Some(self_type.clone()),
                display_target: self_type.display(),
            });
        }
        let templates = self
            .generic_methods
            .get(&(target_base.to_owned(), method.to_owned()))
            .cloned()
            .unwrap_or_default();
        for template in templates {
            let impl_params = template.impl_params.clone();
            let mut bindings = BTreeMap::new();
            let mut matched = resolved_args.len() == template.target_args.len();
            if matched {
                let before = self.diagnostics.len();
                for (pattern, actual) in template.target_args.iter().zip(resolved_args.iter()) {
                    if !self.unify_type_pattern(pattern, actual, &impl_params, &mut bindings) {
                        matched = false;
                        break;
                    }
                }
                self.diagnostics.truncate(before);
            }
            if matched {
                candidates.push(AssociatedCandidate::Generic {
                    template: Box::new(template),
                    bindings,
                    self_type: Some(self_type.clone()),
                    display_target: self_type.display(),
                });
            }
        }
        candidates
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_associated_candidate(
        &mut self,
        candidate: &AssociatedCandidate,
        name: &Name,
        method_type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<ResolvedCall> {
        match candidate {
            AssociatedCandidate::Concrete {
                entry,
                signature,
                receiver_type,
            } => self.concrete_associated_call(
                receiver_type,
                name,
                method_type_args,
                args,
                span,
                entry.function.clone(),
                signature.clone(),
            ),
            AssociatedCandidate::Generic {
                template,
                bindings,
                self_type,
                display_target,
            } => self.resolve_generic_method_associated_call(
                template,
                bindings.clone(),
                self_type.clone(),
                display_target,
                name,
                method_type_args,
                args,
                span,
                expected_return,
            ),
        }
    }

    const fn associated_candidate_arity(candidate: &AssociatedCandidate) -> usize {
        match candidate {
            AssociatedCandidate::Concrete { signature, .. } => signature.parameter_types.len(),
            AssociatedCandidate::Generic { template, .. } => {
                template.method.params.len() + if template.has_receiver { 1 } else { 0 }
            }
        }
    }

    fn associated_candidate_display(candidate: &AssociatedCandidate) -> String {
        match candidate {
            AssociatedCandidate::Concrete { signature, .. } => {
                let parameters = signature
                    .parameter_types
                    .iter()
                    .map(signature_parameter_display)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("fn({parameters})")
            }
            AssociatedCandidate::Generic { template, .. } => {
                let parameters = template
                    .method
                    .params
                    .iter()
                    .map(|parameter| parameter.ty.name())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("fn<{}>({})", template.method.type_params.len(), parameters)
            }
        }
    }

    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    fn resolve_associated_candidates(
        &mut self,
        candidates: &[AssociatedCandidate],
        display_target: &str,
        name: &Name,
        method_type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<ResolvedCall> {
        if candidates.len() == 1 {
            return self.execute_associated_candidate(
                &candidates[0],
                name,
                method_type_args,
                args,
                span,
                expected_return,
            );
        }
        let any_method_type_params = candidates.iter().any(|candidate| {
            matches!(
                candidate,
                AssociatedCandidate::Generic { template, .. }
                    if !template.method.type_params.is_empty()
            )
        });
        let mut matches = Vec::new();
        let mut arity_matches = 0_usize;
        let mut type_arg_eligible = 0_usize;
        for candidate in candidates {
            let method_type_param_count = match candidate {
                AssociatedCandidate::Concrete { .. } => 0,
                AssociatedCandidate::Generic { template, .. } => template.method.type_params.len(),
            };
            let accepts_type_args = method_type_args.is_empty()
                || (method_type_param_count > 0
                    && method_type_args.len() == method_type_param_count);
            if accepts_type_args {
                type_arg_eligible += 1;
                if Self::associated_candidate_arity(candidate) == args.len() {
                    arity_matches += 1;
                }
            }
            if !accepts_type_args {
                continue;
            }
            let mut probe = self.clone();
            let before = probe.diagnostics.len();
            let success = probe
                .execute_associated_candidate(candidate, name, method_type_args, args, span, None)
                .is_some();
            if success && probe.diagnostics.len() == before {
                matches.push(candidate.clone());
            }
        }
        if matches.len() == 1 {
            return self.execute_associated_candidate(
                &matches[0],
                name,
                method_type_args,
                args,
                span,
                expected_return,
            );
        }
        let signatures = candidates
            .iter()
            .map(Self::associated_candidate_display)
            .collect::<Vec<_>>()
            .join(", ");
        if matches.len() > 1 {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "call to overloaded associated function `{display_target}::{}` is ambiguous",
                    name.text
                ),
            );
            if let Some(diagnostic) = self.diagnostics.last_mut() {
                diagnostic
                    .notes
                    .push(format!("matching overloads: {signatures}"));
            }
            return None;
        }
        if !method_type_args.is_empty() && type_arg_eligible == 0 {
            if any_method_type_params {
                self.error(
                    codes::INVALID_CALL,
                    "type",
                    span,
                    format!(
                        "no overload of associated function `{display_target}::{}` accepts {} type argument(s)",
                        name.text,
                        method_type_args.len()
                    ),
                );
            } else {
                self.error(
                    codes::INVALID_CALL,
                    "type",
                    span,
                    format!(
                        "associated function `{display_target}::{}` does not take type arguments",
                        name.text
                    ),
                );
            }
        } else if arity_matches == 0 {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "no overload of associated function `{display_target}::{}` accepts {} argument(s)",
                    name.text,
                    args.len()
                ),
            );
            if let Some(diagnostic) = self.diagnostics.last_mut() {
                diagnostic.notes.push(format!("overloads: {signatures}"));
            }
        } else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                format!(
                    "no overload of associated function `{display_target}::{}` matches the argument types",
                    name.text
                ),
            );
            if let Some(diagnostic) = self.diagnostics.last_mut() {
                diagnostic.notes.push(format!("overloads: {signatures}"));
            }
        }
        None
    }

    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    fn resolve_associated_call(
        &mut self,
        type_path: &Path,
        name: &Name,
        type_args: &[TypeRef],
        method_type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<ResolvedCall> {
        let target_base = type_path.joined();
        let is_single = type_path.segments.len() == 1;
        let base_is_struct = is_single && self.generic_structs.contains_key(&target_base);
        let base_is_enum = is_single && self.generic_enums.contains_key(&target_base);
        if base_is_struct || base_is_enum {
            if !type_args.is_empty() {
                let mut resolved_args = Vec::with_capacity(type_args.len());
                for argument in type_args {
                    resolved_args.push(self.resolve_type_ref(argument)?);
                }
                let self_type = if base_is_struct {
                    CheckedType::Struct(self.instantiate_struct(
                        &target_base,
                        &resolved_args,
                        type_path.span,
                    )?)
                } else {
                    CheckedType::Enum(self.instantiate_enum(
                        &target_base,
                        resolved_args.clone(),
                        type_path.span,
                    )?)
                };
                let type_key = match &self_type {
                    CheckedType::Struct(key) | CheckedType::Enum(key) => key.clone(),
                    _ => return None,
                };
                let candidates = self.generic_base_associated_candidates(
                    &target_base,
                    &resolved_args,
                    &self_type,
                    &type_key,
                    &name.text,
                );
                if candidates.is_empty() {
                    self.report_missing_associated(&self_type, name);
                    return None;
                }
                let display = self_type.display();
                return self.resolve_associated_candidates(
                    &candidates,
                    &display,
                    name,
                    method_type_args,
                    args,
                    span,
                    expected_return,
                );
            }
            let candidates: Vec<AssociatedCandidate> = self
                .generic_methods
                .get(&(target_base.clone(), name.text.clone()))
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|template| AssociatedCandidate::Generic {
                    template: Box::new(template),
                    bindings: BTreeMap::new(),
                    self_type: None,
                    display_target: display_type_name(&target_base),
                })
                .collect();
            if candidates.is_empty() {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    type_path.span,
                    format!(
                        "generic type `{}` requires type arguments",
                        display_type_name(&target_base)
                    ),
                );
                return None;
            }
            let display = display_type_name(&target_base);
            return self.resolve_associated_candidates(
                &candidates,
                &display,
                name,
                method_type_args,
                args,
                span,
                expected_return,
            );
        }
        if !type_args.is_empty() {
            let _ = self.resolve_type_ref(&TypeRef::Generic {
                path: type_path.clone(),
                args: type_args.to_vec(),
            });
            return None;
        }
        let receiver_type = self.resolve_type_path(type_path)?;
        if matches!(&receiver_type, CheckedType::Bool)
            && matches!(name.text.as_str(), "True" | "False")
        {
            self.error(
                codes::INVALID_CALL,
                "type",
                name.span,
                "enum variants are unit values and cannot be called",
            );
            return None;
        }
        let candidates = self.associated_candidates_for_type(&receiver_type, &name.text);
        if !candidates.is_empty() {
            let display = receiver_type.display();
            return self.resolve_associated_candidates(
                &candidates,
                &display,
                name,
                method_type_args,
                args,
                span,
                expected_return,
            );
        }
        match receiver_type {
            CheckedType::Struct(_) | CheckedType::Enum(_) => {
                self.report_missing_associated(&receiver_type, name);
            }
            CheckedType::Bool => {
                self.error(
                    codes::UNKNOWN_CALL,
                    "name",
                    name.span,
                    format!("type `Bool` has no associated function `{}`", name.text),
                );
            }
            CheckedType::Int | CheckedType::Array(_) | CheckedType::Task(_) => {
                self.error(
                    codes::UNKNOWN_CALL,
                    "name",
                    name.span,
                    format!(
                        "type `{}` has no associated functions",
                        receiver_type.display()
                    ),
                );
            }
        }
        None
    }

    fn resolve_method_path_call(
        &mut self,
        callee: &Path,
        type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<ResolvedCall> {
        let (method, receiver_segments) = callee.segments.split_last()?;
        if receiver_segments.is_empty() || !self.is_value_path_prefix(receiver_segments) {
            return None;
        }
        let receiver_span = receiver_segments
            .first()
            .zip(receiver_segments.last())
            .map_or(callee.span, |(first, last)| first.span.join(last.span));
        let receiver = IntExpr::Constant(Path {
            segments: receiver_segments.to_vec(),
            span: receiver_span,
        });
        let (receiver_value, receiver_type) = self.analyze_value_int_expr(&receiver, None)?;
        if matches!(receiver_type, CheckedType::Task(_)) && method.text == "cancel" {
            self.error(
                codes::INVALID_CALL,
                "type",
                method.span,
                "`cancel()` returns Void and cannot be used as a value",
            );
            return None;
        }
        self.resolve_user_method_call(
            receiver_value,
            &receiver_type,
            method,
            type_args,
            args,
            span,
            expected_return,
        )
    }

    fn is_value_path_prefix(&self, segments: &[Name]) -> bool {
        segments
            .first()
            .is_some_and(|first| self.variables.contains_key(&first.text))
    }

    #[allow(clippy::too_many_arguments)]
    fn analyze_associated_call_expression(
        &mut self,
        type_path: &Path,
        name: &Name,
        type_args: &[TypeRef],
        method_type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<(AnalyzedValueExpr, CheckedType)> {
        let call = self.resolve_associated_call(
            type_path,
            name,
            type_args,
            method_type_args,
            args,
            span,
            expected_return,
        )?;
        if !self.ensure_sync_call(&call.function, span) {
            return None;
        }
        let Some(return_type) = call.return_type.clone() else {
            self.error(
                codes::INVALID_CALL,
                "type",
                name.span,
                format!(
                    "associated function `{}` returns Void and cannot be used as a value",
                    name.text
                ),
            );
            return None;
        };
        let value = call_value_expression(
            call.function,
            call.namespace,
            call.public_name,
            call.arguments,
            &return_type,
            span,
        );
        Some((value, return_type))
    }

    fn analyze_untargeted_call_argument(
        &mut self,
        argument: &CallArg,
        callee: &str,
        index: usize,
    ) -> Option<(AnalyzedValueExpr, CheckedType)> {
        match &argument.value {
            CallArgValue::Int(expression) => self.analyze_value_int_expr(expression, None),
            CallArgValue::Bool(condition) => Some((
                AnalyzedValueExpr::Scalar(self.analyze_bool_value(condition)?),
                CheckedType::Bool,
            )),
            CallArgValue::SelfValue => self.analyze_self_value(argument.span),
            _ => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    format!(
                        "argument {} to `{callee}` expects a runtime value",
                        index + 1
                    ),
                );
                None
            }
        }
    }

    #[allow(clippy::too_many_lines, clippy::too_many_arguments)]
    fn analyze_generic_call_arguments(
        &mut self,
        parameters: &[ParamType],
        symbolic_params: &[String],
        bindings: &mut BTreeMap<String, CheckedType>,
        args: &[CallArg],
        label: &str,
        expected_return: Option<&TypeRef>,
        caller_expected: Option<&CheckedType>,
        span: Span,
    ) -> Option<Vec<AnalyzedValueExpr>> {
        if args.len() != parameters.len() {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "{label} expects {} argument(s), found {}",
                    parameters.len(),
                    args.len()
                ),
            );
            return None;
        }
        let mut arguments = Vec::with_capacity(args.len());
        for (index, (parameter, argument)) in parameters.iter().zip(args).enumerate() {
            let ParamType::Value(ty) = parameter else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    format!(
                        "{label} parameter {} is compile-time and requires a template call",
                        index + 1
                    ),
                );
                return None;
            };
            let expected = if self.type_ref_resolvable(ty, bindings) {
                self.resolve_type_ref_with(ty, bindings)
            } else {
                None
            };
            if let Some(expected) = expected {
                arguments.push(self.analyze_call_argument(argument, &expected, label, index)?);
            } else {
                let (value, actual) =
                    self.analyze_untargeted_call_argument(argument, label, index)?;
                if !self.unify_type_pattern(ty, &actual, symbolic_params, bindings) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        argument.span,
                        format!(
                            "argument {} to `{label}` expects `{}`, found `{}`",
                            index + 1,
                            type_ref_name(ty),
                            actual.display()
                        ),
                    );
                    return None;
                }
                arguments.push(value);
            }
        }
        if let (Some(return_ty), Some(expected)) = (expected_return, caller_expected) {
            let _ = self.unify_type_pattern(return_ty, expected, symbolic_params, bindings);
        }
        for parameter in symbolic_params {
            if !bindings.contains_key(parameter) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    span,
                    format!(
                        "cannot infer type parameter `{parameter}` for `{label}`; add explicit type arguments"
                    ),
                );
                return None;
            }
        }
        Some(arguments)
    }

    #[allow(clippy::too_many_lines)]
    fn resolve_generic_function_call(
        &mut self,
        template: &GenericFunctionTemplate,
        explicit_args: &[TypeRef],
        args: &[CallArg],
        expected_return: Option<&CheckedType>,
        span: Span,
    ) -> Option<ResolvedCall> {
        let function = template.function.clone();
        let origin = format!("fn:{}", template.canonical_name);
        let label = format!(
            "generic function `{}`",
            display_type_name(&template.canonical_name)
        );
        let params: Vec<String> = function
            .type_params
            .iter()
            .map(|parameter| parameter.name.text.clone())
            .collect();
        let mut bindings = BTreeMap::new();
        if !explicit_args.is_empty() {
            if explicit_args.len() != params.len() {
                self.error(
                    codes::INVALID_CALL,
                    "type",
                    span,
                    format!(
                        "{label} expects {} type argument(s), found {}",
                        params.len(),
                        explicit_args.len()
                    ),
                );
                return None;
            }
            for (parameter, argument) in params.iter().zip(explicit_args) {
                let resolved = self.resolve_type_ref(argument)?;
                bindings.insert(parameter.clone(), resolved);
            }
        }
        let parameters: Vec<ParamType> = function
            .params
            .iter()
            .map(|parameter| parameter.ty.clone())
            .collect();
        let return_ty = match &function.return_type {
            ValueType::Value(ty) => Some(ty),
            ValueType::Void => None,
        };
        let arguments = self.analyze_generic_call_arguments(
            &parameters,
            &params,
            &mut bindings,
            args,
            &label,
            return_ty,
            expected_return,
            span,
        )?;
        if !self.check_type_param_bounds(&function.type_params, &bindings, span) {
            return None;
        }
        let type_args: Vec<CheckedType> = params
            .iter()
            .filter_map(|parameter| bindings.get(parameter).cloned())
            .collect();
        let mut parameter_types = Vec::with_capacity(function.params.len());
        for parameter in &function.params {
            let ParamType::Value(ty) = &parameter.ty else {
                return None;
            };
            parameter_types.push(SignatureParameter::Runtime(
                self.resolve_type_ref_with(ty, &bindings)?,
            ));
        }
        let return_type = match &function.return_type {
            ValueType::Void => None,
            ValueType::Value(ty) => Some(self.resolve_type_ref_with(ty, &bindings)?),
        };
        let signature = FunctionSignature {
            is_async: template.function.is_async,
            parameter_types,
            return_type,
            template: false,
            namespace: canonical_namespace(&template.canonical_name, &self.root_namespace),
            public_name: None,
        };
        let cache_key = (origin.clone(), type_args_cache_key(&type_args));
        let (specialization, signature) =
            if let Some(existing) = self.generic_specializations.get(&cache_key).cloned() {
                existing
            } else {
                if self.generic_analysis_stack.contains(&origin) {
                    self.error(
                        codes::RECURSION,
                        "type",
                        span,
                        "recursive generic specialization requires fixed type arguments",
                    );
                    return None;
                }
                let name = generic_specialization_name(&template.canonical_name, &type_args, None);
                self.signatures.insert(name.clone(), signature.clone());
                self.generic_specializations
                    .insert(cache_key, (name.clone(), signature.clone()));
                if let Some(imports) = self.declaration_imports.as_ref() {
                    let template_key = overload_base_name(&template.canonical_name);
                    if let Some(found) = imports
                        .function_imports
                        .get(template_key)
                        .or_else(|| imports.template_imports.get(template_key))
                    {
                        self.specialization_imports
                            .insert(name.clone(), found.clone());
                    }
                    if let Some(found) = imports.declaration_traits.get(template_key) {
                        self.specialization_traits
                            .insert(name.clone(), found.clone());
                    }
                }
                self.pending_generic_functions.push(PendingGenericFunction {
                    name: name.clone(),
                    function: function.clone(),
                    bindings: bindings.clone(),
                    receiver_type: None,
                    origin,
                    caller_stack: self.generic_analysis_stack.clone(),
                    associated_types: BTreeMap::new(),
                    self_type: None,
                    trait_origin: None,
                });
                (name, signature)
            };
        Some(ResolvedCall {
            function: specialization,
            namespace: signature.namespace,
            public_name: signature.public_name,
            arguments,
            return_type: signature.return_type,
        })
    }

    fn top_level_candidates(&self, group: &str) -> Vec<TopLevelCandidate> {
        let canonicals = self.overload_groups.get(group).cloned().unwrap_or_else(|| {
            if self.signatures.contains_key(group) {
                vec![group.to_owned()]
            } else {
                Vec::new()
            }
        });
        let generic = self
            .generic_functions
            .get(group)
            .cloned()
            .unwrap_or_default();
        let mut candidates = Vec::new();
        for canonical in canonicals {
            if let Some(signature) = self.signatures.get(&canonical) {
                candidates.push(TopLevelCandidate::Signature(canonical, signature.clone()));
            } else if let Some(template) = generic
                .iter()
                .find(|template| template.canonical_name == canonical)
            {
                candidates.push(TopLevelCandidate::Generic(template.clone()));
            }
        }
        candidates
    }

    const fn candidate_arity(candidate: &TopLevelCandidate) -> usize {
        match candidate {
            TopLevelCandidate::Signature(_, signature) => signature.parameter_types.len(),
            TopLevelCandidate::Generic(template) => template.function.params.len(),
        }
    }

    fn candidate_display(candidate: &TopLevelCandidate) -> String {
        match candidate {
            TopLevelCandidate::Signature(_, signature) => {
                let parameters = signature
                    .parameter_types
                    .iter()
                    .map(|parameter| match parameter {
                        SignatureParameter::Runtime(ty) => ty.display(),
                        SignatureParameter::Selector => "Selector".to_owned(),
                        SignatureParameter::Text => "Text".to_owned(),
                        SignatureParameter::ConstInt => "const Int".to_owned(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("fn({parameters})")
            }
            TopLevelCandidate::Generic(template) => {
                let parameters = template
                    .function
                    .params
                    .iter()
                    .map(|parameter| parameter.ty.name())
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("fn<{}>({parameters})", template.function.type_params.len())
            }
        }
    }

    fn probe_template_signature(
        &mut self,
        canonical_name: &str,
        signature: &FunctionSignature,
        args: &[CallArg],
        span: Span,
    ) -> bool {
        let Some(template) = self.templates.get(canonical_name).cloned() else {
            return false;
        };
        if args.len() != signature.parameter_types.len() {
            return false;
        }
        let before = self.diagnostics.len();
        let label = source_function_name_from_group(&template.name.text);
        for (index, (parameter, argument)) in signature.parameter_types.iter().zip(args).enumerate()
        {
            let parameter_name = template
                .params
                .get(index)
                .map_or("?", |parameter| parameter.name.text.as_str());
            let matched = match parameter {
                SignatureParameter::Runtime(ty) => self
                    .analyze_call_argument(argument, ty, &label, index)
                    .is_some(),
                SignatureParameter::ConstInt => {
                    if let CallArgValue::Int(expression) = &argument.value {
                        self.evaluate(expression).is_some()
                    } else {
                        false
                    }
                }
                SignatureParameter::Selector => self
                    .resolve_template_selector(&label, parameter_name, argument)
                    .is_some(),
                SignatureParameter::Text => self
                    .resolve_template_text(&label, parameter_name, argument)
                    .is_some(),
            };
            if !matched || self.diagnostics.len() != before {
                let _ = span;
                return false;
            }
        }
        self.diagnostics.len() == before
    }

    fn resolve_selected_top_level_candidate(
        &mut self,
        candidate: &TopLevelCandidate,
        group: &str,
        type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<ResolvedCall> {
        let source_name = source_function_name_from_group(group);
        match candidate {
            TopLevelCandidate::Generic(template) => {
                self.resolve_generic_function_call(template, type_args, args, expected_return, span)
            }
            TopLevelCandidate::Signature(canonical_name, signature) => {
                if !type_args.is_empty() {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        span,
                        format!("function `{source_name}` does not take type arguments"),
                    );
                    return None;
                }
                if signature.template {
                    let call = self.instantiate_template(canonical_name, signature, args, span)?;
                    return Some(ResolvedCall {
                        function: call.function,
                        namespace: call.namespace,
                        public_name: call.public_name,
                        arguments: call.arguments,
                        return_type: signature.return_type.clone(),
                    });
                }
                let arguments =
                    self.analyze_runtime_call_arguments(&source_name, args, signature, span)?;
                Some(ResolvedCall {
                    function: canonical_name.clone(),
                    namespace: signature.namespace.clone(),
                    public_name: signature.public_name.clone(),
                    arguments,
                    return_type: signature.return_type.clone(),
                })
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn resolve_top_level_call(
        &mut self,
        group: &str,
        type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<ResolvedCall> {
        let candidates = self.top_level_candidates(group);
        if candidates.is_empty() {
            return None;
        }
        if candidates.len() == 1 {
            return self.resolve_selected_top_level_candidate(
                &candidates[0],
                group,
                type_args,
                args,
                span,
                expected_return,
            );
        }
        let source_name = source_function_name_from_group(group);
        let mut matches = Vec::new();
        let mut arity_matches = 0_usize;
        let mut type_arg_eligible = 0_usize;
        for candidate in &candidates {
            let eligible = match candidate {
                TopLevelCandidate::Signature(_, _) => type_args.is_empty(),
                TopLevelCandidate::Generic(template) => {
                    type_args.is_empty() || type_args.len() == template.function.type_params.len()
                }
            };
            if eligible {
                type_arg_eligible += 1;
            }
            if Self::candidate_arity(candidate) == args.len() {
                arity_matches += 1;
            }
            if !eligible {
                continue;
            }
            let mut probe = self.clone();
            let before = probe.diagnostics.len();
            let success = match candidate {
                TopLevelCandidate::Signature(canonical_name, signature) => {
                    if signature.template {
                        probe.probe_template_signature(canonical_name, signature, args, span)
                    } else {
                        probe
                            .analyze_runtime_call_arguments(&source_name, args, signature, span)
                            .is_some()
                    }
                }
                TopLevelCandidate::Generic(template) => probe
                    .resolve_generic_function_call(template, type_args, args, None, span)
                    .is_some(),
            };
            if success && probe.diagnostics.len() == before {
                matches.push(candidate.clone());
            }
        }
        if matches.len() == 1 {
            return self.resolve_selected_top_level_candidate(
                &matches[0],
                group,
                type_args,
                args,
                span,
                expected_return,
            );
        }
        let signatures = candidates
            .iter()
            .map(Self::candidate_display)
            .collect::<Vec<_>>()
            .join(", ");
        if matches.len() > 1 {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!("call to overloaded function `{source_name}` is ambiguous"),
            );
            if let Some(diagnostic) = self.diagnostics.last_mut() {
                diagnostic
                    .notes
                    .push(format!("matching overloads: {signatures}"));
            }
            return None;
        }
        if type_arg_eligible == 0 {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!("function `{source_name}` does not take type arguments"),
            );
        } else if arity_matches == 0 {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "no overload of function `{source_name}` accepts {} argument(s)",
                    args.len()
                ),
            );
            if let Some(diagnostic) = self.diagnostics.last_mut() {
                diagnostic.notes.push(format!("overloads: {signatures}"));
            }
        } else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                format!("no overload of function `{source_name}` matches the argument types"),
            );
            if let Some(diagnostic) = self.diagnostics.last_mut() {
                diagnostic.notes.push(format!("overloads: {signatures}"));
            }
        }
        None
    }

    #[allow(clippy::too_many_lines)]
    fn analyze_call_expression(
        &mut self,
        callee: &Path,
        type_args: &[TypeRef],
        args: &[CallArg],
        span: Span,
        expected_return: Option<&CheckedType>,
    ) -> Option<(AnalyzedValueExpr, CheckedType)> {
        if callee.segments.len() != 1 {
            if !self.is_value_path_prefix(&callee.segments) {
                if callee
                    .segments
                    .first()
                    .is_some_and(|first| first.text == "self")
                {
                    self.error(
                        codes::UNKNOWN_VARIABLE,
                        "name",
                        callee.span,
                        "`self` is only available in methods with a `self` receiver",
                    );
                } else {
                    self.report_unresolved_call(callee);
                }
                return None;
            }
            let call =
                self.resolve_method_path_call(callee, type_args, args, span, expected_return)?;
            if !self.ensure_sync_call(&call.function, span) {
                return None;
            }
            let Some(return_type) = call.return_type.clone() else {
                self.error(
                    codes::INVALID_CALL,
                    "type",
                    span,
                    "a method returning Void cannot be used as a value",
                );
                return None;
            };
            let value = call_value_expression(
                call.function,
                call.namespace,
                call.public_name,
                call.arguments,
                &return_type,
                span,
            );
            return Some((value, return_type));
        }
        let name = callee.segments[0].text.clone();
        let source_name = source_function_name_from_group(&name);
        if source_name == "main" {
            self.error(
                codes::INVALID_CALL,
                "type",
                callee.span,
                "`main` cannot be called as an expression",
            );
            return None;
        }
        if !self.overload_groups.contains_key(&name) && !self.signatures.contains_key(&name) {
            self.report_unresolved_call(callee);
            return None;
        }
        let call = self.resolve_top_level_call(&name, type_args, args, span, expected_return)?;
        if !self.ensure_sync_call(&call.function, span) {
            return None;
        }
        let Some(return_type) = call.return_type.clone() else {
            self.error(
                codes::INVALID_CALL,
                "type",
                callee.span,
                format!("function `{source_name}` returns Void and cannot be used as a value"),
            );
            return None;
        };
        let value = call_value_expression(
            call.function,
            call.namespace,
            call.public_name,
            call.arguments,
            &return_type,
            span,
        );
        Some((value, return_type))
    }

    fn analyze_runtime_call_arguments(
        &mut self,
        name: &str,
        args: &[CallArg],
        signature: &FunctionSignature,
        span: Span,
    ) -> Option<Vec<AnalyzedValueExpr>> {
        if args.len() != signature.parameter_types.len() {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "function `{name}` expects {} argument(s), found {}",
                    signature.parameter_types.len(),
                    args.len()
                ),
            );
            return None;
        }
        let mut arguments = Vec::with_capacity(args.len());
        for (index, (argument, parameter)) in
            args.iter().zip(&signature.parameter_types).enumerate()
        {
            let SignatureParameter::Runtime(expected) = parameter else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    format!(
                        "function `{name}` parameter {} is compile-time and requires a template call",
                        index + 1
                    ),
                );
                return None;
            };
            arguments.push(self.analyze_call_argument(argument, expected, name, index)?);
        }
        Some(arguments)
    }

    fn analyze_self_value(&mut self, span: Span) -> Option<(AnalyzedValueExpr, CheckedType)> {
        let Some(local) = self.variables.get("self").cloned() else {
            self.error(
                codes::UNKNOWN_VARIABLE,
                "name",
                span,
                "`self` is only available in methods with a `self` receiver",
            );
            return None;
        };
        let value = match local.ty.clone() {
            CheckedType::Int | CheckedType::Bool | CheckedType::Enum(_) | CheckedType::Task(_) => {
                AnalyzedValueExpr::Scalar(AnalyzedIntExpr::Local(local.slot))
            }
            CheckedType::Struct(_) => {
                AnalyzedValueExpr::Struct(AnalyzedStructExpr::Local(local.slot))
            }
            CheckedType::Array(_) => AnalyzedValueExpr::Array(AnalyzedArrayExpr::Local(local.slot)),
        };
        Some((value, local.ty))
    }

    fn analyze_call_argument(
        &mut self,
        argument: &CallArg,
        expected: &CheckedType,
        callee: &str,
        index: usize,
    ) -> Option<AnalyzedValueExpr> {
        let (value, actual) = match &argument.value {
            CallArgValue::Int(expression) => {
                self.analyze_value_int_expr(expression, Some(expected))?
            }
            CallArgValue::Bool(condition) => (
                AnalyzedValueExpr::Scalar(self.analyze_bool_value(condition)?),
                CheckedType::Bool,
            ),
            CallArgValue::SelfValue => self.analyze_self_value(argument.span)?,
            _ => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    format!(
                        "argument {} to `{callee}` expects a runtime `{}` value",
                        index + 1,
                        expected.display()
                    ),
                );
                return None;
            }
        };
        if actual != *expected {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                argument.span,
                format!(
                    "argument {} to `{callee}` expects `{}`, found `{}`",
                    index + 1,
                    expected.display(),
                    actual.display()
                ),
            );
            return None;
        }
        Some(value)
    }

    fn apply_binary(&mut self, op: IntOp, left: i32, right: i32, span: Span) -> Option<i32> {
        match op {
            IntOp::Add => Some(left.wrapping_add(right)),
            IntOp::Sub => Some(left.wrapping_sub(right)),
            IntOp::Mul => Some(left.wrapping_mul(right)),
            IntOp::Div => {
                if right == 0 {
                    self.error(
                        codes::DIVISION_BY_ZERO,
                        "const",
                        span,
                        "division by zero in compile-time expression",
                    );
                    None
                } else {
                    Some(floor_division(left, right))
                }
            }
            IntOp::Rem => {
                if right == 0 {
                    self.error(
                        codes::DIVISION_BY_ZERO,
                        "const",
                        span,
                        "remainder by zero in compile-time expression",
                    );
                    None
                } else {
                    Some(floor_remainder(left, right))
                }
            }
        }
    }

    fn resolve_top_constant(&mut self, name: &str, span: Span) -> Option<ConstValue> {
        if let Some(value) = self.top_constant_values.get(name) {
            return Some(value.clone());
        }
        match self.top_constant_state.get(name).copied().unwrap_or(0) {
            1 => {
                self.error(
                    codes::CONSTANT_CYCLE,
                    "const",
                    span,
                    format!("constant `{name}` depends on itself"),
                );
                return None;
            }
            2 => return None,
            _ => {}
        }
        let declaration = self.top_constants.get(name).cloned()?;
        self.top_constant_state.insert(name.to_owned(), 1);
        let value = self.evaluate_value_const_declaration(&declaration);
        self.top_constant_state.insert(name.to_owned(), 2);
        if let Some(value) = value {
            self.top_constant_values
                .insert(name.to_owned(), value.clone());
            return Some(value);
        }
        None
    }

    fn resolve_top_nbt(&mut self, name: &str, span: Span) -> Option<NbtValue> {
        if let Some(value) = self.top_nbt_values.get(name) {
            return Some(value.clone());
        }
        match self.top_nbt_state.get(name).copied().unwrap_or(0) {
            1 => {
                self.error(
                    codes::CONSTANT_CYCLE,
                    "const",
                    span,
                    format!("constant `{name}` depends on itself"),
                );
                return None;
            }
            2 => return None,
            _ => {}
        }
        let expression = self.top_nbt.get(name)?.clone();
        self.top_nbt_state.insert(name.to_owned(), 1);
        let value = self.resolve_nbt_expr(&expression);
        self.top_nbt_state.insert(name.to_owned(), 2);
        if let Some(value) = &value {
            self.top_nbt_values.insert(name.to_owned(), value.clone());
        }
        value
    }

    fn resolve_top_text(&mut self, name: &str, span: Span) -> Option<String> {
        if let Some(value) = self.top_text_values.get(name) {
            return Some(value.clone());
        }
        match self.top_text_state.get(name).copied().unwrap_or(0) {
            1 => {
                self.error(
                    codes::CONSTANT_CYCLE,
                    "const",
                    span,
                    format!("constant `{name}` depends on itself"),
                );
                return None;
            }
            2 => return None,
            _ => {}
        }
        let expression = self.top_texts.get(name)?.clone();
        self.top_text_state.insert(name.to_owned(), 1);
        let value = self.evaluate_text_expr(&expression);
        self.top_text_state.insert(name.to_owned(), 2);
        if let Some(value) = &value {
            self.top_text_values.insert(name.to_owned(), value.clone());
        }
        value
    }

    #[allow(clippy::too_many_lines)]
    fn resolve_nbt_expr(&mut self, expression: &NbtExpr) -> Option<NbtValue> {
        match expression {
            NbtExpr::Byte { value, .. } => Some(NbtValue::Byte(*value)),
            NbtExpr::Short { value, .. } => Some(NbtValue::Short(*value)),
            NbtExpr::Int { value, .. } => Some(NbtValue::Int(*value)),
            NbtExpr::Long { value, .. } => Some(NbtValue::Long(*value)),
            NbtExpr::Float { value, .. } => Some(NbtValue::Float(*value)),
            NbtExpr::Double { value, .. } => Some(NbtValue::Double(*value)),
            NbtExpr::String { value, .. } => Some(NbtValue::String(value.clone())),
            NbtExpr::ByteArray { values, .. } => {
                let mut result = Vec::with_capacity(values.len());
                for value in values {
                    match self.resolve_nbt_expr(value)? {
                        NbtValue::Byte(byte) => result.push(byte),
                        other => {
                            self.error(
                                codes::INVALID_ARGUMENT,
                                "type",
                                value.span(),
                                format!(
                                    "NBT byte array elements must be byte literals, found {}",
                                    other.kind().name()
                                ),
                            );
                            return None;
                        }
                    }
                }
                Some(NbtValue::ByteArray(result))
            }
            NbtExpr::IntArray { values, .. } => {
                let mut result = Vec::with_capacity(values.len());
                for value in values {
                    match self.resolve_nbt_expr(value)? {
                        NbtValue::Int(int) => result.push(int),
                        other => {
                            self.error(
                                codes::INVALID_ARGUMENT,
                                "type",
                                value.span(),
                                format!(
                                    "NBT int array elements must be int literals, found {}",
                                    other.kind().name()
                                ),
                            );
                            return None;
                        }
                    }
                }
                Some(NbtValue::IntArray(result))
            }
            NbtExpr::LongArray { values, .. } => {
                let mut result = Vec::with_capacity(values.len());
                for value in values {
                    match self.resolve_nbt_expr(value)? {
                        NbtValue::Long(long) => result.push(long),
                        other => {
                            self.error(
                                codes::INVALID_ARGUMENT,
                                "type",
                                value.span(),
                                format!(
                                    "NBT long array elements must be long literals, found {}",
                                    other.kind().name()
                                ),
                            );
                            return None;
                        }
                    }
                }
                Some(NbtValue::LongArray(result))
            }
            NbtExpr::List { values, .. } => {
                let mut result = Vec::with_capacity(values.len());
                let mut expected_kind: Option<NbtKind> = None;
                for value in values {
                    let resolved = self.resolve_nbt_expr(value)?;
                    let kind = resolved.kind();
                    if let Some(expected) = expected_kind
                        && expected != kind
                    {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            value.span(),
                            format!(
                                "NBT list elements must use one tag type; found {} and {}",
                                expected.name(),
                                kind.name()
                            ),
                        );
                        return None;
                    }
                    expected_kind = Some(kind);
                    result.push(resolved);
                }
                Some(NbtValue::List(result))
            }
            NbtExpr::Compound { entries, .. } => {
                let mut seen = BTreeSet::new();
                let mut result = Vec::with_capacity(entries.len());
                for entry in entries {
                    if !seen.insert(entry.key.clone()) {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            entry.key_span,
                            format!("duplicate NBT compound key `{}`", entry.key),
                        );
                        return None;
                    }
                    let value = self.resolve_nbt_expr(&entry.value)?;
                    result.push((entry.key.clone(), value));
                }
                Some(NbtValue::Compound(result))
            }
            NbtExpr::Reference(path) => self.resolve_nbt_reference(path),
        }
    }

    fn resolve_nbt_reference(&mut self, path: &Path) -> Option<NbtValue> {
        if path.segments.len() != 1 {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                path.span,
                "qualified NBT constants are not supported; use a single constant name",
            );
            return None;
        }
        let name = path.segments[0].text.as_str();
        if let Some(value) = self.local_nbt.get(name) {
            return Some(value.clone());
        }
        if self.top_nbt.contains_key(name) {
            return self.resolve_top_nbt(name, path.span);
        }
        if self.local_constants.contains_key(name) || self.top_constants.contains_key(name) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                path.span,
                format!("integer constant `{name}` cannot be used as NBT"),
            );
            return None;
        }
        if self.local_selectors.contains_key(name) || self.top_selectors.contains_key(name) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                path.span,
                format!("selector constant `{name}` cannot be used as NBT"),
            );
            return None;
        }
        if self.local_texts.contains_key(name) || self.top_texts.contains_key(name) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                path.span,
                format!("compile-time text `{name}` cannot be used as NBT"),
            );
            return None;
        }
        self.error(
            codes::UNKNOWN_NAME,
            "name",
            path.span,
            format!("unknown NBT constant `{name}`"),
        );
        None
    }

    fn block_nbt_predicate(&mut self, nbt: &NbtExpr, span: Span) -> Option<usize> {
        let value = self.resolve_nbt_expr(nbt)?;
        if !matches!(&value, NbtValue::Compound(_)) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                "block_nbt_matches expects a compound NBT pattern",
            );
            return None;
        }
        let condition = serde_json::json!({
            "condition": "minecraft:location_check",
            "predicate": {
                "block": {
                    "nbt": value.to_snbt()
                }
            }
        })
        .to_string();
        self.register_predicate(condition, span)
    }

    fn check_await_statement(&mut self, statement: &AwaitStmt) {
        let ValueExpr::Int(expression) = &statement.value else {
            self.error(
                codes::INVALID_AWAIT,
                "type",
                statement.span,
                "expected an `await` expression",
            );
            return;
        };
        let IntExpr::Await { value, span } = expression else {
            self.error(
                codes::INVALID_AWAIT,
                "type",
                statement.span,
                "expected an `await` expression",
            );
            return;
        };
        let _ = self.analyze_await_expression(value, *span, false);
    }

    fn check_spawn_statement(&mut self, statement: &SpawnStmt) {
        let IntExpr::Spawn {
            callee,
            type_args,
            method_type_args,
            args,
            associated,
            span,
        } = &statement.value
        else {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "expected a `spawn` expression",
            );
            return;
        };
        let _ = self.analyze_spawn_expression(
            callee,
            type_args,
            method_type_args,
            args,
            *associated,
            *span,
        );
    }

    #[allow(clippy::option_option, clippy::too_many_lines)]
    fn analyze_await_expression(
        &mut self,
        expression: &IntExpr,
        span: Span,
        want_value: bool,
    ) -> Option<Option<(AnalyzedValueExpr, CheckedType)>> {
        if self.in_execute_block {
            self.error(
                codes::INVALID_AWAIT,
                "type",
                span,
                "`await` cannot be used inside an execute block",
            );
            return None;
        }
        if self.in_while_condition {
            self.error(
                codes::INVALID_AWAIT,
                "type",
                span,
                "`await` is not allowed in a `while` condition",
            );
            return None;
        }
        if !self.current_function_is_async {
            self.error(
                codes::INVALID_AWAIT,
                "type",
                span,
                "`await` is only allowed in an `async fn`",
            );
            return None;
        }
        if !self.template_stack.is_empty() {
            self.error(
                codes::INVALID_AWAIT,
                "type",
                span,
                "template functions cannot contain `await`",
            );
            return None;
        }
        if let IntExpr::Call {
            callee,
            type_args,
            args,
            span: call_span,
        } = expression
            && let Some(builtin) = self.lookup_await_builtin(callee)
        {
            if !type_args.is_empty() {
                self.error(
                    codes::INVALID_CALL,
                    "type",
                    callee.span,
                    format!("`{}` does not take type arguments", callee.joined()),
                );
                return None;
            }
            return match builtin {
                Builtin::Wait => self.analyze_wait_primitive(args, span, want_value),
                Builtin::WaitUntil => self.analyze_wait_until_primitive(args, span, want_value),
                _ => {
                    self.error(
                        codes::INVALID_AWAIT,
                        "type",
                        *call_span,
                        format!(
                            "`{}` is not a waiting primitive or async function",
                            callee.joined()
                        ),
                    );
                    None
                }
            };
        }
        match expression {
            IntExpr::Call { .. } | IntExpr::AssociatedCall { .. } => {
                let call = self.resolve_awaited_call(expression, span)?;
                self.analyze_await_resolved_call(call, span, want_value)
            }
            IntExpr::MethodCall {
                receiver,
                method,
                type_args,
                args,
                span: method_span,
            } => {
                let (receiver_value, receiver_type) =
                    self.analyze_value_int_expr(receiver, None)?;
                if matches!(receiver_type, CheckedType::Array(_)) {
                    if !type_args.is_empty() {
                        self.error(
                            codes::INVALID_CALL,
                            "type",
                            method.span,
                            "array methods do not take type arguments",
                        );
                        return None;
                    }
                    let (_, ty) = self.analyze_array_method_value(
                        receiver_value,
                        receiver_type,
                        method,
                        args,
                    )?;
                    self.error(
                        codes::INVALID_AWAIT,
                        "type",
                        span,
                        format!(
                            "`await` requires an async function call or a `Task<T>` handle, found `{}`",
                            ty.display()
                        ),
                    );
                    return None;
                }
                if matches!(receiver_type, CheckedType::Task(_)) {
                    self.report_missing_method(&receiver_type, method);
                    return None;
                }
                let call_args = Self::value_args_to_call_args(args);
                let call = self.resolve_user_method_call(
                    receiver_value,
                    &receiver_type,
                    method,
                    type_args,
                    &call_args,
                    *method_span,
                    None,
                )?;
                self.analyze_await_resolved_call(call, span, want_value)
            }
            _ => {
                let (value, ty) = self.analyze_scalar_expr(expression)?;
                if !matches!(ty, CheckedType::Task(_)) {
                    self.error(
                        codes::INVALID_AWAIT,
                        "type",
                        span,
                        format!(
                            "`await` requires an async function call or a `Task<T>` handle, found `{}`",
                            ty.display()
                        ),
                    );
                    return None;
                }
                self.analyze_await_task(value, &ty, span, want_value)
            }
        }
    }

    fn resolve_awaited_call(&mut self, expression: &IntExpr, span: Span) -> Option<ResolvedCall> {
        match expression {
            IntExpr::Call {
                callee,
                type_args,
                args,
                span: call_span,
            } => {
                if callee.segments.len() != 1 {
                    if !self.is_value_path_prefix(&callee.segments) {
                        if callee
                            .segments
                            .first()
                            .is_some_and(|first| first.text == "self")
                        {
                            self.error(
                                codes::UNKNOWN_VARIABLE,
                                "name",
                                callee.span,
                                "`self` is only available in methods with a `self` receiver",
                            );
                        } else {
                            self.report_unresolved_call(callee);
                        }
                        return None;
                    }
                    return self
                        .resolve_method_path_call(callee, type_args, args, *call_span, None);
                }
                let name = callee.segments[0].text.clone();
                let source_name = source_function_name_from_group(&name);
                if source_name == "main" {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        callee.span,
                        "`main` cannot be called as an expression",
                    );
                    return None;
                }
                if !self.overload_groups.contains_key(&name) && !self.signatures.contains_key(&name)
                {
                    self.report_unresolved_call(callee);
                    return None;
                }
                self.resolve_top_level_call(&name, type_args, args, *call_span, None)
            }
            IntExpr::AssociatedCall {
                type_path,
                type_args,
                method_type_args,
                name,
                args,
                span: call_span,
            } => self.resolve_associated_call(
                type_path,
                name,
                type_args,
                method_type_args,
                args,
                *call_span,
                None,
            ),
            _ => {
                let _ = span;
                None
            }
        }
    }

    #[allow(clippy::option_option)]
    fn analyze_await_resolved_call(
        &mut self,
        call: ResolvedCall,
        span: Span,
        want_value: bool,
    ) -> Option<Option<(AnalyzedValueExpr, CheckedType)>> {
        if self.call_is_async(&call.function) {
            let result = if want_value {
                let Some(result_ty) = call.return_type.clone() else {
                    self.error(
                        codes::INVALID_AWAIT,
                        "type",
                        span,
                        "an async function returning Void cannot be awaited as a value",
                    );
                    return None;
                };
                let slot = self.next_local;
                self.next_local += 1;
                self.local_types.insert(slot, result_ty.clone());
                Some(AnalyzedAwaitResult {
                    slot,
                    ty: result_ty,
                })
            } else {
                None
            };
            self.await_prelude.push(AnalyzedStmt::AwaitCall {
                function: call.function,
                namespace: call.namespace,
                public_name: call.public_name,
                arguments: call.arguments,
                result: result.clone(),
                span,
            });
            return Some(
                result.map(|result| (value_from_slot(result.slot, &result.ty), result.ty)),
            );
        }
        let Some(return_type) = call.return_type.clone() else {
            self.error(
                codes::INVALID_AWAIT,
                "type",
                span,
                "`await` requires an async function call or a `Task<T>` handle",
            );
            return None;
        };
        if !matches!(return_type, CheckedType::Task(_)) {
            self.error(
                codes::INVALID_AWAIT,
                "type",
                span,
                "`await` requires an async function call or a `Task<T>` handle",
            );
            return None;
        }
        let value = call_value_expression(
            call.function,
            call.namespace,
            call.public_name,
            call.arguments,
            &return_type,
            span,
        );
        let AnalyzedValueExpr::Scalar(task) = value else {
            return None;
        };
        self.analyze_await_task(task, &return_type, span, want_value)
    }

    #[allow(clippy::option_option)]
    fn analyze_await_task(
        &mut self,
        task: AnalyzedIntExpr,
        ty: &CheckedType,
        span: Span,
        want_value: bool,
    ) -> Option<Option<(AnalyzedValueExpr, CheckedType)>> {
        let result = if want_value {
            let Some(result_ty) = ty.task_result().cloned() else {
                self.error(
                    codes::INVALID_AWAIT,
                    "type",
                    span,
                    "a task returning Void cannot be awaited as a value",
                );
                return None;
            };
            let slot = self.next_local;
            self.next_local += 1;
            self.local_types.insert(slot, result_ty.clone());
            Some(AnalyzedAwaitResult {
                slot,
                ty: result_ty,
            })
        } else {
            None
        };
        self.await_prelude.push(AnalyzedStmt::AwaitTask {
            task,
            result: result.clone(),
            span,
        });
        Some(result.map(|result| (value_from_slot(result.slot, &result.ty), result.ty)))
    }

    #[allow(clippy::option_option)]
    fn analyze_wait_primitive(
        &mut self,
        args: &[CallArg],
        span: Span,
        want_value: bool,
    ) -> Option<Option<(AnalyzedValueExpr, CheckedType)>> {
        if args.len() != 1 {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "`wait` expects one compile-time `Int` tick count, found {} argument(s)",
                    args.len()
                ),
            );
            return None;
        }
        let CallArgValue::Int(ticks_expression) = &args[0].value else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                args[0].span,
                "`wait` expects a compile-time `Int` tick count",
            );
            return None;
        };
        let value = self.evaluate(ticks_expression)?;
        if !(1..=1_000_000).contains(&value) {
            self.error(
                codes::WAIT_RANGE,
                "const",
                args[0].span,
                "wait ticks must be an integer from 1 through 1,000,000",
            );
            return None;
        }
        if want_value {
            self.error(
                codes::INVALID_AWAIT,
                "type",
                span,
                "`wait` does not produce a value",
            );
            return None;
        }
        self.await_prelude.push(AnalyzedStmt::Wait {
            ticks: u32::try_from(value).unwrap_or(1),
            span,
        });
        Some(None)
    }

    #[allow(clippy::option_option)]
    fn analyze_wait_until_primitive(
        &mut self,
        args: &[CallArg],
        span: Span,
        want_value: bool,
    ) -> Option<Option<(AnalyzedValueExpr, CheckedType)>> {
        if args.len() != 1 {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "`wait_until` expects one runtime `Bool` condition, found {} argument(s)",
                    args.len()
                ),
            );
            return None;
        }
        let condition = match &args[0].value {
            CallArgValue::Bool(condition) => self.analyze_condition(condition)?,
            CallArgValue::Int(expression) => {
                let (value, ty) = self.analyze_scalar_expr(expression)?;
                if ty != CheckedType::Bool {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        args[0].span,
                        format!(
                            "`wait_until` condition must be a `Bool` expression, found `{}`",
                            ty.display()
                        ),
                    );
                    return None;
                }
                condition_from_bool_value(value)
            }
            _ => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    args[0].span,
                    "`wait_until` expects a runtime `Bool` condition",
                );
                return None;
            }
        };
        if want_value {
            self.error(
                codes::INVALID_AWAIT,
                "type",
                span,
                "`wait_until` does not produce a value",
            );
            return None;
        }
        self.await_prelude
            .push(AnalyzedStmt::WaitUntil { condition, span });
        Some(None)
    }

    fn analyze_spawn_expression(
        &mut self,
        callee: &Path,
        type_args: &[TypeRef],
        method_type_args: &[TypeRef],
        args: &[CallArg],
        associated: bool,
        span: Span,
    ) -> Option<(AnalyzedIntExpr, CheckedType)> {
        if self.in_execute_block {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                "`spawn` cannot be used inside an execute block",
            );
            return None;
        }
        if self.in_while_condition {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                "`spawn` is not allowed in a `while` condition",
            );
            return None;
        }
        if !self.template_stack.is_empty() {
            self.error(
                codes::UNSUPPORTED,
                "type",
                span,
                "template functions cannot contain `spawn`",
            );
            return None;
        }
        let call =
            self.resolve_spawn_call(callee, type_args, method_type_args, args, associated, span)?;
        if !self.call_is_async(&call.function) {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                "`spawn` requires an async function",
            );
            return None;
        }
        let slot = self.next_local;
        self.next_local += 1;
        let return_type = call.return_type;
        let task_type = CheckedType::Task(return_type.clone().map(Box::new));
        self.local_types.insert(slot, task_type.clone());
        self.await_prelude.push(AnalyzedStmt::Spawn {
            slot,
            function: call.function,
            namespace: call.namespace,
            public_name: call.public_name,
            arguments: call.arguments,
            return_type,
            span,
        });
        Some((AnalyzedIntExpr::Local(slot), task_type))
    }

    fn resolve_spawn_call(
        &mut self,
        callee: &Path,
        type_args: &[TypeRef],
        method_type_args: &[TypeRef],
        args: &[CallArg],
        associated: bool,
        span: Span,
    ) -> Option<ResolvedCall> {
        if associated {
            let (name, type_segments) = callee.segments.split_last()?;
            if type_segments.is_empty() {
                self.report_unresolved_call(callee);
                return None;
            }
            let type_span = type_segments
                .first()
                .zip(type_segments.last())
                .map_or(callee.span, |(first, last)| first.span.join(last.span));
            let type_path = Path {
                segments: type_segments.to_vec(),
                span: type_span,
            };
            return self.resolve_associated_call(
                &type_path,
                name,
                type_args,
                method_type_args,
                args,
                span,
                None,
            );
        }
        if callee.segments.len() != 1 {
            if !self.is_value_path_prefix(&callee.segments) {
                if callee
                    .segments
                    .first()
                    .is_some_and(|first| first.text == "self")
                {
                    self.error(
                        codes::UNKNOWN_VARIABLE,
                        "name",
                        callee.span,
                        "`self` is only available in methods with a `self` receiver",
                    );
                } else {
                    self.report_unresolved_call(callee);
                }
                return None;
            }
            return self.resolve_method_path_call(callee, type_args, args, span, None);
        }
        let name = callee.segments[0].text.clone();
        let source_name = source_function_name_from_group(&name);
        if source_name == "main" {
            self.error(
                codes::INVALID_CALL,
                "type",
                callee.span,
                "`main` cannot be spawned",
            );
            return None;
        }
        if !self.overload_groups.contains_key(&name) && !self.signatures.contains_key(&name) {
            self.report_unresolved_call(callee);
            return None;
        }
        self.resolve_top_level_call(&name, type_args, args, span, None)
    }

    fn call_is_async(&self, function: &str) -> bool {
        self.signatures
            .get(function)
            .is_some_and(|signature| signature.is_async)
    }

    fn ensure_sync_call(&mut self, function: &str, span: Span) -> bool {
        if !self.call_is_async(function) {
            return true;
        }
        let message = if self.in_execute_block {
            "async functions cannot be called inside an execute block"
        } else {
            "async functions must be awaited or started with `spawn`"
        };
        self.error(codes::INVALID_AWAIT, "type", span, message);
        false
    }

    fn type_contains_task(&self, ty: &CheckedType) -> bool {
        let mut visited = BTreeSet::new();
        self.type_contains_task_with(ty, &mut visited)
    }

    fn type_contains_task_with(&self, ty: &CheckedType, visited: &mut BTreeSet<String>) -> bool {
        match ty {
            CheckedType::Task(_) => true,
            CheckedType::Array(inner) => self.type_contains_task_with(inner, visited),
            CheckedType::Struct(name) => {
                if !visited.insert(name.clone()) {
                    return false;
                }
                self.structs.get(name).is_some_and(|info| {
                    info.fields
                        .iter()
                        .any(|field| self.type_contains_task_with(&field.ty, visited))
                })
            }
            CheckedType::Int | CheckedType::Bool | CheckedType::Enum(_) => false,
        }
    }

    #[allow(clippy::too_many_lines)]
    fn check_call(
        &mut self,
        statement: &CallStmt,
        caller: &str,
        declared: &BTreeMap<String, bool>,
    ) -> Option<AnalyzedStmt> {
        if !statement.associated
            && statement.callee.segments.len() >= 2
            && statement
                .callee
                .segments
                .last()
                .is_some_and(|segment| segment.text == "cancel")
            && self.is_value_path_prefix(&statement.callee.segments)
        {
            let receiver_segments =
                &statement.callee.segments[..statement.callee.segments.len() - 1];
            let receiver_span = receiver_segments
                .first()
                .zip(receiver_segments.last())
                .map_or(statement.callee.span, |(first, last)| {
                    first.span.join(last.span)
                });
            let receiver = IntExpr::Constant(Path {
                segments: receiver_segments.to_vec(),
                span: receiver_span,
            });
            let (value, ty) = self.analyze_value_int_expr(&receiver, None)?;
            if matches!(ty, CheckedType::Task(_)) {
                if !statement.type_args.is_empty() || !statement.method_type_args.is_empty() {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        statement.callee.span,
                        "`cancel()` does not take type arguments",
                    );
                    return None;
                }
                if !statement.args.is_empty() {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        statement.span,
                        "`cancel()` expects no arguments",
                    );
                    return None;
                }
                let AnalyzedValueExpr::Scalar(task) = value else {
                    return None;
                };
                return Some(AnalyzedStmt::TaskCancel {
                    task,
                    span: statement.span,
                });
            }
        }
        if statement.associated {
            let (name, type_segments) = statement.callee.segments.split_last()?;
            if type_segments.is_empty() {
                self.report_unresolved_call(&statement.callee);
                return None;
            }
            let type_span = type_segments
                .first()
                .zip(type_segments.last())
                .map_or(statement.callee.span, |(first, last)| {
                    first.span.join(last.span)
                });
            let type_path = Path {
                segments: type_segments.to_vec(),
                span: type_span,
            };
            let call = self.resolve_associated_call(
                &type_path,
                name,
                &statement.type_args,
                &statement.method_type_args,
                &statement.args,
                statement.span,
                None,
            )?;
            if !self.ensure_sync_call(&call.function, statement.span) {
                return None;
            }
            return Some(AnalyzedStmt::Call {
                function: call.function,
                namespace: call.namespace,
                public_name: call.public_name,
                arguments: call.arguments,
                span: statement.span,
            });
        }
        if !statement.type_args.is_empty()
            && (self.private_intrinsic(&statement.callee).is_some()
                || (statement.callee.segments.len() == 1
                    && commands::wrapper_root(&statement.callee.segments[0].text).is_some())
                || self.anchor_builtin(&statement.callee).is_some()
                || self.lookup_builtin(&statement.callee).is_some())
        {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.callee.span,
                format!(
                    "`{}` does not take type arguments",
                    statement.callee.joined()
                ),
            );
            return None;
        }
        if let Some(builtin) = self.private_intrinsic(&statement.callee) {
            return self.check_builtin_call(statement, builtin);
        }
        if statement.callee.segments.len() == 1
            && commands::wrapper_root(&statement.callee.segments[0].text).is_some()
        {
            return self.check_minecraft_command(statement);
        }
        if let Some(anchor_builtin) = self.anchor_builtin(&statement.callee) {
            return match anchor_builtin {
                AnchorBuiltin::Spawn => {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        statement.span,
                        "`anchor.spawn` must be used as the initializer of `let`",
                    );
                    None
                }
                AnchorBuiltin::Destroy => self.check_anchor_destroy(statement),
            };
        }
        if let Some(builtin) = self.lookup_builtin(&statement.callee) {
            return self.check_builtin_call(statement, builtin);
        }
        if statement.callee.segments.len() == 1 {
            let target = &statement.callee.segments[0];
            if declared.contains_key(&target.text) {
                let source_name = source_function_name_from_group(&target.text);
                if source_name == "main" && caller != "main" {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        statement.callee.span,
                        "`main` cannot be called from another function",
                    );
                    return None;
                }
                let call = self.resolve_top_level_call(
                    &target.text,
                    &statement.type_args,
                    &statement.args,
                    statement.span,
                    None,
                )?;
                if !self.ensure_sync_call(&call.function, statement.span) {
                    return None;
                }
                return Some(AnalyzedStmt::Call {
                    function: call.function,
                    namespace: call.namespace,
                    public_name: call.public_name,
                    arguments: call.arguments,
                    span: statement.span,
                });
            }
        }
        if statement.callee.segments.len() >= 2
            && self.is_value_path_prefix(&statement.callee.segments)
        {
            let call = self.resolve_method_path_call(
                &statement.callee,
                &statement.type_args,
                &statement.args,
                statement.span,
                None,
            )?;
            if !self.ensure_sync_call(&call.function, statement.span) {
                return None;
            }
            return Some(AnalyzedStmt::Call {
                function: call.function,
                namespace: call.namespace,
                public_name: call.public_name,
                arguments: call.arguments,
                span: statement.span,
            });
        }
        if statement.callee.segments.len() >= 2
            && statement
                .callee
                .segments
                .first()
                .is_some_and(|segment| segment.text == "self")
        {
            self.error(
                codes::UNKNOWN_VARIABLE,
                "name",
                statement.callee.span,
                "`self` is only available in methods with a `self` receiver",
            );
            return None;
        }
        self.report_unresolved_call(&statement.callee);
        None
    }

    #[allow(clippy::too_many_lines)]
    fn instantiate_template(
        &mut self,
        name: &str,
        signature: &FunctionSignature,
        args: &[CallArg],
        span: Span,
    ) -> Option<TemplateCall> {
        let Some(template) = self.templates.get(name).cloned() else {
            self.error(
                codes::UNKNOWN_CALL,
                "name",
                span,
                format!("template `{name}` is not available"),
            );
            return None;
        };
        if self.invalid_templates.contains(name) {
            return None;
        }
        if args.len() != signature.parameter_types.len() {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "template `{name}` expects {} argument(s), found {}",
                    signature.parameter_types.len(),
                    args.len()
                ),
            );
            return None;
        }
        let diagnostics_before = self.diagnostics.len();
        let mut values = Vec::with_capacity(args.len());
        let mut bindings = Vec::with_capacity(args.len());
        for (index, (parameter_type, argument)) in
            signature.parameter_types.iter().zip(args).enumerate()
        {
            let parameter_name = template
                .params
                .get(index)
                .map_or("?", |parameter| parameter.name.text.as_str());
            let value = match parameter_type {
                SignatureParameter::Runtime(ty) => {
                    let value = self.analyze_call_argument(argument, ty, name, index)?;
                    TemplateArgument::RuntimeValue {
                        value,
                        ty: ty.clone(),
                    }
                }
                SignatureParameter::ConstInt => {
                    let CallArgValue::Int(expression) = &argument.value else {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            argument.span,
                            format!(
                                "template `{name}` parameter `{parameter_name}` expects a compile-time Int argument"
                            ),
                        );
                        return None;
                    };
                    TemplateArgument::ConstInt(self.evaluate(expression)?)
                }
                SignatureParameter::Selector => TemplateArgument::Selector(
                    self.resolve_template_selector(name, parameter_name, argument)?,
                ),
                SignatureParameter::Text => TemplateArgument::Text(self.resolve_template_text(
                    name,
                    parameter_name,
                    argument,
                )?),
            };
            values.push(value);
            bindings.push(TemplateBinding {
                span: argument.span,
                literal_text: matches!(&argument.value, CallArgValue::Text(_)),
            });
        }
        if self.template_stack.iter().any(|active| active == name) {
            self.error(
                codes::RECURSION,
                "type",
                span,
                format!("recursive template call to `{name}`"),
            );
            return None;
        }

        let specialization = format!(
            "{TEMPLATE_FUNCTION_PREFIX}{}",
            self.next_template_specialization
        );
        self.next_template_specialization += 1;
        let declared = self.declared_functions.clone();
        let saved_imports = self.imports.clone();
        let template_imports = self.declaration_imports.as_ref().map(|imports| {
            let template_key = overload_base_name(name);
            imports
                .template_imports
                .get(template_key)
                .or_else(|| imports.function_imports.get(template_key))
                .cloned()
                .unwrap_or_default()
        });
        if let Some(template_imports) = template_imports {
            self.imports = template_imports;
        }
        let saved_variables = std::mem::take(&mut self.variables);
        let saved_constants = std::mem::take(&mut self.local_constants);
        let saved_texts = std::mem::take(&mut self.local_texts);
        let saved_selectors = std::mem::take(&mut self.local_selectors);
        let saved_nbt = std::mem::take(&mut self.local_nbt);
        let saved_template_bindings = std::mem::take(&mut self.template_bindings);
        let saved_anchors = std::mem::take(&mut self.anchors);
        let saved_next_local = self.next_local;
        let saved_local_types = std::mem::take(&mut self.local_types);
        let saved_next_anchor = self.next_anchor;
        let saved_current_function = std::mem::take(&mut self.current_function);
        let saved_definition_namespace = std::mem::take(&mut self.definition_namespace);
        let specialization_namespace = self.namespace.clone();
        let saved_return_type = self.return_type.clone();
        let saved_control_depth = self.control_depth;
        let saved_in_execute_block = self.in_execute_block;
        let saved_current_function_is_async = self.current_function_is_async;
        let saved_in_while_condition = self.in_while_condition;
        let saved_await_prelude = std::mem::take(&mut self.await_prelude);
        let saved_hook_self_available = self.hook_self_available;
        let saved_hook_entity_bindings = std::mem::take(&mut self.hook_entity_bindings);

        self.next_local = 0;
        self.next_anchor = 0;
        self.current_function.clone_from(&specialization);
        self.definition_namespace.clone_from(&signature.namespace);
        self.return_type.clone_from(&signature.return_type);
        self.control_depth = 0;
        self.in_execute_block = false;
        self.current_function_is_async = false;
        self.in_while_condition = false;
        self.hook_self_available = false;
        self.template_stack.push(name.to_owned());

        let mut runtime_arguments = Vec::new();
        let mut runtime_argument_types = Vec::new();
        let mut binding_failed = false;
        for (parameter, (value, binding)) in
            template.params.iter().zip(values.into_iter().zip(bindings))
        {
            let parameter_name = parameter.name.text.as_str();
            if !self.validate_variable_name(&parameter.name) {
                binding_failed = true;
                continue;
            }
            if self.variables.contains_key(parameter_name)
                || self.anchors.contains_key(parameter_name)
                || self.local_constants.contains_key(parameter_name)
                || self.local_texts.contains_key(parameter_name)
                || self.local_selectors.contains_key(parameter_name)
                || self.local_nbt.contains_key(parameter_name)
                || self.top_constants.contains_key(parameter_name)
                || self.top_texts.contains_key(parameter_name)
                || self.top_selectors.contains_key(parameter_name)
                || self.top_nbt.contains_key(parameter_name)
                || self.declared_functions.contains_key(parameter_name)
            {
                self.error(
                    codes::DUPLICATE_VARIABLE,
                    "name",
                    parameter.name.span,
                    format!(
                        "template parameter `{parameter_name}` conflicts with an existing declaration"
                    ),
                );
                binding_failed = true;
                continue;
            }
            match value {
                TemplateArgument::RuntimeValue {
                    value: argument,
                    ty,
                } => {
                    let slot = self.next_local;
                    self.next_local += 1;
                    self.local_types.insert(slot, ty.clone());
                    self.variables.insert(
                        parameter_name.to_owned(),
                        LocalVariable {
                            slot,
                            ty: ty.clone(),
                        },
                    );
                    runtime_arguments.push(argument);
                    runtime_argument_types.push(ty);
                }
                TemplateArgument::ConstInt(value) => {
                    self.local_constants.insert(
                        parameter_name.to_owned(),
                        ConstValue::scalar(value, CheckedType::Int),
                    );
                }
                TemplateArgument::Selector(value) => {
                    self.local_selectors
                        .insert(parameter_name.to_owned(), value);
                }
                TemplateArgument::Text(value) => {
                    self.local_texts.insert(parameter_name.to_owned(), value);
                }
            }
            self.template_bindings
                .insert(parameter_name.to_owned(), binding);
        }
        let statements = self.check_statements(&template.body.statements, &declared);
        if signature.return_type.is_some() && !statements_always_return(&statements) {
            self.error(
                codes::MISSING_RETURN,
                "type",
                template.name.span,
                format!("function `{name}` must return a value on every path"),
            );
        }
        let local_count = self.next_local;
        let local_types = self.collect_local_types();
        let anchor_count = self.next_anchor;
        let failed = binding_failed || self.diagnostics.len() != diagnostics_before;
        let generated = if failed {
            None
        } else {
            Some(AnalyzedFunction {
                name: specialization.clone(),
                namespace: specialization_namespace.clone(),
                public_name: None,
                public: false,
                is_async: false,
                statements,
                local_count,
                parameter_count: u32::try_from(runtime_arguments.len()).unwrap_or(u32::MAX),
                parameter_types: runtime_argument_types,
                local_types,
                anchor_count,
                return_type: signature.return_type.clone(),
                span: template.span,
            })
        };

        self.variables = saved_variables;
        self.local_constants = saved_constants;
        self.local_texts = saved_texts;
        self.local_selectors = saved_selectors;
        self.local_nbt = saved_nbt;
        self.template_bindings = saved_template_bindings;
        self.anchors = saved_anchors;
        self.next_local = saved_next_local;
        self.local_types = saved_local_types;
        self.next_anchor = saved_next_anchor;
        self.current_function = saved_current_function;
        self.definition_namespace = saved_definition_namespace;
        self.return_type = saved_return_type;
        self.control_depth = saved_control_depth;
        self.in_execute_block = saved_in_execute_block;
        self.current_function_is_async = saved_current_function_is_async;
        self.in_while_condition = saved_in_while_condition;
        self.await_prelude = saved_await_prelude;
        self.hook_self_available = saved_hook_self_available;
        self.hook_entity_bindings = saved_hook_entity_bindings;
        self.imports = saved_imports;
        self.template_stack.pop();

        let generated = generated?;
        self.generated_functions.push(generated);
        Some(TemplateCall {
            function: specialization,
            namespace: specialization_namespace,
            public_name: None,
            arguments: runtime_arguments,
        })
    }

    fn resolve_template_selector(
        &mut self,
        template: &str,
        parameter: &str,
        argument: &CallArg,
    ) -> Option<String> {
        match &argument.value {
            CallArgValue::Selector(selector) => Some(selector.clone()),
            CallArgValue::Select(select) => {
                self.resolve_selector(&SelectorValue::Select(Box::new(select.clone())))
            }
            CallArgValue::SelfValue if self.in_execute_block || self.hook_self_available => {
                Some("@s".to_owned())
            }
            CallArgValue::SelfValue => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    "`self` is only available inside execute blocks or event hooks with a primary entity",
                );
                None
            }
            CallArgValue::Int(IntExpr::Constant(path)) if path.segments.len() == 1 => {
                self.resolve_selector(&SelectorValue::Binding(path.segments[0].clone()))
            }
            _ => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    format!(
                        "template `{template}` parameter `{parameter}` expects a compile-time selector argument"
                    ),
                );
                None
            }
        }
    }

    fn resolve_template_text(
        &mut self,
        template: &str,
        parameter: &str,
        argument: &CallArg,
    ) -> Option<String> {
        match &argument.value {
            CallArgValue::Text(text) => Some(text.clone()),
            CallArgValue::TextExpr(expression) => self.evaluate_text_expr(expression),
            CallArgValue::Int(IntExpr::Constant(path)) if path.segments.len() == 1 => {
                let name = path.segments[0].text.as_str();
                if let Some(text) = self.local_texts.get(name) {
                    return Some(text.clone());
                }
                if self.top_texts.contains_key(name) {
                    return self.resolve_top_text(name, path.span);
                }
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    format!(
                        "template `{template}` parameter `{parameter}` expects a compile-time text argument"
                    ),
                );
                None
            }
            _ => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    format!(
                        "template `{template}` parameter `{parameter}` expects a compile-time text argument"
                    ),
                );
                None
            }
        }
    }

    fn check_minecraft_command(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        let name = &statement.callee.segments[0].text;
        let root = commands::wrapper_root(name).unwrap_or_default();
        if !commands::is_data_pack_command(&self.profile.commands, root) {
            let unavailable = commands::is_unavailable_command(&self.profile.commands, root);
            let message = if unavailable {
                format!(
                    "Minecraft command wrapper `{name}` is not available in data-pack functions"
                )
            } else {
                format!("unknown Minecraft command wrapper `{name}`")
            };
            let note = if unavailable {
                format!(
                    "`/{root}` requires operator level 3 or higher, a server session, or a dedicated-server-only context"
                )
            } else {
                "use `mc_<command>` for a command supported by the selected backend, such as `mc_time` or `mc_give`".to_owned()
            };
            self.diagnostics.push(
                Diagnostic::error(codes::UNKNOWN_CALL, "name", statement.callee.span, message)
                    .with_note(note),
            );
            return None;
        }
        let mut command = root.to_owned();
        for argument in &statement.args {
            let rendered = self.render_minecraft_command_argument(argument)?;
            command.push(' ');
            command.push_str(&rendered);
        }
        match validate_minecraft_command(&command, self.profile.functions.macros) {
            Ok(command) => Some(AnalyzedStmt::VanillaCommand {
                command,
                span: statement.span,
            }),
            Err(message) => {
                self.error(codes::INVALID_ARGUMENT, "type", statement.span, message);
                None
            }
        }
    }

    fn render_minecraft_command_argument(&mut self, argument: &CallArg) -> Option<String> {
        match &argument.value {
            CallArgValue::Text(text) => self.render_minecraft_text_argument(text, argument.span),
            CallArgValue::TextExpr(expression) => {
                let text = self.evaluate_text_expr(expression)?;
                self.render_minecraft_text_argument(&text, argument.span)
            }
            CallArgValue::Nbt(expression) => {
                let value = self.resolve_nbt_expr(expression)?;
                Some(value.to_snbt())
            }
            CallArgValue::Selector(selector) => Some(selector.clone()),
            CallArgValue::Select(select) => {
                self.resolve_selector(&SelectorValue::Select(Box::new(select.clone())))
            }
            CallArgValue::SelfValue if self.in_execute_block || self.hook_self_available => {
                Some("@s".to_owned())
            }
            CallArgValue::SelfValue => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    "`self` is only available inside execute blocks or event hooks with a primary entity",
                );
                None
            }
            CallArgValue::Int(expression) => {
                if let IntExpr::Constant(path) = expression
                    && path.segments.len() == 1
                {
                    let name = path.segments[0].text.as_str();
                    if let Some(text) = self.local_texts.get(name).cloned() {
                        return self.render_minecraft_text_argument(&text, argument.span);
                    }
                    if self.top_texts.contains_key(name) {
                        let text = self.resolve_top_text(name, argument.span)?;
                        return self.render_minecraft_text_argument(&text, argument.span);
                    }
                    if let Some(value) = self.local_nbt.get(name).cloned() {
                        return Some(value.to_snbt());
                    }
                    if self.top_nbt.contains_key(name) {
                        let value = self.resolve_top_nbt(name, argument.span)?;
                        return Some(value.to_snbt());
                    }
                    if self.hook_entity_bindings.contains(name) {
                        return Some("@s".to_owned());
                    }
                    if let Some(selector) = self.local_selectors.get(name) {
                        return Some(selector.clone());
                    }
                    if let Some(selector) = self.top_selector_values.get(name) {
                        return Some(selector.clone());
                    }
                    if self.top_selectors.contains_key(name) {
                        return None;
                    }
                    if self.variables.contains_key(name) || self.anchors.contains_key(name) {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            argument.span,
                            format!(
                                "runtime local `{name}` cannot be embedded in a Minecraft command argument"
                            ),
                        );
                        return None;
                    }
                }
                if self.int_expr_has_runtime_value(expression) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        argument.span,
                        "Minecraft command arguments must be compile-time values and cannot contain runtime query expressions",
                    );
                    return None;
                }
                let value = self.evaluate(expression)?;
                Some(value.to_string())
            }
            CallArgValue::Bool(_) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    "Boolean expressions cannot be embedded in a Minecraft command argument",
                );
                None
            }
        }
    }

    fn render_minecraft_text_argument(&mut self, text: &str, span: Span) -> Option<String> {
        if text.is_empty() {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                "Minecraft command text arguments must not be empty",
            );
            return None;
        }
        Some(text.to_owned())
    }

    fn check_builtin_call(
        &mut self,
        statement: &CallStmt,
        builtin: Builtin,
    ) -> Option<AnalyzedStmt> {
        match builtin {
            Builtin::Wait => {
                self.error(
                    codes::INVALID_CALL,
                    "type",
                    statement.callee.span,
                    "`wait` must be used as `await wait(...)`",
                );
                None
            }
            Builtin::WaitUntil => {
                self.error(
                    codes::INVALID_CALL,
                    "type",
                    statement.callee.span,
                    "`wait_until` must be used as `await wait_until(...)`",
                );
                None
            }
            Builtin::Tellraw => self.check_tellraw(statement),
            Builtin::FillRelative => self.check_fill_relative(statement),
            Builtin::Translate => self.check_translate(statement),
            Builtin::Actionbar => self.check_actionbar(statement),
            Builtin::PlaySound => self.check_play_sound(statement),
            Builtin::SetLocationScore => self.check_set_location_score(statement),
            Builtin::SetEntityScore => self.check_set_entity_score(statement),
            Builtin::SetGlobalScore => self.check_set_global_score(statement),
        }
    }

    fn argument_span(&self, argument: &CallArg) -> Span {
        if self.definition_namespace == "std"
            && let CallArgValue::Int(IntExpr::Constant(path)) = &argument.value
            && path.segments.len() == 1
            && let Some(binding) = self.template_bindings.get(&path.segments[0].text)
        {
            return binding.span;
        }
        argument.span
    }

    fn literal_text_argument(&self, argument: &CallArg) -> Option<String> {
        match &argument.value {
            CallArgValue::Text(text) => Some(text.clone()),
            CallArgValue::Int(IntExpr::Constant(path))
                if self.definition_namespace == "std" && path.segments.len() == 1 =>
            {
                let name = &path.segments[0].text;
                let binding = self.template_bindings.get(name)?;
                if !binding.literal_text {
                    return None;
                }
                self.local_texts.get(name).cloned()
            }
            _ => None,
        }
    }

    fn check_anchor_destroy(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 1 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`anchor.destroy` expects one runtime anchor variable",
            );
            return None;
        }
        let CallArgValue::Int(IntExpr::Constant(path)) = &statement.args[0].value else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                statement.args[0].span,
                "the argument to `anchor.destroy` must be a runtime anchor variable",
            );
            return None;
        };
        if path.segments.len() != 1 {
            self.error(
                codes::UNKNOWN_VARIABLE,
                "name",
                path.span,
                "unknown runtime anchor",
            );
            return None;
        }
        let name = path.segments[0].text.as_str();
        let Some(slot) = self.anchors.get(name).copied() else {
            self.error(
                codes::UNKNOWN_VARIABLE,
                "name",
                path.span,
                format!("unknown runtime anchor `{name}`"),
            );
            return None;
        };
        Some(AnalyzedStmt::AnchorDestroy {
            slot,
            span: statement.span,
        })
    }

    fn check_tellraw(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 2 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`tellraw` expects two arguments: a selector and a string literal",
            );
            return None;
        }
        let selector = match &statement.args[0].value {
            CallArgValue::Selector(selector) => selector.clone(),
            CallArgValue::Select(select) => {
                self.resolve_selector(&SelectorValue::Select(Box::new(select.clone())))?
            }
            CallArgValue::SelfValue if self.in_execute_block || self.hook_self_available => {
                "@s".to_owned()
            }
            CallArgValue::Int(IntExpr::Constant(path)) if path.segments.len() == 1 => {
                self.resolve_selector(&SelectorValue::Binding(path.segments[0].clone()))?
            }
            CallArgValue::SelfValue => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    statement.args[0].span,
                    "`self` is only available inside execute blocks or event hooks with a primary entity",
                );
                return None;
            }
            CallArgValue::Text(_)
            | CallArgValue::TextExpr(_)
            | CallArgValue::Int(_)
            | CallArgValue::Bool(_)
            | CallArgValue::Nbt(_) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    statement.args[0].span,
                    "the first argument to `tellraw` must be a selector or a compile-time selector constant",
                );
                return None;
            }
        };
        let parts = match &statement.args[1].value {
            CallArgValue::Text(text) => vec![AnalyzedTextPart::Text(text.clone())],
            CallArgValue::TextExpr(expression) => self.analyze_tellraw_text_expr(expression)?,
            CallArgValue::Int(IntExpr::Constant(path))
                if path.segments.len() == 1
                    && self.local_texts.contains_key(&path.segments[0].text) =>
            {
                vec![AnalyzedTextPart::Text(
                    self.local_texts[&path.segments[0].text].clone(),
                )]
            }
            CallArgValue::Int(IntExpr::Constant(path))
                if path.segments.len() == 1
                    && self.top_texts.contains_key(&path.segments[0].text) =>
            {
                let text = self.resolve_top_text(&path.segments[0].text, path.span)?;
                vec![AnalyzedTextPart::Text(text)]
            }
            CallArgValue::Selector(_)
            | CallArgValue::Select(_)
            | CallArgValue::Int(_)
            | CallArgValue::Bool(_)
            | CallArgValue::Nbt(_)
            | CallArgValue::SelfValue => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    statement.args[1].span,
                    "the second argument to `tellraw` must be a string literal, a compile-time text value, or a text expression (runtime integers are allowed in tellraw output)",
                );
                return None;
            }
        };
        if parts
            .iter()
            .all(|part| matches!(part, AnalyzedTextPart::Text(_)))
        {
            let mut text = String::new();
            for part in parts {
                if let AnalyzedTextPart::Text(value) = part {
                    text.push_str(&value);
                }
            }
            return Some(AnalyzedStmt::Tellraw {
                selector,
                text,
                span: statement.span,
            });
        }
        Some(AnalyzedStmt::TellrawParts {
            selector,
            parts,
            span: statement.span,
        })
    }

    fn resolve_output_selector(&mut self, argument: &CallArg, channel: &str) -> Option<String> {
        match &argument.value {
            CallArgValue::Selector(selector) => Some(selector.clone()),
            CallArgValue::Select(select) => {
                self.resolve_selector(&SelectorValue::Select(Box::new(select.clone())))
            }
            CallArgValue::SelfValue if self.in_execute_block || self.hook_self_available => {
                Some("@s".to_owned())
            }
            CallArgValue::Int(IntExpr::Constant(path)) if path.segments.len() == 1 => {
                self.resolve_selector(&SelectorValue::Binding(path.segments[0].clone()))
            }
            CallArgValue::SelfValue => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    "`self` is only available inside execute blocks or event hooks with a primary entity",
                );
                None
            }
            CallArgValue::Text(_)
            | CallArgValue::TextExpr(_)
            | CallArgValue::Int(_)
            | CallArgValue::Bool(_)
            | CallArgValue::Nbt(_) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    format!(
                        "the first argument to `{channel}` must be a selector or a compile-time selector constant"
                    ),
                );
                None
            }
        }
    }

    fn analyze_output_text(
        &mut self,
        argument: &CallArg,
        channel: &str,
    ) -> Option<Vec<AnalyzedTextPart>> {
        match &argument.value {
            CallArgValue::Text(text) => Some(vec![AnalyzedTextPart::Text(text.clone())]),
            CallArgValue::TextExpr(expression) => self.analyze_tellraw_text_expr(expression),
            CallArgValue::Int(IntExpr::Constant(path))
                if path.segments.len() == 1
                    && self.local_texts.contains_key(&path.segments[0].text) =>
            {
                Some(vec![AnalyzedTextPart::Text(
                    self.local_texts[&path.segments[0].text].clone(),
                )])
            }
            CallArgValue::Int(IntExpr::Constant(path))
                if path.segments.len() == 1
                    && self.top_texts.contains_key(&path.segments[0].text) =>
            {
                let text = self.resolve_top_text(&path.segments[0].text, path.span)?;
                Some(vec![AnalyzedTextPart::Text(text)])
            }
            CallArgValue::Selector(_)
            | CallArgValue::Select(_)
            | CallArgValue::Int(_)
            | CallArgValue::Bool(_)
            | CallArgValue::Nbt(_)
            | CallArgValue::SelfValue => {
                self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        argument.span,
                        format!(
                            "the second argument to `{channel}` must be a string literal, a compile-time text value, or a text expression"
                        ),
                );
                None
            }
        }
    }

    fn check_actionbar(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 2 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`actionbar` expects two arguments: a selector and text",
            );
            return None;
        }
        let selector = self.resolve_output_selector(&statement.args[0], "actionbar")?;
        let parts = self.analyze_output_text(&statement.args[1], "actionbar")?;
        Some(AnalyzedStmt::Actionbar {
            selector,
            parts,
            span: statement.span,
        })
    }

    #[allow(clippy::too_many_lines)]
    fn check_play_sound(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 5 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`play_sound` expects a selector, sound id, source, volume, and pitch",
            );
            return None;
        }
        let selector = self.resolve_output_selector(&statement.args[0], "play_sound")?;
        let sound_span = self.argument_span(&statement.args[1]);
        let Some(sound) = self.literal_text_argument(&statement.args[1]) else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                sound_span,
                "the second argument to `play_sound` must be a sound id string",
            );
            return None;
        };
        if !is_valid_resource_location(&sound) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                sound_span,
                "sound id must be a lowercase `namespace:path` resource location",
            );
            return None;
        }
        let source_span = self.argument_span(&statement.args[2]);
        let Some(source) = self.literal_text_argument(&statement.args[2]) else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                source_span,
                "the third argument to `play_sound` must be a sound source string",
            );
            return None;
        };
        if !self
            .profile
            .vocabulary
            .sound_sources
            .contains(&source.as_str())
        {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                source_span,
                "sound source must be a vanilla sound category supported by the selected backend",
            );
            return None;
        }
        let CallArgValue::Int(volume_expression) = &statement.args[3].value else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                self.argument_span(&statement.args[3]),
                "the fourth argument to `play_sound` must be a compile-time integer volume",
            );
            return None;
        };
        let volume = self.evaluate(volume_expression)?;
        let CallArgValue::Int(pitch_expression) = &statement.args[4].value else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                self.argument_span(&statement.args[4]),
                "the fifth argument to `play_sound` must be a compile-time integer pitch",
            );
            return None;
        };
        let pitch = self.evaluate(pitch_expression)?;
        if !(0..=100).contains(&volume) {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                self.argument_span(&statement.args[3]),
                "sound volume must be an integer from 0 through 100",
            );
            return None;
        }
        if !(1..=100).contains(&pitch) {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                self.argument_span(&statement.args[4]),
                "sound pitch must be an integer from 1 through 100",
            );
            return None;
        }
        Some(AnalyzedStmt::PlaySound {
            selector,
            sound,
            source,
            volume,
            pitch,
            span: statement.span,
        })
    }

    fn check_set_location_score(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 2 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`set_location_score` expects a key and an integer value",
            );
            return None;
        }
        let key_span = self.argument_span(&statement.args[0]);
        let Some(key) = self.literal_text_argument(&statement.args[0]) else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                key_span,
                "the first argument to `set_location_score` must be a key string",
            );
            return None;
        };
        if !is_valid_state_key(&key) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                key_span,
                "the `set_location_score` key must contain only lowercase letters, digits, and `_`",
            );
            return None;
        }
        let CallArgValue::Int(expression) = &statement.args[1].value else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                self.argument_span(&statement.args[1]),
                "the second argument to `set_location_score` must be an integer expression",
            );
            return None;
        };
        let value = self.analyze_int_runtime_expr(expression)?;
        self.location_score_keys.insert(key.clone());
        Some(AnalyzedStmt::SetLocationScore {
            key,
            value,
            span: statement.span,
        })
    }

    fn check_set_entity_score(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 2 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`set_entity_score` expects a key and an integer value",
            );
            return None;
        }
        let key_span = self.argument_span(&statement.args[0]);
        let Some(key) = self.literal_text_argument(&statement.args[0]) else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                key_span,
                "the first argument to `set_entity_score` must be a key string",
            );
            return None;
        };
        if !is_valid_state_key(&key) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                key_span,
                "the `set_entity_score` key must contain only lowercase letters, digits, and `_`",
            );
            return None;
        }
        let CallArgValue::Int(expression) = &statement.args[1].value else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                self.argument_span(&statement.args[1]),
                "the second argument to `set_entity_score` must be an integer expression",
            );
            return None;
        };
        let value = self.analyze_int_runtime_expr(expression)?;
        self.entity_score_keys.insert(key.clone());
        Some(AnalyzedStmt::SetEntityScore {
            key,
            value,
            span: statement.span,
        })
    }

    fn check_set_global_score(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 2 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`set_global_score` expects a key and an integer value",
            );
            return None;
        }
        let key_span = self.argument_span(&statement.args[0]);
        let Some(key) = self.literal_text_argument(&statement.args[0]) else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                key_span,
                "the first argument to `set_global_score` must be a key string",
            );
            return None;
        };
        if !is_valid_state_key(&key) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                key_span,
                "the `set_global_score` key must contain only lowercase letters, digits, and `_`",
            );
            return None;
        }
        let CallArgValue::Int(expression) = &statement.args[1].value else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                self.argument_span(&statement.args[1]),
                "the second argument to `set_global_score` must be an integer expression",
            );
            return None;
        };
        let value = self.analyze_int_runtime_expr(expression)?;
        self.global_score_keys.insert(key.clone());
        Some(AnalyzedStmt::SetGlobalScore {
            key,
            value,
            span: statement.span,
        })
    }

    #[allow(clippy::needless_pass_by_value)]
    fn register_predicate(&mut self, condition: String, span: Span) -> Option<usize> {
        let parsed: serde_json::Value = match serde_json::from_str(&condition) {
            Ok(parsed) => parsed,
            Err(error) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    span,
                    format!("`predicate_matches` predicate is not valid JSON: {error}"),
                );
                return None;
            }
        };
        if !is_valid_predicate_json(&parsed) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                span,
                "`predicate_matches` expects a predicate object with a string `condition`, or an array of such objects",
            );
            return None;
        }
        if let Some(index) = self.predicate_indices.get(&condition) {
            return Some(*index);
        }
        let index = self.predicate_conditions.len();
        self.predicate_indices.insert(condition.clone(), index);
        self.predicate_conditions.push(condition);
        Some(index)
    }

    fn int_expr_has_runtime_value(&self, expression: &IntExpr) -> bool {
        match expression {
            IntExpr::Literal { .. } | IntExpr::BoolLiteral { .. } | IntExpr::EnumVariant { .. } => {
                false
            }
            IntExpr::Constant(path) => {
                if path.segments.len() == 1 {
                    let name = path.segments[0].text.as_str();
                    return self.variables.contains_key(name) || self.anchors.contains_key(name);
                }
                path.segments.len() == 2
                    && path.segments[0].text == "player"
                    && matches!(path.segments[1].text.as_str(), "health" | "y")
                    && (self.in_execute_block || self.hook_self_available)
            }
            IntExpr::Neg { operand, .. }
            | IntExpr::Group { inner: operand, .. }
            | IntExpr::Cast { value: operand, .. } => self.int_expr_has_runtime_value(operand),
            IntExpr::Binary { left, right, .. } => {
                self.int_expr_has_runtime_value(left) || self.int_expr_has_runtime_value(right)
            }
            IntExpr::Await { .. }
            | IntExpr::Spawn { .. }
            | IntExpr::Call { .. }
            | IntExpr::AssociatedCall { .. }
            | IntExpr::StructLiteral { .. }
            | IntExpr::ArrayLiteral { .. }
            | IntExpr::Index { .. }
            | IntExpr::Field { .. }
            | IntExpr::MethodCall { .. }
            | IntExpr::EntityNbtInt { .. }
            | IntExpr::BlockNbtInt { .. }
            | IntExpr::EntityScore { .. }
            | IntExpr::EntityCount { .. }
            | IntExpr::BlockMatches { .. }
            | IntExpr::PositionInt { .. }
            | IntExpr::LocationScore { .. }
            | IntExpr::GlobalScore { .. }
            | IntExpr::PredicateMatches { .. }
            | IntExpr::BlockNbtMatches { .. }
            | IntExpr::GameTime { .. }
            | IntExpr::GameRule { .. } => true,
        }
    }

    fn analyze_tellraw_text_expr(
        &mut self,
        expression: &TextExpr,
    ) -> Option<Vec<AnalyzedTextPart>> {
        match expression {
            TextExpr::Literal { value, .. } => Some(vec![AnalyzedTextPart::Text(value.clone())]),
            TextExpr::Concat { left, right, .. } => {
                let mut parts = self.analyze_tellraw_text_expr(left)?;
                parts.extend(self.analyze_tellraw_text_expr(right)?);
                Some(parts)
            }
            TextExpr::Interpolate { value, .. } => {
                if let IntExpr::Constant(path) = value.as_ref()
                    && path.segments.len() == 1
                    && let Some(text) = self.local_texts.get(&path.segments[0].text)
                {
                    return Some(vec![AnalyzedTextPart::Text(text.clone())]);
                }
                if let IntExpr::Constant(path) = value.as_ref()
                    && path.segments.len() == 1
                    && self.top_texts.contains_key(&path.segments[0].text)
                {
                    let text = self.resolve_top_text(&path.segments[0].text, path.span)?;
                    return Some(vec![AnalyzedTextPart::Text(text)]);
                }
                if self.int_expr_has_runtime_value(value) {
                    let score = self.analyze_int_runtime_expr(value)?;
                    return Some(vec![AnalyzedTextPart::Score(score)]);
                }
                let number = self.evaluate(value)?;
                Some(vec![AnalyzedTextPart::Text(number.to_string())])
            }
            TextExpr::EntityNbtText { path, span } => {
                if !is_valid_nbt_path(path) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        "entity_nbt_text expects a nonempty NBT path using letters, digits, `_`, `.`, brackets, quotes, and simple `{...}` filters",
                    );
                    return None;
                }
                Some(vec![AnalyzedTextPart::EntityNbtText { path: path.clone() }])
            }
        }
    }

    fn check_fill_relative(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 7 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`fill_relative` expects six integer offsets and a block id string",
            );
            return None;
        }
        let mut offsets = [0_i32; 6];
        for (index, argument) in statement.args[..6].iter().enumerate() {
            let CallArgValue::Int(expression) = &argument.value else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    self.argument_span(argument),
                    "the first six arguments to `fill_relative` must be compile-time integer offsets",
                );
                return None;
            };
            let value = self.evaluate(expression)?;
            offsets[index] = value;
        }
        let block_span = self.argument_span(&statement.args[6]);
        let Some(block) = self.literal_text_argument(&statement.args[6]) else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                block_span,
                "the seventh argument to `fill_relative` must be a block id string literal",
            );
            return None;
        };
        let valid_block = match self.profile.vocabulary.blocks {
            BlockVocabulary::Builtin1201 => {
                crate::block_vocabulary::is_known_block_state(self.profile.id.canonical(), &block)
            }
            BlockVocabulary::Permissive => is_valid_block_state_syntax(&block),
        };
        if !valid_block {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                block_span,
                format!("invalid block state `{block}`"),
            );
            return None;
        }
        Some(AnalyzedStmt::FillRelative {
            from: [offsets[0], offsets[1], offsets[2]],
            to: [offsets[3], offsets[4], offsets[5]],
            block,
            span: statement.span,
        })
    }

    fn check_translate(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 3 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`translate` expects three compile-time integer offsets",
            );
            return None;
        }
        let mut offset = [0_i32; 3];
        for (index, argument) in statement.args.iter().enumerate() {
            let CallArgValue::Int(expression) = &argument.value else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    "the arguments to `translate` must be compile-time integer offsets",
                );
                return None;
            };
            offset[index] = self.evaluate(expression)?;
        }
        Some(AnalyzedStmt::Translate {
            offset,
            span: statement.span,
        })
    }

    fn check_raw_block(&mut self, block: &RawBlock) -> Vec<AnalyzedStmt> {
        let mut checked = Vec::new();
        for item in &block.items {
            match item {
                RawBlockItem::Command(command) => {
                    if let Some(statement) = self.check_raw_command(command) {
                        checked.push(statement);
                    }
                }
                RawBlockItem::Proc(statement) => checked.push(Self::check_proc(statement)),
            }
        }
        checked
    }

    fn check_raw_command(&mut self, command: &RawCommand) -> Option<AnalyzedStmt> {
        let mut text = String::new();
        for part in &command.parts {
            match part {
                RawCommandPart::Text { value, .. } => text.push_str(value),
                RawCommandPart::Interpolation { argument, .. } => {
                    let value = self.resolve_raw_interpolation(argument)?;
                    text.push_str(&value);
                }
            }
        }
        let trimmed = text.trim();
        let raw = trimmed.strip_prefix('/').map_or(trimmed, str::trim_start);
        match validate_raw_command(raw, self.profile.functions.macros) {
            Ok(validated) => Some(AnalyzedStmt::Raw {
                command: validated,
                span: command.span,
            }),
            Err(message) => {
                self.error(codes::INVALID_RAW, "type", command.span, message);
                None
            }
        }
    }

    fn check_proc(statement: &ProcStmt) -> AnalyzedStmt {
        AnalyzedStmt::Proc {
            text: statement.text.clone(),
            span: statement.span,
        }
    }

    fn resolve_raw_interpolation(&mut self, argument: &CallArg) -> Option<String> {
        match &argument.value {
            CallArgValue::Selector(selector) => Some(selector.clone()),
            CallArgValue::Select(select) => {
                self.resolve_selector(&SelectorValue::Select(Box::new(select.clone())))
            }
            CallArgValue::Text(text) => Some(self.render_raw_text(text)),
            CallArgValue::TextExpr(expression) => {
                let text = self.evaluate_text_expr(expression)?;
                Some(self.render_raw_text(&text))
            }
            CallArgValue::Int(IntExpr::Constant(path)) if path.segments.len() == 1 => {
                let name = path.segments[0].text.as_str();
                let span = argument.span;
                if self.variables.contains_key(name)
                    || self.anchors.contains_key(name)
                    || self.hook_entity_bindings.contains(name)
                {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        span,
                        format!(
                            "raw interpolation requires a compile-time value; runtime value `{name}` cannot be used"
                        ),
                    );
                    return None;
                }
                if let Some(text) = self.local_texts.get(name).cloned() {
                    return Some(self.render_raw_text(&text));
                }
                if self.top_texts.contains_key(name) {
                    let text = self.resolve_top_text(name, span)?;
                    return Some(self.render_raw_text(&text));
                }
                if let Some(selector) = self.local_selectors.get(name).cloned() {
                    return Some(selector);
                }
                if let Some(selector) = self.top_selector_values.get(name).cloned() {
                    return Some(selector);
                }
                if self.top_selectors.contains_key(name) {
                    return None;
                }
                if let Some(value) = self.local_constants.get(name).cloned() {
                    return self.const_raw_interpolation(name, value, span);
                }
                if self.top_constants.contains_key(name) {
                    let value = self.resolve_top_constant(name, span)?;
                    return self.const_raw_interpolation(name, value, span);
                }
                if self.local_nbt.contains_key(name) || self.top_nbt.contains_key(name) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        span,
                        format!("NBT constant `{name}` cannot be interpolated into raw commands"),
                    );
                    return None;
                }
                self.evaluate(&IntExpr::Constant(path.clone()))
                    .map(|value| value.to_string())
            }
            CallArgValue::Int(expression) => {
                self.evaluate(expression).map(|value| value.to_string())
            }
            CallArgValue::SelfValue => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    "raw interpolation requires a compile-time value; runtime value `self` cannot be used",
                );
                None
            }
            CallArgValue::Nbt(_) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    "NBT values cannot be interpolated into raw commands",
                );
                None
            }
            CallArgValue::Bool(_) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    argument.span,
                    "Boolean expressions cannot be interpolated into raw commands",
                );
                None
            }
        }
    }

    fn render_raw_text(&self, text: &str) -> String {
        match self.profile.text.encoding {
            TextEncoding::Json => format!("{{\"text\":{}}}", raw_json_string(text)),
            TextEncoding::Snbt => format!("{{text:{}}}", raw_snbt_string(text)),
        }
    }

    fn private_intrinsic(&self, path: &Path) -> Option<Builtin> {
        if self.definition_namespace != "std" || path.segments.len() != 1 {
            return None;
        }
        match path.segments[0].text.as_str() {
            "__bs_intrinsic_translate" => Some(Builtin::Translate),
            "__bs_intrinsic_fill_relative" => Some(Builtin::FillRelative),
            "__bs_intrinsic_play_sound" => Some(Builtin::PlaySound),
            "__bs_intrinsic_set_location_score" => Some(Builtin::SetLocationScore),
            "__bs_intrinsic_set_entity_score" => Some(Builtin::SetEntityScore),
            "__bs_intrinsic_set_global_score" => Some(Builtin::SetGlobalScore),
            _ => None,
        }
    }

    fn lookup_builtin(&self, path: &Path) -> Option<Builtin> {
        self.lookup_builtin_with_migrated(path, false)
    }

    fn lookup_await_builtin(&self, path: &Path) -> Option<Builtin> {
        self.lookup_builtin_with_migrated(path, true)
    }

    fn lookup_builtin_with_migrated(&self, path: &Path, allow_migrated: bool) -> Option<Builtin> {
        if !self.allow_builtin_std {
            return None;
        }
        let allow_migrated = allow_migrated || !self.prevalidated_declarations;
        let segments: Vec<&str> = path
            .segments
            .iter()
            .map(|name| name.text.as_str())
            .collect();
        match segments.as_slice() {
            ["tellraw"] if self.imports.contains("std.exe") => Some(Builtin::Tellraw),
            ["fill_relative"] if allow_migrated && self.imports.contains("std.exe") => {
                Some(Builtin::FillRelative)
            }
            ["translate"] if allow_migrated && self.imports.contains("std.exe") => {
                Some(Builtin::Translate)
            }
            ["actionbar"] if self.imports.contains("std.exe") => Some(Builtin::Actionbar),
            ["play_sound"] if allow_migrated && self.imports.contains("std.exe") => {
                Some(Builtin::PlaySound)
            }
            ["set_location_score"] if allow_migrated && self.imports.contains("std.exe") => {
                Some(Builtin::SetLocationScore)
            }
            ["set_entity_score"] if allow_migrated && self.imports.contains("std.exe") => {
                Some(Builtin::SetEntityScore)
            }
            ["set_global_score"] if allow_migrated && self.imports.contains("std.exe") => {
                Some(Builtin::SetGlobalScore)
            }
            ["wait"] if self.imports.contains("std.time") => Some(Builtin::Wait),
            ["wait_until"] if self.imports.contains("std.time") => Some(Builtin::WaitUntil),
            ["std", "exe", "tellraw"] => Some(Builtin::Tellraw),
            ["std", "exe", "fill_relative"] if allow_migrated => Some(Builtin::FillRelative),
            ["std", "exe", "translate"] if allow_migrated => Some(Builtin::Translate),
            ["std", "exe", "actionbar"] => Some(Builtin::Actionbar),
            ["std", "exe", "play_sound"] if allow_migrated => Some(Builtin::PlaySound),
            ["std", "exe", "set_location_score"] if allow_migrated => {
                Some(Builtin::SetLocationScore)
            }
            ["std", "exe", "set_entity_score"] if allow_migrated => Some(Builtin::SetEntityScore),
            ["std", "exe", "set_global_score"] if allow_migrated => Some(Builtin::SetGlobalScore),
            ["std", "time", "wait"] => Some(Builtin::Wait),
            ["std", "time", "wait_until"] => Some(Builtin::WaitUntil),
            _ => None,
        }
    }

    fn report_unresolved_call(&mut self, path: &Path) {
        let segments: Vec<&str> = path
            .segments
            .iter()
            .map(|name| name.text.as_str())
            .collect();
        let joined = path.joined();
        if Self::builtin_is_known(path) {
            let module = match segments.as_slice() {
                [
                    "tellraw" | "fill_relative" | "translate" | "actionbar" | "play_sound"
                    | "set_location_score" | "set_entity_score" | "set_global_score",
                ] => "std.exe",
                ["wait" | "wait_until"] => "std.time",
                _ => "the matching std module",
            };
            let note = if self.allow_builtin_std {
                format!("import `{module}` with `use` or use the fully qualified name")
            } else if matches!(
                segments.as_slice(),
                ["wait" | "wait_until"] | ["std", "time", "wait" | "wait_until"]
            ) {
                format!(
                    "`{}` is a compiler-provided special form and is unavailable with `--no-std`; omit `--no-std` to use it",
                    segments.last().copied().unwrap_or("wait")
                )
            } else {
                "`--no-std` disables built-in standard APIs; supply a module declaring `namespace std;` with `--include` or omit `--no-std`".to_owned()
            };
            let diagnostic = Diagnostic::error(
                codes::UNKNOWN_CALL,
                "name",
                path.span,
                format!("`{joined}` is not available here"),
            )
            .with_note(note);
            self.diagnostics.push(diagnostic);
        } else {
            let diagnostic = Diagnostic::error(
                codes::UNKNOWN_CALL,
                "name",
                path.span,
                format!("unknown command function `{joined}`"),
            );
            self.diagnostics.push(diagnostic);
        }
    }

    fn builtin_is_known(path: &Path) -> bool {
        let segments: Vec<&str> = path
            .segments
            .iter()
            .map(|name| name.text.as_str())
            .collect();
        matches!(
            segments.as_slice(),
            ["tellraw"
                | "fill_relative"
                | "translate"
                | "actionbar"
                | "play_sound"
                | "set_location_score"
                | "set_entity_score"
                | "set_global_score"
                | "wait"
                | "wait_until"]
                | [
                    "std",
                    "exe",
                    "tellraw"
                        | "fill_relative"
                        | "translate"
                        | "actionbar"
                        | "play_sound"
                        | "set_location_score"
                        | "set_entity_score"
                        | "set_global_score"
                ]
                | ["std", "time", "wait" | "wait_until"]
        )
    }

    fn check_recursion(&mut self, calls: &[CallEdge]) {
        let mut adjacency: BTreeMap<String, Vec<(String, Span)>> = BTreeMap::new();
        for edge in calls {
            adjacency
                .entry(edge.caller.clone())
                .or_default()
                .push((edge.callee.clone(), edge.span));
        }
        let mut states: BTreeMap<String, u8> = BTreeMap::new();
        let mut cycles: BTreeMap<(usize, usize), Span> = BTreeMap::new();
        let names: Vec<String> = adjacency.keys().cloned().collect();
        for name in names {
            visit_call_graph(&name, &adjacency, &mut states, &mut cycles);
        }
        for span in cycles.values() {
            self.error(
                codes::RECURSION,
                "type",
                *span,
                "recursive function calls are not allowed",
            );
        }
    }

    fn evaluate(&mut self, expression: &IntExpr) -> Option<i32> {
        let value = self.evaluate_int_compile_time(expression, None)?;
        let ty = value.ty();
        if let ConstValue::Scalar(ScalarConstant {
            value,
            ty: CheckedType::Int,
        }) = value
        {
            Some(value)
        } else {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                expression.span(),
                format!(
                    "expected a compile-time `Int` expression, found `{}`",
                    ty.display()
                ),
            );
            None
        }
    }

    fn evaluate_value_const_declaration(&mut self, declaration: &ConstDecl) -> Option<ConstValue> {
        let expected = match &declaration.ty {
            Some(ty) => Some(self.resolve_type_ref(ty)?),
            None => None,
        };
        let value = match &declaration.value {
            ConstExpr::Int(expression) => {
                self.evaluate_int_compile_time(expression, expected.as_ref())?
            }
            ConstExpr::Bool(condition) => {
                let flag = self.evaluate_condition_compile_time(condition)?;
                ConstValue::scalar(i32::from(flag), CheckedType::Bool)
            }
            ConstExpr::Text(_) | ConstExpr::Selector(_) | ConstExpr::Nbt(_) => return None,
        };
        if let Some(expected) = expected {
            let actual = value.ty();
            if actual != expected {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    declaration.value.span(),
                    format!(
                        "constant `{}` expects `{}`, found `{}`",
                        declaration.name.text,
                        expected.display(),
                        actual.display()
                    ),
                );
                return None;
            }
        }
        Some(value)
    }

    fn evaluate_value_compile_time(
        &mut self,
        expression: &ValueExpr,
        expected: Option<&CheckedType>,
    ) -> Option<ConstValue> {
        match expression {
            ValueExpr::Int(expression) => self.evaluate_int_compile_time(expression, expected),
            ValueExpr::Bool(condition) => {
                let flag = self.evaluate_condition_compile_time(condition)?;
                Some(ConstValue::scalar(i32::from(flag), CheckedType::Bool))
            }
        }
    }

    fn evaluate_condition_compile_time(&mut self, condition: &Condition) -> Option<bool> {
        match condition {
            Condition::Bool { value, .. } => Some(*value),
            Condition::Compare {
                left,
                op,
                right,
                span,
            } => self.evaluate_comparison_compile_time(left, *op, right, *span),
            Condition::Value { expression, span } => {
                let value = self.evaluate_int_compile_time(expression, None)?;
                let ty = value.ty();
                if ty != CheckedType::Bool {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!(
                            "condition must be a `Bool` expression, found `{}`",
                            ty.display()
                        ),
                    );
                    return None;
                }
                let ConstValue::Scalar(scalar) = value else {
                    return None;
                };
                Some(scalar.value != 0)
            }
            Condition::Not { operand, .. } => Some(!self.evaluate_condition_compile_time(operand)?),
            Condition::And { left, right, .. } => {
                let left = self.evaluate_condition_compile_time(left)?;
                let right = self.evaluate_condition_compile_time(right)?;
                Some(left && right)
            }
            Condition::Or { left, right, .. } => {
                let left = self.evaluate_condition_compile_time(left)?;
                let right = self.evaluate_condition_compile_time(right)?;
                Some(left || right)
            }
        }
    }

    fn evaluate_comparison_compile_time(
        &mut self,
        left: &IntExpr,
        op: CompareOp,
        right: &IntExpr,
        span: Span,
    ) -> Option<bool> {
        let left_is_empty_array =
            matches!(left, IntExpr::ArrayLiteral { elements, .. } if elements.is_empty());
        let (left_value, right_value) = if left_is_empty_array {
            let right_value = self.evaluate_int_compile_time(right, None)?;
            let right_type = right_value.ty();
            let left_value = self.evaluate_int_compile_time(left, Some(&right_type))?;
            (left_value, right_value)
        } else {
            let left_value = self.evaluate_int_compile_time(left, None)?;
            let left_type = left_value.ty();
            let right_value = self.evaluate_int_compile_time(right, Some(&left_type))?;
            (left_value, right_value)
        };
        let left_type = left_value.ty();
        let right_type = right_value.ty();
        if left_type != right_type {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                span,
                format!(
                    "comparison operands must have the same type, found `{}` and `{}`",
                    left_type.display(),
                    right_type.display()
                ),
            );
            return None;
        }
        match left_type {
            CheckedType::Int | CheckedType::Bool | CheckedType::Enum(_) => {
                let ConstValue::Scalar(left_scalar) = left_value else {
                    return None;
                };
                let ConstValue::Scalar(right_scalar) = right_value else {
                    return None;
                };
                Some(compare_ints(op, left_scalar.value, right_scalar.value))
            }
            CheckedType::Struct(_) => {
                if !matches!(op, CompareOp::Eq | CompareOp::Ne) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "struct values support only `==` and `!=` comparisons",
                    );
                    return None;
                }
                let equal = const_values_equal(&left_value, &right_value);
                Some(if op == CompareOp::Eq { equal } else { !equal })
            }
            CheckedType::Array(_) => {
                if !matches!(op, CompareOp::Eq | CompareOp::Ne) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "array values support only `==` and `!=` comparisons",
                    );
                    return None;
                }
                let equal = const_values_equal(&left_value, &right_value);
                Some(if op == CompareOp::Eq { equal } else { !equal })
            }
            CheckedType::Task(_) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "task handles do not support comparisons",
                );
                None
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn evaluate_int_compile_time(
        &mut self,
        expression: &IntExpr,
        expected: Option<&CheckedType>,
    ) -> Option<ConstValue> {
        match expression {
            IntExpr::Literal { value, .. } => Some(ConstValue::scalar(*value, CheckedType::Int)),
            IntExpr::Await { span, .. } | IntExpr::Spawn { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "await and spawn are runtime operations and cannot be used in compile-time constants",
                );
                None
            }
            IntExpr::StructLiteral { .. } => {
                self.evaluate_struct_literal_compile_time(expression, expected)
            }
            IntExpr::ArrayLiteral { elements, span } => {
                self.evaluate_array_literal_compile_time(elements, *span, expected)
            }
            IntExpr::Index { base, index, span } => {
                let base_value = self.evaluate_int_compile_time(base, None)?;
                let base_type = base_value.ty();
                if !matches!(&base_type, CheckedType::Array(_)) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!(
                            "cannot index a value of type `{}`; only `Array<T>` values support indexing",
                            base_type.display()
                        ),
                    );
                    return None;
                }
                let index_value = self.evaluate_int_compile_time(index, None)?;
                let index_type = index_value.ty();
                if index_type != CheckedType::Int {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        index.span(),
                        format!(
                            "array index must be an `Int` expression, found `{}`",
                            index_type.display()
                        ),
                    );
                    return None;
                }
                let ConstValue::Scalar(index_scalar) = index_value else {
                    return None;
                };
                let ConstValue::Array { elements, .. } = base_value else {
                    return None;
                };
                let Some(position) = usize::try_from(index_scalar.value)
                    .ok()
                    .filter(|position| *position < elements.len())
                else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!(
                            "array index {} is out of bounds for an array of length {}",
                            index_scalar.value,
                            elements.len()
                        ),
                    );
                    return None;
                };
                Some(elements[position].clone())
            }
            IntExpr::Field { base, field, .. } => {
                let base_value = self.evaluate_int_compile_time(base, None)?;
                self.const_field_access(&base_value, field)
            }
            IntExpr::MethodCall {
                receiver,
                method,
                args,
                ..
            } => self.evaluate_array_method_compile_time(receiver, method, args),
            IntExpr::BoolLiteral { value, .. } => {
                Some(ConstValue::scalar(i32::from(*value), CheckedType::Bool))
            }
            IntExpr::EnumVariant {
                path,
                type_args,
                variant,
                ..
            } => {
                let (value, ty) =
                    self.resolve_enum_variant_discriminant(path, variant, type_args, expected)?;
                Some(ConstValue::scalar(value, ty))
            }
            IntExpr::Cast { value, ty, span } => self.evaluate_cast_compile_time(value, ty, *span),
            IntExpr::Constant(path) => self.resolve_constant_value(path),
            IntExpr::Neg { operand, .. } => {
                let operand_value = self.evaluate_int_compile_time(operand, None)?;
                let ty = operand_value.ty();
                if ty != CheckedType::Int {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        operand.span(),
                        format!("unary `-` expects `Int`, found `{}`", ty.display()),
                    );
                    return None;
                }
                let ConstValue::Scalar(scalar) = operand_value else {
                    return None;
                };
                Some(ConstValue::scalar(
                    scalar.value.wrapping_neg(),
                    CheckedType::Int,
                ))
            }
            IntExpr::Group { inner, .. } => self.evaluate_int_compile_time(inner, expected),
            IntExpr::EntityNbtInt { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`entity_nbt_int(...)` is a runtime entity query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::BlockNbtInt { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`block_nbt_int(...)` is a runtime block query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::EntityScore { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`entity_score(...)` is a runtime entity score query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::EntityCount { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`entity_count(...)` is a runtime selector query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::BlockMatches { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`block_matches(...)` is a runtime block query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::BlockNbtMatches { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`block_nbt_matches(...)` is a runtime block query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::PositionInt { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`position_int(...)` is a runtime position query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::GameTime { span } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`game_time()` is a runtime query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::GameRule { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`gamerule_int(...)` is a runtime query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::LocationScore { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`location_score(...)` is a runtime position query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::GlobalScore { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`global_score(...)` is a runtime score query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::PredicateMatches { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`predicate_matches(...)` is a runtime predicate query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::Call { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "function calls cannot be used in compile-time integer expressions",
                );
                None
            }
            IntExpr::AssociatedCall { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "associated function and method calls cannot be used in compile-time integer expressions",
                );
                None
            }
            IntExpr::Binary {
                op,
                left,
                right,
                span,
            } => {
                let left_value = self.evaluate_int_compile_time(left, None)?;
                let left_type = left_value.ty();
                if left_type != CheckedType::Int {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        left.span(),
                        format!(
                            "arithmetic expects `Int` operands, found `{}`",
                            left_type.display()
                        ),
                    );
                    return None;
                }
                let right_value = self.evaluate_int_compile_time(right, None)?;
                let right_type = right_value.ty();
                if right_type != CheckedType::Int {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        right.span(),
                        format!(
                            "arithmetic expects `Int` operands, found `{}`",
                            right_type.display()
                        ),
                    );
                    return None;
                }
                let ConstValue::Scalar(left_scalar) = left_value else {
                    return None;
                };
                let ConstValue::Scalar(right_scalar) = right_value else {
                    return None;
                };
                self.apply_binary(*op, left_scalar.value, right_scalar.value, *span)
                    .map(|value| ConstValue::scalar(value, CheckedType::Int))
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn evaluate_struct_literal_compile_time(
        &mut self,
        expression: &IntExpr,
        expected: Option<&CheckedType>,
    ) -> Option<ConstValue> {
        let IntExpr::StructLiteral {
            path,
            type_args,
            fields,
            span,
        } = expression
        else {
            return None;
        };
        let base = if path.segments.len() == 1 {
            path.segments[0].text.clone()
        } else {
            let _ = self.resolve_type_path(path)?;
            return None;
        };
        if let Some(template) = self.generic_structs.get(&base).cloned() {
            if type_args.is_empty() {
                if let Some(CheckedType::Struct(expected_name)) = expected
                    && let Some((expected_base, _)) = self.struct_instance_info(expected_name)
                    && expected_base == base
                {
                    return self.evaluate_struct_fields_compile_time(expected_name, fields, *span);
                }
                let mut inits: BTreeMap<String, &StructFieldInit> = BTreeMap::new();
                for init in fields {
                    if !template
                        .fields
                        .iter()
                        .any(|(field_name, _)| *field_name == init.name.text)
                    {
                        self.error(
                            codes::UNKNOWN_NAME,
                            "const",
                            init.name.span,
                            format!(
                                "struct `{}` has no field `{}`",
                                display_type_name(&base),
                                init.name.text
                            ),
                        );
                        return None;
                    }
                    if inits.contains_key(&init.name.text) {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "const",
                            init.name.span,
                            format!("duplicate initializer for field `{}`", init.name.text),
                        );
                        return None;
                    }
                    inits.insert(init.name.text.clone(), init);
                }
                let mut bindings = BTreeMap::new();
                let mut evaluated: Vec<(String, ConstValue)> = Vec::new();
                for (field_name, ty_ref) in &template.fields {
                    let Some(init) = inits.get(field_name) else {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "const",
                            *span,
                            format!(
                                "struct literal for `{}` is missing field `{field_name}`",
                                display_type_name(&base)
                            ),
                        );
                        return None;
                    };
                    let expected_field = if self.type_ref_resolvable(ty_ref, &bindings) {
                        self.resolve_type_ref_with(ty_ref, &bindings)
                    } else {
                        None
                    };
                    let value =
                        self.evaluate_value_compile_time(&init.value, expected_field.as_ref())?;
                    let actual = value.ty();
                    if !self.unify_type_pattern(ty_ref, &actual, &template.params, &mut bindings) {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "const",
                            init.value.span(),
                            format!(
                                "field `{field_name}` of struct `{}` expects `{}`, found `{}`",
                                display_type_name(&base),
                                type_ref_name(ty_ref),
                                actual.display()
                            ),
                        );
                        return None;
                    }
                    evaluated.push((field_name.clone(), value));
                }
                let mut args = Vec::with_capacity(template.params.len());
                for parameter in &template.params {
                    let Some(bound) = bindings.get(parameter) else {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "const",
                            path.span,
                            format!(
                                "cannot infer type parameter `{parameter}` for `{}`; add explicit type arguments",
                                display_type_name(&base)
                            ),
                        );
                        return None;
                    };
                    args.push(bound.clone());
                }
                let key = self.instantiate_struct(&base, &args, path.span)?;
                let info = self.structs.get(&key).cloned()?;
                let resolved = CheckedType::Struct(key);
                let mut values = Vec::with_capacity(info.fields.len());
                for field in &info.fields {
                    let (_, value) = evaluated.iter().find(|(name, _)| *name == field.name)?;
                    let actual = value.ty();
                    if actual != field.ty {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "const",
                            path.span,
                            format!(
                                "field `{}` of struct `{}` expects `{}`, found `{}`",
                                field.name,
                                resolved.display(),
                                field.ty.display(),
                                actual.display()
                            ),
                        );
                        return None;
                    }
                    values.push((field.name.clone(), value.clone()));
                }
                let CheckedType::Struct(struct_name) = resolved else {
                    return None;
                };
                return Some(ConstValue::Struct {
                    name: struct_name,
                    fields: values,
                });
            }
            let mut args = Vec::with_capacity(type_args.len());
            for argument in type_args {
                args.push(self.resolve_type_ref(argument)?);
            }
            let key = self.instantiate_struct(&base, &args, path.span)?;
            return self.evaluate_struct_fields_compile_time(&key, fields, *span);
        }
        if !type_args.is_empty() {
            let _ = self.resolve_type_ref(&TypeRef::Generic {
                path: path.clone(),
                args: type_args.clone(),
            });
            return None;
        }
        let resolved = self.resolve_type_path(path)?;
        let CheckedType::Struct(struct_name) = resolved else {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                path.span,
                format!("`{}` is not a struct type", path.joined()),
            );
            return None;
        };
        self.evaluate_struct_fields_compile_time(&struct_name, fields, *span)
    }

    fn evaluate_struct_fields_compile_time(
        &mut self,
        struct_name: &str,
        fields: &[StructFieldInit],
        span: Span,
    ) -> Option<ConstValue> {
        let resolved = CheckedType::Struct(struct_name.to_owned());
        let info = self.structs.get(struct_name).cloned()?;
        let mut inits: BTreeMap<String, &StructFieldInit> = BTreeMap::new();
        for init in fields {
            if !info.fields.iter().any(|field| field.name == init.name.text) {
                self.error(
                    codes::UNKNOWN_NAME,
                    "const",
                    init.name.span,
                    format!(
                        "struct `{}` has no field `{}`",
                        resolved.display(),
                        init.name.text
                    ),
                );
                return None;
            }
            if inits.contains_key(&init.name.text) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    init.name.span,
                    format!("duplicate initializer for field `{}`", init.name.text),
                );
                return None;
            }
            inits.insert(init.name.text.clone(), init);
        }
        let mut values = Vec::with_capacity(info.fields.len());
        for field in &info.fields {
            let Some(init) = inits.get(&field.name) else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    format!(
                        "struct literal for `{}` is missing field `{}`",
                        resolved.display(),
                        field.name
                    ),
                );
                return None;
            };
            let value = self.evaluate_value_compile_time(&init.value, Some(&field.ty))?;
            let actual = value.ty();
            if actual != field.ty {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    init.value.span(),
                    format!(
                        "field `{}` of struct `{}` expects `{}`, found `{}`",
                        field.name,
                        resolved.display(),
                        field.ty.display(),
                        actual.display()
                    ),
                );
                return None;
            }
            values.push((field.name.clone(), value));
        }
        Some(ConstValue::Struct {
            name: struct_name.to_owned(),
            fields: values,
        })
    }

    fn evaluate_array_literal_compile_time(
        &mut self,
        elements: &[ValueExpr],
        span: Span,
        expected: Option<&CheckedType>,
    ) -> Option<ConstValue> {
        let expected_element = match expected {
            Some(CheckedType::Array(inner)) => Some(inner.as_ref()),
            _ => None,
        };
        if elements.is_empty() {
            let Some(element) = expected_element else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "cannot infer the element type of an empty array literal; add an `Array<T>` type annotation",
                );
                return None;
            };
            return Some(ConstValue::Array {
                element: element.clone(),
                elements: Vec::new(),
            });
        }
        let mut element_type = expected_element.cloned();
        let mut values = Vec::with_capacity(elements.len());
        for element in elements {
            let value = match &element_type {
                Some(expected) => self.evaluate_value_compile_time(element, Some(expected))?,
                None => self.evaluate_value_compile_time(element, None)?,
            };
            let actual = value.ty();
            if let Some(expected) = &element_type {
                if actual != *expected {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        element.span(),
                        format!(
                            "array literal expects `{}` elements, found `{}`",
                            expected.display(),
                            actual.display()
                        ),
                    );
                    return None;
                }
            } else {
                element_type = Some(actual);
            }
            values.push(value);
        }
        let element = element_type?;
        Some(ConstValue::Array {
            element,
            elements: values,
        })
    }

    #[allow(clippy::too_many_lines)]
    fn evaluate_array_method_compile_time(
        &mut self,
        receiver: &IntExpr,
        method: &Name,
        args: &[ValueExpr],
    ) -> Option<ConstValue> {
        let name = method.text.as_str();
        if !matches!(name, "len" | "push" | "concat" | "remove") {
            self.error(
                codes::UNKNOWN_CALL,
                "const",
                method.span,
                format!(
                    "unknown method `{name}`; array methods are `len()`, `push(value)`, `concat(other)`, and `remove(index)`"
                ),
            );
            return None;
        }
        let receiver_value = self.evaluate_int_compile_time(receiver, None)?;
        let receiver_type = receiver_value.ty();
        let ConstValue::Array {
            element,
            mut elements,
        } = receiver_value
        else {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                method.span,
                format!(
                    "method `{name}` is only available on `Array<T>` values, found `{}`",
                    receiver_type.display()
                ),
            );
            return None;
        };
        match name {
            "len" => {
                if !args.is_empty() {
                    self.error(
                        codes::INVALID_CALL,
                        "const",
                        method.span,
                        format!("`len()` expects no arguments, found {}", args.len()),
                    );
                    return None;
                }
                let length = i32::try_from(elements.len()).ok()?;
                Some(ConstValue::scalar(length, CheckedType::Int))
            }
            "push" => {
                if args.len() != 1 {
                    self.error(
                        codes::INVALID_CALL,
                        "const",
                        method.span,
                        format!("`push` expects one value argument, found {}", args.len()),
                    );
                    return None;
                }
                let value = self.evaluate_value_compile_time(&args[0], Some(&element))?;
                let actual = value.ty();
                if actual != element {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        args[0].span(),
                        format!(
                            "`push` expects a value of type `{}`, found `{}`",
                            element.display(),
                            actual.display()
                        ),
                    );
                    return None;
                }
                elements.push(value);
                Some(ConstValue::Array { element, elements })
            }
            "concat" => {
                if args.len() != 1 {
                    self.error(
                        codes::INVALID_CALL,
                        "const",
                        method.span,
                        format!("`concat` expects one array argument, found {}", args.len()),
                    );
                    return None;
                }
                let expected = CheckedType::Array(Box::new(element.clone()));
                let other = self.evaluate_value_compile_time(&args[0], Some(&expected))?;
                let actual = other.ty();
                if actual != expected {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        args[0].span(),
                        format!(
                            "`concat` expects a value of type `{}`, found `{}`",
                            expected.display(),
                            actual.display()
                        ),
                    );
                    return None;
                }
                let ConstValue::Array {
                    elements: mut other_elements,
                    ..
                } = other
                else {
                    return None;
                };
                elements.append(&mut other_elements);
                Some(ConstValue::Array { element, elements })
            }
            "remove" => {
                if args.len() != 1 {
                    self.error(
                        codes::INVALID_CALL,
                        "const",
                        method.span,
                        format!(
                            "`remove` expects one integer index argument, found {}",
                            args.len()
                        ),
                    );
                    return None;
                }
                let index_value = self.evaluate_value_compile_time(&args[0], None)?;
                let index_type = index_value.ty();
                if index_type != CheckedType::Int {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        args[0].span(),
                        format!(
                            "`remove` expects an `Int` index, found `{}`",
                            index_type.display()
                        ),
                    );
                    return None;
                }
                let ConstValue::Scalar(index_scalar) = index_value else {
                    return None;
                };
                let Some(position) = usize::try_from(index_scalar.value)
                    .ok()
                    .filter(|position| *position < elements.len())
                else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        args[0].span(),
                        format!(
                            "array index {} is out of bounds for an array of length {}",
                            index_scalar.value,
                            elements.len()
                        ),
                    );
                    return None;
                };
                elements.remove(position);
                Some(ConstValue::Array { element, elements })
            }
            _ => None,
        }
    }

    fn evaluate_cast_compile_time(
        &mut self,
        expression: &IntExpr,
        ty: &TypeRef,
        span: Span,
    ) -> Option<ConstValue> {
        let value = self.evaluate_int_compile_time(expression, None)?;
        let ConstValue::Scalar(scalar) = value else {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                span,
                "`as` converts only between `Int` and a unit enum",
            );
            return None;
        };
        let target = self.resolve_type_ref(ty)?;
        let (converted, converted_ty) = self.convert_cast(
            AnalyzedIntExpr::Literal(scalar.value),
            &scalar.ty,
            &target,
            span,
        )?;
        let AnalyzedIntExpr::Literal(value) = converted else {
            return None;
        };
        Some(ConstValue::scalar(value, converted_ty))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Builtin {
    Tellraw,
    FillRelative,
    Translate,
    Actionbar,
    PlaySound,
    SetLocationScore,
    SetEntityScore,
    SetGlobalScore,
    Wait,
    WaitUntil,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AnchorBuiltin {
    Spawn,
    Destroy,
}

struct CallEdge {
    caller: String,
    callee: String,
    span: Span,
}

const fn compare_ints(op: CompareOp, left: i32, right: i32) -> bool {
    match op {
        CompareOp::Lt => left < right,
        CompareOp::Le => left <= right,
        CompareOp::Gt => left > right,
        CompareOp::Ge => left >= right,
        CompareOp::Eq => left == right,
        CompareOp::Ne => left != right,
    }
}

fn const_values_equal(left: &ConstValue, right: &ConstValue) -> bool {
    match (left, right) {
        (ConstValue::Scalar(left), ConstValue::Scalar(right)) => {
            left.ty == right.ty && left.value == right.value
        }
        (
            ConstValue::Struct {
                name: left_name,
                fields: left_fields,
            },
            ConstValue::Struct {
                name: right_name,
                fields: right_fields,
            },
        ) => {
            left_name == right_name
                && left_fields.len() == right_fields.len()
                && left_fields.iter().zip(right_fields).all(
                    |((left_name, left_value), (right_name, right_value))| {
                        left_name == right_name && const_values_equal(left_value, right_value)
                    },
                )
        }
        (
            ConstValue::Array {
                element: left_element,
                elements: left_elements,
            },
            ConstValue::Array {
                element: right_element,
                elements: right_elements,
            },
        ) => {
            left_element == right_element
                && left_elements.len() == right_elements.len()
                && left_elements
                    .iter()
                    .zip(right_elements)
                    .all(|(left, right)| const_values_equal(left, right))
        }
        _ => false,
    }
}

fn visit_call_graph(
    function: &str,
    adjacency: &BTreeMap<String, Vec<(String, Span)>>,
    states: &mut BTreeMap<String, u8>,
    cycles: &mut BTreeMap<(usize, usize), Span>,
) {
    match states.get(function).copied().unwrap_or(0) {
        1 | 2 => return,
        _ => {}
    }
    states.insert(function.to_owned(), 1);
    if let Some(neighbors) = adjacency.get(function) {
        for (target, span) in neighbors {
            match states.get(target).copied().unwrap_or(0) {
                1 => {
                    cycles.insert((span.start, span.end), *span);
                }
                0 => visit_call_graph(target, adjacency, states, cycles),
                _ => {}
            }
        }
    }
    states.insert(function.to_owned(), 2);
}

fn is_valid_nbt_path(path: &str) -> bool {
    !path.is_empty()
        && path.chars().all(|character| {
            character.is_ascii_alphanumeric()
                || matches!(
                    character,
                    '_' | '.' | '[' | ']' | '{' | '}' | ':' | ',' | '-' | '"'
                )
        })
}

fn is_valid_nbt_selector_pattern(value: &str) -> bool {
    if value.len() < 2
        || !value.starts_with('{')
        || !value.ends_with('}')
        || !is_valid_nbt_path(value)
    {
        return false;
    }
    let mut expected = Vec::new();
    let mut in_string = false;
    for character in value.chars() {
        if in_string {
            if character == '"' {
                in_string = false;
            }
            continue;
        }
        if character == '"' {
            in_string = true;
        } else if character == '{' {
            expected.push('}');
        } else if character == '[' {
            expected.push(']');
        } else if matches!(character, '}' | ']') && expected.pop() != Some(character) {
            return false;
        }
    }
    expected.is_empty() && !in_string
}

fn is_valid_state_key(key: &str) -> bool {
    !key.is_empty()
        && key.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
        })
}

fn is_valid_predicate_json(value: &serde_json::Value) -> bool {
    let is_condition = |entry: &serde_json::Value| {
        entry
            .as_object()
            .and_then(|object| object.get("condition"))
            .is_some_and(serde_json::Value::is_string)
    };
    match value {
        serde_json::Value::Object(_) => is_condition(value),
        serde_json::Value::Array(items) => items.iter().all(is_condition),
        _ => false,
    }
}

fn is_valid_resource_location(value: &str) -> bool {
    let Some((namespace, path)) = value.split_once(':') else {
        return false;
    };
    !namespace.is_empty()
        && !path.is_empty()
        && namespace.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'_' | b'-' | b'.')
        })
        && path.bytes().all(|byte| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || matches!(byte, b'_' | b'-' | b'.' | b'/')
        })
}

fn is_valid_block_search_target(value: &str, profile: &BackendProfile) -> bool {
    let trimmed = value.trim();
    if let Some(tag) = trimmed.strip_prefix('#') {
        return is_valid_resource_location(tag);
    }
    match profile.vocabulary.blocks {
        BlockVocabulary::Builtin1201 => {
            crate::block_vocabulary::is_known_block_state(profile.id.canonical(), trimmed)
        }
        BlockVocabulary::Permissive => is_valid_block_state_syntax(trimmed),
    }
}

fn canonical_hook_block_filter(value: &str, profile: &BackendProfile) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.contains('[') || trimmed.contains(']') {
        return None;
    }
    let valid = match profile.vocabulary.blocks {
        BlockVocabulary::Builtin1201 => {
            crate::block_vocabulary::is_known_block_state(profile.id.canonical(), trimmed)
        }
        BlockVocabulary::Permissive => is_valid_block_name(trimmed),
    };
    if !valid {
        return None;
    }
    if trimmed.contains(':') {
        Some(trimmed.to_owned())
    } else {
        Some(format!("minecraft:{trimmed}"))
    }
}

fn is_valid_block_predicate(value: &str, profile: &BackendProfile) -> bool {
    let trimmed = value.trim();
    if let Some(tag) = trimmed.strip_prefix('#') {
        return is_valid_resource_location(tag);
    }
    let Some((block, properties)) = split_block_state(trimmed) else {
        return false;
    };
    let valid_block = match profile.vocabulary.blocks {
        BlockVocabulary::Builtin1201 => {
            crate::block_vocabulary::is_known_block_state(profile.id.canonical(), block)
        }
        BlockVocabulary::Permissive => is_valid_block_name(block),
    };
    if !valid_block {
        return false;
    }
    let Some(properties) = properties else {
        return true;
    };
    is_valid_block_properties(properties)
}

fn is_valid_block_state_syntax(value: &str) -> bool {
    let Some((block, properties)) = split_block_state(value.trim()) else {
        return false;
    };
    if !is_valid_block_name(block) {
        return false;
    }
    properties.is_none_or(is_valid_block_properties)
}

fn is_valid_block_name(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    if value.contains(':') {
        return is_valid_resource_location(value);
    }
    value.bytes().all(|byte| {
        byte.is_ascii_lowercase()
            || byte.is_ascii_digit()
            || matches!(byte, b'_' | b'-' | b'.' | b'/')
    })
}

fn split_block_state(value: &str) -> Option<(&str, Option<&str>)> {
    let (block, properties) = match value.split_once('[') {
        Some((block, rest)) => (block.trim(), Some(rest.strip_suffix(']')?)),
        None => (value, None),
    };
    (!block.is_empty()).then_some((block, properties))
}

fn is_valid_block_properties(properties: &str) -> bool {
    if properties.is_empty() {
        return false;
    }
    let mut names = BTreeSet::new();
    for property in properties.split(',') {
        let Some((name, value)) = property.split_once('=') else {
            return false;
        };
        let name = name.trim();
        let value = value.trim();
        let valid_part = |part: &str| {
            !part.is_empty()
                && part.chars().all(|character| {
                    character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
                })
        };
        if !valid_part(name) || !valid_part(value) || !names.insert(name) {
            return false;
        }
    }
    true
}

fn validate_function_line_syntax(command: &str, label: &str, macros: bool) -> Result<(), String> {
    if !macros {
        return Ok(());
    }
    if command.starts_with('$') {
        return Err(format!(
            "{label} must not start with `$` when the selected backend supports function macros"
        ));
    }
    if command.ends_with('\\') {
        return Err(format!(
            "{label} must not end with a backslash when the selected backend supports function macros"
        ));
    }
    Ok(())
}

// Keep raw interpolation text components byte-identical to the backend's
// constant text-component encoders so the command validated here is exactly
// the command emitted in the generated function.
fn raw_json_string(text: &str) -> String {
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

fn raw_snbt_string(text: &str) -> String {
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

fn validate_raw_command(command: &str, macros: bool) -> Result<String, String> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err("raw command must not be empty".to_owned());
    }
    if trimmed.starts_with('/') {
        return Err("raw command must not start with `/`".to_owned());
    }
    if trimmed.starts_with('#') {
        return Err("raw command must not be a comment".to_owned());
    }
    if trimmed
        .chars()
        .any(|character| character.is_control() && character != '\t')
    {
        return Err("raw command must not contain control characters".to_owned());
    }
    validate_function_line_syntax(trimmed, "raw command", macros)?;
    let words = command_words(trimmed)?;
    let Some(root) = words.first().map(String::as_str) else {
        return Err("raw command must contain one command".to_owned());
    };
    if matches!(root, "return" | "function") {
        return Err("`return` and `function` are not allowed as raw command roots".to_owned());
    }
    if root == "execute" {
        validate_execute_chain(&words)?;
    }
    Ok(trimmed.to_owned())
}

fn validate_minecraft_command(command: &str, macros: bool) -> Result<String, String> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err("Minecraft command must not be empty".to_owned());
    }
    if trimmed.starts_with('/') {
        return Err("Minecraft command must not start with `/`".to_owned());
    }
    if trimmed
        .chars()
        .any(|character| character.is_control() && character != '\t')
    {
        return Err("Minecraft command must not contain control characters".to_owned());
    }
    validate_function_line_syntax(trimmed, "Minecraft command", macros)?;
    command_words_for(trimmed, "Minecraft command")?;
    Ok(trimmed.to_owned())
}

/// Splits top-level command words while treating quoted text and bracketed
/// JSON/NBT/selector payloads as parts of one word. This is deliberately a
/// word scanner, not a full Brigadier command parser.
fn command_words(command: &str) -> Result<Vec<String>, String> {
    command_words_for(command, "raw command")
}

fn command_words_for(command: &str, label: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut closing: Vec<char> = Vec::new();
    let mut characters = command.chars();
    while let Some(character) = characters.next() {
        if let Some(open) = quote {
            current.push(character);
            if character == '\\' {
                if let Some(escaped) = characters.next() {
                    current.push(escaped);
                }
            } else if character == open {
                quote = None;
            }
            continue;
        }
        match character {
            '"' | '\'' => {
                quote = Some(character);
                current.push(character);
            }
            '(' => {
                closing.push(')');
                current.push(character);
            }
            '[' => {
                closing.push(']');
                current.push(character);
            }
            '{' => {
                closing.push('}');
                current.push(character);
            }
            ')' | ']' | '}' => {
                if closing.last() != Some(&character) {
                    return Err(format!("{label} has an unmatched `{character}`"));
                }
                closing.pop();
                current.push(character);
            }
            other if other.is_whitespace() => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            other => current.push(other),
        }
    }
    if quote.is_some() {
        return Err(format!("{label} has an unterminated quoted string"));
    }
    if !closing.is_empty() {
        return Err(format!("{label} has an unclosed bracket or brace"));
    }
    if !current.is_empty() {
        words.push(current);
    }
    Ok(words)
}

/// Checks top-level command roots reached through `execute ... run`.
///
/// Only `execute` continues into another command. Once `run` reaches any
/// other command, its remaining words are arguments and may legitimately
/// contain the text `run`, `function`, or `return` (for example in `say`).
fn validate_execute_chain(words: &[String]) -> Result<(), String> {
    let mut search_from = 1;
    let mut reachable_command = true;
    while reachable_command {
        let Some(offset) = words[search_from..].iter().position(|word| word == "run") else {
            if search_from == 1 {
                return Err("raw command has `execute` without `run`".to_owned());
            }
            break;
        };
        let run_index = search_from + offset;
        let Some(next) = words.get(run_index + 1).map(String::as_str) else {
            return Err("raw command has `execute ... run` without a command".to_owned());
        };
        if matches!(next, "return" | "function") {
            return Err("`return` and `function` are not allowed as raw command roots".to_owned());
        }
        if next == "execute" {
            search_from = run_index + 2;
        } else {
            reachable_command = false;
        }
    }
    Ok(())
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

//! Name resolution, type checks, and compile-time evaluation for v0.1.

use crate::ast::{
    AssignStmt, AwaitStmt, CallArgValue, CallStmt, CompareOp, Condition, ConstDecl, ExecuteStmt,
    FnDecl, GossipKind, HookDecl, IfStmt, IntExpr, IntOp, LetStmt, LetTextStmt, Name, Path,
    PredicateExpr, Program, ReturnStmt, SelectExpr, SelectorValue, StateDecl, Stmt, TextExpr,
    ValueType, WhileStmt,
};
use crate::diagnostic::{Diagnostic, codes};
use crate::span::Span;
use std::collections::{BTreeMap, BTreeSet};

/// A fully checked v0.1 program.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedProgram {
    /// Validated data-pack namespace.
    pub namespace: String,
    /// Functions in declaration order.
    pub functions: Vec<AnalyzedFunction>,
    /// Tick and event hook declarations in source order.
    pub hooks: Vec<AnalyzedHook>,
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
    /// Statistic threshold watcher specification for `hook stat`.
    pub stat: Option<AnalyzedStatHook>,
    /// Local slot carrying the target-hit signal strength when bound.
    pub payload_slot: Option<u32>,
    /// Persistent hook state declarations.
    pub states: Vec<AnalyzedState>,
    /// Hook body statements.
    pub body: Vec<AnalyzedStmt>,
    /// Total local slots including state slots.
    pub local_count: u32,
    /// Runtime anchor slots allocated by this hook.
    pub anchor_count: u32,
    /// Source span.
    pub span: Span,
}

/// A checked per-player vanilla statistic threshold hook.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedStatHook {
    /// Statistic resource location, such as `minecraft:tune_noteblock`.
    pub stat_id: String,
    /// Threshold which fires the body once per player.
    pub threshold: i32,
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

/// One checked function and its compile-time choices.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalyzedFunction {
    /// Function name, without the namespace prefix.
    pub name: String,
    /// Whether the function is exported at `namespace:name`.
    pub public: bool,
    /// Statements in source order.
    pub statements: Vec<AnalyzedStmt>,
    /// Number of runtime local slots allocated for this function.
    pub local_count: u32,
    /// Number of leading local slots that are function parameters.
    pub parameter_count: u32,
    /// Number of runtime anchor slots allocated for this function.
    pub anchor_count: u32,
    /// Whether the function returns an Int through the result slot.
    pub returns_int: bool,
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
    /// Suspend the main coroutine for a compile-time number of ticks.
    Wait {
        /// Tick count in `1..=1_000_000`.
        ticks: u32,
        /// Source span.
        span: Span,
    },
    /// Call another function in the same namespace.
    Call {
        /// Callee function name.
        function: String,
        /// Checked integer arguments in source order.
        arguments: Vec<AnalyzedIntExpr>,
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
    /// Return a value from a pure Int function.
    Return {
        /// Checked return expression.
        value: AnalyzedIntExpr,
        /// Source span.
        span: Span,
    },
    /// Invoke a separately generated execute-context block function.
    Execute {
        /// Optional selector for `execute as`.
        selector: Option<String>,
        /// Optional compile-time coordinates for `execute positioned`.
        position: Option<[i32; 3]>,
        /// Optional local anchor slot for `execute at`.
        at_anchor: Option<u32>,
        /// Optional entity selector for `execute at`.
        at_selector: Option<String>,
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
            | Self::FillRelative { span, .. }
            | Self::Translate { span, .. }
            | Self::Wait { span, .. }
            | Self::Call { span, .. }
            | Self::Let { span, .. }
            | Self::Assign { span, .. }
            | Self::If { span, .. }
            | Self::While { span, .. }
            | Self::Return { span, .. }
            | Self::Execute { span, .. }
            | Self::AnchorSpawn { span, .. }
            | Self::AnchorDestroy { span, .. } => *span,
        }
    }
}

/// One component of a runtime mixed `tellraw` message.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AnalyzedTextPart {
    /// Constant text rendered as `{"text":...}`.
    Text(String),
    /// Runtime integer snapshot rendered as a scoreboard text component.
    Score(AnalyzedIntExpr),
}

/// A checked conditional expression.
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
    /// A vanilla villager gossip query, resolved to a scoreboard value.
    Gossip {
        /// Selector for the villager entity.
        villager: String,
        /// Selector for the player whose UUID is matched.
        player: String,
        /// Requested gossip category.
        kind: GossipKind,
    },
    /// Runtime allay duplication cooldown query for one selector.
    AllayDuplicationCooldown {
        /// Resolved entity selector.
        selector: String,
    },
    /// Runtime today restock count query for one villager selector.
    VillagerRestocksToday {
        /// Resolved entity selector.
        selector: String,
    },
    /// Runtime integer NBT query for the current execution entity.
    EntityNbtInt {
        /// NBT path in the current entity.
        path: String,
    },
    /// Current bookshelf power around an enchanting table at fixed coordinates.
    EnchantingPower {
        /// X coordinate.
        x: i32,
        /// Y coordinate.
        y: i32,
        /// Z coordinate.
        z: i32,
    },
    /// Current beacon pyramid level at fixed coordinates.
    BeaconLevel {
        /// X coordinate.
        x: i32,
        /// Y coordinate.
        y: i32,
        /// Z coordinate.
        z: i32,
    },
    /// Current comparator signal of a standard storage container at fixed coordinates.
    StorageSignal {
        /// X coordinate.
        x: i32,
        /// Y coordinate.
        y: i32,
        /// Z coordinate.
        z: i32,
    },
    /// A runtime villager trading level derived from cumulative Xp.
    VillagerLevel(Box<Self>),
    /// Runtime periodic interval of a status effect at an amplifier.
    EffectInterval {
        /// Base interval in game ticks.
        base: i32,
        /// Amplifier expression (0 = level I).
        amplifier: Box<Self>,
    },
    /// Runtime cumulative experience required to reach an experience level.
    TotalXpForLevel(Box<Self>),
    /// Runtime experience dropped on death under default rules.
    XpDroppedOnDeath(Box<Self>),
    /// Runtime instant health/damage delta at an amplifier.
    InstantEffectDelta {
        /// Signed base delta at amplifier 0.
        signed_base: i32,
        /// Amplifier expression (0 = level I).
        amplifier: Box<Self>,
    },
    /// Runtime anvil prior-work penalty after a number of operations.
    AnvilPriorWorkPenalty(Box<Self>),
    /// Runtime weighted pressure plate signal from an entity count.
    WeightedPlateSignal {
        /// Entity count expression.
        count: Box<Self>,
        /// Whether this is the heavy (iron) plate.
        heavy: bool,
    },
    /// Runtime slot count using a compile-time max stack size.
    RequiredSlots {
        /// Vanilla max stack size (1, 16, or 64).
        stack: i32,
        /// Amount expression.
        amount: Box<Self>,
    },
    /// Runtime natural regeneration pulse interval.
    NaturalRegenInterval {
        /// Whether saturation is strictly positive.
        has_saturation: bool,
        /// Whether the player is hurt.
        is_hurt: bool,
        /// Food level expression.
        food_level: Box<Self>,
    },
    /// Runtime llama storage slots from a Strength value.
    LlamaStorageSlots(Box<Self>),
    /// Runtime map side length from a scale level.
    MapScaleSpan(Box<Self>),
    /// Runtime blaze powder count for brewing rounds.
    BlazePowderNeeded(Box<Self>),
    /// Runtime mending experience cost from a durability gap.
    MendingXpCost(Box<Self>),
    /// Runtime moon phase from a whole day index.
    MoonPhase(Box<Self>),
    /// Runtime sleeping players needed from count and percentage.
    SleepersNeeded {
        /// Eligible player count expression.
        player_count: Box<Self>,
        /// `playersSleepingPercentage` expression.
        percentage: Box<Self>,
    },
    /// Runtime nether coordinate scaling.
    NetherScaledCoordinate {
        /// Horizontal coordinate expression.
        coordinate: Box<Self>,
        /// Whether converting from overworld to nether.
        to_nether: bool,
    },
    /// Runtime grindstone merged durability calculation.
    GrindstoneDurability {
        /// Maximum durability expression.
        max_damage: Box<Self>,
        /// First remaining durability expression.
        remaining_a: Box<Self>,
        /// Second remaining durability expression.
        remaining_b: Box<Self>,
    },
    /// Runtime anvil material repair damage result.
    AnvilMaterialRepair {
        /// Maximum durability expression.
        max_damage: Box<Self>,
        /// Current damage expression.
        damage: Box<Self>,
        /// Repair material count expression.
        materials: Box<Self>,
    },
    /// Wrapping unary minus.
    Neg(Box<Self>),
    /// Wrapping arithmetic or guarded floor division/remainder.
    Binary {
        /// Operator.
        op: IntOp,
        /// Left operand.
        left: Box<Self>,
        /// Right operand.
        right: Box<Self>,
    },
    /// Call a pure user function through the static result-slot ABI.
    Call {
        /// Callee function name.
        function: String,
        /// Checked integer arguments in source order.
        arguments: Vec<Self>,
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
    let mut analyzer = Analyzer::new(capabilities.clone());
    analyzer.run(program)
}

struct Analyzer {
    imports: BTreeSet<String>,
    diagnostics: Vec<Diagnostic>,
    local_constants: BTreeMap<String, i32>,
    local_texts: BTreeMap<String, String>,
    top_constants: BTreeMap<String, IntExpr>,
    top_constant_values: BTreeMap<String, i32>,
    top_constant_state: BTreeMap<String, u8>,
    variables: BTreeMap<String, u32>,
    next_local: u32,
    current_function: String,
    returns_int: bool,
    control_depth: usize,
    signatures: BTreeMap<String, FunctionSignature>,
    anchors: BTreeMap<String, u32>,
    next_anchor: u32,
    block_counter: u32,
    generated_functions: Vec<AnalyzedFunction>,
    in_execute_block: bool,
    hook_capabilities: HookCapabilities,
    hook_self_available: bool,
    hook_entity_bindings: BTreeSet<String>,
}

#[derive(Clone, Debug)]
struct FunctionSignature {
    parameter_count: usize,
    returns_int: bool,
}

#[derive(Default)]
struct SelectorParts {
    entity_type: Option<String>,
    excluded_types: BTreeSet<String>,
    tags: BTreeSet<String>,
    scores: BTreeMap<String, (Option<i64>, Option<i64>)>,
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

impl Analyzer {
    const fn new(hook_capabilities: HookCapabilities) -> Self {
        Self {
            imports: BTreeSet::new(),
            diagnostics: Vec::new(),
            local_constants: BTreeMap::new(),
            local_texts: BTreeMap::new(),
            top_constants: BTreeMap::new(),
            top_constant_values: BTreeMap::new(),
            top_constant_state: BTreeMap::new(),
            variables: BTreeMap::new(),
            next_local: 0,
            current_function: String::new(),
            returns_int: false,
            control_depth: 0,
            signatures: BTreeMap::new(),
            anchors: BTreeMap::new(),
            next_anchor: 0,
            block_counter: 0,
            generated_functions: Vec::new(),
            in_execute_block: false,
            hook_capabilities,
            hook_self_available: false,
            hook_entity_bindings: BTreeSet::new(),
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

    fn run(&mut self, program: &Program) -> AnalyzeOutput {
        let namespace = self.check_namespace(program.namespace.as_ref());
        self.collect_imports(program);
        let declared = self.collect_functions(&program.functions, program.namespace.as_ref());
        self.signatures = program
            .functions
            .iter()
            .filter(|function| declared.contains_key(&function.name.text))
            .map(|function| {
                (
                    function.name.text.clone(),
                    FunctionSignature {
                        parameter_count: function.params.len(),
                        returns_int: function.return_type == ValueType::Int,
                    },
                )
            })
            .collect();
        self.collect_constants(&program.constants, &declared);
        let mut functions = Vec::new();
        for function in &program.functions {
            self.local_constants.clear();
            self.local_texts.clear();
            self.variables.clear();
            self.next_local = 0;
            self.anchors.clear();
            self.next_anchor = 0;
            self.current_function.clone_from(&function.name.text);
            self.returns_int = function.return_type == ValueType::Int;
            self.control_depth = 0;
            if function.name.text == "main" && (!function.params.is_empty() || self.returns_int) {
                self.error(
                    codes::INVALID_RETURN,
                    "type",
                    function.name.span,
                    "`main` must be `fn main()` returning Void with no parameters",
                );
            }
            self.bind_parameters(function, &declared);
            let statements = self.check_statements(&function.body.statements, &declared);
            if self.returns_int
                && !statements
                    .iter()
                    .any(|statement| matches!(statement, AnalyzedStmt::Return { .. }))
            {
                self.error(
                    codes::MISSING_RETURN,
                    "type",
                    function.name.span,
                    format!(
                        "pure Int function `{}` needs a top-level return",
                        function.name.text
                    ),
                );
            }
            functions.push(AnalyzedFunction {
                name: function.name.text.clone(),
                public: function.public,
                statements,
                local_count: self.next_local,
                parameter_count: u32::try_from(function.params.len()).unwrap_or(u32::MAX),
                anchor_count: self.next_anchor,
                returns_int: self.returns_int,
                span: function.span,
            });
        }
        let mut hooks = Vec::new();
        for (index, hook) in program.hooks.iter().enumerate() {
            if let Some(checked) = self.check_hook(hook, index, &declared) {
                hooks.push(checked);
            }
        }
        functions.extend(std::mem::take(&mut self.generated_functions));
        // Rebuild call edges after statements hold their resolved targets.
        let calls = collect_call_edges(&functions);
        self.check_recursion(&calls);
        let analyzed = if self.diagnostics.is_empty() {
            namespace.map(|namespace| AnalyzedProgram {
                namespace,
                functions,
                hooks,
            })
        } else {
            None
        };
        AnalyzeOutput {
            analyzed,
            diagnostics: std::mem::take(&mut self.diagnostics),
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
            let valid_name = self.validate_function_name(&function.name);
            if declared.contains_key(&function.name.text) {
                if function.name.text != "main" {
                    self.error(
                        codes::DUPLICATE_FUNCTION,
                        "name",
                        function.name.span,
                        format!("duplicate function `{}`", function.name.text),
                    );
                }
            } else if valid_name {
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
        if valid_start && valid_rest && !reserved {
            return true;
        }
        let message = if reserved {
            format!("function name `{text}` is reserved")
        } else {
            format!("invalid function name `{text}`")
        };
        self.diagnostics.push(
            Diagnostic::error(codes::INVALID_FUNCTION_NAME, "name", name.span, message).with_note(
                "use lowercase ASCII letters, digits, `_`, or `-`; start with a lowercase letter or `_`",
            ),
        );
        false
    }

    fn collect_constants(&mut self, constants: &[ConstDecl], functions: &BTreeMap<String, bool>) {
        self.top_constants.clear();
        self.top_constant_values.clear();
        self.top_constant_state.clear();
        for declaration in constants {
            let name = declaration.name.text.clone();
            if !self.validate_constant_name(&declaration.name) {
                continue;
            }
            if self.top_constants.contains_key(&name) || functions.contains_key(&name) {
                self.error(
                    codes::DUPLICATE_CONSTANT,
                    "name",
                    declaration.name.span,
                    format!("constant `{name}` conflicts with an existing declaration"),
                );
                continue;
            }
            self.top_constants.insert(name, declaration.value.clone());
        }
        let names: Vec<String> = self.top_constants.keys().cloned().collect();
        for name in names {
            let span = Span::point(0);
            let _ = self.resolve_top_constant(&name, span);
        }
    }

    fn validate_constant_name(&mut self, name: &Name) -> bool {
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
            format!("constant name `{text}` is reserved")
        } else {
            format!("invalid constant name `{text}`")
        };
        self.error(codes::INVALID_CONSTANT_NAME, "name", name.span, message);
        false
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
            || self.variables.contains_key(&name)
            || self.anchors.contains_key(&name)
            || self.top_constants.contains_key(&name)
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
        if let Some(value) = self.evaluate(&declaration.value) {
            self.local_constants.insert(name, value);
        }
    }

    fn bind_parameters(&mut self, function: &FnDecl, declared: &BTreeMap<String, bool>) {
        for parameter in &function.params {
            if parameter.ty != ValueType::Int {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    parameter.span,
                    "only `Int` parameters are supported",
                );
            }
            let name = parameter.name.text.as_str();
            if !self.validate_variable_name(&parameter.name) {
                continue;
            }
            if self.variables.contains_key(name)
                || self.anchors.contains_key(name)
                || self.local_constants.contains_key(name)
                || self.top_constants.contains_key(name)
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
            self.variables.insert(name.to_owned(), slot);
        }
    }

    fn check_statements(
        &mut self,
        statements: &[Stmt],
        declared: &BTreeMap<String, bool>,
    ) -> Vec<AnalyzedStmt> {
        let mut checked = Vec::new();
        for statement in statements {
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
                    if self.current_function != "main" {
                        self.error(
                            codes::INVALID_AWAIT,
                            "type",
                            await_statement.span,
                            "`await` is only allowed in `fn main()` in v0.1",
                        );
                    }
                    if let Some(statement) = self.check_await(await_statement) {
                        checked.push(statement);
                    }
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
                Stmt::State(declaration) => {
                    self.error(
                        codes::INVALID_HOOK,
                        "name",
                        declaration.span,
                        "`state` declarations must appear before executable statements at the start of a hook body",
                    );
                }
            }
        }
        checked
    }

    fn check_hook(
        &mut self,
        hook: &HookDecl,
        index: usize,
        declared: &BTreeMap<String, bool>,
    ) -> Option<AnalyzedHook> {
        let event = hook.event.joined();
        let period = self.validate_hook_declaration(hook)?;
        let stat = if event == "stat" {
            Some(self.analyze_stat_hook(hook)?)
        } else {
            None
        };
        let function_name = format!("__bs_hook_{index}");
        let saved_variables = self.variables.clone();
        let saved_constants = self.local_constants.clone();
        let saved_texts = self.local_texts.clone();
        let saved_anchors = self.anchors.clone();
        let saved_next_local = self.next_local;
        let saved_next_anchor = self.next_anchor;
        let saved_current_function = self.current_function.clone();
        let saved_returns_int = self.returns_int;
        let saved_control_depth = self.control_depth;
        let saved_in_execute_block = self.in_execute_block;
        let saved_hook_self_available = self.hook_self_available;
        let saved_hook_entity_bindings = self.hook_entity_bindings.clone();
        self.local_constants.clear();
        self.local_texts.clear();
        self.variables.clear();
        self.anchors.clear();
        self.next_local = 0;
        self.next_anchor = 0;
        self.current_function.clone_from(&function_name);
        self.returns_int = false;
        self.control_depth = 0;
        self.in_execute_block = false;
        self.hook_self_available = event != "tick";
        self.hook_entity_bindings.clear();
        if let Some(binding) = hook.bindings.first()
            && let Some(name) = &binding.name
        {
            self.hook_entity_bindings.insert(name.text.clone());
        }
        let payload_slot = if matches!(
            event.as_str(),
            "player.target_hit" | "block.bee_nest_destroyed"
        ) && let Some(binding) = hook.bindings.get(1)
            && let Some(name) = &binding.name
        {
            let slot = self.next_local;
            self.variables.insert(name.text.clone(), slot);
            self.next_local += 1;
            Some(slot)
        } else {
            None
        };
        let mut states = Vec::new();
        let mut first_body = 0_usize;
        while let Some(Stmt::State(declaration)) = hook.body.statements.get(first_body) {
            self.check_hook_state(declaration, declared, &mut states);
            first_body += 1;
        }
        let body = self.check_statements(&hook.body.statements[first_body..], declared);
        let local_count = self.next_local;
        let anchor_count = self.next_anchor;
        self.variables = saved_variables;
        self.local_constants = saved_constants;
        self.local_texts = saved_texts;
        self.anchors = saved_anchors;
        self.next_local = saved_next_local;
        self.next_anchor = saved_next_anchor;
        self.current_function = saved_current_function;
        self.returns_int = saved_returns_int;
        self.control_depth = saved_control_depth;
        self.in_execute_block = saved_in_execute_block;
        self.hook_self_available = saved_hook_self_available;
        self.hook_entity_bindings = saved_hook_entity_bindings;
        Some(AnalyzedHook {
            function_name,
            event,
            period,
            stat,
            payload_slot,
            states,
            body,
            local_count,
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
        })
    }

    fn validate_hook_declaration(&mut self, hook: &HookDecl) -> Option<u32> {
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
                return None;
            }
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
        Some(period)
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
            || self.top_constants.contains_key(name)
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
        self.variables.insert(name.to_owned(), slot);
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
        let outer_anchors = self.anchors.clone();
        self.control_depth += 1;
        let then_branch = self.check_statements(&statement.then_branch.statements, declared);
        self.variables = outer_variables.clone();
        self.local_constants = outer_constants.clone();
        self.local_texts = outer_texts.clone();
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
        let condition = self.analyze_condition(&statement.condition)?;
        let outer_variables = self.variables.clone();
        let outer_constants = self.local_constants.clone();
        let outer_texts = self.local_texts.clone();
        let outer_anchors = self.anchors.clone();
        self.control_depth += 1;
        let body = self.check_statements(&statement.body.statements, declared);
        self.control_depth -= 1;
        self.variables = outer_variables;
        self.local_constants = outer_constants;
        self.local_texts = outer_texts;
        self.anchors = outer_anchors;
        Some(AnalyzedStmt::While {
            condition,
            body,
            span: statement.span,
        })
    }

    fn check_return(&mut self, statement: &ReturnStmt) -> Option<AnalyzedStmt> {
        if !self.returns_int {
            self.error(
                codes::INVALID_RETURN,
                "type",
                statement.span,
                "`return` is only supported in pure Int functions; Void procedures fall through",
            );
            return None;
        }
        if self.control_depth > 0 {
            self.error(
                codes::UNSUPPORTED,
                "semantic",
                statement.span,
                "`return` inside if or while is not supported yet",
            );
            return None;
        }
        let Some(expression) = &statement.value else {
            self.error(
                codes::INVALID_RETURN,
                "type",
                statement.span,
                "a pure Int function must return an Int value",
            );
            return None;
        };
        let value = self.analyze_runtime_expr(expression)?;
        Some(AnalyzedStmt::Return {
            value,
            span: statement.span,
        })
    }

    fn check_execute(
        &mut self,
        statement: &ExecuteStmt,
        declared: &BTreeMap<String, bool>,
    ) -> Option<AnalyzedStmt> {
        if self.returns_int {
            self.error(
                codes::PURITY_VIOLATION,
                "type",
                statement.span,
                "pure Int functions cannot contain execute blocks",
            );
            return None;
        }
        let selector = match &statement.selector {
            Some(value) => Some(self.resolve_selector(value)?),
            None => None,
        };
        let position = if let Some([x, y, z]) = &statement.position {
            Some([self.evaluate(x)?, self.evaluate(y)?, self.evaluate(z)?])
        } else {
            None
        };
        let mut at_anchor = None;
        let mut at_selector = None;
        if let Some(target) = &statement.at {
            match target {
                SelectorValue::Binding(name) if self.anchors.contains_key(&name.text) => {
                    at_anchor = self.anchors.get(&name.text).copied();
                }
                _ => {
                    at_selector = Some(self.resolve_selector(target)?);
                }
            }
        }
        let function = format!("__bs_block_{}", self.block_counter);
        self.block_counter += 1;
        let saved_variables = self.variables.clone();
        let saved_constants = self.local_constants.clone();
        let saved_texts = self.local_texts.clone();
        let saved_anchors = self.anchors.clone();
        let saved_next_local = self.next_local;
        let saved_next_anchor = self.next_anchor;
        let saved_current_function = self.current_function.clone();
        let saved_returns_int = self.returns_int;
        let saved_control_depth = self.control_depth;
        let saved_in_execute_block = self.in_execute_block;
        self.variables.clear();
        self.anchors.clear();
        self.next_local = 0;
        self.next_anchor = 0;
        self.current_function.clone_from(&function);
        self.returns_int = false;
        self.control_depth = 0;
        self.in_execute_block = true;
        let body = self.check_statements(&statement.body.statements, declared);
        let local_count = self.next_local;
        let anchor_count = self.next_anchor;
        self.generated_functions.push(AnalyzedFunction {
            name: function.clone(),
            public: false,
            statements: body,
            local_count,
            parameter_count: 0,
            anchor_count,
            returns_int: false,
            span: statement.span,
        });
        self.variables = saved_variables;
        self.local_constants = saved_constants;
        self.local_texts = saved_texts;
        self.anchors = saved_anchors;
        self.next_local = saved_next_local;
        self.next_anchor = saved_next_anchor;
        self.current_function = saved_current_function;
        self.returns_int = saved_returns_int;
        self.control_depth = saved_control_depth;
        self.in_execute_block = saved_in_execute_block;
        Some(AnalyzedStmt::Execute {
            selector,
            position,
            at_anchor,
            at_selector,
            function,
            span: statement.span,
        })
    }

    fn resolve_selector(&mut self, value: &SelectorValue) -> Option<String> {
        match value {
            SelectorValue::Literal(selector) => Some(selector.clone()),
            SelectorValue::Binding(name) => {
                if self.hook_entity_bindings.contains(&name.text) {
                    Some("@s".to_owned())
                } else {
                    self.error(
                        codes::UNKNOWN_VARIABLE,
                        "name",
                        name.span,
                        format!("unknown hook entity binding `{}`", name.text),
                    );
                    None
                }
            }
            SelectorValue::Select(select) => self.compile_select(select),
        }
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
        if arguments.is_empty() {
            Some(select.base.clone())
        } else {
            Some(format!("{}[{}]", select.base, arguments.join(",")))
        }
    }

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

    fn selector_bound_uses_runtime_local(&self, value: &IntExpr) -> bool {
        match value {
            IntExpr::Constant(path) => {
                path.segments.len() == 1 && self.variables.contains_key(&path.segments[0].text)
            }
            IntExpr::Neg { operand, .. } => self.selector_bound_uses_runtime_local(operand),
            IntExpr::Group { inner, .. } => self.selector_bound_uses_runtime_local(inner),
            IntExpr::Binary { left, right, .. } => {
                self.selector_bound_uses_runtime_local(left)
                    || self.selector_bound_uses_runtime_local(right)
            }
            IntExpr::VillagerLevel { xp, .. } => self.selector_bound_uses_runtime_local(xp),
            IntExpr::EffectInterval { amplifier, .. }
            | IntExpr::InstantEffectDelta { amplifier, .. } => {
                self.selector_bound_uses_runtime_local(amplifier)
            }
            IntExpr::TotalXpForLevel { level, .. }
            | IntExpr::AnvilPriorWorkPenalty {
                operations: level, ..
            }
            | IntExpr::WeightedPlateSignal { count: level, .. }
            | IntExpr::RequiredSlots { amount: level, .. }
            | IntExpr::NaturalRegenInterval {
                food_level: level, ..
            }
            | IntExpr::LlamaStorageSlots {
                strength: level, ..
            }
            | IntExpr::MapScaleSpan { scale: level, .. }
            | IntExpr::XpDroppedOnDeath { level, .. }
            | IntExpr::BlazePowderNeeded {
                brew_rounds: level, ..
            }
            | IntExpr::MendingXpCost {
                durability_missing: level,
                ..
            }
            | IntExpr::MoonPhase {
                day_index: level, ..
            }
            | IntExpr::NetherScaledCoordinate {
                coordinate: level, ..
            } => self.selector_bound_uses_runtime_local(level),
            IntExpr::SleepersNeeded {
                player_count,
                percentage,
                ..
            } => {
                self.selector_bound_uses_runtime_local(player_count)
                    || self.selector_bound_uses_runtime_local(percentage)
            }
            IntExpr::GrindstoneDurability {
                max_damage,
                remaining_a,
                remaining_b,
                ..
            }
            | IntExpr::AnvilMaterialRepair {
                max_damage,
                damage: remaining_a,
                materials: remaining_b,
                ..
            } => {
                self.selector_bound_uses_runtime_local(max_damage)
                    || self.selector_bound_uses_runtime_local(remaining_a)
                    || self.selector_bound_uses_runtime_local(remaining_b)
            }
            IntExpr::Literal { .. }
            | IntExpr::Call { .. }
            | IntExpr::Gossip(_)
            | IntExpr::AllayDuplicationCooldown(_)
            | IntExpr::VillagerRestocksToday(_)
            | IntExpr::EntityNbtInt { .. }
            | IntExpr::VibrationFrequency { .. }
            | IntExpr::Enchantability { .. }
            | IntExpr::MaxDurability { .. }
            | IntExpr::FuelBurnTime { .. }
            | IntExpr::CompostChance { .. }
            | IntExpr::FluidTickDelay { .. }
            | IntExpr::FoodNutrition { .. }
            | IntExpr::MaxEnchantmentLevel { .. }
            | IntExpr::BrewablePotionDuration { .. }
            | IntExpr::MaxStackSize { .. }
            | IntExpr::ToolTierLevel { .. }
            | IntExpr::TotemEffectDuration { .. }
            | IntExpr::EnchantingPower { .. }
            | IntExpr::BeaconLevel { .. }
            | IntExpr::StorageSignal { .. } => false,
        }
    }

    #[allow(clippy::too_many_lines)]
    fn analyze_condition(&mut self, condition: &Condition) -> Option<AnalyzedCondition> {
        match condition {
            Condition::Bool { value, .. } => Some(AnalyzedCondition::Bool(*value)),
            Condition::PistonPushable { block, span } => {
                let Some(pushable) = crate::piston::is_pushable(block) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        format!("unknown Minecraft Java 1.20.1 block state `{block}`"),
                    );
                    return None;
                };
                Some(AnalyzedCondition::Bool(pushable))
            }
            Condition::PotionCanBeUpgraded { effect, span } => {
                let Some(upgradeable) = potion_can_be_upgraded(effect) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        format!(
                            "`{effect}` is not a base brewable potion in vanilla Minecraft 1.20.1"
                        ),
                    );
                    return None;
                };
                Some(AnalyzedCondition::Bool(upgradeable))
            }
            Condition::TreasureEnchantment { enchantment, span } => {
                let Some(treasure) = is_treasure_enchantment(enchantment) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 enchantment `{enchantment}`"),
                    );
                    return None;
                };
                Some(AnalyzedCondition::Bool(treasure))
            }
            Condition::IsRepairMaterial {
                item,
                material,
                span,
            } => {
                let Some(valid) = is_repair_material(item, material) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        format!(
                            "unknown vanilla Minecraft 1.20.1 item in repair material pair `{item}`, `{material}`"
                        ),
                    );
                    return None;
                };
                Some(AnalyzedCondition::Bool(valid))
            }
            Condition::IsArthropod { entity_type, span } => {
                let Some(arthropod) = is_arthropod(entity_type) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 entity type `{entity_type}`"),
                    );
                    return None;
                };
                Some(AnalyzedCondition::Bool(arthropod))
            }
            Condition::IsProfessionWorkstation {
                profession,
                block,
                span,
            } => {
                let Some(valid) = is_profession_workstation(profession, block) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        format!(
                            "unknown villager profession or block in `{profession}`, `{block}`"
                        ),
                    );
                    return None;
                };
                Some(AnalyzedCondition::Bool(valid))
            }
            Condition::Compare {
                left,
                op,
                right,
                span: _,
            } => {
                let left = self.analyze_runtime_expr(left)?;
                let right = self.analyze_runtime_expr(right)?;
                if let (
                    AnalyzedIntExpr::Literal(left_literal),
                    AnalyzedIntExpr::Literal(right_literal),
                ) = (&left, &right)
                {
                    return Some(AnalyzedCondition::Bool(compare_ints(
                        *op,
                        *left_literal,
                        *right_literal,
                    )));
                }
                Some(AnalyzedCondition::Compare {
                    op: *op,
                    left,
                    right,
                })
            }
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
            || self.top_constants.contains_key(name)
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
        if let IntExpr::Call { callee, args, .. } = &statement.value
            && matches!(self.anchor_builtin(callee), Some(AnchorBuiltin::Spawn))
        {
            return self.check_anchor_spawn(statement, args);
        }
        let value = self.analyze_runtime_expr(&statement.value)?;
        let slot = self.next_local;
        self.next_local += 1;
        self.variables.insert(name.to_owned(), slot);
        Some(AnalyzedStmt::Let {
            slot,
            value,
            span: statement.span,
        })
    }

    fn evaluate_text_expr(&mut self, expression: &TextExpr) -> Option<String> {
        match expression {
            TextExpr::Literal { value, .. } => Some(value.clone()),
            TextExpr::SuspiciousStewEffect { flower, span } => {
                let Some(effect) = suspicious_stew_effect(flower) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 item `{flower}`"),
                    );
                    return None;
                };
                Some(effect.to_owned())
            }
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
                    if self.variables.contains_key(name) || self.anchors.contains_key(name) {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            *span,
                            format!(
                                "string concatenation requires compile-time values; runtime local `{name}` cannot be converted to text because Minecraft 1.20.1 has no mutable string variables"
                            ),
                        );
                        return None;
                    }
                }
                self.evaluate(value).map(|number| number.to_string())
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
            || self.top_constants.contains_key(name)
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
        args: &[IntExpr],
    ) -> Option<AnalyzedStmt> {
        if self.returns_int {
            self.error(
                codes::PURITY_VIOLATION,
                "type",
                statement.span,
                "pure Int functions cannot spawn runtime anchors",
            );
            return None;
        }
        if args.len() != 3 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`anchor.spawn` expects three compile-time integer coordinates",
            );
            return None;
        }
        let x = self.evaluate(&args[0])?;
        let y = self.evaluate(&args[1])?;
        let z = self.evaluate(&args[2])?;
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

    fn check_assign(&mut self, statement: &AssignStmt) -> Option<AnalyzedStmt> {
        if self.local_texts.contains_key(&statement.name.text) {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                statement.name.span,
                format!(
                    "compile-time string `{}` cannot be assigned at runtime; Minecraft 1.20.1 has no mutable string variables",
                    statement.name.text
                ),
            );
            return None;
        }
        let Some(slot) = self.variables.get(&statement.name.text).copied() else {
            self.error(
                codes::UNKNOWN_VARIABLE,
                "name",
                statement.name.span,
                format!("unknown runtime local `{}`", statement.name.text),
            );
            return None;
        };
        let value = self.analyze_runtime_expr(&statement.value)?;
        Some(AnalyzedStmt::Assign {
            slot,
            value,
            span: statement.span,
        })
    }

    fn analyze_instant_effect_delta(
        &mut self,
        effect: &str,
        amplifier: &IntExpr,
        undead: bool,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let signed_base = instant_effect_signed_base(effect, undead);
        let amplifier = self.analyze_runtime_expr(amplifier)?;
        if signed_base == 0 {
            return Some(AnalyzedIntExpr::Literal(0));
        }
        match amplifier {
            AnalyzedIntExpr::Literal(value) => {
                if value < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "instant_effect_delta amplifier must be nonnegative",
                    );
                    return None;
                }
                let Some(delta) = instant_effect_delta_value(signed_base, value) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "instant_effect_delta result overflows a 32-bit integer",
                    );
                    return None;
                };
                Some(AnalyzedIntExpr::Literal(delta))
            }
            other => Some(AnalyzedIntExpr::InstantEffectDelta {
                signed_base,
                amplifier: Box::new(other),
            }),
        }
    }

    fn analyze_sleepers_needed(
        &mut self,
        player_count: &IntExpr,
        percentage: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let player_count = self.analyze_runtime_expr(player_count)?;
        let percentage = self.analyze_runtime_expr(percentage)?;
        if let AnalyzedIntExpr::Literal(value) = &player_count
            && *value < 0
        {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                span,
                "sleepers_needed requires nonnegative player_count",
            );
            return None;
        }
        if let AnalyzedIntExpr::Literal(value) = &percentage
            && !(1..=100).contains(value)
        {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                span,
                "sleepers_needed requires sleeping_percentage in 1..=100",
            );
            return None;
        }
        if let (AnalyzedIntExpr::Literal(player_count), AnalyzedIntExpr::Literal(percentage)) =
            (&player_count, &percentage)
        {
            let Some(value) = sleepers_needed_value(*player_count, *percentage) else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "sleepers_needed result overflows a 32-bit integer",
                );
                return None;
            };
            return Some(AnalyzedIntExpr::Literal(value));
        }
        Some(AnalyzedIntExpr::SleepersNeeded {
            player_count: Box::new(player_count),
            percentage: Box::new(percentage),
        })
    }

    fn analyze_nether_scaled_coordinate(
        &mut self,
        coordinate: &IntExpr,
        to_nether: bool,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let coordinate = self.analyze_runtime_expr(coordinate)?;
        if let AnalyzedIntExpr::Literal(value) = &coordinate {
            let Some(scaled) = nether_scaled_coordinate_value(*value, to_nether) else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "nether_scaled_coordinate result overflows a 32-bit integer",
                );
                return None;
            };
            return Some(AnalyzedIntExpr::Literal(scaled));
        }
        Some(AnalyzedIntExpr::NetherScaledCoordinate {
            coordinate: Box::new(coordinate),
            to_nether,
        })
    }

    fn analyze_moon_phase(&mut self, day_index: &IntExpr, span: Span) -> Option<AnalyzedIntExpr> {
        let day_index = self.analyze_runtime_expr(day_index)?;
        if let AnalyzedIntExpr::Literal(value) = &day_index {
            if *value < 0 {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "moon_phase requires nonnegative day_index",
                );
                return None;
            }
            return Some(AnalyzedIntExpr::Literal(*value % 8));
        }
        Some(AnalyzedIntExpr::MoonPhase(Box::new(day_index)))
    }

    fn analyze_mending_xp_cost(
        &mut self,
        durability_missing: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let durability_missing = self.analyze_runtime_expr(durability_missing)?;
        if let AnalyzedIntExpr::Literal(value) = &durability_missing {
            if *value < 0 {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "mending_xp_cost requires nonnegative durability_missing",
                );
                return None;
            }
            return Some(AnalyzedIntExpr::Literal(mending_xp_cost_value(*value)));
        }
        Some(AnalyzedIntExpr::MendingXpCost(Box::new(durability_missing)))
    }

    fn analyze_blaze_powder_needed(
        &mut self,
        brew_rounds: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let brew_rounds = self.analyze_runtime_expr(brew_rounds)?;
        if let AnalyzedIntExpr::Literal(value) = &brew_rounds {
            if *value < 0 {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "blaze_powder_needed requires nonnegative brew_rounds",
                );
                return None;
            }
            return Some(AnalyzedIntExpr::Literal(
                blaze_powder_needed_value(*value).unwrap_or(0),
            ));
        }
        Some(AnalyzedIntExpr::BlazePowderNeeded(Box::new(brew_rounds)))
    }

    fn analyze_map_scale_span(&mut self, scale: &IntExpr, span: Span) -> Option<AnalyzedIntExpr> {
        let scale = self.analyze_runtime_expr(scale)?;
        if let AnalyzedIntExpr::Literal(value) = &scale {
            if !(0..=4).contains(value) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "map_scale_span scale must be in 0..=4",
                );
                return None;
            }
            return Some(AnalyzedIntExpr::Literal(128 << *value));
        }
        Some(AnalyzedIntExpr::MapScaleSpan(Box::new(scale)))
    }

    fn analyze_llama_storage_slots(
        &mut self,
        strength: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let strength = self.analyze_runtime_expr(strength)?;
        if let AnalyzedIntExpr::Literal(value) = &strength {
            if !(1..=5).contains(value) {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "llama_storage_slots strength must be in 1..=5",
                );
                return None;
            }
            return Some(AnalyzedIntExpr::Literal(*value * 3));
        }
        Some(AnalyzedIntExpr::LlamaStorageSlots(Box::new(strength)))
    }

    fn analyze_natural_regen_interval(
        &mut self,
        food_level: &IntExpr,
        has_saturation: bool,
        is_hurt: bool,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let food_level = self.analyze_runtime_expr(food_level)?;
        if let AnalyzedIntExpr::Literal(value) = &food_level {
            if *value < 0 {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "natural_regen_interval requires a nonnegative food level",
                );
                return None;
            }
            return Some(AnalyzedIntExpr::Literal(natural_regen_interval_value(
                *value,
                has_saturation,
                is_hurt,
            )));
        }
        if !is_hurt {
            return Some(AnalyzedIntExpr::Literal(0));
        }
        Some(AnalyzedIntExpr::NaturalRegenInterval {
            has_saturation,
            is_hurt,
            food_level: Box::new(food_level),
        })
    }

    fn analyze_required_slots(
        &mut self,
        item: &str,
        amount: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let Some(stack) = max_stack_size(item) else {
            self.error(
                codes::INVALID_ARGUMENT,
                "const",
                span,
                format!("unknown vanilla Minecraft 1.20.1 item `{item}`"),
            );
            return None;
        };
        let amount = self.analyze_runtime_expr(amount)?;
        match amount {
            AnalyzedIntExpr::Literal(value) => {
                if value < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "required_slots requires a nonnegative amount",
                    );
                    return None;
                }
                let Some(slots) = required_slots_value(value, stack) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "required_slots result overflows a 32-bit integer",
                    );
                    return None;
                };
                Some(AnalyzedIntExpr::Literal(slots))
            }
            other => Some(AnalyzedIntExpr::RequiredSlots {
                stack,
                amount: Box::new(other),
            }),
        }
    }

    fn analyze_weighted_plate_signal(
        &mut self,
        count: &IntExpr,
        heavy: bool,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let count = self.analyze_runtime_expr(count)?;
        match count {
            AnalyzedIntExpr::Literal(value) => {
                if value < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "weighted_plate_signal requires a nonnegative entity count",
                    );
                    return None;
                }
                Some(AnalyzedIntExpr::Literal(weighted_plate_signal_value(
                    value, heavy,
                )))
            }
            other => Some(AnalyzedIntExpr::WeightedPlateSignal {
                count: Box::new(other),
                heavy,
            }),
        }
    }

    fn analyze_anvil_material_repair(
        &mut self,
        max_damage: &IntExpr,
        damage: &IntExpr,
        materials: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let max_damage = self.analyze_runtime_expr(max_damage)?;
        let damage = self.analyze_runtime_expr(damage)?;
        let materials = self.analyze_runtime_expr(materials)?;
        if let (
            AnalyzedIntExpr::Literal(max),
            AnalyzedIntExpr::Literal(damage),
            AnalyzedIntExpr::Literal(materials),
        ) = (&max_damage, &damage, &materials)
        {
            if *max <= 0 || *damage < 0 || *damage > *max || *materials < 0 {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "anvil_material_repair requires max_damage > 0, 0 <= damage <= max_damage, materials >= 0",
                );
                return None;
            }
            let Some(value) = anvil_material_repair_value(*max, *damage, *materials) else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "anvil_material_repair result overflows a 32-bit integer",
                );
                return None;
            };
            return Some(AnalyzedIntExpr::Literal(value));
        }
        Some(AnalyzedIntExpr::AnvilMaterialRepair {
            max_damage: Box::new(max_damage),
            damage: Box::new(damage),
            materials: Box::new(materials),
        })
    }

    fn analyze_grindstone_durability(
        &mut self,
        max_damage: &IntExpr,
        remaining_a: &IntExpr,
        remaining_b: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let max_damage = self.analyze_runtime_expr(max_damage)?;
        let remaining_a = self.analyze_runtime_expr(remaining_a)?;
        let remaining_b = self.analyze_runtime_expr(remaining_b)?;
        if let (
            AnalyzedIntExpr::Literal(max),
            AnalyzedIntExpr::Literal(a),
            AnalyzedIntExpr::Literal(b),
        ) = (&max_damage, &remaining_a, &remaining_b)
        {
            if *max <= 0 || *a < 0 || *b < 0 || *a > *max || *b > *max {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "grindstone_durability requires positive max_damage and 0 <= remaining <= max_damage",
                );
                return None;
            }
            let Some(value) = grindstone_durability_value(*max, *a, *b) else {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "grindstone_durability result overflows a 32-bit integer",
                );
                return None;
            };
            return Some(AnalyzedIntExpr::Literal(value));
        }
        Some(AnalyzedIntExpr::GrindstoneDurability {
            max_damage: Box::new(max_damage),
            remaining_a: Box::new(remaining_a),
            remaining_b: Box::new(remaining_b),
        })
    }

    fn analyze_anvil_prior_work_penalty(
        &mut self,
        operations: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let operations = self.analyze_runtime_expr(operations)?;
        match operations {
            AnalyzedIntExpr::Literal(value) => {
                if value < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "anvil_prior_work_penalty requires nonnegative operations",
                    );
                    return None;
                }
                let Some(penalty) = anvil_prior_work_penalty_value(value) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "anvil_prior_work_penalty result overflows a 32-bit integer",
                    );
                    return None;
                };
                Some(AnalyzedIntExpr::Literal(penalty))
            }
            other => Some(AnalyzedIntExpr::AnvilPriorWorkPenalty(Box::new(other))),
        }
    }

    fn analyze_xp_dropped_on_death(
        &mut self,
        level: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let level = self.analyze_runtime_expr(level)?;
        if let AnalyzedIntExpr::Literal(value) = &level {
            if *value < 0 {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    span,
                    "xp_dropped_on_death requires a nonnegative level",
                );
                return None;
            }
            return Some(AnalyzedIntExpr::Literal(xp_dropped_on_death_value(*value)));
        }
        Some(AnalyzedIntExpr::XpDroppedOnDeath(Box::new(level)))
    }

    fn analyze_total_xp_for_level(
        &mut self,
        level: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let level = self.analyze_runtime_expr(level)?;
        match level {
            AnalyzedIntExpr::Literal(value) => {
                if value < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "total_xp_for_level requires a nonnegative level",
                    );
                    return None;
                }
                let Some(total) = total_xp_for_level_value(value) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "total_xp_for_level result overflows a 32-bit integer",
                    );
                    return None;
                };
                Some(AnalyzedIntExpr::Literal(total))
            }
            other => Some(AnalyzedIntExpr::TotalXpForLevel(Box::new(other))),
        }
    }

    fn analyze_effect_interval(
        &mut self,
        effect: &str,
        amplifier: &IntExpr,
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        let base = effect_interval_base(effect);
        let amplifier = self.analyze_runtime_expr(amplifier)?;
        if base == 0 {
            return Some(AnalyzedIntExpr::Literal(0));
        }
        match amplifier {
            AnalyzedIntExpr::Literal(value) => {
                if value < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        span,
                        "effect_interval amplifier must be nonnegative",
                    );
                    return None;
                }
                Some(AnalyzedIntExpr::Literal(effect_interval_value(base, value)))
            }
            other => Some(AnalyzedIntExpr::EffectInterval {
                base,
                amplifier: Box::new(other),
            }),
        }
    }

    fn analyze_villager_level(&mut self, xp: &IntExpr) -> Option<AnalyzedIntExpr> {
        let xp = self.analyze_runtime_expr(xp)?;
        match xp {
            AnalyzedIntExpr::Literal(value) => {
                Some(AnalyzedIntExpr::Literal(villager_level_value(value)))
            }
            other => Some(AnalyzedIntExpr::VillagerLevel(Box::new(other))),
        }
    }

    // The explicit per-expression match arms are kept together for readability.
    #[allow(clippy::too_many_lines)]
    fn analyze_runtime_expr(&mut self, expression: &IntExpr) -> Option<AnalyzedIntExpr> {
        match expression {
            IntExpr::Literal { value, .. } => Some(AnalyzedIntExpr::Literal(*value)),
            IntExpr::Constant(path) => {
                if path.segments.len() == 1
                    && let Some(slot) = self.variables.get(&path.segments[0].text)
                {
                    return Some(AnalyzedIntExpr::Local(*slot));
                }
                if path.segments.len() == 2
                    && path.segments[0].text == "player"
                    && path.segments[1].text == "health"
                    && (self.in_execute_block || self.hook_self_available)
                {
                    return Some(AnalyzedIntExpr::PlayerHealth);
                }
                if path.segments.len() == 2
                    && path.segments[0].text == "player"
                    && path.segments[1].text == "y"
                    && (self.in_execute_block || self.hook_self_available)
                {
                    return Some(AnalyzedIntExpr::PlayerY);
                }
                self.evaluate(&IntExpr::Constant(path.clone()))
                    .map(AnalyzedIntExpr::Literal)
            }
            IntExpr::Neg { operand, .. } => {
                let inner = self.analyze_runtime_expr(operand)?;
                match inner {
                    AnalyzedIntExpr::Literal(value) => {
                        Some(AnalyzedIntExpr::Literal(value.wrapping_neg()))
                    }
                    other => Some(AnalyzedIntExpr::Neg(Box::new(other))),
                }
            }
            IntExpr::Group { inner, .. } => self.analyze_runtime_expr(inner),
            IntExpr::Call { callee, args, span } => self.analyze_int_call(callee, args, *span),
            IntExpr::Gossip(expression) => {
                let villager = self.resolve_selector(&expression.villager)?;
                let player = self.resolve_selector(&expression.player)?;
                Some(AnalyzedIntExpr::Gossip {
                    villager,
                    player,
                    kind: expression.kind,
                })
            }
            IntExpr::AllayDuplicationCooldown(expression) => {
                let selector = self.resolve_selector(&expression.selector)?;
                Some(AnalyzedIntExpr::AllayDuplicationCooldown { selector })
            }
            IntExpr::VillagerRestocksToday(expression) => {
                let selector = self.resolve_selector(&expression.selector)?;
                Some(AnalyzedIntExpr::VillagerRestocksToday { selector })
            }
            IntExpr::EntityNbtInt { path, span } => {
                if !is_valid_nbt_path(path) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "type",
                        *span,
                        "entity_nbt_int expects a nonempty NBT path containing only letters, digits, `_`, `.`, `[`, and `]`",
                    );
                    return None;
                }
                Some(AnalyzedIntExpr::EntityNbtInt { path: path.clone() })
            }
            IntExpr::VibrationFrequency { .. }
            | IntExpr::Enchantability { .. }
            | IntExpr::MaxDurability { .. }
            | IntExpr::FuelBurnTime { .. }
            | IntExpr::CompostChance { .. }
            | IntExpr::FluidTickDelay { .. }
            | IntExpr::FoodNutrition { .. }
            | IntExpr::MaxEnchantmentLevel { .. }
            | IntExpr::BrewablePotionDuration { .. }
            | IntExpr::MaxStackSize { .. }
            | IntExpr::ToolTierLevel { .. }
            | IntExpr::TotemEffectDuration { .. } => {
                self.evaluate(expression).map(AnalyzedIntExpr::Literal)
            }
            IntExpr::EnchantingPower { x, y, z, .. } => {
                let (x, y, z) = self.analyze_coordinates(x, y, z)?;
                Some(AnalyzedIntExpr::EnchantingPower { x, y, z })
            }
            IntExpr::BeaconLevel { x, y, z, .. } => {
                let (x, y, z) = self.analyze_coordinates(x, y, z)?;
                Some(AnalyzedIntExpr::BeaconLevel { x, y, z })
            }
            IntExpr::StorageSignal { x, y, z, .. } => {
                let (x, y, z) = self.analyze_coordinates(x, y, z)?;
                Some(AnalyzedIntExpr::StorageSignal { x, y, z })
            }
            IntExpr::VillagerLevel { xp, .. } => self.analyze_villager_level(xp),
            IntExpr::EffectInterval {
                effect,
                amplifier,
                span,
            } => self.analyze_effect_interval(effect, amplifier, *span),
            IntExpr::TotalXpForLevel { level, span } => {
                self.analyze_total_xp_for_level(level, *span)
            }
            IntExpr::XpDroppedOnDeath { level, span } => {
                self.analyze_xp_dropped_on_death(level, *span)
            }
            IntExpr::InstantEffectDelta {
                effect,
                amplifier,
                undead,
                span,
            } => self.analyze_instant_effect_delta(effect, amplifier, *undead, *span),
            IntExpr::AnvilPriorWorkPenalty { operations, span } => {
                self.analyze_anvil_prior_work_penalty(operations, *span)
            }
            IntExpr::GrindstoneDurability {
                max_damage,
                remaining_a,
                remaining_b,
                span,
            } => self.analyze_grindstone_durability(max_damage, remaining_a, remaining_b, *span),
            IntExpr::AnvilMaterialRepair {
                max_damage,
                damage,
                materials,
                span,
            } => self.analyze_anvil_material_repair(max_damage, damage, materials, *span),
            IntExpr::WeightedPlateSignal { count, heavy, span } => {
                self.analyze_weighted_plate_signal(count, *heavy, *span)
            }
            IntExpr::RequiredSlots { item, amount, span } => {
                self.analyze_required_slots(item, amount, *span)
            }
            IntExpr::NaturalRegenInterval {
                food_level,
                has_saturation,
                is_hurt,
                span,
            } => self.analyze_natural_regen_interval(food_level, *has_saturation, *is_hurt, *span),
            IntExpr::LlamaStorageSlots { strength, span } => {
                self.analyze_llama_storage_slots(strength, *span)
            }
            IntExpr::MapScaleSpan { scale, span } => self.analyze_map_scale_span(scale, *span),
            IntExpr::BlazePowderNeeded { brew_rounds, span } => {
                self.analyze_blaze_powder_needed(brew_rounds, *span)
            }
            IntExpr::MendingXpCost {
                durability_missing,
                span,
            } => self.analyze_mending_xp_cost(durability_missing, *span),
            IntExpr::MoonPhase { day_index, span } => self.analyze_moon_phase(day_index, *span),
            IntExpr::NetherScaledCoordinate {
                coordinate,
                to_nether,
                span,
            } => self.analyze_nether_scaled_coordinate(coordinate, *to_nether, *span),
            IntExpr::SleepersNeeded {
                player_count,
                percentage,
                span,
            } => self.analyze_sleepers_needed(player_count, percentage, *span),
            IntExpr::Binary {
                op,
                left,
                right,
                span,
            } => {
                let left_value = self.analyze_runtime_expr(left)?;
                let right_value = self.analyze_runtime_expr(right)?;
                if let (
                    AnalyzedIntExpr::Literal(left_literal),
                    AnalyzedIntExpr::Literal(right_literal),
                ) = (&left_value, &right_value)
                {
                    return self
                        .apply_binary(*op, *left_literal, *right_literal, *span)
                        .map(AnalyzedIntExpr::Literal);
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
                Some(AnalyzedIntExpr::Binary {
                    op: *op,
                    left: Box::new(left_value),
                    right: Box::new(right_value),
                })
            }
        }
    }

    fn analyze_coordinates(
        &mut self,
        x: &IntExpr,
        y: &IntExpr,
        z: &IntExpr,
    ) -> Option<(i32, i32, i32)> {
        Some((self.evaluate(x)?, self.evaluate(y)?, self.evaluate(z)?))
    }

    fn analyze_int_call(
        &mut self,
        callee: &Path,
        args: &[IntExpr],
        span: Span,
    ) -> Option<AnalyzedIntExpr> {
        if callee.segments.len() != 1 {
            self.report_unresolved_call(callee);
            return None;
        }
        let name = callee.segments[0].text.as_str();
        let Some(signature) = self.signatures.get(name).cloned() else {
            self.report_unresolved_call(callee);
            return None;
        };
        if name == "main" {
            self.error(
                codes::INVALID_CALL,
                "type",
                callee.span,
                "`main` cannot be called as an expression",
            );
            return None;
        }
        if !signature.returns_int {
            self.error(
                codes::INVALID_CALL,
                "type",
                callee.span,
                format!(
                    "function `{name}` returns Void and cannot be used in an integer expression"
                ),
            );
            return None;
        }
        if args.len() != signature.parameter_count {
            self.error(
                codes::INVALID_CALL,
                "type",
                span,
                format!(
                    "function `{name}` expects {} argument(s), found {}",
                    signature.parameter_count,
                    args.len()
                ),
            );
            return None;
        }
        let mut arguments = Vec::with_capacity(args.len());
        for argument in args {
            arguments.push(self.analyze_runtime_expr(argument)?);
        }
        Some(AnalyzedIntExpr::Call {
            function: name.to_owned(),
            arguments,
            span,
        })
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

    fn resolve_top_constant(&mut self, name: &str, span: Span) -> Option<i32> {
        if let Some(value) = self.top_constant_values.get(name) {
            return Some(*value);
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
        let expression = self.top_constants.get(name).cloned()?;
        self.top_constant_state.insert(name.to_owned(), 1);
        let value = self.evaluate(&expression);
        self.top_constant_state.insert(name.to_owned(), 2);
        if let Some(value) = value {
            self.top_constant_values.insert(name.to_owned(), value);
        }
        value
    }

    fn check_await(&mut self, statement: &AwaitStmt) -> Option<AnalyzedStmt> {
        match self.lookup_builtin(&statement.callee) {
            Some(Builtin::Wait) => {}
            Some(Builtin::Tellraw | Builtin::Raw | Builtin::FillRelative | Builtin::Translate) => {
                self.error(
                    codes::INVALID_AWAIT,
                    "type",
                    statement.callee.span,
                    "only `wait` can be awaited in v0.1",
                );
                return None;
            }
            None => {
                self.report_unresolved_call(&statement.callee);
                return None;
            }
        }
        let value = self.evaluate(&statement.ticks)?;
        if !(1..=1_000_000).contains(&value) {
            self.error(
                codes::WAIT_RANGE,
                "const",
                statement.ticks.span(),
                "wait ticks must be an integer from 1 through 1,000,000",
            );
            return None;
        }
        Some(AnalyzedStmt::Wait {
            ticks: u32::try_from(value).unwrap_or(1),
            span: statement.span,
        })
    }

    fn check_call(
        &mut self,
        statement: &CallStmt,
        caller: &str,
        declared: &BTreeMap<String, bool>,
    ) -> Option<AnalyzedStmt> {
        if self.returns_int {
            self.error(
                codes::PURITY_VIOLATION,
                "type",
                statement.span,
                "pure Int functions cannot contain command, procedure, or builtin calls",
            );
            return None;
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
                if target.text == "main" && caller != "main" {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        statement.callee.span,
                        "`main` cannot be called from another function",
                    );
                    return None;
                }
                let Some(signature) = self.signatures.get(&target.text).cloned() else {
                    self.report_unresolved_call(&statement.callee);
                    return None;
                };
                if signature.returns_int {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        statement.span,
                        format!(
                            "pure Int function `{}` cannot be called as a statement",
                            target.text
                        ),
                    );
                    return None;
                }
                if statement.args.len() != signature.parameter_count {
                    self.error(
                        codes::INVALID_CALL,
                        "type",
                        statement.span,
                        format!(
                            "function `{}` expects {} argument(s), found {}",
                            target.text,
                            signature.parameter_count,
                            statement.args.len()
                        ),
                    );
                    return None;
                }
                let mut arguments = Vec::with_capacity(statement.args.len());
                for argument in &statement.args {
                    let CallArgValue::Int(expression) = &argument.value else {
                        self.error(
                            codes::INVALID_ARGUMENT,
                            "type",
                            argument.span,
                            "user function arguments must be integer expressions",
                        );
                        return None;
                    };
                    arguments.push(self.analyze_runtime_expr(expression)?);
                }
                return Some(AnalyzedStmt::Call {
                    function: target.text.clone(),
                    arguments,
                    span: statement.span,
                });
            }
        }
        self.report_unresolved_call(&statement.callee);
        None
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
            Builtin::Tellraw => self.check_tellraw(statement),
            Builtin::Raw => self.check_raw(statement),
            Builtin::FillRelative => self.check_fill_relative(statement),
            Builtin::Translate => self.check_translate(statement),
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
                self.resolve_selector(&SelectorValue::Select(select.clone()))?
            }
            CallArgValue::SelfValue if self.in_execute_block || self.hook_self_available => {
                "@s".to_owned()
            }
            CallArgValue::Int(IntExpr::Constant(path))
                if path.segments.len() == 1
                    && self.hook_entity_bindings.contains(&path.segments[0].text) =>
            {
                "@s".to_owned()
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
            CallArgValue::Text(_) | CallArgValue::TextExpr(_) | CallArgValue::Int(_) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    statement.args[0].span,
                    "the first argument to `tellraw` must be a selector literal",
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
            CallArgValue::Selector(_)
            | CallArgValue::Select(_)
            | CallArgValue::Int(_)
            | CallArgValue::SelfValue => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    statement.args[1].span,
                    "the second argument to `tellraw` must be a string literal, a compile-time string local, or a text expression (runtime integers are allowed in tellraw output)",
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

    fn int_expr_has_runtime_value(&self, expression: &IntExpr) -> bool {
        match expression {
            IntExpr::Literal { .. }
            | IntExpr::VibrationFrequency { .. }
            | IntExpr::Enchantability { .. }
            | IntExpr::MaxDurability { .. }
            | IntExpr::FuelBurnTime { .. }
            | IntExpr::CompostChance { .. }
            | IntExpr::FluidTickDelay { .. }
            | IntExpr::FoodNutrition { .. }
            | IntExpr::MaxEnchantmentLevel { .. }
            | IntExpr::BrewablePotionDuration { .. }
            | IntExpr::MaxStackSize { .. }
            | IntExpr::ToolTierLevel { .. }
            | IntExpr::TotemEffectDuration { .. } => false,
            IntExpr::VillagerLevel { xp, .. } => self.int_expr_has_runtime_value(xp),
            IntExpr::EffectInterval { amplifier, .. }
            | IntExpr::InstantEffectDelta { amplifier, .. } => {
                self.int_expr_has_runtime_value(amplifier)
            }
            IntExpr::TotalXpForLevel { level, .. }
            | IntExpr::AnvilPriorWorkPenalty {
                operations: level, ..
            }
            | IntExpr::WeightedPlateSignal { count: level, .. }
            | IntExpr::RequiredSlots { amount: level, .. }
            | IntExpr::NaturalRegenInterval {
                food_level: level, ..
            }
            | IntExpr::LlamaStorageSlots {
                strength: level, ..
            }
            | IntExpr::MapScaleSpan { scale: level, .. }
            | IntExpr::XpDroppedOnDeath { level, .. }
            | IntExpr::BlazePowderNeeded {
                brew_rounds: level, ..
            }
            | IntExpr::MendingXpCost {
                durability_missing: level,
                ..
            }
            | IntExpr::MoonPhase {
                day_index: level, ..
            }
            | IntExpr::NetherScaledCoordinate {
                coordinate: level, ..
            } => self.int_expr_has_runtime_value(level),
            IntExpr::SleepersNeeded {
                player_count,
                percentage,
                ..
            } => {
                self.int_expr_has_runtime_value(player_count)
                    || self.int_expr_has_runtime_value(percentage)
            }
            IntExpr::GrindstoneDurability {
                max_damage,
                remaining_a,
                remaining_b,
                ..
            }
            | IntExpr::AnvilMaterialRepair {
                max_damage,
                damage: remaining_a,
                materials: remaining_b,
                ..
            } => {
                self.int_expr_has_runtime_value(max_damage)
                    || self.int_expr_has_runtime_value(remaining_a)
                    || self.int_expr_has_runtime_value(remaining_b)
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
            IntExpr::Neg { operand, .. } | IntExpr::Group { inner: operand, .. } => {
                self.int_expr_has_runtime_value(operand)
            }
            IntExpr::Binary { left, right, .. } => {
                self.int_expr_has_runtime_value(left) || self.int_expr_has_runtime_value(right)
            }
            IntExpr::Call { .. }
            | IntExpr::Gossip(_)
            | IntExpr::AllayDuplicationCooldown(_)
            | IntExpr::VillagerRestocksToday(_)
            | IntExpr::EntityNbtInt { .. }
            | IntExpr::EnchantingPower { .. }
            | IntExpr::BeaconLevel { .. }
            | IntExpr::StorageSignal { .. } => true,
        }
    }

    fn analyze_tellraw_text_expr(
        &mut self,
        expression: &TextExpr,
    ) -> Option<Vec<AnalyzedTextPart>> {
        match expression {
            TextExpr::Literal { value, .. } => Some(vec![AnalyzedTextPart::Text(value.clone())]),
            TextExpr::SuspiciousStewEffect { flower, span } => {
                let Some(effect) = suspicious_stew_effect(flower) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 item `{flower}`"),
                    );
                    return None;
                };
                Some(vec![AnalyzedTextPart::Text(effect.to_owned())])
            }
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
                if self.int_expr_has_runtime_value(value) {
                    let score = self.analyze_runtime_expr(value)?;
                    return Some(vec![AnalyzedTextPart::Score(score)]);
                }
                let number = self.evaluate(value)?;
                Some(vec![AnalyzedTextPart::Text(number.to_string())])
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
                    argument.span,
                    "the first six arguments to `fill_relative` must be compile-time integer offsets",
                );
                return None;
            };
            let value = self.evaluate(expression)?;
            offsets[index] = value;
        }
        let CallArgValue::Text(block) = &statement.args[6].value else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                statement.args[6].span,
                "the seventh argument to `fill_relative` must be a block id string literal",
            );
            return None;
        };
        if crate::piston::is_pushable(block).is_none() {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                statement.args[6].span,
                format!("unknown Minecraft Java 1.20.1 block state `{block}`"),
            );
            return None;
        }
        Some(AnalyzedStmt::FillRelative {
            from: [offsets[0], offsets[1], offsets[2]],
            to: [offsets[3], offsets[4], offsets[5]],
            block: block.clone(),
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

    fn check_raw(&mut self, statement: &CallStmt) -> Option<AnalyzedStmt> {
        if statement.args.len() != 1 {
            self.error(
                codes::INVALID_CALL,
                "type",
                statement.span,
                "`raw` expects one string literal argument",
            );
            return None;
        }
        let CallArgValue::Text(text) = &statement.args[0].value else {
            self.error(
                codes::INVALID_ARGUMENT,
                "type",
                statement.args[0].span,
                "the argument to `raw` must be a string literal",
            );
            return None;
        };
        match validate_raw_command(text) {
            Ok(command) => Some(AnalyzedStmt::Raw {
                command,
                span: statement.span,
            }),
            Err(message) => {
                self.error(codes::INVALID_RAW, "type", statement.args[0].span, message);
                None
            }
        }
    }

    fn lookup_builtin(&self, path: &Path) -> Option<Builtin> {
        let segments: Vec<&str> = path
            .segments
            .iter()
            .map(|name| name.text.as_str())
            .collect();
        match segments.as_slice() {
            ["tellraw"] if self.imports.contains("std.exe") => Some(Builtin::Tellraw),
            ["raw"] if self.imports.contains("std.exe") => Some(Builtin::Raw),
            ["fill_relative"] if self.imports.contains("std.exe") => Some(Builtin::FillRelative),
            ["translate"] if self.imports.contains("std.exe") => Some(Builtin::Translate),
            ["wait"] if self.imports.contains("std.time") => Some(Builtin::Wait),
            ["std", "exe", "tellraw"] => Some(Builtin::Tellraw),
            ["std", "exe", "raw"] => Some(Builtin::Raw),
            ["std", "exe", "fill_relative"] => Some(Builtin::FillRelative),
            ["std", "exe", "translate"] => Some(Builtin::Translate),
            ["std", "time", "wait"] => Some(Builtin::Wait),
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
                ["tellraw" | "raw" | "fill_relative" | "translate"] => "std.exe",
                ["wait"] => "std.time",
                _ => "the matching std module",
            };
            let diagnostic = Diagnostic::error(
                codes::UNKNOWN_CALL,
                "name",
                path.span,
                format!("`{joined}` is not available here"),
            )
            .with_note(format!(
                "import `{module}` with `use` or use the fully qualified name"
            ));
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
            ["tellraw" | "raw" | "fill_relative" | "translate" | "wait"]
                | [
                    "std",
                    "exe",
                    "tellraw" | "raw" | "fill_relative" | "translate"
                ]
                | ["std", "time", "wait"]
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

    // The explicit per-expression match arms are kept together for readability.
    #[allow(clippy::too_many_lines)]
    fn evaluate(&mut self, expression: &IntExpr) -> Option<i32> {
        match expression {
            IntExpr::Literal { value, .. } => Some(*value),
            IntExpr::Constant(path) => self.resolve_constant(path),
            IntExpr::Neg { operand, .. } => self.evaluate(operand).map(i32::wrapping_neg),
            IntExpr::Group { inner, .. } => self.evaluate(inner),
            IntExpr::Gossip(expression) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    expression.span,
                    "`gossip(...)` is a runtime villager query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::AllayDuplicationCooldown(expression) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    expression.span,
                    "`allay_duplication_cooldown(...)` is a runtime entity query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::VillagerRestocksToday(expression) => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    expression.span,
                    "`villager_restocks_today(...)` is a runtime entity query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::EntityNbtInt { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`entity_nbt_int(...)` is a runtime entity query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::VibrationFrequency { event, span } => {
                let Some(frequency) = vibration_frequency(event) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 game event `{event}`"),
                    );
                    return None;
                };
                Some(frequency)
            }
            IntExpr::Enchantability { item, span } => {
                let Some(value) = enchantability(item) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 item `{item}`"),
                    );
                    return None;
                };
                Some(value)
            }
            IntExpr::MaxDurability { item, span } => {
                let Some(value) = max_durability(item) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 item `{item}`"),
                    );
                    return None;
                };
                Some(value)
            }
            IntExpr::FuelBurnTime { item, span } => {
                let Some(value) = fuel_burn_time(item) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 item `{item}`"),
                    );
                    return None;
                };
                Some(value)
            }
            IntExpr::CompostChance { item, span } => {
                let Some(value) = compost_chance(item) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 item `{item}`"),
                    );
                    return None;
                };
                Some(value)
            }
            IntExpr::FluidTickDelay {
                fluid,
                dimension,
                span,
            } => {
                let Some(value) = fluid_tick_delay(fluid, dimension) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "fluid_tick_delay requires water/lava and overworld/the_nether/the_end",
                    );
                    return None;
                };
                Some(value)
            }
            IntExpr::FoodNutrition { item, span } => {
                let Some(value) = food_nutrition(item) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 item `{item}`"),
                    );
                    return None;
                };
                Some(value)
            }
            IntExpr::MaxEnchantmentLevel { enchantment, span } => {
                let Some(value) = enchantment_max_level(enchantment) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 enchantment `{enchantment}`"),
                    );
                    return None;
                };
                Some(value)
            }
            IntExpr::BrewablePotionDuration { effect, span } => {
                let Some(value) = brewable_potion_duration(effect) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!(
                            "`{effect}` is not a base brewable potion in vanilla Minecraft 1.20.1"
                        ),
                    );
                    return None;
                };
                Some(value)
            }
            IntExpr::MaxStackSize { item, span } => {
                let Some(size) = max_stack_size(item) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 item `{item}`"),
                    );
                    return None;
                };
                Some(size)
            }
            IntExpr::ToolTierLevel { item, span } => {
                let Some(level) = tool_tier_level(item) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 item `{item}`"),
                    );
                    return None;
                };
                Some(level)
            }
            IntExpr::TotemEffectDuration { effect, span } => {
                let Some(duration) = totem_effect_duration(effect) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 status effect `{effect}`"),
                    );
                    return None;
                };
                Some(duration)
            }
            IntExpr::EnchantingPower { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`enchanting_power(...)` is a runtime world query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::BeaconLevel { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`beacon_level(...)` is a runtime world query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::StorageSignal { span, .. } => {
                self.error(
                    codes::INVALID_ARGUMENT,
                    "const",
                    *span,
                    "`storage_signal(...)` is a runtime world query and cannot be used in compile-time expressions",
                );
                None
            }
            IntExpr::VillagerLevel { xp, span } => {
                let value = self.evaluate(xp)?;
                if value < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "villager_level requires nonnegative cumulative xp",
                    );
                    return None;
                }
                Some(villager_level_value(value))
            }
            IntExpr::EffectInterval {
                effect,
                amplifier,
                span,
            } => {
                let amplifier = self.evaluate(amplifier)?;
                if amplifier < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "effect_interval amplifier must be nonnegative",
                    );
                    return None;
                }
                let base = effect_interval_base(effect);
                if base == 0 {
                    Some(0)
                } else {
                    Some(effect_interval_value(base, amplifier))
                }
            }
            IntExpr::TotalXpForLevel { level, span } => {
                let level = self.evaluate(level)?;
                if level < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "total_xp_for_level requires a nonnegative level",
                    );
                    return None;
                }
                let total = total_xp_for_level_value(level)?;
                Some(total)
            }
            IntExpr::XpDroppedOnDeath { level, span } => {
                let level = self.evaluate(level)?;
                if level < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "xp_dropped_on_death requires a nonnegative level",
                    );
                    return None;
                }
                Some(xp_dropped_on_death_value(level))
            }
            IntExpr::InstantEffectDelta {
                effect,
                amplifier,
                undead,
                span,
            } => {
                let amplifier = self.evaluate(amplifier)?;
                if amplifier < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "instant_effect_delta amplifier must be nonnegative",
                    );
                    return None;
                }
                let signed_base = instant_effect_signed_base(effect, *undead);
                if signed_base == 0 {
                    Some(0)
                } else {
                    instant_effect_delta_value(signed_base, amplifier)
                }
            }
            IntExpr::AnvilPriorWorkPenalty { operations, span } => {
                let operations = self.evaluate(operations)?;
                if operations < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "anvil_prior_work_penalty requires nonnegative operations",
                    );
                    return None;
                }
                anvil_prior_work_penalty_value(operations)
            }
            IntExpr::GrindstoneDurability {
                max_damage,
                remaining_a,
                remaining_b,
                span,
            } => {
                let max = self.evaluate(max_damage)?;
                let a = self.evaluate(remaining_a)?;
                let b = self.evaluate(remaining_b)?;
                if max <= 0 || a < 0 || b < 0 || a > max || b > max {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "grindstone_durability requires positive max_damage and 0 <= remaining <= max_damage",
                    );
                    return None;
                }
                grindstone_durability_value(max, a, b)
            }
            IntExpr::AnvilMaterialRepair {
                max_damage,
                damage,
                materials,
                span,
            } => {
                let max = self.evaluate(max_damage)?;
                let damage = self.evaluate(damage)?;
                let materials = self.evaluate(materials)?;
                if max <= 0 || damage < 0 || damage > max || materials < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "anvil_material_repair requires max_damage > 0, 0 <= damage <= max_damage, materials >= 0",
                    );
                    return None;
                }
                anvil_material_repair_value(max, damage, materials)
            }
            IntExpr::WeightedPlateSignal { count, heavy, span } => {
                let count = self.evaluate(count)?;
                if count < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "weighted_plate_signal requires a nonnegative entity count",
                    );
                    return None;
                }
                Some(weighted_plate_signal_value(count, *heavy))
            }
            IntExpr::RequiredSlots { item, amount, span } => {
                let Some(stack) = max_stack_size(item) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        format!("unknown vanilla Minecraft 1.20.1 item `{item}`"),
                    );
                    return None;
                };
                let amount = self.evaluate(amount)?;
                if amount < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "required_slots requires a nonnegative amount",
                    );
                    return None;
                }
                required_slots_value(amount, stack)
            }
            IntExpr::NaturalRegenInterval {
                food_level,
                has_saturation,
                is_hurt,
                span,
            } => {
                let food_level = self.evaluate(food_level)?;
                if food_level < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "natural_regen_interval requires a nonnegative food level",
                    );
                    return None;
                }
                Some(natural_regen_interval_value(
                    food_level,
                    *has_saturation,
                    *is_hurt,
                ))
            }
            IntExpr::LlamaStorageSlots { strength, span } => {
                let strength = self.evaluate(strength)?;
                if !(1..=5).contains(&strength) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "llama_storage_slots strength must be in 1..=5",
                    );
                    return None;
                }
                Some(strength * 3)
            }
            IntExpr::MapScaleSpan { scale, span } => {
                let scale = self.evaluate(scale)?;
                if !(0..=4).contains(&scale) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "map_scale_span scale must be in 0..=4",
                    );
                    return None;
                }
                Some(128 << scale)
            }
            IntExpr::BlazePowderNeeded { brew_rounds, span } => {
                let brew_rounds = self.evaluate(brew_rounds)?;
                if brew_rounds < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "blaze_powder_needed requires nonnegative brew_rounds",
                    );
                    return None;
                }
                blaze_powder_needed_value(brew_rounds)
            }
            IntExpr::MendingXpCost {
                durability_missing,
                span,
            } => {
                let durability_missing = self.evaluate(durability_missing)?;
                if durability_missing < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "mending_xp_cost requires nonnegative durability_missing",
                    );
                    return None;
                }
                Some(mending_xp_cost_value(durability_missing))
            }
            IntExpr::MoonPhase { day_index, span } => {
                let day_index = self.evaluate(day_index)?;
                if day_index < 0 {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "moon_phase requires nonnegative day_index",
                    );
                    return None;
                }
                Some(day_index % 8)
            }
            IntExpr::NetherScaledCoordinate {
                coordinate,
                to_nether,
                span,
            } => {
                let coordinate = self.evaluate(coordinate)?;
                let Some(scaled) = nether_scaled_coordinate_value(coordinate, *to_nether) else {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "nether_scaled_coordinate result overflows a 32-bit integer",
                    );
                    return None;
                };
                Some(scaled)
            }
            IntExpr::SleepersNeeded {
                player_count,
                percentage,
                span,
            } => {
                let player_count = self.evaluate(player_count)?;
                let percentage = self.evaluate(percentage)?;
                if player_count < 0 || !(1..=100).contains(&percentage) {
                    self.error(
                        codes::INVALID_ARGUMENT,
                        "const",
                        *span,
                        "sleepers_needed requires nonnegative player_count and sleeping_percentage in 1..=100",
                    );
                    return None;
                }
                sleepers_needed_value(player_count, percentage)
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
            IntExpr::Binary {
                op,
                left,
                right,
                span,
            } => {
                let left_value = self.evaluate(left)?;
                let right_value = self.evaluate(right)?;
                self.apply_binary(*op, left_value, right_value, *span)
            }
        }
    }

    fn resolve_constant(&mut self, path: &Path) -> Option<i32> {
        if path.segments.len() == 1 {
            let name = path.segments[0].text.clone();
            if let Some(value) = self.local_constants.get(&name) {
                return Some(*value);
            }
            if self.top_constants.contains_key(&name) {
                return self.resolve_top_constant(&name, path.span);
            }
        }
        let segments: Vec<&str> = path
            .segments
            .iter()
            .map(|name| name.text.as_str())
            .collect();
        let value = match segments.as_slice() {
            ["TICK"] if self.imports.contains("std.time") => Some(1),
            ["SECOND"] if self.imports.contains("std.time") => Some(20),
            ["std", "time", "TICK"] => Some(1),
            ["std", "time", "SECOND"] => Some(20),
            _ => None,
        };
        if value.is_none() {
            let joined = path.joined();
            let diagnostic = Diagnostic::error(
                codes::UNKNOWN_NAME,
                "name",
                path.span,
                format!("unknown constant `{joined}`"),
            )
            .with_note("declare a `const` name or use `std.time.TICK` and `std.time.SECOND`");
            self.diagnostics.push(diagnostic);
        }
        value
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Builtin {
    Tellraw,
    Raw,
    FillRelative,
    Translate,
    Wait,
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

fn collect_call_edges(functions: &[AnalyzedFunction]) -> Vec<CallEdge> {
    let mut calls = Vec::new();
    for function in functions {
        collect_statement_calls(&function.name, &function.statements, &mut calls);
    }
    calls
}

fn collect_statement_calls(caller: &str, statements: &[AnalyzedStmt], calls: &mut Vec<CallEdge>) {
    for statement in statements {
        match statement {
            AnalyzedStmt::Call {
                function,
                arguments,
                span,
            } => {
                calls.push(CallEdge {
                    caller: caller.to_owned(),
                    callee: function.clone(),
                    span: *span,
                });
                collect_expression_calls(caller, arguments, calls);
            }
            AnalyzedStmt::Let { value, .. }
            | AnalyzedStmt::Assign { value, .. }
            | AnalyzedStmt::Return { value, .. } => {
                collect_expression_call(caller, value, calls);
            }
            AnalyzedStmt::If {
                condition,
                then_branch,
                else_branch,
                ..
            } => {
                collect_condition_calls(caller, condition, calls);
                collect_statement_calls(caller, then_branch, calls);
                collect_statement_calls(caller, else_branch, calls);
            }
            AnalyzedStmt::While {
                condition, body, ..
            } => {
                collect_condition_calls(caller, condition, calls);
                collect_statement_calls(caller, body, calls);
            }
            AnalyzedStmt::Execute { function, span, .. } => {
                calls.push(CallEdge {
                    caller: caller.to_owned(),
                    callee: function.clone(),
                    span: *span,
                });
            }
            AnalyzedStmt::TellrawParts { parts, .. } => {
                for part in parts {
                    if let AnalyzedTextPart::Score(expression) = part {
                        collect_expression_call(caller, expression, calls);
                    }
                }
            }
            AnalyzedStmt::Tellraw { .. }
            | AnalyzedStmt::Raw { .. }
            | AnalyzedStmt::FillRelative { .. }
            | AnalyzedStmt::Translate { .. }
            | AnalyzedStmt::Wait { .. }
            | AnalyzedStmt::AnchorSpawn { .. }
            | AnalyzedStmt::AnchorDestroy { .. } => {}
        }
    }
}

fn collect_condition_calls(caller: &str, condition: &AnalyzedCondition, calls: &mut Vec<CallEdge>) {
    if let AnalyzedCondition::Compare { left, right, .. } = condition {
        collect_expression_call(caller, left, calls);
        collect_expression_call(caller, right, calls);
    }
}

fn collect_expression_calls(
    caller: &str,
    expressions: &[AnalyzedIntExpr],
    calls: &mut Vec<CallEdge>,
) {
    for expression in expressions {
        collect_expression_call(caller, expression, calls);
    }
}

fn collect_expression_call(caller: &str, expression: &AnalyzedIntExpr, calls: &mut Vec<CallEdge>) {
    match expression {
        AnalyzedIntExpr::Literal(_)
        | AnalyzedIntExpr::Local(_)
        | AnalyzedIntExpr::PlayerHealth
        | AnalyzedIntExpr::PlayerY
        | AnalyzedIntExpr::Gossip { .. }
        | AnalyzedIntExpr::AllayDuplicationCooldown { .. }
        | AnalyzedIntExpr::VillagerRestocksToday { .. }
        | AnalyzedIntExpr::EntityNbtInt { .. }
        | AnalyzedIntExpr::EnchantingPower { .. }
        | AnalyzedIntExpr::BeaconLevel { .. }
        | AnalyzedIntExpr::StorageSignal { .. } => {}
        AnalyzedIntExpr::VillagerLevel(inner)
        | AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::EffectInterval {
            amplifier: inner, ..
        }
        | AnalyzedIntExpr::TotalXpForLevel(inner)
        | AnalyzedIntExpr::XpDroppedOnDeath(inner)
        | AnalyzedIntExpr::AnvilPriorWorkPenalty(inner)
        | AnalyzedIntExpr::InstantEffectDelta {
            amplifier: inner, ..
        }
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
        } => {
            collect_expression_call(caller, inner, calls);
        }
        AnalyzedIntExpr::SleepersNeeded {
            player_count,
            percentage,
        } => {
            collect_expression_call(caller, player_count, calls);
            collect_expression_call(caller, percentage, calls);
        }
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
            collect_expression_call(caller, max_damage, calls);
            collect_expression_call(caller, remaining_a, calls);
            collect_expression_call(caller, remaining_b, calls);
        }
        AnalyzedIntExpr::Binary { left, right, .. } => {
            collect_expression_call(caller, left, calls);
            collect_expression_call(caller, right, calls);
        }
        AnalyzedIntExpr::Call {
            function,
            arguments,
            span,
        } => {
            calls.push(CallEdge {
                caller: caller.to_owned(),
                callee: function.clone(),
                span: *span,
            });
            collect_expression_calls(caller, arguments, calls);
        }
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
            character.is_ascii_alphanumeric() || matches!(character, '_' | '.' | '[' | ']')
        })
}

fn validate_raw_command(command: &str) -> Result<String, String> {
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
    let words = command_words(trimmed)?;
    let Some(root) = words.first().map(String::as_str) else {
        return Err("raw command must contain one command".to_owned());
    };
    if matches!(root, "return" | "function") {
        return Err(
            "`return` and `function` calls are not allowed in raw command literals in v0.1"
                .to_owned(),
        );
    }
    if root == "execute" {
        validate_execute_chain(&words)?;
    }
    Ok(trimmed.to_owned())
}

/// Splits top-level command words while treating quoted text and bracketed
/// JSON/NBT/selector payloads as parts of one word. This is deliberately a
/// word scanner, not a full Brigadier command parser.
fn command_words(command: &str) -> Result<Vec<String>, String> {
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
                    return Err(format!("raw command has an unmatched `{character}`"));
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
        return Err("raw command has an unterminated quoted string".to_owned());
    }
    if !closing.is_empty() {
        return Err("raw command has an unclosed bracket or brace".to_owned());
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
            return Err(
                "`return` and `function` calls are not allowed in raw command literals in v0.1"
                    .to_owned(),
            );
        }
        if next == "execute" {
            search_from = run_index + 2;
        } else {
            reachable_command = false;
        }
    }
    Ok(())
}

const GAME_EVENT_FREQUENCIES: &[(&str, i32)] = &[
    ("block_activate", 10),
    ("block_attach", 10),
    ("block_change", 11),
    ("block_close", 9),
    ("block_deactivate", 9),
    ("block_destroy", 12),
    ("block_detach", 9),
    ("block_open", 10),
    ("block_place", 13),
    ("container_close", 9),
    ("container_open", 10),
    ("drink", 8),
    ("eat", 8),
    ("elytra_glide", 4),
    ("entity_damage", 7),
    ("entity_die", 15),
    ("entity_dismount", 5),
    ("entity_interact", 6),
    ("entity_mount", 6),
    ("entity_place", 14),
    ("entity_roar", 4),
    ("entity_shake", 4),
    ("equip", 5),
    ("explode", 15),
    ("flap", 1),
    ("fluid_pickup", 12),
    ("fluid_place", 13),
    ("hit_ground", 2),
    ("instrument_play", 3),
    ("item_interact_finish", 3),
    ("item_interact_start", 0),
    ("jukebox_play", 0),
    ("jukebox_stop_play", 0),
    ("lightning_strike", 14),
    ("note_block_play", 10),
    ("prime_fuse", 10),
    ("projectile_land", 2),
    ("projectile_shoot", 3),
    ("resonate_1", 1),
    ("resonate_2", 2),
    ("resonate_3", 3),
    ("resonate_4", 4),
    ("resonate_5", 5),
    ("resonate_6", 6),
    ("resonate_7", 7),
    ("resonate_8", 8),
    ("resonate_9", 9),
    ("resonate_10", 10),
    ("resonate_11", 11),
    ("resonate_12", 12),
    ("resonate_13", 13),
    ("resonate_14", 14),
    ("resonate_15", 15),
    ("sculk_sensor_tendrils_clicking", 0),
    ("shear", 6),
    ("shriek", 0),
    ("splash", 2),
    ("step", 1),
    ("swim", 1),
    ("teleport", 14),
];

fn vibration_frequency(event: &str) -> Option<i32> {
    let short = event.strip_prefix("minecraft:").unwrap_or(event);
    GAME_EVENT_FREQUENCIES
        .iter()
        .find_map(|(name, frequency)| (*name == short).then_some(*frequency))
}

fn enchantability(item: &str) -> Option<i32> {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    crate::items::ENCHANTABILITY_ITEMS
        .iter()
        .find_map(|(name, value)| (*name == short).then_some(*value))
}

fn max_durability(item: &str) -> Option<i32> {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    crate::items::MAX_DURABILITY_ITEMS
        .iter()
        .find_map(|(name, value)| (*name == short).then_some(*value))
}

fn fuel_burn_time(item: &str) -> Option<i32> {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    if !crate::items::ENCHANTABILITY_ITEMS
        .iter()
        .any(|(name, _)| *name == short)
    {
        return None;
    }
    Some(
        crate::items::FUEL_BURN_ITEMS
            .iter()
            .find_map(|(name, value)| (*name == short).then_some(*value))
            .unwrap_or(0),
    )
}

fn compost_chance(item: &str) -> Option<i32> {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    if !crate::items::ENCHANTABILITY_ITEMS
        .iter()
        .any(|(name, _)| *name == short)
    {
        return None;
    }
    Some(
        crate::items::COMPOST_CHANCE_ITEMS
            .iter()
            .find_map(|(name, value)| (*name == short).then_some(*value))
            .unwrap_or(0),
    )
}

fn fluid_tick_delay(fluid: &str, dimension: &str) -> Option<i32> {
    let fluid = fluid.strip_prefix("minecraft:").unwrap_or(fluid);
    let dimension = dimension.strip_prefix("minecraft:").unwrap_or(dimension);
    if !matches!(dimension, "overworld" | "the_nether" | "the_end") {
        return None;
    }
    match fluid {
        "water" => Some(5),
        "lava" if dimension == "the_nether" => Some(10),
        "lava" => Some(30),
        _ => None,
    }
}

fn food_nutrition(item: &str) -> Option<i32> {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    if !crate::items::ENCHANTABILITY_ITEMS
        .iter()
        .any(|(name, _)| *name == short)
    {
        return None;
    }
    Some(
        crate::items::FOOD_NUTRITION_ITEMS
            .iter()
            .find_map(|(name, value)| (*name == short).then_some(*value))
            .unwrap_or(0),
    )
}

fn enchantment_max_level(enchantment: &str) -> Option<i32> {
    let short = enchantment
        .strip_prefix("minecraft:")
        .unwrap_or(enchantment);
    crate::items::ENCHANTMENT_MAX_LEVEL_ITEMS
        .iter()
        .find_map(|(name, value)| (*name == short).then_some(*value))
}

fn brewable_potion_duration(effect: &str) -> Option<i32> {
    let short = effect.strip_prefix("minecraft:").unwrap_or(effect);
    crate::items::BREWABLE_POTION_DURATIONS
        .iter()
        .find_map(|(name, value)| (*name == short).then_some(*value))
}

fn potion_can_be_upgraded(effect: &str) -> Option<bool> {
    let short = effect.strip_prefix("minecraft:").unwrap_or(effect);
    if !crate::items::BREWABLE_POTION_DURATIONS
        .iter()
        .any(|(name, _)| *name == short)
    {
        return None;
    }
    Some(matches!(
        short,
        "leaping"
            | "swiftness"
            | "slowness"
            | "turtle_master"
            | "healing"
            | "harming"
            | "poison"
            | "regeneration"
            | "strength"
    ))
}

fn is_treasure_enchantment(enchantment: &str) -> Option<bool> {
    let short = enchantment
        .strip_prefix("minecraft:")
        .unwrap_or(enchantment);
    if !crate::items::ENCHANTMENT_MAX_LEVEL_ITEMS
        .iter()
        .any(|(name, _)| *name == short)
    {
        return None;
    }
    Some(matches!(
        short,
        "mending"
            | "frost_walker"
            | "binding_curse"
            | "vanishing_curse"
            | "soul_speed"
            | "swift_sneak"
    ))
}

fn is_repair_material(item: &str, material: &str) -> Option<bool> {
    let item = item.strip_prefix("minecraft:").unwrap_or(item);
    let material = material.strip_prefix("minecraft:").unwrap_or(material);
    let item_exists = crate::items::ENCHANTABILITY_ITEMS
        .iter()
        .any(|(name, _)| *name == item);
    let material_exists = crate::items::ENCHANTABILITY_ITEMS
        .iter()
        .any(|(name, _)| *name == material);
    if !item_exists || !material_exists {
        return None;
    }
    if matches!(
        item,
        "wooden_sword"
            | "wooden_shovel"
            | "wooden_pickaxe"
            | "wooden_axe"
            | "wooden_hoe"
            | "shield"
    ) {
        return Some(crate::items::PLANK_ITEMS.contains(&material));
    }
    if matches!(
        item,
        "stone_sword" | "stone_shovel" | "stone_pickaxe" | "stone_axe" | "stone_hoe"
    ) {
        return Some(crate::items::STONE_TOOL_MATERIAL_ITEMS.contains(&material));
    }
    let expected = match item {
        "iron_sword"
        | "iron_shovel"
        | "iron_pickaxe"
        | "iron_axe"
        | "iron_hoe"
        | "iron_helmet"
        | "iron_chestplate"
        | "iron_leggings"
        | "iron_boots"
        | "chainmail_helmet"
        | "chainmail_chestplate"
        | "chainmail_leggings"
        | "chainmail_boots" => "iron_ingot",
        "golden_sword" | "golden_shovel" | "golden_pickaxe" | "golden_axe" | "golden_hoe"
        | "golden_helmet" | "golden_chestplate" | "golden_leggings" | "golden_boots" => {
            "gold_ingot"
        }
        "diamond_sword" | "diamond_shovel" | "diamond_pickaxe" | "diamond_axe" | "diamond_hoe"
        | "diamond_helmet" | "diamond_chestplate" | "diamond_leggings" | "diamond_boots" => {
            "diamond"
        }
        "netherite_sword"
        | "netherite_shovel"
        | "netherite_pickaxe"
        | "netherite_axe"
        | "netherite_hoe"
        | "netherite_helmet"
        | "netherite_chestplate"
        | "netherite_leggings"
        | "netherite_boots" => "netherite_ingot",
        "leather_helmet" | "leather_chestplate" | "leather_leggings" | "leather_boots" => "leather",
        "turtle_helmet" => "scute",
        "elytra" => "phantom_membrane",
        _ => return Some(false),
    };
    Some(material == expected)
}

fn is_arthropod(entity_type: &str) -> Option<bool> {
    let short = entity_type
        .strip_prefix("minecraft:")
        .unwrap_or(entity_type);
    if !crate::items::ENTITY_TYPES.contains(&short) {
        return None;
    }
    Some(matches!(
        short,
        "spider" | "cave_spider" | "silverfish" | "endermite" | "bee"
    ))
}

fn is_profession_workstation(profession: &str, block: &str) -> Option<bool> {
    let profession = profession.strip_prefix("minecraft:").unwrap_or(profession);
    if !crate::items::VILLAGER_PROFESSIONS.contains(&profession) {
        return None;
    }
    crate::piston::is_pushable(block)?;
    let block = block.split('[').next().unwrap_or(block).trim();
    let block = block.strip_prefix("minecraft:").unwrap_or(block);
    let expected = match profession {
        "armorer" => Some("blast_furnace"),
        "butcher" => Some("smoker"),
        "cartographer" => Some("cartography_table"),
        "cleric" => Some("brewing_stand"),
        "farmer" => Some("composter"),
        "fisherman" => Some("barrel"),
        "fletcher" => Some("fletching_table"),
        "leatherworker" => Some("cauldron"),
        "librarian" => Some("lectern"),
        "mason" => Some("stonecutter"),
        "shepherd" => Some("loom"),
        "toolsmith" => Some("smithing_table"),
        "weaponsmith" => Some("grindstone"),
        "nitwit" | "none" => None,
        _ => return None,
    };
    Some(expected.is_some_and(|expected| block == expected))
}

fn suspicious_stew_effect(flower: &str) -> Option<&'static str> {
    let short = flower.strip_prefix("minecraft:").unwrap_or(flower);
    if !crate::items::ENCHANTABILITY_ITEMS
        .iter()
        .any(|(name, _)| *name == short)
    {
        return None;
    }
    Some(match short {
        "allium" => "minecraft:fire_resistance",
        "azure_bluet" => "minecraft:blindness",
        "blue_orchid" | "dandelion" => "minecraft:saturation",
        "cornflower" => "minecraft:jump_boost",
        "lily_of_the_valley" => "minecraft:poison",
        "oxeye_daisy" => "minecraft:regeneration",
        "poppy" | "torchflower" => "minecraft:night_vision",
        "red_tulip" | "orange_tulip" | "white_tulip" | "pink_tulip" => "minecraft:weakness",
        "wither_rose" => "minecraft:wither",
        _ => "none",
    })
}

const fn villager_level_value(xp: i32) -> i32 {
    if xp >= 250 {
        5
    } else if xp >= 150 {
        4
    } else if xp >= 70 {
        3
    } else if xp >= 10 {
        2
    } else {
        1
    }
}

fn effect_interval_base(effect: &str) -> i32 {
    match effect.strip_prefix("minecraft:").unwrap_or(effect) {
        "regeneration" => 50,
        "poison" => 25,
        "wither" => 40,
        _ => 0,
    }
}

const fn effect_interval_value(base: i32, amplifier: i32) -> i32 {
    if amplifier >= 31 {
        1
    } else {
        let shifted = base >> amplifier;
        if shifted < 1 { 1 } else { shifted }
    }
}

// The formulas are the exact piecewise XP curve; integer division is intentional.
#[allow(clippy::manual_midpoint)]
fn total_xp_for_level_value(level: i32) -> Option<i32> {
    let level = i64::from(level);
    if level < 0 {
        return None;
    }
    let total = if level <= 16 {
        level * level + 6 * level
    } else if level <= 31 {
        (5 * level * level - 81 * level + 720) / 2
    } else {
        (9 * level * level - 325 * level + 4440) / 2
    };
    i32::try_from(total).ok()
}

fn xp_dropped_on_death_value(level: i32) -> i32 {
    i32::try_from((i64::from(level) * 7).min(100)).unwrap_or(100)
}

fn blaze_powder_needed_value(brew_rounds: i32) -> Option<i32> {
    if brew_rounds < 0 {
        return None;
    }
    i32::try_from((i64::from(brew_rounds) + 19) / 20).ok()
}

const fn mending_xp_cost_value(durability_missing: i32) -> i32 {
    durability_missing / 2 + durability_missing % 2
}

fn nether_scaled_coordinate_value(coordinate: i32, to_nether: bool) -> Option<i32> {
    let value = if to_nether {
        i64::from(coordinate).div_euclid(8)
    } else {
        i64::from(coordinate) * 8
    };
    i32::try_from(value).ok()
}

fn sleepers_needed_value(player_count: i32, percentage: i32) -> Option<i32> {
    if player_count < 0 || !(1..=100).contains(&percentage) {
        return None;
    }
    if player_count == 0 {
        return Some(0);
    }
    i32::try_from((i64::from(player_count) * i64::from(percentage) + 99) / 100).ok()
}

fn instant_effect_signed_base(effect: &str, undead: bool) -> i32 {
    match effect.strip_prefix("minecraft:").unwrap_or(effect) {
        "instant_health" => {
            if undead {
                -4
            } else {
                4
            }
        }
        "instant_damage" => {
            if undead {
                6
            } else {
                -6
            }
        }
        _ => 0,
    }
}

fn instant_effect_delta_value(signed_base: i32, amplifier: i32) -> Option<i32> {
    let factor = 2_i32.checked_pow(u32::try_from(amplifier).ok()?)?;
    signed_base.checked_mul(factor)
}

fn anvil_prior_work_penalty_value(operations: i32) -> Option<i32> {
    let operations = u32::try_from(operations).ok()?;
    2_i32.checked_pow(operations).map(|value| value - 1)
}

fn grindstone_durability_value(max_damage: i32, remaining_a: i32, remaining_b: i32) -> Option<i32> {
    let max_damage = i64::from(max_damage);
    let bonus = max_damage * 5 / 100;
    let result = (i64::from(remaining_a) + i64::from(remaining_b) + bonus).min(max_damage);
    i32::try_from(result).ok()
}

fn anvil_material_repair_value(max_damage: i32, damage: i32, materials: i32) -> Option<i32> {
    let max_damage = i64::from(max_damage);
    let damage = i64::from(damage);
    let step = max_damage / 4;
    let repaired = (i64::from(materials) * step).min(damage);
    i32::try_from(damage - repaired).ok()
}

fn weighted_plate_signal_value(count: i32, heavy: bool) -> i32 {
    if heavy {
        let count = i64::from(count);
        i32::try_from(((count + 9) / 10).min(15)).unwrap_or(15)
    } else {
        count.min(15)
    }
}

fn max_stack_size(item: &str) -> Option<i32> {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    if !crate::items::ENCHANTABILITY_ITEMS
        .iter()
        .any(|(name, _)| *name == short)
    {
        return None;
    }
    if crate::items::STACK_ONE_ITEMS.contains(&short) {
        Some(1)
    } else if crate::items::STACK_SIXTEEN_ITEMS.contains(&short) {
        Some(16)
    } else {
        Some(64)
    }
}

fn tool_tier_level(item: &str) -> Option<i32> {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    if !crate::items::ENCHANTABILITY_ITEMS
        .iter()
        .any(|(name, _)| *name == short)
    {
        return None;
    }
    let level = match short {
        "wooden_sword" | "wooden_shovel" | "wooden_pickaxe" | "wooden_axe" | "wooden_hoe"
        | "golden_sword" | "golden_shovel" | "golden_pickaxe" | "golden_axe" | "golden_hoe" => 0,
        "stone_sword" | "stone_shovel" | "stone_pickaxe" | "stone_axe" | "stone_hoe" => 1,
        "iron_sword" | "iron_shovel" | "iron_pickaxe" | "iron_axe" | "iron_hoe" => 2,
        "diamond_sword" | "diamond_shovel" | "diamond_pickaxe" | "diamond_axe" | "diamond_hoe" => 3,
        "netherite_sword" | "netherite_shovel" | "netherite_pickaxe" | "netherite_axe"
        | "netherite_hoe" => 4,
        _ => -1,
    };
    Some(level)
}

fn totem_effect_duration(effect: &str) -> Option<i32> {
    let short = effect.strip_prefix("minecraft:").unwrap_or(effect);
    if !crate::items::STATUS_EFFECTS.contains(&short) {
        return None;
    }
    Some(match short {
        "regeneration" => 900,
        "fire_resistance" => 800,
        "absorption" => 100,
        _ => 0,
    })
}

fn required_slots_value(amount: i32, stack: i32) -> Option<i32> {
    if amount <= 0 {
        return Some(0);
    }
    let slots = (i64::from(amount) + i64::from(stack) - 1) / i64::from(stack);
    i32::try_from(slots).ok()
}

const fn natural_regen_interval_value(food_level: i32, has_saturation: bool, is_hurt: bool) -> i32 {
    if !is_hurt {
        0
    } else if food_level >= 20 && has_saturation {
        10
    } else if food_level >= 18 {
        80
    } else {
        0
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

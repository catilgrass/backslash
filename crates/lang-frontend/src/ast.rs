//! Surface syntax tree for backslash v0.1.

use crate::span::Span;

/// An identifier together with its source location.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Name {
    /// Identifier spelling.
    pub text: String,
    /// Source span of the identifier.
    pub span: Span,
}

/// A dotted name such as `std.time.wait`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Path {
    /// Name segments in source order.
    pub segments: Vec<Name>,
    /// Span covering all segments and dots.
    pub span: Span,
}

impl Path {
    /// Returns the dotted spelling of the path.
    #[must_use]
    pub fn joined(&self) -> String {
        self.segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect::<Vec<_>>()
            .join(".")
    }
}

/// A parsed source file.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Program {
    /// The single `namespace` declaration, when present.
    pub namespace: Option<Name>,
    /// All `use` declarations in source order.
    pub uses: Vec<UseDecl>,
    /// Compile-time integer constants in declaration order.
    pub constants: Vec<ConstDecl>,
    /// All function declarations in source order.
    pub functions: Vec<FnDecl>,
    /// Tick and event hook declarations in source order.
    pub hooks: Vec<HookDecl>,
}

/// One `use` declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UseDecl {
    /// Imported module path.
    pub path: Path,
    /// Span of the whole declaration.
    pub span: Span,
}

/// A compile-time integer constant declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConstDecl {
    /// Constant name.
    pub name: Name,
    /// Compile-time integer expression.
    pub value: IntExpr,
    /// Span of the whole declaration.
    pub span: Span,
}

/// One function declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FnDecl {
    /// Whether the function is exported as `namespace:name`.
    pub public: bool,
    /// Function name.
    pub name: Name,
    /// Function parameters in declaration order.
    pub params: Vec<Param>,
    /// Return type; omitted means `Void`.
    pub return_type: ValueType,
    /// Function body.
    pub body: Block,
    /// Span of the whole declaration.
    pub span: Span,
}

/// Surface value types supported in function signatures.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueType {
    /// Runtime 32-bit integer.
    Int,
    /// No returned value.
    Void,
}

/// One function parameter declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Param {
    /// Parameter name, usable as a local variable in the body.
    pub name: Name,
    /// Parameter type.
    pub ty: ValueType,
    /// Span of the whole parameter.
    pub span: Span,
}

/// A braced statement block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Block {
    /// Statements in source order.
    pub statements: Vec<Stmt>,
    /// Span including braces.
    pub span: Span,
}

/// A statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Stmt {
    /// `await wait(expression);`
    Await(AwaitStmt),
    /// A command-function call.
    Call(CallStmt),
    /// A block-local compile-time integer constant.
    Const(ConstDecl),
    /// A runtime integer local declaration.
    Let(LetStmt),
    /// A compile-time string local declaration.
    LetText(LetTextStmt),
    /// An assignment to a declared runtime integer local.
    Assign(AssignStmt),
    /// A conditional branch.
    If(IfStmt),
    /// A bounded conditional loop.
    While(WhileStmt),
    /// A function return statement.
    Return(ReturnStmt),
    /// A persistent hook state declaration.
    State(StateDecl),
    /// An `execute ... { ... }` block.
    Execute(Box<ExecuteStmt>),
}

impl Stmt {
    /// Returns the source span of the statement.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Await(statement) => statement.span,
            Self::Call(statement) => statement.span,
            Self::Const(declaration) => declaration.span,
            Self::Let(statement) => statement.span,
            Self::LetText(statement) => statement.span,
            Self::Assign(statement) => statement.span,
            Self::If(statement) => statement.span,
            Self::While(statement) => statement.span,
            Self::Return(statement) => statement.span,
            Self::State(declaration) => declaration.span,
            Self::Execute(statement) => statement.span,
        }
    }
}

/// An execute-context block that is lowered to its own function.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecuteStmt {
    /// Optional selector expression for `execute as`.
    pub selector: Option<SelectorValue>,
    /// Optional compile-time coordinates for `execute positioned`.
    pub position: Option<[IntExpr; 3]>,
    /// Optional anchor variable or entity selector for `execute at`.
    pub at: Option<SelectorValue>,
    /// Block body.
    pub body: Block,
    /// Span of the whole statement.
    pub span: Span,
}

/// A selector literal or restricted compile-time `select` refinement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SelectorValue {
    /// A bare selector literal.
    Literal(String),
    /// A hook primary entity binding, resolved to `@s` inside its hook.
    Binding(Name),
    /// A `select(base, p => predicate)` expression.
    Select(SelectExpr),
}

/// A restricted compile-time selector refinement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SelectExpr {
    /// Base selector without arguments.
    pub base: String,
    /// Predicate binder name.
    pub binder: Name,
    /// Positive conjunction predicate.
    pub predicate: PredicateExpr,
    /// Span of the whole select expression.
    pub span: Span,
}

/// Whitelisted selector predicate atoms and their conjunctions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PredicateExpr {
    /// `p.type == "resource"`
    TypeEq {
        /// Entity type resource location.
        value: String,
        /// Source span.
        span: Span,
    },
    /// `p.type != "resource"`
    TypeNe {
        /// Entity type resource location to exclude.
        value: String,
        /// Source span.
        span: Span,
    },
    /// `p.tag == "name"`
    TagEq {
        /// Entity tag name.
        value: String,
        /// Source span.
        span: Span,
    },
    /// `p.tag != "name"`
    TagNe {
        /// Entity tag name to exclude.
        value: String,
        /// Source span.
        span: Span,
    },
    /// `p.scores.objective <op> constant`
    Score {
        /// Scoreboard objective name.
        objective: String,
        /// Objective span.
        objective_span: Span,
        /// Comparison operator.
        op: CompareOp,
        /// Compile-time integer boundary.
        value: IntExpr,
        /// Source span.
        span: Span,
    },
    /// Positive conjunction of two predicates.
    And {
        /// Left predicate.
        left: Box<Self>,
        /// Right predicate.
        right: Box<Self>,
        /// Source span.
        span: Span,
    },
}

/// A function return statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReturnStmt {
    /// Returned integer expression, absent for `return;`.
    pub value: Option<IntExpr>,
    /// Returned boolean literal for future interception hooks.
    pub bool_value: Option<bool>,
    /// Span of the statement.
    pub span: Span,
}

/// A `while condition { ... }` loop.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WhileStmt {
    /// Loop condition.
    pub condition: Condition,
    /// Loop body.
    pub body: Block,
    /// Span of the whole statement.
    pub span: Span,
}

/// Comparison operators available in conditional expressions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompareOp {
    /// `<`
    Lt,
    /// `<=`
    Le,
    /// `>`
    Gt,
    /// `>=`
    Ge,
    /// `==`
    Eq,
    /// `!=`
    Ne,
}

/// A compile-time or runtime conditional expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Condition {
    /// A literal `true` or `false`.
    Bool {
        /// Literal value.
        value: bool,
        /// Source span.
        span: Span,
    },
    /// An integer comparison.
    Compare {
        /// Left integer expression.
        left: IntExpr,
        /// Comparison operator.
        op: CompareOp,
        /// Right integer expression.
        right: IntExpr,
        /// Source span.
        span: Span,
    },
    /// A compile-time vanilla piston pushability check for a block state.
    PistonPushable {
        /// Block state id, optionally with `[state=value,...]`.
        block: String,
        /// Source span.
        span: Span,
    },
    /// A compile-time check for whether a base potion has a glowstone upgrade.
    PotionCanBeUpgraded {
        /// Base brewable potion/effect id.
        effect: String,
        /// Source span.
        span: Span,
    },
    /// A compile-time check for whether an enchantment is treasure-only.
    TreasureEnchantment {
        /// Enchantment resource location.
        enchantment: String,
        /// Source span.
        span: Span,
    },
    /// A compile-time check for valid anvil repair material pairs.
    IsRepairMaterial {
        /// Item to repair.
        item: String,
        /// Candidate repair material.
        material: String,
        /// Source span.
        span: Span,
    },
    /// A compile-time check for arthropod entity types.
    IsArthropod {
        /// Entity type resource location.
        entity_type: String,
        /// Source span.
        span: Span,
    },
    /// A compile-time check for a villager profession workstation block.
    IsProfessionWorkstation {
        /// Villager profession resource location.
        profession: String,
        /// Candidate workstation block resource location.
        block: String,
        /// Source span.
        span: Span,
    },
}

impl Condition {
    /// Returns the source span of the condition.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Bool { span, .. }
            | Self::Compare { span, .. }
            | Self::PistonPushable { span, .. }
            | Self::PotionCanBeUpgraded { span, .. }
            | Self::TreasureEnchantment { span, .. }
            | Self::IsRepairMaterial { span, .. }
            | Self::IsArthropod { span, .. }
            | Self::IsProfessionWorkstation { span, .. } => *span,
        }
    }
}

/// An `if`/`else` statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IfStmt {
    /// Conditional expression.
    pub condition: Condition,
    /// Statements executed when the condition is true.
    pub then_branch: Block,
    /// Statements executed when the condition is false.
    pub else_branch: Option<Block>,
    /// Span of the whole statement.
    pub span: Span,
}

/// A `let name = expression;` declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LetStmt {
    /// Variable name.
    pub name: Name,
    /// Runtime integer initializer.
    pub value: IntExpr,
    /// Span of the whole statement.
    pub span: Span,
}

/// A compile-time string local declaration such as `let msg = "value: " + value;`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LetTextStmt {
    /// Variable name.
    pub name: Name,
    /// Compile-time string expression.
    pub value: TextExpr,
    /// Span of the whole statement.
    pub span: Span,
}

/// An `name = expression;` assignment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssignStmt {
    /// Assigned variable name.
    pub name: Name,
    /// Runtime integer value.
    pub value: IntExpr,
    /// Span of the whole statement.
    pub span: Span,
}

/// An `await` statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AwaitStmt {
    /// Awaited call path.
    pub callee: Path,
    /// Compile-time tick expression.
    pub ticks: IntExpr,
    /// Span of the whole statement.
    pub span: Span,
}

/// A command-function call statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CallStmt {
    /// Called function path.
    pub callee: Path,
    /// Source arguments.
    pub args: Vec<CallArg>,
    /// Span of the whole statement.
    pub span: Span,
}

/// One argument to a command function.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CallArg {
    /// Argument value.
    pub value: CallArgValue,
    /// Span of the argument.
    pub span: Span,
}

/// Literal argument kinds accepted by v0.1 command functions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CallArgValue {
    /// A bare selector literal.
    Selector(String),
    /// A string literal.
    Text(String),
    /// A compile-time string expression with literal/integer concatenation.
    TextExpr(TextExpr),
    /// A runtime integer expression.
    Int(IntExpr),
    /// The `self` selector value, valid only inside an execute block.
    SelfValue,
    /// A restricted compile-time selector refinement.
    Select(SelectExpr),
}

/// A compile-time string expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TextExpr {
    /// A string literal.
    Literal {
        /// Decoded string value.
        value: String,
        /// Source span.
        span: Span,
    },
    /// A compile-time integer or string-constant operand converted to text.
    Interpolate {
        /// Term-level operand.
        value: Box<IntExpr>,
        /// Source span.
        span: Span,
    },
    /// `left + right` text concatenation.
    Concat {
        /// Left operand.
        left: Box<Self>,
        /// Right operand.
        right: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// A compile-time flower-to-suspicious-stew effect lookup.
    SuspiciousStewEffect {
        /// Flower item id.
        flower: String,
        /// Source span.
        span: Span,
    },
}

impl TextExpr {
    /// Returns the source span of the expression.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Literal { span, .. }
            | Self::Interpolate { span, .. }
            | Self::Concat { span, .. }
            | Self::SuspiciousStewEffect { span, .. } => *span,
        }
    }
}

/// Binary integer operators supported in compile-time expressions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IntOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `/`
    Div,
    /// `%`
    Rem,
}

/// A compile-time integer expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IntExpr {
    /// A non-negative integer literal.
    Literal {
        /// Literal value.
        value: i32,
        /// Source span.
        span: Span,
    },
    /// A reference to an imported or qualified constant.
    Constant(Path),
    /// A call to a pure user function.
    Call {
        /// Called function path.
        callee: Path,
        /// Integer arguments in source order.
        args: Vec<Self>,
        /// Span of the call expression.
        span: Span,
    },
    /// Unary minus.
    Neg {
        /// Operand.
        operand: Box<Self>,
        /// Source span including the minus.
        span: Span,
    },
    /// Binary arithmetic.
    Binary {
        /// Operator.
        op: IntOp,
        /// Left operand.
        left: Box<Self>,
        /// Right operand.
        right: Box<Self>,
        /// Source span of the expression.
        span: Span,
    },
    /// A parenthesized expression.
    Group {
        /// Inner expression.
        inner: Box<Self>,
        /// Source span including parentheses.
        span: Span,
    },
    /// A vanilla villager gossip query for one player and one gossip category.
    Gossip(Box<GossipExpr>),
    /// A compile-time vanilla game event vibration frequency lookup.
    VibrationFrequency {
        /// Resource location or short vanilla game event name.
        event: String,
        /// Source span.
        span: Span,
    },
    /// A compile-time vanilla item enchantability lookup.
    Enchantability {
        /// Resource location or short vanilla item id.
        item: String,
        /// Source span.
        span: Span,
    },
    /// A compile-time vanilla item maximum durability lookup.
    MaxDurability {
        /// Resource location or short vanilla item id.
        item: String,
        /// Source span.
        span: Span,
    },
    /// A compile-time furnace fuel burn-time lookup.
    FuelBurnTime {
        /// Resource location or short vanilla item id.
        item: String,
        /// Source span.
        span: Span,
    },
    /// Instant health/damage delta for a target type and amplifier.
    InstantEffectDelta {
        /// Effect resource location.
        effect: String,
        /// Amplifier expression (0 = level I).
        amplifier: Box<Self>,
        /// Whether the target is undead.
        undead: bool,
        /// Source span.
        span: Span,
    },
    /// A compile-time composter chance lookup for a vanilla item.
    CompostChance {
        /// Resource location or short vanilla item id.
        item: String,
        /// Source span.
        span: Span,
    },
    /// Weighted pressure plate redstone signal from an entity count.
    WeightedPlateSignal {
        /// Entity count expression.
        count: Box<Self>,
        /// Whether this is the heavy (iron) plate.
        heavy: bool,
        /// Source span.
        span: Span,
    },
    /// Slots required for an item amount using its vanilla max stack size.
    RequiredSlots {
        /// Resource location or short vanilla item id.
        item: String,
        /// Amount expression.
        amount: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Natural regeneration pulse interval from food, saturation, and hurt state.
    NaturalRegenInterval {
        /// Food level expression.
        food_level: Box<Self>,
        /// Whether saturation is strictly positive.
        has_saturation: bool,
        /// Whether the player is hurt.
        is_hurt: bool,
        /// Source span.
        span: Span,
    },
    /// Fluid tick delay for a compile-time fluid and dimension id.
    FluidTickDelay {
        /// Fluid resource location.
        fluid: String,
        /// Dimension resource location.
        dimension: String,
        /// Source span.
        span: Span,
    },
    /// Llama storage slots derived from Strength (1..=5).
    LlamaStorageSlots {
        /// Strength expression.
        strength: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// A compile-time vanilla food nutrition lookup.
    FoodNutrition {
        /// Resource location or short vanilla item id.
        item: String,
        /// Source span.
        span: Span,
    },
    /// A compile-time vanilla enchantment max-level lookup.
    MaxEnchantmentLevel {
        /// Resource location or short vanilla enchantment id.
        enchantment: String,
        /// Source span.
        span: Span,
    },
    /// Map side length in blocks from a map scale level (0..=4).
    MapScaleSpan {
        /// Map scale expression.
        scale: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Blaze powder needed for a number of brewing rounds.
    BlazePowderNeeded {
        /// Brewing round count expression.
        brew_rounds: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Nether coordinate scaling between overworld and nether.
    NetherScaledCoordinate {
        /// Horizontal coordinate expression.
        coordinate: Box<Self>,
        /// Whether converting from overworld to nether.
        to_nether: bool,
        /// Source span.
        span: Span,
    },
    /// Runtime integer NBT query for the current execution entity.
    EntityNbtInt {
        /// NBT path in the current entity.
        path: String,
        /// Source span.
        span: Span,
    },
    /// Base drinkable duration of a brewable vanilla potion effect.
    BrewablePotionDuration {
        /// Potion or effect resource location.
        effect: String,
        /// Source span.
        span: Span,
    },
    /// Maximum vanilla stack size of an item.
    MaxStackSize {
        /// Item resource location.
        item: String,
        /// Source span.
        span: Span,
    },
    /// Minimum mending experience points needed for a durability gap.
    MendingXpCost {
        /// Missing durability expression.
        durability_missing: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Vanilla tool tier level of an item, or -1 for non-tiered tools.
    ToolTierLevel {
        /// Item resource location.
        item: String,
        /// Source span.
        span: Span,
    },
    /// Vanilla moon phase for a whole world day index.
    MoonPhase {
        /// Whole day index expression.
        day_index: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Duration in ticks of a status effect granted by a totem of undying.
    TotemEffectDuration {
        /// Status effect id.
        effect: String,
        /// Source span.
        span: Span,
    },
    /// Sleeping players needed to skip the night at a percentage threshold.
    SleepersNeeded {
        /// Eligible player count expression.
        player_count: Box<Self>,
        /// `playersSleepingPercentage` expression.
        percentage: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Anvil material repair result from max damage, current damage, and material count.
    AnvilMaterialRepair {
        /// Maximum durability expression.
        max_damage: Box<Self>,
        /// Current damage expression.
        damage: Box<Self>,
        /// Repair material count expression.
        materials: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Experience dropped on death under default keepInventory=false rules.
    XpDroppedOnDeath {
        /// Player level expression.
        level: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Runtime allay duplication cooldown query for one entity selector.
    AllayDuplicationCooldown(Box<AllayDuplicationCooldownExpr>),
    /// Runtime query for a villager's today restock count.
    VillagerRestocksToday(Box<VillagerRestocksTodayExpr>),
    /// Anvil prior-work penalty (`RepairCost`) accumulated after operations.
    AnvilPriorWorkPenalty {
        /// Number of prior anvil operations.
        operations: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Grindstone merged durability from maximum and two remaining durabilities.
    GrindstoneDurability {
        /// Maximum durability of the item.
        max_damage: Box<Self>,
        /// Remaining durability of the first item.
        remaining_a: Box<Self>,
        /// Remaining durability of the second item.
        remaining_b: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// A runtime enchanting-table bookshelf power query at fixed coordinates.
    EnchantingPower {
        /// X coordinate expression.
        x: Box<Self>,
        /// Y coordinate expression.
        y: Box<Self>,
        /// Z coordinate expression.
        z: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// A runtime beacon pyramid level query at fixed coordinates.
    BeaconLevel {
        /// X coordinate expression.
        x: Box<Self>,
        /// Y coordinate expression.
        y: Box<Self>,
        /// Z coordinate expression.
        z: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// A runtime comparator signal query for a standard storage container.
    StorageSignal {
        /// X coordinate expression.
        x: Box<Self>,
        /// Y coordinate expression.
        y: Box<Self>,
        /// Z coordinate expression.
        z: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// A villager trading level derived from cumulative Xp.
    VillagerLevel {
        /// Cumulative villager trading experience.
        xp: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// A periodic status-effect interval derived from a compile-time effect id.
    EffectInterval {
        /// Effect resource location.
        effect: String,
        /// Amplifier expression (0 = level I).
        amplifier: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Cumulative experience required to reach an experience level.
    TotalXpForLevel {
        /// Target experience level.
        level: Box<Self>,
        /// Source span.
        span: Span,
    },
}

impl IntExpr {
    /// Returns the source span of the expression.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Literal { span, .. }
            | Self::Neg { span, .. }
            | Self::Binary { span, .. }
            | Self::Group { span, .. }
            | Self::Call { span, .. }
            | Self::VibrationFrequency { span, .. }
            | Self::Enchantability { span, .. }
            | Self::MaxDurability { span, .. }
            | Self::FuelBurnTime { span, .. }
            | Self::InstantEffectDelta { span, .. }
            | Self::CompostChance { span, .. }
            | Self::WeightedPlateSignal { span, .. }
            | Self::RequiredSlots { span, .. }
            | Self::NaturalRegenInterval { span, .. }
            | Self::FluidTickDelay { span, .. }
            | Self::LlamaStorageSlots { span, .. }
            | Self::FoodNutrition { span, .. }
            | Self::MaxEnchantmentLevel { span, .. }
            | Self::MapScaleSpan { span, .. }
            | Self::BlazePowderNeeded { span, .. }
            | Self::NetherScaledCoordinate { span, .. }
            | Self::EntityNbtInt { span, .. }
            | Self::BrewablePotionDuration { span, .. }
            | Self::MaxStackSize { span, .. }
            | Self::MendingXpCost { span, .. }
            | Self::ToolTierLevel { span, .. }
            | Self::MoonPhase { span, .. }
            | Self::TotemEffectDuration { span, .. }
            | Self::SleepersNeeded { span, .. }
            | Self::AnvilMaterialRepair { span, .. }
            | Self::XpDroppedOnDeath { span, .. }
            | Self::AnvilPriorWorkPenalty { span, .. }
            | Self::GrindstoneDurability { span, .. }
            | Self::EnchantingPower { span, .. }
            | Self::BeaconLevel { span, .. }
            | Self::StorageSignal { span, .. }
            | Self::VillagerLevel { span, .. }
            | Self::EffectInterval { span, .. }
            | Self::TotalXpForLevel { span, .. } => *span,
            Self::Constant(path) => path.span,
            Self::Gossip(expression) => expression.span,
            Self::AllayDuplicationCooldown(expression) => expression.span,
            Self::VillagerRestocksToday(expression) => expression.span,
        }
    }
}

/// The five vanilla villager gossip categories.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GossipKind {
    /// Major positive reputation.
    MajorPositive,
    /// Minor positive reputation.
    MinorPositive,
    /// Minor negative reputation.
    MinorNegative,
    /// Major negative reputation.
    MajorNegative,
    /// Trading reputation.
    Trading,
}

impl GossipKind {
    /// Returns the vanilla NBT/category name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MajorPositive => "major_positive",
            Self::MinorPositive => "minor_positive",
            Self::MinorNegative => "minor_negative",
            Self::MajorNegative => "major_negative",
            Self::Trading => "trading",
        }
    }
}

/// A `gossip(villager, player, kind)` expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GossipExpr {
    /// Selector for the villager entity.
    pub villager: SelectorValue,
    /// Selector for the player whose UUID is matched against Gossip targets.
    pub player: SelectorValue,
    /// Requested gossip category.
    pub kind: GossipKind,
    /// Span of the whole expression.
    pub span: Span,
}

/// A runtime query for the duplication cooldown of one allay selector.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AllayDuplicationCooldownExpr {
    /// Selector for the allay entity.
    pub selector: SelectorValue,
    /// Span of the whole expression.
    pub span: Span,
}

/// A runtime query for today's restock count of one villager selector.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VillagerRestocksTodayExpr {
    /// Selector for the villager entity.
    pub selector: SelectorValue,
    /// Span of the whole expression.
    pub span: Span,
}

/// A `hook tick` / `hook event(bindings)` declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookDecl {
    /// Whether this is a `hook before ... -> Bool` interception declaration.
    pub before: bool,
    /// Event path (`tick`, `player.hurt`, ...).
    pub event: Path,
    /// Event payload bindings; `_` is represented by `None`.
    pub bindings: Vec<HookBinding>,
    /// Optional compile-time `period = expr` for tick hooks.
    pub period: Option<IntExpr>,
    /// Optional statistic threshold specification for `hook stat(...)`.
    pub stat: Option<StatHookSpec>,
    /// Hook body.
    pub body: Block,
    /// Span of the whole declaration.
    pub span: Span,
}

/// Statistic id and compile-time threshold for a `hook stat` declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StatHookSpec {
    /// Vanilla statistic resource location such as `minecraft:tune_noteblock`.
    pub id: String,
    /// Source span of the statistic id.
    pub id_span: Span,
    /// Compile-time threshold expression.
    pub threshold: IntExpr,
}

/// One hook payload binding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookBinding {
    /// Binding name, or `None` for an ignored `_` payload.
    pub name: Option<Name>,
    /// Span of the binding.
    pub span: Span,
}

/// A hook-private persistent integer state declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StateDecl {
    /// State name.
    pub name: Name,
    /// Compile-time integer initializer.
    pub value: IntExpr,
    /// Span of the whole declaration.
    pub span: Span,
}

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
    /// Top-level export declarations in source order.
    pub exports: Vec<ExportDecl>,
    /// Compile-time constants in declaration order.
    pub constants: Vec<ConstDecl>,
    /// All function declarations in source order.
    pub functions: Vec<FnDecl>,
    /// Tick and event hook declarations in source order.
    pub hooks: Vec<HookDecl>,
    /// Unit enum declarations in source order.
    pub enums: Vec<EnumDecl>,
    /// Struct declarations in source order.
    pub structs: Vec<StructDecl>,
    /// Trait declarations in source order.
    pub traits: Vec<TraitDecl>,
    /// Inherent and trait implementation blocks in source order.
    pub impls: Vec<ImplDecl>,
}

/// One `use` declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UseDecl {
    /// Imported module path.
    pub path: Path,
    /// Span of the whole declaration.
    pub span: Span,
}

/// One top-level `export name;` declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExportDecl {
    /// Exported name.
    pub name: Name,
    /// Span of the whole declaration.
    pub span: Span,
}

/// A compile-time constant declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConstDecl {
    /// Constant name.
    pub name: Name,
    /// Optional explicit type annotation.
    pub ty: Option<TypeRef>,
    /// Compile-time initializer.
    pub value: ConstExpr,
    /// Span of the whole declaration.
    pub span: Span,
}

/// A compile-time constant initializer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ConstExpr {
    /// An integer or aggregate value expression.
    Int(IntExpr),
    /// A boolean condition expression.
    Bool(Condition),
    /// A compile-time text expression.
    Text(TextExpr),
    /// A selector literal or restricted `select` refinement.
    Selector(SelectorValue),
    /// An NBT literal.
    Nbt(NbtExpr),
}

impl ConstExpr {
    /// Returns the source span of the initializer.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Int(expression) => expression.span(),
            Self::Bool(condition) => condition.span(),
            Self::Text(expression) => expression.span(),
            Self::Selector(selector) => selector.span(),
            Self::Nbt(value) => value.span(),
        }
    }
}

/// A source-level NBT value.
#[derive(Clone, Debug)]
pub enum NbtExpr {
    /// A byte tag.
    Byte {
        /// Decoded signed value.
        value: i8,
        /// Source span of the numeric literal.
        span: Span,
    },
    /// A short tag.
    Short {
        /// Decoded signed value.
        value: i16,
        /// Source span of the numeric literal.
        span: Span,
    },
    /// An int tag.
    Int {
        /// Decoded signed value.
        value: i32,
        /// Source span of the numeric literal.
        span: Span,
    },
    /// A long tag.
    Long {
        /// Decoded signed value.
        value: i64,
        /// Source span of the numeric literal.
        span: Span,
    },
    /// A float tag.
    Float {
        /// Decoded finite value.
        value: f32,
        /// Source span of the numeric literal.
        span: Span,
    },
    /// A double tag.
    Double {
        /// Decoded finite value.
        value: f64,
        /// Source span of the numeric literal.
        span: Span,
    },
    /// A string tag.
    String {
        /// Decoded string value.
        value: String,
        /// Source span of the quoted literal.
        span: Span,
    },
    /// A byte array tag.
    ByteArray {
        /// Array elements.
        values: Vec<Self>,
        /// Source span including the brackets.
        span: Span,
    },
    /// An int array tag.
    IntArray {
        /// Array elements.
        values: Vec<Self>,
        /// Source span including the brackets.
        span: Span,
    },
    /// A long array tag.
    LongArray {
        /// Array elements.
        values: Vec<Self>,
        /// Source span including the brackets.
        span: Span,
    },
    /// A heterogeneous NBT list; semantic checks enforce one element tag kind.
    List {
        /// List elements.
        values: Vec<Self>,
        /// Source span including the brackets.
        span: Span,
    },
    /// An NBT compound.
    Compound {
        /// Entries in source order.
        entries: Vec<NbtEntry>,
        /// Source span including the braces.
        span: Span,
    },
    /// A reference to another NBT constant.
    Reference(Path),
}

/// One key and value inside an NBT compound.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NbtEntry {
    /// Decoded key.
    pub key: String,
    /// Source span of the key.
    pub key_span: Span,
    /// Entry value.
    pub value: NbtExpr,
}

impl NbtExpr {
    /// Returns the source span of the value.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Byte { span, .. }
            | Self::Short { span, .. }
            | Self::Int { span, .. }
            | Self::Long { span, .. }
            | Self::Float { span, .. }
            | Self::Double { span, .. }
            | Self::String { span, .. }
            | Self::ByteArray { span, .. }
            | Self::IntArray { span, .. }
            | Self::LongArray { span, .. }
            | Self::List { span, .. }
            | Self::Compound { span, .. } => *span,
            Self::Reference(path) => path.span,
        }
    }
}

impl PartialEq for NbtExpr {
    #[allow(clippy::too_many_lines)]
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Byte {
                    value: left,
                    span: left_span,
                },
                Self::Byte {
                    value: right,
                    span: right_span,
                },
            ) => left == right && left_span == right_span,
            (
                Self::Short {
                    value: left,
                    span: left_span,
                },
                Self::Short {
                    value: right,
                    span: right_span,
                },
            ) => left == right && left_span == right_span,
            (
                Self::Int {
                    value: left,
                    span: left_span,
                },
                Self::Int {
                    value: right,
                    span: right_span,
                },
            ) => left == right && left_span == right_span,
            (
                Self::Long {
                    value: left,
                    span: left_span,
                },
                Self::Long {
                    value: right,
                    span: right_span,
                },
            ) => left == right && left_span == right_span,
            (
                Self::Float {
                    value: left,
                    span: left_span,
                },
                Self::Float {
                    value: right,
                    span: right_span,
                },
            ) => left.to_bits() == right.to_bits() && left_span == right_span,
            (
                Self::Double {
                    value: left,
                    span: left_span,
                },
                Self::Double {
                    value: right,
                    span: right_span,
                },
            ) => left.to_bits() == right.to_bits() && left_span == right_span,
            (
                Self::String {
                    value: left,
                    span: left_span,
                },
                Self::String {
                    value: right,
                    span: right_span,
                },
            ) => left == right && left_span == right_span,
            (
                Self::ByteArray {
                    values: left,
                    span: left_span,
                },
                Self::ByteArray {
                    values: right,
                    span: right_span,
                },
            )
            | (
                Self::IntArray {
                    values: left,
                    span: left_span,
                },
                Self::IntArray {
                    values: right,
                    span: right_span,
                },
            )
            | (
                Self::LongArray {
                    values: left,
                    span: left_span,
                },
                Self::LongArray {
                    values: right,
                    span: right_span,
                },
            )
            | (
                Self::List {
                    values: left,
                    span: left_span,
                },
                Self::List {
                    values: right,
                    span: right_span,
                },
            ) => left == right && left_span == right_span,
            (
                Self::Compound {
                    entries: left,
                    span: left_span,
                },
                Self::Compound {
                    entries: right,
                    span: right_span,
                },
            ) => left == right && left_span == right_span,
            (Self::Reference(left), Self::Reference(right)) => left == right,
            _ => false,
        }
    }
}

impl Eq for NbtExpr {}

/// One generic type parameter declaration such as `T` or `T: Show`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TypeParamDecl {
    /// Parameter name.
    pub name: Name,
    /// Trait bounds in source order.
    pub bounds: Vec<TypeRef>,
    /// Span of the whole parameter declaration.
    pub span: Span,
}

/// One function declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FnDecl {
    /// Whether the function is public.
    pub public: bool,
    /// Whether the declaration is an explicit `async fn`.
    pub is_async: bool,
    /// Source span of a by-value `self` receiver when this is an inherent method.
    pub receiver: Option<Span>,
    /// Generic type parameters in declaration order.
    pub type_params: Vec<TypeParamDecl>,
    /// Function name.
    pub name: Name,
    /// Function parameters in declaration order after any `self` receiver.
    pub params: Vec<Param>,
    /// Return type.
    pub return_type: ValueType,
    /// Function body.
    pub body: Block,
    /// Whether the declaration has a `{ ... }` body; trait signatures end in `;`.
    pub has_body: bool,
    /// Span of the whole declaration.
    pub span: Span,
}

/// A C-style unit enum declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumDecl {
    /// Generic type parameters in declaration order.
    pub type_params: Vec<TypeParamDecl>,
    /// Enum type name.
    pub name: Name,
    /// Variants in declaration order.
    pub variants: Vec<EnumVariantDecl>,
    /// Span of the whole declaration.
    pub span: Span,
}

/// One unit enum variant.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnumVariantDecl {
    /// Variant name.
    pub name: Name,
    /// Optional explicit compile-time integer discriminant.
    pub discriminant: Option<IntExpr>,
    /// Span of the whole variant declaration.
    pub span: Span,
}

/// A struct declaration with named fields.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructDecl {
    /// Generic type parameters in declaration order.
    pub type_params: Vec<TypeParamDecl>,
    /// Struct type name.
    pub name: Name,
    /// Fields in declaration order.
    pub fields: Vec<StructFieldDecl>,
    /// Span of the whole declaration.
    pub span: Span,
}

/// One named struct field declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructFieldDecl {
    /// Field name.
    pub name: Name,
    /// Field type.
    pub ty: TypeRef,
    /// Span of the whole field declaration.
    pub span: Span,
}

/// A trait declaration with associated types, methods, and supertraits.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraitDecl {
    /// Generic type parameters in declaration order.
    pub type_params: Vec<TypeParamDecl>,
    /// Trait name.
    pub name: Name,
    /// Supertrait bounds in source order.
    pub supertraits: Vec<TypeRef>,
    /// Associated type declarations in source order.
    pub associated_types: Vec<TraitAssociatedTypeDecl>,
    /// Method and associated-function declarations in source order.
    pub methods: Vec<FnDecl>,
    /// Span of the whole declaration.
    pub span: Span,
}

/// One associated type declaration in a trait.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraitAssociatedTypeDecl {
    /// Associated type name.
    pub name: Name,
    /// Span of the whole declaration.
    pub span: Span,
}

/// An inherent `impl Type { ... }` or trait `impl Trait for Type { ... }` block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImplDecl {
    /// Generic type parameters in declaration order.
    pub type_params: Vec<TypeParamDecl>,
    /// Implemented trait with optional generic arguments; `None` for an inherent impl.
    pub trait_ref: Option<TypeRef>,
    /// Implemented type path.
    pub target: Path,
    /// Optional generic arguments on the implemented type path.
    pub target_args: Vec<TypeRef>,
    /// Associated type definitions in a trait impl.
    pub associated_types: Vec<AssociatedTypeImplDecl>,
    /// Associated functions and methods in declaration order.
    pub methods: Vec<FnDecl>,
    /// Span of the whole declaration.
    pub span: Span,
}

/// One associated type definition in a trait impl.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssociatedTypeImplDecl {
    /// Associated type name.
    pub name: Name,
    /// Concrete type assigned to the associated type.
    pub ty: TypeRef,
    /// Span of the whole declaration.
    pub span: Span,
}

/// A function return type.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ValueType {
    /// Runtime value return type.
    Value(TypeRef),
    /// No return value.
    Void,
}

impl ValueType {
    /// Returns the source spelling of this return type.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Value(ty) => ty.name(),
            Self::Void => "Void".to_owned(),
        }
    }
}

/// Parameter types supported in function signatures.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ParamType {
    /// Runtime value parameter with the given type.
    Value(TypeRef),
    /// Compile-time selector value.
    Selector,
    /// Compile-time text value.
    Text,
    /// Compile-time integer value.
    ConstInt,
}

impl ParamType {
    /// Returns whether this parameter is resolved at compile time.
    #[must_use]
    pub const fn is_compile_time(&self) -> bool {
        matches!(self, Self::Selector | Self::Text | Self::ConstInt)
    }

    /// Returns the source spelling of this parameter type.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Value(ty) => ty.name(),
            Self::Selector => "Selector".to_owned(),
            Self::Text => "Text".to_owned(),
            Self::ConstInt => "const Int".to_owned(),
        }
    }
}

/// One function parameter declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Param {
    /// Parameter name, usable as a local variable in the body.
    pub name: Name,
    /// Parameter type.
    pub ty: ParamType,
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
    /// An `await` expression statement.
    Await(AwaitStmt),
    /// A `spawn ...;` expression statement that discards the task handle.
    Spawn(SpawnStmt),
    /// A command-function call.
    Call(CallStmt),
    /// A block-local compile-time constant.
    Const(ConstDecl),
    /// A runtime integer local declaration.
    Let(LetStmt),
    /// A compile-time text local declaration.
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
    /// A `raw { ... };` block of backend commands and proc injections.
    Raw(RawBlock),
    /// A standalone `proc { ... };` backend text injection.
    Proc(ProcStmt),
}

impl Stmt {
    /// Returns the source span of the statement.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Await(statement) => statement.span,
            Self::Spawn(statement) => statement.span,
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
            Self::Raw(statement) => statement.span,
            Self::Proc(statement) => statement.span,
        }
    }
}

/// A `raw { ... };` block of backend commands and proc injections.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawBlock {
    /// Items in source order.
    pub items: Vec<RawBlockItem>,
    /// Span of the whole raw block.
    pub span: Span,
}

/// One item inside a raw block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RawBlockItem {
    /// A backend command terminated by `;`.
    Command(RawCommand),
    /// A proc block that injects literal backend text.
    Proc(ProcStmt),
}

/// A backend command with optional compile-time interpolations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RawCommand {
    /// Command text in source order.
    pub parts: Vec<RawCommandPart>,
    /// Span of the command.
    pub span: Span,
}

/// One piece of a raw command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RawCommandPart {
    /// Decoded literal command text.
    Text {
        /// Decoded source text.
        value: String,
        /// Span of the source literal.
        span: Span,
    },
    /// A compile-time value interpolated into the command.
    Interpolation {
        /// Compile-time value expression.
        argument: Box<CallArg>,
        /// Span of the interpolation including braces.
        span: Span,
    },
}

/// A literal backend text injection.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProcStmt {
    /// Decoded backend text.
    pub text: String,
    /// Span of the proc block.
    pub span: Span,
}

/// An execute-context block that is lowered to its own function.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExecuteStmt {
    /// Clauses in source order.
    pub clauses: Vec<ExecuteClause>,
    /// Block body.
    pub body: Block,
    /// Span of the whole statement.
    pub span: Span,
}

/// One execute clause in source order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ExecuteClause {
    /// `as` selector operand.
    As(SelectorOperand),
    /// `in` dimension operand.
    In(TextOperand),
    /// `positioned` coordinate operands.
    Positioned {
        /// Coordinate operands in x, y, z order.
        coordinates: Box<[IntExpr; 3]>,
        /// Span of the clause.
        span: Span,
    },
    /// `at` selector or anchor operand.
    At(SelectorOperand),
    /// `at nearest_block(...)` search operand.
    AtNearestBlock(BlockSearchTarget),
    /// `at each_block(...)` search operand.
    AtEachBlock(BlockSearchTarget),
    /// `at target_block(...)` search operand.
    AtTargetBlock(TargetBlockTarget),
}

impl ExecuteClause {
    /// Returns the source span of the clause.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::As(operand) | Self::At(operand) => operand.span(),
            Self::In(operand) => operand.span(),
            Self::Positioned { span, .. } => *span,
            Self::AtNearestBlock(target) | Self::AtEachBlock(target) => target.span,
            Self::AtTargetBlock(target) => target.span,
        }
    }
}

/// A selector operand for `execute as` or `execute at`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SelectorOperand {
    /// A single selector value.
    Single(SelectorValue),
    /// A compile-time matrix list of selector values.
    List {
        /// Selector elements in source order.
        elements: Vec<SelectorValue>,
        /// Span including the brackets.
        span: Span,
    },
}

impl SelectorOperand {
    /// Returns the source span of the operand.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Single(value) => value.span(),
            Self::List { span, .. } => *span,
        }
    }
}

/// A compile-time text operand for `in` and block-search clauses.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TextOperand {
    /// A single string literal.
    Single {
        /// Decoded string value.
        value: String,
        /// Source span of the literal.
        span: Span,
    },
    /// A compile-time matrix list of text expressions.
    List {
        /// Text expressions in source order.
        elements: Vec<TextExpr>,
        /// Span including the brackets.
        span: Span,
    },
}

impl TextOperand {
    /// Returns the source span of the operand.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Single { span, .. } | Self::List { span, .. } => *span,
        }
    }
}

/// A nearest-block or all-block search target for an execute block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BlockSearchTarget {
    /// Block id or block tag operand.
    pub block: TextOperand,
    /// Search radius operand.
    pub radius: IntExpr,
    /// Span of the whole clause.
    pub span: Span,
}

/// A view-ray block target for an execute block.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TargetBlockTarget {
    /// Block id or block tag operand.
    pub block: TextOperand,
    /// Span of the whole clause.
    pub span: Span,
}

/// A selector literal or restricted compile-time `select` refinement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SelectorValue {
    /// A bare selector literal.
    Literal {
        /// The selector text, such as `@a`.
        value: String,
        /// Source span of the literal.
        span: Span,
    },
    /// A hook primary entity binding, resolved to `@s` inside its hook.
    Binding(Name),
    /// A fully qualified reference to an exported selector constant.
    Qualified(Path),
    /// A `select(base, p => predicate)` expression.
    Select(Box<SelectExpr>),
}

impl SelectorValue {
    /// Returns the source span of the selector value.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Literal { span, .. } => *span,
            Self::Binding(name) => name.span,
            Self::Qualified(path) => path.span,
            Self::Select(select) => select.span,
        }
    }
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
    /// `p.gamemode == "mode"`
    GamemodeEq {
        /// Game mode name.
        value: String,
        /// Source span.
        span: Span,
    },
    /// `p.gamemode != "mode"`
    GamemodeNe {
        /// Game mode name to exclude.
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
    /// `p.entity_score.key <op> constant`
    EntityScore {
        /// Compiler-managed entity state key.
        key: String,
        /// Key span.
        key_span: Span,
        /// Comparison operator.
        op: CompareOp,
        /// Compile-time integer boundary.
        value: IntExpr,
        /// Source span.
        span: Span,
    },
    /// `p.nbt == "{...}"` exact compound pattern match.
    NbtEq {
        /// Compound NBT pattern passed to the selector.
        value: String,
        /// Source span.
        span: Span,
    },
    /// `p.distance <= constant` or `p.distance >= constant`
    Distance {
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
    /// Returned value expression, absent for `return;`.
    pub value: Option<ValueExpr>,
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

/// A boolean expression used by conditions and boolean locals.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Condition {
    /// A literal `true` or `false`.
    Bool {
        /// Literal value.
        value: bool,
        /// Source span.
        span: Span,
    },
    /// A comparison of two runtime scalar expressions.
    Compare {
        /// Left expression.
        left: IntExpr,
        /// Comparison operator.
        op: CompareOp,
        /// Right expression.
        right: IntExpr,
        /// Source span.
        span: Span,
    },
    /// A bare runtime expression whose type must be `Bool`.
    Value {
        /// Runtime expression.
        expression: IntExpr,
        /// Source span.
        span: Span,
    },
    /// Logical negation.
    Not {
        /// Operand.
        operand: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Short-circuiting conjunction.
    And {
        /// Left operand.
        left: Box<Self>,
        /// Right operand.
        right: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// Short-circuiting disjunction.
    Or {
        /// Left operand.
        left: Box<Self>,
        /// Right operand.
        right: Box<Self>,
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
            | Self::Value { span, .. }
            | Self::Not { span, .. }
            | Self::And { span, .. }
            | Self::Or { span, .. } => *span,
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

/// A `let name[: Type] = expression;` declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LetStmt {
    /// Variable name.
    pub name: Name,
    /// Optional explicit type annotation.
    pub ty: Option<TypeRef>,
    /// Runtime initializer.
    pub value: ValueExpr,
    /// Span of the whole statement.
    pub span: Span,
}

/// Surface type annotation for runtime locals, fields, parameters, returns, and casts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TypeRef {
    /// Runtime 32-bit integer.
    Int,
    /// Runtime boolean.
    Bool,
    /// A named unit enum or struct type.
    Named(Path),
    /// A generic type application such as `Box<Int>`.
    Generic {
        /// Generic type path.
        path: Path,
        /// Type arguments in source order.
        args: Vec<Self>,
    },
    /// An associated type projection such as `Self::Item`, `T::Item`, or `<T as Trait>::Item`.
    Associated {
        /// Base type before `::`.
        base: Box<Self>,
        /// Explicit trait in `<Base as Trait>::Item` form.
        trait_ref: Option<Box<Self>>,
        /// Associated type name.
        name: Name,
        /// Span of the whole projection.
        span: Span,
    },
    /// A runtime array of the given element type.
    Array(Box<Self>),
}

impl TypeRef {
    /// Returns the source spelling of this type.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Int => "Int".to_owned(),
            Self::Bool => "Bool".to_owned(),
            Self::Named(path) => path.joined(),
            Self::Generic { path, args } => format!(
                "{}<{}>",
                path.joined(),
                args.iter().map(Self::name).collect::<Vec<_>>().join(", ")
            ),
            Self::Associated {
                base,
                trait_ref,
                name,
                ..
            } => trait_ref.as_ref().map_or_else(
                || format!("{}::{}", base.name(), name.text),
                |trait_ref| format!("<{} as {}>::{}", base.name(), trait_ref.name(), name.text),
            ),
            Self::Array(inner) => format!("Array<{}>", inner.name()),
        }
    }
}

/// A runtime value expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ValueExpr {
    /// An integer expression.
    Int(IntExpr),
    /// A boolean expression.
    Bool(Condition),
}

impl ValueExpr {
    /// Returns the source span of the expression.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Int(expression) => expression.span(),
            Self::Bool(expression) => expression.span(),
        }
    }
}

/// A compile-time text local declaration such as `let msg = "value: " + value;`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LetTextStmt {
    /// Variable name.
    pub name: Name,
    /// Compile-time string expression.
    pub value: TextExpr,
    /// Span of the whole statement.
    pub span: Span,
}

/// An `name = expression;`, `name.field = expression;`, or
/// `name.field[index] = expression;` assignment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssignStmt {
    /// Assigned variable name.
    pub name: Name,
    /// Field path below the variable, empty for a whole-local assignment.
    pub fields: Vec<Name>,
    /// Optional trailing array index assignment target.
    pub index: Option<IntExpr>,
    /// Runtime value.
    pub value: ValueExpr,
    /// Span of the whole statement.
    pub span: Span,
}

/// An `await` statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AwaitStmt {
    /// Awaited expression.
    pub value: ValueExpr,
    /// Span of the whole statement.
    pub span: Span,
}

/// A `spawn` statement that discards the returned task handle.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SpawnStmt {
    /// Spawn expression.
    pub value: IntExpr,
    /// Span of the whole statement.
    pub span: Span,
}

/// A command-function call statement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CallStmt {
    /// Called function path, or the type path plus associated item name when
    /// `associated` is true.
    pub callee: Path,
    /// Explicit generic type arguments.
    pub type_args: Vec<TypeRef>,
    /// Explicit generic type arguments for an associated function.
    pub method_type_args: Vec<TypeRef>,
    /// Source arguments.
    pub args: Vec<CallArg>,
    /// Whether this call uses `Type::name(...)` associated-function syntax.
    pub associated: bool,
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
    /// A compile-time text expression with literal/integer concatenation.
    TextExpr(TextExpr),
    /// A runtime integer or aggregate expression.
    Int(IntExpr),
    /// A runtime boolean expression.
    Bool(Condition),
    /// The `self` selector value, valid only inside an execute block.
    SelfValue,
    /// A restricted compile-time selector refinement.
    Select(SelectExpr),
    /// A structured compile-time NBT value.
    Nbt(NbtExpr),
}

/// A compile-time text expression.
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
    /// `entity_nbt_text("path")` runtime NBT string interpolation.
    EntityNbtText {
        /// NBT path in the current execution entity.
        path: String,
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
}

impl TextExpr {
    /// Returns the source span of the expression.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Literal { span, .. }
            | Self::Interpolate { span, .. }
            | Self::EntityNbtText { span, .. }
            | Self::Concat { span, .. } => *span,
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

/// A compile-time or runtime scalar expression.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum IntExpr {
    /// An integer literal.
    Literal {
        /// Literal value.
        value: i32,
        /// Source span.
        span: Span,
    },
    /// A struct literal such as `Point { x: 1, y: 2 }`.
    StructLiteral {
        /// Struct type path.
        path: Path,
        /// Explicit generic type arguments.
        type_args: Vec<TypeRef>,
        /// Field initializers in source order.
        fields: Vec<StructFieldInit>,
        /// Source span.
        span: Span,
    },
    /// An array literal such as `[1, 2, 3]`.
    ArrayLiteral {
        /// Element expressions in source order.
        elements: Vec<ValueExpr>,
        /// Source span.
        span: Span,
    },
    /// An indexed array read such as `values[index]`.
    Index {
        /// Array value being indexed.
        base: Box<Self>,
        /// Runtime integer index.
        index: Box<Self>,
        /// Source span.
        span: Span,
    },
    /// A postfix field access such as `points[index].x`.
    Field {
        /// Value containing the field.
        base: Box<Self>,
        /// Field name.
        field: Name,
        /// Source span.
        span: Span,
    },
    /// A built-in array method call such as `values.push(item)`.
    MethodCall {
        /// Array receiver.
        receiver: Box<Self>,
        /// Method name.
        method: Name,
        /// Explicit generic type arguments.
        type_args: Vec<TypeRef>,
        /// Runtime value arguments in source order.
        args: Vec<ValueExpr>,
        /// Source span.
        span: Span,
    },
    /// A `true` or `false` literal.
    BoolLiteral {
        /// Literal value.
        value: bool,
        /// Source span.
        span: Span,
    },
    /// An enum variant such as `Color::Red` or `Bool::True`.
    EnumVariant {
        /// Enum type path.
        path: Path,
        /// Explicit generic type arguments.
        type_args: Vec<TypeRef>,
        /// Variant name.
        variant: Name,
        /// Span of the whole variant expression.
        span: Span,
    },
    /// An explicit `value as Type` conversion.
    Cast {
        /// Converted expression.
        value: Box<Self>,
        /// Target type.
        ty: TypeRef,
        /// Span of the whole cast expression.
        span: Span,
    },
    /// A reference to an imported or qualified constant.
    Constant(Path),
    /// `await <expression>`.
    Await {
        /// Awaited call, task handle, or wait primitive.
        value: Box<Self>,
        /// Span of the whole await expression.
        span: Span,
    },
    /// `spawn <call>` starts an async function and returns a `Task<T>` handle.
    Spawn {
        /// Called function or method path.
        callee: Path,
        /// Explicit generic type arguments.
        type_args: Vec<TypeRef>,
        /// Explicit generic type arguments for an associated function.
        method_type_args: Vec<TypeRef>,
        /// Source arguments.
        args: Vec<CallArg>,
        /// Whether this call uses `Type::name(...)` associated-function syntax.
        associated: bool,
        /// Span of the whole spawn expression.
        span: Span,
    },
    /// A call to a user function or a method reached through a dotted path.
    Call {
        /// Called function path.
        callee: Path,
        /// Explicit generic type arguments.
        type_args: Vec<TypeRef>,
        /// Arguments in source order.
        args: Vec<CallArg>,
        /// Span of the call expression.
        span: Span,
    },
    /// An associated function call such as `Point::origin()` or `lib.util.Point::origin()`.
    AssociatedCall {
        /// Generic arguments on the type path, when present.
        type_args: Vec<TypeRef>,
        /// Explicit generic type arguments for the associated function.
        method_type_args: Vec<TypeRef>,
        /// Type path before `::`.
        type_path: Path,
        /// Associated function name after `::`.
        name: Box<Name>,
        /// Arguments in source order.
        args: Vec<CallArg>,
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
    /// Runtime integer NBT query for the current execution entity.
    EntityNbtInt {
        /// NBT path in the current entity.
        path: String,
        /// Source span.
        span: Span,
    },
    /// Runtime integer NBT query for the block at the current execution position.
    BlockNbtInt {
        /// NBT path in the current block entity.
        path: String,
        /// Source span.
        span: Span,
    },
    /// Runtime integer scoreboard value for the current execution entity.
    EntityScore {
        /// Compiler-managed score key.
        key: String,
        /// Source span.
        span: Span,
    },
    /// Whether the block at the current position matches a block predicate.
    BlockMatches {
        /// Block id with optional state properties.
        block: String,
        /// Source span.
        span: Span,
    },
    /// Floor of one current execution-position coordinate.
    PositionInt {
        /// Coordinate axis: `x`, `y`, or `z`.
        axis: String,
        /// Source span.
        span: Span,
    },
    /// Number of entities matched by a selector at the current context.
    EntityCount {
        /// Selector whose matching entities are counted.
        selector: Box<SelectorValue>,
        /// Source span.
        span: Span,
    },
    /// Persistent integer value keyed by the current execution position.
    LocationScore {
        /// Compiler-managed score key.
        key: String,
        /// Source span.
        span: Span,
    },
    /// Persistent integer value independent of the execution entity and position.
    GlobalScore {
        /// Compiler-managed score key.
        key: String,
        /// Source span.
        span: Span,
    },
    /// Runtime test of a compile-time data-pack predicate definition.
    PredicateMatches {
        /// Compile-time text expression containing the predicate JSON.
        condition: TextExpr,
        /// Source span.
        span: Span,
    },
    /// Runtime test whether the block at the current position matches NBT.
    BlockNbtMatches {
        /// Compile-time compound pattern.
        nbt: NbtExpr,
        /// Source span.
        span: Span,
    },
    /// Current vanilla world game time in ticks.
    GameTime {
        /// Source span.
        span: Span,
    },
    /// Runtime numeric query for a game rule.
    GameRule {
        /// Game rule name, such as `playersSleepingPercentage`.
        rule: String,
        /// Source span.
        span: Span,
    },
}

/// One field initializer inside a struct literal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StructFieldInit {
    /// Field name.
    pub name: Name,
    /// Field value expression.
    pub value: ValueExpr,
    /// Span of the initializer.
    pub span: Span,
}

impl IntExpr {
    /// Returns the source span of the expression.
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Literal { span, .. }
            | Self::StructLiteral { span, .. }
            | Self::ArrayLiteral { span, .. }
            | Self::Index { span, .. }
            | Self::Field { span, .. }
            | Self::MethodCall { span, .. }
            | Self::BoolLiteral { span, .. }
            | Self::EnumVariant { span, .. }
            | Self::Cast { span, .. }
            | Self::Neg { span, .. }
            | Self::Binary { span, .. }
            | Self::Group { span, .. }
            | Self::EntityNbtInt { span, .. }
            | Self::BlockNbtInt { span, .. }
            | Self::EntityScore { span, .. }
            | Self::EntityCount { span, .. }
            | Self::BlockMatches { span, .. }
            | Self::PositionInt { span, .. }
            | Self::LocationScore { span, .. }
            | Self::GlobalScore { span, .. }
            | Self::PredicateMatches { span, .. }
            | Self::BlockNbtMatches { span, .. }
            | Self::GameTime { span }
            | Self::GameRule { span, .. }
            | Self::Await { span, .. }
            | Self::Spawn { span, .. }
            | Self::Call { span, .. }
            | Self::AssociatedCall { span, .. } => *span,
            Self::Constant(path) => path.span,
        }
    }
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
    /// Optional leading compile-time block filter on a block interaction hook.
    pub block_filter: Option<HookBlockFilter>,
    /// Optional named dimension transition filters on a dimension change hook.
    pub dimension_filter: Option<HookDimensionFilter>,
    /// Optional statistic threshold specification for `hook stat(...)`.
    pub stat: Option<StatHookSpec>,
    /// Hook body.
    pub body: Block,
    /// Span of the whole declaration.
    pub span: Span,
}

/// Compile-time block id filter for an event hook.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookBlockFilter {
    /// Vanilla block id used to restrict the provider location predicate.
    pub block: String,
    /// Source span of the block id.
    pub span: Span,
}

/// A compile-time string filter attached to a hook declaration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookTextFilter {
    /// Filter value.
    pub value: String,
    /// Source span of the value.
    pub span: Span,
}

/// Compile-time source and target dimension filters for a dimension change hook.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HookDimensionFilter {
    /// Optional source dimension id.
    pub from: Option<HookTextFilter>,
    /// Optional target dimension id.
    pub to: Option<HookTextFilter>,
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
    /// Whether dropping below the threshold re-arms the hook.
    pub rearm: bool,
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

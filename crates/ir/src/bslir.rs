//! Textual `.bslir` encoding and decoding for lowered IR programs.
//!
//! The format is line-oriented and deterministic. Version 3 documents contain
//! one `bslir 3` header, one required `target="<version>"` field naming the
//! exact backend that selected target-dependent source, one `limits` metadata
//! line recording the effective compile limits, and one or more `program`
//! blocks. Version 2 documents require a target field but have no limits line;
//! version 1 documents remain readable as legacy targetless IR. Strings use
//! JSON-style escapes, call syntax encodes runtime expressions, and block
//! terminators must be the final line of their block. Source spans are not
//! represented because they would refer to the original `.bsl` snapshot rather
//! than this file. A targeted document can contain legacy independent programs
//! or one module bundle: the first program then owns the only `main` and hooks,
//! while the remaining namespace programs may omit `main`.

use crate::{Block, Function, Hook, HookState, Limits, Operation, Program, Terminator};
use lang_frontend::{
    AnalyzedArrayExpr, AnalyzedCompareShape, AnalyzedCondition, AnalyzedDimensionFilter,
    AnalyzedExecuteBranch, AnalyzedHookPayloadSlot, AnalyzedIntExpr, AnalyzedStatHook,
    AnalyzedStructExpr, AnalyzedStructField, AnalyzedTextPart, AnalyzedValueExpr, CheckedType,
    CompareOp, IntOp, Span,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The `.bslir` format version emitted by [`encode`].
pub const VERSION: u32 = 3;

const LEGACY_VERSION: u32 = 1;
const TARGETED_V2_VERSION: u32 = 2;

/// A parse or structural error in a `.bslir` file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Error {
    /// Byte offset in the input where the error was detected.
    pub offset: usize,
    /// Human-readable explanation.
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}", self.message)
    }
}

impl std::error::Error for Error {}

/// One decoded `.bslir` document.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Document {
    header: Header,
    limits: Option<Limits>,
    programs: Vec<Program>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum Header {
    Legacy,
    Targeted {
        version: u32,
        target: String,
        offset: usize,
    },
}

/// A `.bslir` document whose recorded target differs from the selected target.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TargetMismatch {
    /// Exact backend version recorded in the `.bslir` header.
    pub recorded: String,
    /// Byte offset of the recorded `target` field.
    pub offset: usize,
}

impl std::fmt::Display for TargetMismatch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "recorded target `{}` is incompatible with the selected backend",
            self.recorded
        )
    }
}

impl std::error::Error for TargetMismatch {}

impl Document {
    /// Returns the textual format version of this decoded document.
    #[must_use]
    pub const fn format_version(&self) -> u32 {
        match &self.header {
            Header::Legacy => LEGACY_VERSION,
            Header::Targeted { version, .. } => *version,
        }
    }

    /// Returns the recorded exact target version, or `None` for legacy v1 IR.
    #[must_use]
    pub const fn target(&self) -> Option<&str> {
        match &self.header {
            Header::Legacy => None,
            Header::Targeted { target, .. } => Some(target.as_str()),
        }
    }

    /// Returns the byte offset of the recorded `target` field, if present.
    #[must_use]
    pub const fn target_offset(&self) -> Option<usize> {
        match &self.header {
            Header::Legacy => None,
            Header::Targeted { offset, .. } => Some(*offset),
        }
    }

    /// Returns the recorded compile limits for version 3 documents.
    #[must_use]
    pub const fn limits(&self) -> Option<Limits> {
        self.limits
    }

    /// Returns the lowered programs in document order.
    #[must_use]
    pub fn programs(&self) -> &[Program] {
        &self.programs
    }

    /// Re-encodes this document in its original format version.
    #[must_use]
    pub fn encode(&self) -> String {
        match &self.header {
            Header::Legacy => encode_programs(LEGACY_VERSION, None, None, &self.programs),
            Header::Targeted {
                version, target, ..
            } => encode_programs(
                *version,
                Some(target.as_str()),
                (*version == VERSION).then(|| self.limits.unwrap_or_default()),
                &self.programs,
            ),
        }
    }

    /// Consumes the document and returns its programs for one selected target.
    ///
    /// Legacy version 1 documents have no target and are accepted as
    /// targetless input. Version 2 and version 3 documents require `selected`
    /// to equal the exact recorded target version.
    ///
    /// # Errors
    ///
    /// Returns the recorded target and its byte offset when a targeted
    /// document was emitted for a different target.
    pub fn into_programs_for_target(self, selected: &str) -> Result<Vec<Program>, TargetMismatch> {
        let Self {
            header,
            limits: _,
            programs,
        } = self;
        match header {
            Header::Legacy => Ok(programs),
            Header::Targeted { target, offset, .. } => {
                if target == selected {
                    Ok(programs)
                } else {
                    Err(TargetMismatch {
                        recorded: target,
                        offset,
                    })
                }
            }
        }
    }
}

/// Encodes lowered IR programs as one canonical v3 `.bslir` document with
/// default limits.
///
/// `target_version` must be the exact, validated backend version selected for
/// the source that produced `programs`. This crate does not consult profile
/// data or validate the version. The caller is responsible for validating the
/// programs and target first. Encoding never fails; it writes the format header
/// even for an empty program list.
#[must_use]
pub fn encode(programs: &[Program], target_version: &str) -> String {
    encode_with_limits(programs, target_version, Limits::default())
}

/// Encodes lowered IR programs as one canonical v3 `.bslir` document with
/// explicit compile limits.
#[must_use]
pub fn encode_with_limits(programs: &[Program], target_version: &str, limits: Limits) -> String {
    debug_assert!(
        !target_version.is_empty(),
        "target version must not be empty"
    );
    encode_programs(VERSION, Some(target_version), Some(limits), programs)
}

fn encode_programs(
    version: u32,
    target: Option<&str>,
    limits: Option<Limits>,
    programs: &[Program],
) -> String {
    let mut output = format!("bslir {version}\n");
    if let Some(target) = target {
        let _ = writeln!(output, "target={}", quote(target));
    }
    if let Some(limits) = limits {
        let _ = writeln!(
            output,
            "limits max_recursion_depth={} max_concurrent_tasks={} max_matrix_expansion={}",
            limits.max_recursion_depth, limits.max_concurrent_tasks, limits.max_matrix_expansion
        );
    }
    for program in programs {
        let _ = writeln!(output);
        write_program(&mut output, program);
    }
    output
}

fn write_program(output: &mut String, program: &Program) {
    let _ = writeln!(output, "program {} {{", quote(&program.namespace));
    write_string_list_field(
        output,
        1,
        "entity_score_keys",
        program.entity_score_keys.iter().map(String::as_str),
    );
    write_string_list_field(
        output,
        1,
        "location_score_keys",
        program.location_score_keys.iter().map(String::as_str),
    );
    write_string_list_field(
        output,
        1,
        "global_score_keys",
        program.global_score_keys.iter().map(String::as_str),
    );
    write_string_list_field(
        output,
        1,
        "predicate_conditions",
        program.predicate_conditions.iter().map(String::as_str),
    );
    for (name, fields) in &program.structs {
        let _ = writeln!(output, "  struct {} {{", quote(name));
        for (field, ty) in fields {
            let _ = writeln!(
                output,
                "    field {} = {}",
                quote(field),
                format_checked_type(ty)
            );
        }
        let _ = writeln!(output, "  }}");
    }
    for function in &program.functions {
        let _ = writeln!(output);
        write_function(output, 1, function);
    }
    for hook in &program.hooks {
        let _ = writeln!(output);
        write_hook(output, 1, hook);
    }
    let _ = writeln!(output, "}}");
}

fn write_string_list_field(
    output: &mut String,
    indent: usize,
    name: &str,
    values: impl IntoIterator<Item = impl AsRef<str>>,
) {
    let items = values
        .into_iter()
        .map(|value| quote(value.as_ref()))
        .collect::<Vec<_>>()
        .join(", ");
    write_line(output, indent, &format!("{name}=[{items}]"));
}

fn write_function(output: &mut String, indent: usize, function: &Function) {
    let _ = writeln!(
        output,
        "{}function {} {{",
        padding(indent),
        quote(&function.name)
    );
    if let Some(public_name) = &function.public_name {
        write_line(
            output,
            indent + 1,
            &format!("public_name={}", quote(public_name)),
        );
    }
    if let Some(overload_group) = &function.overload_group {
        write_line(
            output,
            indent + 1,
            &format!("overload_group={}", quote(overload_group)),
        );
    }
    write_line(output, indent + 1, &format!("public={}", function.public));
    write_line(output, indent + 1, &format!("async={}", function.is_async));
    write_line(
        output,
        indent + 1,
        &format!("locals={}", function.local_count),
    );
    write_line(
        output,
        indent + 1,
        &format!("params={}", function.parameter_count),
    );
    let parameter_types = function
        .parameter_types
        .iter()
        .map(format_checked_type)
        .collect::<Vec<_>>()
        .join(", ");
    write_line(
        output,
        indent + 1,
        &format!("param_types=[{parameter_types}]"),
    );
    let local_types = function
        .local_types
        .iter()
        .map(format_checked_type)
        .collect::<Vec<_>>()
        .join(", ");
    write_line(output, indent + 1, &format!("local_types=[{local_types}]"));
    write_line(
        output,
        indent + 1,
        &format!("anchors={}", function.anchor_count),
    );
    let return_type = function
        .return_type
        .as_ref()
        .map_or_else(|| "none".to_owned(), format_checked_type);
    write_line(output, indent + 1, &format!("return_type={return_type}"));
    for (index, block) in function.blocks.iter().enumerate() {
        write_block(output, indent + 1, index, block);
    }
    let _ = writeln!(output, "{}}}", padding(indent));
}

fn write_hook(output: &mut String, indent: usize, hook: &Hook) {
    let _ = writeln!(output, "{}hook {} {{", padding(indent), quote(&hook.event));
    write_line(output, indent + 1, &format!("period={}", hook.period));
    write_line(
        output,
        indent + 1,
        &format!(
            "block_filter={}",
            option_string(hook.block_filter.as_deref())
        ),
    );
    write_line(
        output,
        indent + 1,
        &format!(
            "dimension_filter={}",
            format_dimension_filter(hook.dimension_filter.as_ref())
        ),
    );
    write_line(
        output,
        indent + 1,
        &format!("stat={}", format_stat(hook.stat.as_ref())),
    );
    let payloads = hook
        .payloads
        .iter()
        .map(|payload| format!("[{}, {}]", payload.index, payload.slot))
        .collect::<Vec<_>>()
        .join(", ");
    write_line(output, indent + 1, &format!("payloads=[{payloads}]"));
    let states = hook
        .states
        .iter()
        .map(|state| format!("[{}, {}]", state.slot, state.initial))
        .collect::<Vec<_>>()
        .join(", ");
    write_line(output, indent + 1, &format!("states=[{states}]"));
    write_function(output, indent + 1, &hook.function);
    let _ = writeln!(output, "{}}}", padding(indent));
}

fn write_block(output: &mut String, indent: usize, index: usize, block: &Block) {
    let _ = writeln!(output, "{}block {index} {{", padding(indent));
    for operation in &block.operations {
        write_line(output, indent + 1, &format_operation(operation));
    }
    write_line(output, indent + 1, &format_terminator(&block.terminator));
    let _ = writeln!(output, "{}}}", padding(indent));
}

fn write_line(output: &mut String, indent: usize, content: &str) {
    let _ = writeln!(output, "{}{content}", padding(indent));
}

fn padding(indent: usize) -> String {
    "  ".repeat(indent)
}

#[allow(clippy::too_many_lines)]
fn format_operation(operation: &Operation) -> String {
    match operation {
        Operation::Tellraw { selector, text } => {
            format!("tellraw selector={} text={}", quote(selector), quote(text))
        }
        Operation::TellrawParts { selector, parts } => format!(
            "tellraw_parts selector={} parts={}",
            quote(selector),
            format_text_parts(parts)
        ),
        Operation::Raw { command } => format!("raw command={}", quote(command)),
        Operation::Proc { text } => format!("proc text={}", quote(text)),
        Operation::FillRelative { from, to, block } => format!(
            "fill_relative from={} to={} block={}",
            format_position(from),
            format_position(to),
            quote(block)
        ),
        Operation::Translate { offset } => {
            format!("translate offset={}", format_position(offset))
        }
        Operation::SetLocationScore { key, value } => format!(
            "set_location_score key={} value={}",
            quote(key),
            format_expr(value)
        ),
        Operation::SetEntityScore { key, value } => format!(
            "set_entity_score key={} value={}",
            quote(key),
            format_expr(value)
        ),
        Operation::SetGlobalScore { key, value } => format!(
            "set_global_score key={} value={}",
            quote(key),
            format_expr(value)
        ),
        Operation::Actionbar { selector, parts } => format!(
            "actionbar selector={} parts={}",
            quote(selector),
            format_text_parts(parts)
        ),
        Operation::PlaySound {
            selector,
            sound,
            source,
            volume,
            pitch,
        } => format!(
            "play_sound selector={} sound={} source={} volume={volume} pitch={pitch}",
            quote(selector),
            quote(sound),
            quote(source)
        ),
        Operation::ExecuteAtNearestBlock {
            block,
            radius,
            function,
        } => format!(
            "execute_at_nearest_block block={} radius={radius} function={}",
            quote(block),
            quote(function)
        ),
        Operation::ExecuteAtEachBlock {
            block,
            radius,
            function,
        } => format!(
            "execute_at_each_block block={} radius={radius} function={}",
            quote(block),
            quote(function)
        ),
        Operation::ExecuteAtTargetBlock { block, function } => format!(
            "execute_at_target_block block={} function={}",
            quote(block),
            quote(function)
        ),
        Operation::Call {
            function,
            namespace,
            public_name,
            arguments,
        } => {
            let mut fields = format!("call function={}", quote(function));
            if !namespace.is_empty() {
                let _ = write!(fields, " namespace={}", quote(namespace));
            }
            if let Some(public_name) = public_name {
                let _ = write!(fields, " public_name={}", quote(public_name));
            }
            let _ = write!(fields, " arguments={}", format_value_list(arguments));
            fields
        }
        Operation::Spawn {
            slot,
            function,
            namespace,
            public_name,
            arguments,
            return_type,
        } => {
            let mut fields = format!("spawn slot={slot} function={}", quote(function));
            if !namespace.is_empty() {
                let _ = write!(fields, " namespace={}", quote(namespace));
            }
            if let Some(public_name) = public_name {
                let _ = write!(fields, " public_name={}", quote(public_name));
            }
            let _ = write!(fields, " arguments={}", format_value_list(arguments));
            let return_type = return_type
                .as_ref()
                .map_or_else(|| "none".to_owned(), format_checked_type);
            let _ = write!(fields, " return_type={return_type}");
            fields
        }
        Operation::TaskCancel { task } => {
            format!("task_cancel task={}", format_expr(task))
        }
        Operation::ExecuteBlock {
            selector,
            position,
            dimension,
            at_anchor,
            at_selector,
            function,
        } => format!(
            "execute_block selector={} position={} dimension={} at_anchor={} at_selector={} function={}",
            option_string(selector.as_deref()),
            option_position(*position),
            option_string(dimension.as_deref()),
            at_anchor.map_or_else(|| "none".to_owned(), |slot| slot.to_string()),
            option_string(at_selector.as_deref()),
            quote(function)
        ),
        Operation::ExecuteMatrix { branches, function } => {
            let branches = branches
                .iter()
                .map(format_execute_branch)
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "execute_matrix function={} branches=[{branches}]",
                quote(function)
            )
        }
        Operation::AnchorSpawn { slot, position } => format!(
            "anchor_spawn slot={slot} position={}",
            format_position(position)
        ),
        Operation::AnchorDestroy { slot } => format!("anchor_destroy slot={slot}"),
        Operation::Let { slot, value } => {
            format!("let slot={slot} value={}", format_expr(value))
        }
        Operation::Assign { slot, value } => {
            format!("assign slot={slot} value={}", format_expr(value))
        }
        Operation::LetValue { slot, value } => {
            format!("let_value slot={slot} value={}", format_value(value))
        }
        Operation::AssignValue { slot, value } => {
            format!("assign_value slot={slot} value={}", format_value(value))
        }
        Operation::SetField {
            slot,
            fields,
            value,
        } => {
            let paths = fields
                .iter()
                .map(|field| quote(field))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "set_field slot={slot} fields=[{paths}] value={}",
                format_value(value)
            )
        }
        Operation::SetIndex {
            slot,
            fields,
            index,
            value,
        } => {
            let paths = fields
                .iter()
                .map(|field| quote(field))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "set_index slot={slot} fields=[{paths}] index={} value={}",
                format_expr(index),
                format_value(value)
            )
        }
        Operation::ResetLoopCounter { slot, limit } => {
            format!("reset_loop_counter slot={slot} limit={limit}")
        }
        Operation::DecrementLoopCounter { slot } => {
            format!("decrement_loop_counter slot={slot}")
        }
    }
}

fn format_terminator(terminator: &Terminator) -> String {
    match terminator {
        Terminator::Suspend { ticks, next } => {
            format!("suspend ticks={ticks} next={next}")
        }
        Terminator::WaitUntil {
            condition,
            next,
            site,
        } => format!(
            "wait_until condition={} next={next} site={site}",
            format_condition(condition)
        ),
        Terminator::AwaitCall {
            function,
            namespace,
            public_name,
            arguments,
            result,
            next,
        } => {
            let mut fields = format!("await_call function={}", quote(function));
            if !namespace.is_empty() {
                let _ = write!(fields, " namespace={}", quote(namespace));
            }
            if let Some(public_name) = public_name {
                let _ = write!(fields, " public_name={}", quote(public_name));
            }
            let _ = write!(fields, " arguments={}", format_value_list(arguments));
            let _ = write!(fields, " result={}", format_await_result(result.as_ref()));
            let _ = write!(fields, " next={next}");
            fields
        }
        Terminator::AwaitTask { task, result, next } => format!(
            "await_task task={} result={} next={next}",
            format_expr(task),
            format_await_result(result.as_ref())
        ),
        Terminator::Jump { target } => format!("jump target={target}"),
        Terminator::Branch {
            condition,
            then_block,
            else_block,
        } => format!(
            "branch condition={} then_block={then_block} else_block={else_block}",
            format_condition(condition)
        ),
        Terminator::LoopBranch {
            condition,
            body_block,
            exit_block,
            remaining_slot,
            exit_slot,
        } => format!(
            "loop_branch condition={} body_block={body_block} exit_block={exit_block} remaining_slot={remaining_slot} exit_slot={exit_slot}",
            format_condition(condition)
        ),
        Terminator::ReturnValue { value } => {
            format!("return_value value={}", format_value(value))
        }
        Terminator::Return => "return".to_owned(),
    }
}

#[allow(clippy::too_many_lines)]
fn format_expr(expression: &AnalyzedIntExpr) -> String {
    match expression {
        AnalyzedIntExpr::Literal(value) => value.to_string(),
        AnalyzedIntExpr::Local(slot) => format!("local({slot})"),
        AnalyzedIntExpr::PlayerHealth => "player_health()".to_owned(),
        AnalyzedIntExpr::PlayerY => "player_y()".to_owned(),
        AnalyzedIntExpr::EntityNbtInt { path } => {
            format!("entity_nbt_int({})", quote(path))
        }
        AnalyzedIntExpr::BlockNbtInt { path } => {
            format!("block_nbt_int({})", quote(path))
        }
        AnalyzedIntExpr::EntityScore { key } => format!("entity_score({})", quote(key)),
        AnalyzedIntExpr::EntityCount { selector } => {
            format!("entity_count({})", quote(selector))
        }
        AnalyzedIntExpr::BlockMatches { block } => {
            format!("block_matches({})", quote(block))
        }
        AnalyzedIntExpr::PositionInt { axis } => format!("position_int({axis})"),
        AnalyzedIntExpr::LocationScore { key } => format!("location_score({})", quote(key)),
        AnalyzedIntExpr::GlobalScore { key } => format!("global_score({})", quote(key)),
        AnalyzedIntExpr::PredicateMatches { index } => format!("predicate_matches({index})"),
        AnalyzedIntExpr::GameTime => "game_time()".to_owned(),
        AnalyzedIntExpr::GameRule { rule } => format!("gamerule_int({})", quote(rule)),
        AnalyzedIntExpr::Neg(operand) => format!("neg({})", format_expr(operand)),
        AnalyzedIntExpr::Compare { op, left, right } => {
            let name = match op {
                CompareOp::Lt => "lt",
                CompareOp::Le => "le",
                CompareOp::Gt => "gt",
                CompareOp::Ge => "ge",
                CompareOp::Eq => "eq",
                CompareOp::Ne => "ne",
            };
            format!("{name}({}, {})", format_expr(left), format_expr(right))
        }
        AnalyzedIntExpr::Not(operand) => format!("not({})", format_expr(operand)),
        AnalyzedIntExpr::And(left, right) => {
            format!("and({}, {})", format_expr(left), format_expr(right))
        }
        AnalyzedIntExpr::Or(left, right) => {
            format!("or({}, {})", format_expr(left), format_expr(right))
        }
        AnalyzedIntExpr::EnumCast {
            value,
            discriminants,
        } => {
            let items = discriminants
                .iter()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            format!("enum_cast({}, [{items}])", format_expr(value))
        }
        AnalyzedIntExpr::StructField { base, field } => {
            format!(
                "struct_field({}, {})",
                format_struct_expr(base),
                quote(field)
            )
        }
        AnalyzedIntExpr::StructCompare {
            left,
            right,
            leaves,
            negated,
        } => {
            let paths = leaves
                .iter()
                .map(|leaf| quote(leaf))
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "struct_compare({}, {}, [{paths}], {negated})",
                format_struct_expr(left),
                format_struct_expr(right)
            )
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => format!(
            "array_read({}, {})",
            format_array_expr(base),
            format_expr(index)
        ),
        AnalyzedIntExpr::ArrayLen { base } => format!("array_len({})", format_array_expr(base)),
        AnalyzedIntExpr::ValueCompare {
            left,
            right,
            shape,
            negated,
        } => format!(
            "value_compare({}, {}, {}, {negated})",
            format_value(left),
            format_value(right),
            format_shape(shape)
        ),
        AnalyzedIntExpr::Binary { op, left, right } => {
            let name = match op {
                IntOp::Add => "add",
                IntOp::Sub => "sub",
                IntOp::Mul => "mul",
                IntOp::Div => "div",
                IntOp::Rem => "rem",
            };
            format!("{name}({}, {})", format_expr(left), format_expr(right))
        }
        AnalyzedIntExpr::Call {
            function,
            namespace,
            public_name,
            arguments,
            ..
        } => format_call(
            "call",
            function,
            namespace,
            public_name.as_deref(),
            arguments,
        ),
    }
}

fn format_call(
    name: &str,
    function: &str,
    namespace: &str,
    public_name: Option<&str>,
    arguments: &[AnalyzedValueExpr],
) -> String {
    if namespace.is_empty() && public_name.is_none() {
        format!(
            "{name}({}, {})",
            quote(function),
            format_value_list(arguments)
        )
    } else {
        let namespace = if namespace.is_empty() {
            "none".to_owned()
        } else {
            quote(namespace)
        };
        let public_name = public_name.map_or_else(|| "none".to_owned(), quote);
        format!(
            "{name}({}, {namespace}, {public_name}, {})",
            quote(function),
            format_value_list(arguments)
        )
    }
}

fn format_value_list(values: &[AnalyzedValueExpr]) -> String {
    let items = values
        .iter()
        .map(format_value)
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{items}]")
}

fn format_execute_branch(branch: &AnalyzedExecuteBranch) -> String {
    match branch {
        AnalyzedExecuteBranch::Block {
            selector,
            position,
            dimension,
            at_anchor,
            at_selector,
        } => format!(
            "execute_block_branch({}, {}, {}, {}, {})",
            option_string(selector.as_deref()),
            option_position(*position),
            option_string(dimension.as_deref()),
            at_anchor.map_or_else(|| "none".to_owned(), |slot| slot.to_string()),
            option_string(at_selector.as_deref())
        ),
        AnalyzedExecuteBranch::AtNearestBlock { block, radius } => format!(
            "execute_at_nearest_block_branch({}, {radius})",
            quote(block)
        ),
        AnalyzedExecuteBranch::AtEachBlock { block, radius } => {
            format!("execute_at_each_block_branch({}, {radius})", quote(block))
        }
        AnalyzedExecuteBranch::AtTargetBlock { block } => {
            format!("execute_at_target_block_branch({})", quote(block))
        }
    }
}

fn format_checked_type(ty: &CheckedType) -> String {
    match ty {
        CheckedType::Int => "type_int()".to_owned(),
        CheckedType::Bool => "type_bool()".to_owned(),
        CheckedType::Enum(name) => format!("type_enum({})", quote(name)),
        CheckedType::Struct(name) => format!("type_struct({})", quote(name)),
        CheckedType::Array(inner) => format!("type_array({})", format_checked_type(inner)),
        CheckedType::Task(Some(inner)) => format!("type_task({})", format_checked_type(inner)),
        CheckedType::Task(None) => "type_task_void()".to_owned(),
    }
}

fn format_await_result(result: Option<&crate::AwaitResult>) -> String {
    result.map_or_else(
        || "none".to_owned(),
        |result| {
            format!(
                "await_result({}, {})",
                result.slot,
                format_checked_type(&result.ty)
            )
        },
    )
}

fn format_value(value: &AnalyzedValueExpr) -> String {
    match value {
        AnalyzedValueExpr::Scalar(expression) => format!("scalar({})", format_expr(expression)),
        AnalyzedValueExpr::Struct(expression) => {
            format!("struct({})", format_struct_expr(expression))
        }
        AnalyzedValueExpr::Array(expression) => {
            format!("array({})", format_array_expr(expression))
        }
    }
}

fn format_array_expr(expression: &AnalyzedArrayExpr) -> String {
    match expression {
        AnalyzedArrayExpr::Local(slot) => format!("array_local({slot})"),
        AnalyzedArrayExpr::Field { base, field } => format!(
            "array_field({}, {})",
            format_struct_expr(base),
            quote(field)
        ),
        AnalyzedArrayExpr::Index { base, index } => format!(
            "array_index({}, {})",
            format_array_expr(base),
            format_expr(index)
        ),
        AnalyzedArrayExpr::Literal(elements) => {
            let items = elements
                .iter()
                .map(format_value)
                .collect::<Vec<_>>()
                .join(", ");
            format!("array_literal([{items}])")
        }
        AnalyzedArrayExpr::Push { base, value } => format!(
            "array_push({}, {})",
            format_array_expr(base),
            format_value(value)
        ),
        AnalyzedArrayExpr::Concat { left, right } => format!(
            "array_concat({}, {})",
            format_array_expr(left),
            format_array_expr(right)
        ),
        AnalyzedArrayExpr::Remove { base, index } => format!(
            "array_remove({}, {})",
            format_array_expr(base),
            format_expr(index)
        ),
        AnalyzedArrayExpr::Call {
            function,
            namespace,
            public_name,
            arguments,
            ..
        } => format_call(
            "array_call",
            function,
            namespace,
            public_name.as_deref(),
            arguments,
        ),
    }
}

fn format_shape(shape: &AnalyzedCompareShape) -> String {
    match shape {
        AnalyzedCompareShape::Scalar => "shape_scalar()".to_owned(),
        AnalyzedCompareShape::Struct(fields) => {
            format!("shape_struct([{}])", format_shape_fields(fields))
        }
        AnalyzedCompareShape::NamedStruct { name, fields } => format!(
            "shape_named_struct({}, [{}])",
            quote(name),
            format_shape_fields(fields)
        ),
        AnalyzedCompareShape::StructRef(name) => format!("shape_struct_ref({})", quote(name)),
        AnalyzedCompareShape::Array(inner) => format!("shape_array({})", format_shape(inner)),
    }
}

fn format_shape_fields(fields: &[(String, AnalyzedCompareShape)]) -> String {
    fields
        .iter()
        .map(|(name, shape)| format!("field({}, {})", quote(name), format_shape(shape)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_struct_expr(expression: &AnalyzedStructExpr) -> String {
    match expression {
        AnalyzedStructExpr::Local(slot) => format!("struct_local({slot})"),
        AnalyzedStructExpr::Field { base, field } => format!(
            "struct_access({}, {})",
            format_struct_expr(base),
            quote(field)
        ),
        AnalyzedStructExpr::ArrayElement { base, index } => format!(
            "array_element({}, {})",
            format_array_expr(base),
            format_expr(index)
        ),
        AnalyzedStructExpr::Construct { ty, fields } => {
            let items = fields
                .iter()
                .map(|field| {
                    format!(
                        "field({}, {})",
                        quote(&field.name),
                        format_value(&field.value)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ");
            format!("struct_construct({}, [{items}])", quote(ty))
        }
        AnalyzedStructExpr::Call {
            function,
            namespace,
            public_name,
            arguments,
            ..
        } => format_call(
            "struct_call",
            function,
            namespace,
            public_name.as_deref(),
            arguments,
        ),
    }
}

fn format_condition(condition: &AnalyzedCondition) -> String {
    match condition {
        AnalyzedCondition::Bool(value) => value.to_string(),
        AnalyzedCondition::Compare { op, left, right } => {
            let name = match op {
                CompareOp::Lt => "lt",
                CompareOp::Le => "le",
                CompareOp::Gt => "gt",
                CompareOp::Ge => "ge",
                CompareOp::Eq => "eq",
                CompareOp::Ne => "ne",
            };
            format!("{name}({}, {})", format_expr(left), format_expr(right))
        }
    }
}

fn format_text_parts(parts: &[AnalyzedTextPart]) -> String {
    let items = parts
        .iter()
        .map(|part| match part {
            AnalyzedTextPart::Text(text) => format!("text({})", quote(text)),
            AnalyzedTextPart::Score(value) => format!("score({})", format_expr(value)),
            AnalyzedTextPart::EntityNbtText { path } => {
                format!("entity_nbt_text({})", quote(path))
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{items}]")
}

fn format_position(position: &[i32; 3]) -> String {
    format!("[{}, {}, {}]", position[0], position[1], position[2])
}

fn option_position(position: Option<[i32; 3]>) -> String {
    position.map_or_else(|| "none".to_owned(), |value| format_position(&value))
}

fn format_dimension_filter(filter: Option<&AnalyzedDimensionFilter>) -> String {
    filter.map_or_else(
        || "none".to_owned(),
        |filter| {
            format!(
                "[{}, {}]",
                option_string(filter.from.as_deref()),
                option_string(filter.to.as_deref())
            )
        },
    )
}

fn format_stat(stat: Option<&AnalyzedStatHook>) -> String {
    stat.map_or_else(
        || "none".to_owned(),
        |stat| {
            format!(
                "[{}, {}, {}]",
                quote(&stat.stat_id),
                stat.threshold,
                stat.rearm
            )
        },
    )
}

fn option_string(value: Option<&str>) -> String {
    value.map_or_else(|| "none".to_owned(), quote)
}

fn quote(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for character in value.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            character if character.is_control() => {
                let _ = write!(quoted, "\\u{:04x}", u32::from(character));
            }
            character => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

/// Parses one textual `.bslir` document, including its target and limit metadata.
///
/// # Errors
///
/// Returns the first malformed line, unsupported version, missing or misplaced
/// target or limits field, or structurally invalid IR program with its byte
/// offset.
pub fn decode(source: &str) -> Result<Document, Error> {
    let mut parser = Parser::new(source);
    let Some(header_line) = parser.next() else {
        return Err(Error {
            offset: 0,
            message: "missing `bslir` header".to_owned(),
        });
    };
    let version = parse_document_header(header_line)?;
    let (header, limits) = if version == LEGACY_VERSION {
        (Header::Legacy, None)
    } else {
        let Some(target_line) = parser.next() else {
            return Err(Error {
                offset: parser.source_len,
                message: format!(
                    "missing `target` field for bslir version {version}; expected `target=\"<backend version>\"` before program blocks"
                ),
            });
        };
        let target = parse_target_field(target_line)?;
        let limits = if version == VERSION {
            let Some(limits_line) = parser.next() else {
                return Err(Error {
                    offset: parser.source_len,
                    message: format!(
                        "missing `limits` field for bslir version {VERSION}; expected `limits max_recursion_depth=<n> max_concurrent_tasks=<n> max_matrix_expansion=<n>` before program blocks"
                    ),
                });
            };
            Some(parse_limits_field(limits_line)?)
        } else {
            None
        };
        (
            Header::Targeted {
                version,
                target,
                offset: target_line.offset,
            },
            limits,
        )
    };
    let mut programs = Vec::new();
    while let Some(line) = parser.next() {
        let mut cursor = LineCursor::new(line.text);
        let keyword = cursor
            .parse_identifier()
            .map_err(|message| Parser::error(line.offset, message))?;
        if keyword == "target" {
            let message = if version == LEGACY_VERSION {
                "`target` field is not supported in bslir version 1".to_owned()
            } else {
                "`target` field must appear exactly once before program blocks".to_owned()
            };
            return Err(Parser::error(line.offset, message));
        }
        if keyword == "limits" {
            let message = if version == VERSION {
                "`limits` field must appear exactly once before program blocks".to_owned()
            } else {
                format!("`limits` field is not supported in bslir version {version}")
            };
            return Err(Parser::error(line.offset, message));
        }
        if keyword != "program" {
            return Err(Parser::error(
                line.offset,
                format!("expected `program`, found `{keyword}`"),
            ));
        }
        let namespace = cursor
            .parse_string()
            .map_err(|message| Parser::error(line.offset, message))?;
        cursor
            .expect_char('{')
            .map_err(|message| Parser::error(line.offset, message))?;
        cursor
            .finish()
            .map_err(|message| Parser::error(line.offset, message))?;
        programs.push(parser.parse_program_body(namespace, line.offset)?);
    }
    if programs.is_empty() {
        return Err(Error {
            offset: parser.source_len,
            message: "expected at least one `program` block".to_owned(),
        });
    }
    crate::validate_bundle(&programs).map_err(|error| Error {
        offset: parser.source_len,
        message: format!("invalid IR: {error}"),
    })?;
    Ok(Document {
        header,
        limits,
        programs,
    })
}

#[derive(Debug)]
enum Value {
    Integer(i64),
    Bool(bool),
    None,
    String(String),
    List(Vec<Self>),
    Call { name: String, arguments: Vec<Self> },
}

#[derive(Clone, Copy)]
struct Line<'a> {
    offset: usize,
    text: &'a str,
}

struct Parser<'a> {
    lines: Vec<Line<'a>>,
    index: usize,
    source_len: usize,
}

fn parse_document_header(line: Line<'_>) -> Result<u32, Error> {
    let error = |message: String| Error {
        offset: line.offset,
        message,
    };
    let mut cursor = LineCursor::new(line.text);
    let keyword = cursor.parse_identifier().map_err(&error)?;
    if keyword != "bslir" {
        return Err(error(format!("expected `bslir`, found `{keyword}`")));
    }
    let version = cursor.parse_integer().map_err(&error)?;
    cursor.finish().map_err(&error)?;
    if version == i64::from(LEGACY_VERSION) {
        Ok(LEGACY_VERSION)
    } else if version == i64::from(TARGETED_V2_VERSION) {
        Ok(TARGETED_V2_VERSION)
    } else if version == i64::from(VERSION) {
        Ok(VERSION)
    } else {
        Err(error(format!(
            "unsupported bslir version `{version}`; supported versions are {LEGACY_VERSION}, {TARGETED_V2_VERSION}, and {VERSION}"
        )))
    }
}

fn parse_limits_field(line: Line<'_>) -> Result<Limits, Error> {
    let error = |message: String| Error {
        offset: line.offset,
        message,
    };
    let mut cursor = LineCursor::new(line.text);
    let keyword = cursor.parse_identifier().map_err(&error)?;
    if keyword == "target" {
        return Err(error(
            "`target` field must appear exactly once before program blocks".to_owned(),
        ));
    }
    if keyword != "limits" {
        return Err(error(format!(
            "expected `limits` field for bslir version {VERSION}, found `{keyword}`"
        )));
    }
    let mut values = [0_u32; 3];
    for (index, name) in [
        "max_recursion_depth",
        "max_concurrent_tasks",
        "max_matrix_expansion",
    ]
    .into_iter()
    .enumerate()
    {
        let field = cursor.parse_identifier().map_err(|message| {
            error(format!(
                "expected `{name}` in bslir version {VERSION} limits metadata: {message}"
            ))
        })?;
        if field != name {
            return Err(error(format!(
                "expected `{name}` in limits metadata, found `{field}`"
            )));
        }
        cursor.expect_char('=').map_err(&error)?;
        let value = cursor.parse_integer().map_err(|message| {
            error(format!(
                "invalid value for limits field `{name}`: {message}"
            ))
        })?;
        values[index] = u32::try_from(value).map_err(|_| {
            error(format!(
                "limits field `{name}` must be in 1..=4294967295, found `{value}`"
            ))
        })?;
    }
    cursor.finish().map_err(&error)?;
    let limits = Limits {
        max_recursion_depth: values[0],
        max_concurrent_tasks: values[1],
        max_matrix_expansion: values[2],
    };
    limits.validate().map_err(&error)?;
    Ok(limits)
}

fn parse_target_field(line: Line<'_>) -> Result<String, Error> {
    let error = |message: String| Error {
        offset: line.offset,
        message,
    };
    let mut cursor = LineCursor::new(line.text);
    let keyword = cursor.parse_identifier().map_err(&error)?;
    if keyword != "target" {
        return Err(error(format!(
            "expected `target` field before program blocks, found `{keyword}`"
        )));
    }
    cursor.expect_char('=').map_err(&error)?;
    let target = cursor.parse_string().map_err(&error)?;
    cursor.finish().map_err(&error)?;
    if target.is_empty() {
        return Err(error("`target` field must not be empty".to_owned()));
    }
    Ok(target)
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            lines: source_lines(source),
            index: 0,
            source_len: source.len(),
        }
    }

    fn next(&mut self) -> Option<Line<'a>> {
        let line = self.lines.get(self.index).copied();
        self.index += usize::from(line.is_some());
        line
    }

    fn error(offset: usize, message: impl Into<String>) -> Error {
        Error {
            offset,
            message: message.into(),
        }
    }

    fn parse_program_body(
        &mut self,
        namespace: String,
        program_offset: usize,
    ) -> Result<Program, Error> {
        let mut fields = BTreeMap::new();
        let mut functions = Vec::new();
        let mut hooks = Vec::new();
        let mut structs = BTreeMap::new();
        loop {
            let Some(line) = self.next() else {
                return Err(Self::error(
                    self.source_len,
                    "program body is missing its closing `}`",
                ));
            };
            if line.text == "}" {
                break;
            }
            let mut cursor = LineCursor::new(line.text);
            let keyword = cursor
                .parse_identifier()
                .map_err(|message| Self::error(line.offset, message))?;
            match keyword.as_str() {
                "function" => {
                    let header_offset = line.offset;
                    let name = parse_name_and_brace(&mut cursor)
                        .map_err(|message| Self::error(line.offset, message))?;
                    functions.push(self.parse_function_body(name, header_offset)?);
                }
                "hook" => {
                    let header_offset = line.offset;
                    let event = parse_name_and_brace(&mut cursor)
                        .map_err(|message| Self::error(line.offset, message))?;
                    hooks.push(self.parse_hook_body(event, header_offset)?);
                }
                "struct" => {
                    let header_offset = line.offset;
                    let name = parse_name_and_brace(&mut cursor)
                        .map_err(|message| Self::error(line.offset, message))?;
                    let struct_fields = self.parse_struct_body(&name, header_offset)?;
                    if structs.insert(name.clone(), struct_fields).is_some() {
                        return Err(Self::error(
                            header_offset,
                            format!("duplicate struct declaration `{name}`"),
                        ));
                    }
                }
                _ => {
                    let value = parse_field_value(&mut cursor)
                        .map_err(|message| Self::error(line.offset, message))?;
                    cursor
                        .finish()
                        .map_err(|message| Self::error(line.offset, message))?;
                    insert_field(&mut fields, &keyword, value)
                        .map_err(|message| Self::error(line.offset, message))?;
                }
            }
        }
        let mut fields = Fields::new(fields);
        let program = Program {
            namespace,
            functions,
            hooks,
            entity_score_keys: fields
                .take_string_set("entity_score_keys")
                .map_err(|message| Self::error(program_offset, message))?,
            location_score_keys: fields
                .take_string_set("location_score_keys")
                .map_err(|message| Self::error(program_offset, message))?,
            global_score_keys: fields
                .take_string_set("global_score_keys")
                .map_err(|message| Self::error(program_offset, message))?,
            predicate_conditions: fields
                .take_string_list("predicate_conditions")
                .map_err(|message| Self::error(program_offset, message))?,
            structs,
        };
        fields
            .finish()
            .map_err(|message| Self::error(program_offset, message))?;
        program
            .validate_module()
            .map_err(|error| Self::error(program_offset, format!("invalid IR: {error}")))?;
        Ok(program)
    }

    fn parse_struct_body(
        &mut self,
        name: &str,
        header_offset: usize,
    ) -> Result<Vec<(String, CheckedType)>, Error> {
        let mut fields = Vec::new();
        loop {
            let Some(line) = self.next() else {
                return Err(Self::error(
                    self.source_len,
                    format!("struct `{name}` is missing its closing `}}`"),
                ));
            };
            if line.text == "}" {
                break;
            }
            let mut cursor = LineCursor::new(line.text);
            let keyword = cursor
                .parse_identifier()
                .map_err(|message| Self::error(line.offset, message))?;
            if keyword != "field" {
                return Err(Self::error(
                    line.offset,
                    format!("expected `field` in struct `{name}`, found `{keyword}`"),
                ));
            }
            let field = cursor
                .parse_string()
                .map_err(|message| Self::error(line.offset, message))?;
            let value = parse_field_value(&mut cursor)
                .map_err(|message| Self::error(line.offset, message))?;
            cursor
                .finish()
                .map_err(|message| Self::error(line.offset, message))?;
            let ty = checked_type_value(value, "field `field`")
                .map_err(|message| Self::error(line.offset, message))?;
            fields.push((field, ty));
        }
        if fields.is_empty() {
            return Err(Self::error(
                header_offset,
                format!("struct `{name}` must declare at least one field"),
            ));
        }
        Ok(fields)
    }

    #[allow(clippy::too_many_lines)]
    fn parse_function_body(
        &mut self,
        name: String,
        header_offset: usize,
    ) -> Result<Function, Error> {
        let mut fields = BTreeMap::new();
        let mut blocks = Vec::new();
        loop {
            let Some(line) = self.next() else {
                return Err(Self::error(
                    self.source_len,
                    format!("function `{name}` is missing its closing `}}`"),
                ));
            };
            if line.text == "}" {
                break;
            }
            let mut cursor = LineCursor::new(line.text);
            let keyword = cursor
                .parse_identifier()
                .map_err(|message| Self::error(line.offset, message))?;
            if keyword == "block" {
                let label = parse_unsigned_integer(&mut cursor)
                    .map_err(|message| Self::error(line.offset, message))?;
                cursor
                    .expect_char('{')
                    .map_err(|message| Self::error(line.offset, message))?;
                cursor
                    .finish()
                    .map_err(|message| Self::error(line.offset, message))?;
                if label != blocks.len() {
                    return Err(Self::error(
                        line.offset,
                        format!(
                            "block label {label} is out of order; expected {}",
                            blocks.len()
                        ),
                    ));
                }
                blocks.push(self.parse_block_body()?);
            } else {
                let value = parse_field_value(&mut cursor)
                    .map_err(|message| Self::error(line.offset, message))?;
                cursor
                    .finish()
                    .map_err(|message| Self::error(line.offset, message))?;
                insert_field(&mut fields, &keyword, value)
                    .map_err(|message| Self::error(line.offset, message))?;
            }
        }
        let mut fields = Fields::new(fields);
        let parameter_count = fields
            .take_u32("params")
            .map_err(|message| Self::error(header_offset, message))?;
        let parameter_types = match fields.take_optional("param_types") {
            Some(value) => checked_type_list_value(value, "field `param_types`")
                .map_err(|message| Self::error(header_offset, message))?,
            None => vec![CheckedType::Int; usize::try_from(parameter_count).unwrap_or(usize::MAX)],
        };
        if parameter_types.len() != usize::try_from(parameter_count).unwrap_or(usize::MAX) {
            return Err(Self::error(
                header_offset,
                format!(
                    "function `{name}` declares {} parameter type(s) for {parameter_count} parameter slot(s)",
                    parameter_types.len()
                ),
            ));
        }
        let returns_int = fields
            .take_optional_bool("returns_int")
            .map_err(|message| Self::error(header_offset, message))?;
        let return_type = match fields.take_optional("return_type") {
            Some(value) => optional_checked_type_value(value, "field `return_type`")
                .map_err(|message| Self::error(header_offset, message))?,
            None => returns_int.unwrap_or(false).then_some(CheckedType::Int),
        };
        let local_count = fields
            .take_u32("locals")
            .map_err(|message| Self::error(header_offset, message))?;
        let mut local_types = match fields.take_optional("local_types") {
            Some(value) => checked_type_list_value(value, "field `local_types`")
                .map_err(|message| Self::error(header_offset, message))?,
            None => vec![CheckedType::Int; usize::try_from(local_count).unwrap_or(usize::MAX)],
        };
        let expected_locals = usize::try_from(local_count).unwrap_or(usize::MAX);
        if local_types.len() < expected_locals {
            local_types.resize(expected_locals, CheckedType::Int);
        } else if local_types.len() > expected_locals {
            return Err(Self::error(
                header_offset,
                format!(
                    "function `{name}` declares {} local type(s) for {local_count} local slot(s)",
                    local_types.len()
                ),
            ));
        }
        let legacy_async = blocks
            .iter()
            .any(|block| matches!(block.terminator, Terminator::Suspend { .. }));
        let is_async = fields
            .take_optional_bool("async")
            .map_err(|message| Self::error(header_offset, message))?
            .unwrap_or(legacy_async);
        let function = Function {
            name,
            public_name: fields
                .take_optional_string_default("public_name")
                .map_err(|message| Self::error(header_offset, message))?,
            overload_group: fields
                .take_optional_string_default("overload_group")
                .map_err(|message| Self::error(header_offset, message))?,
            public: fields
                .take_bool("public")
                .map_err(|message| Self::error(header_offset, message))?,
            is_async,
            local_count,
            parameter_count,
            parameter_types,
            anchor_count: fields
                .take_u32("anchors")
                .map_err(|message| Self::error(header_offset, message))?,
            return_type,
            local_types,
            blocks,
        };
        fields
            .finish()
            .map_err(|message| Self::error(header_offset, message))?;
        Ok(function)
    }

    fn parse_hook_body(&mut self, event: String, header_offset: usize) -> Result<Hook, Error> {
        let mut fields = BTreeMap::new();
        let mut function = None;
        loop {
            let Some(line) = self.next() else {
                return Err(Self::error(
                    self.source_len,
                    format!("hook `{event}` is missing its closing `}}`"),
                ));
            };
            if line.text == "}" {
                break;
            }
            let mut cursor = LineCursor::new(line.text);
            let keyword = cursor
                .parse_identifier()
                .map_err(|message| Self::error(line.offset, message))?;
            if keyword == "function" {
                if function.is_some() {
                    return Err(Self::error(
                        line.offset,
                        "a hook may declare only one function",
                    ));
                }
                let name = parse_name_and_brace(&mut cursor)
                    .map_err(|message| Self::error(line.offset, message))?;
                function = Some(self.parse_function_body(name, line.offset)?);
            } else {
                let value = parse_field_value(&mut cursor)
                    .map_err(|message| Self::error(line.offset, message))?;
                cursor
                    .finish()
                    .map_err(|message| Self::error(line.offset, message))?;
                insert_field(&mut fields, &keyword, value)
                    .map_err(|message| Self::error(line.offset, message))?;
            }
        }
        let mut fields = Fields::new(fields);
        let hook = Hook {
            event,
            period: fields
                .take_u32("period")
                .map_err(|message| Self::error(header_offset, message))?,
            block_filter: fields
                .take_optional_string("block_filter")
                .map_err(|message| Self::error(header_offset, message))?,
            dimension_filter: fields
                .take_dimension_filter("dimension_filter")
                .map_err(|message| Self::error(header_offset, message))?,
            stat: fields
                .take_stat("stat")
                .map_err(|message| Self::error(header_offset, message))?,
            payloads: fields
                .take_payloads("payloads")
                .map_err(|message| Self::error(header_offset, message))?,
            states: fields
                .take_states("states")
                .map_err(|message| Self::error(header_offset, message))?,
            function: function
                .ok_or_else(|| Self::error(header_offset, "hook is missing a `function` block"))?,
        };
        fields
            .finish()
            .map_err(|message| Self::error(header_offset, message))?;
        Ok(hook)
    }

    fn parse_block_body(&mut self) -> Result<Block, Error> {
        let mut operations = Vec::new();
        let mut terminator = None;
        loop {
            let Some(line) = self.next() else {
                return Err(Self::error(
                    self.source_len,
                    "block is missing its closing `}`",
                ));
            };
            if line.text == "}" {
                if terminator.is_none() {
                    return Err(Self::error(
                        line.offset,
                        "block is missing a terminator such as `return`",
                    ));
                }
                break;
            }
            let mut cursor = LineCursor::new(line.text);
            let keyword = cursor
                .parse_identifier()
                .map_err(|message| Self::error(line.offset, message))?;
            let fields = cursor
                .parse_fields()
                .map_err(|message| Self::error(line.offset, message))?;
            cursor
                .finish()
                .map_err(|message| Self::error(line.offset, message))?;
            if is_terminator(&keyword) {
                if terminator.is_some() {
                    return Err(Self::error(
                        line.offset,
                        "a block may have only one terminator",
                    ));
                }
                terminator = Some(
                    terminator_from(&keyword, Fields::new(fields))
                        .map_err(|message| Self::error(line.offset, message))?,
                );
            } else {
                if terminator.is_some() {
                    return Err(Self::error(
                        line.offset,
                        "operations may not follow the terminator",
                    ));
                }
                operations.push(
                    operation_from(&keyword, Fields::new(fields))
                        .map_err(|message| Self::error(line.offset, message))?,
                );
            }
        }
        let Some(terminator) = terminator else {
            return Err(Self::error(
                self.source_len,
                "block is missing a terminator such as `return`",
            ));
        };
        Ok(Block {
            operations,
            terminator,
        })
    }
}

fn insert_field(
    fields: &mut BTreeMap<String, Value>,
    name: &str,
    value: Value,
) -> Result<(), String> {
    if fields.insert(name.to_owned(), value).is_some() {
        Err(format!("duplicate field `{name}`"))
    } else {
        Ok(())
    }
}

fn source_lines(source: &str) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut offset: usize = 0;
    for raw in source.split_inclusive('\n') {
        let content = raw.strip_suffix('\n').unwrap_or(raw);
        let content = content.strip_suffix('\r').unwrap_or(content);
        let (content, bom_len) = if offset == 0
            && let Some(rest) = content.strip_prefix('\u{feff}')
        {
            (rest, '\u{feff}'.len_utf8())
        } else {
            (content, 0)
        };
        let content = strip_comment(content);
        let trimmed = content.trim();
        if !trimmed.is_empty() {
            let leading = content.len().saturating_sub(content.trim_start().len());
            lines.push(Line {
                offset: offset.saturating_add(bom_len).saturating_add(leading),
                text: trimmed,
            });
        }
        offset = offset.saturating_add(raw.len());
    }
    lines
}

fn strip_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut index = 0;
    let mut in_string = false;
    let mut escaped = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
        } else if byte == b'"' {
            in_string = true;
        } else if byte == b'/' && bytes.get(index + 1) == Some(&b'/') {
            return &line[..index];
        }
        index += 1;
    }
    line
}

struct LineCursor {
    characters: Vec<char>,
    position: usize,
}

impl LineCursor {
    fn new(text: &str) -> Self {
        Self {
            characters: text.chars().collect(),
            position: 0,
        }
    }

    fn skip_whitespace(&mut self) {
        while self
            .characters
            .get(self.position)
            .is_some_and(|character| character.is_whitespace())
        {
            self.position += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.characters.get(self.position).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let character = self.peek();
        self.position += usize::from(character.is_some());
        character
    }

    fn expect_char(&mut self, expected: char) -> Result<(), String> {
        self.skip_whitespace();
        match self.bump() {
            Some(actual) if actual == expected => Ok(()),
            Some(actual) => Err(format!("expected `{expected}`, found `{actual}`")),
            None => Err(format!("expected `{expected}`, found end of line")),
        }
    }

    fn parse_identifier(&mut self) -> Result<String, String> {
        self.skip_whitespace();
        let start = self.position;
        let Some(first) = self.peek() else {
            return Err("expected an identifier, found end of line".to_owned());
        };
        if !first.is_ascii_alphabetic() && first != '_' {
            return Err(format!("expected an identifier, found `{first}`"));
        }
        self.position += 1;
        while self
            .peek()
            .is_some_and(|character| character.is_ascii_alphanumeric() || character == '_')
        {
            self.position += 1;
        }
        Ok(self.characters[start..self.position].iter().collect())
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.skip_whitespace();
        if self.bump() != Some('"') {
            return Err("expected a quoted string".to_owned());
        }
        let mut value = String::new();
        loop {
            let Some(character) = self.bump() else {
                return Err("unterminated string".to_owned());
            };
            match character {
                '"' => return Ok(value),
                '\\' => value.push(self.parse_escape()?),
                character if character < ' ' => {
                    return Err("string contains an unescaped control character".to_owned());
                }
                character => value.push(character),
            }
        }
    }

    fn parse_escape(&mut self) -> Result<char, String> {
        let Some(escaped) = self.bump() else {
            return Err("unterminated escape sequence".to_owned());
        };
        match escaped {
            '"' => Ok('"'),
            '\\' => Ok('\\'),
            '/' => Ok('/'),
            'b' => Ok('\u{0008}'),
            'f' => Ok('\u{000c}'),
            'n' => Ok('\n'),
            'r' => Ok('\r'),
            't' => Ok('\t'),
            'u' => self.parse_unicode_escape(),
            other => Err(format!("unsupported escape sequence `\\{other}`")),
        }
    }

    fn parse_unicode_escape(&mut self) -> Result<char, String> {
        let first = self.parse_hex_quad()?;
        let scalar = if (0xd800..=0xdbff).contains(&first) {
            if self.bump() != Some('\\') || self.bump() != Some('u') {
                return Err("high surrogate must be followed by a low surrogate".to_owned());
            }
            let second = self.parse_hex_quad()?;
            if !(0xdc00..=0xdfff).contains(&second) {
                return Err("high surrogate must be followed by a low surrogate".to_owned());
            }
            0x1_0000 + ((first - 0xd800) << 10) + (second - 0xdc00)
        } else if (0xdc00..=0xdfff).contains(&first) {
            return Err("unexpected low surrogate in string".to_owned());
        } else {
            first
        };
        char::from_u32(scalar).ok_or_else(|| "invalid Unicode scalar value".to_owned())
    }

    fn parse_hex_quad(&mut self) -> Result<u32, String> {
        let mut value = 0_u32;
        for _ in 0..4 {
            let Some(character) = self.bump() else {
                return Err("incomplete Unicode escape".to_owned());
            };
            let Some(digit) = character.to_digit(16) else {
                return Err(format!("invalid hexadecimal digit `{character}`"));
            };
            value = (value << 4) | digit;
        }
        Ok(value)
    }

    fn parse_integer(&mut self) -> Result<i64, String> {
        self.skip_whitespace();
        let start = self.position;
        if self.peek() == Some('-') {
            self.position += 1;
        }
        let digit_start = self.position;
        while self
            .peek()
            .is_some_and(|character| character.is_ascii_digit())
        {
            self.position += 1;
        }
        if self.position == digit_start {
            return Err("expected an integer".to_owned());
        }
        let text = self.characters[start..self.position]
            .iter()
            .collect::<String>();
        text.parse::<i64>()
            .map_err(|_| format!("integer `{text}` is out of range"))
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        self.skip_whitespace();
        let Some(character) = self.peek() else {
            return Err("expected a value, found end of line".to_owned());
        };
        match character {
            '"' => Ok(Value::String(self.parse_string()?)),
            '[' => self.parse_list(),
            '-' | '0'..='9' => Ok(Value::Integer(self.parse_integer()?)),
            _ if character.is_ascii_alphabetic() || character == '_' => {
                let name = self.parse_identifier()?;
                if self.peek() == Some('(') {
                    self.position += 1;
                    let arguments = self.parse_call_arguments()?;
                    Ok(Value::Call { name, arguments })
                } else {
                    match name.as_str() {
                        "true" => Ok(Value::Bool(true)),
                        "false" => Ok(Value::Bool(false)),
                        "none" => Ok(Value::None),
                        _ => Err(format!("unknown bare value `{name}`")),
                    }
                }
            }
            _ => Err(format!("expected a value, found `{character}`")),
        }
    }

    fn parse_list(&mut self) -> Result<Value, String> {
        self.expect_char('[')?;
        let mut values = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(']') {
            self.position += 1;
            return Ok(Value::List(values));
        }
        loop {
            values.push(self.parse_value()?);
            self.skip_whitespace();
            match self.bump() {
                Some(',') => self.skip_whitespace(),
                Some(']') => return Ok(Value::List(values)),
                Some(other) => {
                    return Err(format!("expected `,` or `]`, found `{other}`"));
                }
                None => return Err("unterminated list".to_owned()),
            }
        }
    }

    fn parse_call_arguments(&mut self) -> Result<Vec<Value>, String> {
        let mut arguments = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(')') {
            self.position += 1;
            return Ok(arguments);
        }
        loop {
            arguments.push(self.parse_value()?);
            self.skip_whitespace();
            match self.bump() {
                Some(',') => self.skip_whitespace(),
                Some(')') => return Ok(arguments),
                Some(other) => {
                    return Err(format!("expected `,` or `)`, found `{other}`"));
                }
                None => return Err("unterminated call".to_owned()),
            }
        }
    }

    fn parse_fields(&mut self) -> Result<BTreeMap<String, Value>, String> {
        let mut fields = BTreeMap::new();
        loop {
            self.skip_whitespace();
            if self.position == self.characters.len() {
                return Ok(fields);
            }
            let name = self.parse_identifier()?;
            self.skip_whitespace();
            self.expect_char('=')?;
            self.skip_whitespace();
            let value = self.parse_value()?;
            if fields.insert(name.clone(), value).is_some() {
                return Err(format!("duplicate field `{name}`"));
            }
            if self.position < self.characters.len()
                && !self.peek().is_some_and(char::is_whitespace)
            {
                return Err(format!("expected whitespace after field `{name}`"));
            }
        }
    }

    fn finish(&mut self) -> Result<(), String> {
        self.skip_whitespace();
        if self.position != self.characters.len() {
            return Err("unexpected trailing text".to_owned());
        }
        Ok(())
    }
}

fn parse_name_and_brace(cursor: &mut LineCursor) -> Result<String, String> {
    let name = cursor.parse_string()?;
    cursor.expect_char('{')?;
    cursor.finish()?;
    Ok(name)
}

fn parse_unsigned_integer(cursor: &mut LineCursor) -> Result<usize, String> {
    let value = cursor.parse_integer()?;
    usize::try_from(value).map_err(|_| format!("integer `{value}` is out of range"))
}

fn parse_field_value(cursor: &mut LineCursor) -> Result<Value, String> {
    cursor.expect_char('=')?;
    cursor.parse_value()
}

struct Fields {
    values: BTreeMap<String, Value>,
}

impl Fields {
    const fn new(values: BTreeMap<String, Value>) -> Self {
        Self { values }
    }

    fn take(&mut self, name: &str) -> Result<Value, String> {
        self.values
            .remove(name)
            .ok_or_else(|| format!("missing field `{name}`"))
    }

    fn finish(self) -> Result<(), String> {
        self.values
            .keys()
            .next()
            .map_or(Ok(()), |name| Err(format!("unknown field `{name}`")))
    }

    fn take_string(&mut self, name: &str) -> Result<String, String> {
        let value = self.take(name)?;
        string_value(value, &format!("field `{name}`"))
    }

    fn take_string_list(&mut self, name: &str) -> Result<Vec<String>, String> {
        let value = self.take(name)?;
        let values = list_value(value, &format!("field `{name}`"))?;
        values
            .into_iter()
            .map(|item| string_value(item, &format!("field `{name}`")))
            .collect()
    }

    fn take_string_set(
        &mut self,
        name: &str,
    ) -> Result<std::collections::BTreeSet<String>, String> {
        self.take_string_list(name)
            .map(|values| values.into_iter().collect())
    }

    fn take_bool(&mut self, name: &str) -> Result<bool, String> {
        let value = self.take(name)?;
        bool_value(value, &format!("field `{name}`"))
    }

    fn take_u32(&mut self, name: &str) -> Result<u32, String> {
        let value = self.take(name)?;
        u32_value(value, &format!("field `{name}`"))
    }

    fn take_optional_string(&mut self, name: &str) -> Result<Option<String>, String> {
        let value = self.take(name)?;
        optional_string_value(value, &format!("field `{name}`"))
    }

    fn take_optional_string_default(&mut self, name: &str) -> Result<Option<String>, String> {
        let Some(value) = self.values.remove(name) else {
            return Ok(None);
        };
        optional_string_value(value, &format!("field `{name}`"))
    }

    fn take_optional(&mut self, name: &str) -> Option<Value> {
        self.values.remove(name)
    }

    fn take_optional_bool(&mut self, name: &str) -> Result<Option<bool>, String> {
        let Some(value) = self.values.remove(name) else {
            return Ok(None);
        };
        bool_value(value, &format!("field `{name}`")).map(Some)
    }

    fn take_dimension_filter(
        &mut self,
        name: &str,
    ) -> Result<Option<AnalyzedDimensionFilter>, String> {
        let value = self.take(name)?;
        dimension_filter_value(value, &format!("field `{name}`"))
    }

    fn take_stat(&mut self, name: &str) -> Result<Option<AnalyzedStatHook>, String> {
        let value = self.take(name)?;
        stat_value(value, &format!("field `{name}`"))
    }

    fn take_payloads(&mut self, name: &str) -> Result<Vec<AnalyzedHookPayloadSlot>, String> {
        let value = self.take(name)?;
        payloads_value(value, &format!("field `{name}`"))
    }

    fn take_states(&mut self, name: &str) -> Result<Vec<HookState>, String> {
        let value = self.take(name)?;
        states_value(value, &format!("field `{name}`"))
    }
}

fn list_value(value: Value, context: &str) -> Result<Vec<Value>, String> {
    match value {
        Value::List(values) => Ok(values),
        _ => Err(format!("expected a list for {context}")),
    }
}

fn string_value(value: Value, context: &str) -> Result<String, String> {
    match value {
        Value::String(value) => Ok(value),
        _ => Err(format!("expected a string for {context}")),
    }
}

fn execute_branch_list_value(
    value: Value,
    context: &str,
) -> Result<Vec<AnalyzedExecuteBranch>, String> {
    list_value(value, context)?
        .into_iter()
        .map(|item| execute_branch_value(item, context))
        .collect()
}

fn execute_branch_value(value: Value, context: &str) -> Result<AnalyzedExecuteBranch, String> {
    let Value::Call { name, arguments } = value else {
        return Err(format!("expected an execute branch for {context}"));
    };
    let argument_count = arguments.len();
    let mut arguments = arguments.into_iter();
    match name.as_str() {
        "execute_block_branch" => {
            if argument_count != 5 {
                return Err(format!(
                    "`execute_block_branch` expects five arguments in {context}, found {argument_count}"
                ));
            }
            Ok(AnalyzedExecuteBranch::Block {
                selector: optional_string_value(arguments.next().unwrap_or(Value::None), context)?,
                position: optional_position_value(
                    arguments.next().unwrap_or(Value::None),
                    context,
                )?,
                dimension: optional_string_value(arguments.next().unwrap_or(Value::None), context)?,
                at_anchor: optional_u32_value(arguments.next().unwrap_or(Value::None), context)?,
                at_selector: optional_string_value(
                    arguments.next().unwrap_or(Value::None),
                    context,
                )?,
            })
        }
        "execute_at_nearest_block_branch" => {
            if argument_count != 2 {
                return Err(format!(
                    "`execute_at_nearest_block_branch` expects two arguments in {context}, found {argument_count}"
                ));
            }
            Ok(AnalyzedExecuteBranch::AtNearestBlock {
                block: string_value(arguments.next().unwrap_or(Value::None), context)?,
                radius: i32_value(arguments.next().unwrap_or(Value::None), context)?,
            })
        }
        "execute_at_each_block_branch" => {
            if argument_count != 2 {
                return Err(format!(
                    "`execute_at_each_block_branch` expects two arguments in {context}, found {argument_count}"
                ));
            }
            Ok(AnalyzedExecuteBranch::AtEachBlock {
                block: string_value(arguments.next().unwrap_or(Value::None), context)?,
                radius: i32_value(arguments.next().unwrap_or(Value::None), context)?,
            })
        }
        "execute_at_target_block_branch" => {
            if argument_count != 1 {
                return Err(format!(
                    "`execute_at_target_block_branch` expects one argument in {context}, found {argument_count}"
                ));
            }
            Ok(AnalyzedExecuteBranch::AtTargetBlock {
                block: string_value(arguments.next().unwrap_or(Value::None), context)?,
            })
        }
        _ => Err(format!("unknown execute branch `{name}` in {context}")),
    }
}

fn string_list_value(value: Value, context: &str) -> Result<Vec<String>, String> {
    list_value(value, context)?
        .into_iter()
        .map(|item| string_value(item, context))
        .collect()
}

fn value_value(value: Value, context: &str) -> Result<AnalyzedValueExpr, String> {
    let Value::Call { name, arguments } = value else {
        return Err(format!("expected a runtime value for {context}"));
    };
    if arguments.len() != 1 {
        return Err(format!(
            "value `{name}` expects one argument in {context}, found {}",
            arguments.len()
        ));
    }
    let argument = arguments.into_iter().next().unwrap_or(Value::None);
    match name.as_str() {
        "scalar" => Ok(AnalyzedValueExpr::Scalar(expression_value(
            argument, context,
        )?)),
        "struct" => Ok(AnalyzedValueExpr::Struct(struct_value(argument, context)?)),
        "array" => Ok(AnalyzedValueExpr::Array(array_value(argument, context)?)),
        _ => Err(format!("unknown value wrapper `{name}` in {context}")),
    }
}

#[allow(clippy::too_many_lines)]
fn array_value(value: Value, context: &str) -> Result<AnalyzedArrayExpr, String> {
    let Value::Call { name, arguments } = value else {
        return Err(format!("expected an array value for {context}"));
    };
    let argument_count = arguments.len();
    let mut arguments = arguments.into_iter();
    match name.as_str() {
        "array_local" => {
            if argument_count != 1 {
                return Err(format!(
                    "`array_local` expects one slot in {context}, found {argument_count}"
                ));
            }
            let slot = u32_value(arguments.next().unwrap_or(Value::None), context)?;
            Ok(AnalyzedArrayExpr::Local(slot))
        }
        "array_field" => {
            if argument_count != 2 {
                return Err(format!(
                    "`array_field` expects a struct base and field in {context}, found {argument_count}"
                ));
            }
            let base = struct_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array field base".to_owned())?,
                context,
            )?;
            let field = string_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array field name".to_owned())?,
                context,
            )?;
            Ok(AnalyzedArrayExpr::Field {
                base: Box::new(base),
                field,
            })
        }
        "array_index" => {
            if argument_count != 2 {
                return Err(format!(
                    "`array_index` expects a base array and index in {context}, found {argument_count}"
                ));
            }
            let base = array_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array index base".to_owned())?,
                context,
            )?;
            let index = expression_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array index".to_owned())?,
                context,
            )?;
            Ok(AnalyzedArrayExpr::Index {
                base: Box::new(base),
                index: Box::new(index),
            })
        }
        "array_literal" => {
            if argument_count != 1 {
                return Err(format!(
                    "`array_literal` expects one element list in {context}, found {argument_count}"
                ));
            }
            let elements = list_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array literal elements".to_owned())?,
                context,
            )?
            .into_iter()
            .map(|element| value_value(element, context))
            .collect::<Result<Vec<_>, _>>()?;
            Ok(AnalyzedArrayExpr::Literal(elements))
        }
        "array_push" => {
            if argument_count != 2 {
                return Err(format!(
                    "`array_push` expects a base array and value in {context}, found {argument_count}"
                ));
            }
            let base = array_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array push base".to_owned())?,
                context,
            )?;
            let value = value_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array push value".to_owned())?,
                context,
            )?;
            Ok(AnalyzedArrayExpr::Push {
                base: Box::new(base),
                value: Box::new(value),
            })
        }
        "array_concat" => {
            if argument_count != 2 {
                return Err(format!(
                    "`array_concat` expects two arrays in {context}, found {argument_count}"
                ));
            }
            let left = array_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing left array".to_owned())?,
                context,
            )?;
            let right = array_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing right array".to_owned())?,
                context,
            )?;
            Ok(AnalyzedArrayExpr::Concat {
                left: Box::new(left),
                right: Box::new(right),
            })
        }
        "array_remove" => {
            if argument_count != 2 {
                return Err(format!(
                    "`array_remove` expects a base array and index in {context}, found {argument_count}"
                ));
            }
            let base = array_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array remove base".to_owned())?,
                context,
            )?;
            let index = expression_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array remove index".to_owned())?,
                context,
            )?;
            Ok(AnalyzedArrayExpr::Remove {
                base: Box::new(base),
                index: Box::new(index),
            })
        }
        "array_call" => {
            let remaining = arguments.by_ref().collect::<Vec<_>>();
            let (function, namespace, public_name, call_arguments) =
                call_target_and_arguments("array_call", remaining, context)?;
            Ok(AnalyzedArrayExpr::Call {
                function,
                namespace,
                public_name,
                arguments: call_arguments,
                span: Span::default(),
            })
        }
        _ => Err(format!("unknown array value `{name}` in {context}")),
    }
}

fn shape_value(value: Value, context: &str) -> Result<AnalyzedCompareShape, String> {
    let Value::Call { name, arguments } = value else {
        return Err(format!("expected a comparison shape for {context}"));
    };
    let argument_count = arguments.len();
    let mut arguments = arguments.into_iter();
    match name.as_str() {
        "shape_scalar" => {
            if argument_count != 0 {
                return Err(format!(
                    "`shape_scalar` expects no arguments in {context}, found {argument_count}"
                ));
            }
            Ok(AnalyzedCompareShape::Scalar)
        }
        "shape_array" => {
            if argument_count != 1 {
                return Err(format!(
                    "`shape_array` expects one element shape in {context}, found {argument_count}"
                ));
            }
            let inner = shape_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array element shape".to_owned())?,
                context,
            )?;
            Ok(AnalyzedCompareShape::Array(Box::new(inner)))
        }
        "shape_struct" => {
            if argument_count != 1 {
                return Err(format!(
                    "`shape_struct` expects one field list in {context}, found {argument_count}"
                ));
            }
            let fields = shape_fields(
                arguments
                    .next()
                    .ok_or_else(|| "missing struct shape fields".to_owned())?,
                context,
            )?;
            Ok(AnalyzedCompareShape::Struct(fields))
        }
        "shape_named_struct" => {
            if argument_count != 2 {
                return Err(format!(
                    "`shape_named_struct` expects a name and field list in {context}, found {argument_count}"
                ));
            }
            let name = string_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing named struct shape name".to_owned())?,
                context,
            )?;
            let fields = shape_fields(
                arguments
                    .next()
                    .ok_or_else(|| "missing named struct shape fields".to_owned())?,
                context,
            )?;
            Ok(AnalyzedCompareShape::NamedStruct { name, fields })
        }
        "shape_struct_ref" => {
            if argument_count != 1 {
                return Err(format!(
                    "`shape_struct_ref` expects one struct name in {context}, found {argument_count}"
                ));
            }
            let name = string_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing struct shape reference name".to_owned())?,
                context,
            )?;
            Ok(AnalyzedCompareShape::StructRef(name))
        }
        _ => Err(format!("unknown comparison shape `{name}` in {context}")),
    }
}

fn shape_fields(
    value: Value,
    context: &str,
) -> Result<Vec<(String, AnalyzedCompareShape)>, String> {
    let field_values = list_value(value, context)?;
    let mut fields = Vec::with_capacity(field_values.len());
    for field_value in field_values {
        let Value::Call {
            name: field_name,
            arguments: field_arguments,
        } = field_value
        else {
            return Err(format!("expected a struct shape field in {context}"));
        };
        if field_name != "field" || field_arguments.len() != 2 {
            return Err(format!("expected `field(name, shape)` in {context}"));
        }
        let mut field_arguments = field_arguments.into_iter();
        let name = string_value(
            field_arguments
                .next()
                .ok_or_else(|| "missing shape field name".to_owned())?,
            context,
        )?;
        let shape = shape_value(
            field_arguments
                .next()
                .ok_or_else(|| "missing shape field value".to_owned())?,
            context,
        )?;
        fields.push((name, shape));
    }
    Ok(fields)
}

#[allow(clippy::too_many_lines)]
fn struct_value(value: Value, context: &str) -> Result<AnalyzedStructExpr, String> {
    let Value::Call { name, arguments } = value else {
        return Err(format!("expected a struct value for {context}"));
    };
    match name.as_str() {
        "struct_local" => {
            if arguments.len() != 1 {
                return Err(format!(
                    "`struct_local` expects one slot in {context}, found {}",
                    arguments.len()
                ));
            }
            let slot = u32_value(arguments.into_iter().next().unwrap_or(Value::None), context)?;
            Ok(AnalyzedStructExpr::Local(slot))
        }
        "struct_access" => {
            if arguments.len() != 2 {
                return Err(format!(
                    "`struct_access` expects a base and field in {context}, found {}",
                    arguments.len()
                ));
            }
            let mut arguments = arguments.into_iter();
            let base = struct_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing struct base".to_owned())?,
                context,
            )?;
            let field = string_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing struct field".to_owned())?,
                context,
            )?;
            Ok(AnalyzedStructExpr::Field {
                base: Box::new(base),
                field,
            })
        }
        "array_element" => {
            if arguments.len() != 2 {
                return Err(format!(
                    "`array_element` expects an array and index in {context}, found {}",
                    arguments.len()
                ));
            }
            let mut arguments = arguments.into_iter();
            let base = array_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array element base".to_owned())?,
                context,
            )?;
            let index = expression_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array element index".to_owned())?,
                context,
            )?;
            Ok(AnalyzedStructExpr::ArrayElement {
                base: Box::new(base),
                index: Box::new(index),
            })
        }
        "struct_construct" => {
            if arguments.len() != 2 {
                return Err(format!(
                    "`struct_construct` expects a type name and fields in {context}, found {}",
                    arguments.len()
                ));
            }
            let mut arguments = arguments.into_iter();
            let ty = string_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing struct type".to_owned())?,
                context,
            )?;
            let field_values = list_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing struct fields".to_owned())?,
                context,
            )?;
            let mut fields = Vec::with_capacity(field_values.len());
            for field_value in field_values {
                let Value::Call {
                    name: field_name,
                    arguments: field_arguments,
                } = field_value
                else {
                    return Err(format!("expected a struct field in {context}"));
                };
                if field_name != "field" || field_arguments.len() != 2 {
                    return Err(format!("expected `field(name, value)` in {context}"));
                }
                let mut field_arguments = field_arguments.into_iter();
                let name = string_value(
                    field_arguments
                        .next()
                        .ok_or_else(|| "missing field name".to_owned())?,
                    context,
                )?;
                let value = value_value(
                    field_arguments
                        .next()
                        .ok_or_else(|| "missing field value".to_owned())?,
                    context,
                )?;
                fields.push(AnalyzedStructField { name, value });
            }
            Ok(AnalyzedStructExpr::Construct { ty, fields })
        }
        "struct_call" => {
            let (function, namespace, public_name, call_arguments) =
                call_target_and_arguments("struct_call", arguments, context)?;
            Ok(AnalyzedStructExpr::Call {
                function,
                namespace,
                public_name,
                arguments: call_arguments,
                span: Span::default(),
            })
        }
        _ => Err(format!("unknown struct value `{name}` in {context}")),
    }
}

#[allow(clippy::needless_pass_by_value)]
fn bool_value(value: Value, context: &str) -> Result<bool, String> {
    match value {
        Value::Bool(value) => Ok(value),
        _ => Err(format!("expected a boolean for {context}")),
    }
}

#[allow(clippy::needless_pass_by_value)]
fn integer_value(value: Value, context: &str) -> Result<i64, String> {
    match value {
        Value::Integer(value) => Ok(value),
        _ => Err(format!("expected an integer for {context}")),
    }
}

fn i32_value(value: Value, context: &str) -> Result<i32, String> {
    let value = integer_value(value, context)?;
    i32::try_from(value).map_err(|_| format!("integer `{value}` is out of range for {context}"))
}

fn u32_value(value: Value, context: &str) -> Result<u32, String> {
    let value = integer_value(value, context)?;
    u32::try_from(value).map_err(|_| format!("integer `{value}` is out of range for {context}"))
}

fn usize_value(value: Value, context: &str) -> Result<usize, String> {
    let value = integer_value(value, context)?;
    usize::try_from(value).map_err(|_| format!("integer `{value}` is out of range for {context}"))
}

fn optional_string_value(value: Value, context: &str) -> Result<Option<String>, String> {
    match value {
        Value::None => Ok(None),
        Value::String(value) => Ok(Some(value)),
        _ => Err(format!("expected a string or `none` for {context}")),
    }
}

fn position_value(value: Value, context: &str) -> Result<[i32; 3], String> {
    let values = list_value(value, context)?;
    if values.len() != 3 {
        return Err(format!("expected three coordinates for {context}"));
    }
    let mut position = [0_i32; 3];
    for (index, item) in values.into_iter().enumerate() {
        position[index] = i32_value(item, context)?;
    }
    Ok(position)
}

fn optional_position_value(value: Value, context: &str) -> Result<Option<[i32; 3]>, String> {
    match value {
        Value::None => Ok(None),
        Value::List(_) => position_value(value, context).map(Some),
        _ => Err(format!("expected a position or `none` for {context}")),
    }
}

fn dimension_filter_value(
    value: Value,
    context: &str,
) -> Result<Option<AnalyzedDimensionFilter>, String> {
    match value {
        Value::None => Ok(None),
        Value::List(values) if values.len() == 2 => {
            let mut values = values.into_iter();
            let first = values.next().unwrap_or(Value::None);
            let second = values.next().unwrap_or(Value::None);
            Ok(Some(AnalyzedDimensionFilter {
                from: optional_string_value(first, context)?,
                to: optional_string_value(second, context)?,
            }))
        }
        _ => Err(format!(
            "expected `none` or a two-item filter list for {context}"
        )),
    }
}

fn stat_value(value: Value, context: &str) -> Result<Option<AnalyzedStatHook>, String> {
    match value {
        Value::None => Ok(None),
        Value::List(values) if values.len() == 3 => {
            let mut values = values.into_iter();
            let stat_id = string_value(values.next().unwrap_or(Value::None), context)?;
            let threshold = i32_value(values.next().unwrap_or(Value::None), context)?;
            let rearm = bool_value(values.next().unwrap_or(Value::None), context)?;
            Ok(Some(AnalyzedStatHook {
                stat_id,
                threshold,
                rearm,
            }))
        }
        _ => Err(format!(
            "expected `none` or a three-item stat list for {context}"
        )),
    }
}

fn payloads_value(value: Value, context: &str) -> Result<Vec<AnalyzedHookPayloadSlot>, String> {
    list_value(value, context)?
        .into_iter()
        .map(|item| {
            let values = list_value(item, context)?;
            if values.len() != 2 {
                return Err(format!("expected a two-item payload list for {context}"));
            }
            let mut values = values.into_iter();
            let index = usize_value(values.next().unwrap_or(Value::None), context)?;
            let slot = u32_value(values.next().unwrap_or(Value::None), context)?;
            Ok(AnalyzedHookPayloadSlot { index, slot })
        })
        .collect()
}

fn states_value(value: Value, context: &str) -> Result<Vec<HookState>, String> {
    list_value(value, context)?
        .into_iter()
        .map(|item| {
            let values = list_value(item, context)?;
            if values.len() != 2 {
                return Err(format!("expected a two-item state list for {context}"));
            }
            let mut values = values.into_iter();
            let slot = u32_value(values.next().unwrap_or(Value::None), context)?;
            let initial = i32_value(values.next().unwrap_or(Value::None), context)?;
            Ok(HookState { slot, initial })
        })
        .collect()
}

#[allow(clippy::too_many_lines)]
fn operation_from(name: &str, mut fields: Fields) -> Result<Operation, String> {
    let operation = match name {
        "tellraw" => Operation::Tellraw {
            selector: fields.take_string("selector")?,
            text: fields.take_string("text")?,
        },
        "tellraw_parts" => Operation::TellrawParts {
            selector: fields.take_string("selector")?,
            parts: text_parts_value(fields.take("parts")?, "field `parts`")?,
        },
        "raw" => Operation::Raw {
            command: fields.take_string("command")?,
        },
        "proc" => Operation::Proc {
            text: fields.take_string("text")?,
        },
        "fill_relative" => Operation::FillRelative {
            from: position_value(fields.take("from")?, "field `from`")?,
            to: position_value(fields.take("to")?, "field `to`")?,
            block: fields.take_string("block")?,
        },
        "translate" => Operation::Translate {
            offset: position_value(fields.take("offset")?, "field `offset`")?,
        },
        "set_location_score" => Operation::SetLocationScore {
            key: fields.take_string("key")?,
            value: expression_value(fields.take("value")?, "field `value`")?,
        },
        "set_entity_score" => Operation::SetEntityScore {
            key: fields.take_string("key")?,
            value: expression_value(fields.take("value")?, "field `value`")?,
        },
        "set_global_score" => Operation::SetGlobalScore {
            key: fields.take_string("key")?,
            value: expression_value(fields.take("value")?, "field `value`")?,
        },
        "actionbar" => Operation::Actionbar {
            selector: fields.take_string("selector")?,
            parts: text_parts_value(fields.take("parts")?, "field `parts`")?,
        },
        "play_sound" => Operation::PlaySound {
            selector: fields.take_string("selector")?,
            sound: fields.take_string("sound")?,
            source: fields.take_string("source")?,
            volume: i32_value(fields.take("volume")?, "field `volume`")?,
            pitch: i32_value(fields.take("pitch")?, "field `pitch`")?,
        },
        "execute_at_nearest_block" => Operation::ExecuteAtNearestBlock {
            block: fields.take_string("block")?,
            radius: i32_value(fields.take("radius")?, "field `radius`")?,
            function: fields.take_string("function")?,
        },
        "execute_at_each_block" => Operation::ExecuteAtEachBlock {
            block: fields.take_string("block")?,
            radius: i32_value(fields.take("radius")?, "field `radius`")?,
            function: fields.take_string("function")?,
        },
        "execute_at_target_block" => Operation::ExecuteAtTargetBlock {
            block: fields.take_string("block")?,
            function: fields.take_string("function")?,
        },
        "call" => Operation::Call {
            function: fields.take_string("function")?,
            namespace: fields
                .take_optional_string_default("namespace")?
                .unwrap_or_default(),
            public_name: fields.take_optional_string_default("public_name")?,
            arguments: call_arguments_value(fields.take("arguments")?, "field `arguments`")?,
        },
        "spawn" => Operation::Spawn {
            slot: u32_value(fields.take("slot")?, "field `slot`")?,
            function: fields.take_string("function")?,
            namespace: fields
                .take_optional_string_default("namespace")?
                .unwrap_or_default(),
            public_name: fields.take_optional_string_default("public_name")?,
            arguments: call_arguments_value(fields.take("arguments")?, "field `arguments`")?,
            return_type: optional_checked_type_value(
                fields.take("return_type")?,
                "field `return_type`",
            )?,
        },
        "task_cancel" => Operation::TaskCancel {
            task: expression_value(fields.take("task")?, "field `task`")?,
        },
        "execute_block" => Operation::ExecuteBlock {
            selector: optional_string_value(fields.take("selector")?, "field `selector`")?,
            position: optional_position_value(fields.take("position")?, "field `position`")?,
            dimension: optional_string_value(fields.take("dimension")?, "field `dimension`")?,
            at_anchor: optional_u32_value(fields.take("at_anchor")?, "field `at_anchor`")?,
            at_selector: optional_string_value(fields.take("at_selector")?, "field `at_selector`")?,
            function: fields.take_string("function")?,
        },
        "execute_matrix" => Operation::ExecuteMatrix {
            function: fields.take_string("function")?,
            branches: execute_branch_list_value(fields.take("branches")?, "field `branches`")?,
        },
        "anchor_spawn" => Operation::AnchorSpawn {
            slot: u32_value(fields.take("slot")?, "field `slot`")?,
            position: position_value(fields.take("position")?, "field `position`")?,
        },
        "anchor_destroy" => Operation::AnchorDestroy {
            slot: u32_value(fields.take("slot")?, "field `slot`")?,
        },
        "let" => Operation::Let {
            slot: u32_value(fields.take("slot")?, "field `slot`")?,
            value: expression_value(fields.take("value")?, "field `value`")?,
        },
        "assign" => Operation::Assign {
            slot: u32_value(fields.take("slot")?, "field `slot`")?,
            value: expression_value(fields.take("value")?, "field `value`")?,
        },
        "let_value" => Operation::LetValue {
            slot: u32_value(fields.take("slot")?, "field `slot`")?,
            value: value_value(fields.take("value")?, "field `value`")?,
        },
        "assign_value" => Operation::AssignValue {
            slot: u32_value(fields.take("slot")?, "field `slot`")?,
            value: value_value(fields.take("value")?, "field `value`")?,
        },
        "set_field" => Operation::SetField {
            slot: u32_value(fields.take("slot")?, "field `slot`")?,
            fields: string_list_value(fields.take("fields")?, "field `fields`")?,
            value: value_value(fields.take("value")?, "field `value`")?,
        },
        "set_index" => Operation::SetIndex {
            slot: u32_value(fields.take("slot")?, "field `slot`")?,
            fields: string_list_value(fields.take("fields")?, "field `fields`")?,
            index: expression_value(fields.take("index")?, "field `index`")?,
            value: value_value(fields.take("value")?, "field `value`")?,
        },
        "reset_loop_counter" => Operation::ResetLoopCounter {
            slot: u32_value(fields.take("slot")?, "field `slot`")?,
            limit: u32_value(fields.take("limit")?, "field `limit`")?,
        },
        "decrement_loop_counter" => Operation::DecrementLoopCounter {
            slot: u32_value(fields.take("slot")?, "field `slot`")?,
        },
        _ => return Err(format!("unknown block operation `{name}`")),
    };
    fields.finish()?;
    Ok(operation)
}

fn is_terminator(name: &str) -> bool {
    matches!(
        name,
        "suspend"
            | "wait_until"
            | "await_call"
            | "await_task"
            | "jump"
            | "branch"
            | "loop_branch"
            | "return_value"
            | "return"
    )
}

fn terminator_from(name: &str, mut fields: Fields) -> Result<Terminator, String> {
    let terminator = match name {
        "suspend" => Terminator::Suspend {
            ticks: u32_value(fields.take("ticks")?, "field `ticks`")?,
            next: usize_value(fields.take("next")?, "field `next`")?,
        },
        "wait_until" => Terminator::WaitUntil {
            condition: condition_value(fields.take("condition")?, "field `condition`")?,
            next: usize_value(fields.take("next")?, "field `next`")?,
            site: u32_value(fields.take("site")?, "field `site`")?,
        },
        "await_call" => Terminator::AwaitCall {
            function: fields.take_string("function")?,
            namespace: fields
                .take_optional_string_default("namespace")?
                .unwrap_or_default(),
            public_name: fields.take_optional_string_default("public_name")?,
            arguments: call_arguments_value(fields.take("arguments")?, "field `arguments`")?,
            result: await_result_value(fields.take("result")?, "field `result`")?,
            next: usize_value(fields.take("next")?, "field `next`")?,
        },
        "await_task" => Terminator::AwaitTask {
            task: expression_value(fields.take("task")?, "field `task`")?,
            result: await_result_value(fields.take("result")?, "field `result`")?,
            next: usize_value(fields.take("next")?, "field `next`")?,
        },
        "jump" => Terminator::Jump {
            target: usize_value(fields.take("target")?, "field `target`")?,
        },
        "branch" => Terminator::Branch {
            condition: condition_value(fields.take("condition")?, "field `condition`")?,
            then_block: usize_value(fields.take("then_block")?, "field `then_block`")?,
            else_block: usize_value(fields.take("else_block")?, "field `else_block`")?,
        },
        "loop_branch" => Terminator::LoopBranch {
            condition: condition_value(fields.take("condition")?, "field `condition`")?,
            body_block: usize_value(fields.take("body_block")?, "field `body_block`")?,
            exit_block: usize_value(fields.take("exit_block")?, "field `exit_block`")?,
            remaining_slot: u32_value(fields.take("remaining_slot")?, "field `remaining_slot`")?,
            exit_slot: u32_value(fields.take("exit_slot")?, "field `exit_slot`")?,
        },
        "return_value" => Terminator::ReturnValue {
            value: runtime_value_or_scalar(fields.take("value")?, "field `value`")?,
        },
        "return" => Terminator::Return,
        _ => return Err(format!("unknown terminator `{name}`")),
    };
    fields.finish()?;
    Ok(terminator)
}

fn expression_value(value: Value, context: &str) -> Result<AnalyzedIntExpr, String> {
    match value {
        Value::Integer(value) => i32::try_from(value)
            .map(AnalyzedIntExpr::Literal)
            .map_err(|_| format!("integer `{value}` is out of range for {context}")),
        Value::Call { name, arguments } => expression_call(&name, arguments, context),
        _ => Err(format!("expected an integer expression for {context}")),
    }
}

fn call_arguments_value(value: Value, context: &str) -> Result<Vec<AnalyzedValueExpr>, String> {
    list_value(value, context)?
        .into_iter()
        .map(|item| runtime_value_or_scalar(item, context))
        .collect()
}

fn runtime_value_or_scalar(value: Value, context: &str) -> Result<AnalyzedValueExpr, String> {
    if let Value::Call { name, .. } = &value
        && matches!(name.as_str(), "scalar" | "struct" | "array")
    {
        return value_value(value, context);
    }
    expression_value(value, context).map(AnalyzedValueExpr::Scalar)
}

fn checked_type_list_value(value: Value, context: &str) -> Result<Vec<CheckedType>, String> {
    list_value(value, context)?
        .into_iter()
        .map(|item| checked_type_value(item, context))
        .collect()
}

fn checked_type_value(value: Value, context: &str) -> Result<CheckedType, String> {
    let Value::Call { name, arguments } = value else {
        return Err(format!("expected a runtime type for {context}"));
    };
    let argument_count = arguments.len();
    let mut arguments = arguments.into_iter();
    match name.as_str() {
        "type_int" if argument_count == 0 => Ok(CheckedType::Int),
        "type_bool" if argument_count == 0 => Ok(CheckedType::Bool),
        "type_task" if argument_count == 1 => {
            Ok(CheckedType::Task(Some(Box::new(checked_type_value(
                arguments
                    .next()
                    .ok_or_else(|| format!("missing task result type in {context}"))?,
                context,
            )?))))
        }
        "type_task_void" if argument_count == 0 => Ok(CheckedType::Task(None)),
        "type_enum" if argument_count == 1 => Ok(CheckedType::Enum(string_value(
            arguments.next().unwrap_or(Value::None),
            context,
        )?)),
        "type_struct" if argument_count == 1 => Ok(CheckedType::Struct(string_value(
            arguments.next().unwrap_or(Value::None),
            context,
        )?)),
        "type_array" if argument_count == 1 => {
            Ok(CheckedType::Array(Box::new(checked_type_value(
                arguments
                    .next()
                    .ok_or_else(|| format!("missing array element type in {context}"))?,
                context,
            )?)))
        }
        _ => Err(format!("unknown runtime type `{name}` in {context}")),
    }
}

fn optional_checked_type_value(value: Value, context: &str) -> Result<Option<CheckedType>, String> {
    match value {
        Value::None => Ok(None),
        other => checked_type_value(other, context).map(Some),
    }
}

fn await_result_value(value: Value, context: &str) -> Result<Option<crate::AwaitResult>, String> {
    match value {
        Value::None => Ok(None),
        Value::Call { name, arguments } if name == "await_result" && arguments.len() == 2 => {
            let mut arguments = arguments.into_iter();
            let slot = u32_value(arguments.next().unwrap_or(Value::None), context)?;
            let ty = checked_type_value(arguments.next().unwrap_or(Value::None), context)?;
            Ok(Some(crate::AwaitResult { slot, ty }))
        }
        _ => Err(format!(
            "expected `none` or `await_result(slot, type)` for {context}"
        )),
    }
}

fn call_target_and_arguments(
    name: &str,
    arguments: Vec<Value>,
    context: &str,
) -> Result<(String, String, Option<String>, Vec<AnalyzedValueExpr>), String> {
    let argument_count = arguments.len();
    if argument_count != 2 && argument_count != 4 {
        return Err(format!(
            "`{name}` expects a function name and argument list, or a function name, namespace, public name, and argument list in {context}"
        ));
    }
    let mut arguments = arguments.into_iter();
    let function = string_value(
        arguments
            .next()
            .ok_or_else(|| "missing function name".to_owned())?,
        context,
    )?;
    let (namespace, public_name) = if argument_count == 4 {
        let namespace = optional_string_value(
            arguments
                .next()
                .ok_or_else(|| "missing call namespace".to_owned())?,
            context,
        )?
        .unwrap_or_default();
        let public_name = optional_string_value(
            arguments
                .next()
                .ok_or_else(|| "missing call public name".to_owned())?,
            context,
        )?;
        (namespace, public_name)
    } else {
        (String::new(), None)
    };
    let arguments = call_arguments_value(
        arguments
            .next()
            .ok_or_else(|| "missing call arguments".to_owned())?,
        context,
    )?;
    Ok((function, namespace, public_name, arguments))
}

fn expression_integer_list_value(value: Value, context: &str) -> Result<Vec<i32>, String> {
    list_value(value, context)?
        .into_iter()
        .map(|item| match item {
            Value::Integer(value) => i32::try_from(value)
                .map_err(|_| format!("integer `{value}` is out of range for {context}")),
            _ => Err(format!("expected an integer list for {context}")),
        })
        .collect()
}

#[allow(clippy::too_many_lines)]
fn expression_call(
    name: &str,
    arguments: Vec<Value>,
    context: &str,
) -> Result<AnalyzedIntExpr, String> {
    let argument_count = arguments.len();
    let mut arguments = arguments.into_iter();
    let mut one_argument = || {
        if argument_count != 1 {
            return Err(format!(
                "`{name}` expects one argument in {context}, found {argument_count}"
            ));
        }
        arguments
            .next()
            .ok_or_else(|| format!("`{name}` is missing its argument in {context}"))
    };
    match name {
        "local" => Ok(AnalyzedIntExpr::Local(u32_value(one_argument()?, context)?)),
        "player_health" => no_argument_expression(
            "player_health",
            argument_count,
            context,
            AnalyzedIntExpr::PlayerHealth,
        ),
        "player_y" => no_argument_expression(
            "player_y",
            argument_count,
            context,
            AnalyzedIntExpr::PlayerY,
        ),
        "entity_nbt_int" => Ok(AnalyzedIntExpr::EntityNbtInt {
            path: string_value(one_argument()?, context)?,
        }),
        "block_nbt_int" => Ok(AnalyzedIntExpr::BlockNbtInt {
            path: string_value(one_argument()?, context)?,
        }),
        "entity_score" => Ok(AnalyzedIntExpr::EntityScore {
            key: string_value(one_argument()?, context)?,
        }),
        "entity_count" => Ok(AnalyzedIntExpr::EntityCount {
            selector: string_value(one_argument()?, context)?,
        }),
        "block_matches" => Ok(AnalyzedIntExpr::BlockMatches {
            block: string_value(one_argument()?, context)?,
        }),
        "position_int" => Ok(AnalyzedIntExpr::PositionInt {
            axis: u8::try_from(u32_value(one_argument()?, context)?)
                .map_err(|_| format!("position axis is out of range in {context}"))?,
        }),
        "location_score" => Ok(AnalyzedIntExpr::LocationScore {
            key: string_value(one_argument()?, context)?,
        }),
        "global_score" => Ok(AnalyzedIntExpr::GlobalScore {
            key: string_value(one_argument()?, context)?,
        }),
        "predicate_matches" => Ok(AnalyzedIntExpr::PredicateMatches {
            index: usize_value(one_argument()?, context)?,
        }),
        "game_time" => no_argument_expression(
            "game_time",
            argument_count,
            context,
            AnalyzedIntExpr::GameTime,
        ),
        "gamerule_int" => Ok(AnalyzedIntExpr::GameRule {
            rule: string_value(one_argument()?, context)?,
        }),
        "neg" => Ok(AnalyzedIntExpr::Neg(Box::new(expression_value(
            one_argument()?,
            context,
        )?))),
        "add" | "sub" | "mul" | "div" | "rem" => {
            if argument_count != 2 {
                return Err(format!(
                    "`{name}` expects two arguments in {context}, found {argument_count}"
                ));
            }
            let left = expression_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing left operand".to_owned())?,
                context,
            )?;
            let right = expression_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing right operand".to_owned())?,
                context,
            )?;
            let op = match name {
                "add" => IntOp::Add,
                "sub" => IntOp::Sub,
                "mul" => IntOp::Mul,
                "div" => IntOp::Div,
                _ => IntOp::Rem,
            };
            Ok(AnalyzedIntExpr::Binary {
                op,
                left: Box::new(left),
                right: Box::new(right),
            })
        }
        "lt" | "le" | "gt" | "ge" | "eq" | "ne" => {
            if argument_count != 2 {
                return Err(format!(
                    "`{name}` expects two arguments in {context}, found {argument_count}"
                ));
            }
            let left = expression_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing left operand".to_owned())?,
                context,
            )?;
            let right = expression_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing right operand".to_owned())?,
                context,
            )?;
            let op = match name {
                "lt" => CompareOp::Lt,
                "le" => CompareOp::Le,
                "gt" => CompareOp::Gt,
                "ge" => CompareOp::Ge,
                "eq" => CompareOp::Eq,
                _ => CompareOp::Ne,
            };
            Ok(AnalyzedIntExpr::Compare {
                op,
                left: Box::new(left),
                right: Box::new(right),
            })
        }
        "not" => Ok(AnalyzedIntExpr::Not(Box::new(expression_value(
            one_argument()?,
            context,
        )?))),
        "struct_field" => {
            if argument_count != 2 {
                return Err(format!(
                    "`struct_field` expects a struct base and field name in {context}, found {argument_count} arguments"
                ));
            }
            let base = struct_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing struct base".to_owned())?,
                context,
            )?;
            let field = string_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing struct field".to_owned())?,
                context,
            )?;
            Ok(AnalyzedIntExpr::StructField {
                base: Box::new(base),
                field,
            })
        }
        "struct_compare" => {
            if argument_count != 4 {
                return Err(format!(
                    "`struct_compare` expects two struct values, leaf paths, and a negation flag in {context}, found {argument_count} arguments"
                ));
            }
            let left = struct_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing left struct value".to_owned())?,
                context,
            )?;
            let right = struct_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing right struct value".to_owned())?,
                context,
            )?;
            let leaves = string_list_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing struct leaf paths".to_owned())?,
                context,
            )?;
            let negated = bool_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing struct compare negation flag".to_owned())?,
                context,
            )?;
            Ok(AnalyzedIntExpr::StructCompare {
                left: Box::new(left),
                right: Box::new(right),
                leaves,
                negated,
            })
        }
        "array_read" => {
            if argument_count != 2 {
                return Err(format!(
                    "`array_read` expects an array and index in {context}, found {argument_count} arguments"
                ));
            }
            let base = array_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array read base".to_owned())?,
                context,
            )?;
            let index = expression_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array read index".to_owned())?,
                context,
            )?;
            Ok(AnalyzedIntExpr::ArrayIndex {
                base: Box::new(base),
                index: Box::new(index),
            })
        }
        "array_len" => {
            if argument_count != 1 {
                return Err(format!(
                    "`array_len` expects one array in {context}, found {argument_count} arguments"
                ));
            }
            let base = array_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing array length base".to_owned())?,
                context,
            )?;
            Ok(AnalyzedIntExpr::ArrayLen {
                base: Box::new(base),
            })
        }
        "value_compare" => {
            if argument_count != 4 {
                return Err(format!(
                    "`value_compare` expects two values, a shape, and a negation flag in {context}, found {argument_count} arguments"
                ));
            }
            let left = value_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing left value".to_owned())?,
                context,
            )?;
            let right = value_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing right value".to_owned())?,
                context,
            )?;
            let shape = shape_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing comparison shape".to_owned())?,
                context,
            )?;
            let negated = bool_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing compare negation flag".to_owned())?,
                context,
            )?;
            Ok(AnalyzedIntExpr::ValueCompare {
                left: Box::new(left),
                right: Box::new(right),
                shape,
                negated,
            })
        }
        "enum_cast" => {
            if argument_count != 2 {
                return Err(format!(
                    "`enum_cast` expects a value and discriminant list in {context}, found {argument_count} arguments"
                ));
            }
            let value = expression_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing enum cast value".to_owned())?,
                context,
            )?;
            let discriminants = expression_integer_list_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing enum discriminants".to_owned())?,
                context,
            )?;
            Ok(AnalyzedIntExpr::EnumCast {
                value: Box::new(value),
                discriminants,
            })
        }
        "and" | "or" => {
            if argument_count != 2 {
                return Err(format!(
                    "`{name}` expects two arguments in {context}, found {argument_count}"
                ));
            }
            let left = expression_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing left operand".to_owned())?,
                context,
            )?;
            let right = expression_value(
                arguments
                    .next()
                    .ok_or_else(|| "missing right operand".to_owned())?,
                context,
            )?;
            if name == "and" {
                Ok(AnalyzedIntExpr::And(Box::new(left), Box::new(right)))
            } else {
                Ok(AnalyzedIntExpr::Or(Box::new(left), Box::new(right)))
            }
        }
        "call" => {
            let remaining = arguments.by_ref().collect::<Vec<_>>();
            let (function, namespace, public_name, arguments) =
                call_target_and_arguments("call", remaining, context)?;
            Ok(AnalyzedIntExpr::Call {
                function,
                namespace,
                public_name,
                arguments,
                span: Span::default(),
            })
        }
        _ => Err(format!("unknown expression function `{name}` in {context}")),
    }
}

fn no_argument_expression(
    name: &str,
    argument_count: usize,
    context: &str,
    expression: AnalyzedIntExpr,
) -> Result<AnalyzedIntExpr, String> {
    if argument_count == 0 {
        Ok(expression)
    } else {
        Err(format!(
            "`{name}` expects no arguments in {context}, found {argument_count}"
        ))
    }
}

fn condition_value(value: Value, context: &str) -> Result<AnalyzedCondition, String> {
    match value {
        Value::Bool(value) => Ok(AnalyzedCondition::Bool(value)),
        Value::Call { name, arguments } => {
            let op = match name.as_str() {
                "lt" => CompareOp::Lt,
                "le" => CompareOp::Le,
                "gt" => CompareOp::Gt,
                "ge" => CompareOp::Ge,
                "eq" => CompareOp::Eq,
                "ne" => CompareOp::Ne,
                _ => return Err(format!("unknown comparison `{name}` in {context}")),
            };
            if arguments.len() != 2 {
                return Err(format!(
                    "comparison `{name}` expects two operands in {context}"
                ));
            }
            let mut arguments = arguments.into_iter();
            Ok(AnalyzedCondition::Compare {
                op,
                left: expression_value(
                    arguments
                        .next()
                        .ok_or_else(|| "missing left operand".to_owned())?,
                    context,
                )?,
                right: expression_value(
                    arguments
                        .next()
                        .ok_or_else(|| "missing right operand".to_owned())?,
                    context,
                )?,
            })
        }
        _ => Err(format!(
            "expected `true`, `false`, or a comparison for {context}"
        )),
    }
}

fn text_parts_value(value: Value, context: &str) -> Result<Vec<AnalyzedTextPart>, String> {
    list_value(value, context)?
        .into_iter()
        .map(|item| {
            let Value::Call { name, arguments } = item else {
                return Err(format!("text parts must be calls in {context}"));
            };
            if arguments.len() != 1 {
                return Err(format!(
                    "text part `{name}` expects one argument in {context}"
                ));
            }
            let argument = arguments.into_iter().next().unwrap_or(Value::None);
            match name.as_str() {
                "text" => Ok(AnalyzedTextPart::Text(string_value(argument, context)?)),
                "score" => Ok(AnalyzedTextPart::Score(expression_value(
                    argument, context,
                )?)),
                "entity_nbt_text" => Ok(AnalyzedTextPart::EntityNbtText {
                    path: string_value(argument, context)?,
                }),
                _ => Err(format!("unknown text part `{name}` in {context}")),
            }
        })
        .collect()
}

#[allow(clippy::needless_pass_by_value)]
fn optional_u32_value(value: Value, context: &str) -> Result<Option<u32>, String> {
    match value {
        Value::None => Ok(None),
        Value::Integer(value) => u32::try_from(value)
            .map(Some)
            .map_err(|_| format!("integer `{value}` is out of range for {context}")),
        _ => Err(format!("expected an integer or `none` for {context}")),
    }
}

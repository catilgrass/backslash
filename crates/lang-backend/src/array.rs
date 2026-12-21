//! Generated array runtime helpers and comparison-shape planning.

use crate::runtime::{self, EmitContext};
use crate::{Artifact, aggregate_storage_id, function_file_path};
use ir::{Function, Operation, Program, Terminator};
use lang_frontend::{
    AnalyzedArrayExpr, AnalyzedCompareShape, AnalyzedCondition, AnalyzedIntExpr,
    AnalyzedStructExpr, AnalyzedTextPart, AnalyzedValueExpr,
};
use mc_profile::BackendProfile;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub const HOLDER_INDEX: &str = "#__bs_arr_i";
pub const HOLDER_COUNT: &str = "#__bs_arr_k";
pub const HOLDER_LENGTH: &str = "#__bs_arr_len";
pub const HOLDER_OK: &str = "#__bs_arr_ok";
pub const CMP_TEMP_ONE: &str = "#__bs_cmp_t1";
pub const CMP_TEMP_TWO: &str = "#__bs_cmp_t2";

pub const WORK_PATH: &str = "arr.work";
pub const OTHER_PATH: &str = "arr.other";
pub const SHIFT_PATH: &str = "arr.shift";
pub const BUILT_PATH: &str = "arr.built";
pub const TEMP_PATH: &str = "arr.temp";
pub const RESULT_PATH: &str = "arr.result";
pub const VALUE_PATH: &str = "arr.value";

pub fn compare_shape_id(shape: &AnalyzedCompareShape) -> String {
    match shape {
        AnalyzedCompareShape::Scalar => "scalar".to_owned(),
        AnalyzedCompareShape::NamedStruct { name, .. } | AnalyzedCompareShape::StructRef(name) => {
            format!("r{:016x}", fnv1a64(name.as_bytes()))
        }
        AnalyzedCompareShape::Struct(_) => {
            format!("s{:016x}", fnv1a64(canonical_shape(shape).as_bytes()))
        }
        AnalyzedCompareShape::Array(_) => {
            format!("a{:016x}", fnv1a64(canonical_shape(shape).as_bytes()))
        }
    }
}

pub fn compare_scratch_left(shape_id: &str) -> String {
    format!("arr.c.{shape_id}.l")
}

pub fn compare_scratch_right(shape_id: &str) -> String {
    format!("arr.c.{shape_id}.r")
}

pub fn compare_result_holder(shape_id: &str) -> String {
    format!("#__bs_cmp_{shape_id}")
}

fn compare_stack_path(shape_id: &str) -> String {
    format!("arr.c.{shape_id}.stack")
}

fn canonical_shape(shape: &AnalyzedCompareShape) -> String {
    match shape {
        AnalyzedCompareShape::Scalar => "i".to_owned(),
        AnalyzedCompareShape::Struct(fields) => {
            let mut text = format!("s{}", fields.len());
            for (name, field_shape) in fields {
                let _ = write!(
                    text,
                    "{}:{name}={}",
                    name.len(),
                    canonical_shape(field_shape)
                );
            }
            text
        }
        AnalyzedCompareShape::NamedStruct { name, .. } | AnalyzedCompareShape::StructRef(name) => {
            format!("r{}:{name}", name.len())
        }
        AnalyzedCompareShape::Array(inner) => format!("a[{}]", canonical_shape(inner)),
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn program_uses_arrays(program: &Program) -> bool {
    let mut uses = false;
    let mut shapes = BTreeMap::new();
    for function in program
        .functions
        .iter()
        .chain(program.hooks.iter().map(|hook| &hook.function))
    {
        scan_function(function, &mut uses, &mut shapes);
    }
    uses
}

#[allow(clippy::too_many_lines)]
pub fn helper_files(
    program: &Program,
    namespace: &str,
    vars_objective: &str,
    profile: &'static BackendProfile,
    context: &EmitContext<'_>,
) -> Vec<Artifact> {
    let mut uses = false;
    let mut shapes = BTreeMap::new();
    for function in program
        .functions
        .iter()
        .chain(program.hooks.iter().map(|hook| &hook.function))
    {
        scan_function(function, &mut uses, &mut shapes);
    }
    if !uses {
        return Vec::new();
    }
    let storage = aggregate_storage_id(namespace);
    let prefix = format!("{namespace}:__bs/array/");
    let fail_index =
        context.failure_helper(runtime::failure_helper_name(runtime::FAILURE_ARRAY_INDEX));
    let mut files = Vec::new();
    let mut push = |name: &str, lines: Vec<String>| {
        files.push(Artifact {
            path: function_file_path(namespace, profile, &format!("__bs/array/{name}")),
            contents: lines_to_text(&lines),
        });
    };
    push(
        "select",
        vec![
            format!("scoreboard players set {HOLDER_OK} {vars_objective} 0"),
            format!("scoreboard players set {HOLDER_LENGTH} {vars_objective} 0"),
            format!(
                "execute store result score {HOLDER_LENGTH} {vars_objective} run data get storage {storage} {WORK_PATH}"
            ),
            format!(
                "execute if score {HOLDER_INDEX} {vars_objective} matches 0.. if score {HOLDER_INDEX} {vars_objective} < {HOLDER_LENGTH} {vars_objective} run scoreboard players set {HOLDER_OK} {vars_objective} 1"
            ),
            format!(
                "execute if score {HOLDER_OK} {vars_objective} matches 1 run data modify storage {storage} {SHIFT_PATH} set from storage {storage} {WORK_PATH}"
            ),
            format!(
                "scoreboard players operation {HOLDER_COUNT} {vars_objective} = {HOLDER_INDEX} {vars_objective}"
            ),
            format!(
                "execute if score {HOLDER_OK} {vars_objective} matches 1 if score {HOLDER_COUNT} {vars_objective} matches 1.. run function {prefix}select_shift"
            ),
            format!(
                "execute if score {HOLDER_OK} {vars_objective} matches 1 run data modify storage {storage} {RESULT_PATH} set from storage {storage} {SHIFT_PATH}[0]"
            ),
            format!(
                "execute if score {HOLDER_OK} {vars_objective} matches 0 run data modify storage {storage} {RESULT_PATH} set value 0"
            ),
            format!(
                "execute if score {HOLDER_OK} {vars_objective} matches 0 run function {fail_index}"
            ),
        ],
    );
    push(
        "select_shift",
        vec![
            format!("data remove storage {storage} {SHIFT_PATH}[0]"),
            format!("scoreboard players remove {HOLDER_COUNT} {vars_objective} 1"),
            format!(
                "execute if score {HOLDER_COUNT} {vars_objective} matches 1.. run function {prefix}select_shift"
            ),
        ],
    );
    let bounds = |lines: &mut Vec<String>| {
        lines.push(format!(
            "scoreboard players set {HOLDER_OK} {vars_objective} 0"
        ));
        lines.push(format!(
            "scoreboard players set {HOLDER_LENGTH} {vars_objective} 0"
        ));
        lines.push(format!(
            "execute store result score {HOLDER_LENGTH} {vars_objective} run data get storage {storage} {WORK_PATH}"
        ));
        lines.push(format!(
            "execute if score {HOLDER_INDEX} {vars_objective} matches 0.. if score {HOLDER_INDEX} {vars_objective} < {HOLDER_LENGTH} {vars_objective} run scoreboard players set {HOLDER_OK} {vars_objective} 1"
        ));
        lines.push(format!(
            "execute if score {HOLDER_OK} {vars_objective} matches 0 run function {fail_index}"
        ));
    };
    let mut write = Vec::new();
    bounds(&mut write);
    write.push(format!(
        "execute if score {HOLDER_OK} {vars_objective} matches 0 run data modify storage {storage} {BUILT_PATH} set from storage {storage} {WORK_PATH}"
    ));
    write.push(format!(
        "execute if score {HOLDER_OK} {vars_objective} matches 1 run data modify storage {storage} {BUILT_PATH} set value []"
    ));
    write.push(format!(
        "scoreboard players set {HOLDER_COUNT} {vars_objective} 0"
    ));
    write.push(format!(
        "execute if score {HOLDER_OK} {vars_objective} matches 1 if score {HOLDER_LENGTH} {vars_objective} matches 1.. run function {prefix}write_step"
    ));
    push("write", write);
    push(
        "write_step",
        vec![
            format!(
                "data modify storage {storage} {TEMP_PATH} set from storage {storage} {WORK_PATH}[0]"
            ),
            format!("data remove storage {storage} {WORK_PATH}[0]"),
            format!(
                "execute if score {HOLDER_COUNT} {vars_objective} = {HOLDER_INDEX} {vars_objective} run data modify storage {storage} {BUILT_PATH} append from storage {storage} {VALUE_PATH}"
            ),
            format!(
                "execute unless score {HOLDER_COUNT} {vars_objective} = {HOLDER_INDEX} {vars_objective} run data modify storage {storage} {BUILT_PATH} append from storage {storage} {TEMP_PATH}"
            ),
            format!("scoreboard players add {HOLDER_COUNT} {vars_objective} 1"),
            format!(
                "execute if score {HOLDER_COUNT} {vars_objective} < {HOLDER_LENGTH} {vars_objective} run function {prefix}write_step"
            ),
        ],
    );
    let mut remove = Vec::new();
    bounds(&mut remove);
    remove.push(format!(
        "execute if score {HOLDER_OK} {vars_objective} matches 0 run data modify storage {storage} {BUILT_PATH} set from storage {storage} {WORK_PATH}"
    ));
    remove.push(format!(
        "execute if score {HOLDER_OK} {vars_objective} matches 1 run data modify storage {storage} {BUILT_PATH} set value []"
    ));
    remove.push(format!(
        "scoreboard players set {HOLDER_COUNT} {vars_objective} 0"
    ));
    remove.push(format!(
        "execute if score {HOLDER_OK} {vars_objective} matches 1 if score {HOLDER_LENGTH} {vars_objective} matches 1.. run function {prefix}remove_step"
    ));
    push("remove", remove);
    push(
        "remove_step",
        vec![
            format!(
                "data modify storage {storage} {TEMP_PATH} set from storage {storage} {WORK_PATH}[0]"
            ),
            format!("data remove storage {storage} {WORK_PATH}[0]"),
            format!(
                "execute unless score {HOLDER_COUNT} {vars_objective} = {HOLDER_INDEX} {vars_objective} run data modify storage {storage} {BUILT_PATH} append from storage {storage} {TEMP_PATH}"
            ),
            format!("scoreboard players add {HOLDER_COUNT} {vars_objective} 1"),
            format!(
                "execute if score {HOLDER_COUNT} {vars_objective} < {HOLDER_LENGTH} {vars_objective} run function {prefix}remove_step"
            ),
        ],
    );
    push(
        "concat",
        vec![
            format!(
                "data modify storage {storage} {BUILT_PATH} set from storage {storage} {WORK_PATH}"
            ),
            format!("scoreboard players set {HOLDER_COUNT} {vars_objective} 0"),
            format!(
                "execute store result score {HOLDER_COUNT} {vars_objective} run data get storage {storage} {OTHER_PATH}"
            ),
            format!(
                "execute if score {HOLDER_COUNT} {vars_objective} matches 1.. run function {prefix}concat_step"
            ),
        ],
    );
    push(
        "concat_step",
        vec![
            format!(
                "data modify storage {storage} {BUILT_PATH} append from storage {storage} {OTHER_PATH}[0]"
            ),
            format!("data remove storage {storage} {OTHER_PATH}[0]"),
            format!("scoreboard players remove {HOLDER_COUNT} {vars_objective} 1"),
            format!(
                "execute if score {HOLDER_COUNT} {vars_objective} matches 1.. run function {prefix}concat_step"
            ),
        ],
    );
    let mut shape_names: Vec<String> = shapes.keys().cloned().collect();
    shape_names.sort();
    for id in shape_names {
        let Some(shape) = shapes.get(&id) else {
            continue;
        };
        emit_compare_helper(
            &mut push,
            shape,
            &id,
            &storage,
            vars_objective,
            &prefix,
            context,
        );
    }
    files
}

#[allow(clippy::too_many_lines)]
#[allow(clippy::too_many_arguments)]
fn emit_compare_helper(
    push: &mut impl FnMut(&str, Vec<String>),
    shape: &AnalyzedCompareShape,
    id: &str,
    storage: &str,
    vars_objective: &str,
    prefix: &str,
    context: &EmitContext<'_>,
) {
    let left = compare_scratch_left(id);
    let right = compare_scratch_right(id);
    let result = compare_result_holder(id);
    let mut lines = Vec::new();
    runtime::append_failure_guard(&mut lines);
    runtime::append_depth_guard(&mut lines, context);
    runtime::append_depth_increment(&mut lines);
    match shape {
        AnalyzedCompareShape::Scalar => {
            lines.push(format!(
                "scoreboard players set {CMP_TEMP_ONE} {vars_objective} 0"
            ));
            lines.push(format!(
                "execute store result score {CMP_TEMP_ONE} {vars_objective} run data get storage {storage} {left}"
            ));
            lines.push(format!(
                "scoreboard players set {CMP_TEMP_TWO} {vars_objective} 0"
            ));
            lines.push(format!(
                "execute store result score {CMP_TEMP_TWO} {vars_objective} run data get storage {storage} {right}"
            ));
            lines.push(format!(
                "scoreboard players set {result} {vars_objective} 0"
            ));
            lines.push(format!(
                "execute if score {CMP_TEMP_ONE} {vars_objective} = {CMP_TEMP_TWO} {vars_objective} run scoreboard players set {result} {vars_objective} 1"
            ));
        }
        AnalyzedCompareShape::Struct(fields) => {
            emit_struct_compare(
                &mut lines,
                fields,
                storage,
                vars_objective,
                prefix,
                &left,
                &right,
                &result,
                None,
            );
        }
        AnalyzedCompareShape::NamedStruct { fields, .. } => {
            let stack = compare_stack_path(id);
            emit_stack_guard(&mut lines, storage, &stack);
            emit_struct_compare(
                &mut lines,
                fields,
                storage,
                vars_objective,
                prefix,
                &left,
                &right,
                &result,
                Some(&stack),
            );
        }
        AnalyzedCompareShape::StructRef(_) => {
            lines.push(format!(
                "scoreboard players set {result} {vars_objective} 0"
            ));
        }
        AnalyzedCompareShape::Array(inner) => {
            let stack = compare_stack_path(id);
            emit_stack_guard(&mut lines, storage, &stack);
            let child_id = compare_shape_id(inner);
            lines.push(format!(
                "scoreboard players set {result} {vars_objective} 1"
            ));
            lines.push(format!(
                "scoreboard players set {CMP_TEMP_ONE} {vars_objective} 0"
            ));
            lines.push(format!(
                "execute store result score {CMP_TEMP_ONE} {vars_objective} run data get storage {storage} {left}"
            ));
            lines.push(format!(
                "scoreboard players set {CMP_TEMP_TWO} {vars_objective} 0"
            ));
            lines.push(format!(
                "execute store result score {CMP_TEMP_TWO} {vars_objective} run data get storage {storage} {right}"
            ));
            lines.push(format!(
                "execute unless score {CMP_TEMP_ONE} {vars_objective} = {CMP_TEMP_TWO} {vars_objective} run scoreboard players set {result} {vars_objective} 0"
            ));
            lines.push(format!(
                "execute if score {result} {vars_objective} matches 1 if data storage {storage} {left}[0] run function {prefix}cmp_{id}_loop"
            ));
            let mut loop_lines = Vec::new();
            runtime::append_failure_guard(&mut loop_lines);
            let child_left = compare_scratch_left(&child_id);
            let child_right = compare_scratch_right(&child_id);
            let child_result = compare_result_holder(&child_id);
            emit_push_compare_frame(&mut loop_lines, storage, &stack, &left, &right);
            loop_lines.push(format!(
                "data modify storage {storage} {child_left} set from storage {storage} {left}[0]"
            ));
            loop_lines.push(format!(
                "data modify storage {storage} {child_right} set from storage {storage} {right}[0]"
            ));
            loop_lines.push(format!("function {prefix}cmp_{child_id}"));
            emit_pop_compare_frame(&mut loop_lines, storage, &stack, &left, &right);
            loop_lines.push(format!(
                "execute unless score {child_result} {vars_objective} matches 1 run scoreboard players set {result} {vars_objective} 0"
            ));
            loop_lines.push(format!("data remove storage {storage} {left}[0]"));
            loop_lines.push(format!("data remove storage {storage} {right}[0]"));
            loop_lines.push(format!(
                "execute if score {result} {vars_objective} matches 1 if data storage {storage} {left}[0] run function {prefix}cmp_{id}_loop"
            ));
            push(&format!("cmp_{id}_loop"), loop_lines);
        }
    }
    runtime::append_failure_guard(&mut lines);
    runtime::append_depth_decrement(&mut lines);
    push(&format!("cmp_{id}"), lines);
}

#[allow(clippy::too_many_arguments)]
fn emit_struct_compare(
    lines: &mut Vec<String>,
    fields: &[(String, AnalyzedCompareShape)],
    storage: &str,
    vars_objective: &str,
    prefix: &str,
    left: &str,
    right: &str,
    result: &str,
    stack: Option<&str>,
) {
    lines.push(format!(
        "scoreboard players set {result} {vars_objective} 1"
    ));
    for (name, field_shape) in fields {
        let child_id = compare_shape_id(field_shape);
        let child_left = compare_scratch_left(&child_id);
        let child_right = compare_scratch_right(&child_id);
        let child_result = compare_result_holder(&child_id);
        if let Some(stack) = stack {
            emit_push_compare_frame(lines, storage, stack, left, right);
        }
        lines.push(format!(
            "execute if score {result} {vars_objective} matches 1 run data modify storage {storage} {child_left} set from storage {storage} {left}.{name}"
        ));
        lines.push(format!(
            "execute if score {result} {vars_objective} matches 1 run data modify storage {storage} {child_right} set from storage {storage} {right}.{name}"
        ));
        lines.push(format!(
            "execute if score {result} {vars_objective} matches 1 run function {prefix}cmp_{child_id}"
        ));
        if let Some(stack) = stack {
            emit_pop_compare_frame(lines, storage, stack, left, right);
        }
        lines.push(format!(
            "execute if score {result} {vars_objective} matches 1 unless score {child_result} {vars_objective} matches 1 run scoreboard players set {result} {vars_objective} 0"
        ));
    }
}

fn emit_stack_guard(lines: &mut Vec<String>, storage: &str, stack: &str) {
    lines.push(format!(
        "execute unless data storage {storage} {stack} run data modify storage {storage} {stack} set value []"
    ));
}

fn emit_push_compare_frame(
    lines: &mut Vec<String>,
    storage: &str,
    stack: &str,
    left: &str,
    right: &str,
) {
    lines.push(format!(
        "data modify storage {storage} {stack} insert 0 from storage {storage} {right}"
    ));
    lines.push(format!(
        "data modify storage {storage} {stack} insert 0 from storage {storage} {left}"
    ));
}

fn emit_pop_compare_frame(
    lines: &mut Vec<String>,
    storage: &str,
    stack: &str,
    left: &str,
    right: &str,
) {
    lines.push(format!(
        "data modify storage {storage} {left} set from storage {storage} {stack}[0]"
    ));
    lines.push(format!("data remove storage {storage} {stack}[0]"));
    lines.push(format!(
        "data modify storage {storage} {right} set from storage {storage} {stack}[0]"
    ));
    lines.push(format!("data remove storage {storage} {stack}[0]"));
}

fn lines_to_text(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

fn scan_function(
    function: &Function,
    uses: &mut bool,
    shapes: &mut BTreeMap<String, AnalyzedCompareShape>,
) {
    for block in &function.blocks {
        for operation in &block.operations {
            scan_operation(operation, uses, shapes);
        }
        scan_terminator(&block.terminator, uses, shapes);
    }
}

fn scan_operation(
    operation: &Operation,
    uses: &mut bool,
    shapes: &mut BTreeMap<String, AnalyzedCompareShape>,
) {
    match operation {
        Operation::SetLocationScore { value, .. }
        | Operation::SetEntityScore { value, .. }
        | Operation::SetGlobalScore { value, .. }
        | Operation::Let { value, .. }
        | Operation::Assign { value, .. } => scan_expression(value, uses, shapes),
        Operation::LetValue { value, .. }
        | Operation::AssignValue { value, .. }
        | Operation::SetField { value, .. } => scan_value(value, uses, shapes),
        Operation::SetIndex { index, value, .. } => {
            *uses = true;
            scan_expression(index, uses, shapes);
            scan_value(value, uses, shapes);
        }
        Operation::Call { arguments, .. } => {
            for argument in arguments {
                scan_value(argument, uses, shapes);
            }
        }
        Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
            for part in parts {
                if let AnalyzedTextPart::Score(expression) = part {
                    scan_expression(expression, uses, shapes);
                }
            }
        }
        _ => {}
    }
}

fn scan_terminator(
    terminator: &Terminator,
    uses: &mut bool,
    shapes: &mut BTreeMap<String, AnalyzedCompareShape>,
) {
    match terminator {
        Terminator::Branch { condition, .. } | Terminator::LoopBranch { condition, .. } => {
            if let AnalyzedCondition::Compare { left, right, .. } = condition {
                scan_expression(left, uses, shapes);
                scan_expression(right, uses, shapes);
            }
        }
        Terminator::ReturnValue { value } => scan_value(value, uses, shapes),
        _ => {}
    }
}

fn insert_shape(shape: &AnalyzedCompareShape, shapes: &mut BTreeMap<String, AnalyzedCompareShape>) {
    let id = compare_shape_id(shape);
    if shapes.contains_key(&id) {
        return;
    }
    shapes.insert(id, shape.clone());
    match shape {
        AnalyzedCompareShape::Scalar | AnalyzedCompareShape::StructRef(_) => {}
        AnalyzedCompareShape::Struct(fields) | AnalyzedCompareShape::NamedStruct { fields, .. } => {
            for (_, field_shape) in fields {
                insert_shape(field_shape, shapes);
            }
        }
        AnalyzedCompareShape::Array(inner) => insert_shape(inner, shapes),
    }
}

fn scan_expression(
    expression: &AnalyzedIntExpr,
    uses: &mut bool,
    shapes: &mut BTreeMap<String, AnalyzedCompareShape>,
) {
    match expression {
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            *uses = true;
            scan_array(base, uses, shapes);
            scan_expression(index, uses, shapes);
        }
        AnalyzedIntExpr::ArrayLen { base } => {
            *uses = true;
            scan_array(base, uses, shapes);
        }
        AnalyzedIntExpr::ValueCompare {
            left, right, shape, ..
        } => {
            *uses = true;
            insert_shape(shape, shapes);
            scan_value(left, uses, shapes);
            scan_value(right, uses, shapes);
        }
        AnalyzedIntExpr::StructField { base, .. } => scan_struct(base, uses, shapes),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            scan_struct(left, uses, shapes);
            scan_struct(right, uses, shapes);
        }
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => scan_expression(inner, uses, shapes),
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            scan_expression(left, uses, shapes);
            scan_expression(right, uses, shapes);
        }
        AnalyzedIntExpr::Call { arguments, .. } => {
            for argument in arguments {
                scan_value(argument, uses, shapes);
            }
        }
        _ => {}
    }
}

fn scan_value(
    value: &AnalyzedValueExpr,
    uses: &mut bool,
    shapes: &mut BTreeMap<String, AnalyzedCompareShape>,
) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => scan_expression(expression, uses, shapes),
        AnalyzedValueExpr::Struct(expression) => scan_struct(expression, uses, shapes),
        AnalyzedValueExpr::Array(expression) => {
            *uses = true;
            scan_array(expression, uses, shapes);
        }
    }
}

fn scan_struct(
    expression: &AnalyzedStructExpr,
    uses: &mut bool,
    shapes: &mut BTreeMap<String, AnalyzedCompareShape>,
) {
    match expression {
        AnalyzedStructExpr::Local(_) => {}
        AnalyzedStructExpr::Field { base, .. } => scan_struct(base, uses, shapes),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            *uses = true;
            scan_array(base, uses, shapes);
            scan_expression(index, uses, shapes);
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                scan_value(&field.value, uses, shapes);
            }
        }
        AnalyzedStructExpr::Call { arguments, .. } => {
            for argument in arguments {
                scan_value(argument, uses, shapes);
            }
        }
    }
}

fn scan_array(
    expression: &AnalyzedArrayExpr,
    uses: &mut bool,
    shapes: &mut BTreeMap<String, AnalyzedCompareShape>,
) {
    *uses = true;
    match expression {
        AnalyzedArrayExpr::Local(_) => {}
        AnalyzedArrayExpr::Field { base, .. } => scan_struct(base, uses, shapes),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            scan_array(base, uses, shapes);
            scan_expression(index, uses, shapes);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                scan_value(element, uses, shapes);
            }
        }
        AnalyzedArrayExpr::Push { base, value } => {
            scan_array(base, uses, shapes);
            scan_value(value, uses, shapes);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            scan_array(left, uses, shapes);
            scan_array(right, uses, shapes);
        }
        AnalyzedArrayExpr::Call { arguments, .. } => {
            for argument in arguments {
                scan_value(argument, uses, shapes);
            }
        }
    }
}

//! Optional optimization passes over lowered IR.

use crate::{Block, Function, Operation, Program, Terminator};
use lang_frontend::{
    AnalyzedArrayExpr, AnalyzedCondition, AnalyzedExecuteBranch, AnalyzedIntExpr,
    AnalyzedStructExpr, AnalyzedTextPart, AnalyzedValueExpr, CheckedType, CompareOp, IntOp,
    TEMPLATE_FUNCTION_PREFIX,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Runs the optional optimization pipeline over a validated program.
///
/// The pipeline removes unreachable blocks and pure local writes, removes
/// unreachable functions, threads and merges unconditional jumps except
/// loop-exit blocks, simplifies integer expressions and constant branches,
/// and inlines private functions that have exactly one call site. Functions
/// containing raw commands keep their local writes and block boundaries. The
/// result is deterministic for a given input.
#[must_use]
pub fn optimize(program: &Program) -> Program {
    optimize_with_function_passes(program, true)
}

/// Optimizes retained function bodies without bundle-unaware function pruning.
#[must_use]
pub fn optimize_bundle(programs: &[Program]) -> Vec<Program> {
    programs
        .iter()
        .map(|program| optimize_with_function_passes(program, false))
        .collect()
}

fn optimize_with_function_passes(program: &Program, function_passes: bool) -> Program {
    let mut optimized = program.clone();
    // A structurally failed inline is skipped for the rest of this run; later
    // passes cannot repair its preconditions.
    let mut refused_inlines = BTreeSet::new();
    loop {
        let mut changed = false;
        changed |= simplify_expressions(&mut optimized);
        changed |= simplify_constant_branches(&mut optimized);
        changed |= simplify_redundant_branches(&mut optimized);
        changed |= simplify_empty_return_jumps(&mut optimized);
        changed |= thread_trivial_jumps(&mut optimized);
        changed |= prune_unreachable_blocks(&mut optimized);
        changed |= merge_unconditional_jumps(&mut optimized);
        changed |= remove_dead_local_writes(&mut optimized);
        if function_passes && !has_opaque_function_calls(&optimized) {
            // Raw function commands make the call graph incomplete, so keep all
            // private functions and defer inlining.
            changed |= prune_unreachable_functions(&mut optimized);
            if let Some(candidate) = find_inline_candidate(&optimized, &refused_inlines) {
                if inline_candidate(&mut optimized, &candidate) {
                    changed = true;
                } else {
                    refused_inlines.insert(candidate.target_name);
                }
            }
        }
        if !changed {
            break;
        }
    }
    optimized
}

/// Inlines every compiler-generated template specialization and removes it.
///
/// Template specializations are private, single-call-site functions produced by
/// the frontend. They are part of the source-language implementation, not
/// datapack output, so this pass runs for every source compilation regardless
/// of `--optimize`. Raw command text does not prevent this mandatory inlining.
///
/// # Errors
///
/// Returns an error if a generated specialization is not structurally eligible
/// for inlining and would otherwise remain in the emitted program.
pub fn inline_template_specializations(program: &mut Program) -> Result<(), String> {
    let mut refused = BTreeSet::new();
    while let Some(candidate) = find_inline_candidate_with(program, &refused, true, |function| {
        function.name.starts_with(TEMPLATE_FUNCTION_PREFIX)
    }) {
        if !inline_candidate(program, &candidate) {
            refused.insert(candidate.target_name);
        }
    }
    if let Some(function) = program
        .functions
        .iter()
        .find(|function| function.name.starts_with(TEMPLATE_FUNCTION_PREFIX))
    {
        return Err(format!(
            "template specialization `{}` could not be inlined",
            function.name
        ));
    }
    Ok(())
}

fn all_functions_mut(program: &mut Program) -> impl Iterator<Item = &mut Function> {
    let (functions, hooks) = (&mut program.functions, &mut program.hooks);
    functions
        .iter_mut()
        .chain(hooks.iter_mut().map(|hook| &mut hook.function))
}

fn simplify_expressions(program: &mut Program) -> bool {
    let mut changed = false;
    for function in all_functions_mut(program) {
        if function_has_raw(function) {
            continue;
        }
        for block in &mut function.blocks {
            for operation in &mut block.operations {
                changed |= simplify_operation(operation);
            }
            changed |= simplify_terminator_expression(&mut block.terminator);
        }
    }
    changed
}

fn simplify_operation(operation: &mut Operation) -> bool {
    match operation {
        Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
            simplify_text_parts(parts)
        }
        Operation::SetLocationScore { value, .. }
        | Operation::SetEntityScore { value, .. }
        | Operation::SetGlobalScore { value, .. }
        | Operation::Let { value, .. }
        | Operation::Assign { value, .. } => simplify_expression(value),
        Operation::LetValue { value, .. }
        | Operation::AssignValue { value, .. }
        | Operation::SetField { value, .. } => simplify_value(value),
        Operation::SetIndex { index, value, .. } => {
            let index_changed = simplify_expression(index);
            let value_changed = simplify_value(value);
            index_changed || value_changed
        }
        Operation::Call { arguments, .. } | Operation::Spawn { arguments, .. } => {
            let mut changed = false;
            for argument in arguments {
                changed |= simplify_value(argument);
            }
            changed
        }
        Operation::TaskCancel { task } => simplify_expression(task),
        _ => false,
    }
}

fn simplify_value(value: &mut AnalyzedValueExpr) -> bool {
    match value {
        AnalyzedValueExpr::Scalar(expression) => simplify_expression(expression),
        AnalyzedValueExpr::Struct(expression) => simplify_struct(expression),
        AnalyzedValueExpr::Array(expression) => simplify_array(expression),
    }
}

fn simplify_struct(expression: &mut AnalyzedStructExpr) -> bool {
    match expression {
        AnalyzedStructExpr::Local(_) => false,
        AnalyzedStructExpr::Field { base, .. } => simplify_struct(base),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            let base_changed = simplify_array(base);
            let index_changed = simplify_expression(index);
            base_changed || index_changed
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            let mut changed = false;
            for field in fields {
                changed |= simplify_value(&mut field.value);
            }
            changed
        }
        AnalyzedStructExpr::Call { arguments, .. } => {
            let mut changed = false;
            for argument in arguments {
                changed |= simplify_value(argument);
            }
            changed
        }
    }
}

fn simplify_array(expression: &mut AnalyzedArrayExpr) -> bool {
    match expression {
        AnalyzedArrayExpr::Local(_) => false,
        AnalyzedArrayExpr::Field { base, .. } => simplify_struct(base),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            let base_changed = simplify_array(base);
            let index_changed = simplify_expression(index);
            base_changed || index_changed
        }
        AnalyzedArrayExpr::Literal(elements) => {
            let mut changed = false;
            for element in elements {
                changed |= simplify_value(element);
            }
            changed
        }
        AnalyzedArrayExpr::Push { base, value } => {
            let base_changed = simplify_array(base);
            let value_changed = simplify_value(value);
            base_changed || value_changed
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            let left_changed = simplify_array(left);
            let right_changed = simplify_array(right);
            left_changed || right_changed
        }
        AnalyzedArrayExpr::Call { arguments, .. } => {
            let mut changed = false;
            for argument in arguments {
                changed |= simplify_value(argument);
            }
            changed
        }
    }
}

fn simplify_text_parts(parts: &mut [AnalyzedTextPart]) -> bool {
    let mut changed = false;
    for part in parts {
        if let AnalyzedTextPart::Score(expression) = part {
            changed |= simplify_expression(expression);
        }
    }
    changed
}

fn simplify_terminator_expression(terminator: &mut Terminator) -> bool {
    match terminator {
        Terminator::Branch { condition, .. }
        | Terminator::LoopBranch { condition, .. }
        | Terminator::WaitUntil { condition, .. } => simplify_condition(condition),
        Terminator::AwaitCall { arguments, .. } => {
            let mut changed = false;
            for argument in arguments {
                changed |= simplify_value(argument);
            }
            changed
        }
        Terminator::AwaitTask { task, .. } => simplify_expression(task),
        Terminator::ReturnValue { value } => simplify_value(value),
        Terminator::Return | Terminator::Suspend { .. } | Terminator::Jump { .. } => false,
    }
}

fn simplify_condition(condition: &mut AnalyzedCondition) -> bool {
    let AnalyzedCondition::Compare { op, left, right } = condition else {
        return false;
    };
    let mut changed = simplify_expression(left);
    changed |= simplify_expression(right);
    let folded = match (&*left, &*right) {
        (AnalyzedIntExpr::Literal(left), AnalyzedIntExpr::Literal(right)) => {
            Some(AnalyzedCondition::Bool(compare_ints(*op, *left, *right)))
        }
        _ => None,
    };
    if let Some(folded) = folded {
        *condition = folded;
        changed = true;
    }
    changed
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

fn simplify_expression(expression: &mut AnalyzedIntExpr) -> bool {
    let mut changed = match expression {
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => simplify_expression(inner),
        AnalyzedIntExpr::StructField { base, .. } => simplify_struct(base),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            let left_changed = simplify_struct(left);
            let right_changed = simplify_struct(right);
            left_changed || right_changed
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            let base_changed = simplify_array(base);
            let index_changed = simplify_expression(index);
            base_changed || index_changed
        }
        AnalyzedIntExpr::ArrayLen { base } => simplify_array(base),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            let left_changed = simplify_value(left);
            let right_changed = simplify_value(right);
            left_changed || right_changed
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            let left_changed = simplify_expression(left);
            let right_changed = simplify_expression(right);
            left_changed || right_changed
        }
        AnalyzedIntExpr::Call { arguments, .. } => {
            let mut changed = false;
            for argument in arguments {
                changed |= simplify_value(argument);
            }
            changed
        }
        _ => false,
    };
    let replacement = simplified_replacement(expression);
    if let Some(replacement) = replacement {
        *expression = replacement;
        changed = true;
    }
    changed
}

fn simplified_replacement(expression: &AnalyzedIntExpr) -> Option<AnalyzedIntExpr> {
    match expression {
        AnalyzedIntExpr::Neg(inner) => match &**inner {
            AnalyzedIntExpr::Literal(value) => Some(AnalyzedIntExpr::Literal(value.wrapping_neg())),
            AnalyzedIntExpr::Neg(double) => Some((**double).clone()),
            _ => None,
        },
        AnalyzedIntExpr::Binary { op, left, right } => simplified_binary(*op, left, right),
        AnalyzedIntExpr::Compare { op, left, right } => match (&**left, &**right) {
            (AnalyzedIntExpr::Literal(left), AnalyzedIntExpr::Literal(right)) => Some(
                AnalyzedIntExpr::Literal(i32::from(compare_ints(*op, *left, *right))),
            ),
            _ => None,
        },
        AnalyzedIntExpr::Not(inner) => match &**inner {
            AnalyzedIntExpr::Literal(value) => {
                Some(AnalyzedIntExpr::Literal(i32::from(*value == 0)))
            }
            _ => None,
        },
        AnalyzedIntExpr::And(left, right) | AnalyzedIntExpr::Or(left, right) => {
            let is_and = matches!(expression, AnalyzedIntExpr::And(_, _));
            match (&**left, &**right) {
                (AnalyzedIntExpr::Literal(left), AnalyzedIntExpr::Literal(right)) => {
                    let value = if is_and {
                        *left != 0 && *right != 0
                    } else {
                        *left != 0 || *right != 0
                    };
                    Some(AnalyzedIntExpr::Literal(i32::from(value)))
                }
                _ => None,
            }
        }
        AnalyzedIntExpr::EnumCast {
            value,
            discriminants,
        } => match &**value {
            AnalyzedIntExpr::Literal(inner) if discriminants.contains(inner) => {
                Some(AnalyzedIntExpr::Literal(*inner))
            }
            _ => None,
        },
        _ => None,
    }
}

fn simplified_binary(
    op: IntOp,
    left: &AnalyzedIntExpr,
    right: &AnalyzedIntExpr,
) -> Option<AnalyzedIntExpr> {
    if let (AnalyzedIntExpr::Literal(left), AnalyzedIntExpr::Literal(right)) = (left, right) {
        let folded = match op {
            IntOp::Add => Some(left.wrapping_add(*right)),
            IntOp::Sub => Some(left.wrapping_sub(*right)),
            IntOp::Mul => Some(left.wrapping_mul(*right)),
            IntOp::Div if *right != 0 => Some(floor_division(*left, *right)),
            IntOp::Rem if *right != 0 => Some(floor_remainder(*left, *right)),
            IntOp::Div | IntOp::Rem => None,
        }?;
        return Some(AnalyzedIntExpr::Literal(folded));
    }
    match (op, left, right) {
        (IntOp::Add, AnalyzedIntExpr::Literal(0), other)
        | (IntOp::Add | IntOp::Sub, other, AnalyzedIntExpr::Literal(0))
        | (IntOp::Mul, AnalyzedIntExpr::Literal(1), other)
        | (IntOp::Mul | IntOp::Div, other, AnalyzedIntExpr::Literal(1)) => Some(other.clone()),
        (IntOp::Mul | IntOp::Rem, AnalyzedIntExpr::Literal(0), other)
        | (IntOp::Mul, other, AnalyzedIntExpr::Literal(0))
        | (IntOp::Rem, other, AnalyzedIntExpr::Literal(1))
            if is_side_effect_free(other) =>
        {
            Some(AnalyzedIntExpr::Literal(0))
        }
        _ => None,
    }
}

fn is_side_effect_free(expression: &AnalyzedIntExpr) -> bool {
    match expression {
        AnalyzedIntExpr::Literal(_) | AnalyzedIntExpr::Local(_) => true,
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => is_side_effect_free(inner),
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            is_side_effect_free(left) && is_side_effect_free(right)
        }
        _ => false,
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

fn simplify_constant_branches(program: &mut Program) -> bool {
    let mut changed = false;
    for function in all_functions_mut(program) {
        for block in &mut function.blocks {
            let target = match &block.terminator {
                Terminator::Branch {
                    condition: AnalyzedCondition::Bool(value),
                    then_block,
                    else_block,
                } => Some(if *value { *then_block } else { *else_block }),
                _ => None,
            };
            if let Some(target) = target {
                block.terminator = Terminator::Jump { target };
                changed = true;
            }
        }
    }
    changed
}

fn simplify_redundant_branches(program: &mut Program) -> bool {
    let mut changed = false;
    for function in all_functions_mut(program) {
        if function_has_raw(function) {
            continue;
        }
        for block in &mut function.blocks {
            let target = match &block.terminator {
                Terminator::Branch {
                    then_block,
                    else_block,
                    ..
                } if then_block == else_block => Some(*then_block),
                _ => None,
            };
            if let Some(target) = target {
                block.terminator = Terminator::Jump { target };
                changed = true;
            }
        }
    }
    changed
}

fn simplify_empty_return_jumps(program: &mut Program) -> bool {
    let mut changed = false;
    for function in all_functions_mut(program) {
        if function.is_coroutine() || function_has_raw(function) {
            continue;
        }
        let mut loop_exits = BTreeSet::new();
        for block in &function.blocks {
            if let Terminator::LoopBranch { exit_block, .. } = &block.terminator {
                loop_exits.insert(*exit_block);
            }
        }
        let empty_returns: BTreeSet<usize> = function
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, block)| {
                block.operations.is_empty() && matches!(block.terminator, Terminator::Return)
            })
            .map(|(index, _)| index)
            .collect();
        for block in &mut function.blocks {
            let target = match &block.terminator {
                Terminator::Jump { target } => *target,
                _ => continue,
            };
            if empty_returns.contains(&target) && !loop_exits.contains(&target) {
                block.terminator = Terminator::Return;
                changed = true;
            }
        }
    }
    changed
}

fn thread_trivial_jumps(program: &mut Program) -> bool {
    let mut changed = false;
    for function in all_functions_mut(program) {
        changed |= thread_function_jumps(function);
    }
    changed
}

fn thread_function_jumps(function: &mut Function) -> bool {
    if function.blocks.len() <= 1 || function_has_raw(function) {
        return false;
    }
    // Loop-exit and suspend targets own generated entry wrappers in the
    // backend, so they keep their own block function.
    let mut protected = BTreeSet::new();
    for block in &function.blocks {
        match &block.terminator {
            Terminator::LoopBranch { exit_block, .. } => {
                protected.insert(*exit_block);
            }
            Terminator::Suspend { next, .. }
            | Terminator::WaitUntil { next, .. }
            | Terminator::AwaitCall { next, .. }
            | Terminator::AwaitTask { next, .. } => {
                protected.insert(*next);
            }
            _ => {}
        }
    }
    let mut redirects = BTreeMap::new();
    for (index, block) in function.blocks.iter().enumerate() {
        if index == 0 || protected.contains(&index) || !block.operations.is_empty() {
            continue;
        }
        let Terminator::Jump { target } = block.terminator else {
            continue;
        };
        if target == index {
            continue;
        }
        let mut seen = BTreeSet::new();
        seen.insert(index);
        let mut current = target;
        loop {
            if current >= function.blocks.len() || !seen.insert(current) {
                break;
            }
            let Some(next_block) = function.blocks.get(current) else {
                break;
            };
            let next_is_trivial =
                current != 0 && !protected.contains(&current) && next_block.operations.is_empty();
            match &next_block.terminator {
                Terminator::Jump {
                    target: next_target,
                } if next_is_trivial => {
                    if *next_target == current {
                        break;
                    }
                    current = *next_target;
                }
                _ => {
                    if current != index {
                        redirects.insert(index, current);
                    }
                    break;
                }
            }
        }
    }
    if redirects.is_empty() {
        return false;
    }
    let mut changed = false;
    for block in &mut function.blocks {
        changed |= rewrite_terminator_targets(&mut block.terminator, &redirects);
    }
    changed
}

fn rewrite_terminator_targets(
    terminator: &mut Terminator,
    redirects: &BTreeMap<usize, usize>,
) -> bool {
    let mut changed = false;
    let mut replace = |target: &mut usize| {
        if let Some(new_target) = redirects.get(target)
            && *target != *new_target
        {
            *target = *new_target;
            changed = true;
        }
    };
    match terminator {
        Terminator::Suspend { next, .. }
        | Terminator::WaitUntil { next, .. }
        | Terminator::AwaitCall { next, .. }
        | Terminator::AwaitTask { next, .. } => replace(next),
        Terminator::Jump { target } => replace(target),
        Terminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            replace(then_block);
            replace(else_block);
        }
        Terminator::LoopBranch {
            body_block,
            exit_block,
            ..
        } => {
            replace(body_block);
            replace(exit_block);
        }
        Terminator::Return | Terminator::ReturnValue { .. } => {}
    }
    changed
}

fn prune_unreachable_blocks(program: &mut Program) -> bool {
    let mut changed = false;
    for function in all_functions_mut(program) {
        changed |= prune_function_blocks(function);
    }
    changed
}

fn prune_function_blocks(function: &mut Function) -> bool {
    if function.blocks.is_empty() {
        return false;
    }
    let mut reachable = BTreeSet::new();
    let mut queue = VecDeque::new();
    reachable.insert(0);
    queue.push_back(0);
    while let Some(index) = queue.pop_front() {
        let Some(block) = function.blocks.get(index) else {
            continue;
        };
        for target in terminator_targets(&block.terminator) {
            if target < function.blocks.len() && reachable.insert(target) {
                queue.push_back(target);
            }
        }
    }
    if reachable.len() == function.blocks.len() {
        return false;
    }
    let order: Vec<usize> = reachable.into_iter().collect();
    let remap: BTreeMap<usize, usize> = order
        .iter()
        .enumerate()
        .map(|(new_index, old_index)| (*old_index, new_index))
        .collect();
    let Some(mut blocks) = order
        .iter()
        .map(|old_index| function.blocks.get(*old_index).cloned())
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    for block in &mut blocks {
        remap_terminator_targets(&mut block.terminator, &remap);
    }
    function.blocks = blocks;
    true
}

fn terminator_targets(terminator: &Terminator) -> Vec<usize> {
    match terminator {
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
    }
}

fn remap_terminator_targets(terminator: &mut Terminator, remap: &BTreeMap<usize, usize>) {
    match terminator {
        Terminator::Suspend { next, .. }
        | Terminator::WaitUntil { next, .. }
        | Terminator::AwaitCall { next, .. }
        | Terminator::AwaitTask { next, .. } => *next = remap_target(remap, *next),
        Terminator::Jump { target } => *target = remap_target(remap, *target),
        Terminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            *then_block = remap_target(remap, *then_block);
            *else_block = remap_target(remap, *else_block);
        }
        Terminator::LoopBranch {
            body_block,
            exit_block,
            ..
        } => {
            *body_block = remap_target(remap, *body_block);
            *exit_block = remap_target(remap, *exit_block);
        }
        Terminator::Return | Terminator::ReturnValue { .. } => {}
    }
}

fn remap_target(remap: &BTreeMap<usize, usize>, target: usize) -> usize {
    remap.get(&target).copied().unwrap_or(target)
}

fn remove_dead_local_writes(program: &mut Program) -> bool {
    let mut changed = false;
    for function in all_functions_mut(program) {
        if function_has_raw(function) {
            // Raw commands can observe generated local score holders.
            continue;
        }
        let reads = local_read_slots(function);
        for block in &mut function.blocks {
            let before = block.operations.len();
            block.operations.retain(|operation| {
                !matches!(
                    operation,
                    Operation::Let { slot, .. } | Operation::Assign { slot, .. }
                        if !reads.contains(slot)
                )
            });
            changed |= block.operations.len() != before;
        }
    }
    changed
}

fn merge_unconditional_jumps(program: &mut Program) -> bool {
    let mut changed = false;
    for function in all_functions_mut(program) {
        if function_has_raw(function) {
            // Merging changes generated block function boundaries, which raw
            // return commands can observe.
            continue;
        }
        changed |= merge_function_jumps(function);
    }
    changed
}

fn merge_function_jumps(function: &mut Function) -> bool {
    let mut predecessors = vec![0_usize; function.blocks.len()];
    for block in &function.blocks {
        for target in terminator_targets(&block.terminator) {
            if let Some(count) = predecessors.get_mut(target) {
                *count += 1;
            }
        }
    }
    let mut merge = None;
    for (index, block) in function.blocks.iter().enumerate() {
        if let Terminator::Jump { target } = &block.terminator {
            // The backend anchors loop-exit claim guards at the exit block
            // entry, so an exit target must keep its own generated function.
            // Suspension resume blocks are referenced by saved state and must
            // keep their block index as well.
            let target_is_protected =
                function
                    .blocks
                    .iter()
                    .any(|candidate| match &candidate.terminator {
                        Terminator::LoopBranch { exit_block, .. } if exit_block == target => true,
                        Terminator::Suspend { next, .. }
                        | Terminator::WaitUntil { next, .. }
                        | Terminator::AwaitCall { next, .. }
                        | Terminator::AwaitTask { next, .. } => next == target,
                        _ => false,
                    });
            if *target != index
                && *target != 0
                && !target_is_protected
                && predecessors.get(*target).is_some_and(|count| *count == 1)
            {
                merge = Some((index, *target));
                break;
            }
        }
    }
    let Some((from, to)) = merge else {
        return false;
    };
    let Some(target_block) = function.blocks.get(to).cloned() else {
        return false;
    };
    let Some(source_block) = function.blocks.get_mut(from) else {
        return false;
    };
    source_block.operations.extend(target_block.operations);
    source_block.terminator = target_block.terminator;
    function.blocks.remove(to);
    for block in &mut function.blocks {
        remove_block_target(&mut block.terminator, to);
    }
    true
}

const fn remove_block_target(terminator: &mut Terminator, removed: usize) {
    match terminator {
        Terminator::Suspend { next, .. }
        | Terminator::WaitUntil { next, .. }
        | Terminator::AwaitCall { next, .. }
        | Terminator::AwaitTask { next, .. } => shift_target(next, removed),
        Terminator::Jump { target } => shift_target(target, removed),
        Terminator::Branch {
            then_block,
            else_block,
            ..
        } => {
            shift_target(then_block, removed);
            shift_target(else_block, removed);
        }
        Terminator::LoopBranch {
            body_block,
            exit_block,
            ..
        } => {
            shift_target(body_block, removed);
            shift_target(exit_block, removed);
        }
        Terminator::Return | Terminator::ReturnValue { .. } => {}
    }
}

const fn shift_target(target: &mut usize, removed: usize) {
    if *target > removed {
        *target -= 1;
    }
}

fn local_read_slots(function: &Function) -> BTreeSet<u32> {
    let mut reads = BTreeSet::new();
    for block in &function.blocks {
        for operation in &block.operations {
            match operation {
                Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
                    collect_text_reads(parts, &mut reads);
                }
                Operation::SetLocationScore { value, .. }
                | Operation::SetEntityScore { value, .. }
                | Operation::SetGlobalScore { value, .. }
                | Operation::Let { value, .. }
                | Operation::Assign { value, .. } => collect_expression_reads(value, &mut reads),
                Operation::LetValue { value, .. }
                | Operation::AssignValue { value, .. }
                | Operation::SetField { value, .. } => collect_value_reads(value, &mut reads),
                Operation::SetIndex { index, value, .. } => {
                    collect_expression_reads(index, &mut reads);
                    collect_value_reads(value, &mut reads);
                }
                Operation::Call { arguments, .. } | Operation::Spawn { arguments, .. } => {
                    for argument in arguments {
                        collect_value_reads(argument, &mut reads);
                    }
                }
                Operation::TaskCancel { task } => collect_expression_reads(task, &mut reads),
                _ => {}
            }
        }
        match &block.terminator {
            Terminator::Branch { condition, .. }
            | Terminator::LoopBranch { condition, .. }
            | Terminator::WaitUntil { condition, .. } => {
                collect_condition_reads(condition, &mut reads);
            }
            Terminator::AwaitCall { arguments, .. } => {
                for argument in arguments {
                    collect_value_reads(argument, &mut reads);
                }
            }
            Terminator::AwaitTask { task, .. } => collect_expression_reads(task, &mut reads),
            Terminator::ReturnValue { value } => {
                collect_value_reads(value, &mut reads);
            }
            Terminator::Return | Terminator::Suspend { .. } | Terminator::Jump { .. } => {}
        }
        if let Terminator::LoopBranch {
            remaining_slot,
            exit_slot,
            ..
        } = &block.terminator
        {
            reads.insert(*remaining_slot);
            reads.insert(*exit_slot);
        }
    }
    reads
}

fn collect_text_reads(parts: &[AnalyzedTextPart], reads: &mut BTreeSet<u32>) {
    for part in parts {
        if let AnalyzedTextPart::Score(expression) = part {
            collect_expression_reads(expression, reads);
        }
    }
}

fn collect_condition_reads(condition: &AnalyzedCondition, reads: &mut BTreeSet<u32>) {
    if let AnalyzedCondition::Compare { left, right, .. } = condition {
        collect_expression_reads(left, reads);
        collect_expression_reads(right, reads);
    }
}

fn collect_expression_reads(expression: &AnalyzedIntExpr, reads: &mut BTreeSet<u32>) {
    match expression {
        AnalyzedIntExpr::Local(slot) => {
            reads.insert(*slot);
        }
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => {
            collect_expression_reads(inner, reads);
        }
        AnalyzedIntExpr::StructField { base, .. } => collect_struct_reads(base, reads),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            collect_struct_reads(left, reads);
            collect_struct_reads(right, reads);
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            collect_array_reads(base, reads);
            collect_expression_reads(index, reads);
        }
        AnalyzedIntExpr::ArrayLen { base } => collect_array_reads(base, reads),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            collect_value_reads(left, reads);
            collect_value_reads(right, reads);
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            collect_expression_reads(left, reads);
            collect_expression_reads(right, reads);
        }
        AnalyzedIntExpr::Call { arguments, .. } => {
            for argument in arguments {
                collect_value_reads(argument, reads);
            }
        }
        _ => {}
    }
}

fn collect_value_reads(value: &AnalyzedValueExpr, reads: &mut BTreeSet<u32>) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => collect_expression_reads(expression, reads),
        AnalyzedValueExpr::Struct(expression) => collect_struct_reads(expression, reads),
        AnalyzedValueExpr::Array(expression) => collect_array_reads(expression, reads),
    }
}

fn collect_struct_reads(expression: &AnalyzedStructExpr, reads: &mut BTreeSet<u32>) {
    match expression {
        AnalyzedStructExpr::Local(slot) => {
            reads.insert(*slot);
        }
        AnalyzedStructExpr::Field { base, .. } => collect_struct_reads(base, reads),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            collect_array_reads(base, reads);
            collect_expression_reads(index, reads);
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                collect_value_reads(&field.value, reads);
            }
        }
        AnalyzedStructExpr::Call { arguments, .. } => {
            for argument in arguments {
                collect_value_reads(argument, reads);
            }
        }
    }
}

fn collect_array_reads(expression: &AnalyzedArrayExpr, reads: &mut BTreeSet<u32>) {
    match expression {
        AnalyzedArrayExpr::Local(slot) => {
            reads.insert(*slot);
        }
        AnalyzedArrayExpr::Field { base, .. } => collect_struct_reads(base, reads),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            collect_array_reads(base, reads);
            collect_expression_reads(index, reads);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                collect_value_reads(element, reads);
            }
        }
        AnalyzedArrayExpr::Push { base, value } => {
            collect_array_reads(base, reads);
            collect_value_reads(value, reads);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            collect_array_reads(left, reads);
            collect_array_reads(right, reads);
        }
        AnalyzedArrayExpr::Call { arguments, .. } => {
            for argument in arguments {
                collect_value_reads(argument, reads);
            }
        }
    }
}

/// Returns whether any raw command in the program may invoke a function.
///
/// Any raw command containing a `function` token is treated as an opaque call
/// because such calls can target generated private functions in another
/// namespace.
#[must_use]
pub fn has_opaque_function_calls(program: &Program) -> bool {
    program
        .functions
        .iter()
        .chain(program.hooks.iter().map(|hook| &hook.function))
        .any(function_has_function_command)
}

fn function_has_function_command(function: &Function) -> bool {
    function.blocks.iter().any(|block| {
        block.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Raw { command }
                    if command.split_whitespace().any(|token| token == "function")
            )
        })
    })
}

fn function_has_raw(function: &Function) -> bool {
    function.blocks.iter().any(|block| {
        block
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::Raw { .. } | Operation::Proc { .. }))
    })
}

fn function_has_task_control(function: &Function) -> bool {
    function.blocks.iter().any(|block| {
        matches!(
            block.terminator,
            Terminator::Suspend { .. }
                | Terminator::WaitUntil { .. }
                | Terminator::AwaitCall { .. }
                | Terminator::AwaitTask { .. }
        ) || block
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::Spawn { .. }))
    })
}

fn type_contains_task(ty: &CheckedType) -> bool {
    match ty {
        CheckedType::Task(_) => true,
        CheckedType::Array(inner) => type_contains_task(inner),
        CheckedType::Int | CheckedType::Bool | CheckedType::Enum(_) | CheckedType::Struct(_) => {
            false
        }
    }
}

fn function_uses_tasks(function: &Function) -> bool {
    function.local_types.iter().any(type_contains_task)
        || function.parameter_types.iter().any(type_contains_task)
        || function
            .return_type
            .as_ref()
            .is_some_and(type_contains_task)
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Scope {
    Function(usize),
    Hook(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ReferenceKind {
    StatementCall,
    ScalarCall,
    StructCall,
    ArrayCall,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Container {
    Operation(usize),
    Terminator,
}

#[derive(Clone, Debug)]
struct CallSite {
    block: usize,
    container: Container,
    arguments: Vec<AnalyzedValueExpr>,
}

#[derive(Clone, Debug)]
struct FunctionReference {
    callee: String,
    kind: ReferenceKind,
    scope: Scope,
    site: Option<CallSite>,
}

#[derive(Clone)]
struct InlineCandidate {
    target_index: usize,
    target_name: String,
    kind: ReferenceKind,
    scope: Scope,
    site: CallSite,
}

fn collect_references(program: &Program) -> Vec<FunctionReference> {
    let mut references = Vec::new();
    for (index, function) in program.functions.iter().enumerate() {
        collect_function_references(function, Scope::Function(index), &mut references);
    }
    for (index, hook) in program.hooks.iter().enumerate() {
        collect_function_references(&hook.function, Scope::Hook(index), &mut references);
    }
    references
}

fn collect_function_references(
    function: &Function,
    scope: Scope,
    references: &mut Vec<FunctionReference>,
) {
    for (block_index, block) in function.blocks.iter().enumerate() {
        for (operation_index, operation) in block.operations.iter().enumerate() {
            collect_operation_references(
                operation,
                scope,
                block_index,
                Container::Operation(operation_index),
                references,
            );
        }
        let container = Container::Terminator;
        match &block.terminator {
            Terminator::Branch { condition, .. }
            | Terminator::LoopBranch { condition, .. }
            | Terminator::WaitUntil { condition, .. } => {
                collect_condition_references(condition, scope, block_index, container, references);
            }
            Terminator::AwaitCall {
                function,
                arguments,
                ..
            } => {
                references.push(FunctionReference {
                    callee: function.clone(),
                    kind: ReferenceKind::Other,
                    scope,
                    site: None,
                });
                for argument in arguments {
                    collect_value_references(argument, scope, block_index, container, references);
                }
            }
            Terminator::AwaitTask { task, .. } => {
                collect_expression_references(task, scope, block_index, container, references);
            }
            Terminator::ReturnValue { value } => {
                collect_value_references(value, scope, block_index, container, references);
            }
            Terminator::Return | Terminator::Suspend { .. } | Terminator::Jump { .. } => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_operation_references(
    operation: &Operation,
    scope: Scope,
    block: usize,
    container: Container,
    references: &mut Vec<FunctionReference>,
) {
    match operation {
        Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
            collect_text_references(parts, scope, block, container, references);
        }
        Operation::SetLocationScore { value, .. }
        | Operation::SetEntityScore { value, .. }
        | Operation::SetGlobalScore { value, .. }
        | Operation::Let { value, .. }
        | Operation::Assign { value, .. } => {
            collect_expression_references(value, scope, block, container, references);
        }
        Operation::LetValue { value, .. }
        | Operation::AssignValue { value, .. }
        | Operation::SetField { value, .. } => {
            collect_value_references(value, scope, block, container, references);
        }
        Operation::SetIndex { index, value, .. } => {
            collect_expression_references(index, scope, block, container, references);
            collect_value_references(value, scope, block, container, references);
        }
        Operation::ExecuteAtNearestBlock { function, .. }
        | Operation::ExecuteAtEachBlock { function, .. }
        | Operation::ExecuteAtTargetBlock { function, .. }
        | Operation::ExecuteBlock { function, .. }
        | Operation::ExecuteMatrix { function, .. } => {
            references.push(FunctionReference {
                callee: function.clone(),
                kind: ReferenceKind::Other,
                scope,
                site: None,
            });
        }
        Operation::Call {
            function,
            arguments,
            ..
        } => {
            references.push(FunctionReference {
                callee: function.clone(),
                kind: ReferenceKind::StatementCall,
                scope,
                site: Some(CallSite {
                    block,
                    container,
                    arguments: arguments.clone(),
                }),
            });
            for argument in arguments {
                collect_value_references(argument, scope, block, container, references);
            }
        }
        Operation::Spawn {
            function,
            arguments,
            ..
        } => {
            references.push(FunctionReference {
                callee: function.clone(),
                kind: ReferenceKind::Other,
                scope,
                site: None,
            });
            for argument in arguments {
                collect_value_references(argument, scope, block, container, references);
            }
        }
        Operation::TaskCancel { task } => {
            collect_expression_references(task, scope, block, container, references);
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_expression_references(
    expression: &AnalyzedIntExpr,
    scope: Scope,
    block: usize,
    container: Container,
    references: &mut Vec<FunctionReference>,
) {
    match expression {
        AnalyzedIntExpr::Call {
            function,
            arguments,
            ..
        } => {
            references.push(FunctionReference {
                callee: function.clone(),
                kind: ReferenceKind::ScalarCall,
                scope,
                site: Some(CallSite {
                    block,
                    container,
                    arguments: arguments.clone(),
                }),
            });
            for argument in arguments {
                collect_value_references(argument, scope, block, container, references);
            }
        }
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => {
            collect_expression_references(inner, scope, block, container, references);
        }
        AnalyzedIntExpr::StructField { base, .. } => {
            collect_struct_references(base, scope, block, container, references);
        }
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            collect_struct_references(left, scope, block, container, references);
            collect_struct_references(right, scope, block, container, references);
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            collect_array_references(base, scope, block, container, references);
            collect_expression_references(index, scope, block, container, references);
        }
        AnalyzedIntExpr::ArrayLen { base } => {
            collect_array_references(base, scope, block, container, references);
        }
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            collect_value_references(left, scope, block, container, references);
            collect_value_references(right, scope, block, container, references);
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            collect_expression_references(left, scope, block, container, references);
            collect_expression_references(right, scope, block, container, references);
        }
        _ => {}
    }
}

fn collect_value_references(
    value: &AnalyzedValueExpr,
    scope: Scope,
    block: usize,
    container: Container,
    references: &mut Vec<FunctionReference>,
) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => {
            collect_expression_references(expression, scope, block, container, references);
        }
        AnalyzedValueExpr::Struct(expression) => {
            collect_struct_references(expression, scope, block, container, references);
        }
        AnalyzedValueExpr::Array(expression) => {
            collect_array_references(expression, scope, block, container, references);
        }
    }
}

fn collect_struct_references(
    expression: &AnalyzedStructExpr,
    scope: Scope,
    block: usize,
    container: Container,
    references: &mut Vec<FunctionReference>,
) {
    match expression {
        AnalyzedStructExpr::Local(_) => {}
        AnalyzedStructExpr::Field { base, .. } => {
            collect_struct_references(base, scope, block, container, references);
        }
        AnalyzedStructExpr::ArrayElement { base, index } => {
            collect_array_references(base, scope, block, container, references);
            collect_expression_references(index, scope, block, container, references);
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                collect_value_references(&field.value, scope, block, container, references);
            }
        }
        AnalyzedStructExpr::Call {
            function,
            arguments,
            ..
        } => {
            references.push(FunctionReference {
                callee: function.clone(),
                kind: ReferenceKind::StructCall,
                scope,
                site: Some(CallSite {
                    block,
                    container,
                    arguments: arguments.clone(),
                }),
            });
            for argument in arguments {
                collect_value_references(argument, scope, block, container, references);
            }
        }
    }
}

fn collect_array_references(
    expression: &AnalyzedArrayExpr,
    scope: Scope,
    block: usize,
    container: Container,
    references: &mut Vec<FunctionReference>,
) {
    match expression {
        AnalyzedArrayExpr::Local(_) => {}
        AnalyzedArrayExpr::Field { base, .. } => {
            collect_struct_references(base, scope, block, container, references);
        }
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            collect_array_references(base, scope, block, container, references);
            collect_expression_references(index, scope, block, container, references);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                collect_value_references(element, scope, block, container, references);
            }
        }
        AnalyzedArrayExpr::Push { base, value } => {
            collect_array_references(base, scope, block, container, references);
            collect_value_references(value, scope, block, container, references);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            collect_array_references(left, scope, block, container, references);
            collect_array_references(right, scope, block, container, references);
        }
        AnalyzedArrayExpr::Call {
            function,
            arguments,
            ..
        } => {
            references.push(FunctionReference {
                callee: function.clone(),
                kind: ReferenceKind::ArrayCall,
                scope,
                site: Some(CallSite {
                    block,
                    container,
                    arguments: arguments.clone(),
                }),
            });
            for argument in arguments {
                collect_value_references(argument, scope, block, container, references);
            }
        }
    }
}

fn collect_condition_references(
    condition: &AnalyzedCondition,
    scope: Scope,
    block: usize,
    container: Container,
    references: &mut Vec<FunctionReference>,
) {
    if let AnalyzedCondition::Compare { left, right, .. } = condition {
        collect_expression_references(left, scope, block, container, references);
        collect_expression_references(right, scope, block, container, references);
    }
}

fn collect_text_references(
    parts: &[AnalyzedTextPart],
    scope: Scope,
    block: usize,
    container: Container,
    references: &mut Vec<FunctionReference>,
) {
    for part in parts {
        if let AnalyzedTextPart::Score(expression) = part {
            collect_expression_references(expression, scope, block, container, references);
        }
    }
}

fn prune_unreachable_functions(program: &mut Program) -> bool {
    let references = collect_references(program);
    let mut callees_by_scope: BTreeMap<Scope, BTreeSet<String>> = BTreeMap::new();
    for reference in &references {
        callees_by_scope
            .entry(reference.scope)
            .or_default()
            .insert(reference.callee.clone());
    }
    let mut reachable = BTreeSet::new();
    let mut queue = VecDeque::new();
    for function in &program.functions {
        if (function.name == "main" || function.public) && reachable.insert(function.name.clone()) {
            queue.push_back(function.name.clone());
        }
    }
    for index in 0..program.hooks.len() {
        if let Some(callees) = callees_by_scope.get(&Scope::Hook(index)) {
            for callee in callees {
                if reachable.insert(callee.clone()) {
                    queue.push_back(callee.clone());
                }
            }
        }
    }
    while let Some(name) = queue.pop_front() {
        let Some(index) = program
            .functions
            .iter()
            .position(|function| function.name == name)
        else {
            continue;
        };
        if let Some(callees) = callees_by_scope.get(&Scope::Function(index)) {
            for callee in callees {
                if reachable.insert(callee.clone()) {
                    queue.push_back(callee.clone());
                }
            }
        }
    }
    let before = program.functions.len();
    program
        .functions
        .retain(|function| reachable.contains(&function.name));
    program.functions.len() != before
}

fn cyclic_functions(program: &Program, references: &[FunctionReference]) -> BTreeSet<String> {
    let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for reference in references {
        let Scope::Function(index) = reference.scope else {
            continue;
        };
        let Some(caller) = program.functions.get(index) else {
            continue;
        };
        edges
            .entry(caller.name.clone())
            .or_default()
            .insert(reference.callee.clone());
    }
    let mut cyclic = BTreeSet::new();
    for function in &program.functions {
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        if let Some(callees) = edges.get(&function.name) {
            queue.extend(callees.iter().cloned());
        }
        while let Some(callee) = queue.pop_front() {
            if callee == function.name {
                cyclic.insert(function.name.clone());
                break;
            }
            if !visited.insert(callee.clone()) {
                continue;
            }
            if let Some(callees) = edges.get(&callee) {
                queue.extend(callees.iter().cloned());
            }
        }
    }
    cyclic
}

fn find_inline_candidate(program: &Program, refused: &BTreeSet<String>) -> Option<InlineCandidate> {
    find_inline_candidate_with(program, refused, false, |_| true)
}

fn find_inline_candidate_with<F>(
    program: &Program,
    refused: &BTreeSet<String>,
    allow_raw: bool,
    eligible: F,
) -> Option<InlineCandidate>
where
    F: Fn(&Function) -> bool,
{
    let references = collect_references(program);
    let cyclic = cyclic_functions(program, &references);
    for (target_index, target) in program.functions.iter().enumerate() {
        if target.public
            || target.name == "main"
            || target.is_coroutine()
            || function_has_task_control(target)
            || function_uses_tasks(target)
            || cyclic.contains(&target.name)
            || (!allow_raw && function_has_raw(target))
            || refused.contains(&target.name)
            || !eligible(target)
        {
            continue;
        }
        let mut matching = references
            .iter()
            .filter(|reference| reference.callee == target.name);
        let Some(reference) = matching.next() else {
            continue;
        };
        if matching.next().is_some() {
            continue;
        }
        let supported = match reference.kind {
            ReferenceKind::StatementCall => target.return_type.is_none(),
            ReferenceKind::ScalarCall => target.has_scalar_return(),
            ReferenceKind::StructCall => matches!(target.return_type, Some(CheckedType::Struct(_))),
            ReferenceKind::ArrayCall => matches!(target.return_type, Some(CheckedType::Array(_))),
            ReferenceKind::Other => false,
        };
        if !supported || reference.scope == Scope::Function(target_index) {
            continue;
        }
        let Some(site) = &reference.site else {
            continue;
        };
        let Ok(parameter_count) = usize::try_from(target.parameter_count) else {
            continue;
        };
        if parameter_count != site.arguments.len()
            || target.parameter_count > target.local_count
            || target.parameter_types.len() != parameter_count
        {
            continue;
        }
        return Some(InlineCandidate {
            target_index,
            target_name: target.name.clone(),
            kind: reference.kind,
            scope: reference.scope,
            site: site.clone(),
        });
    }
    None
}

fn inline_candidate(program: &mut Program, candidate: &InlineCandidate) -> bool {
    let Some(callee) = program.functions.get(candidate.target_index).cloned() else {
        return false;
    };
    if callee.name != candidate.target_name {
        return false;
    }
    let inlined = match candidate.scope {
        Scope::Function(index) => {
            let Some(owner) = program.functions.get_mut(index) else {
                return false;
            };
            let mut updated = owner.clone();
            if !inline_into(&mut updated, &callee, candidate) {
                return false;
            }
            *owner = updated;
            true
        }
        Scope::Hook(index) => {
            let Some(hook) = program.hooks.get_mut(index) else {
                return false;
            };
            let mut updated = hook.function.clone();
            if !inline_into(&mut updated, &callee, candidate) {
                return false;
            }
            hook.function = updated;
            true
        }
    };
    if !inlined {
        return false;
    }
    program
        .functions
        .retain(|function| function.name != candidate.target_name);
    true
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum InlineResult {
    Scalar,
    Struct,
    Array,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ResultTarget {
    Scalar(u32),
    Struct(u32),
    Array(u32),
}

#[derive(Clone, Debug)]
enum CallReplacement {
    Scalar(AnalyzedIntExpr),
    Struct(u32),
    Array(u32),
}

#[allow(clippy::similar_names, clippy::too_many_lines)]
fn inline_into(caller: &mut Function, callee: &Function, candidate: &InlineCandidate) -> bool {
    if callee.blocks.is_empty() || callee.name == caller.name {
        return false;
    }
    let Ok(parameter_count) = usize::try_from(callee.parameter_count) else {
        return false;
    };
    if parameter_count != candidate.site.arguments.len()
        || callee.parameter_count > callee.local_count
        || callee.parameter_types.len() != parameter_count
    {
        return false;
    }
    for (ty, argument) in callee.parameter_types.iter().zip(&candidate.site.arguments) {
        let valid = match (ty, argument) {
            (ty, AnalyzedValueExpr::Scalar(_)) if ty.is_scalar() => true,
            (CheckedType::Struct(_), AnalyzedValueExpr::Struct(_))
            | (CheckedType::Array(_), AnalyzedValueExpr::Array(_)) => true,
            _ => false,
        };
        if !valid {
            return false;
        }
    }
    let result_kind = match candidate.kind {
        ReferenceKind::StatementCall => None,
        ReferenceKind::ScalarCall => Some(InlineResult::Scalar),
        ReferenceKind::StructCall => Some(InlineResult::Struct),
        ReferenceKind::ArrayCall => Some(InlineResult::Array),
        ReferenceKind::Other => return false,
    };
    let return_matches = match (result_kind, &callee.return_type) {
        (Some(InlineResult::Scalar), Some(ty)) => ty.is_scalar(),
        (None, None)
        | (Some(InlineResult::Struct), Some(CheckedType::Struct(_)))
        | (Some(InlineResult::Array), Some(CheckedType::Array(_))) => true,
        _ => false,
    };
    if !return_matches {
        return false;
    }
    let extra_locals = u32::from(result_kind.is_some());
    let Some(local_extra) = callee.local_count.checked_add(extra_locals) else {
        return false;
    };
    let Some(new_local_count) = caller.local_count.checked_add(local_extra) else {
        return false;
    };
    let mut new_local_types = caller.local_types.clone();
    let caller_locals = usize::try_from(caller.local_count).unwrap_or(usize::MAX);
    new_local_types.resize(caller_locals, CheckedType::Int);
    for index in 0..usize::try_from(callee.local_count).unwrap_or(0) {
        new_local_types.push(
            callee
                .local_types
                .get(index)
                .cloned()
                .unwrap_or(CheckedType::Int),
        );
    }
    if result_kind.is_some() {
        new_local_types.push(callee.return_type.clone().unwrap_or(CheckedType::Int));
    }
    let Some(new_anchor_count) = caller.anchor_count.checked_add(callee.anchor_count) else {
        return false;
    };
    let Some(original_block) = caller.blocks.get(candidate.site.block).cloned() else {
        return false;
    };
    let local_base = caller.local_count;
    let anchor_base = caller.anchor_count;
    let result_target = result_kind
        .zip(result_kind.map(|_| local_base + callee.local_count))
        .map(|(kind, slot)| match kind {
            InlineResult::Scalar => ResultTarget::Scalar(slot),
            InlineResult::Struct => ResultTarget::Struct(slot),
            InlineResult::Array => ResultTarget::Array(slot),
        });
    let continuation_index = caller.blocks.len();
    let Some(clone_base) = continuation_index.checked_add(1) else {
        return false;
    };
    if clone_base.checked_add(callee.blocks.len()).is_none() {
        return false;
    }
    let mut parameters = Vec::with_capacity(parameter_count);
    for (index, (ty, argument)) in callee
        .parameter_types
        .iter()
        .zip(&candidate.site.arguments)
        .enumerate()
    {
        let Ok(offset) = u32::try_from(index) else {
            return false;
        };
        let slot = local_base + offset;
        parameters.push(if ty.is_scalar() {
            let AnalyzedValueExpr::Scalar(value) = argument else {
                return false;
            };
            Operation::Let {
                slot,
                value: value.clone(),
            }
        } else {
            Operation::LetValue {
                slot,
                value: argument.clone(),
            }
        });
    }
    // The call site becomes a jump to the cloned callee, and the rest of the
    // original block moves to a continuation so callee returns can rejoin it.
    let (mut prefix_operations, mut continuation_operations) =
        match (candidate.kind, candidate.site.container) {
            (ReferenceKind::StatementCall, Container::Operation(index)) => {
                let Some(operation) = original_block.operations.get(index) else {
                    return false;
                };
                let Operation::Call { function, .. } = operation else {
                    return false;
                };
                if function != &callee.name {
                    return false;
                }
                (
                    original_block.operations[..index].to_vec(),
                    original_block.operations[index + 1..].to_vec(),
                )
            }
            (
                ReferenceKind::ScalarCall | ReferenceKind::StructCall | ReferenceKind::ArrayCall,
                Container::Operation(index),
            ) => {
                if index >= original_block.operations.len() {
                    return false;
                }
                (
                    original_block.operations[..index].to_vec(),
                    original_block.operations[index..].to_vec(),
                )
            }
            (
                ReferenceKind::ScalarCall | ReferenceKind::StructCall | ReferenceKind::ArrayCall,
                Container::Terminator,
            ) => (original_block.operations.clone(), Vec::new()),
            _ => return false,
        };
    let mut continuation_terminator = original_block.terminator;
    if let Some(result) = result_target {
        let replacement = match result {
            ResultTarget::Scalar(slot) => CallReplacement::Scalar(AnalyzedIntExpr::Local(slot)),
            ResultTarget::Struct(slot) => CallReplacement::Struct(slot),
            ResultTarget::Array(slot) => CallReplacement::Array(slot),
        };
        let replaced = match candidate.site.container {
            Container::Operation(_) => continuation_operations.first_mut().map_or(0, |operation| {
                replace_operation_call(operation, &callee.name, &replacement)
            }),
            Container::Terminator => {
                replace_terminator_call(&mut continuation_terminator, &callee.name, &replacement)
            }
        };
        if replaced != 1 {
            return false;
        }
    }
    prefix_operations.extend(parameters);
    let prefix = Block {
        operations: prefix_operations,
        terminator: Terminator::Jump { target: clone_base },
    };
    let continuation = Block {
        operations: continuation_operations,
        terminator: continuation_terminator,
    };
    let Some(cloned_blocks) = clone_callee_blocks(
        callee,
        local_base,
        anchor_base,
        clone_base,
        continuation_index,
        result_target,
    ) else {
        return false;
    };
    caller.blocks[candidate.site.block] = prefix;
    caller.blocks.push(continuation);
    caller.blocks.extend(cloned_blocks);
    caller.local_count = new_local_count;
    caller.local_types = new_local_types;
    caller.anchor_count = new_anchor_count;
    true
}

fn clone_callee_blocks(
    callee: &Function,
    local_base: u32,
    anchor_base: u32,
    clone_base: usize,
    continuation: usize,
    result_target: Option<ResultTarget>,
) -> Option<Vec<Block>> {
    let mut blocks = Vec::with_capacity(callee.blocks.len());
    for block in &callee.blocks {
        let mut block = block.clone();
        for operation in &mut block.operations {
            remap_operation(operation, local_base, anchor_base);
        }
        remap_terminator_locals(&mut block.terminator, local_base);
        let terminator = std::mem::take(&mut block.terminator);
        // Returns route to the caller continuation; internal targets stay
        // within the contiguous clone range.
        block.terminator = match terminator {
            Terminator::Return => Terminator::Jump {
                target: continuation,
            },
            Terminator::ReturnValue { value } => {
                match (result_target, value) {
                    (Some(ResultTarget::Scalar(slot)), AnalyzedValueExpr::Scalar(value)) => {
                        block.operations.push(Operation::Assign { slot, value });
                    }
                    (Some(ResultTarget::Struct(slot)), value @ AnalyzedValueExpr::Struct(_))
                    | (Some(ResultTarget::Array(slot)), value @ AnalyzedValueExpr::Array(_)) => {
                        block
                            .operations
                            .push(Operation::AssignValue { slot, value });
                    }
                    _ => return None,
                }
                Terminator::Jump {
                    target: continuation,
                }
            }
            Terminator::Suspend { .. }
            | Terminator::WaitUntil { .. }
            | Terminator::AwaitCall { .. }
            | Terminator::AwaitTask { .. } => return None,
            Terminator::Jump { target } => Terminator::Jump {
                target: clone_base.checked_add(target)?,
            },
            Terminator::Branch {
                condition,
                then_block,
                else_block,
            } => Terminator::Branch {
                condition,
                then_block: clone_base.checked_add(then_block)?,
                else_block: clone_base.checked_add(else_block)?,
            },
            Terminator::LoopBranch {
                condition,
                body_block,
                exit_block,
                remaining_slot,
                exit_slot,
            } => Terminator::LoopBranch {
                condition,
                body_block: clone_base.checked_add(body_block)?,
                exit_block: clone_base.checked_add(exit_block)?,
                remaining_slot,
                exit_slot,
            },
        };
        blocks.push(block);
    }
    Some(blocks)
}

fn remap_terminator_locals(terminator: &mut Terminator, local_base: u32) {
    match terminator {
        Terminator::Branch { condition, .. }
        | Terminator::LoopBranch { condition, .. }
        | Terminator::WaitUntil { condition, .. } => {
            remap_condition(condition, local_base);
        }
        Terminator::AwaitCall {
            arguments, result, ..
        } => {
            for argument in arguments {
                remap_value(argument, local_base);
            }
            if let Some(result) = result {
                result.slot += local_base;
            }
        }
        Terminator::AwaitTask { task, result, .. } => {
            remap_expression(task, local_base);
            if let Some(result) = result {
                result.slot += local_base;
            }
        }
        Terminator::ReturnValue { value } => remap_value(value, local_base),
        Terminator::Return | Terminator::Suspend { .. } | Terminator::Jump { .. } => {}
    }
    if let Terminator::LoopBranch {
        remaining_slot,
        exit_slot,
        ..
    } = terminator
    {
        *remaining_slot += local_base;
        *exit_slot += local_base;
    }
}

fn remap_operation(operation: &mut Operation, local_base: u32, anchor_base: u32) {
    match operation {
        Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
            remap_text_parts(parts, local_base);
        }
        Operation::SetLocationScore { value, .. }
        | Operation::SetEntityScore { value, .. }
        | Operation::SetGlobalScore { value, .. } => {
            remap_expression(value, local_base);
        }
        Operation::Call { arguments, .. } => {
            for argument in arguments {
                remap_value(argument, local_base);
            }
        }
        Operation::Spawn {
            slot, arguments, ..
        } => {
            *slot += local_base;
            for argument in arguments {
                remap_value(argument, local_base);
            }
        }
        Operation::TaskCancel { task } => remap_expression(task, local_base),
        Operation::ExecuteBlock {
            at_anchor: Some(slot),
            ..
        } => *slot += anchor_base,
        Operation::ExecuteMatrix { branches, .. } => {
            for branch in branches {
                if let AnalyzedExecuteBranch::Block {
                    at_anchor: Some(slot),
                    ..
                } = branch
                {
                    *slot += anchor_base;
                }
            }
        }
        Operation::AnchorSpawn { slot, .. } | Operation::AnchorDestroy { slot, .. } => {
            *slot += anchor_base;
        }
        Operation::Let { slot, value } | Operation::Assign { slot, value } => {
            *slot += local_base;
            remap_expression(value, local_base);
        }
        Operation::LetValue { slot, value }
        | Operation::AssignValue { slot, value }
        | Operation::SetField { slot, value, .. } => {
            *slot += local_base;
            remap_value(value, local_base);
        }
        Operation::SetIndex {
            slot, index, value, ..
        } => {
            *slot += local_base;
            remap_expression(index, local_base);
            remap_value(value, local_base);
        }
        Operation::ResetLoopCounter { slot, .. } | Operation::DecrementLoopCounter { slot } => {
            *slot += local_base;
        }
        _ => {}
    }
}

fn remap_text_parts(parts: &mut [AnalyzedTextPart], local_base: u32) {
    for part in parts {
        if let AnalyzedTextPart::Score(expression) = part {
            remap_expression(expression, local_base);
        }
    }
}

fn remap_condition(condition: &mut AnalyzedCondition, local_base: u32) {
    if let AnalyzedCondition::Compare { left, right, .. } = condition {
        remap_expression(left, local_base);
        remap_expression(right, local_base);
    }
}

fn remap_expression(expression: &mut AnalyzedIntExpr, local_base: u32) {
    match expression {
        AnalyzedIntExpr::Local(slot) => {
            *slot += local_base;
        }
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => {
            remap_expression(inner, local_base);
        }
        AnalyzedIntExpr::StructField { base, .. } => remap_struct(base, local_base),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            remap_struct(left, local_base);
            remap_struct(right, local_base);
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            remap_array(base, local_base);
            remap_expression(index, local_base);
        }
        AnalyzedIntExpr::ArrayLen { base } => remap_array(base, local_base),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            remap_value(left, local_base);
            remap_value(right, local_base);
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            remap_expression(left, local_base);
            remap_expression(right, local_base);
        }
        AnalyzedIntExpr::Call { arguments, .. } => {
            for argument in arguments {
                remap_value(argument, local_base);
            }
        }
        _ => {}
    }
}

fn remap_value(value: &mut AnalyzedValueExpr, local_base: u32) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => remap_expression(expression, local_base),
        AnalyzedValueExpr::Struct(expression) => remap_struct(expression, local_base),
        AnalyzedValueExpr::Array(expression) => remap_array(expression, local_base),
    }
}

fn remap_struct(expression: &mut AnalyzedStructExpr, local_base: u32) {
    match expression {
        AnalyzedStructExpr::Local(slot) => *slot += local_base,
        AnalyzedStructExpr::Field { base, .. } => remap_struct(base, local_base),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            remap_array(base, local_base);
            remap_expression(index, local_base);
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                remap_value(&mut field.value, local_base);
            }
        }
        AnalyzedStructExpr::Call { arguments, .. } => {
            for argument in arguments {
                remap_value(argument, local_base);
            }
        }
    }
}

fn remap_array(expression: &mut AnalyzedArrayExpr, local_base: u32) {
    match expression {
        AnalyzedArrayExpr::Local(slot) => *slot += local_base,
        AnalyzedArrayExpr::Field { base, .. } => remap_struct(base, local_base),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            remap_array(base, local_base);
            remap_expression(index, local_base);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                remap_value(element, local_base);
            }
        }
        AnalyzedArrayExpr::Push { base, value } => {
            remap_array(base, local_base);
            remap_value(value, local_base);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            remap_array(left, local_base);
            remap_array(right, local_base);
        }
        AnalyzedArrayExpr::Call { arguments, .. } => {
            for argument in arguments {
                remap_value(argument, local_base);
            }
        }
    }
}

fn replace_operation_call(
    operation: &mut Operation,
    target: &str,
    replacement: &CallReplacement,
) -> usize {
    match operation {
        Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
            replace_text_parts_call(parts, target, replacement)
        }
        Operation::SetLocationScore { value, .. }
        | Operation::SetEntityScore { value, .. }
        | Operation::SetGlobalScore { value, .. }
        | Operation::Let { value, .. }
        | Operation::Assign { value, .. } => replace_expression_call(value, target, replacement),
        Operation::LetValue { value, .. }
        | Operation::AssignValue { value, .. }
        | Operation::SetField { value, .. } => replace_value_call(value, target, replacement),
        Operation::SetIndex { index, value, .. } => {
            replace_expression_call(index, target, replacement)
                + replace_value_call(value, target, replacement)
        }
        Operation::Call { arguments, .. } | Operation::Spawn { arguments, .. } => {
            let mut replaced = 0;
            for argument in arguments {
                replaced += replace_value_call(argument, target, replacement);
            }
            replaced
        }
        Operation::TaskCancel { task } => replace_expression_call(task, target, replacement),
        _ => 0,
    }
}

fn replace_terminator_call(
    terminator: &mut Terminator,
    target: &str,
    replacement: &CallReplacement,
) -> usize {
    match terminator {
        Terminator::Branch { condition, .. }
        | Terminator::LoopBranch { condition, .. }
        | Terminator::WaitUntil { condition, .. } => {
            replace_condition_call(condition, target, replacement)
        }
        Terminator::AwaitCall { arguments, .. } => {
            let mut replaced = 0;
            for argument in arguments {
                replaced += replace_value_call(argument, target, replacement);
            }
            replaced
        }
        Terminator::AwaitTask { task, .. } => replace_expression_call(task, target, replacement),
        Terminator::ReturnValue { value } => replace_value_call(value, target, replacement),
        Terminator::Return | Terminator::Suspend { .. } | Terminator::Jump { .. } => 0,
    }
}

fn replace_text_parts_call(
    parts: &mut [AnalyzedTextPart],
    target: &str,
    replacement: &CallReplacement,
) -> usize {
    let mut replaced = 0;
    for part in parts {
        if let AnalyzedTextPart::Score(expression) = part {
            replaced += replace_expression_call(expression, target, replacement);
        }
    }
    replaced
}

fn replace_condition_call(
    condition: &mut AnalyzedCondition,
    target: &str,
    replacement: &CallReplacement,
) -> usize {
    if let AnalyzedCondition::Compare { left, right, .. } = condition {
        replace_expression_call(left, target, replacement)
            + replace_expression_call(right, target, replacement)
    } else {
        0
    }
}

fn replace_expression_call(
    expression: &mut AnalyzedIntExpr,
    target: &str,
    replacement: &CallReplacement,
) -> usize {
    match expression {
        AnalyzedIntExpr::Call { function, .. } if function == target => {
            let CallReplacement::Scalar(value) = replacement else {
                return 0;
            };
            *expression = value.clone();
            1
        }
        AnalyzedIntExpr::Call { arguments, .. } => {
            let mut replaced = 0;
            for argument in arguments {
                replaced += replace_value_call(argument, target, replacement);
            }
            replaced
        }
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => {
            replace_expression_call(inner, target, replacement)
        }
        AnalyzedIntExpr::StructField { base, .. } => replace_struct_call(base, target, replacement),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            replace_struct_call(left, target, replacement)
                + replace_struct_call(right, target, replacement)
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            replace_array_call(base, target, replacement)
                + replace_expression_call(index, target, replacement)
        }
        AnalyzedIntExpr::ArrayLen { base } => replace_array_call(base, target, replacement),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            replace_value_call(left, target, replacement)
                + replace_value_call(right, target, replacement)
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            replace_expression_call(left, target, replacement)
                + replace_expression_call(right, target, replacement)
        }
        _ => 0,
    }
}

fn replace_value_call(
    value: &mut AnalyzedValueExpr,
    target: &str,
    replacement: &CallReplacement,
) -> usize {
    match value {
        AnalyzedValueExpr::Scalar(expression) => {
            replace_expression_call(expression, target, replacement)
        }
        AnalyzedValueExpr::Struct(expression) => {
            replace_struct_call(expression, target, replacement)
        }
        AnalyzedValueExpr::Array(expression) => replace_array_call(expression, target, replacement),
    }
}

fn replace_struct_call(
    expression: &mut AnalyzedStructExpr,
    target: &str,
    replacement: &CallReplacement,
) -> usize {
    match expression {
        AnalyzedStructExpr::Local(_) => 0,
        AnalyzedStructExpr::Field { base, .. } => replace_struct_call(base, target, replacement),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            replace_array_call(base, target, replacement)
                + replace_expression_call(index, target, replacement)
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            let mut replaced = 0;
            for field in fields {
                replaced += replace_value_call(&mut field.value, target, replacement);
            }
            replaced
        }
        AnalyzedStructExpr::Call {
            function,
            arguments,
            ..
        } => {
            if function == target {
                let CallReplacement::Struct(slot) = replacement else {
                    return 0;
                };
                *expression = AnalyzedStructExpr::Local(*slot);
                return 1;
            }
            let mut replaced = 0;
            for argument in arguments {
                replaced += replace_value_call(argument, target, replacement);
            }
            replaced
        }
    }
}

fn replace_array_call(
    expression: &mut AnalyzedArrayExpr,
    target: &str,
    replacement: &CallReplacement,
) -> usize {
    match expression {
        AnalyzedArrayExpr::Local(_) => 0,
        AnalyzedArrayExpr::Field { base, .. } => replace_struct_call(base, target, replacement),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            replace_array_call(base, target, replacement)
                + replace_expression_call(index, target, replacement)
        }
        AnalyzedArrayExpr::Literal(elements) => {
            let mut replaced = 0;
            for element in elements {
                replaced += replace_value_call(element, target, replacement);
            }
            replaced
        }
        AnalyzedArrayExpr::Push { base, value } => {
            replace_array_call(base, target, replacement)
                + replace_value_call(value, target, replacement)
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            replace_array_call(left, target, replacement)
                + replace_array_call(right, target, replacement)
        }
        AnalyzedArrayExpr::Call {
            function,
            arguments,
            ..
        } => {
            if function == target {
                let CallReplacement::Array(slot) = replacement else {
                    return 0;
                };
                *expression = AnalyzedArrayExpr::Local(*slot);
                return 1;
            }
            let mut replaced = 0;
            for argument in arguments {
                replaced += replace_value_call(argument, target, replacement);
            }
            replaced
        }
    }
}

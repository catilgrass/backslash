//! Namespace bundle validation, standard-library instantiation, and link-time pruning.

use crate::{Function, Operation, Program, Terminator, ValidationError};
use lang_frontend::{
    AnalyzedArrayExpr, AnalyzedCondition, AnalyzedIntExpr, AnalyzedStructExpr, AnalyzedTextPart,
    AnalyzedValueExpr,
};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Validates a lower-level IR bundle.
///
/// A module bundle has exactly one root program, which owns `main` and any
/// hooks; other programs are namespace modules without entry points. Textual
/// IR may also contain legacy independent programs, in which case every
/// program carries its own `main` and hooks. Every call target must resolve in
/// its named namespace, or in the caller program when no namespace is named.
///
/// # Errors
///
/// Returns the first duplicate namespace, missing/invalid entry point, hook
/// outside the root program, broken local target, or unknown call target.
pub fn validate_bundle(programs: &[Program]) -> Result<(), ValidationError> {
    if programs.is_empty() {
        return Err(ValidationError {
            block: 0,
            message: "a bundle must contain at least one program".to_owned(),
        });
    }
    let mut namespaces = BTreeSet::new();
    for program in programs {
        if !namespaces.insert(program.namespace.as_str()) {
            return Err(ValidationError {
                block: 0,
                message: format!("duplicate namespace `{}`", program.namespace),
            });
        }
    }
    let main_counts: Vec<usize> = programs
        .iter()
        .map(|program| {
            program
                .functions
                .iter()
                .filter(|function| function.name == "main")
                .count()
        })
        .collect();
    if main_counts.contains(&0) {
        let main_count: usize = main_counts.iter().sum();
        if main_count != 1 {
            return Err(ValidationError {
                block: 0,
                message: format!(
                    "a module bundle must have exactly one main function, found {main_count}"
                ),
            });
        }
        if main_counts[0] == 0 {
            return Err(ValidationError {
                block: 0,
                message: "the first program in a module bundle must contain the main function"
                    .to_owned(),
            });
        }
        for (index, program) in programs.iter().enumerate() {
            if index != 0 && !program.hooks.is_empty() {
                return Err(ValidationError {
                    block: 0,
                    message: "only the first program in a module bundle may declare hooks"
                        .to_owned(),
                });
            }
            program.validate_module()?;
        }
    } else {
        for program in programs {
            program.validate()?;
        }
    }
    validate_bundle_calls(programs)
}

fn validate_bundle_calls(programs: &[Program]) -> Result<(), ValidationError> {
    let mut targets: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for program in programs {
        let entry = targets.entry(program.namespace.as_str()).or_default();
        for function in program
            .functions
            .iter()
            .chain(program.hooks.iter().map(|hook| &hook.function))
        {
            entry.insert(function.name.as_str());
        }
    }
    for program in programs {
        for function in program
            .functions
            .iter()
            .chain(program.hooks.iter().map(|hook| &hook.function))
        {
            for block in &function.blocks {
                for operation in &block.operations {
                    if let Operation::Call {
                        function: callee,
                        namespace,
                        arguments,
                        ..
                    }
                    | Operation::Spawn {
                        function: callee,
                        namespace,
                        arguments,
                        ..
                    } = operation
                    {
                        validate_call_target(
                            namespace,
                            callee,
                            program.namespace.as_str(),
                            &targets,
                            &function.name,
                        )?;
                        for argument in arguments {
                            validate_value_call_targets(
                                argument,
                                program.namespace.as_str(),
                                &targets,
                                &function.name,
                            )?;
                        }
                    }
                    for expression in operation_scalar_expressions(operation) {
                        validate_expression_call_targets(
                            expression,
                            program.namespace.as_str(),
                            &targets,
                            &function.name,
                        )?;
                    }
                    for value in operation_value_expressions(operation) {
                        validate_value_call_targets(
                            value,
                            program.namespace.as_str(),
                            &targets,
                            &function.name,
                        )?;
                    }
                }
                if let Terminator::AwaitCall {
                    function: callee,
                    namespace,
                    ..
                } = &block.terminator
                {
                    validate_call_target(
                        namespace,
                        callee,
                        program.namespace.as_str(),
                        &targets,
                        &function.name,
                    )?;
                }
                for expression in block_scalar_expressions(&block.terminator) {
                    validate_expression_call_targets(
                        expression,
                        program.namespace.as_str(),
                        &targets,
                        &function.name,
                    )?;
                }
                for value in block_value_expressions(&block.terminator) {
                    validate_value_call_targets(
                        value,
                        program.namespace.as_str(),
                        &targets,
                        &function.name,
                    )?;
                }
            }
        }
    }
    Ok(())
}

fn validate_expression_call_targets(
    expression: &AnalyzedIntExpr,
    current_namespace: &str,
    targets: &BTreeMap<&str, BTreeSet<&str>>,
    caller: &str,
) -> Result<(), ValidationError> {
    match expression {
        AnalyzedIntExpr::Call {
            function,
            namespace,
            arguments,
            ..
        } => {
            validate_call_target(namespace, function, current_namespace, targets, caller)?;
            for argument in arguments {
                validate_value_call_targets(argument, current_namespace, targets, caller)?;
            }
        }
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => {
            validate_expression_call_targets(inner, current_namespace, targets, caller)?;
        }
        AnalyzedIntExpr::StructField { base, .. } => {
            validate_struct_call_targets(base, current_namespace, targets, caller)?;
        }
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            validate_struct_call_targets(left, current_namespace, targets, caller)?;
            validate_struct_call_targets(right, current_namespace, targets, caller)?;
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            validate_array_call_targets(base, current_namespace, targets, caller)?;
            validate_expression_call_targets(index, current_namespace, targets, caller)?;
        }
        AnalyzedIntExpr::ArrayLen { base } => {
            validate_array_call_targets(base, current_namespace, targets, caller)?;
        }
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            validate_value_call_targets(left, current_namespace, targets, caller)?;
            validate_value_call_targets(right, current_namespace, targets, caller)?;
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            validate_expression_call_targets(left, current_namespace, targets, caller)?;
            validate_expression_call_targets(right, current_namespace, targets, caller)?;
        }
        _ => {}
    }
    Ok(())
}

fn validate_struct_call_targets(
    expression: &AnalyzedStructExpr,
    current_namespace: &str,
    targets: &BTreeMap<&str, BTreeSet<&str>>,
    caller: &str,
) -> Result<(), ValidationError> {
    match expression {
        AnalyzedStructExpr::Local(_) => Ok(()),
        AnalyzedStructExpr::Field { base, .. } => {
            validate_struct_call_targets(base, current_namespace, targets, caller)
        }
        AnalyzedStructExpr::ArrayElement { base, index } => {
            validate_array_call_targets(base, current_namespace, targets, caller)?;
            validate_expression_call_targets(index, current_namespace, targets, caller)
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                validate_value_call_targets(&field.value, current_namespace, targets, caller)?;
            }
            Ok(())
        }
        AnalyzedStructExpr::Call {
            function,
            namespace,
            arguments,
            ..
        } => {
            validate_call_target(namespace, function, current_namespace, targets, caller)?;
            for argument in arguments {
                validate_value_call_targets(argument, current_namespace, targets, caller)?;
            }
            Ok(())
        }
    }
}

fn validate_array_call_targets(
    expression: &AnalyzedArrayExpr,
    current_namespace: &str,
    targets: &BTreeMap<&str, BTreeSet<&str>>,
    caller: &str,
) -> Result<(), ValidationError> {
    match expression {
        AnalyzedArrayExpr::Local(_) => Ok(()),
        AnalyzedArrayExpr::Field { base, .. } => {
            validate_struct_call_targets(base, current_namespace, targets, caller)
        }
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            validate_array_call_targets(base, current_namespace, targets, caller)?;
            validate_expression_call_targets(index, current_namespace, targets, caller)
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                validate_value_call_targets(element, current_namespace, targets, caller)?;
            }
            Ok(())
        }
        AnalyzedArrayExpr::Push { base, value } => {
            validate_array_call_targets(base, current_namespace, targets, caller)?;
            validate_value_call_targets(value, current_namespace, targets, caller)
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            validate_array_call_targets(left, current_namespace, targets, caller)?;
            validate_array_call_targets(right, current_namespace, targets, caller)
        }
        AnalyzedArrayExpr::Call {
            function,
            namespace,
            arguments,
            ..
        } => {
            validate_call_target(namespace, function, current_namespace, targets, caller)?;
            for argument in arguments {
                validate_value_call_targets(argument, current_namespace, targets, caller)?;
            }
            Ok(())
        }
    }
}

fn validate_value_call_targets(
    value: &AnalyzedValueExpr,
    current_namespace: &str,
    targets: &BTreeMap<&str, BTreeSet<&str>>,
    caller: &str,
) -> Result<(), ValidationError> {
    match value {
        AnalyzedValueExpr::Scalar(expression) => {
            validate_expression_call_targets(expression, current_namespace, targets, caller)
        }
        AnalyzedValueExpr::Struct(expression) => {
            validate_struct_call_targets(expression, current_namespace, targets, caller)
        }
        AnalyzedValueExpr::Array(expression) => {
            validate_array_call_targets(expression, current_namespace, targets, caller)
        }
    }
}

fn validate_call_target(
    namespace: &str,
    function: &str,
    current_namespace: &str,
    targets: &BTreeMap<&str, BTreeSet<&str>>,
    caller: &str,
) -> Result<(), ValidationError> {
    let target_namespace = if namespace.is_empty() {
        current_namespace
    } else {
        namespace
    };
    let known = targets
        .get(target_namespace)
        .is_some_and(|functions| functions.contains(function));
    if known {
        return Ok(());
    }
    Err(ValidationError {
        block: 0,
        message: if target_namespace == current_namespace {
            format!("function `{caller}` calls unknown function `{function}`")
        } else {
            format!(
                "function `{caller}` calls unknown function `{function}` in namespace `{target_namespace}`"
            )
        },
    })
}

/// Splits one canonical lowered program into namespace programs.
#[must_use]
pub fn split_namespaces(
    program: &Program,
    function_namespaces: &BTreeMap<String, String>,
) -> Vec<Program> {
    let mut order = Vec::new();
    let mut grouped: BTreeMap<String, Vec<Function>> = BTreeMap::new();
    for function in &program.functions {
        let namespace = function_namespaces
            .get(&function.name)
            .cloned()
            .unwrap_or_else(|| program.namespace.clone());
        if !grouped.contains_key(&namespace) {
            order.push(namespace.clone());
        }
        grouped.entry(namespace).or_default().push(function.clone());
    }
    order.sort_by_key(|namespace| (namespace != &program.namespace, namespace.clone()));
    let mut programs = Vec::new();
    for namespace in order {
        let is_root = namespace == program.namespace;
        let mut module = Program {
            namespace: namespace.clone(),
            functions: grouped.remove(&namespace).unwrap_or_default(),
            hooks: if is_root {
                program.hooks.clone()
            } else {
                Vec::new()
            },
            entity_score_keys: BTreeSet::new(),
            location_score_keys: BTreeSet::new(),
            global_score_keys: BTreeSet::new(),
            predicate_conditions: Vec::new(),
            structs: program.structs.clone(),
        };
        compact_resources(
            &mut module,
            &program.entity_score_keys,
            &program.location_score_keys,
            &program.global_score_keys,
            &program.predicate_conditions,
        );
        programs.push(module);
    }
    programs
}

/// Instantiates every reachable standard runtime function in each user namespace.
///
/// The `std` program is consumed. Instances share one generated name per
/// original function and caller namespace, and never emit shared `std` resources.
pub fn instantiate_std_functions(programs: &mut Vec<Program>) {
    let Some(std_index) = programs
        .iter()
        .position(|program| program.namespace == "std")
    else {
        return;
    };
    let std_program = programs[std_index].clone();
    let std_functions: BTreeMap<String, Function> = std_program
        .functions
        .iter()
        .map(|function| (function.name.clone(), function.clone()))
        .collect();
    for (index, program) in programs.iter_mut().enumerate() {
        if index == std_index || program.namespace == "std" {
            continue;
        }
        let direct: BTreeSet<String> = program
            .functions
            .iter()
            .chain(program.hooks.iter().map(|hook| &hook.function))
            .flat_map(collect_calls)
            .filter(|name| std_functions.contains_key(name))
            .collect();
        let needed = std_closure(&direct, &std_functions);
        let names: BTreeMap<String, String> = needed
            .iter()
            .map(|name| {
                (
                    name.clone(),
                    format!(
                        "__bs_std_{}_{}",
                        safe_namespace(&program.namespace),
                        name.strip_prefix("__bs_m_std.").unwrap_or(name)
                    ),
                )
            })
            .collect();
        for name in &needed {
            let Some(original) = std_functions.get(name) else {
                continue;
            };
            let mut instance = original.clone();
            instance.name = names.get(name).cloned().unwrap_or_else(|| name.clone());
            instance.public = false;
            instance.public_name = None;
            rewrite_calls(&mut instance, &names);
            merge_instance_resources(program, &std_program, &mut instance);
            program.functions.push(instance);
        }
        for function in &mut program.functions {
            if !function.name.starts_with("__bs_std_") {
                rewrite_calls(function, &names);
            }
        }
        for hook in &mut program.hooks {
            rewrite_calls(&mut hook.function, &names);
        }
    }
    programs.remove(std_index);
    for program in programs.iter_mut() {
        compact_current_resources(program);
    }
}

fn std_closure(
    direct: &BTreeSet<String>,
    functions: &BTreeMap<String, Function>,
) -> BTreeSet<String> {
    let mut needed = BTreeSet::new();
    let mut queue: VecDeque<String> = direct.iter().cloned().collect();
    while let Some(name) = queue.pop_front() {
        if !needed.insert(name.clone()) {
            continue;
        }
        if let Some(function) = functions.get(&name) {
            for callee in collect_calls(function) {
                if functions.contains_key(&callee) && !needed.contains(&callee) {
                    queue.push_back(callee);
                }
            }
        }
    }
    needed
}

fn safe_namespace(namespace: &str) -> String {
    namespace
        .chars()
        .map(|character| if character == '-' { '_' } else { character })
        .collect()
}

fn rewrite_calls(function: &mut Function, names: &BTreeMap<String, String>) {
    for block in &mut function.blocks {
        for operation in &mut block.operations {
            match operation {
                Operation::Call {
                    function: callee,
                    namespace,
                    public_name,
                    arguments,
                }
                | Operation::Spawn {
                    function: callee,
                    namespace,
                    public_name,
                    arguments,
                    ..
                } => {
                    if let Some(replacement) = names.get(callee) {
                        *callee = replacement.clone();
                        namespace.clear();
                        *public_name = None;
                    }
                    for argument in arguments {
                        rewrite_value_calls(argument, names);
                    }
                }
                Operation::TaskCancel { task } => rewrite_expression_calls(task, names),
                Operation::ExecuteBlock { function, .. }
                | Operation::ExecuteMatrix { function, .. }
                | Operation::ExecuteAtNearestBlock { function, .. }
                | Operation::ExecuteAtEachBlock { function, .. }
                | Operation::ExecuteAtTargetBlock { function, .. } => {
                    if let Some(replacement) = names.get(function) {
                        *function = replacement.clone();
                    }
                }
                Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
                    for part in parts {
                        if let AnalyzedTextPart::Score(expression) = part {
                            rewrite_expression_calls(expression, names);
                        }
                    }
                }
                Operation::SetLocationScore { value, .. }
                | Operation::SetEntityScore { value, .. }
                | Operation::SetGlobalScore { value, .. }
                | Operation::Let { value, .. }
                | Operation::Assign { value, .. } => rewrite_expression_calls(value, names),
                Operation::LetValue { value, .. }
                | Operation::AssignValue { value, .. }
                | Operation::SetField { value, .. } => rewrite_value_calls(value, names),
                Operation::SetIndex { index, value, .. } => {
                    rewrite_expression_calls(index, names);
                    rewrite_value_calls(value, names);
                }
                _ => {}
            }
        }
        rewrite_terminator_calls(&mut block.terminator, names);
    }
}

fn rewrite_expression_calls(expression: &mut AnalyzedIntExpr, names: &BTreeMap<String, String>) {
    match expression {
        AnalyzedIntExpr::Call {
            function,
            namespace,
            public_name,
            arguments,
            ..
        } => {
            if let Some(replacement) = names.get(function) {
                *function = replacement.clone();
                namespace.clear();
                *public_name = None;
            }
            for argument in arguments {
                rewrite_value_calls(argument, names);
            }
        }
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => {
            rewrite_expression_calls(inner, names);
        }
        AnalyzedIntExpr::StructField { base, .. } => rewrite_struct_calls(base, names),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            rewrite_struct_calls(left, names);
            rewrite_struct_calls(right, names);
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            rewrite_array_calls(base, names);
            rewrite_expression_calls(index, names);
        }
        AnalyzedIntExpr::ArrayLen { base } => rewrite_array_calls(base, names),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            rewrite_value_calls(left, names);
            rewrite_value_calls(right, names);
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            rewrite_expression_calls(left, names);
            rewrite_expression_calls(right, names);
        }
        _ => {}
    }
}

fn rewrite_value_calls(value: &mut AnalyzedValueExpr, names: &BTreeMap<String, String>) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => rewrite_expression_calls(expression, names),
        AnalyzedValueExpr::Struct(expression) => rewrite_struct_calls(expression, names),
        AnalyzedValueExpr::Array(expression) => rewrite_array_calls(expression, names),
    }
}

fn rewrite_struct_calls(expression: &mut AnalyzedStructExpr, names: &BTreeMap<String, String>) {
    match expression {
        AnalyzedStructExpr::Local(_) => {}
        AnalyzedStructExpr::Field { base, .. } => rewrite_struct_calls(base, names),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            rewrite_array_calls(base, names);
            rewrite_expression_calls(index, names);
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                rewrite_value_calls(&mut field.value, names);
            }
        }
        AnalyzedStructExpr::Call {
            function,
            namespace,
            public_name,
            arguments,
            ..
        } => {
            if let Some(replacement) = names.get(function) {
                *function = replacement.clone();
                namespace.clear();
                *public_name = None;
            }
            for argument in arguments {
                rewrite_value_calls(argument, names);
            }
        }
    }
}

fn rewrite_array_calls(expression: &mut AnalyzedArrayExpr, names: &BTreeMap<String, String>) {
    match expression {
        AnalyzedArrayExpr::Local(_) => {}
        AnalyzedArrayExpr::Field { base, .. } => rewrite_struct_calls(base, names),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            rewrite_array_calls(base, names);
            rewrite_expression_calls(index, names);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                rewrite_value_calls(element, names);
            }
        }
        AnalyzedArrayExpr::Push { base, value } => {
            rewrite_array_calls(base, names);
            rewrite_value_calls(value, names);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            rewrite_array_calls(left, names);
            rewrite_array_calls(right, names);
        }
        AnalyzedArrayExpr::Call {
            function,
            namespace,
            public_name,
            arguments,
            ..
        } => {
            if let Some(replacement) = names.get(function) {
                *function = replacement.clone();
                namespace.clear();
                *public_name = None;
            }
            for argument in arguments {
                rewrite_value_calls(argument, names);
            }
        }
    }
}

fn rewrite_terminator_calls(terminator: &mut Terminator, names: &BTreeMap<String, String>) {
    match terminator {
        Terminator::Branch { condition, .. } | Terminator::LoopBranch { condition, .. } => {
            rewrite_condition_calls(condition, names);
        }
        Terminator::WaitUntil { condition, .. } => rewrite_condition_calls(condition, names),
        Terminator::AwaitCall {
            function,
            namespace,
            public_name,
            arguments,
            ..
        } => {
            if let Some(replacement) = names.get(function) {
                *function = replacement.clone();
                namespace.clear();
                *public_name = None;
            }
            for argument in arguments {
                rewrite_value_calls(argument, names);
            }
        }
        Terminator::AwaitTask { task, .. } => rewrite_expression_calls(task, names),
        Terminator::ReturnValue { value } => rewrite_value_calls(value, names),
        Terminator::Return | Terminator::Suspend { .. } | Terminator::Jump { .. } => {}
    }
}

fn rewrite_condition_calls(condition: &mut AnalyzedCondition, names: &BTreeMap<String, String>) {
    if let AnalyzedCondition::Compare { left, right, .. } = condition {
        rewrite_expression_calls(left, names);
        rewrite_expression_calls(right, names);
    }
}

fn merge_instance_resources(program: &mut Program, std_program: &Program, function: &mut Function) {
    let used = used_resources(function);
    program.entity_score_keys.extend(used.entity_score_keys);
    program.location_score_keys.extend(used.location_score_keys);
    program.global_score_keys.extend(used.global_score_keys);
    let mut remap = BTreeMap::new();
    for index in used.predicate_indices {
        let Some(condition) = std_program.predicate_conditions.get(index) else {
            continue;
        };
        let target = if let Some(existing) = program
            .predicate_conditions
            .iter()
            .position(|candidate| candidate == condition)
        {
            existing
        } else {
            let target = program.predicate_conditions.len();
            program.predicate_conditions.push(condition.clone());
            target
        };
        remap.insert(index, target);
    }
    remap_function_predicates(function, &remap);
}

/// Removes unreachable module runtime functions from a complete bundle.
///
/// The first program is the root namespace program. Its source-declared
/// functions (names not starting with `__bs`) keep the existing default
/// emission behavior. Every `pub` function and every function called from a
/// hook handler is an additional root. Template specializations must already be
/// inlined; proc content is not analyzed.
pub fn prune_module_functions(programs: &mut Vec<Program>) {
    let mut graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut public = BTreeSet::new();
    let mut root_functions = BTreeSet::new();
    let mut hook_calls = BTreeSet::new();
    for (index, program) in programs.iter().enumerate() {
        for function in &program.functions {
            graph.insert(function.name.clone(), collect_calls(function));
            if function.public {
                public.insert(function.name.clone());
            }
            // Root-module declarations keep the compiler's established default
            // emission behavior. Module functions in the root namespace carry a
            // compiler-generated `__bs` name and are still subject to pruning.
            if index == 0 && !function.name.starts_with("__bs") {
                root_functions.insert(function.name.clone());
            }
        }
        for hook in &program.hooks {
            let calls = collect_calls(&hook.function);
            hook_calls.extend(calls.iter().cloned());
            graph.insert(hook.function.name.clone(), calls);
        }
    }
    let mut reachable = BTreeSet::new();
    let mut queue: VecDeque<String> = root_functions
        .into_iter()
        .chain(public)
        .chain(hook_calls)
        .collect();
    while let Some(name) = queue.pop_front() {
        if !reachable.insert(name.clone()) {
            continue;
        }
        if let Some(callees) = graph.get(&name) {
            for callee in callees {
                if !reachable.contains(callee) {
                    queue.push_back(callee.clone());
                }
            }
        }
    }
    for (index, program) in programs.iter_mut().enumerate() {
        program
            .functions
            .retain(|function| reachable.contains(&function.name));
        if index != 0 && program.functions.is_empty() {
            continue;
        }
        compact_current_resources(program);
    }
    let root_namespace = programs.first().map(|program| program.namespace.clone());
    programs.retain(|program| {
        Some(&program.namespace) == root_namespace.as_ref() || !program.functions.is_empty()
    });
}

fn collect_calls(function: &Function) -> BTreeSet<String> {
    let mut calls = BTreeSet::new();
    for block in &function.blocks {
        for operation in &block.operations {
            match operation {
                Operation::Call {
                    function,
                    arguments,
                    ..
                }
                | Operation::Spawn {
                    function,
                    arguments,
                    ..
                } => {
                    calls.insert(function.clone());
                    for argument in arguments {
                        collect_value_calls(argument, &mut calls);
                    }
                }
                Operation::TaskCancel { task } => collect_expression_calls(task, &mut calls),
                Operation::ExecuteBlock { function, .. }
                | Operation::ExecuteMatrix { function, .. }
                | Operation::ExecuteAtNearestBlock { function, .. }
                | Operation::ExecuteAtEachBlock { function, .. }
                | Operation::ExecuteAtTargetBlock { function, .. } => {
                    calls.insert(function.clone());
                }
                Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
                    for part in parts {
                        if let AnalyzedTextPart::Score(expression) = part {
                            collect_expression_calls(expression, &mut calls);
                        }
                    }
                }
                Operation::SetLocationScore { value, .. }
                | Operation::SetEntityScore { value, .. }
                | Operation::SetGlobalScore { value, .. }
                | Operation::Let { value, .. }
                | Operation::Assign { value, .. } => {
                    collect_expression_calls(value, &mut calls);
                }
                Operation::LetValue { value, .. }
                | Operation::AssignValue { value, .. }
                | Operation::SetField { value, .. } => {
                    collect_value_calls(value, &mut calls);
                }
                Operation::SetIndex { index, value, .. } => {
                    collect_expression_calls(index, &mut calls);
                    collect_value_calls(value, &mut calls);
                }
                _ => {}
            }
        }
        match &block.terminator {
            Terminator::Branch { condition, .. }
            | Terminator::LoopBranch { condition, .. }
            | Terminator::WaitUntil { condition, .. } => {
                if let AnalyzedCondition::Compare { left, right, .. } = condition {
                    collect_expression_calls(left, &mut calls);
                    collect_expression_calls(right, &mut calls);
                }
            }
            Terminator::AwaitCall {
                function,
                arguments,
                ..
            } => {
                calls.insert(function.clone());
                for argument in arguments {
                    collect_value_calls(argument, &mut calls);
                }
            }
            Terminator::AwaitTask { task, .. } => collect_expression_calls(task, &mut calls),
            Terminator::ReturnValue { value } => collect_value_calls(value, &mut calls),
            Terminator::Return | Terminator::Suspend { .. } | Terminator::Jump { .. } => {}
        }
    }
    calls
}

fn collect_expression_calls(expression: &AnalyzedIntExpr, calls: &mut BTreeSet<String>) {
    match expression {
        AnalyzedIntExpr::Call {
            function,
            arguments,
            ..
        } => {
            calls.insert(function.clone());
            for argument in arguments {
                collect_value_calls(argument, calls);
            }
        }
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => {
            collect_expression_calls(inner, calls);
        }
        AnalyzedIntExpr::StructField { base, .. } => collect_struct_calls(base, calls),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            collect_struct_calls(left, calls);
            collect_struct_calls(right, calls);
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            collect_array_calls(base, calls);
            collect_expression_calls(index, calls);
        }
        AnalyzedIntExpr::ArrayLen { base } => collect_array_calls(base, calls),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            collect_value_calls(left, calls);
            collect_value_calls(right, calls);
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            collect_expression_calls(left, calls);
            collect_expression_calls(right, calls);
        }
        _ => {}
    }
}

fn collect_value_calls(value: &AnalyzedValueExpr, calls: &mut BTreeSet<String>) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => collect_expression_calls(expression, calls),
        AnalyzedValueExpr::Struct(expression) => collect_struct_calls(expression, calls),
        AnalyzedValueExpr::Array(expression) => collect_array_calls(expression, calls),
    }
}

fn collect_struct_calls(expression: &AnalyzedStructExpr, calls: &mut BTreeSet<String>) {
    match expression {
        AnalyzedStructExpr::Local(_) => {}
        AnalyzedStructExpr::Field { base, .. } => collect_struct_calls(base, calls),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            collect_array_calls(base, calls);
            collect_expression_calls(index, calls);
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                collect_value_calls(&field.value, calls);
            }
        }
        AnalyzedStructExpr::Call {
            function,
            arguments,
            ..
        } => {
            calls.insert(function.clone());
            for argument in arguments {
                collect_value_calls(argument, calls);
            }
        }
    }
}

fn collect_array_calls(expression: &AnalyzedArrayExpr, calls: &mut BTreeSet<String>) {
    match expression {
        AnalyzedArrayExpr::Local(_) => {}
        AnalyzedArrayExpr::Field { base, .. } => collect_struct_calls(base, calls),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            collect_array_calls(base, calls);
            collect_expression_calls(index, calls);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                collect_value_calls(element, calls);
            }
        }
        AnalyzedArrayExpr::Push { base, value } => {
            collect_array_calls(base, calls);
            collect_value_calls(value, calls);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            collect_array_calls(left, calls);
            collect_array_calls(right, calls);
        }
        AnalyzedArrayExpr::Call {
            function,
            arguments,
            ..
        } => {
            calls.insert(function.clone());
            for argument in arguments {
                collect_value_calls(argument, calls);
            }
        }
    }
}

fn struct_expression_refs<'a>(
    expression: &'a AnalyzedStructExpr,
    expressions: &mut Vec<&'a AnalyzedIntExpr>,
) {
    match expression {
        AnalyzedStructExpr::Local(_) => {}
        AnalyzedStructExpr::Field { base, .. } => struct_expression_refs(base, expressions),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            array_expression_refs(base, expressions);
            expressions.push(index);
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                value_expression_refs(&field.value, expressions);
            }
        }
        AnalyzedStructExpr::Call { arguments, .. } => {
            for argument in arguments {
                value_expression_refs(argument, expressions);
            }
        }
    }
}

fn value_expression_refs<'a>(
    value: &'a AnalyzedValueExpr,
    expressions: &mut Vec<&'a AnalyzedIntExpr>,
) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => expressions.push(expression),
        AnalyzedValueExpr::Struct(expression) => struct_expression_refs(expression, expressions),
        AnalyzedValueExpr::Array(expression) => array_expression_refs(expression, expressions),
    }
}

fn array_expression_refs<'a>(
    expression: &'a AnalyzedArrayExpr,
    expressions: &mut Vec<&'a AnalyzedIntExpr>,
) {
    match expression {
        AnalyzedArrayExpr::Local(_) => {}
        AnalyzedArrayExpr::Field { base, .. } => struct_expression_refs(base, expressions),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            array_expression_refs(base, expressions);
            expressions.push(index);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                value_expression_refs(element, expressions);
            }
        }
        AnalyzedArrayExpr::Push { base, value } => {
            array_expression_refs(base, expressions);
            value_expression_refs(value, expressions);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            array_expression_refs(left, expressions);
            array_expression_refs(right, expressions);
        }
        AnalyzedArrayExpr::Call { arguments, .. } => {
            for argument in arguments {
                value_expression_refs(argument, expressions);
            }
        }
    }
}

fn operation_scalar_expressions(operation: &Operation) -> Vec<&AnalyzedIntExpr> {
    match operation {
        Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => parts
            .iter()
            .filter_map(|part| match part {
                AnalyzedTextPart::Score(value) => Some(value),
                _ => None,
            })
            .collect(),
        Operation::SetLocationScore { value, .. }
        | Operation::SetEntityScore { value, .. }
        | Operation::SetGlobalScore { value, .. }
        | Operation::Let { value, .. }
        | Operation::Assign { value, .. } => vec![value],
        Operation::SetIndex { index, .. } => vec![index],
        Operation::TaskCancel { task } => vec![task],
        _ => Vec::new(),
    }
}

fn operation_value_expressions(operation: &Operation) -> Vec<&AnalyzedValueExpr> {
    match operation {
        Operation::Call { arguments, .. } | Operation::Spawn { arguments, .. } => {
            arguments.iter().collect()
        }
        Operation::LetValue { value, .. }
        | Operation::AssignValue { value, .. }
        | Operation::SetField { value, .. }
        | Operation::SetIndex { value, .. } => vec![value],
        _ => Vec::new(),
    }
}

fn operation_expressions(operation: &Operation) -> Vec<&AnalyzedIntExpr> {
    let mut expressions = operation_scalar_expressions(operation);
    for value in operation_value_expressions(operation) {
        value_expression_refs(value, &mut expressions);
    }
    expressions
}

fn block_scalar_expressions(terminator: &Terminator) -> Vec<&AnalyzedIntExpr> {
    match terminator {
        Terminator::Branch {
            condition: AnalyzedCondition::Compare { left, right, .. },
            ..
        }
        | Terminator::LoopBranch {
            condition: AnalyzedCondition::Compare { left, right, .. },
            ..
        }
        | Terminator::WaitUntil {
            condition: AnalyzedCondition::Compare { left, right, .. },
            ..
        } => vec![left, right],
        Terminator::AwaitTask { task, .. } => vec![task],
        _ => Vec::new(),
    }
}

fn block_value_expressions(terminator: &Terminator) -> Vec<&AnalyzedValueExpr> {
    match terminator {
        Terminator::ReturnValue { value } => vec![value],
        Terminator::AwaitCall { arguments, .. } => arguments.iter().collect(),
        _ => Vec::new(),
    }
}

fn block_expressions(terminator: &Terminator) -> Vec<&AnalyzedIntExpr> {
    let mut expressions = block_scalar_expressions(terminator);
    for value in block_value_expressions(terminator) {
        value_expression_refs(value, &mut expressions);
    }
    expressions
}

#[derive(Default)]
struct UsedResources {
    entity_score_keys: BTreeSet<String>,
    location_score_keys: BTreeSet<String>,
    global_score_keys: BTreeSet<String>,
    predicate_indices: BTreeSet<usize>,
}

fn used_resources(function: &Function) -> UsedResources {
    let mut used = UsedResources::default();
    for block in &function.blocks {
        for operation in &block.operations {
            match operation {
                Operation::SetEntityScore { key, .. } => {
                    used.entity_score_keys.insert(key.clone());
                }
                Operation::SetLocationScore { key, .. } => {
                    used.location_score_keys.insert(key.clone());
                }
                Operation::SetGlobalScore { key, .. } => {
                    used.global_score_keys.insert(key.clone());
                }
                _ => {}
            }
            for expression in operation_expressions(operation) {
                collect_expression_resources(expression, &mut used);
            }
        }
        for expression in block_expressions(&block.terminator) {
            collect_expression_resources(expression, &mut used);
        }
    }
    used
}

fn collect_expression_resources(expression: &AnalyzedIntExpr, used: &mut UsedResources) {
    match expression {
        AnalyzedIntExpr::EntityScore { key } => {
            used.entity_score_keys.insert(key.clone());
        }
        AnalyzedIntExpr::LocationScore { key } => {
            used.location_score_keys.insert(key.clone());
        }
        AnalyzedIntExpr::GlobalScore { key } => {
            used.global_score_keys.insert(key.clone());
        }
        AnalyzedIntExpr::PredicateMatches { index } => {
            used.predicate_indices.insert(*index);
        }
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => {
            collect_expression_resources(inner, used);
        }
        AnalyzedIntExpr::StructField { base, .. } => {
            collect_struct_resources(base, used);
        }
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            collect_struct_resources(left, used);
            collect_struct_resources(right, used);
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            collect_array_resources(base, used);
            collect_expression_resources(index, used);
        }
        AnalyzedIntExpr::ArrayLen { base } => collect_array_resources(base, used),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            collect_value_resources(left, used);
            collect_value_resources(right, used);
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            collect_expression_resources(left, used);
            collect_expression_resources(right, used);
        }
        AnalyzedIntExpr::Call { arguments, .. } => {
            for argument in arguments {
                collect_value_resources(argument, used);
            }
        }
        _ => {}
    }
}

fn collect_value_resources(value: &AnalyzedValueExpr, used: &mut UsedResources) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => collect_expression_resources(expression, used),
        AnalyzedValueExpr::Struct(expression) => collect_struct_resources(expression, used),
        AnalyzedValueExpr::Array(expression) => collect_array_resources(expression, used),
    }
}

fn collect_struct_resources(expression: &AnalyzedStructExpr, used: &mut UsedResources) {
    match expression {
        AnalyzedStructExpr::Local(_) => {}
        AnalyzedStructExpr::Field { base, .. } => collect_struct_resources(base, used),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            collect_array_resources(base, used);
            collect_expression_resources(index, used);
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                collect_value_resources(&field.value, used);
            }
        }
        AnalyzedStructExpr::Call { arguments, .. } => {
            for argument in arguments {
                collect_value_resources(argument, used);
            }
        }
    }
}

fn collect_array_resources(expression: &AnalyzedArrayExpr, used: &mut UsedResources) {
    match expression {
        AnalyzedArrayExpr::Local(_) => {}
        AnalyzedArrayExpr::Field { base, .. } => collect_struct_resources(base, used),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            collect_array_resources(base, used);
            collect_expression_resources(index, used);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                collect_value_resources(element, used);
            }
        }
        AnalyzedArrayExpr::Push { base, value } => {
            collect_array_resources(base, used);
            collect_value_resources(value, used);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            collect_array_resources(left, used);
            collect_array_resources(right, used);
        }
        AnalyzedArrayExpr::Call { arguments, .. } => {
            for argument in arguments {
                collect_value_resources(argument, used);
            }
        }
    }
}

fn compact_current_resources(program: &mut Program) {
    let entity = program.entity_score_keys.clone();
    let location = program.location_score_keys.clone();
    let global = program.global_score_keys.clone();
    let predicates = program.predicate_conditions.clone();
    compact_resources(program, &entity, &location, &global, &predicates);
}

fn compact_resources(
    program: &mut Program,
    entity: &BTreeSet<String>,
    location: &BTreeSet<String>,
    global: &BTreeSet<String>,
    predicates: &[String],
) {
    let functions: Vec<&Function> = program
        .functions
        .iter()
        .chain(program.hooks.iter().map(|hook| &hook.function))
        .collect();
    let mut used = UsedResources::default();
    for function in functions {
        let resources = used_resources(function);
        used.entity_score_keys.extend(resources.entity_score_keys);
        used.location_score_keys
            .extend(resources.location_score_keys);
        used.global_score_keys.extend(resources.global_score_keys);
        used.predicate_indices.extend(resources.predicate_indices);
    }
    let mut remap = BTreeMap::new();
    let mut conditions = Vec::new();
    for (index, condition) in predicates.iter().enumerate() {
        if used.predicate_indices.contains(&index) {
            remap.insert(index, conditions.len());
            conditions.push(condition.clone());
        }
    }
    program.entity_score_keys = entity
        .intersection(&used.entity_score_keys)
        .cloned()
        .collect();
    program.location_score_keys = location
        .intersection(&used.location_score_keys)
        .cloned()
        .collect();
    program.global_score_keys = global
        .intersection(&used.global_score_keys)
        .cloned()
        .collect();
    program.predicate_conditions = conditions;
    for function in program
        .functions
        .iter_mut()
        .chain(program.hooks.iter_mut().map(|hook| &mut hook.function))
    {
        remap_function_predicates(function, &remap);
    }
}

fn remap_function_predicates(function: &mut Function, remap: &BTreeMap<usize, usize>) {
    for block in &mut function.blocks {
        for operation in &mut block.operations {
            remap_operation_predicates(operation, remap);
        }
        remap_terminator_predicates(&mut block.terminator, remap);
    }
}

fn remap_operation_predicates(operation: &mut Operation, remap: &BTreeMap<usize, usize>) {
    match operation {
        Operation::TellrawParts { parts, .. } | Operation::Actionbar { parts, .. } => {
            for part in parts {
                if let AnalyzedTextPart::Score(value) = part {
                    remap_expression(value, remap);
                }
            }
        }
        Operation::SetLocationScore { value, .. }
        | Operation::SetEntityScore { value, .. }
        | Operation::SetGlobalScore { value, .. }
        | Operation::Let { value, .. }
        | Operation::Assign { value, .. } => remap_expression(value, remap),
        Operation::LetValue { value, .. }
        | Operation::AssignValue { value, .. }
        | Operation::SetField { value, .. } => remap_value(value, remap),
        Operation::SetIndex { index, value, .. } => {
            remap_expression(index, remap);
            remap_value(value, remap);
        }
        Operation::Call { arguments, .. } | Operation::Spawn { arguments, .. } => {
            for argument in arguments {
                remap_value(argument, remap);
            }
        }
        Operation::TaskCancel { task } => remap_expression(task, remap),
        _ => {}
    }
}

fn remap_expression(expression: &mut AnalyzedIntExpr, remap: &BTreeMap<usize, usize>) {
    match expression {
        AnalyzedIntExpr::PredicateMatches { index } => {
            if let Some(target) = remap.get(index) {
                *index = *target;
            }
        }
        AnalyzedIntExpr::Neg(inner)
        | AnalyzedIntExpr::Not(inner)
        | AnalyzedIntExpr::EnumCast { value: inner, .. } => remap_expression(inner, remap),
        AnalyzedIntExpr::StructField { base, .. } => remap_struct(base, remap),
        AnalyzedIntExpr::StructCompare { left, right, .. } => {
            remap_struct(left, remap);
            remap_struct(right, remap);
        }
        AnalyzedIntExpr::ArrayIndex { base, index } => {
            remap_array(base, remap);
            remap_expression(index, remap);
        }
        AnalyzedIntExpr::ArrayLen { base } => remap_array(base, remap),
        AnalyzedIntExpr::ValueCompare { left, right, .. } => {
            remap_value(left, remap);
            remap_value(right, remap);
        }
        AnalyzedIntExpr::Binary { left, right, .. }
        | AnalyzedIntExpr::Compare { left, right, .. }
        | AnalyzedIntExpr::And(left, right)
        | AnalyzedIntExpr::Or(left, right) => {
            remap_expression(left, remap);
            remap_expression(right, remap);
        }
        AnalyzedIntExpr::Call { arguments, .. } => {
            for argument in arguments {
                remap_value(argument, remap);
            }
        }
        _ => {}
    }
}

fn remap_value(value: &mut AnalyzedValueExpr, remap: &BTreeMap<usize, usize>) {
    match value {
        AnalyzedValueExpr::Scalar(expression) => remap_expression(expression, remap),
        AnalyzedValueExpr::Struct(expression) => remap_struct(expression, remap),
        AnalyzedValueExpr::Array(expression) => remap_array(expression, remap),
    }
}

fn remap_struct(expression: &mut AnalyzedStructExpr, remap: &BTreeMap<usize, usize>) {
    match expression {
        AnalyzedStructExpr::Local(_) => {}
        AnalyzedStructExpr::Field { base, .. } => remap_struct(base, remap),
        AnalyzedStructExpr::ArrayElement { base, index } => {
            remap_array(base, remap);
            remap_expression(index, remap);
        }
        AnalyzedStructExpr::Construct { fields, .. } => {
            for field in fields {
                remap_value(&mut field.value, remap);
            }
        }
        AnalyzedStructExpr::Call { arguments, .. } => {
            for argument in arguments {
                remap_value(argument, remap);
            }
        }
    }
}

fn remap_array(expression: &mut AnalyzedArrayExpr, remap: &BTreeMap<usize, usize>) {
    match expression {
        AnalyzedArrayExpr::Local(_) => {}
        AnalyzedArrayExpr::Field { base, .. } => remap_struct(base, remap),
        AnalyzedArrayExpr::Index { base, index } | AnalyzedArrayExpr::Remove { base, index } => {
            remap_array(base, remap);
            remap_expression(index, remap);
        }
        AnalyzedArrayExpr::Literal(elements) => {
            for element in elements {
                remap_value(element, remap);
            }
        }
        AnalyzedArrayExpr::Push { base, value } => {
            remap_array(base, remap);
            remap_value(value, remap);
        }
        AnalyzedArrayExpr::Concat { left, right } => {
            remap_array(left, remap);
            remap_array(right, remap);
        }
        AnalyzedArrayExpr::Call { arguments, .. } => {
            for argument in arguments {
                remap_value(argument, remap);
            }
        }
    }
}

fn remap_terminator_predicates(terminator: &mut Terminator, remap: &BTreeMap<usize, usize>) {
    match terminator {
        Terminator::Branch { condition, .. }
        | Terminator::LoopBranch { condition, .. }
        | Terminator::WaitUntil { condition, .. } => {
            if let AnalyzedCondition::Compare { left, right, .. } = condition {
                remap_expression(left, remap);
                remap_expression(right, remap);
            }
        }
        Terminator::AwaitCall { arguments, .. } => {
            for argument in arguments {
                remap_value(argument, remap);
            }
        }
        Terminator::AwaitTask { task, .. } => remap_expression(task, remap),
        Terminator::ReturnValue { value } => remap_value(value, remap),
        Terminator::Return | Terminator::Suspend { .. } | Terminator::Jump { .. } => {}
    }
}

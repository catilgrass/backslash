//! Call-site signature help over a recovered syntax tree.

use crate::{DocumentTarget, document_source_for};
use lang_frontend::{
    Block, CallArgValue, CallStmt, Condition, ConstExpr, FnDecl, HookDecl, IntExpr, ParamType,
    Path, PredicateExpr, Program, RawBlockItem, RawCommandPart, SelectExpr, SelectorValue, Span,
    Stmt, TextExpr, ValueType, lex, parse,
};

/// One active call signature with parameter labels and the active parameter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocumentSignatureHelp {
    /// Full callable signature shown by the editor.
    pub label: String,
    /// Labels of the individual parameters, in source order.
    pub parameters: Vec<String>,
    /// Zero-based parameter containing the cursor.
    pub active_parameter: u32,
}

#[derive(Clone)]
struct Candidate {
    span: Span,
    callee_end: usize,
    label: String,
    parameters: Vec<String>,
    argument_spans: Vec<Span>,
}

const fn type_name(ty: ValueType) -> &'static str {
    match ty {
        ValueType::Int => "Int",
        ValueType::Void => "Void",
    }
}

const fn param_type_name(ty: ParamType) -> &'static str {
    match ty {
        ParamType::Int => "Int",
        ParamType::Selector => "Selector",
        ParamType::Text => "Text",
        ParamType::ConstInt => "const Int",
    }
}

/// Finds the innermost callable signature containing `offset` for the default target.
#[must_use]
pub fn signature_help(source: &str, offset: usize) -> Option<DocumentSignatureHelp> {
    signature_help_with_target(source, offset, DocumentTarget::default())
}

/// Finds the innermost callable signature containing `offset` for one backend target.
#[must_use]
pub fn signature_help_with_target(
    source: &str,
    offset: usize,
    target: DocumentTarget,
) -> Option<DocumentSignatureHelp> {
    let source = document_source_for(source, target);
    let source = source.as_str();
    let lexed = lex(source);
    let parsed = parse(&lexed.tokens);
    let mut candidates = Vec::new();
    collect_program(&parsed.program, &mut candidates);
    let mut best: Option<&Candidate> = None;
    for candidate in candidates.iter().filter(|candidate| {
        candidate.span.start <= offset
            && offset <= candidate.span.end
            && offset >= candidate.callee_end
    }) {
        if best.is_none_or(|current| {
            candidate.span.end.saturating_sub(candidate.span.start)
                < current.span.end.saturating_sub(current.span.start)
        }) {
            best = Some(candidate);
        }
    }
    let candidate = best?;
    let active = if candidate.parameters.is_empty() {
        0
    } else {
        let index = candidate
            .argument_spans
            .iter()
            .position(|span| offset <= span.end)
            .unwrap_or(candidate.argument_spans.len());
        u32::try_from(index.min(candidate.parameters.len() - 1)).unwrap_or(0)
    };
    Some(DocumentSignatureHelp {
        label: candidate.label.clone(),
        parameters: candidate.parameters.clone(),
        active_parameter: active,
    })
}

fn collect_program(program: &Program, candidates: &mut Vec<Candidate>) {
    for declaration in &program.constants {
        collect_const_expr(&declaration.value, program, candidates);
    }
    for function in &program.functions {
        collect_block(&function.body, program, candidates);
    }
    for hook in &program.hooks {
        if let Some(period) = &hook.period {
            collect_expression(period, program, candidates);
        }
        collect_hook(hook, program, candidates);
    }
}

fn collect_hook(hook: &HookDecl, program: &Program, candidates: &mut Vec<Candidate>) {
    collect_block(&hook.body, program, candidates);
}

fn collect_block(block: &Block, program: &Program, candidates: &mut Vec<Candidate>) {
    for statement in &block.statements {
        collect_statement(statement, program, candidates);
    }
}

fn collect_statement(statement: &Stmt, program: &Program, candidates: &mut Vec<Candidate>) {
    match statement {
        Stmt::Const(declaration) => collect_const_expr(&declaration.value, program, candidates),
        Stmt::Let(declaration) => collect_expression(&declaration.value, program, candidates),
        Stmt::LetText(declaration) => {
            collect_text_expression(&declaration.value, program, candidates);
        }
        Stmt::Assign(declaration) => collect_expression(&declaration.value, program, candidates),
        Stmt::State(declaration) => collect_expression(&declaration.value, program, candidates),
        Stmt::Await(await_statement) => {
            if let Some((label, parameters)) = signature_for_path(&await_statement.callee, program)
            {
                candidates.push(Candidate {
                    span: await_statement.span,
                    callee_end: await_statement.callee.span.end,
                    label,
                    parameters,
                    argument_spans: vec![await_statement.ticks.span()],
                });
            }
            collect_expression(&await_statement.ticks, program, candidates);
        }
        Stmt::Call(call) => collect_call(call, program, candidates),
        Stmt::If(statement) => {
            collect_condition(&statement.condition, program, candidates);
            collect_block(&statement.then_branch, program, candidates);
            if let Some(branch) = &statement.else_branch {
                collect_block(branch, program, candidates);
            }
        }
        Stmt::While(statement) => {
            collect_condition(&statement.condition, program, candidates);
            collect_block(&statement.body, program, candidates);
        }
        Stmt::Return(statement) => {
            if let Some(value) = &statement.value {
                collect_expression(value, program, candidates);
            }
        }
        Stmt::Execute(statement) => {
            if let Some(selector) = &statement.selector {
                collect_selector(selector, program, candidates);
            }
            if let Some(position) = &statement.position {
                for coordinate in position {
                    collect_expression(coordinate, program, candidates);
                }
            }
            if let Some(target) = &statement.at_nearest {
                collect_expression(&target.radius, program, candidates);
            }
            collect_block(&statement.body, program, candidates);
        }
        Stmt::Raw(block) => {
            for item in &block.items {
                if let RawBlockItem::Command(command) = item {
                    for part in &command.parts {
                        if let RawCommandPart::Interpolation { argument, .. } = part {
                            match &argument.value {
                                CallArgValue::Int(expression) => {
                                    collect_expression(expression, program, candidates);
                                }
                                CallArgValue::Select(select) => {
                                    collect_select(select, program, candidates);
                                }
                                CallArgValue::TextExpr(expression) => {
                                    collect_text_expression(expression, program, candidates);
                                }
                                CallArgValue::Selector(_)
                                | CallArgValue::Text(_)
                                | CallArgValue::Nbt(_)
                                | CallArgValue::SelfValue => {}
                            }
                        }
                    }
                }
            }
        }
        Stmt::Proc(_) => {}
    }
}

fn collect_call(call: &CallStmt, program: &Program, candidates: &mut Vec<Candidate>) {
    if let Some((label, parameters)) = signature_for_path(&call.callee, program) {
        candidates.push(Candidate {
            span: call.span,
            callee_end: call.callee.span.end,
            label,
            parameters,
            argument_spans: call.args.iter().map(|argument| argument.span).collect(),
        });
    }
    for argument in &call.args {
        match &argument.value {
            CallArgValue::Int(expression) => collect_expression(expression, program, candidates),
            CallArgValue::Select(select) => collect_select(select, program, candidates),
            CallArgValue::TextExpr(expression) => {
                collect_text_expression(expression, program, candidates);
            }
            CallArgValue::Selector(_)
            | CallArgValue::Text(_)
            | CallArgValue::Nbt(_)
            | CallArgValue::SelfValue => {}
        }
    }
}

fn collect_text_expression(
    expression: &TextExpr,
    program: &Program,
    candidates: &mut Vec<Candidate>,
) {
    match expression {
        TextExpr::Literal { .. } | TextExpr::EntityNbtText { .. } => {}
        TextExpr::Interpolate { value, .. } => collect_expression(value, program, candidates),
        TextExpr::Concat { left, right, .. } => {
            collect_text_expression(left, program, candidates);
            collect_text_expression(right, program, candidates);
        }
    }
}

fn collect_expression(expression: &IntExpr, program: &Program, candidates: &mut Vec<Candidate>) {
    match expression {
        IntExpr::Literal { .. }
        | IntExpr::Constant(_)
        | IntExpr::EntityNbtInt { .. }
        | IntExpr::BlockNbtInt { .. }
        | IntExpr::EntityScore { .. }
        | IntExpr::EntityCount { .. }
        | IntExpr::BlockMatches { .. }
        | IntExpr::PositionInt { .. }
        | IntExpr::LocationScore { .. }
        | IntExpr::GlobalScore { .. }
        | IntExpr::BlockNbtMatches { .. }
        | IntExpr::GameTime { .. }
        | IntExpr::GameRule { .. } => {}
        IntExpr::PredicateMatches { condition, .. } => {
            collect_text_expression(condition, program, candidates);
        }
        IntExpr::Neg { operand, .. } | IntExpr::Group { inner: operand, .. } => {
            collect_expression(operand, program, candidates);
        }
        IntExpr::Binary { left, right, .. } => {
            collect_expression(left, program, candidates);
            collect_expression(right, program, candidates);
        }
        IntExpr::Call { callee, args, span } => {
            if let Some((label, parameters)) = signature_for_path(callee, program) {
                candidates.push(Candidate {
                    span: *span,
                    callee_end: callee.span.end,
                    label,
                    parameters,
                    argument_spans: args.iter().map(|argument| argument.span).collect(),
                });
            }
            for argument in args {
                match &argument.value {
                    CallArgValue::Int(expression) => {
                        collect_expression(expression, program, candidates);
                    }
                    CallArgValue::Select(select) => collect_select(select, program, candidates),
                    CallArgValue::TextExpr(expression) => {
                        collect_text_expression(expression, program, candidates);
                    }
                    CallArgValue::Selector(_)
                    | CallArgValue::Text(_)
                    | CallArgValue::Nbt(_)
                    | CallArgValue::SelfValue => {}
                }
            }
        }
    }
}

fn collect_condition(condition: &Condition, program: &Program, candidates: &mut Vec<Candidate>) {
    if let Condition::Compare { left, right, .. } = condition {
        collect_expression(left, program, candidates);
        collect_expression(right, program, candidates);
    }
}

fn collect_selector(value: &SelectorValue, program: &Program, candidates: &mut Vec<Candidate>) {
    if let SelectorValue::Select(select) = value {
        collect_select(select, program, candidates);
    }
}

fn collect_const_expr(value: &ConstExpr, program: &Program, candidates: &mut Vec<Candidate>) {
    match value {
        ConstExpr::Int(expression) => collect_expression(expression, program, candidates),
        ConstExpr::Text(expression) => collect_text_expression(expression, program, candidates),
        ConstExpr::Selector(selector) => collect_selector(selector, program, candidates),
        ConstExpr::Nbt(_) => {}
    }
}

fn collect_select(select: &SelectExpr, program: &Program, candidates: &mut Vec<Candidate>) {
    collect_predicate(&select.predicate, program, candidates);
}

fn collect_predicate(
    predicate: &PredicateExpr,
    program: &Program,
    candidates: &mut Vec<Candidate>,
) {
    match predicate {
        PredicateExpr::TypeEq { .. }
        | PredicateExpr::TypeNe { .. }
        | PredicateExpr::TagEq { .. }
        | PredicateExpr::TagNe { .. }
        | PredicateExpr::GamemodeEq { .. }
        | PredicateExpr::GamemodeNe { .. }
        | PredicateExpr::NbtEq { .. } => {}
        PredicateExpr::Score { value, .. }
        | PredicateExpr::EntityScore { value, .. }
        | PredicateExpr::Distance { value, .. } => {
            collect_expression(value, program, candidates);
        }
        PredicateExpr::And { left, right, .. } => {
            collect_predicate(left, program, candidates);
            collect_predicate(right, program, candidates);
        }
    }
}

// WORKAROUND: Standard-library signatures are hardcoded because document
// queries use the legacy single-source analysis and do not load the module
// graph. Derive signatures and parameters from source declarations once
// document queries gain target-aware module loading.
fn signature_for_path(path: &Path, program: &Program) -> Option<(String, Vec<String>)> {
    let name = path.joined();
    let builtin = match name.as_str() {
        "tellraw" | "std.exe.tellraw" => {
            Some(("tellraw(selector, text)", vec!["selector", "text"]))
        }
        "fill_relative" | "std.exe.fill_relative" => Some((
            "fill_relative(x1, y1, z1, x2, y2, z2, block)",
            vec!["x1", "y1", "z1", "x2", "y2", "z2", "block"],
        )),
        "translate" | "std.exe.translate" => Some(("translate(x, y, z)", vec!["x", "y", "z"])),
        "actionbar" | "std.exe.actionbar" => {
            Some(("actionbar(selector, text)", vec!["selector", "text"]))
        }
        "play_sound" | "std.exe.play_sound" => Some((
            "play_sound(selector, sound, source, volume, pitch)",
            vec!["selector", "sound", "source", "volume", "pitch"],
        )),
        "set_location_score" | "std.exe.set_location_score" => {
            Some(("set_location_score(key, value)", vec!["key", "value"]))
        }
        "set_entity_score" | "std.exe.set_entity_score" => {
            Some(("set_entity_score(key, value)", vec!["key", "value"]))
        }
        "set_global_score" | "std.exe.set_global_score" => {
            Some(("set_global_score(key, value)", vec!["key", "value"]))
        }
        "wait" | "std.time.wait" => Some(("wait(ticks)", vec!["ticks"])),
        "anchor.spawn" | "std.anchor.spawn" => Some(("anchor.spawn(x, y, z)", vec!["x", "y", "z"])),
        "anchor.destroy" | "std.anchor.destroy" => Some(("anchor.destroy(anchor)", vec!["anchor"])),
        _ => None,
    };
    if let Some((label, parameters)) = builtin {
        return Some((
            label.to_owned(),
            parameters.into_iter().map(str::to_owned).collect(),
        ));
    }
    if path.segments.len() != 1 {
        return None;
    }
    program
        .functions
        .iter()
        .find(|function| function.name.text == path.segments[0].text)
        .map(function_signature)
}

fn function_signature(function: &FnDecl) -> (String, Vec<String>) {
    let parameters = function
        .params
        .iter()
        .map(|parameter| format!("{}: {}", parameter.name.text, param_type_name(parameter.ty)))
        .collect::<Vec<_>>();
    let label = format!(
        "fn {}({}) -> {}",
        function.name.text,
        parameters.join(", "),
        type_name(function.return_type)
    );
    (label, parameters)
}

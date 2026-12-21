//! Call-site signature help over a recovered syntax tree.

use crate::graph::{GraphModules, parse_module_source};
use crate::{DocumentGraph, DocumentTarget, document_source_for};
use lang_frontend::modules::{ModuleId, ResolvedModule};
use lang_frontend::{
    Block, CallArg, CallArgValue, CallStmt, Condition, ConstExpr, FnDecl, HookDecl, IntExpr,
    ParamType, Path, PredicateExpr, Program, RawBlockItem, RawCommandPart, SelectExpr,
    SelectorValue, Span, Stmt, TextExpr, ValueExpr, ValueType, lex, parse_module,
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
    active_offset: usize,
}

struct SignatureContext<'a> {
    program: &'a Program,
    module_graph: Option<&'a GraphModules>,
    current_module: Option<&'a ResolvedModule>,
}

fn type_name(ty: &ValueType) -> String {
    ty.name()
}

fn param_type_name(ty: &ParamType) -> String {
    ty.name()
}

fn type_args_suffix(arguments: &[lang_frontend::TypeRef]) -> String {
    if arguments.is_empty() {
        String::new()
    } else {
        format!(
            "<{}>",
            arguments
                .iter()
                .map(lang_frontend::TypeRef::name)
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn impl_method_type_label(implementation: &lang_frontend::ImplDecl) -> String {
    format!(
        "{}{}",
        implementation.target.joined(),
        type_args_suffix(&implementation.target_args)
    )
}

fn type_params_suffix(function: &FnDecl) -> String {
    if function.type_params.is_empty() {
        String::new()
    } else {
        format!(
            "<{}>",
            function
                .type_params
                .iter()
                .map(|parameter| parameter.name.text.clone())
                .collect::<Vec<_>>()
                .join(", ")
        )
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
    let parsed = parse_module(&lexed.tokens);
    let context = SignatureContext {
        program: &parsed.program,
        module_graph: None,
        current_module: None,
    };
    signature_help_for_program(&context, offset)
}

/// Finds the innermost callable signature containing `offset` for one graph document.
#[must_use]
pub fn signature_help_in_graph(
    graph: &DocumentGraph,
    document_path: &str,
    offset: usize,
    target: DocumentTarget,
) -> Option<DocumentSignatureHelp> {
    let file = graph.file(document_path)?;
    let modules = GraphModules::resolve(graph, target);
    let current = modules.module_by_path(document_path);
    let program = current.map_or_else(
        || parse_module_source(&file.source, target),
        |module| module.program.clone(),
    );
    let context = SignatureContext {
        program: &program,
        module_graph: Some(&modules),
        current_module: current,
    };
    signature_help_for_program(&context, offset)
}

fn signature_help_for_program(
    context: &SignatureContext<'_>,
    offset: usize,
) -> Option<DocumentSignatureHelp> {
    let mut candidates = Vec::new();
    collect_program(context, &mut candidates);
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
        let index = (index + candidate.active_offset).min(candidate.parameters.len() - 1);
        u32::try_from(index).unwrap_or(0)
    };
    Some(DocumentSignatureHelp {
        label: candidate.label.clone(),
        parameters: candidate.parameters.clone(),
        active_parameter: active,
    })
}

fn collect_program(context: &SignatureContext<'_>, candidates: &mut Vec<Candidate>) {
    for declaration in &context.program.constants {
        collect_const_expr(&declaration.value, context, candidates);
    }
    for function in &context.program.functions {
        collect_block(&function.body, context, candidates);
    }
    for implementation in &context.program.impls {
        for method in &implementation.methods {
            collect_block(&method.body, context, candidates);
        }
    }
    for declaration in &context.program.traits {
        for method in &declaration.methods {
            collect_block(&method.body, context, candidates);
        }
    }
    for hook in &context.program.hooks {
        if let Some(period) = &hook.period {
            collect_expression(period, context, candidates);
        }
        collect_hook(hook, context, candidates);
    }
}

fn collect_hook(hook: &HookDecl, context: &SignatureContext<'_>, candidates: &mut Vec<Candidate>) {
    collect_block(&hook.body, context, candidates);
}

fn collect_block(block: &Block, context: &SignatureContext<'_>, candidates: &mut Vec<Candidate>) {
    for statement in &block.statements {
        collect_statement(statement, context, candidates);
    }
}

fn collect_statement(
    statement: &Stmt,
    context: &SignatureContext<'_>,
    candidates: &mut Vec<Candidate>,
) {
    match statement {
        Stmt::Const(declaration) => collect_const_expr(&declaration.value, context, candidates),
        Stmt::Let(declaration) => collect_value_expression(&declaration.value, context, candidates),
        Stmt::LetText(declaration) => {
            collect_text_expression(&declaration.value, context, candidates);
        }
        Stmt::Assign(declaration) => {
            collect_value_expression(&declaration.value, context, candidates);
        }
        Stmt::State(declaration) => collect_expression(&declaration.value, context, candidates),
        Stmt::Await(await_statement) => {
            if let Some((label, parameters)) = context.signature_for_path(&await_statement.callee) {
                candidates.push(Candidate {
                    span: await_statement.span,
                    callee_end: await_statement.callee.span.end,
                    label,
                    parameters,
                    argument_spans: vec![await_statement.ticks.span()],
                    active_offset: 0,
                });
            }
            collect_expression(&await_statement.ticks, context, candidates);
        }
        Stmt::Call(call) => collect_call(call, context, candidates),
        Stmt::If(statement) => {
            collect_condition(&statement.condition, context, candidates);
            collect_block(&statement.then_branch, context, candidates);
            if let Some(branch) = &statement.else_branch {
                collect_block(branch, context, candidates);
            }
        }
        Stmt::While(statement) => {
            collect_condition(&statement.condition, context, candidates);
            collect_block(&statement.body, context, candidates);
        }
        Stmt::Return(statement) => {
            if let Some(value) = &statement.value {
                collect_value_expression(value, context, candidates);
            }
        }
        Stmt::Execute(statement) => {
            if let Some(selector) = &statement.selector {
                collect_selector(selector, context, candidates);
            }
            if let Some(position) = &statement.position {
                for coordinate in position {
                    collect_expression(coordinate, context, candidates);
                }
            }
            if let Some(target) = &statement.at_nearest {
                collect_expression(&target.radius, context, candidates);
            }
            collect_block(&statement.body, context, candidates);
        }
        Stmt::Raw(block) => {
            for item in &block.items {
                if let RawBlockItem::Command(command) = item {
                    for part in &command.parts {
                        if let RawCommandPart::Interpolation { argument, .. } = part {
                            match &argument.value {
                                CallArgValue::Int(expression) => {
                                    collect_expression(expression, context, candidates);
                                }
                                CallArgValue::Bool(condition) => {
                                    collect_condition(condition, context, candidates);
                                }
                                CallArgValue::Select(select) => {
                                    collect_select(select, context, candidates);
                                }
                                CallArgValue::TextExpr(expression) => {
                                    collect_text_expression(expression, context, candidates);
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

fn collect_call(call: &CallStmt, context: &SignatureContext<'_>, candidates: &mut Vec<Candidate>) {
    let argument_spans = call.args.iter().map(|argument| argument.span).collect();
    if call.associated && call.callee.segments.len() >= 2 {
        if let Some((name, type_segments)) = call.callee.segments.split_last() {
            let type_path = Path {
                segments: type_segments.to_vec(),
                span: call
                    .callee
                    .segments
                    .first()
                    .zip(type_segments.last())
                    .map_or(call.callee.span, |(first, last)| first.span.join(last.span)),
            };
            if let Some((label, parameters, active_offset)) =
                context.associated_signature(&type_path, &name.text)
            {
                candidates.push(Candidate {
                    span: call.span,
                    callee_end: name.span.end,
                    label,
                    parameters,
                    argument_spans,
                    active_offset,
                });
            }
        }
    } else if let Some((label, parameters)) = context.signature_for_path(&call.callee) {
        candidates.push(Candidate {
            span: call.span,
            callee_end: call.callee.span.end,
            label,
            parameters,
            argument_spans,
            active_offset: 0,
        });
    } else if call.callee.segments.len() >= 2
        && let Some(name) = call.callee.segments.last()
        && let Some((label, parameters, active_offset)) =
            context.method_signature_by_name(&name.text)
    {
        candidates.push(Candidate {
            span: call.span,
            callee_end: name.span.end,
            label,
            parameters,
            argument_spans,
            active_offset,
        });
    }
    for argument in &call.args {
        collect_call_argument(argument, context, candidates);
    }
}

fn collect_call_argument(
    argument: &CallArg,
    context: &SignatureContext<'_>,
    candidates: &mut Vec<Candidate>,
) {
    match &argument.value {
        CallArgValue::Int(expression) => collect_expression(expression, context, candidates),
        CallArgValue::Bool(condition) => collect_condition(condition, context, candidates),
        CallArgValue::Select(select) => collect_select(select, context, candidates),
        CallArgValue::TextExpr(expression) => {
            collect_text_expression(expression, context, candidates);
        }
        CallArgValue::Selector(_)
        | CallArgValue::Text(_)
        | CallArgValue::Nbt(_)
        | CallArgValue::SelfValue => {}
    }
}

fn collect_text_expression(
    expression: &TextExpr,
    context: &SignatureContext<'_>,
    candidates: &mut Vec<Candidate>,
) {
    match expression {
        TextExpr::Literal { .. } | TextExpr::EntityNbtText { .. } => {}
        TextExpr::Interpolate { value, .. } => collect_expression(value, context, candidates),
        TextExpr::Concat { left, right, .. } => {
            collect_text_expression(left, context, candidates);
            collect_text_expression(right, context, candidates);
        }
    }
}

#[allow(clippy::too_many_lines)]
fn collect_expression(
    expression: &IntExpr,
    context: &SignatureContext<'_>,
    candidates: &mut Vec<Candidate>,
) {
    match expression {
        IntExpr::Literal { .. }
        | IntExpr::BoolLiteral { .. }
        | IntExpr::EnumVariant { .. }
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
        IntExpr::ArrayLiteral { elements, .. } => {
            for element in elements {
                collect_value_expression(element, context, candidates);
            }
        }
        IntExpr::Index { base, index, .. } => {
            collect_expression(base, context, candidates);
            collect_expression(index, context, candidates);
        }
        IntExpr::Field { base, .. } => collect_expression(base, context, candidates),
        IntExpr::MethodCall {
            receiver,
            method,
            args,
            span,
            ..
        } => {
            collect_expression(receiver, context, candidates);
            if let Some((label, parameters, active_offset)) =
                context.method_signature_by_name(&method.text)
            {
                candidates.push(Candidate {
                    span: *span,
                    callee_end: method.span.end,
                    label,
                    parameters,
                    argument_spans: args.iter().map(ValueExpr::span).collect(),
                    active_offset,
                });
            }
            for argument in args {
                collect_value_expression(argument, context, candidates);
            }
        }
        IntExpr::PredicateMatches { condition, .. } => {
            collect_text_expression(condition, context, candidates);
        }
        IntExpr::StructLiteral { fields, .. } => {
            for field in fields {
                collect_value_expression(&field.value, context, candidates);
            }
        }
        IntExpr::Neg { operand, .. }
        | IntExpr::Group { inner: operand, .. }
        | IntExpr::Cast { value: operand, .. } => {
            collect_expression(operand, context, candidates);
        }
        IntExpr::Binary { left, right, .. } => {
            collect_expression(left, context, candidates);
            collect_expression(right, context, candidates);
        }
        IntExpr::Call {
            callee, args, span, ..
        } => {
            let argument_spans: Vec<Span> = args.iter().map(|argument| argument.span).collect();
            if let Some((label, parameters)) = context.signature_for_path(callee) {
                candidates.push(Candidate {
                    span: *span,
                    callee_end: callee.span.end,
                    label,
                    parameters,
                    argument_spans,
                    active_offset: 0,
                });
            } else if callee.segments.len() >= 2
                && let Some(name) = callee.segments.last()
                && let Some((label, parameters, active_offset)) =
                    context.method_signature_by_name(&name.text)
            {
                candidates.push(Candidate {
                    span: *span,
                    callee_end: name.span.end,
                    label,
                    parameters,
                    argument_spans,
                    active_offset,
                });
            }
            for argument in args {
                collect_call_argument(argument, context, candidates);
            }
        }
        IntExpr::AssociatedCall {
            type_path,
            name,
            args,
            span,
            ..
        } => {
            if let Some((label, parameters, active_offset)) =
                context.associated_signature(type_path, &name.text)
            {
                candidates.push(Candidate {
                    span: *span,
                    callee_end: name.span.end,
                    label,
                    parameters,
                    argument_spans: args.iter().map(|argument| argument.span).collect(),
                    active_offset,
                });
            }
            for argument in args {
                collect_call_argument(argument, context, candidates);
            }
        }
    }
}

fn collect_value_expression(
    expression: &ValueExpr,
    context: &SignatureContext<'_>,
    candidates: &mut Vec<Candidate>,
) {
    match expression {
        ValueExpr::Int(expression) => collect_expression(expression, context, candidates),
        ValueExpr::Bool(condition) => collect_condition(condition, context, candidates),
    }
}

fn collect_condition(
    condition: &Condition,
    context: &SignatureContext<'_>,
    candidates: &mut Vec<Candidate>,
) {
    match condition {
        Condition::Bool { .. } => {}
        Condition::Compare { left, right, .. } => {
            collect_expression(left, context, candidates);
            collect_expression(right, context, candidates);
        }
        Condition::Value { expression, .. } => {
            collect_expression(expression, context, candidates);
        }
        Condition::Not { operand, .. } => collect_condition(operand, context, candidates),
        Condition::And { left, right, .. } | Condition::Or { left, right, .. } => {
            collect_condition(left, context, candidates);
            collect_condition(right, context, candidates);
        }
    }
}

fn collect_selector(
    value: &SelectorValue,
    context: &SignatureContext<'_>,
    candidates: &mut Vec<Candidate>,
) {
    if let SelectorValue::Select(select) = value {
        collect_select(select, context, candidates);
    }
}

fn collect_const_expr(
    value: &ConstExpr,
    context: &SignatureContext<'_>,
    candidates: &mut Vec<Candidate>,
) {
    match value {
        ConstExpr::Int(expression) => collect_expression(expression, context, candidates),
        ConstExpr::Bool(condition) => collect_condition(condition, context, candidates),
        ConstExpr::Text(expression) => collect_text_expression(expression, context, candidates),
        ConstExpr::Selector(selector) => collect_selector(selector, context, candidates),
        ConstExpr::Nbt(_) => {}
    }
}

fn collect_select(
    select: &SelectExpr,
    context: &SignatureContext<'_>,
    candidates: &mut Vec<Candidate>,
) {
    collect_predicate(&select.predicate, context, candidates);
}

fn collect_predicate(
    predicate: &PredicateExpr,
    context: &SignatureContext<'_>,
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
            collect_expression(value, context, candidates);
        }
        PredicateExpr::And { left, right, .. } => {
            collect_predicate(left, context, candidates);
            collect_predicate(right, context, candidates);
        }
    }
}

impl SignatureContext<'_> {
    fn signature_for_path(&self, path: &Path) -> Option<(String, Vec<String>)> {
        if self.module_graph.is_some() {
            if let Some(signature) = self.module_signature(path) {
                return Some(signature);
            }
            if let Some(signature) = self.local_signature(path) {
                return Some(signature);
            }
            return builtin_signature(path);
        }
        if let Some(signature) = builtin_signature(path) {
            return Some(signature);
        }
        self.local_signature(path)
    }

    fn local_signature(&self, path: &Path) -> Option<(String, Vec<String>)> {
        if path.segments.len() != 1 {
            return None;
        }
        self.program
            .functions
            .iter()
            .find(|function| function.name.text == path.segments[0].text)
            .map(function_signature)
    }

    fn local_method_for_type(&self, type_path: &Path, name: &str) -> Option<(String, &FnDecl)> {
        let type_label = type_path.joined();
        let type_name = type_path.segments.last()?.text.as_str();
        for implementation in &self.program.impls {
            let matches = implementation.target.joined() == type_label
                || (type_path.segments.len() == 1
                    && implementation
                        .target
                        .segments
                        .last()
                        .is_some_and(|segment| segment.text == type_name));
            if !matches {
                continue;
            }
            if let Some(method) = implementation
                .methods
                .iter()
                .find(|method| method.name.text == name)
            {
                return Some((impl_method_type_label(implementation), method));
            }
        }
        None
    }

    fn associated_signature(
        &self,
        type_path: &Path,
        name: &str,
    ) -> Option<(String, Vec<String>, usize)> {
        let type_label = type_path.joined();
        if let Some((label, method)) = self.local_method_for_type(type_path, name) {
            return Some(method_signature(&label, method));
        }
        if let Some(declaration) = self.program.traits.iter().find(|declaration| {
            type_path.segments.len() == 1 && declaration.name.text == type_path.segments[0].text
        }) && let Some(method) = declaration
            .methods
            .iter()
            .find(|method| method.name.text == name)
        {
            return Some(method_signature(&declaration.name.text, method));
        }
        let graph = self.module_graph?;
        let current = self.current_module?;
        let type_name = type_path.segments.last()?.text.as_str();
        let definer = if type_path.segments.len() == 1 {
            if current
                .program
                .structs
                .iter()
                .any(|structure| structure.name.text == type_name)
                || current
                    .program
                    .enums
                    .iter()
                    .any(|enumeration| enumeration.name.text == type_name)
            {
                current.id.clone()
            } else {
                current.imported_type_names.get(type_name)?.clone()
            }
        } else if type_path.segments.len() == 3 {
            ModuleId {
                namespace: type_path.segments[0].text.clone(),
                stem: type_path.segments[1].text.clone(),
            }
        } else {
            return None;
        };
        if let Some((_, method)) = graph.method_declaration(&definer, type_name, name) {
            return Some(method_signature(&type_label, method));
        }
        let (_, method) = graph.trait_method_declaration(&definer, type_name, name)?;
        Some(method_signature(&type_label, method))
    }

    fn method_signature_by_name(&self, name: &str) -> Option<(String, Vec<String>, usize)> {
        for implementation in &self.program.impls {
            if let Some(method) = implementation
                .methods
                .iter()
                .find(|method| method.name.text == name)
            {
                return Some(method_signature(
                    &impl_method_type_label(implementation),
                    method,
                ));
            }
        }
        for declaration in &self.program.traits {
            if let Some(method) = declaration
                .methods
                .iter()
                .find(|method| method.name.text == name)
            {
                return Some(method_signature(&declaration.name.text, method));
            }
        }
        let graph = self.module_graph?;
        if let Some((_, type_name, method)) = graph.method_by_name(name) {
            return Some(method_signature(type_name, method));
        }
        let (_, trait_name, method) = graph.trait_method_by_name(name)?;
        Some(method_signature(trait_name, method))
    }

    fn module_signature(&self, path: &Path) -> Option<(String, Vec<String>)> {
        let graph = self.module_graph?;
        if path.segments.len() == 1 {
            let current = self.current_module?;
            let (_, function) = graph.imported_function(current, &path.segments[0].text)?;
            return Some(function_signature(function));
        }
        if path.segments.len() == 3 {
            let id = ModuleId {
                namespace: path.segments[0].text.clone(),
                stem: path.segments[1].text.clone(),
            };
            let (_, function) = graph.exported_function(&id, &path.segments[2].text)?;
            return Some(function_signature(function));
        }
        None
    }
}

// WORKAROUND: Compiler-owned standard APIs have no source declarations and keep
// their documented signatures here. Module-graph queries resolve source-backed
// standard-library signatures before consulting this fallback.
fn builtin_signature(path: &Path) -> Option<(String, Vec<String>)> {
    let name = path.joined();
    let builtin = match name.as_str() {
        "tellraw" | "std.exe.tellraw" => ("tellraw(selector, text)", vec!["selector", "text"]),
        "fill_relative" | "std.exe.fill_relative" => (
            "fill_relative(x1, y1, z1, x2, y2, z2, block)",
            vec!["x1", "y1", "z1", "x2", "y2", "z2", "block"],
        ),
        "translate" | "std.exe.translate" => ("translate(x, y, z)", vec!["x", "y", "z"]),
        "actionbar" | "std.exe.actionbar" => {
            ("actionbar(selector, text)", vec!["selector", "text"])
        }
        "play_sound" | "std.exe.play_sound" => (
            "play_sound(selector, sound, source, volume, pitch)",
            vec!["selector", "sound", "source", "volume", "pitch"],
        ),
        "set_location_score" | "std.exe.set_location_score" => {
            ("set_location_score(key, value)", vec!["key", "value"])
        }
        "set_entity_score" | "std.exe.set_entity_score" => {
            ("set_entity_score(key, value)", vec!["key", "value"])
        }
        "set_global_score" | "std.exe.set_global_score" => {
            ("set_global_score(key, value)", vec!["key", "value"])
        }
        "wait" | "std.time.wait" => ("wait(ticks)", vec!["ticks"]),
        "anchor.spawn" | "std.anchor.spawn" => ("anchor.spawn(x, y, z)", vec!["x", "y", "z"]),
        "anchor.destroy" | "std.anchor.destroy" => ("anchor.destroy(anchor)", vec!["anchor"]),
        _ => return None,
    };
    Some((
        builtin.0.to_owned(),
        builtin.1.into_iter().map(str::to_owned).collect(),
    ))
}

fn function_signature(function: &FnDecl) -> (String, Vec<String>) {
    let parameters = function
        .params
        .iter()
        .map(|parameter| {
            format!(
                "{}: {}",
                parameter.name.text,
                param_type_name(&parameter.ty)
            )
        })
        .collect::<Vec<_>>();
    let label = format!(
        "fn {}{}({}) -> {}",
        function.name.text,
        type_params_suffix(function),
        parameters.join(", "),
        type_name(&function.return_type)
    );
    (label, parameters)
}

fn method_signature(type_label: &str, method: &FnDecl) -> (String, Vec<String>, usize) {
    let mut parameters = Vec::new();
    let active_offset = if method.receiver.is_some() {
        parameters.push("self".to_owned());
        1
    } else {
        0
    };
    parameters.extend(method.params.iter().map(|parameter| {
        format!(
            "{}: {}",
            parameter.name.text,
            param_type_name(&parameter.ty)
        )
    }));
    let label = format!(
        "fn {}::{}{}({}) -> {}",
        type_label,
        method.name.text,
        type_params_suffix(method),
        parameters.join(", "),
        type_name(&method.return_type)
    );
    (label, parameters, active_offset)
}

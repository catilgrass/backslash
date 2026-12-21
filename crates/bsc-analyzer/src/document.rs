//! Read-only document queries for editor clients.

use crate::graph::{GraphModules, parse_module_source};
use crate::{
    CompileFilesOutput, CompileOptions, CompileOutput, DocumentTarget, SourceFile,
    compile_source_modules_with_options, compile_with_options, document_source_for,
};
use lang_frontend::modules::{ModuleId, ResolvedModule, canonical_bool_source};
use lang_frontend::{
    Block, CallArg, CallArgValue, CallStmt, CheckedType, Condition, ConstDecl, ConstExpr,
    Diagnostic, EnumDecl, ExecuteClause, ExecuteStmt, FnDecl, HookDecl, ImplDecl, IntExpr, Name,
    NbtExpr, ParamType, Path, PredicateExpr, Program, RawBlockItem, RawCommandPart, SelectExpr,
    SelectorOperand, SelectorValue, Span, StateDecl, Stmt, StructDecl, TextExpr, TextOperand,
    TokenKind, TraitDecl, TypeParamDecl, TypeRef, ValueExpr, ValueType, WhileStmt, codes, lex,
    parse, public_overload_name_for_types, type_identity_key,
};
use std::collections::{BTreeMap, BTreeSet};

/// A declaration shown in an editor outline.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocumentSymbol {
    /// Display name of the declaration.
    pub name: String,
    /// Optional short annotation such as a hook event or function signature.
    pub detail: Option<String>,
    /// Declaration category.
    pub kind: DocumentSymbolKind,
    /// Source span covering the whole declaration.
    pub range: Span,
    /// Source span covering the name used for selection and highlighting.
    pub selection_range: Span,
    /// Nested declarations in source order.
    pub children: Vec<Self>,
}

/// Categories returned by [`analyze_document`] for an editor outline.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DocumentSymbolKind {
    /// The namespace declaration.
    Namespace,
    /// A `use` declaration.
    Use,
    /// A compile-time constant declaration.
    Constant,
    /// A unit enum declaration.
    Enum,
    /// A unit enum variant.
    EnumMember,
    /// A struct declaration.
    Struct,
    /// A struct field declaration.
    Field,
    /// A trait declaration.
    Trait,
    /// A trait associated type declaration or implementation.
    AssociatedType,
    /// A function declaration.
    Function,
    /// A function parameter or hook binding.
    Parameter,
    /// A hook declaration.
    Hook,
    /// A hook-persistent state declaration.
    State,
    /// A runtime local declaration.
    Variable,
}

/// A named declaration with the byte range where its name is visible.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocumentDefinition {
    /// Spelling used for lookup, completion, and hover.
    pub name: String,
    /// Declaration category.
    pub kind: DocumentSymbolKind,
    /// Byte span of the defining identifier.
    pub range: Span,
    /// Owning source path when the declaration is imported from another module.
    ///
    /// `None` means the declaration belongs to the queried document.
    pub path: Option<String>,
    /// Byte range in which references can resolve to this declaration.
    pub scope: Span,
    /// First byte from which a reference can see this declaration.
    pub visible_from: usize,
    /// Short human-readable signature or declaration description.
    pub detail: String,
}

/// One identifier occurrence that can be queried by an editor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DocumentOccurrence {
    /// Identifier spelling at the occurrence.
    pub name: String,
    /// Byte span of the identifier occurrence.
    pub span: Span,
    /// Definition range (`DocumentDefinition::range`) when resolved.
    pub target: Option<Span>,
    /// Owning source path when `target` is in another module.
    pub target_path: Option<String>,
    /// Declaration category of a resolved target when known.
    pub target_kind: Option<DocumentSymbolKind>,
    /// Known builtin, imported-target, or pseudo-binding description.
    pub detail: Option<String>,
}

/// Diagnostics plus the syntax-level outline for one source snapshot.
#[derive(Clone, Debug, Default)]
pub struct DocumentAnalysis {
    /// Compiler diagnostics for this snapshot.
    pub diagnostics: Vec<Diagnostic>,
    /// Recovered document symbols in source order.
    pub symbols: Vec<DocumentSymbol>,
    /// Named declarations used for hover, definition, and completion.
    pub definitions: Vec<DocumentDefinition>,
    /// Imported declarations visible in this document.
    pub imported_definitions: Vec<DocumentDefinition>,
    /// Resolved identifier occurrences in the source.
    pub occurrences: Vec<DocumentOccurrence>,
    /// Compiler result for this document.
    ///
    /// Single-source queries populate `pack` when compilation succeeds;
    /// module-graph queries populate per-document diagnostics and leave it unset.
    pub compile: CompileOutput,
}

/// A root source and its included module sources for editor queries.
#[derive(Clone, Debug)]
pub struct DocumentGraph {
    root: SourceFile,
    includes: Vec<SourceFile>,
}

impl DocumentGraph {
    /// Creates a document graph from a root and its included module sources.
    #[must_use]
    pub const fn new(root: SourceFile, includes: Vec<SourceFile>) -> Self {
        Self { root, includes }
    }

    /// Returns the compilation root.
    #[must_use]
    pub const fn root(&self) -> &SourceFile {
        &self.root
    }

    /// Returns the included module sources.
    #[must_use]
    pub fn includes(&self) -> &[SourceFile] {
        &self.includes
    }

    /// Returns the source with the given display path.
    #[must_use]
    pub fn file(&self, path: &str) -> Option<&SourceFile> {
        std::iter::once(&self.root)
            .chain(self.includes.iter())
            .find(|file| file.path == path)
    }

    /// Iterates the root followed by the included module sources.
    pub fn files(&self) -> impl Iterator<Item = &SourceFile> {
        std::iter::once(&self.root).chain(self.includes.iter())
    }
}

/// Per-document query data for one module graph.
#[derive(Clone, Debug, Default)]
pub struct DocumentGraphAnalysis {
    documents: BTreeMap<String, DocumentAnalysis>,
}

impl DocumentGraphAnalysis {
    /// Returns the analysis for one source path.
    #[must_use]
    pub fn document(&self, path: &str) -> Option<&DocumentAnalysis> {
        self.documents.get(path)
    }

    /// Iterates analyses in source path order.
    pub fn documents(&self) -> impl Iterator<Item = (&str, &DocumentAnalysis)> {
        self.documents
            .iter()
            .map(|(path, analysis)| (path.as_str(), analysis))
    }
}

/// Lexical context at a byte offset, used to keep completion out of inert text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompletionContext {
    /// Ordinary source where declarations, keywords and builtins may complete.
    Code,
    /// Inside a string literal or an unterminated string.
    String,
    /// Inside a `//` line comment.
    Comment,
}

/// Classifies the lexical context at `offset` without parsing an incomplete file.
///
/// This default-target entry point evaluates target-conditional source for the
/// default Java Edition 1.20.1 target.
#[must_use]
pub fn completion_context(source: &str, offset: usize) -> CompletionContext {
    completion_context_with_target(source, offset, DocumentTarget::default())
}

/// Classifies the lexical context at `offset` for one backend target.
#[must_use]
pub fn completion_context_with_target(
    source: &str,
    offset: usize,
    target: DocumentTarget,
) -> CompletionContext {
    let source = document_source_for(source, target);
    let source = source.as_str();
    let offset = offset.min(source.len());
    let lexed = lex(source);
    for token in &lexed.tokens {
        if matches!(
            token.kind,
            TokenKind::Text(_)
                | TokenKind::Json(_)
                | TokenKind::NbtText(_)
                | TokenKind::Selector(_)
        ) && token.span.start < offset
            && offset < token.span.end
        {
            return CompletionContext::String;
        }
    }
    for diagnostic in &lexed.diagnostics {
        if diagnostic.code == codes::UNTERMINATED_STRING
            && diagnostic.span.start < offset
            && offset <= diagnostic.span.end
        {
            return CompletionContext::String;
        }
    }
    let line_start = source[..offset].rfind('\n').map_or(0, |index| index + 1);
    for (index, _) in source[line_start..offset].match_indices("//") {
        let candidate = line_start + index;
        if !lexed
            .tokens
            .iter()
            .any(|token| token.span.start <= candidate && candidate < token.span.end)
        {
            return CompletionContext::Comment;
        }
    }
    CompletionContext::Code
}

/// Returns multiline declaration and control-block spans for the default target.
#[must_use]
pub fn folding_spans(source: &str) -> Vec<Span> {
    folding_spans_with_target(source, DocumentTarget::default())
}

/// Returns multiline declaration and control-block spans for one backend target.
#[must_use]
pub fn folding_spans_with_target(source: &str, target: DocumentTarget) -> Vec<Span> {
    let program = parse_module_source(source, target);
    let mut spans = Vec::new();
    for function in &program.functions {
        spans.push(function.span);
        collect_block_folding(&function.body, &mut spans);
    }
    for implementation in &program.impls {
        for method in &implementation.methods {
            spans.push(method.span);
            collect_block_folding(&method.body, &mut spans);
        }
    }
    for hook in &program.hooks {
        spans.push(hook.span);
        collect_block_folding(&hook.body, &mut spans);
    }
    for declaration in &program.constants {
        spans.push(declaration.span);
    }
    spans.sort_by_key(|span| (span.start, span.end));
    spans.dedup();
    spans
}

/// Returns spans for consecutive `//` line-comment blocks.
///
/// A block ends at the first non-comment line, including blank lines. Single
/// line comments are returned too; the LSP adapter filters single-line ranges.
#[must_use]
pub fn comment_folding_spans(source: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut block_start: Option<usize> = None;
    let mut block_end = 0_usize;
    let mut offset = 0_usize;
    for line in source.split_inclusive('\n') {
        let line_end = offset + line.len();
        let content_end = offset + line.trim_end_matches(['\r', '\n']).len();
        let content = &source[offset..content_end];
        let trimmed = content.trim_start();
        if trimmed.starts_with("//") {
            if block_start.is_none() {
                block_start = Some(content_end - trimmed.len());
            }
            block_end = content_end;
        } else if let Some(start) = block_start.take()
            && block_end > start
        {
            spans.push(Span::new(start, block_end));
        }
        offset = line_end;
    }
    if let Some(start) = block_start
        && block_end > start
    {
        spans.push(Span::new(start, block_end));
    }
    spans
}

fn collect_block_folding(block: &Block, spans: &mut Vec<Span>) {
    for statement in &block.statements {
        match statement {
            Stmt::If(statement) => {
                spans.push(statement.span);
                collect_block_folding(&statement.then_branch, spans);
                if let Some(branch) = &statement.else_branch {
                    collect_block_folding(branch, spans);
                }
            }
            Stmt::While(statement) => {
                spans.push(statement.span);
                collect_block_folding(&statement.body, spans);
            }
            Stmt::Execute(statement) => {
                spans.push(statement.span);
                collect_block_folding(&statement.body, spans);
            }
            Stmt::Const(declaration) => spans.push(declaration.span),
            _ => {}
        }
    }
}

/// Compiles one source snapshot for the default target and provides editor query data.
///
/// The diagnostics and pack are the same compiler result used by the CLI.
/// Symbols are recovered from the parser output, so an outline remains
/// available while the document has syntax or semantic errors.
#[must_use]
pub fn analyze_document(source: &str) -> DocumentAnalysis {
    analyze_document_with_target(source, DocumentTarget::default())
}

/// Compiles one source snapshot for one backend target and provides editor query data.
///
/// Target-conditional source and diagnostics use the selected profile and exact
/// backend version.
#[must_use]
pub fn analyze_document_with_target(source: &str, target: DocumentTarget) -> DocumentAnalysis {
    let compile = compile_with_options(
        source,
        CompileOptions {
            profile: target.profile(),
            target_version: Some(target.version()),
            ..CompileOptions::default()
        },
    );
    let active_source = document_source_for(source, target);
    let lexed = lex(&active_source);
    let parsed = parse(&lexed.tokens);
    let mut symbols = collect_program(&parsed.program);
    symbols.sort_by_key(|symbol| (symbol.range.start, symbol.range.end));
    let resolution = resolve_document(&parsed.program, active_source.as_str(), target, None);
    DocumentAnalysis {
        diagnostics: compile.diagnostics.clone(),
        symbols,
        definitions: resolution.definitions,
        imported_definitions: resolution.imported_definitions,
        occurrences: resolution.occurrences,
        compile,
    }
}

/// Analyzes one document in a source module graph for editor queries.
///
/// Returns `None` when `document_path` is not present in the graph. Diagnostics
/// are filtered to that source, and external declarations are resolved through
/// the graph's imports. The complete project pack is not populated in the
/// returned [`DocumentAnalysis::compile`].
#[must_use]
pub fn analyze_document_in_graph(
    graph: &DocumentGraph,
    document_path: &str,
    target: DocumentTarget,
) -> Option<DocumentAnalysis> {
    let file = graph.file(document_path)?;
    let modules = GraphModules::resolve(graph, target);
    let compile = compile_source_graph(graph, target);
    Some(analyze_graph_document(
        &modules,
        target,
        file,
        &compile.diagnostics,
    ))
}

/// Analyzes every root and included source in a module graph.
///
/// Each returned analysis has diagnostics and resolved targets for its own
/// source. Standard-library sources are resolved on demand but are not included
/// in the returned document map. Complete project packs are not populated in
/// the per-document [`DocumentAnalysis::compile`] values.
#[must_use]
pub fn analyze_document_graph(
    graph: &DocumentGraph,
    target: DocumentTarget,
) -> DocumentGraphAnalysis {
    let modules = GraphModules::resolve(graph, target);
    let compile = compile_source_graph(graph, target);
    let mut documents = BTreeMap::new();
    for file in graph.files() {
        let analysis = analyze_graph_document(&modules, target, file, &compile.diagnostics);
        documents.insert(file.path.clone(), analysis);
    }
    DocumentGraphAnalysis { documents }
}

fn compile_source_graph(graph: &DocumentGraph, target: DocumentTarget) -> CompileFilesOutput {
    compile_source_modules_with_options(
        graph.root(),
        graph.includes(),
        CompileOptions {
            profile: target.profile(),
            target_version: Some(target.version()),
            ..CompileOptions::default()
        },
    )
}

fn analyze_graph_document(
    modules: &GraphModules,
    target: DocumentTarget,
    file: &SourceFile,
    diagnostics: &[crate::SourceDiagnostic],
) -> DocumentAnalysis {
    let current = modules.module_by_path(&file.path);
    let program = current.map_or_else(
        || parse_module_source(&file.source, target),
        |module| module.program.clone(),
    );
    let mut symbols = collect_program(&program);
    symbols.sort_by_key(|symbol| (symbol.range.start, symbol.range.end));
    let resolution = resolve_document(
        &program,
        &file.source,
        target,
        Some(ModuleDocumentContext {
            graph: modules,
            current,
        }),
    );
    let document_diagnostics: Vec<Diagnostic> = diagnostics
        .iter()
        .filter(|item| item.path == file.path)
        .map(|item| item.diagnostic.clone())
        .collect();
    DocumentAnalysis {
        diagnostics: document_diagnostics.clone(),
        symbols,
        definitions: resolution.definitions,
        imported_definitions: resolution.imported_definitions,
        occurrences: resolution.occurrences,
        compile: CompileOutput {
            diagnostics: document_diagnostics,
            pack: None,
        },
    }
}

impl DocumentAnalysis {
    /// Returns the declaration whose identifier contains `offset`.
    #[must_use]
    pub fn definition_at(&self, offset: usize) -> Option<&DocumentDefinition> {
        self.definitions
            .iter()
            .find(|definition| span_contains(definition.range, offset))
    }

    /// Returns the occurrence whose identifier contains `offset`.
    #[must_use]
    pub fn occurrence_at(&self, offset: usize) -> Option<&DocumentOccurrence> {
        self.occurrences
            .iter()
            .find(|occurrence| span_contains(occurrence.span, offset))
    }

    /// Resolves offset to a declaration, following an occurrence target if needed.
    #[must_use]
    pub fn target_at(&self, offset: usize) -> Option<&DocumentDefinition> {
        if let Some(definition) = self.definition_at(offset) {
            return Some(definition);
        }
        let occurrence = self.occurrence_at(offset)?;
        if occurrence.target_path.is_some() {
            return None;
        }
        let target = occurrence.target?;
        self.definitions
            .iter()
            .find(|definition| definition.range == target)
    }

    /// Returns declarations visible at `offset`, with nearer local names winning.
    #[must_use]
    pub fn visible_definitions(&self, offset: usize) -> Vec<&DocumentDefinition> {
        let mut visible: BTreeMap<&str, Vec<&DocumentDefinition>> = BTreeMap::new();
        for definition in self
            .imported_definitions
            .iter()
            .chain(self.definitions.iter())
        {
            if definition.scope.start <= offset
                && offset <= definition.scope.end
                && definition.visible_from <= offset
            {
                let entries = visible.entry(definition.name.as_str()).or_default();
                match entries.first() {
                    None => entries.push(definition),
                    Some(current) if definition.visible_from > current.visible_from => {
                        entries.clear();
                        entries.push(definition);
                    }
                    Some(current) if definition.visible_from == current.visible_from => {
                        entries.push(definition);
                    }
                    Some(_) => {}
                }
            }
        }
        visible.into_values().flatten().collect()
    }
}

const fn span_contains(span: Span, offset: usize) -> bool {
    span.start <= offset && offset <= span.end
}

fn collect_program(program: &Program) -> Vec<DocumentSymbol> {
    let mut symbols = Vec::new();
    if let Some(namespace) = &program.namespace {
        symbols.push(DocumentSymbol {
            name: namespace.text.clone(),
            detail: Some("namespace".to_owned()),
            kind: DocumentSymbolKind::Namespace,
            range: namespace.span,
            selection_range: namespace.span,
            children: Vec::new(),
        });
    }
    for declaration in &program.uses {
        symbols.push(DocumentSymbol {
            name: declaration.path.joined(),
            detail: Some("use".to_owned()),
            kind: DocumentSymbolKind::Use,
            range: declaration.span,
            selection_range: declaration.path.span,
            children: Vec::new(),
        });
    }
    for declaration in &program.constants {
        symbols.push(constant_symbol(declaration));
    }
    for declaration in &program.enums {
        symbols.push(enum_symbol(declaration));
    }
    for declaration in &program.structs {
        symbols.push(struct_symbol(declaration));
    }
    for declaration in &program.traits {
        symbols.push(trait_symbol(declaration));
    }
    for declaration in &program.functions {
        symbols.push(function_symbol(declaration));
    }
    for implementation in &program.impls {
        let type_label = impl_type_label(implementation);
        for associated in &implementation.associated_types {
            symbols.push(DocumentSymbol {
                name: format!("{type_label}::{}", associated.name.text),
                detail: Some(format!(
                    "associated type = {}",
                    type_ref_name(&associated.ty)
                )),
                kind: DocumentSymbolKind::AssociatedType,
                range: associated.span,
                selection_range: associated.name.span,
                children: Vec::new(),
            });
        }
        for method in &implementation.methods {
            symbols.push(impl_method_symbol(&type_label, method));
        }
    }
    for declaration in &program.hooks {
        symbols.push(hook_symbol(declaration));
    }
    symbols
}

/// Returns recovered declarations for the default target, including module items.
#[must_use]
pub fn document_symbols(source: &str) -> Vec<DocumentSymbol> {
    document_symbols_with_target(source, DocumentTarget::default())
}

/// Returns recovered declarations for one backend target, including module items.
#[must_use]
pub fn document_symbols_with_target(source: &str, target: DocumentTarget) -> Vec<DocumentSymbol> {
    let program = parse_module_source(source, target);
    let mut symbols = collect_program(&program);
    symbols.sort_by_key(|symbol| (symbol.range.start, symbol.range.end));
    symbols
}

fn constant_symbol(declaration: &ConstDecl) -> DocumentSymbol {
    DocumentSymbol {
        name: declaration.name.text.clone(),
        detail: Some("const".to_owned()),
        kind: DocumentSymbolKind::Constant,
        range: declaration.span,
        selection_range: declaration.name.span,
        children: Vec::new(),
    }
}

fn type_name(ty: &ValueType) -> String {
    ty.name()
}

fn type_params_suffix(parameters: &[TypeParamDecl]) -> String {
    if parameters.is_empty() {
        String::new()
    } else {
        format!(
            "<{}>",
            parameters
                .iter()
                .map(|parameter| parameter.name.text.clone())
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn type_param_bounds(parameters: &[TypeParamDecl]) -> BTreeMap<String, Vec<TypeRef>> {
    parameters
        .iter()
        .map(|parameter| (parameter.name.text.clone(), parameter.bounds.clone()))
        .collect()
}

fn type_args_suffix(arguments: &[TypeRef]) -> String {
    if arguments.is_empty() {
        String::new()
    } else {
        format!(
            "<{}>",
            arguments
                .iter()
                .map(TypeRef::name)
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}

fn impl_type_label(implementation: &ImplDecl) -> String {
    format!(
        "{}{}",
        implementation.target.joined(),
        type_args_suffix(&implementation.target_args)
    )
}

const fn type_ref_path(ty: &TypeRef) -> Option<&Path> {
    match ty {
        TypeRef::Named(path) | TypeRef::Generic { path, .. } => Some(path),
        TypeRef::Array(_) | TypeRef::Int | TypeRef::Bool | TypeRef::Associated { .. } => None,
    }
}

fn enum_symbol(declaration: &EnumDecl) -> DocumentSymbol {
    let children = declaration
        .variants
        .iter()
        .map(|variant| DocumentSymbol {
            name: variant.name.text.clone(),
            detail: variant.discriminant.as_ref().map(|_| "variant".to_owned()),
            kind: DocumentSymbolKind::EnumMember,
            range: variant.span,
            selection_range: variant.name.span,
            children: Vec::new(),
        })
        .collect();
    DocumentSymbol {
        name: declaration.name.text.clone(),
        detail: Some(format!(
            "enum{}",
            type_params_suffix(&declaration.type_params)
        )),
        kind: DocumentSymbolKind::Enum,
        range: declaration.span,
        selection_range: declaration.name.span,
        children,
    }
}

fn struct_symbol(declaration: &StructDecl) -> DocumentSymbol {
    let children = declaration
        .fields
        .iter()
        .map(|field| DocumentSymbol {
            name: field.name.text.clone(),
            detail: Some(type_ref_name(&field.ty)),
            kind: DocumentSymbolKind::Field,
            range: field.span,
            selection_range: field.name.span,
            children: Vec::new(),
        })
        .collect();
    DocumentSymbol {
        name: declaration.name.text.clone(),
        detail: Some(format!(
            "struct{}",
            type_params_suffix(&declaration.type_params)
        )),
        kind: DocumentSymbolKind::Struct,
        range: declaration.span,
        selection_range: declaration.name.span,
        children,
    }
}

fn trait_symbol(declaration: &TraitDecl) -> DocumentSymbol {
    let trait_label = declaration.name.text.clone();
    let mut children = declaration
        .associated_types
        .iter()
        .map(|associated| DocumentSymbol {
            name: associated.name.text.clone(),
            detail: Some("associated type".to_owned()),
            kind: DocumentSymbolKind::AssociatedType,
            range: associated.span,
            selection_range: associated.name.span,
            children: Vec::new(),
        })
        .collect::<Vec<_>>();
    children.extend(
        declaration
            .methods
            .iter()
            .map(|method| impl_method_symbol(&trait_label, method)),
    );
    children.sort_by_key(|symbol| (symbol.range.start, symbol.range.end));
    DocumentSymbol {
        name: declaration.name.text.clone(),
        detail: Some(format!(
            "trait{}",
            type_params_suffix(&declaration.type_params)
        )),
        kind: DocumentSymbolKind::Trait,
        range: declaration.span,
        selection_range: declaration.name.span,
        children,
    }
}

fn type_ref_name(ty: &TypeRef) -> String {
    ty.name()
}

fn param_type_name(ty: &ParamType) -> String {
    ty.name()
}

fn function_symbol(declaration: &FnDecl) -> DocumentSymbol {
    let type_params = type_params_suffix(&declaration.type_params);
    let parameters = declaration
        .params
        .iter()
        .map(|parameter| {
            format!(
                "{}: {}",
                parameter.name.text,
                param_type_name(&parameter.ty)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let mut children = declaration
        .params
        .iter()
        .map(|parameter| DocumentSymbol {
            name: parameter.name.text.clone(),
            detail: Some(param_type_name(&parameter.ty)),
            kind: DocumentSymbolKind::Parameter,
            range: parameter.span,
            selection_range: parameter.name.span,
            children: Vec::new(),
        })
        .collect::<Vec<_>>();
    collect_block(&declaration.body, &mut children);
    let async_prefix = if declaration.is_async { "async " } else { "" };
    DocumentSymbol {
        name: declaration.name.text.clone(),
        detail: Some(format!(
            "{async_prefix}{type_params}({parameters}) -> {}",
            type_name(&declaration.return_type)
        )),
        kind: DocumentSymbolKind::Function,
        range: declaration.span,
        selection_range: declaration.name.span,
        children,
    }
}

fn method_detail(type_label: &str, method: &FnDecl) -> String {
    let mut parameters = Vec::new();
    if method.receiver.is_some() {
        parameters.push("self".to_owned());
    }
    parameters.extend(method.params.iter().map(|parameter| {
        format!(
            "{}: {}",
            parameter.name.text,
            param_type_name(&parameter.ty)
        )
    }));
    let async_prefix = if method.is_async { "async " } else { "" };
    format!(
        "{async_prefix}fn {type_label}::{}{}({}) -> {}",
        method.name.text,
        type_params_suffix(&method.type_params),
        parameters.join(", "),
        type_name(&method.return_type)
    )
}

fn impl_method_symbol(type_label: &str, method: &FnDecl) -> DocumentSymbol {
    let parameters = method
        .params
        .iter()
        .map(|parameter| {
            format!(
                "{}: {}",
                parameter.name.text,
                param_type_name(&parameter.ty)
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    let mut children = Vec::new();
    if let Some(span) = method.receiver {
        children.push(DocumentSymbol {
            name: "self".to_owned(),
            detail: Some("self receiver".to_owned()),
            kind: DocumentSymbolKind::Parameter,
            range: span,
            selection_range: span,
            children: Vec::new(),
        });
    }
    children.extend(method.params.iter().map(|parameter| DocumentSymbol {
        name: parameter.name.text.clone(),
        detail: Some(param_type_name(&parameter.ty)),
        kind: DocumentSymbolKind::Parameter,
        range: parameter.span,
        selection_range: parameter.name.span,
        children: Vec::new(),
    }));
    collect_block(&method.body, &mut children);
    let kind = match (method.is_async, method.receiver.is_some()) {
        (false, true) => "method",
        (false, false) => "associated fn",
        (true, true) => "async method",
        (true, false) => "async associated fn",
    };
    DocumentSymbol {
        name: format!("{type_label}::{}", method.name.text),
        detail: Some(format!(
            "{kind} ({parameters}) -> {}",
            type_name(&method.return_type)
        )),
        kind: DocumentSymbolKind::Function,
        range: method.span,
        selection_range: method.name.span,
        children,
    }
}

fn hook_symbol(declaration: &HookDecl) -> DocumentSymbol {
    let event = declaration.event.joined();
    let mut children = declaration
        .bindings
        .iter()
        .filter_map(|binding| {
            binding.name.as_ref().map(|name| DocumentSymbol {
                name: name.text.clone(),
                detail: Some("binding".to_owned()),
                kind: DocumentSymbolKind::Parameter,
                range: binding.span,
                selection_range: name.span,
                children: Vec::new(),
            })
        })
        .collect::<Vec<_>>();
    collect_block(&declaration.body, &mut children);
    DocumentSymbol {
        name: format!("hook {event}"),
        detail: Some(if declaration.before {
            "before".to_owned()
        } else {
            "observe".to_owned()
        }),
        kind: DocumentSymbolKind::Hook,
        range: declaration.span,
        selection_range: declaration.event.span,
        children,
    }
}

fn state_symbol(declaration: &StateDecl) -> DocumentSymbol {
    DocumentSymbol {
        name: declaration.name.text.clone(),
        detail: Some("state".to_owned()),
        kind: DocumentSymbolKind::State,
        range: declaration.span,
        selection_range: declaration.name.span,
        children: Vec::new(),
    }
}

fn collect_block(block: &Block, symbols: &mut Vec<DocumentSymbol>) {
    for statement in &block.statements {
        match statement {
            Stmt::Const(declaration) => symbols.push(constant_symbol(declaration)),
            Stmt::Let(declaration) => symbols.push(DocumentSymbol {
                name: declaration.name.text.clone(),
                detail: Some("let".to_owned()),
                kind: DocumentSymbolKind::Variable,
                range: declaration.span,
                selection_range: declaration.name.span,
                children: Vec::new(),
            }),
            Stmt::LetText(declaration) => symbols.push(DocumentSymbol {
                name: declaration.name.text.clone(),
                detail: Some("let text".to_owned()),
                kind: DocumentSymbolKind::Variable,
                range: declaration.span,
                selection_range: declaration.name.span,
                children: Vec::new(),
            }),
            Stmt::State(declaration) => symbols.push(state_symbol(declaration)),
            Stmt::If(statement) => {
                collect_block(&statement.then_branch, symbols);
                if let Some(branch) = &statement.else_branch {
                    collect_block(branch, symbols);
                }
            }
            Stmt::While(statement) => collect_block(&statement.body, symbols),
            Stmt::Execute(statement) => collect_block(&statement.body, symbols),
            Stmt::Await(_)
            | Stmt::Spawn(_)
            | Stmt::Call(_)
            | Stmt::Assign(_)
            | Stmt::Return(_)
            | Stmt::Raw(_)
            | Stmt::Proc(_) => {}
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum StructTypeRef {
    Local(String),
    External(ModuleId, String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum EnumTypeRef {
    Local(String),
    External(ModuleId, String),
}

#[derive(Default)]
struct Scope {
    values: BTreeMap<String, Span>,
    constants: BTreeMap<String, Span>,
    anchors: BTreeMap<String, Span>,
    struct_types: BTreeMap<String, StructTypeRef>,
    array_element_struct_types: BTreeMap<String, StructTypeRef>,
    enum_types: BTreeMap<String, EnumTypeRef>,
}

#[derive(Clone, Copy)]
enum ValueBucket {
    Value,
    State,
    Constant,
    Anchor,
}

#[derive(Clone, Copy)]
struct ModuleDocumentContext<'a> {
    graph: &'a GraphModules,
    current: Option<&'a ResolvedModule>,
}

struct DocumentResolution {
    definitions: Vec<DocumentDefinition>,
    imported_definitions: Vec<DocumentDefinition>,
    occurrences: Vec<DocumentOccurrence>,
}

#[derive(Clone, Default)]
struct MethodReturnInfo {
    struct_type: Option<StructTypeRef>,
    array_element: Option<StructTypeRef>,
    enum_type: Option<EnumTypeRef>,
}

impl MethodReturnInfo {
    const fn is_empty(&self) -> bool {
        self.struct_type.is_none() && self.array_element.is_none() && self.enum_type.is_none()
    }
}

#[derive(Clone)]
struct OverloadTarget {
    span: Span,
    detail: String,
    parameters: Vec<ParamType>,
    has_receiver: bool,
}

#[derive(Clone, Copy)]
enum OverloadCallMode {
    Plain,
    Method,
    Associated,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum ArgumentKind {
    Selector,
    Text,
    Int,
    Bool,
    Unknown,
}

fn int_expression_argument_kind(expression: &IntExpr) -> ArgumentKind {
    match expression {
        IntExpr::BoolLiteral { .. } => ArgumentKind::Bool,
        IntExpr::Literal { .. }
        | IntExpr::Neg { .. }
        | IntExpr::Binary { .. }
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
        | IntExpr::GameRule { .. } => ArgumentKind::Int,
        IntExpr::Group { inner, .. } => int_expression_argument_kind(inner),
        IntExpr::Cast { ty, .. } => match ty {
            TypeRef::Int => ArgumentKind::Int,
            TypeRef::Bool => ArgumentKind::Bool,
            _ => ArgumentKind::Unknown,
        },
        IntExpr::EnumVariant { path, .. } => {
            if path
                .segments
                .last()
                .is_some_and(|segment| segment.text == "Bool")
            {
                ArgumentKind::Bool
            } else {
                ArgumentKind::Unknown
            }
        }
        _ => ArgumentKind::Unknown,
    }
}

fn call_argument_kind(argument: &CallArg) -> ArgumentKind {
    match &argument.value {
        CallArgValue::Selector(_) => ArgumentKind::Selector,
        CallArgValue::Text(_) | CallArgValue::TextExpr(_) => ArgumentKind::Text,
        CallArgValue::Bool(_) => ArgumentKind::Bool,
        CallArgValue::Int(expression) => int_expression_argument_kind(expression),
        CallArgValue::Select(_) | CallArgValue::Nbt(_) | CallArgValue::SelfValue => {
            ArgumentKind::Unknown
        }
    }
}

const fn argument_matches_parameter(kind: ArgumentKind, parameter: &ParamType) -> bool {
    match parameter {
        ParamType::Selector => matches!(kind, ArgumentKind::Selector | ArgumentKind::Unknown),
        ParamType::Text => matches!(kind, ArgumentKind::Text | ArgumentKind::Unknown),
        ParamType::ConstInt => matches!(kind, ArgumentKind::Int | ArgumentKind::Unknown),
        ParamType::Value(ty) => match ty {
            TypeRef::Int => matches!(kind, ArgumentKind::Int | ArgumentKind::Unknown),
            TypeRef::Bool => matches!(kind, ArgumentKind::Bool | ArgumentKind::Unknown),
            _ => true,
        },
    }
}

const fn overload_target(
    span: Span,
    detail: String,
    parameters: Vec<ParamType>,
    has_receiver: bool,
) -> OverloadTarget {
    OverloadTarget {
        span,
        detail,
        parameters,
        has_receiver,
    }
}

fn function_overload_target(function: &FnDecl, detail: String) -> OverloadTarget {
    overload_target(
        function.name.span,
        detail,
        function
            .params
            .iter()
            .map(|param| param.ty.clone())
            .collect(),
        false,
    )
}

fn method_overload_target(method: &FnDecl, detail: String) -> OverloadTarget {
    overload_target(
        method.name.span,
        detail,
        method.params.iter().map(|param| param.ty.clone()).collect(),
        method.receiver.is_some(),
    )
}

fn overload_offset(target: &OverloadTarget, mode: OverloadCallMode) -> Option<usize> {
    match mode {
        OverloadCallMode::Plain => (!target.has_receiver).then_some(0),
        OverloadCallMode::Method => target.has_receiver.then_some(0),
        OverloadCallMode::Associated => Some(usize::from(target.has_receiver)),
    }
}

fn value_expr_argument_kind(value: &ValueExpr) -> ArgumentKind {
    match value {
        ValueExpr::Bool(_) => ArgumentKind::Bool,
        ValueExpr::Int(expression) => int_expression_argument_kind(expression),
    }
}

fn call_argument_kinds(args: &[CallArg]) -> Vec<ArgumentKind> {
    args.iter().map(call_argument_kind).collect()
}

fn select_overload_index(
    targets: &[OverloadTarget],
    arguments: &[ArgumentKind],
    mode: OverloadCallMode,
) -> Option<usize> {
    let matches = |target: &OverloadTarget, check_types: bool| {
        let Some(offset) = overload_offset(target, mode) else {
            return false;
        };
        if offset + target.parameters.len() != arguments.len() {
            return false;
        }
        !check_types
            || target
                .parameters
                .iter()
                .zip(&arguments[offset..])
                .all(|(parameter, argument)| argument_matches_parameter(*argument, parameter))
    };
    targets
        .iter()
        .position(|target| matches(target, true))
        .or_else(|| targets.iter().position(|target| matches(target, false)))
        .or_else(|| (!targets.is_empty()).then_some(0))
}

struct Resolver<'a> {
    source: &'a str,
    target: DocumentTarget,
    module_context: Option<ModuleDocumentContext<'a>>,
    canonical_bool: Option<CanonicalBool>,
    imports: BTreeSet<String>,
    definitions: Vec<DocumentDefinition>,
    imported_definitions: Vec<DocumentDefinition>,
    occurrences: Vec<DocumentOccurrence>,
    functions: BTreeMap<String, Vec<OverloadTarget>>,
    top_constants: BTreeMap<String, Span>,
    enums: BTreeMap<String, Span>,
    enum_variants: BTreeMap<(String, String), Span>,
    structs: BTreeMap<String, Span>,
    struct_fields: BTreeMap<(String, String), Span>,
    struct_field_types: BTreeMap<(String, String), TypeRef>,
    traits: BTreeMap<String, Span>,
    trait_supertraits: BTreeMap<String, Vec<TypeRef>>,
    trait_methods: BTreeMap<(String, String), Vec<OverloadTarget>>,
    trait_associated_types: BTreeMap<(String, String), Span>,
    current_trait: Option<String>,
    current_type_param_bounds: BTreeMap<String, Vec<TypeRef>>,
    methods: BTreeMap<(String, String), Vec<OverloadTarget>>,
    method_returns: BTreeMap<(String, String), Vec<MethodReturnInfo>>,
    top_constant_struct_types: BTreeMap<String, StructTypeRef>,
    top_constant_array_element_struct_types: BTreeMap<String, StructTypeRef>,
    scopes: Vec<Scope>,
    hook_bindings: BTreeMap<String, Span>,
    hook_primary: Option<Span>,
    execute_depth: usize,
}

struct CanonicalBool {
    path: String,
    enumeration: EnumDecl,
}

fn canonical_bool_declaration(target: DocumentTarget) -> Option<CanonicalBool> {
    let program = parse_module_source(canonical_bool_source(), target);
    let enumeration = program
        .enums
        .into_iter()
        .find(|enumeration| enumeration.name.text == "Bool")?;
    Some(CanonicalBool {
        path: "<std>/bool.bsl".to_owned(),
        enumeration,
    })
}

fn resolve_document(
    program: &Program,
    source: &str,
    target: DocumentTarget,
    module_context: Option<ModuleDocumentContext<'_>>,
) -> DocumentResolution {
    let mut resolver = Resolver::new(program, source, target, module_context);
    resolver.collect_top_level(program);
    for function in &program.functions {
        resolver.walk_function(function);
    }
    for implementation in &program.impls {
        for method in &implementation.methods {
            resolver.walk_impl_method(implementation, method);
        }
    }
    for declaration in &program.traits {
        for method in &declaration.methods {
            resolver.walk_trait_method(declaration, method);
        }
    }
    for hook in &program.hooks {
        resolver.walk_hook(hook);
    }
    DocumentResolution {
        definitions: resolver.definitions,
        imported_definitions: resolver.imported_definitions,
        occurrences: resolver.occurrences,
    }
}

impl<'a> Resolver<'a> {
    fn new(
        program: &Program,
        source: &'a str,
        target: DocumentTarget,
        module_context: Option<ModuleDocumentContext<'a>>,
    ) -> Self {
        let imports = program
            .uses
            .iter()
            .map(|usage| usage.path.joined())
            .collect();
        let canonical_bool = canonical_bool_declaration(target);
        let mut resolver = Self {
            source,
            target,
            module_context,
            canonical_bool,
            imports,
            definitions: Vec::new(),
            imported_definitions: Vec::new(),
            occurrences: Vec::new(),
            functions: BTreeMap::new(),
            top_constants: BTreeMap::new(),
            enums: BTreeMap::new(),
            enum_variants: BTreeMap::new(),
            structs: BTreeMap::new(),
            struct_fields: BTreeMap::new(),
            struct_field_types: BTreeMap::new(),
            traits: BTreeMap::new(),
            trait_supertraits: BTreeMap::new(),
            trait_methods: BTreeMap::new(),
            trait_associated_types: BTreeMap::new(),
            current_trait: None,
            current_type_param_bounds: BTreeMap::new(),
            methods: BTreeMap::new(),
            method_returns: BTreeMap::new(),
            top_constant_struct_types: BTreeMap::new(),
            top_constant_array_element_struct_types: BTreeMap::new(),
            scopes: Vec::new(),
            hook_bindings: BTreeMap::new(),
            hook_primary: None,
            execute_depth: 0,
        };
        resolver.collect_imported_definitions();
        resolver
    }

    fn snippet(&self, span: Span) -> String {
        source_snippet(self.source, span)
    }

    fn current_public_names(&self, program: &Program) -> BTreeMap<(usize, usize), String> {
        match self
            .module_context
            .and_then(|context| context.current.map(|current| (context, current)))
        {
            Some((context, current)) => {
                public_names_in_namespace(Some(context.graph), Some(current), program)
            }
            None => public_names_in_namespace(None, None, program),
        }
    }

    fn module_public_names(&self, module: &ResolvedModule) -> BTreeMap<(usize, usize), String> {
        let graph = self.module_context.map(|context| context.graph);
        public_names_in_namespace(graph, Some(module), &module.program)
    }

    fn external_function_detail_for(&self, module: &ResolvedModule, function: &FnDecl) -> String {
        let public_names = self.module_public_names(module);
        external_function_detail(
            module,
            function,
            public_names
                .get(&span_key(function.name.span))
                .map(String::as_str),
        )
    }

    fn collect_imported_definitions(&mut self) {
        let Some(context) = self.module_context else {
            return;
        };
        let Some(current) = context.current else {
            return;
        };
        let scope = Span::new(0, self.source.len());
        for (name, target) in &current.imported_type_names {
            if let Some((module, enumeration)) = context.graph.exported_enum(target, name) {
                self.imported_definitions.push(DocumentDefinition {
                    name: name.clone(),
                    kind: DocumentSymbolKind::Enum,
                    range: enumeration.name.span,
                    path: Some(module.path.clone()),
                    scope,
                    visible_from: 0,
                    detail: format!("enum {name}"),
                });
            } else if let Some((module, structure)) = context.graph.exported_struct(target, name) {
                self.imported_definitions.push(DocumentDefinition {
                    name: name.clone(),
                    kind: DocumentSymbolKind::Struct,
                    range: structure.name.span,
                    path: Some(module.path.clone()),
                    scope,
                    visible_from: 0,
                    detail: format!("struct {name}"),
                });
            } else if let Some((module, declaration)) = context.graph.exported_trait(target, name) {
                self.imported_definitions.push(DocumentDefinition {
                    name: name.clone(),
                    kind: DocumentSymbolKind::Trait,
                    range: declaration.name.span,
                    path: Some(module.path.clone()),
                    scope,
                    visible_from: 0,
                    detail: format!(
                        "trait {name}{}",
                        type_params_suffix(&declaration.type_params)
                    ),
                });
            }
        }
        for (name, target) in &current.imported_names {
            let functions = context.graph.exported_functions(target, name);
            if !functions.is_empty() {
                let mut cached_path = String::new();
                let mut cached_names = BTreeMap::new();
                for (module, function) in functions {
                    if module.path != cached_path {
                        cached_names = self.module_public_names(module);
                        cached_path.clone_from(&module.path);
                    }
                    let public_name = cached_names
                        .get(&span_key(function.name.span))
                        .map(String::as_str);
                    self.imported_definitions.push(DocumentDefinition {
                        name: name.clone(),
                        kind: DocumentSymbolKind::Function,
                        range: function.name.span,
                        path: Some(module.path.clone()),
                        scope,
                        visible_from: 0,
                        detail: external_function_detail(module, function, public_name),
                    });
                }
            } else if let Some((module, constant)) = context.graph.exported_constant(target, name) {
                self.imported_definitions.push(DocumentDefinition {
                    name: name.clone(),
                    kind: DocumentSymbolKind::Constant,
                    range: constant.name.span,
                    path: Some(module.path.clone()),
                    scope,
                    visible_from: 0,
                    detail: external_constant_detail(module, constant),
                });
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn collect_top_level(&mut self, program: &Program) {
        let file_scope = Span::new(0, self.source.len());
        let public_names = self.current_public_names(program);
        for declaration in &program.constants {
            let detail = self.const_detail(declaration);
            let range = declaration.name.span;
            self.definitions.push(DocumentDefinition {
                name: declaration.name.text.clone(),
                kind: DocumentSymbolKind::Constant,
                range,
                path: None,
                scope: file_scope,
                visible_from: 0,
                detail,
            });
            self.top_constants
                .insert(declaration.name.text.clone(), range);
        }
        for enumeration in &program.enums {
            self.reference_type_params(&enumeration.type_params);
            let range = enumeration.name.span;
            self.definitions.push(DocumentDefinition {
                name: enumeration.name.text.clone(),
                kind: DocumentSymbolKind::Enum,
                range,
                path: None,
                scope: file_scope,
                visible_from: 0,
                detail: format!(
                    "enum {}{}",
                    enumeration.name.text,
                    type_params_suffix(&enumeration.type_params)
                ),
            });
            self.enums.insert(enumeration.name.text.clone(), range);
            for variant in &enumeration.variants {
                self.enum_variants.insert(
                    (enumeration.name.text.clone(), variant.name.text.clone()),
                    variant.name.span,
                );
                if let Some(discriminant) = &variant.discriminant {
                    self.walk_int_expr(discriminant);
                }
            }
        }
        for structure in &program.structs {
            self.reference_type_params(&structure.type_params);
            let range = structure.name.span;
            self.definitions.push(DocumentDefinition {
                name: structure.name.text.clone(),
                kind: DocumentSymbolKind::Struct,
                range,
                path: None,
                scope: file_scope,
                visible_from: 0,
                detail: format!(
                    "struct {}{}",
                    structure.name.text,
                    type_params_suffix(&structure.type_params)
                ),
            });
            self.structs.insert(structure.name.text.clone(), range);
            for field in &structure.fields {
                self.definitions.push(DocumentDefinition {
                    name: field.name.text.clone(),
                    kind: DocumentSymbolKind::Field,
                    range: field.name.span,
                    path: None,
                    scope: structure.span,
                    visible_from: structure.span.start,
                    detail: format!("field {}: {}", field.name.text, type_ref_name(&field.ty)),
                });
                self.struct_fields.insert(
                    (structure.name.text.clone(), field.name.text.clone()),
                    field.name.span,
                );
                self.struct_field_types.insert(
                    (structure.name.text.clone(), field.name.text.clone()),
                    field.ty.clone(),
                );
            }
        }
        for structure in &program.structs {
            for field in &structure.fields {
                self.reference_type_ref(&field.ty);
            }
        }
        for declaration in &program.traits {
            let range = declaration.name.span;
            self.definitions.push(DocumentDefinition {
                name: declaration.name.text.clone(),
                kind: DocumentSymbolKind::Trait,
                range,
                path: None,
                scope: file_scope,
                visible_from: 0,
                detail: format!(
                    "trait {}{}",
                    declaration.name.text,
                    type_params_suffix(&declaration.type_params)
                ),
            });
            self.traits.insert(declaration.name.text.clone(), range);
            self.trait_supertraits.insert(
                declaration.name.text.clone(),
                declaration.supertraits.clone(),
            );
            for associated in &declaration.associated_types {
                self.definitions.push(DocumentDefinition {
                    name: associated.name.text.clone(),
                    kind: DocumentSymbolKind::AssociatedType,
                    range: associated.name.span,
                    path: None,
                    scope: declaration.span,
                    visible_from: declaration.span.start,
                    detail: format!(
                        "associated type {}::{}",
                        declaration.name.text, associated.name.text
                    ),
                });
                self.trait_associated_types.insert(
                    (declaration.name.text.clone(), associated.name.text.clone()),
                    associated.name.span,
                );
            }
            self.reference_type_params(&declaration.type_params);
            for supertrait in &declaration.supertraits {
                self.reference_type_ref(supertrait);
            }
            let trait_label = declaration.name.text.clone();
            for method in &declaration.methods {
                let detail = method_detail(&trait_label, method);
                self.definitions.push(DocumentDefinition {
                    name: method.name.text.clone(),
                    kind: DocumentSymbolKind::Function,
                    range: method.name.span,
                    path: None,
                    scope: declaration.span,
                    visible_from: declaration.span.start,
                    detail: detail.clone(),
                });
                self.trait_methods
                    .entry((declaration.name.text.clone(), method.name.text.clone()))
                    .or_default()
                    .push(method_overload_target(method, detail));
            }
        }
        for function in &program.functions {
            let detail = function_detail(
                function,
                public_names
                    .get(&span_key(function.name.span))
                    .map(String::as_str),
            );
            let range = function.name.span;
            self.definitions.push(DocumentDefinition {
                name: function.name.text.clone(),
                kind: DocumentSymbolKind::Function,
                range,
                path: None,
                scope: file_scope,
                visible_from: 0,
                detail: detail.clone(),
            });
            self.functions
                .entry(function.name.text.clone())
                .or_default()
                .push(function_overload_target(function, detail));
        }
        for implementation in &program.impls {
            self.reference_type_params(&implementation.type_params);
            if let Some(trait_ref) = &implementation.trait_ref {
                self.reference_type_ref(trait_ref);
            }
            self.reference_type_path(&implementation.target);
            for argument in &implementation.target_args {
                self.reference_type_ref(argument);
            }
            let type_label = impl_type_label(implementation);
            let type_name = implementation
                .target
                .segments
                .last()
                .map_or_else(String::new, |segment| segment.text.clone());
            for associated in &implementation.associated_types {
                self.definitions.push(DocumentDefinition {
                    name: associated.name.text.clone(),
                    kind: DocumentSymbolKind::AssociatedType,
                    range: associated.name.span,
                    path: None,
                    scope: implementation.span,
                    visible_from: implementation.span.start,
                    detail: format!(
                        "associated type {type_label}::{} = {}",
                        associated.name.text,
                        type_ref_name(&associated.ty)
                    ),
                });
                self.reference_type_ref(&associated.ty);
            }
            for method in &implementation.methods {
                let detail = method_detail(&type_label, method);
                self.definitions.push(DocumentDefinition {
                    name: method.name.text.clone(),
                    kind: DocumentSymbolKind::Function,
                    range: method.name.span,
                    path: None,
                    scope: implementation.span,
                    visible_from: implementation.span.start,
                    detail: detail.clone(),
                });
                self.methods
                    .entry((type_name.clone(), method.name.text.clone()))
                    .or_default()
                    .push(method_overload_target(method, detail));
                let return_info = MethodReturnInfo {
                    struct_type: self.return_struct_type(&method.return_type),
                    array_element: self.return_array_element_struct_type(&method.return_type),
                    enum_type: self.return_enum_type(&method.return_type),
                };
                self.method_returns
                    .entry((type_name.clone(), method.name.text.clone()))
                    .or_default()
                    .push(return_info);
            }
        }
        for declaration in &program.constants {
            if let Some(ty) = &declaration.ty {
                self.reference_type_ref(ty);
            }
            if let Some(struct_type) = self.infer_const_struct_type(declaration) {
                self.top_constant_struct_types
                    .insert(declaration.name.text.clone(), struct_type);
            }
            if let Some(element_type) = self.infer_const_array_element_struct_type(declaration) {
                self.top_constant_array_element_struct_types
                    .insert(declaration.name.text.clone(), element_type);
            }
            self.walk_const_expr(&declaration.value);
        }
    }

    fn walk_function(&mut self, function: &FnDecl) {
        self.walk_function_with_receiver(function, None, &[], None);
    }

    fn walk_impl_method(&mut self, implementation: &ImplDecl, method: &FnDecl) {
        let trait_name = implementation
            .trait_ref
            .as_ref()
            .and_then(type_ref_path)
            .and_then(|path| path.segments.last())
            .map(|segment| segment.text.clone());
        self.walk_function_with_receiver(
            method,
            Some((&implementation.target, method.receiver)),
            &implementation.type_params,
            trait_name.as_deref(),
        );
    }

    fn walk_trait_method(&mut self, declaration: &TraitDecl, method: &FnDecl) {
        let trait_path = Path {
            segments: vec![declaration.name.clone()],
            span: declaration.name.span,
        };
        self.walk_function_with_receiver(
            method,
            Some((&trait_path, method.receiver)),
            &declaration.type_params,
            Some(&declaration.name.text),
        );
    }

    fn walk_function_with_receiver(
        &mut self,
        function: &FnDecl,
        receiver: Option<(&Path, Option<Span>)>,
        outer_type_params: &[TypeParamDecl],
        trait_name: Option<&str>,
    ) {
        let previous_trait = self.current_trait.take();
        self.current_trait = trait_name.map(str::to_owned);
        let previous_bounds = std::mem::take(&mut self.current_type_param_bounds);
        self.current_type_param_bounds = type_param_bounds(outer_type_params);
        for (name, bounds) in type_param_bounds(&function.type_params) {
            self.current_type_param_bounds.insert(name, bounds);
        }
        self.reference_type_params(&function.type_params);
        self.scopes.clear();
        self.hook_bindings.clear();
        self.hook_primary = None;
        self.execute_depth = 0;
        self.scopes.push(Scope::default());
        if let Some((target, receiver_span)) = receiver {
            let target_name = target.joined();
            if let Some(span) = receiver_span {
                self.definitions.push(DocumentDefinition {
                    name: "self".to_owned(),
                    kind: DocumentSymbolKind::Parameter,
                    range: span,
                    path: None,
                    scope: function.body.span,
                    visible_from: function.body.span.start,
                    detail: format!("self: {target_name}"),
                });
                let receiver_type = self.resolve_struct_type_path(target);
                let receiver_enum = self.resolve_enum_type_path(target);
                if let Some(scope) = self.scopes.last_mut() {
                    scope.values.insert("self".to_owned(), span);
                    if let Some(receiver_type) = receiver_type {
                        scope.struct_types.insert("self".to_owned(), receiver_type);
                    }
                    if let Some(receiver_enum) = receiver_enum {
                        scope.enum_types.insert("self".to_owned(), receiver_enum);
                    }
                }
            }
        }
        if let ValueType::Value(ty) = &function.return_type {
            self.reference_type_ref(ty);
        }
        for parameter in &function.params {
            if let ParamType::Value(ty) = &parameter.ty {
                self.reference_type_ref(ty);
            }
            let range = parameter.name.span;
            self.definitions.push(DocumentDefinition {
                name: parameter.name.text.clone(),
                kind: DocumentSymbolKind::Parameter,
                range,
                path: None,
                scope: function.body.span,
                visible_from: function.body.span.start,
                detail: format!(
                    "param {}: {}",
                    parameter.name.text,
                    param_type_name(&parameter.ty)
                ),
            });
            if let Some(scope) = self.scopes.last_mut() {
                scope.values.insert(parameter.name.text.clone(), range);
            }
        }
        self.walk_statements(&function.body.statements, function.body.span);
        self.scopes.pop();
        self.current_trait = previous_trait;
        self.current_type_param_bounds = previous_bounds;
    }

    fn walk_hook(&mut self, hook: &HookDecl) {
        self.scopes.clear();
        self.hook_bindings.clear();
        self.hook_primary = None;
        self.execute_depth = 0;
        self.scopes.push(Scope::default());
        if let Some(binding) = hook.bindings.first()
            && let Some(name) = &binding.name
        {
            let range = name.span;
            self.definitions.push(DocumentDefinition {
                name: name.text.clone(),
                kind: DocumentSymbolKind::Parameter,
                range,
                path: None,
                scope: hook.body.span,
                visible_from: hook.body.span.start,
                detail: format!("hook binding {}: Entity", name.text),
            });
            self.hook_bindings.insert(name.text.clone(), range);
            self.hook_primary = Some(range);
        }
        if let Some(period) = &hook.period {
            self.walk_int_expr(period);
        }
        self.walk_statements(&hook.body.statements, hook.body.span);
        self.scopes.pop();
    }

    #[allow(clippy::too_many_lines)]
    fn walk_statements(&mut self, statements: &[Stmt], scope_span: Span) {
        for statement in statements {
            match statement {
                Stmt::Const(declaration) => {
                    if let Some(ty) = &declaration.ty {
                        self.reference_type_ref(ty);
                    }
                    self.walk_const_expr(&declaration.value);
                    let detail = self.const_detail(declaration);
                    self.define_value(
                        &declaration.name.text,
                        declaration.name.span,
                        scope_span,
                        declaration.span.end,
                        detail,
                        ValueBucket::Constant,
                    );
                    if let Some(struct_type) = self.infer_const_struct_type(declaration)
                        && let Some(scope) = self.scopes.last_mut()
                    {
                        scope
                            .struct_types
                            .insert(declaration.name.text.clone(), struct_type);
                    }
                    if let Some(element_type) =
                        self.infer_const_array_element_struct_type(declaration)
                        && let Some(scope) = self.scopes.last_mut()
                    {
                        scope
                            .array_element_struct_types
                            .insert(declaration.name.text.clone(), element_type);
                    }
                }
                Stmt::Let(declaration) => {
                    if let Some(arguments) = Self::anchor_spawn_args(&declaration.value) {
                        for argument in arguments {
                            self.walk_call_arg(argument, false);
                        }
                        self.define_value(
                            &declaration.name.text,
                            declaration.name.span,
                            scope_span,
                            declaration.span.end,
                            format!("anchor {}", declaration.name.text),
                            ValueBucket::Anchor,
                        );
                    } else {
                        if let Some(ty) = &declaration.ty {
                            self.reference_type_ref(ty);
                        }
                        self.walk_value_expr(&declaration.value);
                        let struct_type =
                            self.infer_struct_type(declaration.ty.as_ref(), &declaration.value);
                        let enum_type =
                            self.infer_enum_type(declaration.ty.as_ref(), &declaration.value);
                        let array_element_type = self.infer_array_element_struct_type(
                            declaration.ty.as_ref(),
                            &declaration.value,
                        );
                        let type_name = match (&declaration.ty, &struct_type, &declaration.value) {
                            (Some(ty), _, _) => type_ref_name(ty),
                            (None, Some(struct_type), _) => Self::struct_type_name(struct_type),
                            (None, None, _) if enum_type.is_some() => Self::enum_type_name(
                                enum_type.as_ref().unwrap_or_else(|| unreachable!()),
                            ),
                            (None, None, ValueExpr::Bool(_)) => "Bool".to_owned(),
                            (None, None, ValueExpr::Int(_)) => "Int".to_owned(),
                        };
                        self.define_value(
                            &declaration.name.text,
                            declaration.name.span,
                            scope_span,
                            declaration.span.end,
                            format!("let {}: {type_name}", declaration.name.text),
                            ValueBucket::Value,
                        );
                        if let Some(struct_type) = struct_type
                            && let Some(scope) = self.scopes.last_mut()
                        {
                            scope
                                .struct_types
                                .insert(declaration.name.text.clone(), struct_type);
                        }
                        if let Some(enum_type) = enum_type
                            && let Some(scope) = self.scopes.last_mut()
                        {
                            scope
                                .enum_types
                                .insert(declaration.name.text.clone(), enum_type);
                        }
                        if let Some(array_element_type) = array_element_type
                            && let Some(scope) = self.scopes.last_mut()
                        {
                            scope
                                .array_element_struct_types
                                .insert(declaration.name.text.clone(), array_element_type);
                        }
                    }
                }
                Stmt::LetText(declaration) => {
                    self.walk_text_expr(&declaration.value);
                    self.define_value(
                        &declaration.name.text,
                        declaration.name.span,
                        scope_span,
                        declaration.span.end,
                        format!("let {}: text", declaration.name.text),
                        ValueBucket::Value,
                    );
                }
                Stmt::Assign(statement) => {
                    self.reference_value(&statement.name.text, statement.name.span);
                    if !statement.fields.is_empty() {
                        let mut current =
                            self.lookup_value_struct_type(&statement.name.text).cloned();
                        for field in &statement.fields {
                            current = self.reference_struct_field(current.as_ref(), field);
                        }
                    }
                    self.walk_value_expr(&statement.value);
                    if let Some(index) = &statement.index {
                        self.walk_int_expr(index);
                    }
                }
                Stmt::State(declaration) => {
                    self.walk_int_expr(&declaration.value);
                    let detail = format!(
                        "state {} = {}",
                        declaration.name.text,
                        self.snippet(declaration.value.span())
                    );
                    self.define_value(
                        &declaration.name.text,
                        declaration.name.span,
                        scope_span,
                        declaration.span.end,
                        detail,
                        ValueBucket::State,
                    );
                }
                Stmt::Await(statement) => self.walk_value_expr(&statement.value),
                Stmt::Spawn(statement) => self.walk_int_expr(&statement.value),
                Stmt::Call(statement) => self.walk_call(statement),
                Stmt::If(statement) => {
                    self.walk_condition(&statement.condition);
                    self.walk_block(&statement.then_branch);
                    if let Some(branch) = &statement.else_branch {
                        self.walk_block(branch);
                    }
                }
                Stmt::While(statement) => self.walk_while(statement),
                Stmt::Return(statement) => {
                    if let Some(value) = &statement.value {
                        self.walk_value_expr(value);
                    }
                }
                Stmt::Execute(statement) => self.walk_execute(statement),
                Stmt::Raw(block) => {
                    for item in &block.items {
                        if let RawBlockItem::Command(command) = item {
                            for part in &command.parts {
                                if let RawCommandPart::Interpolation { argument, .. } = part {
                                    self.walk_call_arg(argument, false);
                                }
                            }
                        }
                    }
                }
                Stmt::Proc(_) => {}
            }
        }
    }

    fn walk_block(&mut self, block: &Block) {
        self.scopes.push(Scope::default());
        self.walk_statements(&block.statements, block.span);
        self.scopes.pop();
    }

    fn walk_while(&mut self, statement: &WhileStmt) {
        self.walk_condition(&statement.condition);
        self.walk_block(&statement.body);
    }

    fn walk_execute(&mut self, statement: &ExecuteStmt) {
        for clause in &statement.clauses {
            match clause {
                ExecuteClause::As(operand) => self.walk_selector_operand(operand),
                ExecuteClause::In(operand) => self.walk_text_operand(operand),
                ExecuteClause::Positioned { coordinates, .. } => {
                    for coordinate in coordinates {
                        self.walk_int_expr(coordinate);
                    }
                }
                ExecuteClause::At(operand) => match operand {
                    SelectorOperand::Single(SelectorValue::Binding(name))
                        if self.lookup_anchor(&name.text).is_some() =>
                    {
                        self.reference_anchor(&name.text, name.span);
                    }
                    SelectorOperand::Single(value) => self.walk_selector(value),
                    SelectorOperand::List { elements, .. } => {
                        for value in elements {
                            self.walk_selector(value);
                        }
                    }
                },
                ExecuteClause::AtNearestBlock(target) | ExecuteClause::AtEachBlock(target) => {
                    self.walk_text_operand(&target.block);
                    self.walk_int_expr(&target.radius);
                }
                ExecuteClause::AtTargetBlock(target) => self.walk_text_operand(&target.block),
            }
        }
        self.execute_depth += 1;
        self.walk_block(&statement.body);
        self.execute_depth -= 1;
    }

    fn walk_selector_operand(&mut self, operand: &SelectorOperand) {
        match operand {
            SelectorOperand::Single(value) => self.walk_selector(value),
            SelectorOperand::List { elements, .. } => {
                for value in elements {
                    self.walk_selector(value);
                }
            }
        }
    }

    fn walk_text_operand(&mut self, operand: &TextOperand) {
        if let TextOperand::List { elements, .. } = operand {
            for expression in elements {
                self.walk_text_expr(expression);
            }
        }
    }

    fn define_value(
        &mut self,
        name: &str,
        range: Span,
        scope: Span,
        visible_from: usize,
        detail: String,
        bucket: ValueBucket,
    ) {
        let kind = match bucket {
            ValueBucket::Constant => DocumentSymbolKind::Constant,
            ValueBucket::State => DocumentSymbolKind::State,
            ValueBucket::Value | ValueBucket::Anchor => DocumentSymbolKind::Variable,
        };
        self.definitions.push(DocumentDefinition {
            name: name.to_owned(),
            kind,
            range,
            path: None,
            scope,
            visible_from,
            detail,
        });
        if let Some(current) = self.scopes.last_mut() {
            match bucket {
                ValueBucket::Constant => {
                    current.constants.insert(name.to_owned(), range);
                }
                ValueBucket::Anchor => {
                    current.anchors.insert(name.to_owned(), range);
                }
                ValueBucket::Value | ValueBucket::State => {
                    current.values.insert(name.to_owned(), range);
                }
            }
        }
    }

    fn lookup_value(&self, name: &str) -> Option<Span> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.values.get(name).copied())
    }

    fn lookup_constant(&self, name: &str) -> Option<Span> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.constants.get(name).copied())
            .or_else(|| self.top_constants.get(name).copied())
    }

    fn lookup_anchor(&self, name: &str) -> Option<Span> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.anchors.get(name).copied())
    }

    fn lookup_value_struct_type(&self, name: &str) -> Option<&StructTypeRef> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.struct_types.get(name))
            .or_else(|| self.top_constant_struct_types.get(name))
    }

    fn lookup_array_element_struct_type(&self, name: &str) -> Option<&StructTypeRef> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.array_element_struct_types.get(name))
            .or_else(|| self.top_constant_array_element_struct_types.get(name))
    }

    fn lookup_value_enum_type(&self, name: &str) -> Option<&EnumTypeRef> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.enum_types.get(name))
    }

    fn infer_const_struct_type(&self, declaration: &ConstDecl) -> Option<StructTypeRef> {
        declaration.ty.as_ref().map_or_else(
            || match &declaration.value {
                ConstExpr::Int(IntExpr::StructLiteral { path, .. }) => {
                    self.resolve_struct_type_path(path)
                }
                _ => None,
            },
            |ty| type_ref_path(ty).and_then(|path| self.resolve_struct_type_path(path)),
        )
    }

    fn infer_const_array_element_struct_type(
        &self,
        declaration: &ConstDecl,
    ) -> Option<StructTypeRef> {
        match &declaration.ty {
            Some(TypeRef::Array(inner)) => self.struct_type_from_type_ref(None, inner),
            Some(_) => None,
            None => match &declaration.value {
                ConstExpr::Int(IntExpr::ArrayLiteral { elements, .. }) => elements
                    .first()
                    .and_then(|element| self.value_expr_struct_type(element)),
                _ => None,
            },
        }
    }

    fn struct_type_name(ty: &StructTypeRef) -> String {
        match ty {
            StructTypeRef::Local(name) | StructTypeRef::External(_, name) => name.clone(),
        }
    }

    fn enum_type_name(ty: &EnumTypeRef) -> String {
        match ty {
            EnumTypeRef::Local(name) | EnumTypeRef::External(_, name) => name.clone(),
        }
    }

    fn infer_enum_type(&self, ty: Option<&TypeRef>, value: &ValueExpr) -> Option<EnumTypeRef> {
        if let Some(path) = ty.and_then(type_ref_path) {
            return self.resolve_enum_type_path(path);
        }
        if ty.is_some() {
            return None;
        }
        let ValueExpr::Int(expression) = value else {
            return None;
        };
        self.int_expr_enum_type(expression)
    }

    fn infer_struct_type(&self, ty: Option<&TypeRef>, value: &ValueExpr) -> Option<StructTypeRef> {
        if let Some(path) = ty.and_then(type_ref_path) {
            return self.resolve_struct_type_path(path);
        }
        if ty.is_some() {
            return None;
        }
        let ValueExpr::Int(expression) = value else {
            return None;
        };
        self.infer_struct_int_type(expression)
    }

    fn infer_array_element_struct_type(
        &self,
        ty: Option<&TypeRef>,
        value: &ValueExpr,
    ) -> Option<StructTypeRef> {
        if let Some(TypeRef::Array(inner)) = ty {
            return self.struct_type_from_type_ref(None, inner);
        }
        if ty.is_some() {
            return None;
        }
        let ValueExpr::Int(expression) = value else {
            return None;
        };
        match expression {
            IntExpr::ArrayLiteral { elements, .. } => elements
                .first()
                .and_then(|element| self.value_expr_struct_type(element)),
            _ => self.int_expr_array_element_struct_type(expression),
        }
    }

    fn value_expr_struct_type(&self, value: &ValueExpr) -> Option<StructTypeRef> {
        match value {
            ValueExpr::Int(expression) => self.int_expr_struct_type(expression),
            ValueExpr::Bool(_) => None,
        }
    }

    fn infer_struct_int_type(&self, expression: &IntExpr) -> Option<StructTypeRef> {
        self.int_expr_struct_type(expression)
    }

    fn int_expr_struct_type(&self, expression: &IntExpr) -> Option<StructTypeRef> {
        match expression {
            IntExpr::StructLiteral { path, .. } => self.resolve_struct_type_path(path),
            IntExpr::Group { inner, .. } | IntExpr::Await { value: inner, .. } => {
                self.int_expr_struct_type(inner)
            }
            IntExpr::Constant(path) => {
                if path.segments.len() == 1 {
                    self.lookup_value_struct_type(&path.segments[0].text)
                        .cloned()
                } else if self.struct_local_path(path) {
                    let first = path.segments.first()?;
                    let mut current = self.lookup_value_struct_type(&first.text).cloned();
                    for segment in &path.segments[1..] {
                        current = self.struct_field_next_type(current.as_ref(), &segment.text);
                    }
                    current
                } else {
                    None
                }
            }
            IntExpr::Field { base, field, .. } => {
                let base_type = self.int_expr_struct_type(base);
                self.struct_field_next_type(base_type.as_ref(), &field.text)
            }
            IntExpr::Index { base, .. } => self.int_expr_array_element_struct_type(base),
            IntExpr::AssociatedCall {
                type_path, name, ..
            } => self
                .associated_method_return(type_path, &name.text)
                .and_then(|info| info.struct_type),
            IntExpr::Call { callee, .. } => Self::call_method_parts(callee)
                .and_then(|(receiver, method)| self.receiver_method_return(&receiver, &method.text))
                .and_then(|info| info.struct_type),
            IntExpr::MethodCall {
                receiver, method, ..
            } if matches!(method.text.as_str(), "push" | "concat" | "remove") => {
                self.int_expr_array_element_struct_type(receiver)
            }
            IntExpr::MethodCall {
                receiver, method, ..
            } => self
                .receiver_method_return(receiver, &method.text)
                .and_then(|info| info.struct_type),
            _ => None,
        }
    }

    fn int_expr_array_element_struct_type(&self, expression: &IntExpr) -> Option<StructTypeRef> {
        match expression {
            IntExpr::Constant(path) if path.segments.len() == 1 => self
                .lookup_array_element_struct_type(&path.segments[0].text)
                .cloned(),
            IntExpr::Field { base, field, .. } => {
                let base_type = self.int_expr_struct_type(base)?;
                self.struct_field_array_element_type(&base_type, &field.text)
            }
            IntExpr::ArrayLiteral { elements, .. } => elements
                .first()
                .and_then(|element| self.value_expr_struct_type(element)),
            IntExpr::AssociatedCall {
                type_path, name, ..
            } => self
                .associated_method_return(type_path, &name.text)
                .and_then(|info| info.array_element),
            IntExpr::Call { callee, .. } => Self::call_method_parts(callee)
                .and_then(|(receiver, method)| self.receiver_method_return(&receiver, &method.text))
                .and_then(|info| info.array_element),
            IntExpr::MethodCall {
                receiver, method, ..
            } if matches!(method.text.as_str(), "push" | "concat" | "remove") => {
                self.int_expr_array_element_struct_type(receiver)
            }
            IntExpr::MethodCall {
                receiver, method, ..
            } => self
                .receiver_method_return(receiver, &method.text)
                .and_then(|info| info.array_element),
            IntExpr::Group { inner, .. } | IntExpr::Await { value: inner, .. } => {
                self.int_expr_array_element_struct_type(inner)
            }
            _ => None,
        }
    }

    fn int_expr_enum_type(&self, expression: &IntExpr) -> Option<EnumTypeRef> {
        match expression {
            IntExpr::EnumVariant { path, .. } => self.resolve_enum_type_path(path),
            IntExpr::Group { inner, .. } | IntExpr::Await { value: inner, .. } => {
                self.int_expr_enum_type(inner)
            }
            IntExpr::Constant(path) if path.segments.len() == 1 => {
                self.lookup_value_enum_type(&path.segments[0].text).cloned()
            }
            IntExpr::AssociatedCall {
                type_path, name, ..
            } => self
                .associated_method_return(type_path, &name.text)
                .and_then(|info| info.enum_type),
            IntExpr::Call { callee, .. } => Self::call_method_parts(callee)
                .and_then(|(receiver, method)| self.receiver_method_return(&receiver, &method.text))
                .and_then(|info| info.enum_type),
            IntExpr::MethodCall {
                receiver, method, ..
            } => self
                .receiver_method_return(receiver, &method.text)
                .and_then(|info| info.enum_type),
            IntExpr::Field { base, field, .. } => {
                let base_type = self.int_expr_struct_type(base)?;
                let field_type = self.struct_field_declared_type(&base_type, &field.text)?;
                let path = type_ref_path(&field_type)?;
                match &base_type {
                    StructTypeRef::Local(_) => self.resolve_enum_type_path(path),
                    StructTypeRef::External(module_id, _) => {
                        let context = self.module_context?;
                        let module = context.graph.module_by_id(module_id)?;
                        self.resolve_relative_enum_type(module, path)
                    }
                }
            }
            _ => None,
        }
    }

    fn call_method_parts(callee: &Path) -> Option<(IntExpr, &Name)> {
        if callee.segments.len() < 2 {
            return None;
        }
        let (method, receiver_segments) = callee.segments.split_last()?;
        let receiver_span = receiver_segments
            .first()
            .zip(receiver_segments.last())
            .map_or(callee.span, |(first, last)| first.span.join(last.span));
        let receiver = IntExpr::Constant(Path {
            segments: receiver_segments.to_vec(),
            span: receiver_span,
        });
        Some((receiver, method))
    }

    fn receiver_method_return(&self, receiver: &IntExpr, method: &str) -> Option<MethodReturnInfo> {
        if let Some(owner) = self.int_expr_struct_type(receiver) {
            return self.method_return_for(&owner, method);
        }
        let owner = self.int_expr_enum_type(receiver)?;
        self.method_return_for_enum(&owner, method)
    }

    fn return_struct_type(&self, return_type: &ValueType) -> Option<StructTypeRef> {
        let ValueType::Value(ty) = return_type else {
            return None;
        };
        self.resolve_struct_type_path(type_ref_path(ty)?)
    }

    fn return_array_element_struct_type(&self, return_type: &ValueType) -> Option<StructTypeRef> {
        let ValueType::Value(TypeRef::Array(inner)) = return_type else {
            return None;
        };
        self.resolve_struct_type_path(type_ref_path(inner)?)
    }

    fn return_enum_type(&self, return_type: &ValueType) -> Option<EnumTypeRef> {
        let ValueType::Value(ty) = return_type else {
            return None;
        };
        self.resolve_enum_type_path(type_ref_path(ty)?)
    }

    fn method_return_from_declaration(
        &self,
        module: &ResolvedModule,
        declaration: &FnDecl,
    ) -> MethodReturnInfo {
        let ValueType::Value(ty) = &declaration.return_type else {
            return MethodReturnInfo::default();
        };
        let resolve = |path: &Path| self.resolve_relative_struct_type(module, path);
        let resolve_enum = |path: &Path| self.resolve_relative_enum_type(module, path);
        match ty {
            TypeRef::Named(path) | TypeRef::Generic { path, .. } => MethodReturnInfo {
                struct_type: resolve(path),
                array_element: None,
                enum_type: resolve_enum(path),
            },
            TypeRef::Array(inner) => {
                let Some(path) = type_ref_path(inner) else {
                    return MethodReturnInfo::default();
                };
                MethodReturnInfo {
                    struct_type: None,
                    array_element: resolve(path),
                    enum_type: None,
                }
            }
            TypeRef::Int | TypeRef::Bool | TypeRef::Associated { .. } => {
                MethodReturnInfo::default()
            }
        }
    }

    fn graph_method_return(
        &self,
        definer: &ModuleId,
        type_name: &str,
        method: &str,
    ) -> Option<MethodReturnInfo> {
        let context = self.module_context?;
        let declarations = context
            .graph
            .method_declarations(definer, type_name, method);
        if declarations.is_empty() {
            return None;
        }
        declarations
            .iter()
            .map(|(module, declaration)| self.method_return_from_declaration(module, declaration))
            .find(|info| !info.is_empty())
            .or_else(|| {
                declarations.first().map(|(module, declaration)| {
                    self.method_return_from_declaration(module, declaration)
                })
            })
    }

    fn method_return_for_named(
        &self,
        type_name: &str,
        definer: Option<ModuleId>,
        method: &str,
    ) -> Option<MethodReturnInfo> {
        let local_eligible = match (definer.as_ref(), self.module_context) {
            (None, _) => true,
            (Some(definer), Some(context)) => context
                .current
                .is_some_and(|current| current.id == *definer),
            (Some(_), None) => false,
        };
        if local_eligible
            && let Some(infos) = self
                .method_returns
                .get(&(type_name.to_owned(), method.to_owned()))
        {
            return infos
                .iter()
                .find(|info| !info.is_empty())
                .or_else(|| infos.first())
                .cloned();
        }
        self.graph_method_return(&definer?, type_name, method)
    }

    fn method_return_for(&self, owner: &StructTypeRef, method: &str) -> Option<MethodReturnInfo> {
        let type_name = Self::struct_type_name(owner);
        let definer = match owner {
            StructTypeRef::Local(_) => self
                .module_context
                .and_then(|context| context.current)
                .map(|current| current.id.clone()),
            StructTypeRef::External(module_id, _) => Some(module_id.clone()),
        };
        self.method_return_for_named(&type_name, definer, method)
    }

    fn method_return_for_enum(
        &self,
        owner: &EnumTypeRef,
        method: &str,
    ) -> Option<MethodReturnInfo> {
        let type_name = Self::enum_type_name(owner);
        let definer = match owner {
            EnumTypeRef::Local(_) => self
                .module_context
                .and_then(|context| context.current)
                .map(|current| current.id.clone()),
            EnumTypeRef::External(module_id, _) => Some(module_id.clone()),
        };
        self.method_return_for_named(&type_name, definer, method)
    }

    fn associated_method_return(&self, type_path: &Path, method: &str) -> Option<MethodReturnInfo> {
        let type_name = type_path.segments.last()?.text.clone();
        let definer = self.resolve_type_definer(type_path);
        self.method_return_for_named(&type_name, definer, method)
    }

    fn struct_type_from_type_ref(
        &self,
        owner: Option<&StructTypeRef>,
        ty: &TypeRef,
    ) -> Option<StructTypeRef> {
        let path = type_ref_path(ty)?;
        match owner {
            Some(StructTypeRef::External(module_id, _)) => {
                let context = self.module_context?;
                let module = context.graph.module_by_id(module_id)?;
                self.resolve_relative_struct_type(module, path)
            }
            _ => self.resolve_struct_type_path(path),
        }
    }

    fn struct_field_declared_type(&self, current: &StructTypeRef, name: &str) -> Option<TypeRef> {
        match current {
            StructTypeRef::Local(struct_name) => self
                .struct_field_types
                .get(&(struct_name.clone(), name.to_owned()))
                .cloned(),
            StructTypeRef::External(module_id, struct_name) => {
                let context = self.module_context?;
                let module = context.graph.module_by_id(module_id)?;
                module
                    .program
                    .structs
                    .iter()
                    .find(|structure| structure.name.text == *struct_name)?
                    .fields
                    .iter()
                    .find(|field| field.name.text == name)
                    .map(|field| field.ty.clone())
            }
        }
    }

    fn struct_field_next_type(
        &self,
        current: Option<&StructTypeRef>,
        name: &str,
    ) -> Option<StructTypeRef> {
        let current = current?;
        let ty = self.struct_field_declared_type(current, name)?;
        self.struct_type_from_type_ref(Some(current), &ty)
    }

    fn struct_field_array_element_type(
        &self,
        current: &StructTypeRef,
        name: &str,
    ) -> Option<StructTypeRef> {
        let ty = self.struct_field_declared_type(current, name)?;
        let TypeRef::Array(inner) = ty else {
            return None;
        };
        self.struct_type_from_type_ref(Some(current), &inner)
    }

    fn resolve_struct_type_path(&self, path: &Path) -> Option<StructTypeRef> {
        if path.segments.len() == 1 {
            let name = &path.segments[0].text;
            if self.structs.contains_key(name) {
                return Some(StructTypeRef::Local(name.clone()));
            }
            let context = self.module_context?;
            let current = context.current?;
            context.graph.imported_struct(current, name)?;
            let target = current.imported_type_names.get(name)?.clone();
            return Some(StructTypeRef::External(target, name.clone()));
        }
        if path.segments.len() == 3 {
            let id = ModuleId {
                namespace: path.segments[0].text.clone(),
                stem: path.segments[1].text.clone(),
            };
            let name = &path.segments[2].text;
            let context = self.module_context?;
            context.graph.exported_struct(&id, name)?;
            return Some(StructTypeRef::External(id, name.clone()));
        }
        None
    }

    fn resolve_relative_struct_type(
        &self,
        module: &ResolvedModule,
        path: &Path,
    ) -> Option<StructTypeRef> {
        if path.segments.len() == 1 {
            let name = &path.segments[0].text;
            if module
                .program
                .structs
                .iter()
                .any(|structure| structure.name.text == *name)
            {
                return Some(StructTypeRef::External(module.id.clone(), name.clone()));
            }
            let context = self.module_context?;
            let target = module.imported_type_names.get(name)?;
            context.graph.exported_struct(target, name)?;
            return Some(StructTypeRef::External(target.clone(), name.clone()));
        }
        if path.segments.len() == 3 {
            let id = ModuleId {
                namespace: path.segments[0].text.clone(),
                stem: path.segments[1].text.clone(),
            };
            let name = &path.segments[2].text;
            let context = self.module_context?;
            context.graph.exported_struct(&id, name)?;
            return Some(StructTypeRef::External(id, name.clone()));
        }
        None
    }

    fn resolve_enum_type_path(&self, path: &Path) -> Option<EnumTypeRef> {
        if path.segments.len() == 1 {
            let name = &path.segments[0].text;
            if self.enums.contains_key(name) {
                return Some(EnumTypeRef::Local(name.clone()));
            }
            let context = self.module_context?;
            let current = context.current?;
            context.graph.imported_enum(current, name)?;
            let target = current.imported_type_names.get(name)?.clone();
            return Some(EnumTypeRef::External(target, name.clone()));
        }
        if path.segments.len() == 3 {
            let id = ModuleId {
                namespace: path.segments[0].text.clone(),
                stem: path.segments[1].text.clone(),
            };
            let name = &path.segments[2].text;
            let context = self.module_context?;
            context.graph.exported_enum(&id, name)?;
            return Some(EnumTypeRef::External(id, name.clone()));
        }
        None
    }

    fn resolve_relative_enum_type(
        &self,
        module: &ResolvedModule,
        path: &Path,
    ) -> Option<EnumTypeRef> {
        if path.segments.len() == 1 {
            let name = &path.segments[0].text;
            if module
                .program
                .enums
                .iter()
                .any(|enumeration| enumeration.name.text == *name)
            {
                return Some(EnumTypeRef::External(module.id.clone(), name.clone()));
            }
            let context = self.module_context?;
            let target = module.imported_type_names.get(name)?;
            context.graph.exported_enum(target, name)?;
            return Some(EnumTypeRef::External(target.clone(), name.clone()));
        }
        if path.segments.len() == 3 {
            let id = ModuleId {
                namespace: path.segments[0].text.clone(),
                stem: path.segments[1].text.clone(),
            };
            let name = &path.segments[2].text;
            let context = self.module_context?;
            context.graph.exported_enum(&id, name)?;
            return Some(EnumTypeRef::External(id, name.clone()));
        }
        None
    }

    fn reference_struct_field(
        &mut self,
        current: Option<&StructTypeRef>,
        name: &Name,
    ) -> Option<StructTypeRef> {
        let Some(current) = current else {
            self.add_occurrence(&name.text, name.span, None, None);
            return None;
        };
        let mut next = None;
        let mut found = false;
        match current {
            StructTypeRef::Local(struct_name) => {
                let key = (struct_name.clone(), name.text.clone());
                if let Some(target) = self.struct_fields.get(&key).copied() {
                    found = true;
                    self.add_occurrence(&name.text, name.span, Some(target), None);
                    next = self.struct_field_types.get(&key).and_then(|ty| match ty {
                        TypeRef::Named(path) => self.resolve_struct_type_path(path),
                        _ => None,
                    });
                }
            }
            StructTypeRef::External(module_id, struct_name) => {
                if let Some(context) = self.module_context
                    && let Some(module) = context.graph.module_by_id(module_id)
                    && let Some(structure) = module
                        .program
                        .structs
                        .iter()
                        .find(|structure| structure.name.text == *struct_name)
                    && let Some(field) = structure
                        .fields
                        .iter()
                        .find(|field| field.name.text == name.text)
                {
                    found = true;
                    next = match &field.ty {
                        TypeRef::Named(path) => self.resolve_relative_struct_type(module, path),
                        _ => None,
                    };
                    let target = ExternalTarget {
                        path: module.path.clone(),
                        range: field.name.span,
                        kind: DocumentSymbolKind::Field,
                        detail: format!("field {}: {}", field.name.text, type_ref_name(&field.ty)),
                    };
                    self.add_external_occurrence(&name.text, name.span, target);
                }
            }
        }
        if !found {
            self.add_occurrence(&name.text, name.span, None, None);
        }
        next
    }

    fn struct_local_path(&self, path: &Path) -> bool {
        path.segments.len() >= 2
            && self
                .lookup_value_struct_type(&path.segments[0].text)
                .is_some()
    }

    fn reference_struct_path(&mut self, path: &Path) {
        let Some(first) = path.segments.first() else {
            return;
        };
        self.reference_value(&first.text, first.span);
        let mut current = self.lookup_value_struct_type(&first.text).cloned();
        for segment in &path.segments[1..] {
            current = self.reference_struct_field(current.as_ref(), segment);
        }
    }

    fn resolve_type_definer(&self, type_path: &Path) -> Option<ModuleId> {
        let context = self.module_context?;
        if type_path.segments.len() == 1 {
            let name = &type_path.segments[0].text;
            let current = context.current?;
            if current
                .program
                .structs
                .iter()
                .any(|structure| structure.name.text == *name)
                || current
                    .program
                    .enums
                    .iter()
                    .any(|enumeration| enumeration.name.text == *name)
                || current
                    .program
                    .traits
                    .iter()
                    .any(|declaration| declaration.name.text == *name)
            {
                return Some(current.id.clone());
            }
            return current.imported_type_names.get(name).cloned();
        }
        if type_path.segments.len() == 3 {
            return Some(ModuleId {
                namespace: type_path.segments[0].text.clone(),
                stem: type_path.segments[1].text.clone(),
            });
        }
        None
    }

    #[allow(clippy::too_many_lines)]
    fn reference_resolved_method(
        &mut self,
        method: &Name,
        type_label: &str,
        type_name: &str,
        definer: Option<&ModuleId>,
        arguments: &[ArgumentKind],
        mode: OverloadCallMode,
    ) {
        let local_eligible = match (definer, self.module_context) {
            (None, None) => true,
            (Some(definer), Some(context)) => context
                .current
                .is_some_and(|current| current.id == *definer),
            (None, Some(_)) | (Some(_), None) => false,
        };
        if local_eligible
            && let Some(targets) = self
                .methods
                .get(&(type_name.to_owned(), method.text.clone()))
            && let Some(index) = select_overload_index(targets, arguments, mode)
        {
            let target = &targets[index];
            self.add_occurrence(
                &method.text,
                method.span,
                Some(target.span),
                Some(target.detail.clone()),
            );
            return;
        }
        if let Some(context) = self.module_context {
            let mut found: Option<(String, ModuleId, Span, String)> = None;
            if let Some(definer) = definer {
                let declarations =
                    context
                        .graph
                        .method_declarations(definer, type_name, &method.text);
                if !declarations.is_empty() {
                    let targets: Vec<OverloadTarget> = declarations
                        .iter()
                        .map(|(_, declaration)| {
                            method_overload_target(
                                declaration,
                                method_detail(type_label, declaration),
                            )
                        })
                        .collect();
                    if let Some(index) = select_overload_index(&targets, arguments, mode) {
                        let (module, declaration) = declarations[index];
                        found = Some((
                            module.path.clone(),
                            module.id.clone(),
                            declaration.name.span,
                            method_detail(type_label, declaration),
                        ));
                    }
                }
                if found.is_none() {
                    let declarations =
                        context
                            .graph
                            .trait_method_declarations(definer, type_name, &method.text);
                    if !declarations.is_empty() {
                        let targets: Vec<OverloadTarget> = declarations
                            .iter()
                            .map(|(_, declaration)| {
                                method_overload_target(
                                    declaration,
                                    method_detail(type_name, declaration),
                                )
                            })
                            .collect();
                        if let Some(index) = select_overload_index(&targets, arguments, mode) {
                            let (module, declaration) = declarations[index];
                            found = Some((
                                module.path.clone(),
                                module.id.clone(),
                                declaration.name.span,
                                method_detail(type_name, declaration),
                            ));
                        }
                    }
                }
            }
            if found.is_none() {
                let all = context.graph.trait_methods_by_name(&method.text);
                let filtered: Vec<_> = all
                    .iter()
                    .copied()
                    .filter(|(_, trait_name, _)| trait_name == &type_name)
                    .collect();
                let candidates = if filtered.is_empty() { all } else { filtered };
                if !candidates.is_empty() {
                    let targets: Vec<OverloadTarget> = candidates
                        .iter()
                        .map(|(_, trait_name, declaration)| {
                            method_overload_target(
                                declaration,
                                method_detail(trait_name, declaration),
                            )
                        })
                        .collect();
                    if let Some(index) = select_overload_index(&targets, arguments, mode) {
                        let (module, trait_name, declaration) = candidates[index];
                        found = Some((
                            module.path.clone(),
                            module.id.clone(),
                            declaration.name.span,
                            method_detail(trait_name, declaration),
                        ));
                    }
                }
            }
            if let Some((path, module_id, range, detail)) = found {
                if context
                    .current
                    .is_some_and(|current| current.id == module_id)
                {
                    self.add_occurrence(&method.text, method.span, Some(range), Some(detail));
                } else {
                    let target = ExternalTarget {
                        path,
                        range,
                        kind: DocumentSymbolKind::Function,
                        detail,
                    };
                    self.add_external_occurrence(&method.text, method.span, target);
                }
                return;
            }
        }
        let mut trait_targets = Vec::new();
        for ((_, candidate), targets) in &self.trait_methods {
            if candidate == &method.text {
                trait_targets.extend(targets.iter().cloned());
            }
        }
        if let Some(index) = select_overload_index(&trait_targets, arguments, mode) {
            let target = &trait_targets[index];
            self.add_occurrence(
                &method.text,
                method.span,
                Some(target.span),
                Some(target.detail.clone()),
            );
            return;
        }
        self.add_occurrence(
            &method.text,
            method.span,
            None,
            Some(format!("method {type_label}::{}", method.text)),
        );
    }

    fn reference_associated_method(
        &mut self,
        type_path: &Path,
        method: &Name,
        arguments: &[ArgumentKind],
    ) {
        let type_label = type_path.joined();
        let type_name = type_path
            .segments
            .last()
            .map_or_else(String::new, |segment| segment.text.clone());
        let definer = self.resolve_type_definer(type_path);
        self.reference_resolved_method(
            method,
            &type_label,
            &type_name,
            definer.as_ref(),
            arguments,
            OverloadCallMode::Associated,
        );
    }

    fn reference_method_by_receiver_type(
        &mut self,
        receiver_type: Option<&StructTypeRef>,
        method: &Name,
        arguments: &[ArgumentKind],
    ) {
        if receiver_type.is_none()
            && let Some(trait_name) = self.current_trait.clone()
            && self.reference_trait_method(&trait_name, method, arguments)
        {
            return;
        }
        let (type_label, type_name, definer) = match receiver_type {
            Some(StructTypeRef::Local(name)) => (
                name.clone(),
                name.clone(),
                self.module_context
                    .and_then(|context| context.current)
                    .map(|current| current.id.clone()),
            ),
            Some(StructTypeRef::External(module_id, name)) => {
                (name.clone(), name.clone(), Some(module_id.clone()))
            }
            None => ("value".to_owned(), "value".to_owned(), None),
        };
        self.reference_resolved_method(
            method,
            &type_label,
            &type_name,
            definer.as_ref(),
            arguments,
            OverloadCallMode::Method,
        );
    }

    fn reference_method_by_enum_type(
        &mut self,
        receiver_type: &EnumTypeRef,
        method: &Name,
        arguments: &[ArgumentKind],
    ) {
        let (type_label, type_name, definer) = match receiver_type {
            EnumTypeRef::Local(name) => (
                name.clone(),
                name.clone(),
                self.module_context
                    .and_then(|context| context.current)
                    .map(|current| current.id.clone()),
            ),
            EnumTypeRef::External(module_id, name) => {
                (name.clone(), name.clone(), Some(module_id.clone()))
            }
        };
        self.reference_resolved_method(
            method,
            &type_label,
            &type_name,
            definer.as_ref(),
            arguments,
            OverloadCallMode::Method,
        );
    }

    fn reference_trait_method(
        &mut self,
        trait_name: &str,
        method: &Name,
        arguments: &[ArgumentKind],
    ) -> bool {
        let local_targets = self.local_trait_method_targets(trait_name, &method.text);
        if let Some(index) =
            select_overload_index(&local_targets, arguments, OverloadCallMode::Method)
        {
            let target = &local_targets[index];
            self.add_occurrence(
                &method.text,
                method.span,
                Some(target.span),
                Some(target.detail.clone()),
            );
            return true;
        }
        if !local_targets.is_empty() {
            return false;
        }
        let current_id = self
            .module_context
            .and_then(|context| context.current)
            .map(|current| current.id.clone());
        let external = self
            .external_trait_by_name(trait_name)
            .and_then(|(module, declaration)| {
                let methods: Vec<_> = declaration
                    .methods
                    .iter()
                    .filter(|candidate| candidate.name.text == method.text)
                    .collect();
                if methods.is_empty() {
                    return None;
                }
                let targets: Vec<OverloadTarget> = methods
                    .iter()
                    .map(|candidate| {
                        method_overload_target(
                            candidate,
                            method_detail(&declaration.name.text, candidate),
                        )
                    })
                    .collect();
                let index = select_overload_index(&targets, arguments, OverloadCallMode::Method)?;
                let trait_method = methods[index];
                Some((
                    module.path.clone(),
                    module.id.clone(),
                    trait_method.name.span,
                    method_detail(&declaration.name.text, trait_method),
                ))
            });
        let Some((path, module_id, range, detail)) = external else {
            return false;
        };
        if current_id.as_ref() == Some(&module_id) {
            self.add_occurrence(&method.text, method.span, Some(range), Some(detail));
        } else {
            let target = ExternalTarget {
                path,
                range,
                kind: DocumentSymbolKind::Function,
                detail,
            };
            self.add_external_occurrence(&method.text, method.span, target);
        }
        true
    }

    fn local_trait_method_targets(&self, trait_name: &str, method: &str) -> Vec<OverloadTarget> {
        let mut stack = vec![trait_name.to_owned()];
        let mut seen = BTreeSet::new();
        let mut targets = Vec::new();
        while let Some(current) = stack.pop() {
            if !seen.insert(current.clone()) {
                continue;
            }
            if let Some(found) = self
                .trait_methods
                .get(&(current.clone(), method.to_owned()))
            {
                targets.extend(found.iter().cloned());
            }
            if let Some(supertraits) = self.trait_supertraits.get(&current) {
                for supertrait in supertraits {
                    if let Some(path) = type_ref_path(supertrait)
                        && let Some(segment) = path.segments.last()
                    {
                        stack.push(segment.text.clone());
                    }
                }
            }
        }
        targets
    }

    fn walk_method_callee(&mut self, callee: &Path, args: &[CallArg]) -> bool {
        if callee.segments.len() < 2 {
            return false;
        }
        let Some((method, receiver_segments)) = callee.segments.split_last() else {
            return false;
        };
        let receiver_span = receiver_segments
            .first()
            .zip(receiver_segments.last())
            .map_or(callee.span, |(first, last)| first.span.join(last.span));
        let receiver_path = Path {
            segments: receiver_segments.to_vec(),
            span: receiver_span,
        };
        let receiver_expr = IntExpr::Constant(receiver_path.clone());
        let receiver_type = self.int_expr_struct_type(&receiver_expr);
        let receiver_enum = self.int_expr_enum_type(&receiver_expr);
        if receiver_type.is_none()
            && receiver_enum.is_none()
            && self.lookup_value(&receiver_segments[0].text).is_none()
        {
            return false;
        }
        if receiver_segments.len() == 1 {
            self.reference_value(&receiver_segments[0].text, receiver_segments[0].span);
        } else {
            self.reference_struct_path(&receiver_path);
        }
        let arguments = call_argument_kinds(args);
        if let Some(receiver_enum) = receiver_enum.as_ref() {
            self.reference_method_by_enum_type(receiver_enum, method, &arguments);
        } else {
            self.reference_method_by_receiver_type(receiver_type.as_ref(), method, &arguments);
        }
        true
    }

    fn reference_value(&mut self, name: &str, span: Span) {
        self.add_occurrence(name, span, self.lookup_value(name), None);
    }

    fn reference_anchor(&mut self, name: &str, span: Span) {
        self.add_occurrence(name, span, self.lookup_anchor(name), None);
    }

    fn add_occurrence(
        &mut self,
        name: &str,
        span: Span,
        target: Option<Span>,
        detail: Option<String>,
    ) {
        self.occurrences.push(DocumentOccurrence {
            name: name.to_owned(),
            span,
            target,
            target_path: None,
            target_kind: None,
            detail,
        });
    }

    fn add_external_occurrence(&mut self, name: &str, span: Span, target: ExternalTarget) {
        self.occurrences.push(DocumentOccurrence {
            name: name.to_owned(),
            span,
            target: Some(target.range),
            target_path: Some(target.path),
            target_kind: Some(target.kind),
            detail: Some(target.detail),
        });
    }

    fn reference_type_params(&mut self, parameters: &[TypeParamDecl]) {
        for parameter in parameters {
            for bound in &parameter.bounds {
                self.reference_type_ref(bound);
            }
        }
    }

    fn reference_type_ref(&mut self, ty: &TypeRef) {
        match ty {
            TypeRef::Named(path) => self.reference_type_path(path),
            TypeRef::Generic { path, args } => {
                self.reference_type_path(path);
                for argument in args {
                    self.reference_type_ref(argument);
                }
            }
            TypeRef::Array(inner) => self.reference_type_ref(inner),
            TypeRef::Associated {
                base,
                trait_ref,
                name,
                ..
            } => {
                self.reference_type_ref(base);
                if let Some(trait_ref) = trait_ref {
                    self.reference_type_ref(trait_ref);
                }
                self.reference_associated_type(base, trait_ref.as_deref(), name);
            }
            TypeRef::Int | TypeRef::Bool => {}
        }
    }

    fn reference_associated_type(
        &mut self,
        base: &TypeRef,
        trait_ref: Option<&TypeRef>,
        name: &Name,
    ) {
        let trait_names = self.associated_trait_candidates(base, trait_ref);
        for trait_name in &trait_names {
            if let Some(target) = self
                .trait_associated_types
                .get(&(trait_name.clone(), name.text.clone()))
                .copied()
            {
                self.add_occurrence(
                    &name.text,
                    name.span,
                    Some(target),
                    Some(format!("associated type {trait_name}::{}", name.text)),
                );
                return;
            }
            let external =
                self.external_trait_by_name(trait_name)
                    .and_then(|(module, declaration)| {
                        let associated = declaration
                            .associated_types
                            .iter()
                            .find(|candidate| candidate.name.text == name.text)?;
                        Some((module.path.clone(), associated.name.span))
                    });
            if let Some((path, range)) = external {
                let target = ExternalTarget {
                    path,
                    range,
                    kind: DocumentSymbolKind::AssociatedType,
                    detail: format!("associated type {trait_name}::{}", name.text),
                };
                self.add_external_occurrence(&name.text, name.span, target);
                return;
            }
        }
        let detail = trait_names.first().map_or_else(
            || format!("associated type {}::{}", base.name(), name.text),
            |trait_name| format!("associated type {trait_name}::{}", name.text),
        );
        self.add_occurrence(&name.text, name.span, None, Some(detail));
    }

    fn associated_trait_candidates(
        &self,
        base: &TypeRef,
        trait_ref: Option<&TypeRef>,
    ) -> Vec<String> {
        if let Some(trait_ref) = trait_ref {
            return type_ref_path(trait_ref)
                .and_then(|path| path.segments.last())
                .map_or_else(Vec::new, |segment| vec![segment.text.clone()]);
        }
        let Some(base_name) = type_ref_path(base)
            .and_then(|path| path.segments.last())
            .map(|segment| segment.text.as_str())
        else {
            return Vec::new();
        };
        let mut candidates = Vec::new();
        if base_name == "Self" {
            if let Some(current) = &self.current_trait {
                candidates.push(current.clone());
            }
            return candidates;
        }
        if self.traits.contains_key(base_name) {
            candidates.push(base_name.to_owned());
        }
        if let Some(bounds) = self.current_type_param_bounds.get(base_name) {
            for bound in bounds {
                if let Some(trait_path) = type_ref_path(bound)
                    && let Some(segment) = trait_path.segments.last()
                    && !candidates.contains(&segment.text)
                {
                    candidates.push(segment.text.clone());
                }
            }
        }
        candidates
    }

    fn external_trait_by_name(&self, name: &str) -> Option<(&ResolvedModule, &TraitDecl)> {
        let context = self.module_context?;
        let current = context.current?;
        context.graph.imported_trait(current, name)
    }

    fn reference_type_path(&mut self, path: &Path) {
        if path.segments.len() == 1 {
            let segment = &path.segments[0];
            if let Some(target) = self.enums.get(&segment.text).copied() {
                self.add_occurrence(&segment.text, path.span, Some(target), None);
                return;
            }
            if let Some(target) = self.structs.get(&segment.text).copied() {
                self.add_occurrence(&segment.text, path.span, Some(target), None);
                return;
            }
            if let Some(target) = self.traits.get(&segment.text).copied() {
                self.add_occurrence(&segment.text, path.span, Some(target), None);
                return;
            }
            if segment.text == "Task" {
                self.add_occurrence(
                    &segment.text,
                    path.span,
                    None,
                    Some("builtin type Task".to_owned()),
                );
                return;
            }
            if segment.text == "Bool"
                && let Some(canonical) = &self.canonical_bool
            {
                let target = ExternalTarget {
                    path: canonical.path.clone(),
                    range: canonical.enumeration.name.span,
                    kind: DocumentSymbolKind::Enum,
                    detail: "standard-library enum Bool".to_owned(),
                };
                self.add_external_occurrence(&segment.text, path.span, target);
                return;
            }
        }
        if let Some((module, enumeration, name, span)) = self.external_enum_target(path) {
            let target = ExternalTarget {
                path: module.path.clone(),
                range: enumeration.name.span,
                kind: DocumentSymbolKind::Enum,
                detail: format!("enum {name}"),
            };
            self.add_external_occurrence(&name, span, target);
            return;
        }
        if let Some((module, structure, name, span)) = self.external_struct_target(path) {
            let target = ExternalTarget {
                path: module.path.clone(),
                range: structure.name.span,
                kind: DocumentSymbolKind::Struct,
                detail: format!("struct {name}"),
            };
            self.add_external_occurrence(&name, span, target);
            return;
        }
        if let Some((module, declaration, name, span)) = self.external_trait_target(path) {
            let target = ExternalTarget {
                path: module.path.clone(),
                range: declaration.name.span,
                kind: DocumentSymbolKind::Trait,
                detail: format!("trait {name}"),
            };
            self.add_external_occurrence(&name, span, target);
            return;
        }
        if path.segments.len() == 1 {
            self.add_occurrence(&path.segments[0].text, path.span, None, None);
        } else {
            self.add_occurrence(&path.joined(), path.span, None, None);
        }
    }

    fn reference_enum_variant(&mut self, path: &Path, variant: &Name) {
        self.reference_type_path(path);
        if path.segments.len() == 1
            && let Some(target) = self
                .enum_variants
                .get(&(path.segments[0].text.clone(), variant.text.clone()))
                .copied()
        {
            self.add_occurrence(&variant.text, variant.span, Some(target), None);
            return;
        }
        if let Some((module, enumeration, name, _)) = self.external_enum_target(path)
            && let Some(definition) = enumeration
                .variants
                .iter()
                .find(|candidate| candidate.name.text == variant.text)
        {
            let target = ExternalTarget {
                path: module.path.clone(),
                range: definition.name.span,
                kind: DocumentSymbolKind::EnumMember,
                detail: format!("enum variant {name}::{}", variant.text),
            };
            self.add_external_occurrence(&variant.text, variant.span, target);
            return;
        }
        if path.joined() == "Bool"
            && let Some(canonical) = &self.canonical_bool
            && let Some(definition) = canonical
                .enumeration
                .variants
                .iter()
                .find(|candidate| candidate.name.text == variant.text)
        {
            let target = ExternalTarget {
                path: canonical.path.clone(),
                range: definition.name.span,
                kind: DocumentSymbolKind::EnumMember,
                detail: format!("standard-library enum variant Bool::{}", variant.text),
            };
            self.add_external_occurrence(&variant.text, variant.span, target);
            return;
        }
        let detail = (path.joined() == "Bool")
            .then(|| format!("builtin enum variant Bool::{}", variant.text));
        self.add_occurrence(&variant.text, variant.span, None, detail);
    }

    fn external_trait_target(
        &self,
        path: &Path,
    ) -> Option<(&ResolvedModule, &TraitDecl, String, Span)> {
        let context = self.module_context?;
        if path.segments.len() == 1 {
            let name = &path.segments[0];
            let current = context.current?;
            let (module, declaration) = context.graph.imported_trait(current, &name.text)?;
            return Some((module, declaration, name.text.clone(), name.span));
        }
        if path.segments.len() == 3 {
            let id = ModuleId {
                namespace: path.segments[0].text.clone(),
                stem: path.segments[1].text.clone(),
            };
            let name = &path.segments[2];
            let (module, declaration) = context.graph.exported_trait(&id, &name.text)?;
            return Some((module, declaration, name.text.clone(), name.span));
        }
        None
    }

    fn external_struct_target(
        &self,
        path: &Path,
    ) -> Option<(&ResolvedModule, &StructDecl, String, Span)> {
        let context = self.module_context?;
        if path.segments.len() == 1 {
            let name = &path.segments[0];
            let current = context.current?;
            let (module, structure) = context.graph.imported_struct(current, &name.text)?;
            return Some((module, structure, name.text.clone(), name.span));
        }
        if path.segments.len() == 3 {
            let id = ModuleId {
                namespace: path.segments[0].text.clone(),
                stem: path.segments[1].text.clone(),
            };
            let name = &path.segments[2];
            let (module, structure) = context.graph.exported_struct(&id, &name.text)?;
            return Some((module, structure, name.text.clone(), name.span));
        }
        None
    }

    fn external_enum_target(
        &self,
        path: &Path,
    ) -> Option<(&ResolvedModule, &EnumDecl, String, Span)> {
        let context = self.module_context?;
        if path.segments.len() == 1 {
            let name = &path.segments[0];
            let current = context.current?;
            let (module, enumeration) = context.graph.imported_enum(current, &name.text)?;
            return Some((module, enumeration, name.text.clone(), name.span));
        }
        if path.segments.len() == 3 {
            let id = ModuleId {
                namespace: path.segments[0].text.clone(),
                stem: path.segments[1].text.clone(),
            };
            let name = &path.segments[2];
            let (module, enumeration) = context.graph.exported_enum(&id, &name.text)?;
            return Some((module, enumeration, name.text.clone(), name.span));
        }
        None
    }

    fn reference_constant(&mut self, path: &Path) {
        if self.struct_local_path(path) {
            self.reference_struct_path(path);
            return;
        }
        if path.segments.len() == 1 {
            let segment = &path.segments[0];
            if let Some(target) = self.lookup_value(&segment.text) {
                self.add_occurrence(&segment.text, path.span, Some(target), None);
                return;
            }
            if let Some(target) = self.lookup_constant(&segment.text) {
                self.add_occurrence(&segment.text, path.span, Some(target), None);
                return;
            }
        }
        if let Some((name, span, target)) = self.resolve_external_constant(path) {
            self.add_external_occurrence(&name, span, target);
            return;
        }
        let detail = match path.joined().as_str() {
            "std.time.TICK" | "TICK" => {
                Some("standard-library constant std.time.TICK = 1".to_owned())
            }
            "std.time.SECOND" | "SECOND" => {
                Some("standard-library constant std.time.SECOND = 20".to_owned())
            }
            _ => None,
        };
        self.add_occurrence(&path.joined(), path.span, None, detail);
    }

    fn walk_value_expr(&mut self, expression: &ValueExpr) {
        match expression {
            ValueExpr::Int(expression) => self.walk_int_expr(expression),
            ValueExpr::Bool(condition) => self.walk_condition(condition),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn walk_int_expr(&mut self, expression: &IntExpr) {
        match expression {
            IntExpr::Literal { .. }
            | IntExpr::BoolLiteral { .. }
            | IntExpr::EntityNbtInt { .. }
            | IntExpr::BlockNbtInt { .. }
            | IntExpr::EntityScore { .. }
            | IntExpr::BlockMatches { .. }
            | IntExpr::PositionInt { .. }
            | IntExpr::LocationScore { .. }
            | IntExpr::GlobalScore { .. }
            | IntExpr::GameTime { .. }
            | IntExpr::GameRule { .. } => {}
            IntExpr::BlockNbtMatches { nbt, .. } => self.walk_nbt_expr(nbt),
            IntExpr::EntityCount { selector, .. } => self.walk_selector(selector),
            IntExpr::PredicateMatches { condition, .. } => self.walk_text_expr(condition),
            IntExpr::Constant(path) => self.reference_constant(path),
            IntExpr::ArrayLiteral { elements, .. } => {
                for element in elements {
                    self.walk_value_expr(element);
                }
            }
            IntExpr::Index { base, index, .. } => {
                self.walk_int_expr(base);
                self.walk_int_expr(index);
            }
            IntExpr::Field { base, field, .. } => {
                self.walk_int_expr(base);
                let base_type = self.int_expr_struct_type(base);
                let _ = self.reference_struct_field(base_type.as_ref(), field);
            }
            IntExpr::MethodCall {
                receiver,
                method,
                args,
                ..
            } => {
                self.walk_int_expr(receiver);
                let receiver_type = self.int_expr_struct_type(receiver);
                let receiver_enum = self.int_expr_enum_type(receiver);
                let argument_kinds: Vec<ArgumentKind> =
                    args.iter().map(value_expr_argument_kind).collect();
                if receiver_type.is_some() {
                    self.reference_method_by_receiver_type(
                        receiver_type.as_ref(),
                        method,
                        &argument_kinds,
                    );
                } else if let Some(receiver_enum) = receiver_enum.as_ref() {
                    self.reference_method_by_enum_type(receiver_enum, method, &argument_kinds);
                } else {
                    match method.text.as_str() {
                        "len" | "push" | "concat" | "remove" => {
                            let detail = match method.text.as_str() {
                                "len" => "array method len() -> Int",
                                "push" => "array method push(value) -> Array<T>",
                                "concat" => "array method concat(other) -> Array<T>",
                                "remove" => "array method remove(index) -> Array<T>",
                                _ => "method",
                            };
                            self.add_occurrence(
                                &method.text,
                                method.span,
                                None,
                                Some(detail.to_owned()),
                            );
                        }
                        _ => self.reference_method_by_receiver_type(None, method, &argument_kinds),
                    }
                }
                for argument in args {
                    self.walk_value_expr(argument);
                }
            }
            IntExpr::StructLiteral { path, fields, .. } => {
                self.reference_type_path(path);
                let struct_type = self.resolve_struct_type_path(path);
                for field in fields {
                    let _ = self.reference_struct_field(struct_type.as_ref(), &field.name);
                    self.walk_value_expr(&field.value);
                }
            }
            IntExpr::EnumVariant { path, variant, .. } => {
                self.reference_enum_variant(path, variant);
            }
            IntExpr::Cast { value, ty, .. } => {
                self.walk_int_expr(value);
                self.reference_type_ref(ty);
            }
            IntExpr::Call { callee, args, .. } => {
                let argument_kinds = call_argument_kinds(args);
                if !self.walk_method_callee(callee, args) {
                    self.reference_callee(callee, &argument_kinds);
                }
                for argument in args {
                    self.walk_call_arg(argument, false);
                }
            }
            IntExpr::AssociatedCall {
                type_path,
                name,
                args,
                ..
            } => {
                self.reference_type_path(type_path);
                let argument_kinds = call_argument_kinds(args);
                self.reference_associated_method(type_path, name, &argument_kinds);
                for argument in args {
                    self.walk_call_arg(argument, false);
                }
            }
            IntExpr::Neg { operand, .. } | IntExpr::Group { inner: operand, .. } => {
                self.walk_int_expr(operand);
            }
            IntExpr::Binary { left, right, .. } => {
                self.walk_int_expr(left);
                self.walk_int_expr(right);
            }
            IntExpr::Await { value, .. } => self.walk_int_expr(value),
            IntExpr::Spawn {
                callee,
                args,
                associated,
                ..
            } => {
                let argument_kinds = call_argument_kinds(args);
                if *associated {
                    if let Some((name, type_segments)) = callee.segments.split_last() {
                        let type_path = Path {
                            segments: type_segments.to_vec(),
                            span: callee.span,
                        };
                        self.reference_type_path(&type_path);
                        self.reference_associated_method(&type_path, name, &argument_kinds);
                    }
                } else if !self.walk_method_callee(callee, args) {
                    self.reference_callee(callee, &argument_kinds);
                }
                for argument in args {
                    self.walk_call_arg(argument, false);
                }
            }
        }
    }

    fn reference_callee(&mut self, callee: &Path, arguments: &[ArgumentKind]) {
        if callee.segments.len() == 1
            && let Some(targets) = self.functions.get(&callee.segments[0].text).cloned()
            && let Some(index) = select_overload_index(&targets, arguments, OverloadCallMode::Plain)
        {
            let target = &targets[index];
            self.add_occurrence(
                &callee.segments[0].text,
                callee.span,
                Some(target.span),
                Some(target.detail.clone()),
            );
            return;
        }
        if let Some((name, span, target)) = self.resolve_external_function(callee, arguments) {
            self.add_external_occurrence(&name, span, target);
            return;
        }
        if let Some(detail) = self.builtin_detail(callee) {
            self.add_occurrence(&callee.joined(), callee.span, None, Some(detail.to_owned()));
        }
    }

    fn resolve_external_function(
        &self,
        path: &Path,
        arguments: &[ArgumentKind],
    ) -> Option<(String, Span, ExternalTarget)> {
        let context = self.module_context?;
        let (name, span, functions) = if path.segments.len() == 1 {
            let name = &path.segments[0];
            let current = context.current?;
            let functions = context.graph.imported_functions(current, &name.text);
            (name.text.clone(), name.span, functions)
        } else if path.segments.len() == 3 {
            let id = ModuleId {
                namespace: path.segments[0].text.clone(),
                stem: path.segments[1].text.clone(),
            };
            let name = &path.segments[2];
            let functions = context.graph.exported_functions(&id, &name.text);
            (name.text.clone(), name.span, functions)
        } else {
            return None;
        };
        if functions.is_empty() {
            return None;
        }
        let targets: Vec<OverloadTarget> = functions
            .iter()
            .map(|(module, function)| {
                function_overload_target(
                    function,
                    self.external_function_detail_for(module, function),
                )
            })
            .collect();
        let index = select_overload_index(&targets, arguments, OverloadCallMode::Plain)?;
        let detail = targets[index].detail.clone();
        let (module, function) = functions[index];
        Some((
            name,
            span,
            ExternalTarget {
                path: module.path.clone(),
                range: function.name.span,
                kind: DocumentSymbolKind::Function,
                detail,
            },
        ))
    }

    fn resolve_external_constant(&self, path: &Path) -> Option<(String, Span, ExternalTarget)> {
        let (module, constant, name, span) = self.external_constant_target(path)?;
        Some((
            name,
            span,
            ExternalTarget {
                path: module.path.clone(),
                range: constant.name.span,
                kind: DocumentSymbolKind::Constant,
                detail: external_constant_detail(module, constant),
            },
        ))
    }

    fn external_constant_target(
        &self,
        path: &Path,
    ) -> Option<(&ResolvedModule, &ConstDecl, String, Span)> {
        let context = self.module_context?;
        if path.segments.len() == 1 {
            let name = &path.segments[0];
            let current = context.current?;
            let (module, constant) = context.graph.imported_constant(current, &name.text)?;
            return Some((module, constant, name.text.clone(), name.span));
        }
        if path.segments.len() == 3 {
            let id = ModuleId {
                namespace: path.segments[0].text.clone(),
                stem: path.segments[1].text.clone(),
            };
            let name = &path.segments[2];
            let (module, constant) = context.graph.exported_constant(&id, &name.text)?;
            return Some((module, constant, name.text.clone(), name.span));
        }
        None
    }

    // WORKAROUND: The single-source document API does not load the module graph,
    // so its compiler-owned and source-backed standard-library details remain
    // hardcoded. Module-graph queries resolve source-backed declarations through
    // the graph before reaching this fallback.
    fn builtin_detail(&self, path: &Path) -> Option<&'static str> {
        if path.segments.len() == 1
            && let Some(root) = lang_frontend::commands::wrapper_root(&path.segments[0].text)
            && lang_frontend::commands::is_data_pack_command(
                &mc_profile::profile(self.target.profile()).commands,
                root,
            )
        {
            return Some("builtin Minecraft command wrapper");
        }
        match path.joined().as_str() {
            "tellraw" if self.imports.contains("std.exe") => {
                Some("builtin tellraw(selector, text)")
            }
            "fill_relative" if self.imports.contains("std.exe") => {
                Some("standard-library fill_relative(x1, y1, z1, x2, y2, z2, block)")
            }
            "translate" if self.imports.contains("std.exe") => {
                Some("standard-library translate(x, y, z)")
            }
            "actionbar" if self.imports.contains("std.exe") => {
                Some("builtin actionbar(selector, text)")
            }
            "play_sound" if self.imports.contains("std.exe") => {
                Some("standard-library play_sound(selector, sound, source, volume, pitch)")
            }
            "set_location_score" if self.imports.contains("std.exe") => {
                Some("standard-library set_location_score(key, value)")
            }
            "set_entity_score" if self.imports.contains("std.exe") => {
                Some("standard-library set_entity_score(key, value)")
            }
            "set_global_score" if self.imports.contains("std.exe") => {
                Some("standard-library set_global_score(key, value)")
            }
            "wait" if self.imports.contains("std.time") => Some("builtin wait(ticks)"),
            "wait_until" if self.imports.contains("std.time") => {
                Some("builtin wait_until(condition)")
            }
            "std.exe.tellraw" => Some("builtin tellraw(selector, text)"),
            "std.exe.fill_relative" => {
                Some("standard-library fill_relative(x1, y1, z1, x2, y2, z2, block)")
            }
            "std.exe.translate" => Some("standard-library translate(x, y, z)"),
            "std.exe.actionbar" => Some("builtin actionbar(selector, text)"),
            "std.exe.play_sound" => {
                Some("standard-library play_sound(selector, sound, source, volume, pitch)")
            }
            "std.exe.set_location_score" => Some("standard-library set_location_score(key, value)"),
            "std.exe.set_entity_score" => Some("standard-library set_entity_score(key, value)"),
            "std.exe.set_global_score" => Some("standard-library set_global_score(key, value)"),
            "std.time.wait" => Some("builtin wait(ticks)"),
            "std.time.wait_until" => Some("builtin wait_until(condition)"),
            "anchor.spawn" if self.imports.contains("std.anchor") => {
                Some("builtin anchor.spawn(x, y, z)")
            }
            "anchor.destroy" if self.imports.contains("std.anchor") => {
                Some("builtin anchor.destroy(anchor)")
            }
            "std.anchor.spawn" => Some("builtin anchor.spawn(x, y, z)"),
            "std.anchor.destroy" => Some("builtin anchor.destroy(anchor)"),
            _ => None,
        }
    }

    fn anchor_spawn_args(expression: &ValueExpr) -> Option<&[CallArg]> {
        let ValueExpr::Int(IntExpr::Call { callee, args, .. }) = expression else {
            return None;
        };
        matches!(
            callee.joined().as_str(),
            "anchor.spawn" | "std.anchor.spawn"
        )
        .then_some(args.as_slice())
    }

    fn walk_call(&mut self, statement: &CallStmt) {
        if statement.associated && statement.callee.segments.len() >= 2 {
            let Some((name, type_segments)) = statement.callee.segments.split_last() else {
                return;
            };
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
            self.reference_type_path(&type_path);
            let argument_kinds = call_argument_kinds(&statement.args);
            self.reference_associated_method(&type_path, name, &argument_kinds);
            for argument in &statement.args {
                self.walk_call_arg(argument, false);
            }
            return;
        }
        let callee = statement.callee.joined();
        let is_anchor_destroy = matches!(callee.as_str(), "anchor.destroy" | "std.anchor.destroy")
            && (callee.starts_with("std.") || self.imports.contains("std.anchor"));
        if is_anchor_destroy {
            self.add_occurrence(
                &statement.callee.joined(),
                statement.callee.span,
                None,
                Some("builtin anchor.destroy(anchor)".to_owned()),
            );
        } else if !self.walk_method_callee(&statement.callee, &statement.args) {
            let argument_kinds = call_argument_kinds(&statement.args);
            self.reference_callee(&statement.callee, &argument_kinds);
        }
        let is_tellraw = matches!(callee.as_str(), "tellraw" | "std.exe.tellraw")
            && (callee.starts_with("std.") || self.imports.contains("std.exe"));
        for (index, argument) in statement.args.iter().enumerate() {
            if is_anchor_destroy
                && index == 0
                && let CallArgValue::Int(IntExpr::Constant(path)) = &argument.value
                && path.segments.len() == 1
            {
                self.reference_anchor(&path.segments[0].text, path.span);
                continue;
            }
            self.walk_call_arg(argument, is_tellraw && index == 0);
        }
    }

    fn walk_call_arg(&mut self, argument: &CallArg, selector_position: bool) {
        match &argument.value {
            CallArgValue::Selector(_) | CallArgValue::Text(_) => {}
            CallArgValue::Bool(condition) => self.walk_condition(condition),
            CallArgValue::Nbt(expression) => self.walk_nbt_expr(expression),
            CallArgValue::TextExpr(expression) => self.walk_text_expr(expression),
            CallArgValue::SelfValue => {
                if self.execute_depth > 0 {
                    self.add_occurrence(
                        "self",
                        argument.span,
                        None,
                        Some("execution entity selector @s".to_owned()),
                    );
                } else {
                    let detail = if self.hook_primary.is_some() {
                        "primary entity binding (alias of @s)".to_owned()
                    } else {
                        "primary entity selector @s".to_owned()
                    };
                    self.add_occurrence("self", argument.span, self.hook_primary, Some(detail));
                }
            }
            CallArgValue::Select(select) => self.walk_select(select),
            CallArgValue::Int(expression) => {
                if selector_position
                    && let IntExpr::Constant(path) = expression
                    && path.segments.len() == 1
                    && let Some(target) = self.hook_bindings.get(&path.segments[0].text).copied()
                {
                    self.add_occurrence(&path.segments[0].text, path.span, Some(target), None);
                } else {
                    self.walk_int_expr(expression);
                }
            }
        }
    }

    fn walk_text_expr(&mut self, expression: &TextExpr) {
        match expression {
            TextExpr::Literal { .. } | TextExpr::EntityNbtText { .. } => {}
            TextExpr::Interpolate { value, .. } => self.walk_int_expr(value),
            TextExpr::Concat { left, right, .. } => {
                self.walk_text_expr(left);
                self.walk_text_expr(right);
            }
        }
    }

    fn walk_selector(&mut self, value: &SelectorValue) {
        match value {
            SelectorValue::Literal { .. } => {}
            SelectorValue::Binding(name) => {
                let target = self
                    .hook_bindings
                    .get(&name.text)
                    .copied()
                    .or_else(|| self.lookup_constant(&name.text));
                self.add_occurrence(&name.text, name.span, target, None);
            }
            SelectorValue::Qualified(path) => self.reference_constant(path),
            SelectorValue::Select(select) => self.walk_select(select),
        }
    }

    fn walk_const_expr(&mut self, value: &ConstExpr) {
        match value {
            ConstExpr::Int(expression) => self.walk_int_expr(expression),
            ConstExpr::Bool(condition) => self.walk_condition(condition),
            ConstExpr::Text(expression) => self.walk_text_expr(expression),
            ConstExpr::Selector(selector) => self.walk_selector(selector),
            ConstExpr::Nbt(expression) => self.walk_nbt_expr(expression),
        }
    }

    fn const_detail(&self, declaration: &ConstDecl) -> String {
        let annotation = declaration
            .ty
            .as_ref()
            .map_or_default(|ty| format!(": {}", type_ref_name(ty)));
        format!(
            "const {}{annotation} = {}",
            declaration.name.text,
            self.snippet(declaration.value.span())
        )
    }

    fn walk_nbt_expr(&mut self, expression: &NbtExpr) {
        match expression {
            NbtExpr::Byte { .. }
            | NbtExpr::Short { .. }
            | NbtExpr::Int { .. }
            | NbtExpr::Long { .. }
            | NbtExpr::Float { .. }
            | NbtExpr::Double { .. }
            | NbtExpr::String { .. } => {}
            NbtExpr::ByteArray { values, .. }
            | NbtExpr::IntArray { values, .. }
            | NbtExpr::LongArray { values, .. }
            | NbtExpr::List { values, .. } => {
                for value in values {
                    self.walk_nbt_expr(value);
                }
            }
            NbtExpr::Compound { entries, .. } => {
                for entry in entries {
                    self.walk_nbt_expr(&entry.value);
                }
            }
            NbtExpr::Reference(path) => self.reference_constant(path),
        }
    }

    fn walk_select(&mut self, select: &SelectExpr) {
        let range = select.binder.span;
        self.definitions.push(DocumentDefinition {
            name: select.binder.text.clone(),
            kind: DocumentSymbolKind::Parameter,
            range,
            path: None,
            scope: select.span,
            visible_from: select.binder.span.end,
            detail: format!("selector binder {}", select.binder.text),
        });
        self.walk_predicate(&select.predicate);
    }

    fn walk_predicate(&mut self, predicate: &PredicateExpr) {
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
                self.walk_int_expr(value);
            }
            PredicateExpr::And { left, right, .. } => {
                self.walk_predicate(left);
                self.walk_predicate(right);
            }
        }
    }

    fn walk_condition(&mut self, condition: &Condition) {
        match condition {
            Condition::Bool { .. } => {}
            Condition::Compare { left, right, .. } => {
                self.walk_int_expr(left);
                self.walk_int_expr(right);
            }
            Condition::Value { expression, .. } => self.walk_int_expr(expression),
            Condition::Not { operand, .. } => self.walk_condition(operand),
            Condition::And { left, right, .. } | Condition::Or { left, right, .. } => {
                self.walk_condition(left);
                self.walk_condition(right);
            }
        }
    }
}

struct ExternalTarget {
    path: String,
    range: Span,
    kind: DocumentSymbolKind,
    detail: String,
}

fn source_snippet(source: &str, span: Span) -> String {
    source
        .get(span.start..span.end)
        .unwrap_or("")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn function_detail(function: &FnDecl, public_name: Option<&str>) -> String {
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
        .collect::<Vec<_>>()
        .join(", ");
    let async_prefix = if function.is_async { "async " } else { "" };
    let detail = format!(
        "{async_prefix}fn {}{}({parameters}) -> {}",
        function.name.text,
        type_params_suffix(&function.type_params),
        type_name(&function.return_type)
    );
    match public_name {
        Some(public_name) if function.public => format!("{detail} [public: {public_name}]"),
        _ => detail,
    }
}

fn external_function_detail(
    module: &ResolvedModule,
    function: &FnDecl,
    public_name: Option<&str>,
) -> String {
    let detail = function_detail(function, public_name);
    if module.id.namespace == "std" {
        format!("standard-library {detail}")
    } else {
        detail
    }
}

fn eligible_public_function(function: &FnDecl) -> bool {
    function.public
        && function.type_params.is_empty()
        && !function
            .params
            .iter()
            .any(|parameter| parameter.ty.is_compile_time())
}

fn canonical_local_type_name(module: Option<&ResolvedModule>, name: &str) -> String {
    match module {
        Some(module) if !module.root => {
            format!("__bs_m_{}.{}.{name}", module.id.namespace, module.id.stem)
        }
        _ => name.to_owned(),
    }
}

fn resolve_named_declaration(
    graph: Option<&GraphModules>,
    module: Option<&ResolvedModule>,
    program: &Program,
    path: &Path,
) -> Option<(String, bool)> {
    if path.segments.len() == 1 {
        let name = path.segments[0].text.as_str();
        if program.enums.iter().any(|item| item.name.text == name) {
            return Some((canonical_local_type_name(module, name), true));
        }
        if program.structs.iter().any(|item| item.name.text == name) {
            return Some((canonical_local_type_name(module, name), false));
        }
        let target = module?.imported_type_names.get(name)?;
        let target_module = graph?.module_by_id(target)?;
        let canonical = if target_module.root {
            name.to_owned()
        } else {
            format!("__bs_m_{}.{}.{name}", target.namespace, target.stem)
        };
        return declared_type_kind(target_module, &canonical, name);
    }
    if path.segments.len() == 3 {
        let id = ModuleId {
            namespace: path.segments[0].text.clone(),
            stem: path.segments[1].text.clone(),
        };
        let name = path.segments[2].text.as_str();
        let target_module = graph?.module_by_id(&id)?;
        let canonical = if target_module.root {
            name.to_owned()
        } else {
            format!("__bs_m_{}.{}.{name}", id.namespace, id.stem)
        };
        return declared_type_kind(target_module, &canonical, name);
    }
    None
}

fn declared_type_kind(
    module: &ResolvedModule,
    canonical: &str,
    name: &str,
) -> Option<(String, bool)> {
    if module
        .program
        .enums
        .iter()
        .any(|item| item.name.text == name)
    {
        return Some((canonical.to_owned(), true));
    }
    if module
        .program
        .structs
        .iter()
        .any(|item| item.name.text == name)
    {
        return Some((canonical.to_owned(), false));
    }
    None
}

fn resolve_public_parameter_type(
    graph: Option<&GraphModules>,
    module: Option<&ResolvedModule>,
    program: &Program,
    ty: &TypeRef,
) -> Option<CheckedType> {
    match ty {
        TypeRef::Int => Some(CheckedType::Int),
        TypeRef::Bool => Some(CheckedType::Bool),
        TypeRef::Array(inner) => Some(CheckedType::Array(Box::new(resolve_public_parameter_type(
            graph, module, program, inner,
        )?))),
        TypeRef::Named(path) => {
            let joined = path.joined();
            if joined == "Bool" {
                return Some(CheckedType::Bool);
            }
            if joined == "Int" {
                return Some(CheckedType::Int);
            }
            let (canonical, is_enum) = resolve_named_declaration(graph, module, program, path)?;
            Some(if is_enum {
                CheckedType::Enum(canonical)
            } else {
                CheckedType::Struct(canonical)
            })
        }
        TypeRef::Generic { path, args } => {
            if path.segments.len() == 1 && path.segments[0].text == "Task" {
                if args.len() != 1 {
                    return None;
                }
                if matches!(
                    &args[0],
                    TypeRef::Named(void)
                        if void.segments.len() == 1 && void.segments[0].text == "Void"
                ) {
                    return Some(CheckedType::Task(None));
                }
                let inner = resolve_public_parameter_type(graph, module, program, &args[0])?;
                return Some(CheckedType::Task(Some(Box::new(inner))));
            }
            let (base, is_enum) = resolve_named_declaration(graph, module, program, path)?;
            let mut resolved = Vec::with_capacity(args.len());
            for argument in args {
                resolved.push(resolve_public_parameter_type(
                    graph, module, program, argument,
                )?);
            }
            let key = format!(
                "{base}<{}>",
                resolved
                    .iter()
                    .map(type_identity_key)
                    .collect::<Vec<_>>()
                    .join(",")
            );
            Some(if is_enum {
                CheckedType::Enum(key)
            } else {
                CheckedType::Struct(key)
            })
        }
        TypeRef::Associated { .. } => None,
    }
}

fn public_parameters(
    graph: Option<&GraphModules>,
    module: Option<&ResolvedModule>,
    program: &Program,
    function: &FnDecl,
) -> Option<Vec<CheckedType>> {
    let mut parameters = Vec::with_capacity(function.params.len());
    for parameter in &function.params {
        let ParamType::Value(ty) = &parameter.ty else {
            return None;
        };
        parameters.push(resolve_public_parameter_type(graph, module, program, ty)?);
    }
    Some(parameters)
}

fn qualified_public_name(namespace: Option<&str>, name: &str) -> String {
    namespace.map_or_else(
        || name.to_owned(),
        |namespace| format!("{namespace}:{name}"),
    )
}

fn public_names_in_namespace(
    graph: Option<&GraphModules>,
    module: Option<&ResolvedModule>,
    program: &Program,
) -> BTreeMap<(usize, usize), String> {
    struct PublicEntry {
        path: String,
        span: (usize, usize),
        parameters: Option<Vec<CheckedType>>,
    }
    let namespace = module
        .map(|module| module.id.namespace.clone())
        .or_else(|| {
            program
                .namespace
                .as_ref()
                .map(|namespace| namespace.text.clone())
        });
    let target_path = module.map_or_default(|module| module.path.clone());
    let mut groups: BTreeMap<String, Vec<PublicEntry>> = BTreeMap::new();
    if let (Some(graph), Some(module)) = (graph, module) {
        for candidate in graph.modules_in_namespace(&module.id.namespace) {
            for function in &candidate.program.functions {
                if !eligible_public_function(function) {
                    continue;
                }
                let parameters =
                    public_parameters(Some(graph), Some(candidate), &candidate.program, function);
                groups
                    .entry(function.name.text.clone())
                    .or_default()
                    .push(PublicEntry {
                        path: candidate.path.clone(),
                        span: span_key(function.name.span),
                        parameters,
                    });
            }
        }
    } else {
        for function in &program.functions {
            if !eligible_public_function(function) {
                continue;
            }
            let parameters = public_parameters(graph, module, program, function);
            groups
                .entry(function.name.text.clone())
                .or_default()
                .push(PublicEntry {
                    path: target_path.clone(),
                    span: span_key(function.name.span),
                    parameters,
                });
        }
    }
    let mut names = BTreeMap::new();
    for (source_name, entries) in groups {
        if entries.len() < 2 {
            for entry in entries {
                if entry.path == target_path {
                    names.insert(
                        entry.span,
                        qualified_public_name(namespace.as_deref(), &source_name),
                    );
                }
            }
            continue;
        }
        for entry in entries {
            if entry.path != target_path {
                continue;
            }
            let Some(parameters) = entry.parameters else {
                continue;
            };
            let public_name = public_overload_name_for_types(&source_name, &parameters);
            names.insert(
                entry.span,
                qualified_public_name(namespace.as_deref(), &public_name),
            );
        }
    }
    names
}

const fn span_key(span: Span) -> (usize, usize) {
    (span.start, span.end)
}

fn external_constant_detail(module: &ResolvedModule, constant: &ConstDecl) -> String {
    let annotation = constant
        .ty
        .as_ref()
        .map_or_default(|ty| format!(": {}", type_ref_name(ty)));
    let detail = format!(
        "const {}{annotation} = {}",
        constant.name.text,
        source_snippet(&module.source, constant.value.span())
    );
    if module.id.namespace == "std" {
        format!("standard-library {detail}")
    } else {
        detail
    }
}

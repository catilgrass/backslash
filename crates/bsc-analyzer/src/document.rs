//! Read-only document queries for editor clients.

use crate::{CompileOutput, compile};
use lang_frontend::{
    Block, ConstDecl, Diagnostic, FnDecl, HookDecl, Program, Span, StateDecl, Stmt, ValueType, lex,
    parse,
};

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

/// Diagnostics plus the syntax-level outline for one source snapshot.
#[derive(Clone, Debug, Default)]
pub struct DocumentAnalysis {
    /// Compiler diagnostics for this snapshot.
    pub diagnostics: Vec<Diagnostic>,
    /// Recovered document symbols in source order.
    pub symbols: Vec<DocumentSymbol>,
    /// Complete compile output when the snapshot is valid.
    pub compile: CompileOutput,
}

/// Compiles one source snapshot and provides syntax-level editor query data.
///
/// The diagnostics and pack are the same compiler result used by the CLI.
/// Symbols are recovered from the parser output, so an outline remains
/// available while the document has syntax or semantic errors.
#[must_use]
pub fn analyze_document(source: &str) -> DocumentAnalysis {
    let compile = compile(source);
    let lexed = lex(source);
    let parsed = parse(&lexed.tokens);
    let mut symbols = collect_program(&parsed.program);
    symbols.sort_by_key(|symbol| (symbol.range.start, symbol.range.end));
    DocumentAnalysis {
        diagnostics: compile.diagnostics.clone(),
        symbols,
        compile,
    }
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
    for declaration in &program.functions {
        symbols.push(function_symbol(declaration));
    }
    for declaration in &program.hooks {
        symbols.push(hook_symbol(declaration));
    }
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

const fn type_name(ty: ValueType) -> &'static str {
    match ty {
        ValueType::Int => "Int",
        ValueType::Void => "Void",
    }
}

fn function_symbol(declaration: &FnDecl) -> DocumentSymbol {
    let parameters = declaration
        .params
        .iter()
        .map(|parameter| format!("{}: {}", parameter.name.text, type_name(parameter.ty)))
        .collect::<Vec<_>>()
        .join(", ");
    let mut children = declaration
        .params
        .iter()
        .map(|parameter| DocumentSymbol {
            name: parameter.name.text.clone(),
            detail: Some(type_name(parameter.ty).to_owned()),
            kind: DocumentSymbolKind::Parameter,
            range: parameter.span,
            selection_range: parameter.name.span,
            children: Vec::new(),
        })
        .collect::<Vec<_>>();
    collect_block(&declaration.body, &mut children);
    DocumentSymbol {
        name: declaration.name.text.clone(),
        detail: Some(format!(
            "({parameters}) -> {}",
            type_name(declaration.return_type)
        )),
        kind: DocumentSymbolKind::Function,
        range: declaration.span,
        selection_range: declaration.name.span,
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
            Stmt::State(declaration) => symbols.push(state_symbol(declaration)),
            Stmt::If(statement) => {
                collect_block(&statement.then_branch, symbols);
                if let Some(branch) = &statement.else_branch {
                    collect_block(branch, symbols);
                }
            }
            Stmt::While(statement) => collect_block(&statement.body, symbols),
            Stmt::Execute(statement) => collect_block(&statement.body, symbols),
            Stmt::Await(_) | Stmt::Call(_) | Stmt::Assign(_) | Stmt::Return(_) => {}
        }
    }
}

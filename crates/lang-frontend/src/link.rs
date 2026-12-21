//! Source module linking across namespaces.
//!
//! The linker turns validated module sources into a single source-level
//! program with canonical internal declaration names. It resolves imported and
//! fully qualified references, keeps standard-library imports scoped to their
//! declarations, and preserves enough source mapping for later diagnostics.

use crate::ast::{
    Block, CallArg, CallArgValue, CallStmt, Condition, ConstExpr, ExecuteClause, ExecuteStmt,
    FnDecl, HookDecl, IntExpr, Name, NbtExpr, ParamType, Path, PredicateExpr, Program,
    RawBlockItem, RawCommandPart, SelectExpr, SelectorOperand, SelectorValue, Stmt, TextExpr,
    TextOperand, TypeRef, ValueExpr, ValueType,
};
use crate::commands;
use crate::conditional;
use crate::diagnostic::{Diagnostic, Severity, codes};
use crate::lexer::lex;
use crate::modules::{ModuleDiagnostic, ModuleId, ModuleSource, resolve_modules_with_std};
use crate::parser::parse_module;
use crate::semantic::{
    DeclarationImports, constant_name_diagnostic, function_name_diagnostic, method_function_name,
    method_name_diagnostic,
};
use crate::span::Span;
use std::collections::{BTreeMap, BTreeSet};

/// One source range inside a linked program's source coordinate space.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LinkedSource {
    /// Source path used for diagnostics.
    pub path: String,
    /// Module identity of the source.
    pub module: ModuleId,
    /// Whether the source is the compilation root.
    pub root: bool,
    /// First byte of this source in the linked source coordinate space.
    pub base: usize,
    /// Length of the source in bytes.
    pub length: usize,
}

/// A source program merged from all modules of one compilation.
#[derive(Clone, Debug)]
pub struct LinkedProgram {
    /// Linked source-level program.
    pub program: Program,
    /// Standard-library imports scoped to linked declarations.
    pub declaration_imports: DeclarationImports,
    /// Source ranges in compilation order.
    pub sources: Vec<LinkedSource>,
    /// Maps compiler-internal canonical names to their source spelling.
    pub display_names: BTreeMap<String, String>,
}

impl LinkedProgram {
    /// Maps one linked span back to its source and local span.
    #[must_use]
    pub fn locate(&self, span: Span) -> Option<(&LinkedSource, Span)> {
        let source = self.sources.iter().find(|source| {
            span.start >= source.base && span.start <= source.base.saturating_add(source.length)
        })?;
        let start = span.start.saturating_sub(source.base);
        let end = span
            .end
            .saturating_sub(source.base)
            .min(source.length)
            .max(start);
        Some((source, Span::new(start, end)))
    }

    /// Maps a linked diagnostic back to a module source diagnostic.
    #[must_use]
    pub fn map_diagnostic(&self, mut diagnostic: Diagnostic) -> Option<ModuleDiagnostic> {
        let (source, span) = self.locate(diagnostic.span)?;
        diagnostic.span = span;
        Some(ModuleDiagnostic {
            path: source.path.clone(),
            diagnostic,
        })
    }
}

/// Result of linking a root source and its includes.
#[derive(Clone, Debug, Default)]
pub struct ModuleLink {
    /// Linked program, present only when linking reported no errors.
    pub linked: Option<LinkedProgram>,
    /// Module graph and linking diagnostics in source order.
    pub diagnostics: Vec<ModuleDiagnostic>,
}

/// Links source modules from every namespace into one canonical program.
///
/// Module graph validation, source name validation, and import visibility are
/// checked before a linked program is returned. Warnings from module
/// resolution are preserved in the result.
#[allow(clippy::too_many_lines)]
#[must_use]
pub fn link_modules(
    target_version: &str,
    root: &ModuleSource,
    includes: &[ModuleSource],
) -> ModuleLink {
    link_modules_with_std(target_version, root, includes, true)
}

/// Links modules with explicit control over embedded standard-library loading.
#[allow(clippy::too_many_lines)]
#[must_use]
pub fn link_modules_with_std(
    target_version: &str,
    root: &ModuleSource,
    includes: &[ModuleSource],
    embedded_std: bool,
) -> ModuleLink {
    let resolution = resolve_modules_with_std(target_version, root, includes, embedded_std);
    let mut diagnostics = resolution.diagnostics;
    if has_errors(&diagnostics) {
        return ModuleLink {
            linked: None,
            diagnostics,
        };
    }

    let sources: Vec<ModuleSource> = resolution
        .modules
        .iter()
        .map(|module| ModuleSource {
            path: module.path.clone(),
            source: module.source.clone(),
        })
        .collect();
    if sources.len() != resolution.modules.len() {
        diagnostics.push(ModuleDiagnostic {
            path: root.path.clone(),
            diagnostic: Diagnostic::error(
                codes::UNSUPPORTED,
                "name",
                Span::point(0),
                "module resolution did not produce a complete source set",
            ),
        });
        return ModuleLink {
            linked: None,
            diagnostics,
        };
    }

    let mut ranges = Vec::with_capacity(sources.len());
    let mut base = 0_usize;
    for (source, module) in sources.iter().zip(&resolution.modules) {
        let length = source.source.len();
        ranges.push(LinkedSource {
            path: module.path.clone(),
            module: module.id.clone(),
            root: module.root,
            base,
            length,
        });
        base = base.saturating_add(length).saturating_add(1);
    }

    let mut programs = Vec::with_capacity(sources.len());
    for ((source, module), range) in sources.iter().zip(&resolution.modules).zip(&ranges) {
        match parse_shifted_module(source, target_version, range.base) {
            Ok(program) => programs.push(program),
            Err(errors) => {
                for mut diagnostic in errors {
                    diagnostic.span = localize_span(diagnostic.span, range.base);
                    diagnostics.push(ModuleDiagnostic {
                        path: module.path.clone(),
                        diagnostic,
                    });
                }
                return ModuleLink {
                    linked: None,
                    diagnostics,
                };
            }
        }
    }

    let mut modules = Vec::with_capacity(programs.len());
    for ((program, resolved), range) in programs
        .into_iter()
        .zip(resolution.modules)
        .zip(ranges.iter().cloned())
    {
        let std_imports = standard_imports(&program);
        let mut export_names = resolved.exports.clone();
        export_names.extend(resolved.type_exports.iter().cloned());
        modules.push(ModuleData {
            id: resolved.id,
            path: resolved.path,
            root: resolved.root,
            base: range.base,
            length: range.length,
            program,
            std_imports,
            local_symbols: BTreeMap::new(),
            function_group_keys: BTreeMap::new(),
            exported_symbols: BTreeMap::new(),
            local_type_symbols: BTreeMap::new(),
            exported_type_symbols: BTreeMap::new(),
            imported_names: resolved.imported_names,
            imported_type_names: resolved.imported_type_names,
            export_names,
            visible: BTreeMap::new(),
            visible_types: BTreeMap::new(),
            visible_traits: BTreeSet::new(),
            preserve_names: resolved.root,
        });
    }

    let mut display_names = BTreeMap::new();
    for module in &mut modules {
        collect_module_symbols(module, &mut display_names, &mut diagnostics);
    }
    if has_errors(&diagnostics) {
        return ModuleLink {
            linked: None,
            diagnostics,
        };
    }

    let exports_by_id: BTreeMap<ModuleId, BTreeMap<String, SymbolEntry>> = modules
        .iter()
        .map(|module| (module.id.clone(), module.exported_symbols.clone()))
        .collect();
    let type_exports_by_id: BTreeMap<ModuleId, BTreeMap<String, String>> = modules
        .iter()
        .map(|module| (module.id.clone(), module.exported_type_symbols.clone()))
        .collect();
    let public_functions = collect_public_functions(&modules, &mut diagnostics);
    if has_errors(&diagnostics) {
        return ModuleLink {
            linked: None,
            diagnostics,
        };
    }

    let all_traits: BTreeSet<String> = modules
        .iter()
        .flat_map(|module| {
            module.program.traits.iter().map(|trait_declaration| {
                canonical_constant_name(
                    &module.id,
                    &trait_declaration.name.text,
                    module.preserve_names,
                )
            })
        })
        .collect();
    for module in &mut modules {
        let mut visible = module.local_symbols.clone();
        for (name, target_id) in &module.imported_names {
            if let Some(entry) = exports_by_id
                .get(target_id)
                .and_then(|exports| exports.get(name))
            {
                visible.insert(name.clone(), entry.clone());
            }
        }
        module.visible = visible;
        let mut visible_types = module.local_type_symbols.clone();
        for (name, target_id) in &module.imported_type_names {
            if let Some(canonical) = type_exports_by_id
                .get(target_id)
                .and_then(|exports| exports.get(name))
            {
                visible_types.insert(name.clone(), canonical.clone());
            }
        }
        module.visible_traits = visible_types
            .values()
            .filter(|canonical| all_traits.contains(*canonical))
            .cloned()
            .collect();
        module.visible_types = visible_types;
    }

    let declaration_imports = build_declaration_imports(&modules, &type_exports_by_id);

    for module in &mut modules {
        let mut program = std::mem::take(&mut module.program);
        {
            let mut context = RewriteContext {
                module_id: &module.id,
                path: &module.path,
                base: module.base,
                visible: &module.visible,
                visible_types: &module.visible_types,
                std_imports: &module.std_imports,
                function_group_keys: &module.function_group_keys,
                public_functions: &public_functions,
                exports_by_id: &exports_by_id,
                type_exports_by_id: &type_exports_by_id,
                diagnostics: &mut diagnostics,
                preserve_names: module.preserve_names,
                type_params: BTreeSet::new(),
            };
            context.rewrite_program(&mut program);
        }
        module.program = program;
    }
    if has_errors(&diagnostics) {
        return ModuleLink {
            linked: None,
            diagnostics,
        };
    }

    let namespace = modules
        .first()
        .and_then(|module| module.program.namespace.clone());
    let source_map: Vec<LinkedSource> = modules
        .iter()
        .map(|module| LinkedSource {
            path: module.path.clone(),
            module: module.id.clone(),
            root: module.root,
            base: module.base,
            length: module.length,
        })
        .collect();
    let mut program = Program {
        namespace,
        uses: Vec::new(),
        exports: Vec::new(),
        constants: Vec::new(),
        functions: Vec::new(),
        hooks: Vec::new(),
        enums: Vec::new(),
        structs: Vec::new(),
        traits: Vec::new(),
        impls: Vec::new(),
    };
    for module in modules {
        program.constants.extend(module.program.constants);
        program.functions.extend(module.program.functions);
        program.hooks.extend(module.program.hooks);
        program.enums.extend(module.program.enums);
        program.structs.extend(module.program.structs);
        program.traits.extend(module.program.traits);
        program.impls.extend(module.program.impls);
    }

    ModuleLink {
        linked: Some(LinkedProgram {
            program,
            declaration_imports,
            sources: source_map,
            display_names,
        }),
        diagnostics,
    }
}

fn has_errors(diagnostics: &[ModuleDiagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|item| item.diagnostic.severity == Severity::Error)
}

fn parse_shifted_module(
    source: &ModuleSource,
    target_version: &str,
    base: usize,
) -> Result<Program, Vec<Diagnostic>> {
    let preprocessed = conditional::preprocess(&source.source, target_version);
    if !preprocessed.diagnostics.is_empty() {
        return Err(shift_diagnostics(preprocessed.diagnostics, base));
    }
    let lexed = lex(&preprocessed.source);
    if !lexed.diagnostics.is_empty() {
        return Err(shift_diagnostics(lexed.diagnostics, base));
    }
    let mut tokens = lexed.tokens;
    for token in &mut tokens {
        token.span = shift_span(token.span, base);
    }
    let parsed = parse_module(&tokens);
    if !parsed.diagnostics.is_empty() {
        return Err(parsed.diagnostics);
    }
    Ok(parsed.program)
}

const fn shift_span(span: Span, base: usize) -> Span {
    Span::new(
        span.start.saturating_add(base),
        span.end.saturating_add(base),
    )
}

fn shift_diagnostics(diagnostics: Vec<Diagnostic>, base: usize) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .map(|mut diagnostic| {
            diagnostic.span = shift_span(diagnostic.span, base);
            diagnostic
        })
        .collect()
}

const fn localize_span(span: Span, base: usize) -> Span {
    Span::new(
        span.start.saturating_sub(base),
        span.end.saturating_sub(base),
    )
}

fn module_diagnostic(path: &str, base: usize, mut diagnostic: Diagnostic) -> ModuleDiagnostic {
    diagnostic.span = localize_span(diagnostic.span, base);
    ModuleDiagnostic {
        path: path.to_owned(),
        diagnostic,
    }
}

fn standard_imports(program: &Program) -> BTreeSet<String> {
    program
        .uses
        .iter()
        .map(|declaration| declaration.path.joined())
        .filter(|module| module.starts_with("std."))
        .collect()
}

fn is_template(function: &FnDecl) -> bool {
    function
        .params
        .iter()
        .any(|parameter| parameter.ty.is_compile_time())
}

fn internal_name(module_id: &ModuleId, source_name: &str) -> String {
    format!(
        "__bs_m_{}.{}.{source_name}",
        module_id.namespace, module_id.stem
    )
}

fn canonical_function_name(
    module_id: &ModuleId,
    function: &FnDecl,
    preserve_names: bool,
) -> String {
    if function.name.text == "main" {
        "main".to_owned()
    } else if preserve_names && !is_template(function) {
        function.name.text.clone()
    } else {
        internal_name(module_id, &function.name.text)
    }
}

fn canonical_constant_name(
    module_id: &ModuleId,
    source_name: &str,
    preserve_names: bool,
) -> String {
    if preserve_names {
        source_name.to_owned()
    } else {
        internal_name(module_id, source_name)
    }
}

#[allow(clippy::too_many_lines)]
fn collect_module_symbols(
    module: &mut ModuleData,
    display_names: &mut BTreeMap<String, String>,
    diagnostics: &mut Vec<ModuleDiagnostic>,
) {
    let mut function_counts: BTreeMap<String, usize> = BTreeMap::new();
    for function in &module.program.functions {
        *function_counts
            .entry(function.name.text.clone())
            .or_default() += 1;
    }
    let mut function_kinds: BTreeMap<String, SymbolKind> = BTreeMap::new();
    for function in &module.program.functions {
        if let Some(diagnostic) = function_name_diagnostic(&function.name) {
            diagnostics.push(module_diagnostic(&module.path, module.base, diagnostic));
        }
        let template = is_template(function);
        let canonical = if function_counts
            .get(&function.name.text)
            .copied()
            .unwrap_or(1)
            > 1
        {
            internal_name(&module.id, &function.name.text)
        } else {
            canonical_function_name(&module.id, function, module.preserve_names)
        };
        module
            .function_group_keys
            .insert(function.name.text.clone(), canonical.clone());
        if canonical != function.name.text {
            display_names
                .entry(canonical)
                .or_insert_with(|| function.name.text.clone());
        }
        let kind = if template {
            SymbolKind::Template
        } else {
            SymbolKind::Function
        };
        let merged = function_kinds
            .entry(function.name.text.clone())
            .or_insert(kind);
        if kind == SymbolKind::Function {
            *merged = SymbolKind::Function;
        }
    }
    for (name, kind) in function_kinds {
        let canonical = module
            .function_group_keys
            .get(&name)
            .cloned()
            .unwrap_or_else(|| name.clone());
        module
            .local_symbols
            .insert(name, SymbolEntry { kind, canonical });
    }
    for constant in &module.program.constants {
        if let Some(diagnostic) = constant_name_diagnostic(&constant.name) {
            diagnostics.push(module_diagnostic(&module.path, module.base, diagnostic));
        }
        let canonical =
            canonical_constant_name(&module.id, &constant.name.text, module.preserve_names);
        display_names
            .entry(canonical.clone())
            .or_insert_with(|| constant.name.text.clone());
        if module.local_symbols.contains_key(&constant.name.text) {
            let diagnostic = Diagnostic::error(
                codes::DUPLICATE_CONSTANT,
                "name",
                constant.name.span,
                format!(
                    "constant `{}` conflicts with an existing declaration",
                    constant.name.text
                ),
            );
            diagnostics.push(module_diagnostic(&module.path, module.base, diagnostic));
        } else {
            module.local_symbols.insert(
                constant.name.text.clone(),
                SymbolEntry {
                    kind: SymbolKind::Constant,
                    canonical,
                },
            );
        }
    }

    for enumeration in &module.program.enums {
        let canonical =
            canonical_constant_name(&module.id, &enumeration.name.text, module.preserve_names);
        display_names
            .entry(canonical.clone())
            .or_insert_with(|| enumeration.name.text.clone());
        if module
            .local_type_symbols
            .contains_key(&enumeration.name.text)
        {
            let diagnostic = Diagnostic::error(
                codes::DUPLICATE_CONSTANT,
                "name",
                enumeration.name.span,
                format!("duplicate enum type `{}`", enumeration.name.text),
            );
            diagnostics.push(module_diagnostic(&module.path, module.base, diagnostic));
        } else {
            module
                .local_type_symbols
                .insert(enumeration.name.text.clone(), canonical);
        }
    }
    for structure in &module.program.structs {
        let canonical =
            canonical_constant_name(&module.id, &structure.name.text, module.preserve_names);
        display_names
            .entry(canonical.clone())
            .or_insert_with(|| structure.name.text.clone());
        if module.local_type_symbols.contains_key(&structure.name.text) {
            let diagnostic = Diagnostic::error(
                codes::DUPLICATE_CONSTANT,
                "name",
                structure.name.span,
                format!("duplicate type `{}`", structure.name.text),
            );
            diagnostics.push(module_diagnostic(&module.path, module.base, diagnostic));
        } else {
            module
                .local_type_symbols
                .insert(structure.name.text.clone(), canonical);
        }
    }
    for trait_declaration in &module.program.traits {
        let canonical = canonical_constant_name(
            &module.id,
            &trait_declaration.name.text,
            module.preserve_names,
        );
        display_names
            .entry(canonical.clone())
            .or_insert_with(|| trait_declaration.name.text.clone());
        if module
            .local_type_symbols
            .contains_key(&trait_declaration.name.text)
        {
            let diagnostic = Diagnostic::error(
                codes::DUPLICATE_CONSTANT,
                "name",
                trait_declaration.name.span,
                format!("duplicate type `{}`", trait_declaration.name.text),
            );
            diagnostics.push(module_diagnostic(&module.path, module.base, diagnostic));
        } else {
            module
                .local_type_symbols
                .insert(trait_declaration.name.text.clone(), canonical);
        }
        for method in &trait_declaration.methods {
            if let Some(diagnostic) = method_name_diagnostic(&method.name) {
                diagnostics.push(module_diagnostic(&module.path, module.base, diagnostic));
            }
        }
    }
    for implementation in &module.program.impls {
        for method in &implementation.methods {
            if let Some(diagnostic) = method_name_diagnostic(&method.name) {
                diagnostics.push(module_diagnostic(&module.path, module.base, diagnostic));
            }
        }
    }

    let mut exported = BTreeMap::new();
    let mut exported_types = BTreeMap::new();
    for name in &module.export_names {
        if let Some(symbol) = module.local_symbols.get(name) {
            exported.insert(name.clone(), symbol.clone());
        }
        if let Some(canonical) = module.local_type_symbols.get(name) {
            exported_types.insert(name.clone(), canonical.clone());
        }
    }
    module.exported_symbols = exported;
    module.exported_type_symbols = exported_types;
}

fn collect_public_functions(
    modules: &[ModuleData],
    _diagnostics: &mut Vec<ModuleDiagnostic>,
) -> BTreeMap<(String, String), PublicFunction> {
    let mut public: BTreeMap<(String, String), PublicFunction> = BTreeMap::new();
    for module in modules {
        for function in &module.program.functions {
            if !function.public || is_template(function) {
                continue;
            }
            let name = function.name.text.clone();
            let exported = module.exported_symbols.contains_key(&name);
            let key = (module.id.namespace.clone(), name);
            public.entry(key).or_insert_with(|| PublicFunction {
                module_id: module.id.clone(),
                exported,
            });
        }
    }
    public
}

fn resolve_module_type_name(
    module: &ModuleData,
    path: &Path,
    type_exports_by_id: &BTreeMap<ModuleId, BTreeMap<String, String>>,
) -> String {
    if path.segments.len() == 1 {
        let name = &path.segments[0].text;
        if let Some(canonical) = module.visible_types.get(name) {
            return canonical.clone();
        }
        return canonical_constant_name(&module.id, name, module.preserve_names);
    }
    if path.segments.len() == 3 {
        let module_id = ModuleId {
            namespace: path.segments[0].text.clone(),
            stem: path.segments[1].text.clone(),
        };
        if let Some(canonical) = type_exports_by_id
            .get(&module_id)
            .and_then(|exports| exports.get(&path.segments[2].text))
        {
            return canonical.clone();
        }
    }
    path.joined()
}

fn build_declaration_imports(
    modules: &[ModuleData],
    type_exports_by_id: &BTreeMap<ModuleId, BTreeMap<String, String>>,
) -> DeclarationImports {
    let mut imports = DeclarationImports::default();
    for module in modules {
        for function in &module.program.functions {
            let template = is_template(function);
            let canonical = module
                .function_group_keys
                .get(&function.name.text)
                .cloned()
                .unwrap_or_else(|| {
                    canonical_function_name(&module.id, function, module.preserve_names)
                });
            imports
                .declaration_traits
                .insert(canonical.clone(), module.visible_traits.clone());
            if template {
                imports
                    .template_imports
                    .insert(canonical, module.std_imports.clone());
            } else {
                imports
                    .function_imports
                    .insert(canonical, module.std_imports.clone());
            }
        }
        for trait_declaration in &module.program.traits {
            let canonical = canonical_constant_name(
                &module.id,
                &trait_declaration.name.text,
                module.preserve_names,
            );
            imports
                .trait_imports
                .insert(canonical.clone(), module.std_imports.clone());
            imports
                .trait_module_traits
                .insert(canonical, module.visible_traits.clone());
        }
        for implementation in &module.program.impls {
            let type_name =
                resolve_module_type_name(module, &implementation.target, type_exports_by_id);
            for method in &implementation.methods {
                let canonical = method_function_name(&type_name, &method.name.text);
                imports
                    .declaration_traits
                    .insert(canonical.clone(), module.visible_traits.clone());
                if is_template(method) {
                    imports
                        .template_imports
                        .insert(canonical, module.std_imports.clone());
                } else {
                    imports
                        .function_imports
                        .insert(canonical, module.std_imports.clone());
                }
            }
        }
        if module.root {
            imports.hook_imports.clone_from(&module.std_imports);
            imports.hook_traits.clone_from(&module.visible_traits);
        }
    }
    imports
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SymbolKind {
    Function,
    Template,
    Constant,
}

#[derive(Clone, Debug)]
struct SymbolEntry {
    kind: SymbolKind,
    canonical: String,
}

#[derive(Clone, Debug)]
struct PublicFunction {
    module_id: ModuleId,
    exported: bool,
}

struct ModuleData {
    id: ModuleId,
    path: String,
    root: bool,
    base: usize,
    length: usize,
    program: Program,
    std_imports: BTreeSet<String>,
    local_symbols: BTreeMap<String, SymbolEntry>,
    function_group_keys: BTreeMap<String, String>,
    exported_symbols: BTreeMap<String, SymbolEntry>,
    local_type_symbols: BTreeMap<String, String>,
    exported_type_symbols: BTreeMap<String, String>,
    imported_names: BTreeMap<String, ModuleId>,
    imported_type_names: BTreeMap<String, ModuleId>,
    export_names: BTreeSet<String>,
    visible: BTreeMap<String, SymbolEntry>,
    visible_types: BTreeMap<String, String>,
    visible_traits: BTreeSet<String>,
    preserve_names: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LocalKind {
    Parameter,
    TemplateParameter,
    Variable,
    State,
    Binding,
    Constant,
}

struct RewriteContext<'a> {
    module_id: &'a ModuleId,
    path: &'a str,
    base: usize,
    visible: &'a BTreeMap<String, SymbolEntry>,
    visible_types: &'a BTreeMap<String, String>,
    std_imports: &'a BTreeSet<String>,
    function_group_keys: &'a BTreeMap<String, String>,
    public_functions: &'a BTreeMap<(String, String), PublicFunction>,
    exports_by_id: &'a BTreeMap<ModuleId, BTreeMap<String, SymbolEntry>>,
    type_exports_by_id: &'a BTreeMap<ModuleId, BTreeMap<String, String>>,
    diagnostics: &'a mut Vec<ModuleDiagnostic>,
    preserve_names: bool,
    type_params: BTreeSet<String>,
}

impl RewriteContext<'_> {
    #[allow(clippy::too_many_lines)]
    fn rewrite_program(&mut self, program: &mut Program) {
        for constant in &mut program.constants {
            let canonical =
                canonical_constant_name(self.module_id, &constant.name.text, self.preserve_names);
            constant.name.text = canonical;
            if let Some(ty) = &mut constant.ty {
                self.rewrite_type_ref(ty);
            }
            self.rewrite_const_expr(&mut constant.value, true);
        }
        for enumeration in &mut program.enums {
            let canonical = canonical_constant_name(
                self.module_id,
                &enumeration.name.text,
                self.preserve_names,
            );
            enumeration.name.text = canonical;
            let saved = std::mem::take(&mut self.type_params);
            self.type_params = enumeration
                .type_params
                .iter()
                .map(|parameter| parameter.name.text.clone())
                .collect();
            for parameter in &mut enumeration.type_params {
                for bound in &mut parameter.bounds {
                    self.rewrite_type_ref(bound);
                }
            }
            for variant in &mut enumeration.variants {
                if let Some(discriminant) = &mut variant.discriminant {
                    self.rewrite_int_expr(discriminant, false);
                }
            }
            self.type_params = saved;
        }
        for structure in &mut program.structs {
            let canonical =
                canonical_constant_name(self.module_id, &structure.name.text, self.preserve_names);
            structure.name.text = canonical;
            let saved = std::mem::take(&mut self.type_params);
            self.type_params = structure
                .type_params
                .iter()
                .map(|parameter| parameter.name.text.clone())
                .collect();
            for parameter in &mut structure.type_params {
                for bound in &mut parameter.bounds {
                    self.rewrite_type_ref(bound);
                }
            }
            for field in &mut structure.fields {
                self.rewrite_type_ref(&mut field.ty);
            }
            self.type_params = saved;
        }
        for trait_declaration in &mut program.traits {
            let canonical = canonical_constant_name(
                self.module_id,
                &trait_declaration.name.text,
                self.preserve_names,
            );
            trait_declaration.name.text = canonical;
            let saved = std::mem::take(&mut self.type_params);
            self.type_params = trait_declaration
                .type_params
                .iter()
                .map(|parameter| parameter.name.text.clone())
                .collect();
            for parameter in &mut trait_declaration.type_params {
                for bound in &mut parameter.bounds {
                    self.rewrite_type_ref(bound);
                }
            }
            for supertrait in &mut trait_declaration.supertraits {
                self.rewrite_type_ref(supertrait);
            }
            for method in &mut trait_declaration.methods {
                self.rewrite_method(method);
            }
            self.type_params = saved;
        }
        for function in &mut program.functions {
            self.rewrite_function(function);
        }
        for implementation in &mut program.impls {
            let saved = std::mem::take(&mut self.type_params);
            self.type_params = implementation
                .type_params
                .iter()
                .map(|parameter| parameter.name.text.clone())
                .collect();
            for parameter in &mut implementation.type_params {
                for bound in &mut parameter.bounds {
                    self.rewrite_type_ref(bound);
                }
            }
            if let Some(trait_ref) = &mut implementation.trait_ref {
                self.rewrite_type_ref(trait_ref);
            }
            self.rewrite_type_path(&mut implementation.target);
            for argument in &mut implementation.target_args {
                self.rewrite_type_ref(argument);
            }
            for associated in &mut implementation.associated_types {
                self.rewrite_type_ref(&mut associated.ty);
            }
            for method in &mut implementation.methods {
                self.rewrite_method(method);
            }
            self.type_params = saved;
        }
        for hook in &mut program.hooks {
            self.rewrite_hook(hook);
        }
        program.uses.clear();
        program.exports.clear();
    }

    fn rewrite_function(&mut self, function: &mut FnDecl) {
        let template = is_template(function);
        let canonical = self
            .function_group_keys
            .get(&function.name.text)
            .cloned()
            .unwrap_or_else(|| {
                canonical_function_name(self.module_id, function, self.preserve_names)
            });
        function.name.text = canonical;
        let saved = std::mem::take(&mut self.type_params);
        self.type_params = function
            .type_params
            .iter()
            .map(|parameter| parameter.name.text.clone())
            .collect();
        for parameter in &mut function.type_params {
            for bound in &mut parameter.bounds {
                self.rewrite_type_ref(bound);
            }
        }
        for parameter in &mut function.params {
            self.check_local_conflict(
                &parameter.name,
                if template {
                    LocalKind::TemplateParameter
                } else {
                    LocalKind::Parameter
                },
            );
            if let ParamType::Value(ty) = &mut parameter.ty {
                self.rewrite_type_ref(ty);
            }
        }
        if let ValueType::Value(ty) = &mut function.return_type {
            self.rewrite_type_ref(ty);
        }
        self.rewrite_block(&mut function.body);
        self.type_params = saved;
    }

    fn rewrite_method(&mut self, method: &mut FnDecl) {
        let template = is_template(method);
        let saved = self.type_params.clone();
        for parameter in &method.type_params {
            self.type_params.insert(parameter.name.text.clone());
        }
        for parameter in &mut method.type_params {
            for bound in &mut parameter.bounds {
                self.rewrite_type_ref(bound);
            }
        }
        for parameter in &mut method.params {
            self.check_local_conflict(
                &parameter.name,
                if template {
                    LocalKind::TemplateParameter
                } else {
                    LocalKind::Parameter
                },
            );
            if let ParamType::Value(ty) = &mut parameter.ty {
                self.rewrite_type_ref(ty);
            }
        }
        if let ValueType::Value(ty) = &mut method.return_type {
            self.rewrite_type_ref(ty);
        }
        self.rewrite_block(&mut method.body);
        self.type_params = saved;
    }

    fn rewrite_hook(&mut self, hook: &mut HookDecl) {
        for binding in &hook.bindings {
            if let Some(name) = &binding.name {
                self.check_local_conflict(name, LocalKind::Binding);
            }
        }
        if let Some(period) = &mut hook.period {
            self.rewrite_int_expr(period, false);
        }
        if let Some(stat) = &mut hook.stat {
            self.rewrite_int_expr(&mut stat.threshold, false);
        }
        self.rewrite_block(&mut hook.body);
    }

    fn rewrite_block(&mut self, block: &mut Block) {
        for statement in &mut block.statements {
            self.rewrite_stmt(statement);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn rewrite_stmt(&mut self, statement: &mut Stmt) {
        match statement {
            Stmt::Await(await_stmt) => {
                self.rewrite_value_expr(&mut await_stmt.value, false);
            }
            Stmt::Spawn(spawn_stmt) => self.rewrite_int_expr(&mut spawn_stmt.value, false),
            Stmt::Call(call) => self.rewrite_call(call),
            Stmt::Const(constant) => {
                self.check_local_conflict(&constant.name, LocalKind::Constant);
                if let Some(ty) = &mut constant.ty {
                    self.rewrite_type_ref(ty);
                }
                self.rewrite_const_expr(&mut constant.value, false);
            }
            Stmt::Let(variable) => {
                self.check_local_conflict(&variable.name, LocalKind::Variable);
                if let Some(ty) = &mut variable.ty {
                    self.rewrite_type_ref(ty);
                }
                self.rewrite_value_expr(&mut variable.value, false);
            }
            Stmt::LetText(variable) => {
                self.check_local_conflict(&variable.name, LocalKind::Variable);
                self.rewrite_text_expr(&mut variable.value, false);
            }
            Stmt::Assign(assignment) => {
                if let Some(index) = &mut assignment.index {
                    self.rewrite_int_expr(index, false);
                }
                self.rewrite_value_expr(&mut assignment.value, false);
            }
            Stmt::If(branch) => {
                self.rewrite_condition(&mut branch.condition, false);
                self.rewrite_block(&mut branch.then_branch);
                if let Some(else_branch) = &mut branch.else_branch {
                    self.rewrite_block(else_branch);
                }
            }
            Stmt::While(loop_stmt) => {
                self.rewrite_condition(&mut loop_stmt.condition, false);
                self.rewrite_block(&mut loop_stmt.body);
            }
            Stmt::Return(return_stmt) => {
                if let Some(value) = &mut return_stmt.value {
                    self.rewrite_value_expr(value, false);
                }
            }
            Stmt::State(state) => {
                self.check_local_conflict(&state.name, LocalKind::State);
                self.rewrite_int_expr(&mut state.value, false);
            }
            Stmt::Execute(execute) => self.rewrite_execute(execute),
            Stmt::Raw(block) => {
                for item in &mut block.items {
                    if let RawBlockItem::Command(command) = item {
                        for part in &mut command.parts {
                            if let RawCommandPart::Interpolation { argument, .. } = part {
                                self.rewrite_call_arg(&mut argument.value);
                            }
                        }
                    }
                }
            }
            Stmt::Proc(_) => {}
        }
    }

    fn rewrite_call(&mut self, call: &mut CallStmt) {
        for ty in &mut call.type_args {
            self.rewrite_type_ref(ty);
        }
        for ty in &mut call.method_type_args {
            self.rewrite_type_ref(ty);
        }
        if call.associated && call.callee.segments.len() >= 2 {
            let span = call.callee.span;
            let len = call.callee.segments.len();
            let name = call.callee.segments[len - 1].clone();
            let type_span = call.callee.segments[0]
                .span
                .join(call.callee.segments[len - 2].span);
            let mut type_path = Path {
                segments: call.callee.segments[..len - 1].to_vec(),
                span: type_span,
            };
            self.rewrite_type_path(&mut type_path);
            type_path.segments.push(name);
            type_path.span = span;
            call.callee = type_path;
        } else {
            self.rewrite_statement_callee(&mut call.callee);
        }
        for argument in &mut call.args {
            self.rewrite_call_arg(&mut argument.value);
        }
    }

    fn rewrite_execute(&mut self, execute: &mut ExecuteStmt) {
        for clause in &mut execute.clauses {
            match clause {
                ExecuteClause::As(operand) | ExecuteClause::At(operand) => {
                    self.rewrite_selector_operand(operand, false);
                }
                ExecuteClause::In(operand) => self.rewrite_text_operand(operand, false),
                ExecuteClause::Positioned { coordinates, .. } => {
                    for coordinate in coordinates {
                        self.rewrite_int_expr(coordinate, false);
                    }
                }
                ExecuteClause::AtNearestBlock(target) | ExecuteClause::AtEachBlock(target) => {
                    self.rewrite_text_operand(&mut target.block, false);
                    self.rewrite_int_expr(&mut target.radius, false);
                }
                ExecuteClause::AtTargetBlock(target) => {
                    self.rewrite_text_operand(&mut target.block, false);
                }
            }
        }
        self.rewrite_block(&mut execute.body);
    }

    fn rewrite_selector_operand(
        &mut self,
        operand: &mut SelectorOperand,
        allow_std_constants: bool,
    ) {
        match operand {
            SelectorOperand::Single(value) => {
                self.rewrite_selector(value, allow_std_constants);
            }
            SelectorOperand::List { elements, .. } => {
                for value in elements {
                    self.rewrite_selector(value, allow_std_constants);
                }
            }
        }
    }

    fn rewrite_text_operand(&mut self, operand: &mut TextOperand, allow_std_constants: bool) {
        if let TextOperand::List { elements, .. } = operand {
            for expression in elements {
                self.rewrite_text_expr(expression, allow_std_constants);
            }
        }
    }

    fn rewrite_value_expr(&mut self, expression: &mut ValueExpr, allow_std_constants: bool) {
        match expression {
            ValueExpr::Int(expression) => self.rewrite_int_expr(expression, allow_std_constants),
            ValueExpr::Bool(condition) => self.rewrite_condition(condition, allow_std_constants),
        }
    }

    fn rewrite_condition(&mut self, condition: &mut Condition, allow_std_constants: bool) {
        match condition {
            Condition::Bool { .. } => {}
            Condition::Compare { left, right, .. } => {
                self.rewrite_int_expr(left, allow_std_constants);
                self.rewrite_int_expr(right, allow_std_constants);
            }
            Condition::Value { expression, .. } => {
                self.rewrite_int_expr(expression, allow_std_constants);
            }
            Condition::Not { operand, .. } => {
                self.rewrite_condition(operand, allow_std_constants);
            }
            Condition::And { left, right, .. } | Condition::Or { left, right, .. } => {
                self.rewrite_condition(left, allow_std_constants);
                self.rewrite_condition(right, allow_std_constants);
            }
        }
    }

    #[allow(clippy::too_many_lines)]
    fn rewrite_int_expr(&mut self, expression: &mut IntExpr, allow_std_constants: bool) {
        let replacement = if let IntExpr::MethodCall {
            receiver,
            method,
            type_args,
            args,
            span,
        } = expression
            && let IntExpr::Constant(path) = receiver.as_ref()
            && path.segments.len() == 2
        {
            let mut combined = Path {
                segments: path
                    .segments
                    .iter()
                    .cloned()
                    .chain(std::iter::once(method.clone()))
                    .collect(),
                span: path.span.join(method.span),
            };
            let canonical = self
                .qualified_symbol(&combined)
                .filter(|entry| matches!(entry.kind, SymbolKind::Function | SymbolKind::Template))
                .map(|entry| entry.canonical.clone());
            if let Some(canonical) = canonical
                && args
                    .iter()
                    .all(|argument| matches!(argument, ValueExpr::Int(_)))
            {
                set_canonical_path(&mut combined, &canonical);
                let converted = args
                    .iter()
                    .cloned()
                    .map(|argument| {
                        let span = argument.span();
                        let value = match argument {
                            ValueExpr::Int(expression) => CallArgValue::Int(expression),
                            ValueExpr::Bool(_) => {
                                unreachable!("non-Int arguments were rejected above")
                            }
                        };
                        CallArg { value, span }
                    })
                    .collect();
                Some(IntExpr::Call {
                    callee: combined,
                    type_args: type_args.clone(),
                    args: converted,
                    span: *span,
                })
            } else {
                None
            }
        } else {
            None
        };
        if let Some(replacement) = replacement {
            *expression = replacement;
        }
        match expression {
            IntExpr::StructLiteral {
                path,
                type_args,
                fields,
                ..
            } => {
                self.rewrite_type_path(path);
                for ty in type_args {
                    self.rewrite_type_ref(ty);
                }
                for field in fields {
                    self.rewrite_value_expr(&mut field.value, allow_std_constants);
                }
            }
            IntExpr::ArrayLiteral { elements, .. } => {
                for element in elements {
                    self.rewrite_value_expr(element, allow_std_constants);
                }
            }
            IntExpr::Index { base, index, .. } => {
                self.rewrite_int_expr(base, allow_std_constants);
                self.rewrite_int_expr(index, allow_std_constants);
            }
            IntExpr::Field { base, .. } => {
                self.rewrite_int_expr(base, allow_std_constants);
            }
            IntExpr::MethodCall {
                receiver,
                type_args,
                args,
                method: _,
                span: _,
            } => {
                for ty in type_args {
                    self.rewrite_type_ref(ty);
                }
                self.rewrite_int_expr(receiver, allow_std_constants);
                for argument in args {
                    self.rewrite_value_expr(argument, allow_std_constants);
                }
            }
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
            IntExpr::EnumVariant {
                path, type_args, ..
            } => {
                self.rewrite_type_path(path);
                for ty in type_args {
                    self.rewrite_type_ref(ty);
                }
            }
            IntExpr::Cast { value, ty, .. } => {
                self.rewrite_int_expr(value, allow_std_constants);
                self.rewrite_type_ref(ty);
            }
            IntExpr::Constant(path) => {
                self.rewrite_value_path(path, allow_std_constants);
            }
            IntExpr::Await { value, .. } => {
                self.rewrite_int_expr(value, allow_std_constants);
            }
            IntExpr::Spawn {
                callee,
                type_args,
                method_type_args,
                args,
                associated,
                ..
            } => {
                if *associated && callee.segments.len() >= 2 {
                    let span = callee.span;
                    let len = callee.segments.len();
                    let name = callee.segments[len - 1].clone();
                    let type_span = callee.segments[0].span.join(callee.segments[len - 2].span);
                    let mut type_path = Path {
                        segments: callee.segments[..len - 1].to_vec(),
                        span: type_span,
                    };
                    self.rewrite_type_path(&mut type_path);
                    type_path.segments.push(name);
                    type_path.span = span;
                    *callee = type_path;
                } else {
                    self.rewrite_statement_callee(callee);
                }
                for ty in type_args {
                    self.rewrite_type_ref(ty);
                }
                for ty in method_type_args {
                    self.rewrite_type_ref(ty);
                }
                for argument in args {
                    self.rewrite_call_arg(&mut argument.value);
                }
            }
            IntExpr::Call {
                callee,
                type_args,
                args,
                ..
            } => {
                self.rewrite_expression_callee(callee);
                for ty in type_args {
                    self.rewrite_type_ref(ty);
                }
                for argument in args {
                    self.rewrite_call_arg(&mut argument.value);
                }
            }
            IntExpr::AssociatedCall {
                type_path,
                type_args,
                method_type_args,
                args,
                ..
            } => {
                self.rewrite_type_path(type_path);
                for ty in type_args {
                    self.rewrite_type_ref(ty);
                }
                for ty in method_type_args {
                    self.rewrite_type_ref(ty);
                }
                for argument in args {
                    self.rewrite_call_arg(&mut argument.value);
                }
            }
            IntExpr::Neg { operand, .. } => {
                self.rewrite_int_expr(operand, allow_std_constants);
            }
            IntExpr::Binary { left, right, .. } => {
                self.rewrite_int_expr(left, allow_std_constants);
                self.rewrite_int_expr(right, allow_std_constants);
            }
            IntExpr::Group { inner, .. } => {
                self.rewrite_int_expr(inner, allow_std_constants);
            }
            IntExpr::EntityCount { selector, .. } => {
                self.rewrite_selector(selector, allow_std_constants);
            }
            IntExpr::PredicateMatches { condition, .. } => {
                self.rewrite_text_expr(condition, allow_std_constants);
            }
            IntExpr::BlockNbtMatches { nbt, .. } => {
                self.rewrite_nbt_expr(nbt);
            }
        }
    }

    fn rewrite_text_expr(&mut self, expression: &mut TextExpr, allow_std_constants: bool) {
        match expression {
            TextExpr::Literal { .. } | TextExpr::EntityNbtText { .. } => {}
            TextExpr::Interpolate { value, .. } => {
                self.rewrite_int_expr(value, allow_std_constants);
            }
            TextExpr::Concat { left, right, .. } => {
                self.rewrite_text_expr(left, allow_std_constants);
                self.rewrite_text_expr(right, allow_std_constants);
            }
        }
    }

    fn rewrite_selector(&mut self, value: &mut SelectorValue, allow_std_constants: bool) {
        match value {
            SelectorValue::Literal { .. } => {}
            SelectorValue::Binding(name) => {
                let canonical = self
                    .visible_symbol(&name.text)
                    .filter(|entry| entry.kind == SymbolKind::Constant)
                    .map(|entry| entry.canonical.clone());
                if let Some(canonical) = canonical {
                    name.text = canonical;
                }
            }
            SelectorValue::Qualified(path) => {
                let replacement = self
                    .qualified_symbol(path)
                    .filter(|entry| entry.kind == SymbolKind::Constant)
                    .map(|entry| (entry.canonical.clone(), path.span));
                if let Some((canonical, span)) = replacement {
                    *value = SelectorValue::Binding(Name {
                        text: canonical,
                        span,
                    });
                }
            }
            SelectorValue::Select(select) => {
                self.rewrite_select_expr(select, allow_std_constants);
            }
        }
    }

    fn rewrite_select_expr(&mut self, select: &mut SelectExpr, allow_std_constants: bool) {
        self.rewrite_predicate(&mut select.predicate, allow_std_constants);
    }

    fn rewrite_predicate(&mut self, predicate: &mut PredicateExpr, allow_std_constants: bool) {
        match predicate {
            PredicateExpr::Score { value, .. }
            | PredicateExpr::EntityScore { value, .. }
            | PredicateExpr::Distance { value, .. } => {
                self.rewrite_int_expr(value, allow_std_constants);
            }
            PredicateExpr::And { left, right, .. } => {
                self.rewrite_predicate(left, allow_std_constants);
                self.rewrite_predicate(right, allow_std_constants);
            }
            PredicateExpr::TypeEq { .. }
            | PredicateExpr::TypeNe { .. }
            | PredicateExpr::TagEq { .. }
            | PredicateExpr::TagNe { .. }
            | PredicateExpr::GamemodeEq { .. }
            | PredicateExpr::GamemodeNe { .. }
            | PredicateExpr::NbtEq { .. } => {}
        }
    }

    fn rewrite_nbt_expr(&mut self, value: &mut NbtExpr) {
        match value {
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
                for element in values {
                    self.rewrite_nbt_expr(element);
                }
            }
            NbtExpr::Compound { entries, .. } => {
                for entry in entries {
                    self.rewrite_nbt_expr(&mut entry.value);
                }
            }
            NbtExpr::Reference(path) => self.rewrite_value_path(path, false),
        }
    }

    fn rewrite_call_arg(&mut self, value: &mut CallArgValue) {
        match value {
            CallArgValue::Selector(_) | CallArgValue::Text(_) | CallArgValue::SelfValue => {}
            CallArgValue::TextExpr(expression) => self.rewrite_text_expr(expression, false),
            CallArgValue::Int(expression) => self.rewrite_int_expr(expression, false),
            CallArgValue::Bool(condition) => self.rewrite_condition(condition, false),
            CallArgValue::Select(select) => self.rewrite_select_expr(select, false),
            CallArgValue::Nbt(nbt) => self.rewrite_nbt_expr(nbt),
        }
    }

    fn rewrite_const_expr(&mut self, expression: &mut ConstExpr, allow_std_constants: bool) {
        match expression {
            ConstExpr::Int(expression) => {
                self.rewrite_int_expr(expression, allow_std_constants);
            }
            ConstExpr::Bool(condition) => {
                self.rewrite_condition(condition, allow_std_constants);
            }
            ConstExpr::Text(expression) => {
                self.rewrite_text_expr(expression, allow_std_constants);
            }
            ConstExpr::Selector(selector) => {
                self.rewrite_selector(selector, allow_std_constants);
            }
            ConstExpr::Nbt(nbt) => self.rewrite_nbt_expr(nbt),
        }
    }

    fn rewrite_type_ref(&self, ty: &mut TypeRef) {
        match ty {
            TypeRef::Named(path) => self.rewrite_type_path(path),
            TypeRef::Generic { path, args } => {
                self.rewrite_type_path(path);
                for argument in args {
                    self.rewrite_type_ref(argument);
                }
            }
            TypeRef::Associated {
                base, trait_ref, ..
            } => {
                self.rewrite_type_ref(base);
                if let Some(trait_ref) = trait_ref {
                    self.rewrite_type_ref(trait_ref);
                }
            }
            TypeRef::Array(inner) => self.rewrite_type_ref(inner),
            TypeRef::Int | TypeRef::Bool => {}
        }
    }

    fn rewrite_type_path(&self, path: &mut Path) {
        if path.segments.len() == 1 {
            let name = path.segments[0].text.clone();
            if self.type_params.contains(&name) {
                return;
            }
            if let Some(canonical) = self.visible_types.get(&name).cloned() {
                set_canonical_path(path, &canonical);
            }
            return;
        }
        if path.segments.len() == 3 {
            let module_id = ModuleId {
                namespace: path.segments[0].text.clone(),
                stem: path.segments[1].text.clone(),
            };
            let canonical = self
                .type_exports_by_id
                .get(&module_id)
                .and_then(|exports| exports.get(&path.segments[2].text))
                .cloned();
            if let Some(canonical) = canonical {
                set_canonical_path(path, &canonical);
            }
        }
    }

    fn rewrite_value_path(&self, path: &mut Path, allow_std_constants: bool) {
        if path.segments.len() == 1 {
            let name = path.segments[0].text.clone();
            let target = self
                .visible_symbol(&name)
                .filter(|entry| entry.kind == SymbolKind::Constant)
                .map(|entry| entry.canonical.clone());
            if let Some(canonical) = target {
                set_canonical_path(path, &canonical);
                return;
            }
            if allow_std_constants
                && self.std_imports.contains("std.time")
                && matches!(name.as_str(), "TICK" | "SECOND")
            {
                set_std_const_path(path, &name);
            }
            return;
        }
        if path.segments.len() == 3 {
            let target = self
                .qualified_symbol(path)
                .filter(|entry| entry.kind == SymbolKind::Constant)
                .map(|entry| entry.canonical.clone());
            if let Some(canonical) = target {
                set_canonical_path(path, &canonical);
            }
        }
    }

    fn rewrite_expression_callee(&mut self, callee: &mut Path) {
        if callee.segments.len() == 1 {
            let name = callee.segments[0].text.clone();
            if let Some(entry) = self.visible_symbol(&name) {
                if matches!(entry.kind, SymbolKind::Function | SymbolKind::Template) {
                    let canonical = entry.canonical.clone();
                    set_canonical_path(callee, &canonical);
                } else {
                    self.push(
                        Diagnostic::error(
                            codes::UNKNOWN_CALL,
                            "name",
                            callee.span,
                            format!("`{name}` is not a callable function"),
                        )
                        .with_note("it names a compile-time constant, not a function"),
                    );
                }
                return;
            }
            if let Some(public) = self
                .public_functions
                .get(&(self.module_id.namespace.clone(), name.clone()))
            {
                self.report_public_function(&name, public, callee.span);
            }
            return;
        }
        if callee.segments.len() == 3 {
            let target = self
                .qualified_symbol(callee)
                .filter(|entry| matches!(entry.kind, SymbolKind::Function | SymbolKind::Template))
                .map(|entry| entry.canonical.clone());
            if let Some(canonical) = target {
                set_canonical_path(callee, &canonical);
            }
        }
    }

    fn rewrite_statement_callee(&mut self, callee: &mut Path) {
        if callee.segments.len() == 1 {
            let name = callee.segments[0].text.clone();
            if commands::wrapper_root(&name).is_some()
                || is_imported_std_builtin(&name, self.std_imports)
            {
                return;
            }
            if let Some(entry) = self.visible_symbol(&name) {
                if matches!(entry.kind, SymbolKind::Function | SymbolKind::Template) {
                    let canonical = entry.canonical.clone();
                    set_canonical_path(callee, &canonical);
                } else {
                    self.push(
                        Diagnostic::error(
                            codes::UNKNOWN_CALL,
                            "name",
                            callee.span,
                            format!("`{name}` is not a callable function"),
                        )
                        .with_note("it names a compile-time constant, not a function"),
                    );
                }
                return;
            }
            if let Some(public) = self
                .public_functions
                .get(&(self.module_id.namespace.clone(), name.clone()))
            {
                self.report_public_function(&name, public, callee.span);
            }
            return;
        }
        if callee.segments.len() == 3 {
            let target = self
                .qualified_symbol(callee)
                .filter(|entry| matches!(entry.kind, SymbolKind::Function | SymbolKind::Template))
                .map(|entry| entry.canonical.clone());
            if let Some(canonical) = target {
                set_canonical_path(callee, &canonical);
            }
        }
    }

    fn visible_symbol(&self, name: &str) -> Option<&SymbolEntry> {
        self.visible.get(name)
    }

    fn qualified_symbol(&self, path: &Path) -> Option<&SymbolEntry> {
        if path.segments.len() != 3 {
            return None;
        }
        let module_id = ModuleId {
            namespace: path.segments[0].text.clone(),
            stem: path.segments[1].text.clone(),
        };
        self.exports_by_id
            .get(&module_id)?
            .get(&path.segments[2].text)
    }

    fn report_public_function(&mut self, name: &str, public: &PublicFunction, span: Span) {
        let diagnostic = if public.exported {
            Diagnostic::error(
                codes::UNKNOWN_CALL,
                "name",
                span,
                format!("function `{name}` is not imported in this module"),
            )
            .with_note(format!(
                "import `{}` with `use` or call it as `{}.{name}`",
                public.module_id, public.module_id
            ))
        } else {
            Diagnostic::error(
                codes::UNKNOWN_CALL,
                "name",
                span,
                format!(
                    "function `{name}` in module `{}` is not exported",
                    public.module_id
                ),
            )
            .with_note(format!(
                "add `export {name};` in that module to use it from another module"
            ))
        };
        self.push(diagnostic);
    }

    fn check_local_conflict(&mut self, name: &Name, kind: LocalKind) {
        if !self.visible.contains_key(&name.text) {
            return;
        }
        let (code, description) = match kind {
            LocalKind::Parameter => (codes::DUPLICATE_VARIABLE, "parameter"),
            LocalKind::TemplateParameter => (codes::DUPLICATE_VARIABLE, "template parameter"),
            LocalKind::Variable => (codes::DUPLICATE_VARIABLE, "variable"),
            LocalKind::State => (codes::DUPLICATE_VARIABLE, "state"),
            LocalKind::Binding => (codes::DUPLICATE_VARIABLE, "binding"),
            LocalKind::Constant => (codes::DUPLICATE_CONSTANT, "constant"),
        };
        self.push(Diagnostic::error(
            code,
            "name",
            name.span,
            format!(
                "{description} `{}` conflicts with an existing declaration",
                name.text
            ),
        ));
    }

    fn push(&mut self, diagnostic: Diagnostic) {
        self.diagnostics
            .push(module_diagnostic(self.path, self.base, diagnostic));
    }
}

fn is_imported_std_builtin(name: &str, std_imports: &BTreeSet<String>) -> bool {
    match name {
        "tellraw" | "actionbar" => std_imports.contains("std.exe"),
        "wait" => std_imports.contains("std.time"),
        _ => false,
    }
}

fn set_canonical_path(path: &mut Path, canonical: &str) {
    let span = path.span;
    path.segments = vec![Name {
        text: canonical.to_owned(),
        span,
    }];
    path.span = span;
}

fn set_std_const_path(path: &mut Path, name: &str) {
    let span = path.span;
    path.segments = vec![
        Name {
            text: "std".to_owned(),
            span,
        },
        Name {
            text: "time".to_owned(),
            span,
        },
        Name {
            text: name.to_owned(),
            span,
        },
    ];
    path.span = span;
}

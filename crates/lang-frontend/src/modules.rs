//! Source module identity, exports, imports, and root/module boundaries.
//!
//! This stage validates the module graph before semantic analysis. It parses
//! target-conditional source, assigns each source its `<namespace>.<stem>`
//! module identifier, loads referenced embedded standard modules, and checks
//! module-level declaration rules. Function bodies are analyzed later.

use crate::ast::Program;
use crate::conditional;
use crate::diagnostic::{Diagnostic, codes};
use crate::lexer::{TokenKind, lex};
use crate::parser::parse_module;
use crate::span::Span;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

/// Built-in standard modules which remain compiler-owned.
pub(crate) const BUILTIN_STANDARD_MODULES: [&str; 1] = ["std.anchor"];

/// Embedded standard source modules, keyed by module identity.
///
/// The build script discovers every `.bsl` file under `stdlib/`, so generated
/// vanilla constant modules are embedded automatically once present.
pub(crate) const EMBEDDED_STANDARD_SOURCES: &[(&str, &str)] =
    include!(concat!(env!("OUT_DIR"), "/embedded_standard_sources.rs"));

/// Returns the compiler-owned canonical `Bool` declaration source.
///
/// The declaration is not an importable standard module; the compiler treats
/// `Bool` as a built-in unit enum and uses this source only for tooling and
/// documentation. `Bool` remains available without imports and under
/// `--no-std`.
#[must_use]
pub const fn canonical_bool_source() -> &'static str {
    include_str!("../stdlib/bool.bsl")
}

/// One source file supplied to the module resolver.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModuleSource {
    /// Source path used for diagnostics and for the module's file stem.
    pub path: String,
    /// Source text before target-conditional preprocessing.
    pub source: String,
}

/// The `<namespace>.<file stem>` identity of one module.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct ModuleId {
    /// Source namespace.
    pub namespace: String,
    /// Source file stem without the `.bsl` extension.
    pub stem: String,
}

impl fmt::Display for ModuleId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}", self.namespace, self.stem)
    }
}

/// A diagnostic associated with one source file in a module compilation.
#[derive(Clone, Debug)]
pub struct ModuleDiagnostic {
    /// Source path that owns the diagnostic span.
    pub path: String,
    /// Compiler diagnostic with a span local to that source.
    pub diagnostic: Diagnostic,
}

/// One parsed source after module-level validation.
#[derive(Clone, Debug)]
pub struct ResolvedModule {
    /// Module identity.
    pub id: ModuleId,
    /// Source path used for diagnostics.
    pub path: String,
    /// Whether this is the root source of the compilation.
    pub root: bool,
    /// Parsed source with target conditionals applied.
    pub program: Program,
    /// Original source text, including conditional directives.
    pub source: String,
    /// Valid exported value-namespace names, deduplicated and sorted.
    pub exports: BTreeSet<String>,
    /// Valid exported type-namespace names, deduplicated and sorted.
    pub type_exports: BTreeSet<String>,
    /// Resolved user-module imports in declaration order.
    pub imports: Vec<ModuleId>,
    /// Imported value-namespace names mapped to the module that exports them.
    pub imported_names: BTreeMap<String, ModuleId>,
    /// Imported type-namespace names mapped to the module that exports them.
    pub imported_type_names: BTreeMap<String, ModuleId>,
}

/// Result of resolving a module graph.
#[derive(Clone, Debug, Default)]
pub struct ModuleResolution {
    /// Parsed modules in compilation order, absent when parsing or module
    /// identity validation failed.
    pub modules: Vec<ResolvedModule>,
    /// Module-graph diagnostics in compilation order.
    pub diagnostics: Vec<ModuleDiagnostic>,
}

struct ParsedModule {
    path: String,
    root: bool,
    source: String,
    program: Program,
    std_references: BTreeSet<String>,
}

type ParseSourcesFailure = (Vec<String>, Vec<Vec<Diagnostic>>);

/// Resolves source module identities, exports, and imports for one target.
///
/// User modules must be supplied explicitly. Embedded `std` modules are loaded
/// on demand by `use` or a fully qualified reference, after exact-target
/// preprocessing. Import cycles are allowed.
#[must_use]
pub fn resolve_modules(
    target_version: &str,
    root: &ModuleSource,
    includes: &[ModuleSource],
) -> ModuleResolution {
    resolve_modules_with_std(target_version, root, includes, true)
}

/// Resolves modules with explicit control over the embedded standard library.
///
/// With `embedded_std` disabled, only explicitly included `namespace std`
/// modules can satisfy standard-library references.
#[allow(clippy::too_many_lines)]
#[must_use]
pub fn resolve_modules_with_std(
    target_version: &str,
    root: &ModuleSource,
    includes: &[ModuleSource],
    embedded_std: bool,
) -> ModuleResolution {
    let mut sources = Vec::with_capacity(includes.len() + 1);
    sources.push(root.clone());
    sources.extend(includes.iter().cloned());
    let parsed_modules = loop {
        match parse_sources(&sources, target_version) {
            Ok(modules) => {
                let known: BTreeSet<String> = modules
                    .iter()
                    .map(|module| {
                        format!(
                            "{}.{}",
                            module
                                .program
                                .namespace
                                .as_ref()
                                .map_or("", |name| name.text.as_str()),
                            module_file_stem(&module.path).unwrap_or_default()
                        )
                    })
                    .collect();
                let mut additions = Vec::new();
                if embedded_std {
                    for module in &modules {
                        for reference in &module.std_references {
                            if known.contains(reference) {
                                continue;
                            }
                            if let Some((_, source)) = EMBEDDED_STANDARD_SOURCES
                                .iter()
                                .find(|(id, _)| *id == reference)
                            {
                                let stem = reference.strip_prefix("std.").unwrap_or(reference);
                                additions.push(ModuleSource {
                                    path: format!("<std>/{stem}.bsl"),
                                    source: (*source).to_owned(),
                                });
                            }
                        }
                    }
                }
                additions.sort_by(|left, right| left.path.cmp(&right.path));
                additions.dedup_by(|left, right| left.path == right.path);
                if additions.is_empty() {
                    break modules;
                }
                sources.extend(additions);
            }
            Err((paths, diagnostics)) => return finish_resolution(&paths, diagnostics, Vec::new()),
        }
    };

    let paths: Vec<String> = parsed_modules
        .iter()
        .map(|module| module.path.clone())
        .collect();
    let mut file_diagnostics = vec![Vec::new(); paths.len()];
    let mut ids = Vec::with_capacity(parsed_modules.len());
    let mut identity_failed = false;
    for (index, module) in parsed_modules.iter().enumerate() {
        let namespace = module.program.namespace.as_ref().map(|name| &name.text);
        let Some(namespace) = namespace else {
            file_diagnostics[index].push(Diagnostic::error(
                codes::SYNTAX,
                "name",
                Span::point(0),
                "module sources require a namespace declaration",
            ));
            identity_failed = true;
            continue;
        };
        if namespace == "std" {
            let embedded_source = module.path.starts_with("<std>/");
            if module.root {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::INVALID_NAMESPACE,
                    "name",
                    module
                        .program
                        .namespace
                        .as_ref()
                        .map_or(Span::point(0), |name| name.span),
                    "the root source cannot use the reserved `std` namespace",
                ));
                identity_failed = true;
                continue;
            }
            if embedded_std && !embedded_source {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::INVALID_NAMESPACE,
                    "name",
                    module.program.namespace.as_ref().map_or(Span::point(0), |name| name.span),
                    "the `std` namespace is reserved for embedded standard modules; use `--no-std` to supply a replacement",
                ));
                identity_failed = true;
                continue;
            }
            if !embedded_std && embedded_source {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::INVALID_NAMESPACE,
                    "name",
                    module
                        .program
                        .namespace
                        .as_ref()
                        .map_or(Span::point(0), |name| name.span),
                    "embedded standard modules are disabled by `--no-std`",
                ));
                identity_failed = true;
                continue;
            }
        }
        let stem = match module_file_stem(&module.path) {
            Ok(stem) => stem,
            Err(message) => {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::INVALID_MODULE,
                    "name",
                    Span::point(0),
                    message,
                ));
                identity_failed = true;
                continue;
            }
        };
        ids.push(ModuleId {
            namespace: namespace.clone(),
            stem,
        });
    }
    if identity_failed {
        return finish_resolution(&paths, file_diagnostics, Vec::new());
    }

    let mut seen_modules: BTreeMap<ModuleId, usize> = BTreeMap::new();
    let mut duplicate_module = false;
    for (index, id) in ids.iter().enumerate() {
        if let Some(previous) = seen_modules.get(id) {
            let span = parsed_modules[index]
                .program
                .namespace
                .as_ref()
                .map_or_else(|| Span::point(0), |name| name.span);
            file_diagnostics[index].push(Diagnostic::error(
                codes::DUPLICATE_MODULE,
                "name",
                span,
                format!(
                    "module `{id}` is already declared by `{}`",
                    parsed_modules[*previous].path
                ),
            ));
            duplicate_module = true;
        } else {
            seen_modules.insert(id.clone(), index);
        }
    }
    if duplicate_module {
        return finish_resolution(&paths, file_diagnostics, Vec::new());
    }

    let mut local_value_names = Vec::with_capacity(parsed_modules.len());
    let mut local_type_names = Vec::with_capacity(parsed_modules.len());
    let mut exports = Vec::with_capacity(parsed_modules.len());
    let mut type_exports = Vec::with_capacity(parsed_modules.len());
    for (index, module) in parsed_modules.iter().enumerate() {
        let mut names = BTreeSet::new();
        for function in &module.program.functions {
            names.insert(function.name.text.clone());
            if ids[index].namespace == "std" && function.public {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::UNSUPPORTED,
                    "name",
                    function.name.span,
                    "standard modules cannot declare `pub` functions",
                ));
            }
        }
        for constant in &module.program.constants {
            names.insert(constant.name.text.clone());
        }
        let mut type_names = BTreeSet::new();
        for enumeration in &module.program.enums {
            if is_builtin_type_name(&enumeration.name.text) {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    enumeration.name.span,
                    format!(
                        "the built-in type `{}` cannot be redeclared as an enum",
                        enumeration.name.text
                    ),
                ));
            }
            type_names.insert(enumeration.name.text.clone());
        }
        for structure in &module.program.structs {
            if is_builtin_type_name(&structure.name.text) {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    structure.name.span,
                    format!(
                        "the built-in type `{}` cannot be redeclared as a struct",
                        structure.name.text
                    ),
                ));
            }
            type_names.insert(structure.name.text.clone());
        }
        for trait_declaration in &module.program.traits {
            if is_builtin_type_name(&trait_declaration.name.text) {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::INVALID_ARGUMENT,
                    "type",
                    trait_declaration.name.span,
                    format!(
                        "the built-in type `{}` cannot be redeclared as a trait",
                        trait_declaration.name.text
                    ),
                ));
            }
            type_names.insert(trait_declaration.name.text.clone());
        }
        let namespace_span = module
            .program
            .namespace
            .as_ref()
            .map_or_else(|| Span::point(0), |name| name.span);
        let main_functions: Vec<_> = module
            .program
            .functions
            .iter()
            .filter(|function| function.name.text == "main")
            .collect();
        if module.root {
            if main_functions.is_empty() {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::ONLY_MAIN,
                    "name",
                    namespace_span,
                    "the root source must contain exactly one `fn main()`",
                ));
            }
            for main in main_functions.iter().skip(1) {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::ONLY_MAIN,
                    "name",
                    main.name.span,
                    "only one `fn main()` is allowed",
                ));
            }
        } else {
            for main in &main_functions {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::ONLY_MAIN,
                    "name",
                    main.name.span,
                    "module files cannot declare `main`; only the root source may define it",
                ));
            }
            for hook in &module.program.hooks {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::INVALID_HOOK,
                    "name",
                    hook.span,
                    "module files cannot declare hooks; only the root source may define them",
                ));
            }
        }

        let mut seen_exports = BTreeSet::new();
        let mut module_exports = BTreeSet::new();
        let mut module_type_exports = BTreeSet::new();
        for export in &module.program.exports {
            let name = &export.name.text;
            if !seen_exports.insert(name.clone()) {
                file_diagnostics[index].push(Diagnostic::warning(
                    codes::DUPLICATE_EXPORT,
                    "name",
                    export.span,
                    format!("duplicate export of `{name}`"),
                ));
                continue;
            }
            if name == "main" {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::UNKNOWN_NAME,
                    "name",
                    export.name.span,
                    "`main` is not an exportable name",
                ));
                continue;
            }
            let value_declaration = names.contains(name);
            let type_declaration = type_names.contains(name);
            if !value_declaration && !type_declaration {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::UNKNOWN_NAME,
                    "name",
                    export.name.span,
                    format!("cannot export `{name}`: no top-level declaration with that name"),
                ));
                continue;
            }
            if value_declaration {
                module_exports.insert(name.clone());
            }
            if type_declaration {
                module_type_exports.insert(name.clone());
            }
        }
        local_value_names.push(names);
        local_type_names.push(type_names);
        exports.push(module_exports);
        type_exports.push(module_type_exports);
    }

    let export_registry: BTreeMap<ModuleId, BTreeSet<String>> =
        ids.iter().cloned().zip(exports.iter().cloned()).collect();
    let type_export_registry: BTreeMap<ModuleId, BTreeSet<String>> = ids
        .iter()
        .cloned()
        .zip(type_exports.iter().cloned())
        .collect();
    let mut imports = Vec::with_capacity(parsed_modules.len());
    let mut imported_names = Vec::with_capacity(parsed_modules.len());
    let mut imported_type_names = Vec::with_capacity(parsed_modules.len());
    for (index, module) in parsed_modules.iter().enumerate() {
        let mut module_imports = Vec::new();
        let mut module_imported_names = BTreeMap::new();
        let mut module_imported_type_names = BTreeMap::new();
        let mut seen_paths = BTreeSet::new();
        for declaration in &module.program.uses {
            let path = declaration.path.joined();
            if !seen_paths.insert(path.clone()) {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::DUPLICATE_IMPORT,
                    "name",
                    declaration.span,
                    format!("duplicate import of `{path}`"),
                ));
                continue;
            }
            if declaration.path.segments.len() != 2 {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::UNKNOWN_IMPORT,
                    "name",
                    declaration.span,
                    "`use` requires a module name of the form `<namespace>.<file>`",
                ));
                continue;
            }
            let target = ModuleId {
                namespace: declaration.path.segments[0].text.clone(),
                stem: declaration.path.segments[1].text.clone(),
            };
            let Some(target_exports) = export_registry.get(&target) else {
                if embedded_std
                    && target.namespace == "std"
                    && BUILTIN_STANDARD_MODULES.contains(&path.as_str())
                {
                    continue;
                }
                file_diagnostics[index].push(
                    Diagnostic::error(
                        codes::UNKNOWN_IMPORT,
                        "name",
                        declaration.span,
                        format!("module `{path}` is not loaded in this compilation"),
                    )
                    .with_note(if embedded_std {
                        "user modules are identified by their declared `<namespace>.<file stem>` and must be supplied explicitly; `use` does not discover user module files. Embedded standard modules are loaded automatically"
                    } else {
                        "`--no-std` disables embedded standard modules; supply a module identified by its declared `<namespace>.<file stem>` with `--include`"
                    }),
                );
                continue;
            };
            if !module_imports.contains(&target) {
                module_imports.push(target.clone());
            }
            for name in target_exports {
                if local_value_names[index].contains(name) {
                    file_diagnostics[index].push(Diagnostic::error(
                        codes::IMPORT_CONFLICT,
                        "name",
                        declaration.span,
                        format!("imported name `{name}` conflicts with a local declaration"),
                    ));
                } else if let Some(previous) = module_imported_names.get(name) {
                    file_diagnostics[index].push(Diagnostic::error(
                        codes::IMPORT_CONFLICT,
                        "name",
                        declaration.span,
                        format!(
                            "imported name `{name}` is ambiguous between `{previous}` and `{target}`"
                        ),
                    ));
                } else {
                    module_imported_names.insert(name.clone(), target.clone());
                }
            }
            if let Some(target_type_exports) = type_export_registry.get(&target) {
                for name in target_type_exports {
                    if local_type_names[index].contains(name) {
                        file_diagnostics[index].push(Diagnostic::error(
                            codes::IMPORT_CONFLICT,
                            "name",
                            declaration.span,
                            format!(
                                "imported type name `{name}` conflicts with a local declaration"
                            ),
                        ));
                    } else if let Some(previous) = module_imported_type_names.get(name) {
                        file_diagnostics[index].push(Diagnostic::error(
                            codes::IMPORT_CONFLICT,
                            "name",
                            declaration.span,
                            format!(
                                "imported type name `{name}` is ambiguous between `{previous}` and `{target}`"
                            ),
                        ));
                    } else {
                        module_imported_type_names.insert(name.clone(), target.clone());
                    }
                }
            }
        }
        imports.push(module_imports);
        imported_names.push(module_imported_names);
        imported_type_names.push(module_imported_type_names);
    }

    let mut modules = Vec::with_capacity(parsed_modules.len());
    for (index, parsed) in parsed_modules.into_iter().enumerate() {
        modules.push(ResolvedModule {
            id: ids[index].clone(),
            path: parsed.path,
            root: parsed.root,
            program: parsed.program,
            source: parsed.source,
            exports: std::mem::take(&mut exports[index]),
            type_exports: std::mem::take(&mut type_exports[index]),
            imports: std::mem::take(&mut imports[index]),
            imported_names: std::mem::take(&mut imported_names[index]),
            imported_type_names: std::mem::take(&mut imported_type_names[index]),
        });
    }
    finish_resolution(&paths, file_diagnostics, modules)
}

fn parse_sources(
    sources: &[ModuleSource],
    target_version: &str,
) -> Result<Vec<ParsedModule>, ParseSourcesFailure> {
    let paths: Vec<String> = sources.iter().map(|source| source.path.clone()).collect();
    let mut diagnostics = vec![Vec::new(); sources.len()];
    let mut modules = Vec::with_capacity(sources.len());
    let mut failed = false;
    for (index, source) in sources.iter().enumerate() {
        let preprocessed = conditional::preprocess(&source.source, target_version);
        if !preprocessed.diagnostics.is_empty() {
            diagnostics[index] = preprocessed.diagnostics;
            failed = true;
            continue;
        }
        let lexed = lex(&preprocessed.source);
        let mut parsed = parse_module(&lexed.tokens);
        let mut file_diagnostics = lexed.diagnostics;
        file_diagnostics.append(&mut parsed.diagnostics);
        if !file_diagnostics.is_empty() {
            diagnostics[index] = file_diagnostics;
            failed = true;
            continue;
        }
        let std_references = referenced_std_modules(&lexed.tokens);
        modules.push(ParsedModule {
            path: source.path.clone(),
            root: index == 0,
            source: source.source.clone(),
            program: parsed.program,
            std_references,
        });
    }
    if failed {
        Err((paths, diagnostics))
    } else {
        Ok(modules)
    }
}

fn referenced_std_modules(tokens: &[crate::lexer::Token]) -> BTreeSet<String> {
    let mut references = BTreeSet::new();
    for declaration in tokens.windows(3) {
        if let (TokenKind::Identifier(name), TokenKind::Dot, TokenKind::Identifier(stem)) = (
            &declaration[0].kind,
            &declaration[1].kind,
            &declaration[2].kind,
        ) && name == "std"
            && valid_module_segment(stem)
        {
            references.insert(format!("std.{stem}"));
        }
    }
    references
}

fn module_file_stem(path: &str) -> Result<String, &'static str> {
    let path = Path::new(path);
    if path.extension().and_then(|extension| extension.to_str()) != Some("bsl") {
        return Err("module source file names must use the `.bsl` extension");
    }
    let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
        return Err("module source file names must have a UTF-8 file stem");
    };
    if !valid_module_segment(stem) {
        return Err(
            "module file stems must use lowercase ASCII letters, digits, `_`, or `-`, and start with a letter or `_`",
        );
    }
    Ok(stem.to_owned())
}

fn is_builtin_type_name(name: &str) -> bool {
    matches!(
        name,
        "Int" | "Bool" | "Void" | "Selector" | "Text" | "Array"
    )
}

fn valid_module_segment(text: &str) -> bool {
    let mut characters = text.chars();
    let valid_start = characters
        .next()
        .is_some_and(|character| character.is_ascii_lowercase() || character == '_');
    let valid_rest = characters.all(|character| {
        character.is_ascii_lowercase()
            || character.is_ascii_digit()
            || character == '_'
            || character == '-'
    });
    valid_start && valid_rest
}

fn finish_resolution(
    paths: &[String],
    mut file_diagnostics: Vec<Vec<Diagnostic>>,
    modules: Vec<ResolvedModule>,
) -> ModuleResolution {
    for diagnostics in &mut file_diagnostics {
        diagnostics.sort_by(|left, right| {
            (left.span.start, left.span.end, left.code).cmp(&(
                right.span.start,
                right.span.end,
                right.code,
            ))
        });
    }
    let mut diagnostics = Vec::new();
    for (path, file_diagnostics) in paths.iter().zip(file_diagnostics) {
        for diagnostic in file_diagnostics {
            diagnostics.push(ModuleDiagnostic {
                path: path.clone(),
                diagnostic,
            });
        }
    }
    ModuleResolution {
        modules,
        diagnostics,
    }
}

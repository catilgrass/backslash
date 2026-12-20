//! Source module identity, exports, imports, and root/module boundaries.
//!
//! This stage validates the module graph before semantic analysis. It parses
//! target-conditional source, assigns each source its `<namespace>.<stem>`
//! module identifier, and checks module-level declaration rules. Function
//! bodies and compile-time expressions are analyzed later by the compiler.

use crate::ast::Program;
use crate::conditional;
use crate::diagnostic::{Diagnostic, codes};
use crate::lexer::lex;
use crate::parser::parse_with_module_items;
use crate::span::Span;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

pub(crate) const STANDARD_MODULES: [&str; 3] = ["std.time", "std.exe", "std.anchor"];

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
    /// Valid exported names, deduplicated and sorted.
    pub exports: BTreeSet<String>,
    /// Resolved user-module imports in declaration order.
    pub imports: Vec<ModuleId>,
    /// Imported names mapped to the module that exports them.
    pub imported_names: BTreeMap<String, ModuleId>,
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
    program: Program,
}

/// Resolves source module identities, exports, and imports for one target.
///
/// The root is the compilation entry. Includes are additional modules loaded
/// for the same compilation. Target-conditional directives are evaluated for
/// `target_version` before module declarations are read. Import cycles are
/// allowed; only import-name conflicts and duplicate imports are reported.
///
/// The function does not analyze function bodies. It returns parsed modules
/// when the graph itself is well-formed enough to carry into linking, even if
/// export or import diagnostics were reported.
#[allow(clippy::too_many_lines)]
#[must_use]
pub fn resolve_modules(
    target_version: &str,
    root: &ModuleSource,
    includes: &[ModuleSource],
) -> ModuleResolution {
    let paths = module_paths(root, includes);
    let mut file_diagnostics = vec![Vec::new(); paths.len()];
    let mut parsed_modules = Vec::with_capacity(paths.len());
    let mut parse_failed = false;
    for (index, (source, is_root)) in std::iter::once((root, true))
        .chain(includes.iter().map(|source| (source, false)))
        .enumerate()
    {
        let preprocessed = conditional::preprocess(&source.source, target_version);
        if !preprocessed.diagnostics.is_empty() {
            file_diagnostics[index] = preprocessed.diagnostics;
            parse_failed = true;
            continue;
        }
        let lexed = lex(&preprocessed.source);
        let mut parsed = parse_with_module_items(&lexed.tokens);
        let mut diagnostics = lexed.diagnostics;
        diagnostics.append(&mut parsed.diagnostics);
        if !diagnostics.is_empty() {
            file_diagnostics[index] = diagnostics;
            parse_failed = true;
            continue;
        }
        parsed_modules.push(ParsedModule {
            path: source.path.clone(),
            root: is_root,
            program: parsed.program,
        });
    }
    if parse_failed {
        return finish_resolution(&paths, file_diagnostics, Vec::new());
    }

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

    let mut local_names = Vec::with_capacity(parsed_modules.len());
    let mut exports = Vec::with_capacity(parsed_modules.len());
    for (index, module) in parsed_modules.iter().enumerate() {
        let mut names = BTreeSet::new();
        for function in &module.program.functions {
            names.insert(function.name.text.clone());
        }
        for constant in &module.program.constants {
            names.insert(constant.name.text.clone());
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
            if !names.contains(name) {
                file_diagnostics[index].push(Diagnostic::error(
                    codes::UNKNOWN_NAME,
                    "name",
                    export.name.span,
                    format!("cannot export `{name}`: no top-level declaration with that name"),
                ));
                continue;
            }
            module_exports.insert(name.clone());
        }
        local_names.push(names);
        exports.push(module_exports);
    }

    let export_registry: BTreeMap<ModuleId, BTreeSet<String>> =
        ids.iter().cloned().zip(exports.iter().cloned()).collect();
    let mut imports = Vec::with_capacity(parsed_modules.len());
    let mut imported_names = Vec::with_capacity(parsed_modules.len());
    for (index, module) in parsed_modules.iter().enumerate() {
        let mut module_imports = Vec::new();
        let mut module_imported_names = BTreeMap::new();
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
            if STANDARD_MODULES.contains(&path.as_str()) {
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
                file_diagnostics[index].push(
                    Diagnostic::error(
                        codes::UNKNOWN_IMPORT,
                        "name",
                        declaration.span,
                        format!("module `{path}` is not loaded in this compilation"),
                    )
                    .with_note(
                        "user modules are identified by their declared `<namespace>.<file stem>` and must be supplied explicitly; `use` does not discover module files",
                    ),
                );
                continue;
            };
            if !module_imports.contains(&target) {
                module_imports.push(target.clone());
            }
            for name in target_exports {
                if local_names[index].contains(name) {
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
        }
        imports.push(module_imports);
        imported_names.push(module_imported_names);
    }

    let mut modules = Vec::with_capacity(parsed_modules.len());
    for (index, parsed) in parsed_modules.into_iter().enumerate() {
        modules.push(ResolvedModule {
            id: ids[index].clone(),
            path: parsed.path,
            root: parsed.root,
            program: parsed.program,
            exports: std::mem::take(&mut exports[index]),
            imports: std::mem::take(&mut imports[index]),
            imported_names: std::mem::take(&mut imported_names[index]),
        });
    }
    finish_resolution(&paths, file_diagnostics, modules)
}

fn module_paths(root: &ModuleSource, includes: &[ModuleSource]) -> Vec<String> {
    let mut paths = Vec::with_capacity(includes.len() + 1);
    paths.push(root.path.clone());
    paths.extend(includes.iter().map(|source| source.path.clone()));
    paths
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

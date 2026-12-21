#![doc = include_str!("../README.md")]
#![deny(missing_docs)]
#![deny(warnings)]
#![deny(rust_2018_idioms)]
#![deny(clippy::pedantic)]
#![deny(clippy::nursery)]

//! The analyzer is the pure compiler-session boundary. It intentionally has no
//! filesystem or terminal dependencies so the CLI and future clients can share it.

use lang_frontend::codes;
use lang_frontend::link::{ModuleLink, link_modules_with_std};
use lang_frontend::modules::{ModuleDiagnostic, ModuleSource};
use std::collections::BTreeMap;

pub use lang_backend::{Artifact, Pack};
pub use lang_frontend::{Diagnostic, Severity, Span};
pub use mc_profile::{BackendProfile, ProfileId, ProfileStatus, TargetError};

mod document;
mod formatting;
mod graph;
mod selection;
mod semantic_tokens;
mod signature;

pub use document::{
    CompletionContext, DocumentAnalysis, DocumentDefinition, DocumentGraph, DocumentGraphAnalysis,
    DocumentOccurrence, DocumentSymbol, DocumentSymbolKind, analyze_document,
    analyze_document_graph, analyze_document_in_graph, analyze_document_with_target,
    comment_folding_spans, completion_context, completion_context_with_target, document_symbols,
    document_symbols_with_target, folding_spans, folding_spans_with_target,
};
pub use formatting::format_indentation;
pub use selection::{selection_spans, selection_spans_with_target};
pub use semantic_tokens::{
    SemanticToken, SemanticTokenKind, semantic_tokens, semantic_tokens_in_graph,
    semantic_tokens_with_target,
};
pub use signature::{
    DocumentSignature, DocumentSignatureHelp, signature_help, signature_help_in_graph,
    signature_help_with_target,
};

/// Backend profile and exact version used by read-only document queries.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DocumentTarget {
    profile: ProfileId,
    version: &'static str,
}

impl DocumentTarget {
    /// Resolves one selectable backend version string.
    ///
    /// # Errors
    ///
    /// Returns an error for an unregistered version or a registered profile that
    /// is still planned.
    pub fn resolve(version: &str) -> Result<Self, TargetError> {
        let version = mc_profile::matched_version(version)
            .ok_or_else(|| TargetError::Unknown(version.to_owned()))?;
        let profile = mc_profile::resolve_target(version)?;
        Ok(Self { profile, version })
    }

    /// Returns the selected backend profile.
    #[must_use]
    pub const fn profile(self) -> ProfileId {
        self.profile
    }

    /// Returns the exact selected backend version.
    #[must_use]
    pub const fn version(self) -> &'static str {
        self.version
    }
}

impl Default for DocumentTarget {
    fn default() -> Self {
        Self {
            profile: ProfileId::default(),
            version: ProfileId::default().canonical(),
        }
    }
}

/// Returns the target-filtered source used by read-only document queries.
///
/// Formatting remains target-independent and works on the full source,
/// including inactive branches.
pub(crate) fn document_source_for(source: &str, target: DocumentTarget) -> String {
    lang_frontend::conditional::preprocess(source, target.version()).source
}

/// Result of compiling one source snapshot.
#[derive(Clone, Debug, Default)]
pub struct CompileOutput {
    /// Diagnostics in source order.
    pub diagnostics: Vec<Diagnostic>,
    /// Complete in-memory data pack, present only when compilation succeeds.
    pub pack: Option<Pack>,
}

/// Optional behavior of the compile-session pipeline.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct CompileOptions {
    /// Whether to run the optional aggressive optimization pipeline before
    /// textual IR encoding or data-pack emission.
    ///
    /// The IR passes run first, followed by target-level backend optimization
    /// when emission completes. A session skips the pipeline when any source may
    /// invoke a function through a raw `function` command, and raw-containing
    /// functions keep their local writes and block boundaries. The default keeps
    /// the unoptimized IR and emitted pack unchanged.
    pub optimize: bool,
    /// The backend profile used for validation and emission.
    ///
    /// The default profile is Java Edition 1.20.1. Profiles that are not
    /// selectable are rejected by the CLI before compilation starts.
    pub profile: ProfileId,
    /// Exact backend version used for target-conditional compilation and
    /// recorded in textual IR.
    ///
    /// The version must be one of the selected profile's accepted version
    /// strings. When absent, the profile's canonical version is used. An
    /// invalid profile/version combination is reported before analysis.
    pub target_version: Option<&'static str>,
    /// Disable embedded and compiler-built-in standard-library APIs for source compilation.
    pub no_std: bool,
    /// Explicit positive maximum active call-frame depth, or `None` to use
    /// the recorded `.bslir` limit or the default of 64.
    pub max_recursion_depth: Option<u32>,
    /// Explicit positive maximum concurrent active spawned tasks, or `None` to
    /// use the recorded `.bslir` limit or the default of 64.
    pub max_concurrent_tasks: Option<u32>,
    /// Explicit positive maximum number of results produced by one `execute`
    /// matrix, or `None` to use the recorded `.bslir` limit or the default of
    /// 4096.
    pub max_matrix_expansion: Option<u32>,
}

fn effective_source_limits(options: CompileOptions) -> ir::Limits {
    let mut limits = ir::Limits::default();
    if let Some(depth) = options.max_recursion_depth.filter(|depth| *depth > 0) {
        limits.max_recursion_depth = depth;
    }
    if let Some(tasks) = options.max_concurrent_tasks.filter(|tasks| *tasks > 0) {
        limits.max_concurrent_tasks = tasks;
    }
    if let Some(expansion) = options
        .max_matrix_expansion
        .filter(|expansion| *expansion > 0)
    {
        limits.max_matrix_expansion = expansion;
    }
    limits
}

fn effective_recorded_limits(recorded: Option<ir::Limits>, options: CompileOptions) -> ir::Limits {
    let mut limits = recorded.unwrap_or_default();
    if let Some(depth) = options.max_recursion_depth.filter(|depth| *depth > 0) {
        limits.max_recursion_depth = depth;
    }
    if let Some(tasks) = options.max_concurrent_tasks.filter(|tasks| *tasks > 0) {
        limits.max_concurrent_tasks = tasks;
    }
    if let Some(expansion) = options
        .max_matrix_expansion
        .filter(|expansion| *expansion > 0)
    {
        limits.max_matrix_expansion = expansion;
    }
    limits
}

/// One named source snapshot.
#[derive(Clone, Debug)]
pub struct SourceFile {
    /// Display path used in diagnostics and machine output.
    pub path: String,
    /// Complete UTF-8 source text.
    pub source: String,
}

/// One diagnostic together with the source file it belongs to.
#[derive(Clone, Debug)]
pub struct SourceDiagnostic {
    /// Display path of the source file.
    pub path: String,
    /// The compiler diagnostic.
    pub diagnostic: Diagnostic,
}

/// Result of compiling one or more source snapshots into a single pack.
#[derive(Clone, Debug, Default)]
pub struct CompileFilesOutput {
    /// Diagnostics with their source file paths, in input order.
    pub diagnostics: Vec<SourceDiagnostic>,
    /// Complete pack, present only when every source compiled without errors.
    pub pack: Option<Pack>,
}

/// Result of compiling source snapshots only as far as textual IR.
#[derive(Clone, Debug, Default)]
pub struct CompileIrOutput {
    /// Diagnostics with their source file paths, in input order.
    pub diagnostics: Vec<SourceDiagnostic>,
    /// Complete textual IR, present only when every source compiled without errors.
    pub ir: Option<String>,
    /// Root namespace of the emitted IR, present with `ir`.
    pub namespace: Option<String>,
}

/// Returns the hook event names supported by the default backend profile.
#[must_use]
pub fn supported_hook_events() -> Vec<String> {
    supported_hook_events_for(ProfileId::default())
}

/// Returns the hook event names supported by one backend profile.
#[must_use]
pub fn supported_hook_events_for(profile: ProfileId) -> Vec<String> {
    lang_frontend::hook_capabilities_for_profile(profile)
        .event_names()
        .map(str::to_owned)
        .collect()
}

/// Returns the command wrapper names supported by the default backend profile.
#[must_use]
pub fn command_wrapper_names() -> Vec<String> {
    command_wrapper_names_for(ProfileId::default())
}

/// Returns the command wrapper names supported by one backend profile.
#[must_use]
pub fn command_wrapper_names_for(profile: ProfileId) -> Vec<String> {
    lang_frontend::commands::wrapper_names(&mc_profile::profile(profile).commands).collect()
}

/// Compiles a complete UTF-8 source snapshot without touching the filesystem.
#[must_use]
pub fn compile(source: &str) -> CompileOutput {
    compile_with_options(source, CompileOptions::default())
}

/// Compiles a complete UTF-8 source snapshot with explicit options.
#[must_use]
pub fn compile_with_options(source: &str, options: CompileOptions) -> CompileOutput {
    let output = compile_files_with_options(
        &[SourceFile {
            path: "<memory>".to_owned(),
            source: source.to_owned(),
        }],
        options,
    );
    CompileOutput {
        diagnostics: output
            .diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.diagnostic)
            .collect(),
        pack: output.pack,
    }
}

/// Compiles all source snapshots and merges their namespaces into one pack.
///
/// Every source snapshot must contain its own `namespace`, one `fn main()`,
/// and any number of uniquely named helper functions. Namespace collisions
/// across snapshots are rejected before backend emission.
#[must_use]
pub fn compile_files(files: &[SourceFile]) -> CompileFilesOutput {
    compile_files_with_options(files, CompileOptions::default())
}

/// Compiles all source snapshots with explicit options and merges their
/// namespaces into one pack.
#[must_use]
pub fn compile_files_with_options(
    files: &[SourceFile],
    options: CompileOptions,
) -> CompileFilesOutput {
    let target_version = match selected_target_version(options) {
        Ok(target_version) => target_version,
        Err(message) => {
            return CompileFilesOutput {
                diagnostics: invalid_target_diagnostics(files, &message),
                pack: None,
            };
        }
    };
    let (diagnostics, programs) = lower_source_files(files, options, target_version);
    let pack = if diagnostics.is_empty() {
        let optimize_emit = options.optimize && !programs.iter().any(ir::has_opaque_function_calls);
        Some(lang_backend::emit_many_with_options(
            &programs,
            lang_backend::EmitOptions {
                optimize: optimize_emit,
                profile: options.profile,
                limits: effective_source_limits(options),
            },
        ))
    } else {
        None
    };
    CompileFilesOutput { diagnostics, pack }
}

/// Compiles all source snapshots only as far as textual IR.
#[must_use]
pub fn compile_files_to_ir(files: &[SourceFile]) -> CompileIrOutput {
    compile_files_to_ir_with_options(files, CompileOptions::default())
}

/// Compiles all source snapshots only as far as textual IR with explicit
/// options. Version 3 IR records the selected exact backend target and
/// compile limits.
#[must_use]
pub fn compile_files_to_ir_with_options(
    files: &[SourceFile],
    options: CompileOptions,
) -> CompileIrOutput {
    let target_version = match selected_target_version(options) {
        Ok(target_version) => target_version,
        Err(message) => {
            return CompileIrOutput {
                diagnostics: invalid_target_diagnostics(files, &message),
                ir: None,
                namespace: None,
            };
        }
    };
    let (diagnostics, programs) = lower_source_files(files, options, target_version);
    if !diagnostics.is_empty() {
        return CompileIrOutput {
            diagnostics,
            ir: None,
            namespace: None,
        };
    }
    let namespace = programs.first().map(|program| program.namespace.clone());
    let ir_text =
        ir::bslir::encode_with_limits(&programs, target_version, effective_source_limits(options));
    CompileIrOutput {
        diagnostics,
        ir: Some(ir_text),
        namespace,
    }
}

/// Compiles a root source and included module sources into one pack.
///
/// The root source is the compilation entry. Included modules may declare
/// different namespaces; only the root may declare `main` or hooks. Standard
/// modules are loaded automatically unless [`CompileOptions::no_std`] is set.
#[must_use]
pub fn compile_source_modules(root: &SourceFile, includes: &[SourceFile]) -> CompileFilesOutput {
    compile_source_modules_with_options(root, includes, CompileOptions::default())
}

/// Compiles a root source and included module sources with explicit options.
///
/// The root source is the compilation entry. Included modules may declare
/// different namespaces; only the root may declare `main` or hooks. Standard
/// modules are loaded automatically unless [`CompileOptions::no_std`] is set.
#[must_use]
pub fn compile_source_modules_with_options(
    root: &SourceFile,
    includes: &[SourceFile],
    options: CompileOptions,
) -> CompileFilesOutput {
    let target_version = match selected_target_version(options) {
        Ok(target_version) => target_version,
        Err(message) => {
            return CompileFilesOutput {
                diagnostics: std::iter::once(root)
                    .chain(includes)
                    .map(|source| invalid_target_diagnostic(source, &message))
                    .collect(),
                pack: None,
            };
        }
    };
    let (diagnostics, programs) = lower_source_modules(root, includes, options, target_version);
    let pack = if has_source_errors(&diagnostics) {
        None
    } else {
        Some(lang_backend::emit_many_with_options(
            &programs,
            lang_backend::EmitOptions {
                optimize: options.optimize && !programs.iter().any(ir::has_opaque_function_calls),
                profile: options.profile,
                limits: effective_source_limits(options),
            },
        ))
    };
    CompileFilesOutput { diagnostics, pack }
}

/// Compiles a root source and included module sources only as far as textual IR.
#[must_use]
pub fn compile_source_modules_to_ir(root: &SourceFile, includes: &[SourceFile]) -> CompileIrOutput {
    compile_source_modules_to_ir_with_options(root, includes, CompileOptions::default())
}

/// Compiles a root source and included module sources to textual IR with options.
///
/// The emitted bundle contains one program per linked namespace. The root
/// namespace comes first with the only `main` and all hooks; included module
/// namespaces follow without entry functions.
#[must_use]
pub fn compile_source_modules_to_ir_with_options(
    root: &SourceFile,
    includes: &[SourceFile],
    options: CompileOptions,
) -> CompileIrOutput {
    let target_version = match selected_target_version(options) {
        Ok(target_version) => target_version,
        Err(message) => {
            return CompileIrOutput {
                diagnostics: std::iter::once(root)
                    .chain(includes)
                    .map(|source| invalid_target_diagnostic(source, &message))
                    .collect(),
                ir: None,
                namespace: None,
            };
        }
    };
    let (diagnostics, programs) = lower_source_modules(root, includes, options, target_version);
    let ir = if has_source_errors(&diagnostics) {
        None
    } else {
        Some(ir::bslir::encode_with_limits(
            &programs,
            target_version,
            effective_source_limits(options),
        ))
    };
    let namespace = if ir.is_some() {
        programs.first().map(|program| program.namespace.clone())
    } else {
        None
    };
    CompileIrOutput {
        diagnostics,
        ir,
        namespace,
    }
}

/// Compiles textual IR bundles into one pack with default options.
///
/// Version 2 and 3 bundles are compiled for the default 1.20.1 backend and
/// reject a different recorded target; version 1 bundles remain legacy
/// targetless input. Every input must contain a complete `.bslir` bundle.
/// Namespace collisions across programs are rejected before optimization and
/// emission.
#[must_use]
pub fn compile_ir_files(files: &[SourceFile]) -> CompileFilesOutput {
    compile_ir_files_with_options(files, CompileOptions::default())
}

/// Compiles textual IR bundles into one pack with explicit options.
///
/// A malformed bundle produces a `BSL2001` diagnostic with the byte offset in
/// the `.bslir` snapshot. Version 2 and 3 bundles must record the selected
/// exact backend version; a mismatch produces a `BSL2001` diagnostic at the
/// recorded target and no pack. Version 1 bundles are accepted as legacy
/// targetless input. Duplicate namespaces use `BSL3007`.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn compile_ir_files_with_options(
    files: &[SourceFile],
    options: CompileOptions,
) -> CompileFilesOutput {
    let selected_target = match selected_target_version(options) {
        Ok(target_version) => target_version,
        Err(message) => {
            return CompileFilesOutput {
                diagnostics: invalid_target_diagnostics(files, &message),
                pack: None,
            };
        }
    };
    let mut diagnostics = Vec::new();
    let mut programs: Vec<(String, ir::Program)> = Vec::new();
    let mut namespaces: BTreeMap<String, String> = BTreeMap::new();
    let mut recorded_limits: Option<ir::Limits> = None;
    for file in files {
        match ir::bslir::decode(&file.source) {
            Ok(document) => {
                if recorded_limits.is_none() {
                    recorded_limits = document.limits();
                }
                let programs_for_target = match document.into_programs_for_target(selected_target) {
                    Ok(programs) => programs,
                    Err(mismatch) => {
                        diagnostics.push(SourceDiagnostic {
                            path: file.path.clone(),
                            diagnostic: Diagnostic::error(
                                codes::SYNTAX,
                                "ir",
                                Span::point(mismatch.offset.min(file.source.len())),
                                format!(
                                    ".bslir target `{}` does not match selected backend `{selected_target}`",
                                    mismatch.recorded
                                ),
                            )
                            .with_note(format!(
                                "Pass `--backend {}` to select the recorded target, or regenerate the IR from source for `{selected_target}`.",
                                mismatch.recorded
                            )),
                        });
                        continue;
                    }
                };
                let effective_limits = effective_recorded_limits(recorded_limits, options);
                for program in programs_for_target {
                    if let Err(message) = ir::validate_matrix_expansion(
                        std::slice::from_ref(&program),
                        effective_limits.max_matrix_expansion,
                    ) {
                        diagnostics.push(SourceDiagnostic {
                            path: file.path.clone(),
                            diagnostic: Diagnostic::error(
                                codes::INVALID_ARGUMENT,
                                "ir",
                                Span::point(0),
                                message,
                            ),
                        });
                        continue;
                    }
                    if let Some(previous) = namespaces.get(&program.namespace) {
                        diagnostics.push(SourceDiagnostic {
                            path: file.path.clone(),
                            diagnostic: Diagnostic::error(
                                codes::DUPLICATE_NAMESPACE,
                                "name",
                                Span::point(0),
                                format!(
                                    "namespace `{}` is already declared by `{previous}`",
                                    program.namespace
                                ),
                            ),
                        });
                        continue;
                    }
                    namespaces.insert(program.namespace.clone(), file.path.clone());
                    programs.push((file.path.clone(), program));
                }
            }
            Err(error) => diagnostics.push(SourceDiagnostic {
                path: file.path.clone(),
                diagnostic: Diagnostic::error(
                    codes::SYNTAX,
                    "ir",
                    Span::point(error.offset.min(file.source.len())),
                    format!("invalid .bslir: {}", error.message),
                ),
            }),
        }
    }
    let programs = optimize_programs(programs, options, &mut diagnostics);
    let pack = if diagnostics.is_empty() {
        let optimize_emit = options.optimize && !programs.iter().any(ir::has_opaque_function_calls);
        Some(lang_backend::emit_many_with_options(
            &programs,
            lang_backend::EmitOptions {
                optimize: optimize_emit,
                profile: options.profile,
                limits: effective_recorded_limits(recorded_limits, options),
            },
        ))
    } else {
        None
    };
    CompileFilesOutput { diagnostics, pack }
}

#[allow(clippy::too_many_lines)]
fn lower_source_modules(
    root: &SourceFile,
    includes: &[SourceFile],
    options: CompileOptions,
    target_version: &'static str,
) -> (Vec<SourceDiagnostic>, Vec<ir::Program>) {
    let module_root = module_source(root);
    let module_includes: Vec<ModuleSource> = includes.iter().map(module_source).collect();
    let ModuleLink {
        linked,
        diagnostics: module_diagnostics,
    } = link_modules_with_std(
        target_version,
        &module_root,
        &module_includes,
        !options.no_std,
    );
    let mut diagnostics: Vec<SourceDiagnostic> = module_diagnostics
        .into_iter()
        .map(source_from_module_diagnostic)
        .collect();
    if has_source_errors(&diagnostics) {
        return (diagnostics, Vec::new());
    }
    let Some(linked) = linked else {
        diagnostics.push(internal_error(
            &root.path,
            "internal compiler error: module linking produced no program and no diagnostics",
        ));
        return (diagnostics, Vec::new());
    };
    let lang_frontend::AnalyzeOutput {
        analyzed,
        diagnostics: analyzer_diagnostics,
    } = lang_frontend::analyze_linked_with_std_and_limits(
        &linked.program,
        options.profile,
        linked.declaration_imports.clone(),
        !options.no_std,
        effective_source_limits(options).max_matrix_expansion,
    );
    for mut diagnostic in analyzer_diagnostics {
        apply_display_names(&mut diagnostic, &linked.display_names);
        let source_diagnostic = if let Some((source, span)) = linked.locate(diagnostic.span) {
            diagnostic.span = span;
            SourceDiagnostic {
                path: source.path.clone(),
                diagnostic,
            }
        } else {
            diagnostic.span = Span::point(0);
            SourceDiagnostic {
                path: root.path.clone(),
                diagnostic,
            }
        };
        diagnostics.push(source_diagnostic);
    }
    if has_source_errors(&diagnostics) {
        return (diagnostics, Vec::new());
    }
    let Some(analyzed) = analyzed else {
        diagnostics.push(internal_error(
            &root.path,
            "internal compiler error: linked frontend produced no program and no diagnostics",
        ));
        return (diagnostics, Vec::new());
    };

    let function_namespaces: BTreeMap<String, String> = analyzed
        .functions
        .iter()
        .map(|function| (function.name.clone(), function.namespace.clone()))
        .collect();
    let mut program = ir::lower(&analyzed);
    if let Err(error) = ir::inline_template_specializations(&mut program) {
        diagnostics.push(internal_error(
            &root.path,
            format!("internal template lowering failed: {error}"),
        ));
        return (diagnostics, Vec::new());
    }
    let mut programs = ir::split_namespaces(&program, &function_namespaces);
    ir::instantiate_std_functions(&mut programs);
    ir::prune_module_functions(&mut programs);
    if let Err(error) = ir::validate_bundle(&programs) {
        diagnostics.push(internal_error(
            &root.path,
            format!("internal IR validation failed: {error}"),
        ));
        return (diagnostics, Vec::new());
    }
    if options.optimize && !programs.iter().any(ir::has_opaque_function_calls) {
        programs = if programs.len() == 1 {
            programs.iter().map(ir::optimize).collect()
        } else {
            ir::optimize_bundle(&programs)
        };
        if let Err(error) = ir::validate_bundle(&programs) {
            diagnostics.push(internal_error(
                &root.path,
                format!("internal IR validation failed after optimization: {error}"),
            ));
            return (diagnostics, Vec::new());
        }
    }
    (diagnostics, programs)
}

fn lower_source_files(
    files: &[SourceFile],
    options: CompileOptions,
    target_version: &'static str,
) -> (Vec<SourceDiagnostic>, Vec<ir::Program>) {
    let mut diagnostics = Vec::new();
    let mut programs = Vec::with_capacity(files.len());
    let mut namespaces: BTreeMap<String, String> = BTreeMap::new();

    let max_matrix_expansion = effective_source_limits(options).max_matrix_expansion;
    for file in files {
        let frontend = lang_frontend::analyze_source_with_target_and_limits(
            &file.source,
            options.profile,
            target_version,
            max_matrix_expansion,
        );
        if !frontend.diagnostics.is_empty() {
            diagnostics.extend(frontend.diagnostics.into_iter().map(|diagnostic| {
                SourceDiagnostic {
                    path: file.path.clone(),
                    diagnostic,
                }
            }));
            continue;
        }
        let Some(analyzed) = frontend.analyzed else {
            diagnostics.push(SourceDiagnostic {
                path: file.path.clone(),
                diagnostic: Diagnostic::error(
                    "BSL9001",
                    "internal",
                    Span::point(0),
                    "internal compiler error: frontend produced no program and no diagnostics",
                ),
            });
            continue;
        };
        if let Some(previous) = namespaces.get(&analyzed.namespace) {
            diagnostics.push(SourceDiagnostic {
                path: file.path.clone(),
                diagnostic: Diagnostic::error(
                    codes::DUPLICATE_NAMESPACE,
                    "name",
                    Span::point(0),
                    format!(
                        "namespace `{}` is already declared by `{previous}`",
                        analyzed.namespace
                    ),
                ),
            });
            continue;
        }
        namespaces.insert(analyzed.namespace.clone(), file.path.clone());
        let mut program = ir::lower(&analyzed);
        if let Err(error) = ir::inline_template_specializations(&mut program) {
            diagnostics.push(SourceDiagnostic {
                path: file.path.clone(),
                diagnostic: Diagnostic::error(
                    "BSL9001",
                    "internal",
                    Span::point(0),
                    format!("internal template lowering failed: {error}"),
                ),
            });
            continue;
        }
        if let Err(error) = program.validate() {
            diagnostics.push(SourceDiagnostic {
                path: file.path.clone(),
                diagnostic: Diagnostic::error(
                    "BSL9001",
                    "internal",
                    Span::point(0),
                    format!("internal IR validation failed: {error}"),
                ),
            });
            continue;
        }
        programs.push((file.path.clone(), program));
    }
    let programs = optimize_programs(programs, options, &mut diagnostics);
    (diagnostics, programs)
}

fn selected_target_version(options: CompileOptions) -> Result<&'static str, String> {
    let target_version = options
        .target_version
        .unwrap_or_else(|| options.profile.canonical());
    if !mc_profile::profile(options.profile).supports_version(target_version) {
        return Err(format!(
            "target version `{target_version}` does not belong to backend profile `{:?}`",
            options.profile
        ));
    }
    Ok(target_version)
}

fn invalid_target_diagnostics(files: &[SourceFile], message: &str) -> Vec<SourceDiagnostic> {
    files
        .iter()
        .map(|file| invalid_target_diagnostic(file, message))
        .collect()
}

fn invalid_target_diagnostic(file: &SourceFile, message: &str) -> SourceDiagnostic {
    SourceDiagnostic {
        path: file.path.clone(),
        diagnostic: Diagnostic::error(
            "BSL9001",
            "internal",
            Span::point(0),
            format!("internal compiler error: {message}"),
        ),
    }
}

fn module_source(file: &SourceFile) -> ModuleSource {
    ModuleSource {
        path: file.path.clone(),
        source: file.source.clone(),
    }
}

fn source_from_module_diagnostic(item: ModuleDiagnostic) -> SourceDiagnostic {
    SourceDiagnostic {
        path: item.path,
        diagnostic: item.diagnostic,
    }
}

fn has_source_errors(diagnostics: &[SourceDiagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|item| item.diagnostic.severity == Severity::Error)
}

fn internal_error(path: &str, message: impl Into<String>) -> SourceDiagnostic {
    SourceDiagnostic {
        path: path.to_owned(),
        diagnostic: Diagnostic::error("BSL9001", "internal", Span::point(0), message),
    }
}

fn apply_display_names(diagnostic: &mut Diagnostic, display_names: &BTreeMap<String, String>) {
    let mut names: Vec<_> = display_names.iter().collect();
    names.sort_by_key(|entry| std::cmp::Reverse(entry.0.len()));
    for (internal, source) in names {
        diagnostic.message = diagnostic.message.replace(internal, source);
        for note in &mut diagnostic.notes {
            *note = note.replace(internal, source);
        }
    }
}

fn optimize_programs(
    programs: Vec<(String, ir::Program)>,
    options: CompileOptions,
    diagnostics: &mut Vec<SourceDiagnostic>,
) -> Vec<ir::Program> {
    let optimize = options.optimize
        && diagnostics.is_empty()
        && !programs
            .iter()
            .any(|(_, program)| ir::has_opaque_function_calls(program));
    if !optimize {
        return programs.into_iter().map(|(_, program)| program).collect();
    }
    let path = programs
        .first()
        .map_or_else(|| "<memory>".to_owned(), |(path, _)| path.clone());
    let optimized_programs: Vec<ir::Program> =
        programs.into_iter().map(|(_, program)| program).collect();
    let independent_programs = optimized_programs.len() == 1
        || optimized_programs.iter().all(|program| {
            program
                .functions
                .iter()
                .any(|function| function.name == "main")
        });
    let optimized = if independent_programs {
        optimized_programs.iter().map(ir::optimize).collect()
    } else {
        ir::optimize_bundle(&optimized_programs)
    };
    if let Err(error) = ir::validate_bundle(&optimized) {
        diagnostics.push(SourceDiagnostic {
            path,
            diagnostic: Diagnostic::error(
                "BSL9001",
                "internal",
                Span::point(0),
                format!("internal IR validation failed after optimization: {error}"),
            ),
        });
        Vec::new()
    } else {
        optimized
    }
}

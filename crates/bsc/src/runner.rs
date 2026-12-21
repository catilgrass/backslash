//! File-system and session orchestration for one check or build invocation.

use bsc_analyzer::{
    CompileOptions, SourceDiagnostic, SourceFile, compile_ir_files_with_options,
    compile_source_modules_to_ir_with_options, compile_source_modules_with_options,
};
use bsc_config::{BackslashConfig, load as load_backslash_config};
use lang_frontend::{Diagnostic, Severity};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::exit_codes::{COMPILE_ERROR, HOST_ERROR, SUCCESS};
use crate::publish::{publish_ir_file, publish_pack};
use crate::report::{BuildInfo, RunReport, diagnostic_json, summary_json};
use crate::setups;

struct Input {
    path: String,
    source: String,
}

/// Options for one build-like invocation.
#[derive(Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct BuildOptions<'a> {
    /// Explicit source path, or `None` to discover the build source.
    pub source: Option<&'a str>,
    /// Logical filename used when the source is `-`.
    pub stdin_filename: Option<&'a str>,
    /// Explicit output directory.
    pub output: Option<&'a str>,
    /// Include files selected on the command line.
    pub includes: &'a [String],
    /// Whether embedded and built-in standard-library APIs are disabled.
    pub no_std: bool,
    /// Save directory or `level.dat` path to install into.
    pub level: Option<&'a str>,
    /// Explicit backend version selected on the command line, if any.
    pub backend: Option<&'a str>,
    /// Explicit maximum call-frame depth selected on the command line, if any.
    pub max_recursion_depth: Option<&'a str>,
    /// Explicit maximum concurrent active spawned tasks selected on the command
    /// line, if any.
    pub max_concurrent_tasks: Option<&'a str>,
    /// Explicit maximum matrix expansion selected on the command line, if any.
    pub max_matrix_expansion: Option<&'a str>,
    /// Whether to run the optional aggressive optimization pipeline.
    pub optimize: bool,
    /// Whether to emit textual IR instead of a data pack.
    pub emit_ir: bool,
    /// Whether to emit JSON Lines.
    pub json_output: bool,
    /// Directory used for relative paths and default output.
    pub current_dir: &'a Path,
}

/// Options for one check invocation.
#[derive(Clone, Copy)]
#[allow(clippy::struct_excessive_bools)]
pub struct CheckOptions<'a> {
    /// Whether to emit JSON Lines.
    pub json_output: bool,
    /// Explicit backend version selected on the command line, if any.
    pub backend: Option<&'a str>,
    /// Explicit maximum call-frame depth selected on the command line, if any.
    pub max_recursion_depth: Option<&'a str>,
    /// Explicit maximum concurrent active spawned tasks selected on the command
    /// line, if any.
    pub max_concurrent_tasks: Option<&'a str>,
    /// Explicit maximum matrix expansion selected on the command line, if any.
    pub max_matrix_expansion: Option<&'a str>,
    /// Whether to run the optional aggressive optimization pipeline.
    pub optimize: bool,
    /// Whether to request textual IR output, which check rejects.
    pub emit_ir: bool,
    /// Additional BSL module files selected on the command line.
    pub includes: &'a [String],
    /// Whether embedded and built-in standard-library APIs are disabled.
    pub no_std: bool,
    /// Directory used for relative include paths.
    pub current_dir: &'a Path,
}

struct ResolvedBuild {
    source: String,
    stdin_filename: Option<String>,
    output: Option<String>,
    includes: Vec<String>,
    level: Option<String>,
}

/// Runs `check` against one source argument and produces its final report.
#[allow(clippy::too_many_lines)]
pub fn run_check(
    source_argument: &str,
    stdin_filename: Option<&str>,
    options: CheckOptions<'_>,
) -> RunReport {
    let CheckOptions {
        json_output,
        backend,
        max_recursion_depth,
        max_concurrent_tasks,
        max_matrix_expansion,
        optimize,
        emit_ir,
        includes,
        no_std,
        current_dir,
    } = options;
    let max_recursion_depth =
        match parse_positive_limit("--max-recursion-depth", max_recursion_depth) {
            Ok(depth) => depth,
            Err(message) => return usage_error("check", &message),
        };
    let max_concurrent_tasks =
        match parse_positive_limit("--max-concurrent-tasks", max_concurrent_tasks) {
            Ok(tasks) => tasks,
            Err(message) => return usage_error("check", &message),
        };
    let max_matrix_expansion =
        match parse_positive_limit("--max-matrix-expansion", max_matrix_expansion) {
            Ok(expansion) => expansion,
            Err(message) => return usage_error("check", &message),
        };
    let selected_backend = backend.unwrap_or(setups::DEFAULT_BACKEND);
    let selection = match setups::validate_backend_value(selected_backend) {
        Ok(selection) => selection,
        Err(message) => return usage_error("check", &message),
    };
    let profile = selection.profile;
    if emit_ir {
        return usage_error(
            "check",
            "`--emit-ir` is only valid with direct compilation or `bsc build`",
        );
    }
    log_selected_backend(profile, selected_backend);
    log::trace!("check source argument `{source_argument}`");
    let input = match validate_and_read(source_argument, stdin_filename) {
        Ok(input) => input,
        Err(message) => return RunReport::host_error(message),
    };
    let ir_input = is_ir_path(&input.path);
    if ir_input && !includes.is_empty() {
        return usage_error(
            "check",
            "`--include` cannot be combined with `.bslir` input; a `.bslir` bundle already contains all programs",
        );
    }
    if ir_input && no_std {
        return usage_error(
            "check",
            "`--no-std` cannot be combined with `.bslir` input; a `.bslir` bundle already contains all programs",
        );
    }
    log::info!("checking `{}`", input.path);
    let source_path = input.path.clone();
    let files = if ir_input {
        vec![SourceFile {
            path: input.path,
            source: input.source,
        }]
    } else {
        match read_sources(input, includes, current_dir) {
            Ok(files) => files,
            Err(message) => return RunReport::host_error(message),
        }
    };
    let compile_options = CompileOptions {
        optimize,
        profile,
        target_version: Some(selection.version),
        no_std,
        max_recursion_depth,
        max_concurrent_tasks,
        max_matrix_expansion,
    };
    log::debug!("optimization enabled: {}", compile_options.optimize);
    let output = if ir_input {
        compile_ir_files_with_options(&files, compile_options)
    } else {
        let Some((root, module_includes)) = files.split_first() else {
            return RunReport::host_error("internal compiler error: check produced no source");
        };
        compile_source_modules_with_options(root, module_includes, compile_options)
    };
    let mut report = RunReport::default();
    push_diagnostics(&mut report, &output.diagnostics, &files, json_output);
    let ok = !any_error(&output.diagnostics);
    if json_output {
        let diagnostics = diagnostics_for_summary(&output.diagnostics);
        report
            .stdout
            .push(summary_json("check", ok, &diagnostics, None).to_string());
    } else if ok {
        report
            .stdout
            .push(format!("Checked {source_path}: no errors"));
    }
    report.exit_code = if ok { SUCCESS } else { COMPILE_ERROR };
    report
}

/// Runs `build` with defaults, `backslash.json`, and optional save installation.
pub fn run_build(options: BuildOptions<'_>) -> RunReport {
    run_build_like(&options, true, "build")
}

/// Runs the hidden direct-file compile command.
pub fn run_compile(options: BuildOptions<'_>) -> RunReport {
    if options.source.is_none_or(str::is_empty) {
        return usage_error("__compile", "missing source path");
    }
    run_build_like(&options, false, "__compile")
}

#[allow(clippy::too_many_lines)]
fn run_build_like(options: &BuildOptions<'_>, read_config: bool, command: &str) -> RunReport {
    let config = if read_config {
        match load_config(options.current_dir) {
            Ok(config) => config,
            Err(message) => return RunReport::host_error(message),
        }
    } else {
        BackslashConfig::default()
    };
    let cli_depth = match parse_positive_limit("--max-recursion-depth", options.max_recursion_depth)
    {
        Ok(depth) => depth,
        Err(message) => return usage_error(command, &message),
    };
    let max_recursion_depth = cli_depth.or(config.max_recursion_depth);
    let cli_tasks =
        match parse_positive_limit("--max-concurrent-tasks", options.max_concurrent_tasks) {
            Ok(tasks) => tasks,
            Err(message) => return usage_error(command, &message),
        };
    let max_concurrent_tasks = cli_tasks.or(config.max_concurrent_tasks);
    let cli_expansion =
        match parse_positive_limit("--max-matrix-expansion", options.max_matrix_expansion) {
            Ok(expansion) => expansion,
            Err(message) => return usage_error(command, &message),
        };
    let max_matrix_expansion = cli_expansion.or(config.max_matrix_expansion);
    let selected_backend = selected_backend_value(&config, options.backend);
    let selection = match validate_backend(&config, options.backend) {
        Ok(selection) => selection,
        Err(message) => return usage_error(command, &message),
    };
    let profile = selection.profile;
    let resolved = match resolve_build(options, &config) {
        Ok(resolved) => resolved,
        Err(message) => return usage_error(command, &message),
    };
    let source_path = if resolved.source == "-" {
        resolved.stdin_filename.as_deref().unwrap_or("")
    } else {
        resolved.source.as_str()
    };
    let ir_input = is_ir_path(source_path);
    if options.emit_ir && ir_input {
        return usage_error(
            command,
            "`--emit-ir` requires a `.bsl` source; `.bslir` input already contains IR",
        );
    }
    if ir_input && !resolved.includes.is_empty() {
        return usage_error(
            command,
            "`--include` cannot be combined with `.bslir` input; a `.bslir` bundle already contains all programs",
        );
    }
    if ir_input && options.no_std {
        return usage_error(
            command,
            "`--no-std` cannot be combined with `.bslir` input; a `.bslir` bundle already contains all programs",
        );
    }
    if options.emit_ir && resolved.level.is_some() {
        return usage_error(command, "`--level` cannot be combined with `--emit-ir`");
    }
    log_selected_backend(profile, selected_backend);
    log::debug!(
        "build source `{}`, output `{}`, {} include(s)",
        resolved.source,
        resolved.output.as_deref().unwrap_or("<default>"),
        resolved.includes.len()
    );
    if resolved.includes.is_empty() {
        log::trace!("no include files were requested");
    }
    let input = match validate_and_read(&resolved.source, resolved.stdin_filename.as_deref()) {
        Ok(input) => input,
        Err(message) => return RunReport::host_error(message),
    };
    let files = match read_sources(input, &resolved.includes, options.current_dir) {
        Ok(files) => files,
        Err(message) => return RunReport::host_error(message),
    };
    log::info!(
        "compiling `{}` with {} source file(s)",
        files[0].path,
        files.len()
    );
    if let Some(level) = &resolved.level {
        log::debug!("requested level installation at `{level}`");
    }
    let compile_options = CompileOptions {
        optimize: options.optimize,
        profile,
        target_version: Some(selection.version),
        no_std: options.no_std,
        max_recursion_depth,
        max_concurrent_tasks,
        max_matrix_expansion,
    };
    log::debug!("optimization enabled: {}", compile_options.optimize);
    if options.emit_ir {
        return finish_ir_output(options, &resolved, &files[0].path, &files, compile_options);
    }
    let output = if ir_input {
        compile_ir_files_with_options(&files, compile_options)
    } else {
        let Some((root, module_includes)) = files.split_first() else {
            return RunReport::host_error("internal compiler error: build produced no source");
        };
        compile_source_modules_with_options(root, module_includes, compile_options)
    };
    let mut report = RunReport::default();
    push_diagnostics(
        &mut report,
        &output.diagnostics,
        &files,
        options.json_output,
    );
    let diagnostics = diagnostics_for_summary(&output.diagnostics);
    if any_error(&output.diagnostics) || output.pack.is_none() {
        if options.json_output {
            report
                .stdout
                .push(summary_json("build", false, &diagnostics, None).to_string());
        }
        report.exit_code = COMPILE_ERROR;
        return report;
    }
    let Some(pack) = output.pack else {
        return RunReport::host_error("internal compiler error: no pack was produced");
    };
    finish_build(options, &resolved, &pack, &diagnostics, report)
}

fn finish_ir_output(
    options: &BuildOptions<'_>,
    resolved: &ResolvedBuild,
    source_path: &str,
    files: &[SourceFile],
    compile_options: CompileOptions,
) -> RunReport {
    let Some((root, module_includes)) = files.split_first() else {
        return RunReport::host_error("internal compiler error: IR build produced no source");
    };
    let output = compile_source_modules_to_ir_with_options(root, module_includes, compile_options);
    let mut report = RunReport::default();
    push_diagnostics(&mut report, &output.diagnostics, files, options.json_output);
    let diagnostics = diagnostics_for_summary(&output.diagnostics);
    if any_error(&output.diagnostics) || output.ir.is_none() {
        if options.json_output {
            report
                .stdout
                .push(summary_json("build", false, &diagnostics, None).to_string());
        }
        report.exit_code = COMPILE_ERROR;
        return report;
    }
    let Some(ir) = output.ir else {
        return RunReport::host_error("internal compiler error: no IR was produced");
    };
    let Some(namespace) = output.namespace else {
        return RunReport::host_error("internal compiler error: IR has no root namespace");
    };
    let target = resolved.output.as_deref().map_or_else(
        || options.current_dir.join("dist").join(&namespace),
        |output| resolve_path(options.current_dir, output),
    );
    let file_name = ir_output_name(source_path, &namespace);
    let output_file = match publish_ir_file(&target, &file_name, &ir) {
        Ok(path) => path,
        Err(message) => return RunReport::host_error(message),
    };
    let output_root = match output_file.parent() {
        Some(parent) => parent.to_path_buf(),
        None => {
            return RunReport::host_error(format!(
                "internal compiler error: output file `{}` has no parent directory",
                output_file.display()
            ));
        }
    };
    log::info!(
        "emitted textual IR for `{namespace}` at {}",
        output_file.display()
    );
    let info = BuildInfo {
        output_root: output_root.to_string_lossy().into_owned(),
        artifacts: vec![file_name],
        entry: None,
    };
    if options.json_output {
        report
            .stdout
            .push(summary_json("build", true, &diagnostics, Some(&info)).to_string());
    } else {
        report.stdout.push(format!(
            "Emitted textual IR for `{namespace}` at {}",
            output_file.display()
        ));
    }
    report.exit_code = SUCCESS;
    report
}

fn finish_build(
    options: &BuildOptions<'_>,
    resolved: &ResolvedBuild,
    pack: &bsc_analyzer::Pack,
    diagnostics: &[Diagnostic],
    mut report: RunReport,
) -> RunReport {
    let target = resolved.output.as_deref().map_or_else(
        || options.current_dir.join("dist").join(&pack.namespace),
        |output| resolve_path(options.current_dir, output),
    );
    let output_root = match publish_pack(&target, pack) {
        Ok(path) => path,
        Err(message) => return RunReport::host_error(message),
    };
    log::info!(
        "built data pack `{}` at {}",
        pack.namespace,
        output_root.display()
    );

    let installed = match &resolved.level {
        Some(level) => match install_into_level(level, options.current_dir, pack) {
            Ok(path) => Some(path),
            Err(message) => return RunReport::host_error(message),
        },
        None => None,
    };

    let info = BuildInfo {
        output_root: output_root.to_string_lossy().into_owned(),
        artifacts: pack
            .files
            .iter()
            .map(|artifact| artifact.path.clone())
            .collect(),
        entry: Some(pack.entry.clone()),
    };
    if options.json_output {
        report
            .stdout
            .push(summary_json("build", true, diagnostics, Some(&info)).to_string());
    } else {
        report.stdout.push(format!(
            "Built data pack for `{}` at {}",
            pack.namespace,
            output_root.display()
        ));
        if let Some(installed) = &installed {
            report
                .stdout
                .push(format!("Installed data pack into {}", installed.display()));
        }
    }
    report.exit_code = SUCCESS;
    report
}

fn validate_backend(
    config: &BackslashConfig,
    explicit_backend: Option<&str>,
) -> Result<setups::BackendSelection, String> {
    setups::validate_backend_value(selected_backend_value(config, explicit_backend))
}

fn load_config(current_dir: &Path) -> Result<BackslashConfig, String> {
    let path = current_dir.join("backslash.json");
    let existed = path.exists();
    let config = load_backslash_config(current_dir)?;
    if existed {
        log::debug!("loaded build options from `{}`", path.display());
    }
    Ok(config)
}

fn selected_backend_value<'a>(
    config: &'a BackslashConfig,
    explicit_backend: Option<&'a str>,
) -> &'a str {
    explicit_backend
        .or(config.backend.as_deref())
        .unwrap_or(setups::DEFAULT_BACKEND)
}

fn log_selected_backend(profile: mc_profile::ProfileId, selected: &str) {
    log::debug!("backend `{selected}` selected");
    if mc_profile::profile(profile).status == mc_profile::ProfileStatus::Preview {
        log::warn!("backend `{selected}` is preview output; server verification is incomplete");
    }
}

fn resolve_build(
    options: &BuildOptions<'_>,
    config: &BackslashConfig,
) -> Result<ResolvedBuild, String> {
    let source = options
        .source
        .filter(|source| !source.is_empty())
        .map(str::to_owned)
        .or_else(|| config.source.clone().filter(|source| !source.is_empty()))
        .or_else(|| discover_source(options.current_dir))
        .ok_or_else(|| {
            "no source specified and neither `src/main.bsl` nor `src/lib.bsl` exists".to_owned()
        })?;
    let stdin_filename = options.stdin_filename.map(str::to_owned);
    if source != "-" && stdin_filename.is_some() {
        return Err("`--stdin-filename` is only valid with source `-`".to_owned());
    }
    if source == "-" && stdin_filename.is_none() {
        return Err("`--stdin-filename` is required when reading from stdin".to_owned());
    }
    let includes = if options.includes.is_empty() {
        config.includes.clone()
    } else {
        options.includes.to_vec()
    };
    let output = options
        .output
        .filter(|output| !output.is_empty())
        .map(str::to_owned)
        .or_else(|| config.output.clone().filter(|output| !output.is_empty()));
    let level = options
        .level
        .filter(|level| !level.is_empty())
        .map(str::to_owned)
        .or_else(|| config.level.clone().filter(|level| !level.is_empty()));
    Ok(ResolvedBuild {
        source,
        stdin_filename,
        output,
        includes,
        level,
    })
}

fn discover_source(current_dir: &Path) -> Option<String> {
    ["src/main.bsl", "src/lib.bsl"]
        .into_iter()
        .find(|candidate| current_dir.join(candidate).is_file())
        .map(str::to_owned)
}

fn read_sources(
    input: Input,
    includes: &[String],
    current_dir: &Path,
) -> Result<Vec<SourceFile>, String> {
    let mut files = vec![SourceFile {
        path: input.path,
        source: input.source,
    }];
    for include in includes {
        let path = resolve_path(current_dir, include);
        log::debug!("including `{include}` from `{}`", path.display());
        log::trace!("include path resolved to `{}`", path.display());
        let source = read_utf8(&path, include)?;
        files.push(SourceFile {
            path: include.clone(),
            source,
        });
    }
    Ok(files)
}

fn validate_and_read(source_argument: &str, stdin_filename: Option<&str>) -> Result<Input, String> {
    if source_argument.is_empty() {
        return Err("missing source path (use `-` for stdin)".to_owned());
    }
    if source_argument == "-" && stdin_filename.is_none() {
        return Err("`--stdin-filename` is required when reading from stdin".to_owned());
    }
    if source_argument != "-" && stdin_filename.is_some() {
        return Err("`--stdin-filename` is only valid with source `-`".to_owned());
    }
    if source_argument == "-" {
        let mut bytes = Vec::new();
        io::stdin()
            .read_to_end(&mut bytes)
            .map_err(|error| format!("failed to read standard input: {error}"))?;
        let source = String::from_utf8(bytes)
            .map_err(|error| format!("standard input is not valid UTF-8: {error}"))?;
        let path = stdin_filename.unwrap_or("<stdin>").to_owned();
        Ok(Input { path, source })
    } else {
        let path = Path::new(source_argument);
        let source = read_utf8(path, source_argument)?;
        Ok(Input {
            path: source_argument.to_owned(),
            source,
        })
    }
}

fn read_utf8(path: &Path, display: &str) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|error| format!("failed to read `{display}`: {error}"))?;
    String::from_utf8(bytes).map_err(|error| format!("`{display}` is not valid UTF-8: {error}"))
}

fn resolve_path(current_dir: &Path, path: &str) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        current_dir.join(path)
    }
}

fn is_ir_path(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("bslir"))
}

fn ir_output_name(source_path: &str, namespace: &str) -> String {
    let stem = Path::new(source_path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or(namespace);
    format!("{stem}.bslir")
}

fn install_into_level(
    level: &str,
    current_dir: &Path,
    pack: &bsc_analyzer::Pack,
) -> Result<PathBuf, String> {
    let path = resolve_path(current_dir, level);
    let save = if path.is_file() {
        if !path
            .file_name()
            .and_then(std::ffi::OsStr::to_str)
            .is_some_and(|name| name.eq_ignore_ascii_case("level.dat"))
        {
            return Err(format!("`{}` is not a level.dat file", path.display()));
        }
        path.parent()
            .ok_or_else(|| format!("`{}` has no parent directory", path.display()))?
            .to_path_buf()
    } else if path.is_dir() {
        if !path.join("level.dat").is_file() {
            return Err(format!(
                "`{}` is not a saved world: level.dat is missing",
                path.display()
            ));
        }
        path
    } else {
        return Err(format!("world path `{}` does not exist", path.display()));
    };
    let target = save.join("datapacks").join(&pack.namespace);
    let installed = publish_pack(&target, pack)
        .map_err(|error| format!("cannot install into the level: {error}"))?;
    log::info!("installed data pack into {}", installed.display());
    Ok(installed)
}

fn parse_positive_limit(option: &str, value: Option<&str>) -> Result<Option<u32>, String> {
    let Some(raw) = value else {
        return Ok(None);
    };
    let parsed = raw.parse::<u32>().ok().filter(|value| *value > 0);
    parsed.map_or_else(
        || {
            Err(format!(
                "`{option}` expects a positive integer, found `{raw}`"
            ))
        },
        |value| Ok(Some(value)),
    )
}

fn any_error(diagnostics: &[SourceDiagnostic]) -> bool {
    diagnostics
        .iter()
        .any(|diagnostic| diagnostic.diagnostic.severity == Severity::Error)
}

fn diagnostics_for_summary(diagnostics: &[SourceDiagnostic]) -> Vec<Diagnostic> {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.diagnostic.clone())
        .collect()
}

fn push_diagnostics(
    report: &mut RunReport,
    diagnostics: &[SourceDiagnostic],
    files: &[SourceFile],
    json_output: bool,
) {
    if json_output {
        for diagnostic in diagnostics {
            report
                .stdout
                .push(diagnostic_json(&diagnostic.diagnostic, &diagnostic.path).to_string());
        }
        return;
    }
    let sources: BTreeMap<&str, &str> = files
        .iter()
        .map(|file| (file.path.as_str(), file.source.as_str()))
        .collect();
    for diagnostic in diagnostics {
        let source = sources.get(diagnostic.path.as_str()).copied().unwrap_or("");
        report.stderr.push(crate::diagnostics::render(
            &diagnostic.diagnostic,
            &diagnostic.path,
            source,
            crate::usage::color_enabled(),
        ));
    }
}

/// Reports an argument error with a short pointer to the command help.
#[must_use]
pub fn usage_error(command: &str, message: &str) -> RunReport {
    RunReport {
        exit_code: HOST_ERROR,
        stdout: Vec::new(),
        stderr: vec![
            format!("error: {message}"),
            format!("Run `bsc {command} --help` for usage."),
        ],
    }
}

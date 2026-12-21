//! Program-wide argument setups shared by every command.

use mingling::{
    Grouped, ProgramCollect, Wrap,
    picker::{PickerArg, PickerHelper, value::Flag},
    setup::ProgramSetup,
};
use std::io::Write as _;

/// The default Minecraft backend version.
pub const DEFAULT_BACKEND: &str = mc_profile::DEFAULT_PROFILE.canonical();

/// Global argument selecting the Minecraft backend version.
const ARG_BACKEND: PickerArg<'static, String> = PickerArg::new(&["backend"], None, false);
/// Global option selecting the maximum runtime call-frame depth.
const ARG_MAX_RECURSION_DEPTH: PickerArg<'static, String> =
    PickerArg::new(&["max-recursion-depth"], None, false);
/// Global option selecting the maximum compile-time execute-matrix expansion.
const ARG_MAX_MATRIX_EXPANSION: PickerArg<'static, String> =
    PickerArg::new(&["max-matrix-expansion"], None, false);
/// Global flag that silences the runtime logger.
const ARG_NO_LOG: PickerArg<'static, Flag> = PickerArg::new(&["no-log"], None, false);
/// Global flag that raises logging to debug and trace records.
const ARG_VERBOSE: PickerArg<'static, Flag> = PickerArg::new(&["verbose"], Some('v'), false);
/// Global flag that disables embedded and built-in standard-library APIs.
const ARG_NO_STD: PickerArg<'static, Flag> = PickerArg::new(&["no-std"], None, false);
/// Global flag that enables the optional aggressive optimization pipeline.
const ARG_OPTIMIZE: PickerArg<'static, Flag> = PickerArg::new(&["optimize"], Some('O'), false);
/// Global flag that selects textual IR output instead of a data pack.
const ARG_EMIT_IR: PickerArg<'static, Flag> = PickerArg::new(&["emit-ir"], None, false);

/// A validated command-line backend selection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BackendSelection {
    /// Selected backend profile.
    pub profile: mc_profile::ProfileId,
    /// Exact accepted backend version string.
    pub version: &'static str,
}

/// Explicit backend selection captured from the command line.
#[derive(Clone, Debug, Default, Eq, PartialEq, Grouped, Wrap)]
pub struct ResSelectedBackend(Option<String>);

impl ResSelectedBackend {
    /// Returns the backend version explicitly selected on the command line.
    #[must_use]
    pub fn explicit(&self) -> Option<&str> {
        self.0.as_deref()
    }
}

/// Explicit maximum runtime recursion depth captured from the command line.
#[derive(Clone, Debug, Default, Eq, PartialEq, Grouped, Wrap)]
pub struct ResMaxRecursionDepth(Option<String>);

impl ResMaxRecursionDepth {
    /// Returns the raw depth value explicitly selected on the command line.
    #[must_use]
    pub fn explicit(&self) -> Option<&str> {
        self.0.as_deref()
    }
}

/// Explicit maximum execute-matrix expansion captured from the command line.
#[derive(Clone, Debug, Default, Eq, PartialEq, Grouped, Wrap)]
pub struct ResMaxMatrixExpansion(Option<String>);

impl ResMaxMatrixExpansion {
    /// Returns the raw expansion value explicitly selected on the command line.
    #[must_use]
    pub fn explicit(&self) -> Option<&str> {
        self.0.as_deref()
    }
}

/// Whether standard-library sources and built-ins were disabled.
#[derive(Clone, Debug, Default, Eq, PartialEq, Grouped, Wrap)]
pub struct ResNoStdEnabled(bool);

impl ResNoStdEnabled {
    /// Returns whether `--no-std` was requested.
    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.0
    }
}

/// Whether optional aggressive optimization was requested.
#[derive(Clone, Debug, Default, Eq, PartialEq, Grouped, Wrap)]
pub struct ResOptimizeEnabled(bool);

impl ResOptimizeEnabled {
    /// Returns whether `--optimize` or `-O` was requested.
    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.0
    }
}

/// Whether textual IR output was requested.
#[derive(Clone, Debug, Default, Eq, PartialEq, Grouped, Wrap)]
pub struct ResEmitIrEnabled(bool);

impl ResEmitIrEnabled {
    /// Returns whether `--emit-ir` was requested.
    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.0
    }
}

/// Selects `--backend` before command dispatch and stores it as a resource.
///
/// The value is validated by each compile runner so an unsupported version
/// becomes a normal usage error instead of failing during program setup.
pub struct BackendChooseSetup;

impl<ThisProgram> ProgramSetup<ThisProgram> for BackendChooseSetup
where
    ThisProgram: ProgramCollect<Enum = ThisProgram>,
{
    fn setup(self, program: &mut mingling::Program<ThisProgram>) {
        let backend = program.pick_argument(&ARG_BACKEND);
        program.with_resource(ResSelectedBackend(backend));
    }
}

/// Selects `--max-recursion-depth` before command dispatch.
pub struct MaxRecursionDepthSetup;

impl<ThisProgram> ProgramSetup<ThisProgram> for MaxRecursionDepthSetup
where
    ThisProgram: ProgramCollect<Enum = ThisProgram>,
{
    fn setup(self, program: &mut mingling::Program<ThisProgram>) {
        let depth = program.pick_argument(&ARG_MAX_RECURSION_DEPTH);
        program.with_resource(ResMaxRecursionDepth(depth));
    }
}

/// Resolves one backend version string to a selectable profile and exact version.
///
/// # Errors
///
/// Returns a human-readable message when the backend is unknown or planned.
pub fn validate_backend_value(selected: &str) -> Result<BackendSelection, String> {
    let profile = mc_profile::resolve_target(selected).map_err(|error| error.to_string())?;
    let version = mc_profile::matched_version(selected)
        .ok_or_else(|| format!("backend `{selected}` is not a registered version"))?;
    Ok(BackendSelection { profile, version })
}

/// Selects `--max-matrix-expansion` before command dispatch.
pub struct MaxMatrixExpansionSetup;

impl<ThisProgram> ProgramSetup<ThisProgram> for MaxMatrixExpansionSetup
where
    ThisProgram: ProgramCollect<Enum = ThisProgram>,
{
    fn setup(self, program: &mut mingling::Program<ThisProgram>) {
        let expansion = program.pick_argument(&ARG_MAX_MATRIX_EXPANSION);
        program.with_resource(ResMaxMatrixExpansion(expansion));
    }
}

/// Selects `--no-std` before command dispatch.
pub struct NoStdSetup;

impl<ThisProgram> ProgramSetup<ThisProgram> for NoStdSetup
where
    ThisProgram: ProgramCollect<Enum = ThisProgram>,
{
    fn setup(self, program: &mut mingling::Program<ThisProgram>) {
        let no_std = matches!(program.pick_argument(&ARG_NO_STD), Some(Flag::Active));
        program.with_resource(ResNoStdEnabled(no_std));
    }
}

/// Enables the optional aggressive optimization pipeline before command
/// dispatch and stores the switch as a resource.
///
/// `--optimize` and `-O` are one boolean switch; no optimization levels are
/// accepted.
pub struct OptimizeSetup;

impl<ThisProgram> ProgramSetup<ThisProgram> for OptimizeSetup
where
    ThisProgram: ProgramCollect<Enum = ThisProgram>,
{
    fn setup(self, program: &mut mingling::Program<ThisProgram>) {
        let optimize = matches!(program.pick_argument(&ARG_OPTIMIZE), Some(Flag::Active));
        program.with_resource(ResOptimizeEnabled(optimize));
    }
}

/// Selects `--emit-ir` before command dispatch and stores it as a resource.
pub struct EmitIrSetup;

impl<ThisProgram> ProgramSetup<ThisProgram> for EmitIrSetup
where
    ThisProgram: ProgramCollect<Enum = ThisProgram>,
{
    fn setup(self, program: &mut mingling::Program<ThisProgram>) {
        let emit_ir = matches!(program.pick_argument(&ARG_EMIT_IR), Some(Flag::Active));
        program.with_resource(ResEmitIrEnabled(emit_ir));
    }
}

/// Initializes `env_logger` on stderr for the whole run.
///
/// The default filter is `info` (error, warning, and info records). `-v` or
/// `--verbose` raises that default to `trace`; `--no-log` disables logging even
/// when a host supplied `RUST_LOG` or installed a logger. A host-installed
/// logger is left in place.
pub struct LogSetup;

impl<ThisProgram> ProgramSetup<ThisProgram> for LogSetup
where
    ThisProgram: ProgramCollect<Enum = ThisProgram>,
{
    fn setup(self, program: &mut mingling::Program<ThisProgram>) {
        let no_log = matches!(program.pick_argument(&ARG_NO_LOG), Some(Flag::Active));
        let verbose = matches!(program.pick_argument(&ARG_VERBOSE), Some(Flag::Active));
        if no_log {
            log::set_max_level(log::LevelFilter::Off);
            return;
        }

        let default_filter = if verbose { "trace" } else { "info" };
        let _ = env_logger::Builder::from_env(
            env_logger::Env::default().default_filter_or(default_filter),
        )
        .format(|buffer, record| {
            writeln!(buffer, "[{}] {}", record.level(), record.args())
                .map_err(|_| std::io::Error::other("failed to format a log record"))
        })
        .try_init();
    }
}

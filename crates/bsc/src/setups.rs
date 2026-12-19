//! Program-wide argument setups shared by every command.

use mingling::{
    Grouped, ProgramCollect, Wrap,
    picker::{PickerArg, PickerHelper, value::Flag},
    setup::ProgramSetup,
};
use std::io::Write as _;

/// The only Minecraft backend currently implemented.
pub const DEFAULT_BACKEND: &str = "1.20.1";

/// Global argument selecting the Minecraft backend version.
const ARG_BACKEND: PickerArg<'static, String> = PickerArg::new(&["backend"], None, false);
/// Global flag that silences the runtime logger.
const ARG_NO_LOG: PickerArg<'static, Flag> = PickerArg::new(&["no-log"], None, false);
/// Global flag that raises logging to debug and trace records.
const ARG_VERBOSE: PickerArg<'static, Flag> = PickerArg::new(&["verbose"], Some('v'), false);
/// Global flag that enables the optional aggressive optimization pipeline.
const ARG_OPTIMIZE: PickerArg<'static, Flag> = PickerArg::new(&["optimize"], Some('O'), false);
/// Global flag that selects textual IR output instead of a data pack.
const ARG_EMIT_IR: PickerArg<'static, Flag> = PickerArg::new(&["emit-ir"], None, false);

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
/// Only `1.20.1` exists today. The value is validated by each compile runner so
/// an unsupported version becomes a normal usage error instead of failing
/// during program setup.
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

/// Validates one backend version string against the implemented versions.
///
/// # Errors
///
/// Returns a human-readable message naming the unsupported version.
pub fn validate_backend_value(selected: &str) -> Result<(), String> {
    if selected == DEFAULT_BACKEND {
        Ok(())
    } else {
        Err(format!(
            "unsupported Minecraft backend `{selected}`; only `{DEFAULT_BACKEND}` is available"
        ))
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

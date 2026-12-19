//! Program-wide argument setups shared by every command.

use mingling::{
    ProgramCollect,
    picker::{PickerArg, PickerHelper, value::Flag},
    setup::ProgramSetup,
};
use std::io::Write as _;
use std::sync::OnceLock;

/// The only Minecraft backend currently implemented.
pub const DEFAULT_BACKEND: &str = "1.20.1";

/// Global argument selecting the Minecraft backend version.
const ARG_BACKEND: PickerArg<'static, String> = PickerArg::new(&["backend"], None, false);
/// Global flag that silences the runtime logger.
const ARG_NO_LOG: PickerArg<'static, Flag> = PickerArg::new(&["no-log"], None, false);
/// Global flag that raises logging to debug and trace records.
const ARG_VERBOSE: PickerArg<'static, Flag> = PickerArg::new(&["verbose"], Some('v'), false);
/// Global flag that enables optional IR optimization passes.
const ARG_OPTIMIZE: PickerArg<'static, Flag> = PickerArg::new(&["optimize"], Some('O'), false);

static SELECTED_BACKEND: OnceLock<Option<String>> = OnceLock::new();
static OPTIMIZE_ENABLED: OnceLock<bool> = OnceLock::new();

/// Selects `--backend` before command dispatch and records the requested version.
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
        let _ = SELECTED_BACKEND.set(backend);
    }
}

/// Returns the backend selected for this process.
#[must_use]
pub fn selected_backend() -> &'static str {
    SELECTED_BACKEND
        .get()
        .and_then(Option::as_deref)
        .unwrap_or(DEFAULT_BACKEND)
}

/// Returns the backend explicitly selected on the command line, if any.
#[must_use]
pub fn explicit_backend() -> Option<&'static str> {
    SELECTED_BACKEND.get().and_then(Option::as_deref)
}

/// Validates the selected backend against the versions this compiler implements.
///
/// # Errors
///
/// Returns a human-readable message naming the unsupported version.
pub fn validate_backend() -> Result<(), String> {
    validate_backend_value(selected_backend())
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

/// Enables optional IR optimization passes before command dispatch.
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
        let _ = OPTIMIZE_ENABLED.set(optimize);
    }
}

/// Returns whether this process requested optional IR optimization.
#[must_use]
pub fn optimize_enabled() -> bool {
    OPTIMIZE_ENABLED.get().copied().unwrap_or(false)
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

//! Process exit codes for the command-line contract.

/// Compilation or checking succeeded.
pub const SUCCESS: i32 = 0;
/// Compilation or checking failed with source diagnostics.
pub const COMPILE_ERROR: i32 = 1;
/// Usage, environment, input/output, or unsafe-output error.
pub const HOST_ERROR: i32 = 2;

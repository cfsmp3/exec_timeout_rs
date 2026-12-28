//! Run external commands from Tokio with timeouts that extend while the command
//! makes progress, i.e. while it writes to stdout or stderr.
//!
//! See [`run_command_with_timeout`], or [`CommandRunner`] for more options.

mod capture;
mod command_runner;
mod error;
mod process_group;
mod runner;
mod timeouts;

pub use command_runner::CommandRunner;
pub use error::CommandError;

use std::process::{Command, ExitStatus};
use std::time::Duration;

/// The outcome of a command that was started successfully.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CommandOutput {
    /// Everything captured from the command's standard output.
    pub stdout: Vec<u8>,
    /// Everything captured from the command's standard error.
    pub stderr: Vec<u8>,
    /// The exit status. `None` only if it could not be read after a kill.
    pub exit_status: Option<ExitStatus>,
    /// Time from start until the command ended and its output was collected.
    pub duration: Duration,
    /// Whether the command was killed for exceeding a timeout.
    pub timed_out: bool,
    /// Whether output is missing: it exceeded
    /// [`CommandRunner::max_output_bytes`], or another process still held
    /// stdout or stderr when the command was gone.
    pub truncated: bool,
}

/// Runs `command`, capturing its output, and kills it if it takes too long.
///
/// - `minimum_timeout`: the command is never killed before this.
/// - `maximum_timeout`: the command is always killed at this point. Use
///   [`Duration::MAX`] for no limit.
/// - `activity_timeout`: the command is killed after this long without output,
///   once `minimum_timeout` has passed.
///
/// The command runs in its own process group (a job object on Windows) and the
/// whole group is killed with it, also when the returned future is dropped. Processes a command leaves
/// behind when it exits by itself are not killed. Output is collected for at
/// most 500 ms after the command is gone, even if such a process still holds
/// stdout or stderr.
///
/// Output is kept in memory without limit. Use [`CommandRunner`] to set one.
///
/// # Errors
///
/// [`CommandError::InvalidTimeout`] if `minimum_timeout` exceeds
/// `maximum_timeout` or `activity_timeout` is zero. Other variants report
/// failures to start, read, kill or wait for the command. A timeout is not an
/// error: check [`CommandOutput::timed_out`].
///
/// # Panics
///
/// If called outside a Tokio runtime with I/O and time enabled.
///
/// # Example
///
/// ```
/// use command_timeout::run_command_with_timeout;
/// use std::process::Command;
/// use std::time::Duration;
///
/// # #[tokio::main]
/// # async fn main() -> Result<(), command_timeout::CommandError> {
/// let mut command = Command::new("cargo");
/// command.arg("--version");
///
/// let output = run_command_with_timeout(
///     command,
///     Duration::from_secs(1),
///     Duration::from_secs(60),
///     Duration::from_secs(5),
/// )
/// .await?;
///
/// assert!(!output.timed_out);
/// assert!(output.stdout.starts_with(b"cargo"));
/// # Ok(())
/// # }
/// ```
pub async fn run_command_with_timeout(
    command: Command,
    minimum_timeout: Duration,
    maximum_timeout: Duration,
    activity_timeout: Duration,
) -> Result<CommandOutput, CommandError> {
    CommandRunner::new()
        .minimum_timeout(minimum_timeout)
        .maximum_timeout(maximum_timeout)
        .activity_timeout(activity_timeout)
        .run(command)
        .await
}

/// Compiles the README examples, which use Unix-only APIs.
#[cfg(all(doctest, unix))]
#[doc = include_str!("../README.md")]
struct Readme;

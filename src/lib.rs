//! Run external commands from Tokio with timeouts that extend while the command
//! makes progress, i.e. while it writes to stdout or stderr.
//!
//! See [`run_command_with_timeout`].

mod capture;
mod error;
mod process_group;
mod runner;
mod timeouts;

pub use error::CommandError;

use std::process::{Command, ExitStatus};
use std::time::{Duration, Instant};
use timeouts::Timeouts;
use tracing::instrument;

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
}

/// Runs `command`, capturing its output, and kills it if it takes too long.
///
/// - `minimum_timeout`: the command is never killed before this.
/// - `maximum_timeout`: the command is always killed at this point. Use
///   [`Duration::MAX`] for no limit.
/// - `activity_timeout`: the command is killed after this long without output,
///   once `minimum_timeout` has passed.
///
/// The command runs in its own process group and the whole group is killed with
/// it, also when the returned future is dropped. Processes a command leaves
/// behind when it exits by itself are not killed. Output is collected for at
/// most 500 ms after the command is gone, even if such a process still holds
/// stdout or stderr.
///
/// Output is kept in memory without limit.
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
/// let mut command = Command::new("echo");
/// command.arg("hello");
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
/// assert_eq!(output.stdout, b"hello\n");
/// # Ok(())
/// # }
/// ```
#[instrument(skip(command), fields(command = ?command.get_program(), args = ?command.get_args()))]
pub async fn run_command_with_timeout(
    command: Command,
    minimum_timeout: Duration,
    maximum_timeout: Duration,
    activity_timeout: Duration,
) -> Result<CommandOutput, CommandError> {
    let start = Instant::now();
    let timeouts = Timeouts::new(start, minimum_timeout, maximum_timeout, activity_timeout)?;

    runner::run(command, start, timeouts).await
}

/// Compiles the README example.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

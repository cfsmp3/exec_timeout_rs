use crate::timeouts::Timeouts;
use crate::{CommandError, CommandOutput, runner};
use std::process::Command;
use std::time::{Duration, Instant};
use tracing::instrument;

/// Runs commands with timeouts and optional limits. Reusable.
///
/// By default there is no timeout and no limit.
///
/// ```
/// use command_timeout::CommandRunner;
/// use std::process::Command;
/// use std::time::Duration;
///
/// # #[tokio::main]
/// # async fn main() -> Result<(), command_timeout::CommandError> {
/// let runner = CommandRunner::new()
///     .maximum_timeout(Duration::from_secs(60))
///     .activity_timeout(Duration::from_secs(5))
///     .max_output_bytes(1024 * 1024);
///
/// let mut command = Command::new("cargo");
/// command.arg("--version");
///
/// let output = runner.run(command).await?;
/// assert!(!output.timed_out);
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
#[must_use]
pub struct CommandRunner {
    minimum: Duration,
    maximum: Duration,
    activity: Duration,
    options: runner::Options,
}

impl Default for CommandRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandRunner {
    pub fn new() -> Self {
        Self {
            minimum: Duration::ZERO,
            maximum: Duration::MAX,
            activity: Duration::MAX,
            options: runner::Options::default(),
        }
    }

    /// Never kill the command before this.
    pub fn minimum_timeout(mut self, timeout: Duration) -> Self {
        self.minimum = timeout;
        self
    }

    /// Always kill the command at this point.
    pub fn maximum_timeout(mut self, timeout: Duration) -> Self {
        self.maximum = timeout;
        self
    }

    /// Kill the command after this long without output, once the minimum has
    /// passed.
    pub fn activity_timeout(mut self, timeout: Duration) -> Self {
        self.activity = timeout;
        self
    }

    /// Keep only the first `limit` bytes of stdout, and as many of stderr. The
    /// command keeps running, and what is discarded still counts as activity.
    /// Sets [`CommandOutput::truncated`].
    pub fn max_output_bytes(mut self, limit: usize) -> Self {
        self.options.max_output = Some(limit);
        self
    }

    /// On timeout, send SIGTERM to the process group and wait up to `grace` for
    /// the command to exit before killing it. This can exceed the maximum
    /// timeout by `grace`. Descendants still running when the command exits are
    /// killed at once.
    ///
    /// No effect on Windows, where the command is killed immediately.
    pub fn termination_grace(mut self, grace: Duration) -> Self {
        self.options.termination_grace = Some(grace);
        self
    }

    /// Runs `command`. See [`run_command_with_timeout`](crate::run_command_with_timeout)
    /// for details, errors and panics.
    #[instrument(skip_all, fields(command = ?command.get_program(), args = ?command.get_args()))]
    pub async fn run(&self, command: Command) -> Result<CommandOutput, CommandError> {
        let start = Instant::now();
        let timeouts = Timeouts::new(start, self.minimum, self.maximum, self.activity)?;

        runner::run(command, start, timeouts, self.options).await
    }
}

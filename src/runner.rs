//! Runs one command: spawn, watch, kill if needed, collect the result.

use crate::capture::Capture;
use crate::process_group::ProcessGroup;
use crate::timeouts::Timeouts;
use crate::{CommandError, CommandOutput};
use std::process::{Command, ExitStatus, Stdio};
use std::time::Instant;
use tokio::process::{Child, ChildStderr, ChildStdout};
use tokio::time::sleep_until;
use tracing::{debug, warn};

struct Running {
    group: ProcessGroup, // Declared before `child` to be dropped first
    child: Child,
    stdout: Capture<ChildStdout>,
    stderr: Capture<ChildStderr>,
}

/// Why the command stopped running.
enum Ending {
    Exited(ExitStatus),
    Killed,
}

pub(crate) async fn run(
    command: Command,
    start: Instant,
    timeouts: Timeouts,
) -> Result<CommandOutput, CommandError> {
    let mut running = Running::spawn(command)?;
    let ending = running.watch(start, &timeouts).await?;

    // Concurrently, so a stuck stream does not use up the other one's grace.
    tokio::join!(running.stdout.drain(), running.stderr.drain());

    let (exit_status, timed_out) = match ending {
        Ending::Exited(status) => (Some(status), false),
        Ending::Killed => (running.reap().await, true),
    };

    let duration = start.elapsed();
    debug!(?duration, ?exit_status, timed_out, "Command finished");

    Ok(CommandOutput {
        stdout: running.stdout.into_data(),
        stderr: running.stderr.into_data(),
        exit_status,
        duration,
        timed_out,
    })
}

impl Running {
    fn spawn(mut command: Command) -> Result<Self, CommandError> {
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        ProcessGroup::configure(&mut command);

        let mut child = tokio::process::Command::from(command)
            .kill_on_drop(true)
            .spawn()
            .map_err(CommandError::Spawn)?;
        let group = ProcessGroup::new(&child);
        debug!(pid = child.id(), "Process spawned");

        let stdout = child.stdout.take().ok_or(CommandError::StdoutPipe)?;
        let stderr = child.stderr.take().ok_or(CommandError::StderrPipe)?;

        Ok(Self {
            group,
            child,
            stdout: Capture::new("stdout", stdout),
            stderr: Capture::new("stderr", stderr),
        })
    }

    /// Captures output until the command exits or runs out of time.
    async fn watch(&mut self, start: Instant, timeouts: &Timeouts) -> Result<Ending, CommandError> {
        let mut deadline = timeouts.deadline(start);

        loop {
            // The timer must precede the reads: a stream that is always ready
            // (e.g. `yes`) would otherwise starve it.
            let read = tokio::select! {
                biased;

                status = self.child.wait() => {
                    let status = status.map_err(CommandError::Wait)?;
                    self.group.disarm();
                    return Ok(Ending::Exited(status));
                }
                _ = sleep_until(deadline.into()) => return self.kill(),
                read = self.stdout.read_chunk(), if self.stdout.is_open() => read,
                read = self.stderr.read_chunk(), if self.stderr.is_open() => read,
            };

            // EOF is not activity
            if read.map_err(CommandError::Io)? > 0 {
                deadline = timeouts.deadline(Instant::now());
            }
        }
    }

    /// Kills the group, or reports the exit if the command beat us to it.
    fn kill(&mut self) -> Result<Ending, CommandError> {
        warn!(pid = self.child.id(), "Timed out, killing process group");

        let Err(group_error) = self.group.kill() else {
            return Ok(Ending::Killed);
        };

        if let Some(status) = self.child.try_wait().map_err(CommandError::Wait)? {
            self.group.disarm();
            return Ok(Ending::Exited(status));
        }

        // E.g. the command moved itself to another group
        warn!(error = %group_error, "Could not kill process group, killing direct child");
        self.child.start_kill().map_err(CommandError::Kill)?;
        Ok(Ending::Killed)
    }

    /// Waits for a killed command so it does not linger as a zombie.
    async fn reap(&mut self) -> Option<ExitStatus> {
        let status = self.child.wait().await;
        self.group.disarm();

        status
            .inspect_err(|e| warn!(error = %e, "Could not get status of killed command"))
            .ok()
    }
}

//! Owns the process group of a command, so its descendants die with it.

use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;
use tokio::process::Child;
use tracing::debug;

/// Kills the group on drop unless disarmed. Covers a cancelled future and early
/// error returns, where tokio's `kill_on_drop` only reaches the direct child.
pub(crate) struct ProcessGroup {
    pgid: Option<Pid>,
}

impl ProcessGroup {
    /// Makes `command` start as the leader of a new group.
    pub(crate) fn configure(command: &mut Command) {
        const SAME_AS_PID: i32 = 0;

        command.process_group(SAME_AS_PID);
    }

    /// `child` must come from a command passed to [`Self::configure`].
    pub(crate) fn new(child: &Child) -> Self {
        let pgid = child.id().map(|pid| Pid::from_raw(pid as i32));
        Self { pgid }
    }

    pub(crate) fn kill(&self) -> io::Result<()> {
        let Some(pgid) = self.pgid else {
            return Ok(());
        };

        killpg(pgid, Signal::SIGKILL).map_err(io::Error::from)
    }

    /// Call once the leader is reaped: its id may then be reused.
    pub(crate) fn disarm(&mut self) {
        self.pgid = None;
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        if let Err(e) = self.kill() {
            debug!(error = %e, "Could not kill process group on drop");
        }
    }
}

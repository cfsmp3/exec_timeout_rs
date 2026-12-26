//! Unix: a process group led by the command.

use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;
use tokio::process::Child;
use tracing::debug;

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
        self.signal(Signal::SIGKILL)
    }

    /// Asks the group to exit.
    pub(crate) fn terminate(&self) -> io::Result<()> {
        self.signal(Signal::SIGTERM)
    }

    fn signal(&self, signal: Signal) -> io::Result<()> {
        let Some(pgid) = self.pgid else {
            return Ok(());
        };

        killpg(pgid, signal).map_err(io::Error::from)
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

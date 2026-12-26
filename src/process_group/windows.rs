//! Windows: a job object. Children of a process in a job join it too.

use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Command;
use std::ptr::null;
use tokio::process::Child;
use tracing::{debug, warn};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
};

pub(crate) struct ProcessGroup {
    job: Option<OwnedHandle>,
}

impl ProcessGroup {
    /// Nothing to prepare. Starting suspended would close the gap described in
    /// [`Self::new`], but overwrites creation flags the caller may have set.
    pub(crate) fn configure(_command: &mut Command) {}

    /// Descendants started before the assignment, right after the spawn,
    /// escape the job.
    pub(crate) fn new(child: &Child) -> Self {
        // Also fails if the child is already gone. Then there is nothing to
        // kill; otherwise the caller falls back to killing the direct child.
        let job = create_job(child)
            .inspect_err(|e| warn!(error = %e, "Could not put command in a job object"))
            .ok();

        Self { job }
    }

    pub(crate) fn kill(&self) -> io::Result<()> {
        const EXIT_CODE: u32 = 1;

        let Some(job) = &self.job else {
            return Err(io::Error::other("command is not in a job object"));
        };

        // SAFETY: `job` is an open job handle owned by `self`.
        if unsafe { TerminateJobObject(job.as_raw_handle(), EXIT_CODE) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// There is no general way to ask a Windows process to exit.
    pub(crate) fn terminate(&self) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    /// Call once the command exited. What it left running is not ours to kill.
    pub(crate) fn disarm(&mut self) {
        self.job = None;
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        if self.job.is_none() {
            return;
        }

        if let Err(e) = self.kill() {
            debug!(error = %e, "Could not kill job on drop");
        }
    }
}

fn create_job(child: &Child) -> io::Result<OwnedHandle> {
    let process = child
        .raw_handle()
        .ok_or_else(|| io::Error::other("command already exited"))?;

    // SAFETY: both arguments are optional. The result is checked before use.
    let job = unsafe { CreateJobObjectW(null(), null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: `job` was just created and has no other owner.
    let job = unsafe { OwnedHandle::from_raw_handle(job) };

    // SAFETY: both handles are open: `job` is ours, `process` is held by `child`.
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(job)
}

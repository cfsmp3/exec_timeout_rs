use std::io;
use thiserror::Error;

/// Errors that can occur during command execution.
///
/// A timeout is not an error: see [`CommandOutput::timed_out`](crate::CommandOutput::timed_out).
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum CommandError {
    #[error("Failed to spawn command")]
    Spawn(#[source] io::Error),
    #[error("Failed to get command stdout")]
    StdoutPipe,
    #[error("Failed to get command stderr")]
    StderrPipe,
    #[error("I/O error reading command output")]
    Io(#[source] io::Error),
    #[error("Failed to kill command")]
    Kill(#[source] io::Error),
    #[error("Failed to wait for command exit")]
    Wait(#[source] io::Error),
    #[error("Invalid timeout configuration: {0}")]
    InvalidTimeout(String),
}

//! Owns a command together with its descendants, so they die with it.
//!
//! Both implementations kill on drop unless disarmed. This covers a cancelled
//! future and early error returns, where tokio's `kill_on_drop` only reaches
//! the direct child.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub(crate) use unix::ProcessGroup;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::ProcessGroup;

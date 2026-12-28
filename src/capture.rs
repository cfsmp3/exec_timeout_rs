//! Reads one output stream of the command into memory.

use std::io;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tracing::{debug, warn};

const CHUNK_SIZE: usize = 8 * 1024;

/// How long to keep reading output once the command is gone. A descendant that
/// inherited the pipes can hold them open indefinitely, so EOF may never come.
const DRAIN_GRACE: Duration = Duration::from_millis(500);

pub(crate) struct Capture<R> {
    name: &'static str,
    pipe: Option<R>, // None after EOF
    chunk: Vec<u8>,
    data: Vec<u8>,
    limit: usize,
    truncated: bool,
}

impl<R: AsyncRead + Unpin> Capture<R> {
    pub(crate) fn new(name: &'static str, pipe: R, limit: Option<usize>) -> Self {
        Self {
            name,
            pipe: Some(pipe),
            chunk: vec![0; CHUNK_SIZE],
            data: Vec::new(),
            limit: limit.unwrap_or(usize::MAX),
            truncated: false,
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.pipe.is_some()
    }

    /// Reads one chunk, keeping what fits the limit. Returns 0 on EOF, else the
    /// bytes read, kept or not. Cancel safe.
    pub(crate) async fn read_chunk(&mut self) -> io::Result<usize> {
        let Some(pipe) = self.pipe.as_mut() else {
            return Ok(0);
        };

        let count = pipe.read(&mut self.chunk).await?;
        debug!(stream = self.name, bytes = count, "Read output");

        if count == 0 {
            self.pipe = None;
        }

        let kept = count.min(self.limit - self.data.len());
        self.data.extend_from_slice(&self.chunk[..kept]);
        self.truncated |= kept < count;

        Ok(count)
    }

    /// Collects what is left after the command exited, for at most
    /// `DRAIN_GRACE`. Errors only end the capture: the command already ran.
    pub(crate) async fn drain(&mut self) {
        let read_all = async {
            while self.is_open() {
                self.read_chunk().await?;
            }
            io::Result::Ok(())
        };

        match tokio::time::timeout(DRAIN_GRACE, read_all).await {
            Ok(Ok(())) => return,
            Ok(Err(e)) => warn!(stream = self.name, error = %e, "Error draining output"),
            Err(_) => warn!(
                stream = self.name,
                "Still held open by another process, output may be incomplete"
            ),
        }
        self.truncated = true;
    }

    pub(crate) fn is_truncated(&self) -> bool {
        self.truncated
    }

    pub(crate) fn into_data(self) -> Vec<u8> {
        self.data
    }
}

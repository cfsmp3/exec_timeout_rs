//! End-to-end regression tests. Each one reproduces a bug found in 0.1.3.

use command_timeout::{run_command_with_timeout, CommandOutput};
use std::process::Command;
use std::time::{Duration, Instant};

const NO_MINIMUM: Duration = Duration::ZERO;

fn sh(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.arg("-c").arg(script);
    command
}

async fn run(command: Command, min: Duration, max: Duration, activity: Duration) -> CommandOutput {
    run_command_with_timeout(command, min, max, activity)
        .await
        .expect("command should run")
}

// A stream that is always readable must not starve the timer. The output is
// finite so that a regression fails the test instead of exhausting memory.
#[tokio::test]
async fn fast_output_does_not_defeat_maximum() {
    const TOTAL_BYTES: usize = 500_000_000;
    let command = sh(&format!("yes | head -c {TOTAL_BYTES}"));
    let max = Duration::from_millis(50);

    let output = run(command, NO_MINIMUM, max, max).await;

    assert!(output.timed_out);
    assert!(output.stdout.len() < TOTAL_BYTES, "read everything");
}

// Issue #11: early output used to pull the deadline below the minimum.
#[tokio::test]
async fn early_output_respects_minimum() {
    let min = Duration::from_millis(1500);
    let activity = Duration::from_millis(200);

    let output = run(
        sh("echo hi; sleep 5"),
        min,
        Duration::from_secs(4),
        activity,
    )
    .await;

    assert!(output.timed_out);
    assert!(output.duration >= min, "killed after {:?}", output.duration);
}

// `sleep` inherits stdout, so EOF only comes long after `sh` exits.
#[tokio::test]
async fn background_child_does_not_block_return() {
    let max = Duration::from_secs(1);

    let output = run(sh("sleep 5 & echo out; echo err >&2"), NO_MINIMUM, max, max).await;

    assert!(!output.timed_out);
    assert_eq!(output.stdout, b"out\n");
    assert_eq!(output.stderr, b"err\n");
    assert!(
        output.duration < Duration::from_secs(3),
        "{:?}",
        output.duration
    );
}

// A descendant in its own session survives the group kill and keeps the pipe.
#[cfg(target_os = "linux")] // macOS has no setsid(1)
#[tokio::test]
async fn escaped_descendant_does_not_block_return() {
    let max = Duration::from_millis(500);

    let output = run(sh("setsid sleep 5 & sleep 5"), NO_MINIMUM, max, max).await;

    assert!(output.timed_out);
    assert!(
        output.duration < Duration::from_secs(3),
        "{:?}",
        output.duration
    );
}

#[tokio::test]
async fn dropping_future_kills_descendants() {
    let marker = tempfile::tempdir().unwrap();
    let started = marker.path().join("started");
    let survived = marker.path().join("survived");
    let mut command = sh("(touch \"$1\"; sleep 1; touch \"$2\") & wait");
    command.arg("sh").arg(&started).arg(&survived);
    let long = Duration::from_secs(10);

    let run = run_command_with_timeout(command, NO_MINIMUM, long, long);
    let cancelled = tokio::time::timeout(Duration::from_millis(500), run).await;
    assert!(cancelled.is_err());
    assert!(started.exists());

    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!survived.exists(), "grandchild outlived the dropped future");
}

#[tokio::test]
async fn huge_durations_do_not_panic() {
    let start = Instant::now();

    let output = run(sh("echo hi"), NO_MINIMUM, Duration::MAX, Duration::MAX).await;

    assert!(!output.timed_out);
    assert!(start.elapsed() < Duration::from_secs(3));
}

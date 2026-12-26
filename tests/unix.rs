//! End-to-end tests against real processes.
//!
//! Upper bounds on durations are loose on purpose: spawning is slow on busy CI
//! machines. They only need to tell "killed" from "ran to the end".
#![cfg(unix)]

use command_timeout::{CommandError, CommandOutput, CommandRunner, run_command_with_timeout};
use std::io::ErrorKind;
use std::os::unix::process::ExitStatusExt;
use std::process::Command;
use std::time::{Duration, Instant};

const NO_MINIMUM: Duration = Duration::ZERO;
const SIGKILL: i32 = 9;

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

fn assert_killed(output: &CommandOutput) {
    assert!(output.timed_out);
    assert_eq!(output.exit_status.unwrap().signal(), Some(SIGKILL));
}

fn assert_exited(output: &CommandOutput, code: i32) {
    assert!(!output.timed_out);
    assert_eq!(output.exit_status.unwrap().code(), Some(code));
}

#[tokio::test]
async fn captures_both_streams() {
    let long = Duration::from_secs(5);

    let output = run(sh("echo out; echo err >&2"), NO_MINIMUM, long, long).await;

    assert_exited(&output, 0);
    assert_eq!(output.stdout, b"out\n");
    assert_eq!(output.stderr, b"err\n");
    assert!(!output.truncated);
}

#[tokio::test]
async fn reports_exit_code() {
    let long = Duration::from_secs(5);

    let output = run(sh("echo oops >&2; exit 55"), NO_MINIMUM, long, long).await;

    assert_exited(&output, 55);
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, b"oops\n");
}

#[tokio::test]
async fn captures_binary_output() {
    let long = Duration::from_secs(5);
    let mut command = Command::new("head");
    command.args(["-c", "50", "/dev/urandom"]);

    let output = run(command, NO_MINIMUM, long, long).await;

    assert_exited(&output, 0);
    assert_eq!(output.stdout.len(), 50);
}

#[tokio::test]
async fn returns_before_minimum_if_command_exits() {
    let min = Duration::from_secs(5);

    let output = run(sh("echo done"), min, min, min).await;

    assert_exited(&output, 0);
    assert_eq!(output.stdout, b"done\n");
    assert!(output.duration < Duration::from_secs(3));
}

#[tokio::test]
async fn missing_program_is_a_spawn_error() {
    let long = Duration::from_secs(5);
    let command = Command::new("a_command_that_does_not_exist_hopefully");

    let result = run_command_with_timeout(command, NO_MINIMUM, long, long).await;

    match result {
        Err(CommandError::Spawn(e)) => assert_eq!(e.kind(), ErrorKind::NotFound),
        other => panic!("expected a spawn error, got {other:?}"),
    }
}

#[tokio::test]
async fn invalid_timeouts_are_rejected() {
    let (short, long) = (Duration::from_secs(1), Duration::from_secs(2));

    let min_over_max = run_command_with_timeout(sh(":"), long, short, short).await;
    let no_activity = run_command_with_timeout(sh(":"), short, long, Duration::ZERO).await;

    assert!(matches!(min_over_max, Err(CommandError::InvalidTimeout(_))));
    assert!(matches!(no_activity, Err(CommandError::InvalidTimeout(_))));
}

#[tokio::test]
async fn maximum_kills_silent_command() {
    let max = Duration::from_millis(300);

    let output = run(sh("sleep 5"), NO_MINIMUM, max, Duration::from_secs(10)).await;

    assert_killed(&output);
    assert!(output.duration >= max);
    assert!(output.duration < Duration::from_secs(3));
}

#[tokio::test]
async fn maximum_kills_busy_command() {
    // Bounded, so an aborted test run does not leave it spinning forever
    let busy = sh("i=0; while [ $i -lt 20000000 ]; do i=$((i+1)); done");
    let max = Duration::from_millis(300);

    let output = run(busy, NO_MINIMUM, max, Duration::from_secs(10)).await;

    assert_killed(&output);
    assert!(output.duration >= max);
}

#[tokio::test]
async fn maximum_kills_command_with_steady_output() {
    let max = Duration::from_millis(700);
    let steady = sh("for i in $(seq 100); do echo tick; sleep 0.1; done");

    let output = run(steady, NO_MINIMUM, max, Duration::from_millis(600)).await;

    assert_killed(&output);
    assert!(output.duration >= max);
    assert!(output.stdout.starts_with(b"tick\n"));
}

#[tokio::test]
async fn inactivity_kills_idle_command() {
    let activity = Duration::from_millis(300);
    let idle = sh("echo first; sleep 5; echo never");

    let output = run(idle, NO_MINIMUM, Duration::from_secs(10), activity).await;

    assert_killed(&output);
    assert_eq!(output.stdout, b"first\n");
    assert!(output.duration >= activity);
    assert!(output.duration < Duration::from_secs(3));
}

// Runs for longer than the activity timeout, on either stream.
#[tokio::test]
async fn output_extends_deadline() {
    let activity = Duration::from_millis(800);
    let chatty = sh("for i in 1 2 3 4; do echo $i; sleep 0.2; echo $i >&2; sleep 0.2; done");

    let output = run(chatty, NO_MINIMUM, Duration::from_secs(20), activity).await;

    assert_exited(&output, 0);
    assert_eq!(output.stdout, b"1\n2\n3\n4\n");
    assert_eq!(output.stderr, b"1\n2\n3\n4\n");
    assert!(output.duration > activity);
}

// The group kill cannot reach a command that joined its parent's group.
#[tokio::test]
async fn command_that_left_its_group_is_killed() {
    let mut command = Command::new("perl");
    command.args(["-e", "setpgrp(0, getpgrp(getppid())) or die; sleep 5"]);
    let max = Duration::from_millis(500);

    let output = run(command, NO_MINIMUM, max, max).await;

    assert_killed(&output);
    assert!(output.duration < Duration::from_secs(3));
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
    assert!(output.truncated);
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

#[tokio::test]
async fn output_limit_discards_the_rest() {
    let runner = CommandRunner::new().max_output_bytes(1000);

    let output = runner
        .run(sh("yes | head -c 100000; echo err >&2"))
        .await
        .unwrap();

    assert_exited(&output, 0);
    assert!(output.truncated);
    assert_eq!(output.stdout.len(), 1000);
    assert_eq!(output.stderr, b"err\n");
}

fn graceful(grace: Duration) -> CommandRunner {
    CommandRunner::new()
        .maximum_timeout(Duration::from_millis(500))
        .termination_grace(grace)
}

#[tokio::test]
async fn grace_lets_command_clean_up() {
    let script = "trap 'echo bye; exit 3' TERM; for i in $(seq 100); do sleep 0.05; done";

    let output = graceful(Duration::from_secs(10))
        .run(sh(script))
        .await
        .unwrap();

    assert!(output.timed_out);
    assert_eq!(output.exit_status.unwrap().code(), Some(3));
    assert_eq!(output.stdout, b"bye\n");
    assert!(output.duration < Duration::from_secs(4));
}

// Constant output must not extend the grace period either.
#[tokio::test]
async fn grace_expiry_kills_stubborn_command() {
    let grace = Duration::from_millis(300);
    let script = "trap '' TERM; for i in $(seq 100); do echo no; sleep 0.05; done";

    let output = graceful(grace).run(sh(script)).await.unwrap();

    assert_killed(&output);
    assert!(output.duration >= Duration::from_millis(500) + grace);
    assert!(output.duration < Duration::from_secs(4));
}

// `sh` dies from SIGTERM, its child ignores it. EOF proves the child is gone.
#[tokio::test]
async fn stubborn_descendant_is_killed_after_grace() {
    let script = "(trap '' TERM; for i in $(seq 100); do sleep 0.05; done) & wait";

    let output = graceful(Duration::from_secs(10))
        .run(sh(script))
        .await
        .unwrap();

    assert!(output.timed_out);
    assert!(!output.truncated);
    assert!(output.duration < Duration::from_secs(4));
}

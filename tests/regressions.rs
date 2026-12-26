//! End-to-end regression tests. Each one reproduces a bug found in 0.1.3.

use command_timeout::{run_command_with_timeout, CommandOutput};
use std::process::Command;
use std::time::Duration;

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

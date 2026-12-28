//! End-to-end tests against real processes.
#![cfg(windows)]

use command_timeout::CommandRunner;
use std::process::Command;
use std::time::Duration;

fn cmd(script: &str) -> Command {
    let mut command = Command::new("cmd");
    command.args(["/C", script]);
    command
}

#[tokio::test]
async fn captures_output_and_exit_code() {
    let output = CommandRunner::new()
        .run(cmd("echo out& exit 7"))
        .await
        .unwrap();

    assert!(!output.timed_out);
    assert_eq!(output.exit_status.unwrap().code(), Some(7));
    assert_eq!(output.stdout, b"out\r\n");
}

// `ping` is a child of `cmd` and holds stdout. EOF proves it died too.
#[tokio::test]
async fn timeout_kills_descendants() {
    let output = CommandRunner::new()
        .maximum_timeout(Duration::from_secs(1))
        .run(cmd("ping -n 20 127.0.0.1"))
        .await
        .unwrap();

    assert!(output.timed_out);
    assert!(!output.truncated);
    assert!(output.duration < Duration::from_secs(10));
}

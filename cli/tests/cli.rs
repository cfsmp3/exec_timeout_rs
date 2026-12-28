#![cfg(unix)]

use std::process::{Command, Output};
use std::thread::sleep;
use std::time::Duration;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_command-timeout"))
}

fn run(args: &[&str]) -> Output {
    cli().args(args).output().unwrap()
}

#[test]
fn passes_arguments_output_and_exit_code_through() {
    let script = "echo \"$1\"; echo err >&2; exit 7";

    let output = run(&["--max", "10s", "--", "sh", "-c", script, "sh", "a  b"]);

    assert_eq!(output.status.code(), Some(7));
    assert_eq!(output.stdout, b"a  b\n");
    assert_eq!(output.stderr, b"err\n");
}

#[test]
fn timeout_exits_124_with_partial_output() {
    let script = "echo hi; sleep 5";

    let output = run(&["--activity", "300ms", "sh", "-c", script]);

    assert_eq!(output.status.code(), Some(124));
    assert_eq!(output.stdout, b"hi\n");
}

#[test]
fn command_killed_by_signal() {
    let output = run(&["--max", "10s", "sh", "-c", "kill -9 $$"]);

    assert_eq!(output.status.code(), Some(137));
}

#[test]
fn command_that_cannot_run() {
    let missing = run(&["--max", "1s", "a_command_that_does_not_exist_hopefully"]);
    let directory = run(&["--max", "1s", "/"]);

    assert_eq!(missing.status.code(), Some(127));
    assert_eq!(directory.status.code(), Some(126));
}

#[test]
fn requires_a_limit() {
    let output = run(&["true"]);

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--max"));
}

#[test]
fn signal_kills_the_command_too() {
    let dir = tempfile::tempdir().unwrap();
    let started = dir.path().join("started");
    let survived = dir.path().join("survived");
    let script = "touch \"$1\"; sleep 2; touch \"$2\"";
    let mut child = cli()
        .args(["--max", "20s", "sh", "-c", script, "sh"])
        .args([&started, &survived])
        .spawn()
        .unwrap();
    while !started.exists() {
        sleep(Duration::from_millis(20));
    }

    let pid = child.id().to_string();
    Command::new("kill").arg(&pid).status().unwrap();

    assert_eq!(child.wait().unwrap().code(), Some(143));
    sleep(Duration::from_millis(2500));
    assert!(!survived.exists());
}

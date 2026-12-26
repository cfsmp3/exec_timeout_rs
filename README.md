# command_timeout

[![crates.io](https://img.shields.io/crates/v/command_timeout.svg)](https://crates.io/crates/command_timeout)
[![docs.rs](https://docs.rs/command_timeout/badge.svg)](https://docs.rs/command_timeout)
[![CI](https://github.com/cfsmp3/exec_timeout_rs/actions/workflows/ci.yml/badge.svg)](https://github.com/cfsmp3/exec_timeout_rs/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](https://opensource.org/licenses/MIT)

A Rust library providing an async (Tokio) function to run external commands with advanced timeout capabilities. "Advanced" means that the timeout can be extended if the external
command is making progress. Progress is defined as "is writing to stdout or stderr". 

## Caveats

- Started as a weekend project with lots of vibe coding (sorry! I wanted to compare with my artisan code).
- Used for community bonding in Google Summer of Code 2025 for CCExtractor. Pull request friendly.
- Tests seem sane (to me) and they pass consistently. The example to git clone the linux kernel with a short time out that extends with activity works fine.

## Overview

Sometimes, external commands like `git clone` or other network-dependent operations can hang indefinitely due to network issues or other problems. This library provides a way to run such commands while enforcing multiple timeout constraints:

1.  **Minimum Timeout:** Ensures the command runs for at least a specified duration before being eligible for termination due to inactivity (unless it finishes naturally earlier).
2.  **Maximum Timeout:** An absolute time limit after which the command *will* be terminated, regardless of activity.
3.  **Activity Timeout:** If the command doesn't produce any output on stdout or stderr for a specified duration, it's considered idle. Activity resets this timer.

The primary goal is to allow commands to run as long as they are actively making progress (producing output) but terminate them if they become stuck or exceed a hard limit.

## Features

*   **Async Execution:** Built on Tokio for non-blocking command execution.
*   **Sophisticated Timeouts:** Combines minimum execution time, maximum execution time, and inactivity detection.
*   **Activity Detection:** Monitors stdout and stderr; any output resets the inactivity timer.
*   **Robust Termination:** Kills the command together with its descendants, also when the future is dropped. Optionally sends `SIGTERM` first.
*   **Output Capture:** Captures stdout and stderr as raw `Vec<u8>`, suitable for binary data, with an optional size limit.
*   **Detailed Results:** Returns a struct (`CommandOutput`) containing captured output, exit status (`Option<ExitStatus>`), total duration, and whether a timeout occurred.
*   **Tracing Integration:** Uses the `tracing` crate (`debug!` level) for detailed logging of internal events (spawning, deadlines, activity, kills).

## Platforms

Linux, macOS and Windows. Requires Rust 1.85 or later.

On Windows, descendants are tracked with a job object. One started in the instant between the command's launch and its assignment to the job can escape the kill.

## Installation

Add this to your `Cargo.toml`:

```toml
[dependencies]
command_timeout = "0.2"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## Usage

The main entry point is the `run_command_with_timeout` async function.

```rust,no_run
use command_timeout::{run_command_with_timeout, CommandError};
use std::os::unix::process::ExitStatusExt; // For signal()
use std::process::Command;
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), CommandError> {
    // 1. Configure the command
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
       .arg("echo 'Starting...'; sleep 1; echo 'Progress...' >&2; sleep 3; echo 'Done.'");

    // 2. Define timeouts
    let min_timeout = Duration::from_millis(500);    // Must run for at least 0.5s
    let max_timeout = Duration::from_secs(10);       // Absolute limit of 10s
    let activity_timeout = Duration::from_secs(2); // Kill if idle for 2s

    // 3. Run the command
    println!("Running command...");
    let result = run_command_with_timeout(
        cmd,
        min_timeout,
        max_timeout,
        activity_timeout,
    ).await?; // Handle potential setup/IO errors

    // 4. Process the results
    println!("\n--- Results ---");
    println!("Timed Out: {}", result.timed_out);
    println!("Duration: {:?}", result.duration);

    if let Some(status) = result.exit_status {
        println!("Exit Status: {}", status);
        println!("Exit Code: {:?}", status.code());
        println!("Terminated by Signal: {:?}", status.signal()); // Useful if killed
    } else {
        println!("Exit Status: None (Process killed and status maybe unavailable)");
    }

    // Output is Vec<u8>, use from_utf8_lossy for display if expecting text
    println!("Stdout:\n{}", String::from_utf8_lossy(&result.stdout));
    println!("Stderr:\n{}", String::from_utf8_lossy(&result.stderr));

    Ok(())
}
```

`CommandRunner` offers more options:

```rust,no_run
use command_timeout::{CommandError, CommandRunner};
use std::process::Command;
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), CommandError> {
    let runner = CommandRunner::new()
        .activity_timeout(Duration::from_secs(30))
        .max_output_bytes(10 * 1024 * 1024) // Per stream
        .termination_grace(Duration::from_secs(5)); // SIGTERM, then SIGKILL

    let mut command = Command::new("git");
    command.args(["clone", "--progress", "https://github.com/git/git.git"]);

    let output = runner.run(command).await?;
    println!("Timed out: {}, truncated: {}", output.timed_out, output.truncated);
    Ok(())
}
```

## Command line

The `cli` directory holds a separate crate with a `command-timeout` program:

```shell
cargo install --path cli
command-timeout --activity 30s --max 1h -- git clone --progress https://github.com/git/git.git
```

Output is printed once the command ends. The exit code is that of the command, or 124 on timeout. A command that reads from the terminal gets stopped, because it runs in the background; redirect or pipe its input.

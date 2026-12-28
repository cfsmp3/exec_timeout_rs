use clap::{ArgGroup, Parser};
use command_timeout::{CommandError, CommandOutput, CommandRunner};
use humantime::parse_duration;
use std::ffi::OsString;
use std::io::{self, ErrorKind, Write};
use std::process::{Command, ExitCode, ExitStatus};
use std::time::Duration;

// Same exit codes as timeout(1) from coreutils
const EXIT_TIMED_OUT: u8 = 124;
const EXIT_INTERNAL_ERROR: u8 = 125;
const EXIT_CANNOT_RUN: u8 = 126;
const EXIT_NOT_FOUND: u8 = 127;
const EXIT_SIGNAL_BASE: u8 = 128;

/// Run a command and kill it if it stops making progress or takes too long.
///
/// Its output is printed once it ends. The exit code is that of the command, or
/// 124 on timeout.
#[derive(Parser)]
#[command(version)]
#[command(group = ArgGroup::new("limit").required(true).multiple(true).args(["max", "activity"]))]
struct Args {
    /// Kill the command after this long, e.g. 90s or "1h 30m"
    #[arg(long, value_name = "DURATION", value_parser = parse_duration)]
    max: Option<Duration>,

    /// Kill the command after this long without output
    #[arg(long, value_name = "DURATION", value_parser = parse_duration)]
    activity: Option<Duration>,

    /// Never kill the command before this
    #[arg(long, value_name = "DURATION", value_parser = parse_duration)]
    min: Option<Duration>,

    /// Send SIGTERM first, and kill only after this long (not on Windows)
    #[arg(long, value_name = "DURATION", value_parser = parse_duration)]
    grace: Option<Duration>,

    /// The command to run and its arguments
    #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
    command: Vec<OsString>,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args = Args::parse();
    let mut command = Command::new(&args.command[0]);
    command.args(&args.command[1..]);
    let runner = runner(&args);

    // The command has its own process group, so a Ctrl-C in the terminal does
    // not reach it. Dropping the losing `run` future kills it.
    let result = tokio::select! {
        result = runner.run(command) => result,
        signal = interrupted() => return signal,
    };

    match result {
        Ok(output) => report(&output),
        Err(e) => fail(&e),
    }
}

fn runner(args: &Args) -> CommandRunner {
    let mut runner = CommandRunner::new()
        .minimum_timeout(args.min.unwrap_or(Duration::ZERO))
        .maximum_timeout(args.max.unwrap_or(Duration::MAX))
        .activity_timeout(args.activity.unwrap_or(Duration::MAX));

    if let Some(grace) = args.grace {
        runner = runner.termination_grace(grace);
    }
    runner
}

fn report(output: &CommandOutput) -> ExitCode {
    let printed = io::stdout()
        .write_all(&output.stdout)
        .and_then(|()| io::stdout().flush())
        .and_then(|()| io::stderr().write_all(&output.stderr));
    if let Err(e) = printed {
        eprintln!("command-timeout: cannot write output: {e}");
        return EXIT_INTERNAL_ERROR.into();
    }

    if output.timed_out {
        eprintln!("command-timeout: timed out after {:.1?}", output.duration);
        return EXIT_TIMED_OUT.into();
    }

    let code = output.exit_status.and_then(exit_code);
    code.unwrap_or(EXIT_INTERNAL_ERROR.into())
}

fn fail(error: &CommandError) -> ExitCode {
    let code = match error {
        CommandError::Spawn(e) if e.kind() == ErrorKind::NotFound => EXIT_NOT_FOUND,
        CommandError::Spawn(_) => EXIT_CANNOT_RUN,
        _ => EXIT_INTERNAL_ERROR,
    };

    match std::error::Error::source(error) {
        Some(cause) => eprintln!("command-timeout: {error}: {cause}"),
        None => eprintln!("command-timeout: {error}"),
    }
    code.into()
}

/// Death by signal N becomes 128 + N, as in a shell.
#[cfg(unix)]
fn exit_code(status: ExitStatus) -> Option<ExitCode> {
    use std::os::unix::process::ExitStatusExt;

    let from_signal = || {
        status
            .signal()
            .map(|signal| i32::from(EXIT_SIGNAL_BASE) + signal)
    };
    let code = status.code().or_else(from_signal)?;
    u8::try_from(code).ok().map(ExitCode::from)
}

/// Windows codes are 32 bits wide, `ExitCode` only holds 8.
#[cfg(windows)]
fn exit_code(status: ExitStatus) -> Option<ExitCode> {
    std::process::exit(status.code()?)
}

/// Resolves when we are asked to stop, to the exit code to use.
#[cfg(unix)]
async fn interrupted() -> ExitCode {
    use tokio::signal::unix::{SignalKind, signal};

    let wait = async |kind: SignalKind| {
        match signal(kind) {
            Ok(mut stream) => stream.recv().await,
            Err(_) => std::future::pending().await,
        };
        kind
    };

    let kind = tokio::select! {
        kind = wait(SignalKind::interrupt()) => kind,
        kind = wait(SignalKind::terminate()) => kind,
        kind = wait(SignalKind::hangup()) => kind,
    };

    (EXIT_SIGNAL_BASE + kind.as_raw_value() as u8).into()
}

#[cfg(windows)]
async fn interrupted() -> ExitCode {
    const SIGINT: u8 = 2;

    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
    (EXIT_SIGNAL_BASE + SIGINT).into()
}

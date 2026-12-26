# Changelog

## 0.2.0 (unreleased)

### Changed

- Breaking: requires Rust 1.85.
- Breaking: `CommandOutput` and `CommandError` are `#[non_exhaustive]`.
- Logging, `tempfile`, `anyhow`, `futures` and `libc` are no longer pulled in,
  and only the needed `tokio` features are enabled.

### Added

- macOS and Windows support.
- `CommandRunner`, with an output size limit and a SIGTERM grace period.
- `CommandOutput::truncated`.
- `command-timeout` program, in the separate `command_timeout_cli` crate.

### Fixed

- A command that moved itself to another process group is now killed.

## 0.1.4 (unreleased)

### Fixed

- Commands with constant output no longer escape every timeout.
- Early output no longer cuts `minimum_timeout` short (#11).
- The call returns at most 500 ms after the command is gone, even when a
  background descendant still holds stdout or stderr. Output that descendant
  writes later is not captured.
- Dropping the future kills the whole process group, not just the direct child.
- Durations too large for `Instant`, such as `Duration::MAX`, no longer panic.

# Changelog

## 0.1.4 (unreleased)

### Fixed

- Commands with constant output no longer escape every timeout.
- Early output no longer cuts `minimum_timeout` short (#11).
- The call returns at most 500 ms after the command is gone, even when a
  background descendant still holds stdout or stderr. Output that descendant
  writes later is not captured.
- Dropping the future kills the whole process group, not just the direct child.
- Durations too large for `Instant`, such as `Duration::MAX`, no longer panic.

//! Deadline arithmetic. No I/O and no clock reads, so it can be unit tested.

use crate::CommandError;
use std::time::{Duration, Instant};

/// The three limits, anchored to the moment the command started.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Timeouts {
    activity: Duration,
    minimum_deadline: Instant,
    maximum_deadline: Instant,
}

impl Timeouts {
    pub(crate) fn new(
        start: Instant,
        minimum: Duration,
        maximum: Duration,
        activity: Duration,
    ) -> Result<Self, CommandError> {
        if minimum > maximum {
            return Err(CommandError::InvalidTimeout(format!(
                "minimum_timeout ({minimum:?}) cannot be greater than maximum_timeout ({maximum:?})"
            )));
        }

        if activity.is_zero() {
            return Err(CommandError::InvalidTimeout(
                "activity_timeout must be positive".to_string(),
            ));
        }

        Ok(Self {
            activity,
            minimum_deadline: deadline_after(start, minimum),
            maximum_deadline: deadline_after(start, maximum),
        })
    }

    /// When to kill the command if nothing happens after `last_activity`.
    ///
    /// ```text
    /// start      last_activity    +activity
    ///   |--------------|--------------|------------------->
    ///             ^ minimum                      ^ maximum
    ///               (never earlier)                (never later)
    /// ```
    pub(crate) fn deadline(&self, last_activity: Instant) -> Instant {
        deadline_after(last_activity, self.activity)
            .max(self.minimum_deadline)
            .min(self.maximum_deadline)
    }
}

/// `base + delay`, or about 30 years ahead when that is not representable, so
/// `Duration::MAX` can mean "no limit".
pub(crate) fn deadline_after(base: Instant, delay: Duration) -> Instant {
    const FAR_FUTURE: Duration = Duration::from_secs(60 * 60 * 24 * 365 * 30);

    base.checked_add(delay).unwrap_or_else(|| base + FAR_FUTURE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn timeouts(start: Instant, min: u64, max: u64, activity: u64) -> Timeouts {
        Timeouts::new(start, secs(min), secs(max), secs(activity)).unwrap()
    }

    #[test]
    fn activity_extends_deadline() {
        let start = Instant::now();
        let timeouts = timeouts(start, 0, 10, 3);

        assert_eq!(timeouts.deadline(start), start + secs(3));
        assert_eq!(timeouts.deadline(start + secs(2)), start + secs(5));
    }

    #[test]
    fn minimum_is_a_floor() {
        let start = Instant::now();
        let timeouts = timeouts(start, 5, 10, 1);

        assert_eq!(timeouts.deadline(start), start + secs(5));
        assert_eq!(timeouts.deadline(start + secs(1)), start + secs(5));
        assert_eq!(timeouts.deadline(start + secs(6)), start + secs(7));
    }

    #[test]
    fn maximum_is_a_ceiling() {
        let start = Instant::now();
        let timeouts = timeouts(start, 1, 10, 3);

        assert_eq!(timeouts.deadline(start + secs(9)), start + secs(10));
        assert_eq!(timeouts.deadline(start + secs(20)), start + secs(10));
    }

    #[test]
    fn unrepresentable_deadline_is_far_away() {
        let start = Instant::now();

        assert!(deadline_after(start, Duration::MAX) > start + secs(1_000_000));
    }

    #[test]
    fn rejects_bad_configuration() {
        let start = Instant::now();
        let min_over_max = Timeouts::new(start, secs(2), secs(1), secs(1));
        let no_activity = Timeouts::new(start, secs(0), secs(1), secs(0));

        assert!(matches!(min_over_max, Err(CommandError::InvalidTimeout(_))));
        assert!(matches!(no_activity, Err(CommandError::InvalidTimeout(_))));
    }
}

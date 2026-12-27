//! When the core's timed work is due (#4202; ADR-0006, "The clock is not a
//! driven port", wake-ups). Pure: the caller passes the time in (an
//! `Instant` in the shell, plain offsets in tests), and nothing here reads a
//! clock, sleeps or holds a timer. Slice 1 holds the autosave tick, which
//! the GUI timer is built from; the live ERC wait joins with its real caller
//! once the wake-up contract with the IO owner is agreed.

use std::ops::Add;
use std::time::Duration;

use super::settings::CoreSettings;

/// A point in time the caller supplies.
pub trait WakeTime: Copy + Ord + Add<Duration, Output = Self> {}

impl<T: Copy + Ord + Add<Duration, Output = T>> WakeTime for T {}

/// The next autosave tick: one interval of `settings` after `since` (the
/// last tick, or when the timer began), while autosave is `enabled` or a
/// recovery copy still owes its move after a rename; `None` otherwise.
pub fn autosave_next_wake<T: WakeTime>(
    since: T,
    enabled: bool,
    moves_owed: bool,
    settings: &CoreSettings,
) -> Option<T> {
    (enabled || moves_owed).then(|| since + settings.autosave_interval)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// An interval changed while a tick is owed counts from the same start
    /// at once.
    #[test]
    fn a_changed_interval_while_waiting_takes_effect() {
        let mut settings = CoreSettings::default();
        let since = ms(5_000);
        assert_eq!(
            autosave_next_wake(since, true, false, &settings),
            Some(ms(65_000))
        );
        settings.autosave_interval = Duration::from_secs(30);
        assert_eq!(
            autosave_next_wake(since, true, false, &settings),
            Some(ms(35_000))
        );
    }

    /// Autosave off with no move owed has no wake; an owed move keeps one.
    #[test]
    fn off_with_no_move_owed_gives_no_wake() {
        let settings = CoreSettings::default();
        assert_eq!(autosave_next_wake(ms(0), false, false, &settings), None);
        assert_eq!(
            autosave_next_wake(ms(0), false, true, &settings),
            Some(ms(60_000)),
            "a rename's move is retried with autosave off"
        );
        assert_eq!(
            autosave_next_wake(ms(0), true, false, &settings),
            Some(ms(60_000))
        );
    }
}

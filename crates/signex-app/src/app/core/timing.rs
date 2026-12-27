//! When the core's timed work is due (#4202; ADR-0006, "The clock is not a
//! driven port", wake-ups): the live ERC check once the edits settle, and the
//! autosave tick. Pure: the caller passes the time in (an `Instant` in the
//! shell, plain offsets in tests), and nothing here reads a clock, sleeps or
//! holds a timer. For now the shell's own timers still run and are checked
//! against these answers; honouring a declared wake directly is later work
//! that needs the wake-up contract with the IO owner.

use std::ops::Add;
use std::time::Duration;

use super::settings::CoreSettings;

/// A point in time the caller supplies.
pub trait WakeTime: Copy + Ord + Add<Duration, Output = Self> {}

impl<T: Copy + Ord + Add<Duration, Output = T>> WakeTime for T {}

/// The live ERC wait: owed from the newest edit not yet checked, while live
/// ERC is active.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "#4202 slice 1: checked against the GUI timer in tests; the shell honours it with the wake-up contract"
    )
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveErcWait<T> {
    owed_since: Option<T>,
}

impl<T: WakeTime> Default for LiveErcWait<T> {
    fn default() -> Self {
        Self { owed_since: None }
    }
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "#4202 slice 1: checked against the GUI timer in tests; the shell honours it with the wake-up contract"
    )
)]
impl<T: WakeTime> LiveErcWait<T> {
    /// An edit at `now`: while live ERC is `active`, the wait starts again
    /// from it; otherwise nothing is owed.
    pub fn edited(&mut self, now: T, active: bool) {
        self.owed_since = active.then_some(now);
    }

    /// Live ERC was turned off: nothing is owed any more.
    pub fn cancel(&mut self) {
        self.owed_since = None;
    }

    /// When the check is due: the debounce of `settings` after the newest
    /// edit, read when asked, so a changed debounce counts at once.
    pub fn next_wake(&self, settings: &CoreSettings) -> Option<T> {
        self.owed_since.map(|at| at + settings.live_erc_debounce)
    }

    /// Whether the check is due at `now`. A due wait is settled, so it
    /// answers yes once.
    pub fn take_due(&mut self, now: T, settings: &CoreSettings) -> bool {
        let due = self.next_wake(settings).is_some_and(|wake| now >= wake);
        if due {
            self.owed_since = None;
        }
        due
    }
}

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

    /// Edits 100 and 200 ms apart, each inside the 400 ms quiet time, keep
    /// pushing the wake; it comes 400 ms after the last one.
    #[test]
    fn rapid_edits_keep_pushing_the_wake() {
        let settings = CoreSettings::default();
        let mut wait = LiveErcWait::default();
        for at in [0, 100, 300] {
            wait.edited(ms(at), true);
            assert_eq!(wait.next_wake(&settings), Some(ms(at + 400)));
        }
        assert!(
            !wait.take_due(ms(699), &settings),
            "not before the quiet time"
        );
        assert!(wait.take_due(ms(700), &settings));
    }

    /// A quiet wait is due once: after it fired nothing more is owed.
    #[test]
    fn quiet_time_fires_once() {
        let settings = CoreSettings::default();
        let mut wait = LiveErcWait::default();
        wait.edited(ms(0), true);
        assert!(wait.take_due(ms(400), &settings));
        assert!(!wait.take_due(ms(800), &settings), "settled");
        assert_eq!(wait.next_wake(&settings), None);
    }

    /// A debounce or interval changed while a wake is owed counts from the
    /// same edit or tick at once.
    #[test]
    fn a_changed_timing_while_waiting_takes_effect() {
        let mut settings = CoreSettings::default();
        let mut wait = LiveErcWait::default();
        wait.edited(ms(0), true);
        settings.live_erc_debounce = ms(1000);
        assert_eq!(wait.next_wake(&settings), Some(ms(1000)));
        assert!(
            !wait.take_due(ms(400), &settings),
            "the old debounce is gone"
        );
        assert!(wait.take_due(ms(1000), &settings));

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

    /// Live ERC off owes nothing, also for an edit; turning it off drops a
    /// wait. Autosave off with no move owed has no wake; an owed move keeps
    /// one.
    #[test]
    fn off_gives_no_wake() {
        let settings = CoreSettings::default();
        let mut wait = LiveErcWait::default();
        wait.edited(ms(0), false);
        assert_eq!(wait.next_wake(&settings), None);
        wait.edited(ms(10), true);
        wait.cancel();
        assert!(!wait.take_due(ms(1_000), &settings));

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

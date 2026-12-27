//! The settings the core runs on (ADR-0006 slice 4c, N11).
//!
//! The shell hands the values in: boot reads `prefs.json` once and builds the
//! struct, the headless option and later changes go through the setters. The
//! core reads no file. The one-time import into `PersonalStore` lands at 5e.
//! The two timings (#4202) have no preference: they hold today's fixed
//! values, so a shell takes them from here, not from constants of its own.

use std::time::Duration;

use signex_history::{DEFAULT_UNDO_DEPTH, undo_depth_in_range};

/// How long the sheets stay unedited before a live ERC check starts.
pub const DEFAULT_LIVE_ERC_DEBOUNCE: Duration = Duration::from_millis(400);

/// How often autosave asks for recovery copies while it is on.
pub const DEFAULT_AUTOSAVE_INTERVAL: Duration = Duration::from_secs(60);

/// The values of the personal settings the core acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreSettings {
    /// How many undo steps every history keeps; always within
    /// `MIN_UNDO_DEPTH..=MAX_UNDO_DEPTH` once set through
    /// [`CoreSettings::set_undo_depth`] or read by the shell.
    pub undo_depth: usize,
    /// The quiet time after the newest edit before a live ERC check is due
    /// (`super::timing::LiveErcWait`).
    pub live_erc_debounce: Duration,
    /// The time between autosave ticks (`super::timing::autosave_next_wake`).
    pub autosave_interval: Duration,
}

impl Default for CoreSettings {
    fn default() -> Self {
        Self {
            undo_depth: DEFAULT_UNDO_DEPTH,
            live_erc_debounce: DEFAULT_LIVE_ERC_DEBOUNCE,
            autosave_interval: DEFAULT_AUTOSAVE_INTERVAL,
        }
    }
}

impl CoreSettings {
    /// Keep `depth` undo steps in every history from now on. `false`, and
    /// nothing changed, when `depth` is outside the accepted range.
    pub fn set_undo_depth(&mut self, depth: usize) -> bool {
        if !undo_depth_in_range(depth) {
            return false;
        }
        self.undo_depth = depth;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_history_default() {
        assert_eq!(CoreSettings::default().undo_depth, 100);
    }

    /// #4202: the timings keep the values they had as constants.
    #[test]
    fn the_timings_default_to_400_ms_and_60_s() {
        let settings = CoreSettings::default();
        assert_eq!(settings.live_erc_debounce, Duration::from_millis(400));
        assert_eq!(settings.autosave_interval, Duration::from_secs(60));
    }

    #[test]
    fn a_depth_in_range_is_taken_and_one_outside_changes_nothing() {
        let mut settings = CoreSettings::default();
        assert!(settings.set_undo_depth(1));
        assert!(settings.set_undo_depth(1000));
        assert_eq!(settings.undo_depth, 1000);
        for bad in [0, 1001] {
            assert!(!settings.set_undo_depth(bad), "{bad}");
        }
        assert_eq!(settings.undo_depth, 1000, "a refused depth changes nothing");
    }

    #[test]
    fn settings_are_values_each_holder_keeps_its_own() {
        let mut first = CoreSettings {
            undo_depth: 7,
            ..CoreSettings::default()
        };
        let second = first.clone();
        assert!(first.set_undo_depth(9));
        assert_eq!(second.undo_depth, 7);
        assert_ne!(first, second);
    }
}

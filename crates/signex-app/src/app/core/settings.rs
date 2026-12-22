//! The settings the core runs on (ADR-0006 slice 4c, N11).
//!
//! The shell hands the values in: boot reads `prefs.json` once and builds the
//! struct, the headless option and later changes go through the setters. The
//! core reads no file. `undo_depth` and `default_rule_profile` are here so
//! far; the one-time import into `PersonalStore` lands at 5e.

use signex_history::{DEFAULT_UNDO_DEPTH, undo_depth_in_range};

/// The values of the personal settings the core acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreSettings {
    /// How many undo steps every history keeps; always within
    /// `MIN_UNDO_DEPTH..=MAX_UNDO_DEPTH` once set through
    /// [`CoreSettings::set_undo_depth`] or read by the shell.
    pub undo_depth: usize,
    /// The name of the rule profile a new project starts from (#4200). `None`
    /// is the automatic choice: `User Default` when the machine has one, else
    /// `Signex Default`. Kept apart from the machine's loaded rules
    /// (`DocumentState::machine_rules`) and from the rules a project stores;
    /// a name no profile file answers to is not checked here, the seed falls
    /// back and says so.
    pub default_rule_profile: Option<String>,
}

impl Default for CoreSettings {
    fn default() -> Self {
        Self {
            undo_depth: DEFAULT_UNDO_DEPTH,
            default_rule_profile: None,
        }
    }
}

impl CoreSettings {
    /// Start new projects from the profile `name`, or from the automatic
    /// choice for `None`. The name is kept as given.
    pub fn set_default_rule_profile(&mut self, name: Option<String>) {
        self.default_rule_profile = name;
    }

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
        // Changed only to fill the new field; the depths are as they were.
        let mut first = CoreSettings {
            undo_depth: 7,
            ..CoreSettings::default()
        };
        let second = first.clone();
        assert!(first.set_undo_depth(9));
        assert_eq!(second.undo_depth, 7);
        assert_ne!(first, second);
    }

    #[test]
    fn no_rule_profile_is_chosen_until_one_is_set() {
        assert_eq!(CoreSettings::default().default_rule_profile, None);
    }

    #[test]
    fn the_chosen_rule_profile_is_kept_as_given_and_none_returns_to_automatic() {
        let mut settings = CoreSettings::default();
        settings.set_default_rule_profile(Some("Company".into()));
        assert_eq!(settings.default_rule_profile.as_deref(), Some("Company"));
        settings.set_default_rule_profile(Some("Other".into()));
        assert_eq!(settings.default_rule_profile.as_deref(), Some("Other"));
        settings.set_default_rule_profile(None);
        assert_eq!(settings.default_rule_profile, None);
        assert_eq!(settings.undo_depth, 100, "the other setting is untouched");
    }

    #[test]
    fn the_rule_profile_choice_is_a_value_each_holder_keeps_its_own() {
        let mut first = CoreSettings::default();
        let second = first.clone();
        first.set_default_rule_profile(Some("Company".into()));
        assert_eq!(second.default_rule_profile, None);
        assert_ne!(first, second);
    }
}

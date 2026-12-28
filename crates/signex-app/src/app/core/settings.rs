//! The settings the core runs on (ADR-0006 slice 4c, N11).
//!
//! The shell hands the values in: boot reads `prefs.json` once and builds the
//! struct, the headless option and later changes go through the setters. The
//! core reads no file. `undo_depth`, `default_rule_profile` and the four
//! editing and output values below are here so far; the one-time import into
//! `PersonalStore` lands at 5e. Which of the editing and output values are
//! here, and which stay in the shell and why, is the #4201 row of
//! docs/DECISIONS.md. The two timings (#4202) have no preference: they hold
//! today's fixed values, so a shell takes them from here, not from constants
//! of its own.

use std::time::Duration;

use signex_history::{DEFAULT_UNDO_DEPTH, undo_depth_in_range};
use signex_types::paste_designators::PasteDesignators;
use signex_types::pcb_dimension_style::DimensionDefaults;
use signex_types::project::AnnotateUndo;

/// How long the sheets stay unedited before a live ERC check starts.
pub const DEFAULT_LIVE_ERC_DEBOUNCE: Duration = Duration::from_millis(400);

/// How often autosave asks for recovery copies while it is on.
pub const DEFAULT_AUTOSAVE_INTERVAL: Duration = Duration::from_secs(60);

/// The values of the personal settings the core acts on.
#[derive(Debug, Clone, PartialEq)]
pub struct CoreSettings {
    /// How many undo steps every history keeps; always within
    /// `MIN_UNDO_DEPTH..=MAX_UNDO_DEPTH` once set through
    /// [`CoreSettings::set_undo_depth`] or read by the shell.
    pub undo_depth: usize,
    /// The quiet time after the newest edit before a live ERC check is due.
    pub live_erc_debounce: Duration,
    /// The time between autosave ticks (`super::timing::autosave_next_wake`).
    pub autosave_interval: Duration,
    /// The name of the rule profile a new project starts from (#4200). `None`
    /// is the automatic choice: `User Default` when the machine has one, else
    /// `Signex Default`. Kept apart from the machine's loaded rules
    /// (`DocumentState::machine_rules`) and from the rules a project stores;
    /// a name no profile file answers to is not checked here, the seed falls
    /// back and says so.
    pub default_rule_profile: Option<String>,
    /// How many undo steps one annotate run is when the project stores no
    /// choice of its own, and what a new project stores (#4201).
    pub annotate_undo: AnnotateUndo,
    /// Whether a not-fitted part draws greyed with a cross: on the schematic
    /// and board canvases (`runtime/not_fitted.rs`, `board_not_fitted.rs`)
    /// and in the output that follows the preference (#4201). The schematic
    /// PDF job does not read it: it always draws the cross.
    pub cross_out_not_fitted: bool,
    /// What a new board dimension starts from when its project stores no
    /// defaults, and what a new project stores (#4201). Always sound
    /// (`DimensionDefaults::is_sound`).
    pub pcb_dimension_defaults: DimensionDefaults,
    /// What a paste does to the designators when the command names none
    /// (#4201).
    pub paste_designators: PasteDesignators,
}

impl Default for CoreSettings {
    fn default() -> Self {
        Self {
            undo_depth: DEFAULT_UNDO_DEPTH,
            live_erc_debounce: DEFAULT_LIVE_ERC_DEBOUNCE,
            autosave_interval: DEFAULT_AUTOSAVE_INTERVAL,
            default_rule_profile: None,
            annotate_undo: AnnotateUndo::default(),
            cross_out_not_fitted: true,
            pcb_dimension_defaults: DimensionDefaults::default(),
            paste_designators: PasteDesignators::default(),
        }
    }
}

impl CoreSettings {
    /// The annotate scope of a run: the project's own choice, else the
    /// setting.
    pub fn effective_annotate_undo(&self, project_choice: Option<AnnotateUndo>) -> AnnotateUndo {
        project_choice.unwrap_or(self.annotate_undo)
    }

    /// The dimension defaults of a board: its project's own, else the
    /// setting.
    pub fn effective_pcb_dimension_defaults(
        &self,
        project_choice: Option<&DimensionDefaults>,
    ) -> DimensionDefaults {
        project_choice
            .cloned()
            .unwrap_or_else(|| self.pcb_dimension_defaults.clone())
    }

    /// What a paste does to designators: the mode the command named, else
    /// the setting.
    pub fn effective_paste_designators(
        &self,
        explicit: Option<PasteDesignators>,
    ) -> PasteDesignators {
        explicit.unwrap_or(self.paste_designators)
    }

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

    #[test]
    fn an_explicit_choice_beats_the_setting_and_none_follows_it() {
        let settings = CoreSettings {
            annotate_undo: AnnotateUndo::PerSheet,
            paste_designators: PasteDesignators::NextFree,
            ..CoreSettings::default()
        };
        assert_eq!(
            settings.effective_annotate_undo(None),
            AnnotateUndo::PerSheet
        );
        assert_eq!(
            settings.effective_annotate_undo(Some(AnnotateUndo::Project)),
            AnnotateUndo::Project
        );
        assert_eq!(
            settings.effective_paste_designators(None),
            PasteDesignators::NextFree
        );
        assert_eq!(
            settings.effective_paste_designators(Some(PasteDesignators::Keep)),
            PasteDesignators::Keep
        );
        let own = DimensionDefaults {
            line_width: 0.37,
            ..DimensionDefaults::default()
        };
        assert_eq!(settings.effective_pcb_dimension_defaults(Some(&own)), own);
        assert_eq!(
            settings.effective_pcb_dimension_defaults(None),
            settings.pcb_dimension_defaults
        );
    }
}

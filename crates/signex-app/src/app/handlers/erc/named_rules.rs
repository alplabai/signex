//! A check run with a profile the check names (#3625, decision of Hakan,
//! 2026-12-06): `check_erc` and `check_drc` take `rules=user_default` (the
//! person's `User Default` profile) or `rules=<name>` (a profile of their
//! rule-profile library, by its name, never a path), in place of the
//! built-in defaults a headless run checks with. It is the only way a
//! headless check reads a profile of the person's, and only reads it. A
//! project's own stored rules still come first. The check's job reads the
//! profile off the UI thread, through `rule_profiles`; a name it does not
//! find refuses the check, never falls back. See `docs/CLI.md`, "Checks on
//! demand".

use serde_json::{Map, Value};
use signex_types::project::{DrcRuleSet, RuleProfile};

use super::erc_job::ErcRunInputs;
use super::erc_run::{UNREADABLE_RULES_NOTE, unrecognised_rule_note};
use crate::rule_profiles::{self, USER_DEFAULT_PROFILE_NAME};

/// The `rules=` value that names the person's `User Default` profile.
const USER_DEFAULT_TOKEN: &str = "user_default";

/// The rule profile `rules=` names.
#[derive(Debug, Clone)]
pub(crate) struct NamedRules {
    /// The profile's name in the library.
    name: String,
    /// What a report's `rule_set.rule_source` says when it ran:
    /// `user_default` or `named_profile`.
    source: &'static str,
}

impl NamedRules {
    /// `user_default` (or the profile's own name, `User Default`) is the
    /// person's `User Default` profile; any other text a profile's name.
    pub(crate) fn new(text: &str) -> Self {
        let text = text.trim();
        if text == USER_DEFAULT_TOKEN || text == USER_DEFAULT_PROFILE_NAME {
            return Self {
                name: USER_DEFAULT_PROFILE_NAME.to_string(),
                source: USER_DEFAULT_TOKEN,
            };
        }
        Self {
            name: text.to_string(),
            source: "named_profile",
        }
    }

    /// The profile, read from the person's own rule-profile library (the
    /// read-only carve-out of a headless run, used only on this request,
    /// `rule_profiles::user_profiles_dir`). Blocking: a check's job calls it.
    pub(crate) fn read(&self) -> Result<RuleProfile, String> {
        let dir = rule_profiles::user_profiles_dir();
        rule_profiles::profile_named(dir.as_deref(), &self.name)
    }

    /// Say in `rule_set` that the project's own rules ran instead.
    pub(crate) fn note_not_used(&self, rule_set: &mut Map<String, Value>) {
        let note = format!(
            "the project stores its own rules, so the rule profile \"{}\" was not used",
            self.name
        );
        rule_set.insert("rule_source_note".into(), note.into());
    }

    /// ERC with `profile`'s rules in place of the machine's, and the report's
    /// `rule_set` naming it; an entry this build does not know is a note.
    pub(super) fn apply_to_erc(
        &self,
        profile: &RuleProfile,
        inputs: &mut ErcRunInputs,
        rule_set: &mut Map<String, Value>,
        notes: &mut Vec<String>,
    ) {
        let resolved = signex_erc::project_rules::resolve(&profile.erc);
        let sha256 = signex_erc::project_rules::seed_from_overrides(
            &resolved.severity,
            &resolved.pin_matrix,
        )
        .sha256_hex();
        inputs.config.pin_matrix =
            signex_erc::pin_matrix::PinMatrix::with_overrides(&resolved.pin_matrix);
        inputs.overrides = resolved.severity;
        inputs.rule_set = signex_output::ErcReportRuleSet {
            profile_name: Some(self.name.clone()),
            sha256: sha256.clone(),
        };
        // The project's unreadable rule set note names the rules that ran.
        for note in notes.iter_mut().filter(|n| *n == UNREADABLE_RULES_NOTE) {
            *note = self.unreadable_project_rules_note();
        }
        notes.extend(resolved.unrecognised.iter().map(unrecognised_rule_note));
        self.name_in(rule_set, sha256);
    }

    /// [`UNREADABLE_RULES_NOTE`] for a check that runs this profile.
    fn unreadable_project_rules_note(&self) -> String {
        format!(
            "This project's rule set cannot be read by this version of Signex; it is kept \
             unchanged, and the rule profile \"{}\" that `rules=` names is used.",
            self.name
        )
    }

    /// The DRC profile layer `profile` gives, with the report's `rule_set`
    /// naming it.
    pub(crate) fn drc_layer(
        &self,
        profile: &RuleProfile,
        rule_set: &mut Map<String, Value>,
    ) -> DrcRuleSet {
        self.name_in(rule_set, profile.drc.sha256_hex());
        profile.drc.clone()
    }

    fn name_in(&self, rule_set: &mut Map<String, Value>, sha256: String) {
        rule_set.insert("profile".into(), self.name.clone().into());
        rule_set.insert("sha256".into(), sha256.into());
        rule_set.insert("rule_source".into(), self.source.into());
        rule_set.insert("rule_profile".into(), self.name.clone().into());
    }
}

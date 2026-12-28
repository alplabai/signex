//! Choosing the rule profile new projects start from.

use super::Signex;

impl Signex {
    /// Start new projects from the profile `name`, or from the automatic
    /// choice for `None`, from the next New Project on. This is the in-memory
    /// choice only; the Preferences pick saves it to `prefs.json` as well
    /// (`handlers/preferences/profiles.rs`).
    pub fn set_default_rule_profile(&mut self, name: Option<String>) {
        set_default_rule_profile(self, name)
    }

    /// The profile new projects start from, `None` for the automatic choice.
    pub fn default_rule_profile(&self) -> Option<&str> {
        default_rule_profile(self)
    }
}

fn set_default_rule_profile(app: &mut Signex, name: Option<String>) {
    app.document_state.choose_default_rule_profile(name);
}

fn default_rule_profile(app: &Signex) -> Option<&str> {
    app.document_state.settings.default_rule_profile.as_deref()
}

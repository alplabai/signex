//! The one write to the rule profile new projects start from
//! (`CoreSettings::default_rule_profile`, #4200). Every change of the choice
//! goes through here: the Preferences pick, and the rename and delete of the
//! chosen profile. Reads go through the field.

use super::DocumentState;

impl DocumentState {
    /// New projects start from the profile `name` from now on, or from the
    /// automatic choice for `None`. A New Project already started keeps the
    /// name it captured.
    pub(crate) fn choose_default_rule_profile(&mut self, name: Option<String>) {
        self.settings.set_default_rule_profile(name);
    }
}

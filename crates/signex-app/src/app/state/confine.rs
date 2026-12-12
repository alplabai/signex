//! The confine rule as the core holds it (ADR-0006 N12): the one narrowing
//! the headless configurator asks for.

use signex_commands::admission::ConfineRule;

use super::DocumentState;

impl DocumentState {
    /// Narrow the confine rule so a person, like an agent, reaches only the
    /// project roots: the project folder plus the allow roots the rule was
    /// built with, and the run folder it was built with for a document no
    /// project holds. Narrowing never adds a root.
    pub(crate) fn confine_to_project(&mut self) {
        let rule = self.admission.confine();
        let mut kept = ConfineRule::project_only(rule.allow_roots().to_vec());
        if let Some(folder) = rule.run_folder() {
            kept = kept.with_run_folder(folder.clone());
        }
        self.admission.narrow_confine(&kept);
    }
}

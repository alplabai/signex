//! The confine rule as the core holds it (ADR-0006 N12): the one narrowing
//! the headless configurator asks for.

use signex_commands::admission::ConfineRule;

use super::DocumentState;

impl DocumentState {
    /// Narrow the confine rule so a person, like an agent, reaches only the
    /// project folder. Narrowing never widens.
    pub(crate) fn confine_to_project(&mut self) {
        self.admission.narrow_confine(&ConfineRule::project_only());
    }
}

//! The confine rule as the core holds it (ADR-0006 N12): the one narrowing
//! the headless configurator asks for.

use signex_commands::admission::ConfineRule;

use super::DocumentState;

impl DocumentState {
    /// Narrow the confine rule so a person, like an agent, reaches only the
    /// project roots: the project folder plus the roots the rule was built
    /// with (a headless run's own folder and `--allow-path`). Narrowing never
    /// adds a root.
    pub(crate) fn confine_to_project(&mut self) {
        let kept = ConfineRule::project_only(self.admission.confine().roots().to_vec());
        self.admission.narrow_confine(&kept);
    }
}

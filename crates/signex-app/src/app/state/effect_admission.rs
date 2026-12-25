//! The admission of a command whose effects land in one open project
//! (ADR-0006 N12): the core decides, the callers name the subject and the
//! place.

use signex_commands::admission::{ScopeTarget, Subject};

use super::DocumentState;
use crate::app::core::ports::admission::{Action, Admitted, EffectTarget, NotAdmitted};
use crate::app::state::ProjectId;

impl DocumentState {
    /// Admit `action` for `subject` on `project`, touching only `on`. No
    /// mode applies: the command met its mode when it was asked for.
    pub(crate) fn admit_in_project(
        &self,
        subject: &Subject,
        action: &Action,
        project: ProjectId,
        on: EffectTarget,
    ) -> Result<Admitted, NotAdmitted> {
        let target = ScopeTarget::ProjectReference;
        (self.admission).admit(subject, action, None, Some(project), target, on)
    }
}

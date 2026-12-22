//! What the person typed into a Project tab and has not committed, which a
//! step of the project's General history would clear: the boxes
//! [`ProjectTabState::clear_drafts`] empties, the Design Checklist's drafts
//! and the drafts of the Requirements entries the step changes. A command
//! client's `undo` / `redo document=<project>` waits on it
//! (#4182); the person's own Undo clears them as before. Rules:
//! `docs/AGENT_EDITS.md`, "Undo and redo by document wait for the person".

use signex_types::project::{ProjectData, RequirementEntry};

use super::ProjectTabState;
use super::agent_journals::parse_lines;
use crate::app::NewProjectState;

/// Where in a Project tab the person typed and has not committed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectTabTyping {
    /// A box of a Project tab section: a schematic default, the setup, the
    /// journal line cap, a variant or variable rename, a font licence.
    Section,
    /// A Design Checklist field, waiver reason or template name.
    Checklist,
    /// A field of a Requirements entry the step changes.
    Requirement,
}

impl ProjectTabTyping {
    /// The busy words, as `project_busy_refusal` leads with them.
    pub(crate) fn busy(self) -> &'static str {
        match self {
            ProjectTabTyping::Section => "the person is typing into the Project tab",
            ProjectTabTyping::Checklist => "the person is typing into the Design Checklist",
            ProjectTabTyping::Requirement => "the person is typing into a requirement",
        }
    }
}

impl ProjectTabState {
    /// Where the person typed text a General step of project `data` would
    /// clear, `requirements_after` being the Requirements list the step
    /// leaves; `None` when nothing typed would be lost.
    pub(crate) fn typing_a_step_clears(
        &self,
        data: &ProjectData,
        requirements_after: Option<&[RequirementEntry]>,
    ) -> Option<ProjectTabTyping> {
        if self.section_typed(data) {
            return Some(ProjectTabTyping::Section);
        }
        let checklist = &self.checklist;
        let reason = (checklist.waiving.as_ref()).is_some_and(|(_, text)| !text.is_empty());
        let template = (checklist.template_name.as_ref()).is_some_and(|name| !name.is_empty());
        if !checklist.drafts.is_empty() || reason || template {
            return Some(ProjectTabTyping::Checklist);
        }
        let after = requirements_after?;
        (self.requirements)
            .step_drops_drafts(&data.requirements, after)
            .then_some(ProjectTabTyping::Requirement)
    }

    /// A box `clear_drafts` empties holds text the project does not.
    fn section_typed(&self, data: &ProjectData) -> bool {
        let journal = (self.journal_lines_draft.as_deref())
            .is_some_and(|text| parse_lines(text) != Some(data.agent_journal.max_lines));
        let variant = (self.variant_rename.as_ref()).is_some_and(|d| d.text != d.from);
        let variable = (self.parameter_rename.as_ref()).is_some_and(|(from, text)| text != from);
        let setup = self.setup_draft.as_ref().is_some_and(setup_unstored);
        !self.default_drafts.is_empty()
            || !self.fonts.license_drafts.is_empty()
            || journal
            || variant
            || variable
            || setup
    }
}

/// The Project setup section holds what the project does not: a rule value
/// that does not parse or is refused (the dialog's own check), a profile
/// edit open, or a profile name being typed.
fn setup_unstored(draft: &NewProjectState) -> bool {
    !draft.rules_valid()
        || !draft.setup.pcb.problems().is_empty()
        || draft.editing.is_some()
        || draft.save_profile_name.is_some()
        || draft.renaming.is_some()
}

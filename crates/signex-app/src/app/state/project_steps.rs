//! Which of a project's two histories an undo or redo steps: its General
//! history and its rules' (the Rules tab, `rules_*`, the ERC dialog). They
//! are one timeline to the person. Rules text typed and not applied holds
//! back a rule step, and leaving the view it is typed in.

use signex_types::project::RequirementEntry;

use super::step_lease::StepLease;
use super::{DocumentState, ProjectId};
use crate::app::core::rule_state::RuleState;

/// What a step of a project's General history did, for what shows it.
#[derive(Debug)]
#[must_use = "what shows the project follows the step"]
pub(crate) struct GeneralStep {
    /// Whether there was a step to take.
    pub(crate) moved: bool,
    /// The schematic defaults or the page numbers moved: the sheets repaint.
    pub(crate) defaults_moved: bool,
    /// The rules moved too, as a fab tier's step does (#2311).
    pub(crate) rules_moved: bool,
    /// The requirements before the step.
    pub(crate) requirements_before: Vec<RequirementEntry>,
}

/// What an undo or redo of a project steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectStep {
    General,
    Rules,
    /// Nothing: the rules' text view holds typed text not applied, which a
    /// rule step would replace.
    TextWaits,
}

impl ProjectStep {
    /// A step of the rule history while typed text waits (`text_waits`) or
    /// not.
    pub(crate) fn of_rules(text_waits: bool) -> Self {
        if text_waits {
            Self::TextWaits
        } else {
            Self::Rules
        }
    }
}

/// What becomes of a request to show the rules' text view or to leave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextViewRequest {
    /// The view is shown anew or left.
    Goes,
    /// It is not left: that would drop typed text not applied.
    Refused,
    /// It is shown already and keeps its typed text, which showing it anew
    /// would drop.
    Stays,
}

impl TextViewRequest {
    /// A request to show the view (`on`), else to leave it, while typed text
    /// waits (`text_waits`) or not.
    pub(crate) fn of(on: bool, text_waits: bool) -> Self {
        match (text_waits, on) {
            (false, _) => Self::Goes,
            (true, false) => Self::Refused,
            (true, true) => Self::Stays,
        }
    }
}

impl DocumentState {
    /// What an undo (else redo) of project `id` steps. `text_waits`: its
    /// rules' text view holds typed text not applied; only a rule step waits
    /// for it.
    pub(crate) fn project_step(&self, id: ProjectId, undo: bool, text_waits: bool) -> ProjectStep {
        if self.project_step_is_rules(id, undo) {
            ProjectStep::of_rules(text_waits)
        } else {
            ProjectStep::General
        }
    }

    /// `(can_undo, can_redo)` of project `id`'s General history.
    pub(crate) fn general_steps(&self, id: ProjectId) -> (bool, bool) {
        (self.general_history.get(&id))
            .map_or((false, false), |steps| (steps.can_undo(), steps.can_redo()))
    }

    /// `(can_undo, can_redo)` of project `id`'s rule history.
    pub(crate) fn rules_steps(&self, id: ProjectId) -> (bool, bool) {
        (self.rules_history.get(&id))
            .map_or((false, false), |steps| (steps.can_undo(), steps.can_redo()))
    }

    /// `(can_undo, can_redo)` of project `id`, over both histories.
    pub(crate) fn project_history_available(&self, id: ProjectId) -> (bool, bool) {
        let (general_undo, general_redo) = self.general_steps(id);
        let (rules_undo, rules_redo) = self.rules_steps(id);
        (general_undo || rules_undo, general_redo || rules_redo)
    }

    /// Whether project `id`'s next step (`undo`, else redo) is on its rule
    /// history: the one holding the nearer edit, or the only one that can
    /// step.
    pub(crate) fn project_step_is_rules(&self, id: ProjectId, undo: bool) -> bool {
        let Some(rules) = self.rules_history.get(&id) else {
            return false;
        };
        let (general_undo, general_redo) = self.general_steps(id);
        let (can_rules, can_general) = if undo {
            (rules.can_undo(), general_undo)
        } else {
            (rules.can_redo(), general_redo)
        };
        let position = (self.general_history.get(&id)).map_or(0, |history| history.position());
        can_rules && (!can_general || rules.steps_before_general(undo, position))
    }

    /// Undo (else redo) one step of project `id`'s General history. `None`
    /// when the project file is held or the project is not loaded.
    pub(crate) fn take_general_step(
        &mut self,
        id: ProjectId,
        undo: bool,
        lease: StepLease,
    ) -> Option<GeneralStep> {
        if lease.is_held() {
            return None;
        }
        let project = self.projects.iter_mut().find(|p| p.id == id)?;
        let data = &mut project.data;
        let defaults_before = data.schematic_defaults.clone();
        let pages_before = data.sheet_order();
        let rules_before = data.rules.clone();
        let requirements_before = data.requirements.clone();
        let fonts_before = data.project_fonts_raw().cloned();
        let moved = self.general_history.get_mut(&id).is_some_and(|history| {
            if undo {
                history.undo(data)
            } else {
                history.redo(data)
            }
        });
        let step = GeneralStep {
            moved,
            defaults_moved: data.schematic_defaults != defaults_before
                || data.sheet_order() != pages_before,
            rules_moved: data.rules != rules_before,
            requirements_before,
        };
        let fonts_moved = data.project_fonts_raw() != fonts_before.as_ref();
        if moved {
            // Dirty unless the step landed back on the saved state.
            self.sync_project_history_dirty(id, true);
            // A step of the font list reads the files, as the edit did (#4383).
            if fonts_moved {
                self.owe_font_read(id);
            }
        }
        Some(step)
    }

    /// What a rule-history step of project `id` keeps: its rules and router
    /// tool.
    pub(crate) fn rule_state_of(&self, id: ProjectId) -> Option<RuleState> {
        let data = &self.project_by_id(id)?.data;
        Some(RuleState {
            rules: data.rules.clone(),
            router_tool_diameter: data.router_tool_diameter(),
            router_tool_unread: RuleState::router_tool_unread_of(data),
        })
    }

    /// Undo (else redo) one step of project `id`'s rule history: the rules to
    /// put in place. `None` when the project file is held or there is no step.
    pub(crate) fn take_rule_step(
        &mut self,
        id: ProjectId,
        undo: bool,
        lease: StepLease,
    ) -> Option<RuleState> {
        if lease.is_held() {
            return None;
        }
        let current = self.rule_state_of(id)?;
        let history = self.rules_history.get_mut(&id)?;
        if undo {
            history.undo(current)
        } else {
            history.redo(current)
        }
    }
}

#[cfg(test)]
mod tests {
    use signex_engine::ProjectGeneralCommand;

    use super::*;
    use crate::app::handlers::menu::export::tests::app_workspace;

    fn rules() -> RuleState {
        RuleState {
            rules: None,
            router_tool_diameter: None,
            router_tool_unread: None,
        }
    }

    fn project() -> (DocumentState, ProjectId) {
        let docs = app_workspace("/w/foo", &[]).document_state;
        let id = docs.projects[0].id;
        (docs, id)
    }

    fn edit_general(docs: &mut DocumentState, id: ProjectId) {
        let data = &mut docs.projects[0].data;
        let history = docs.general_history.entry(id).or_default();
        let command = ProjectGeneralCommand::SetDescription("a board".into());
        assert!(history.apply(data, command), "a General step");
    }

    fn edit_rules(docs: &mut DocumentState, id: ProjectId) {
        let position = (docs.general_history.get(&id)).map_or(0, |steps| steps.position());
        let history = docs.rules_history.entry(id).or_default();
        history.record_at(rules(), position);
    }

    #[test]
    fn typed_rules_text_holds_back_a_rule_step_only() {
        let (mut docs, id) = project();
        edit_general(&mut docs, id);
        assert_eq!(docs.project_step(id, true, true), ProjectStep::General);
        edit_rules(&mut docs, id);
        assert_eq!(docs.project_step(id, true, false), ProjectStep::Rules);
        assert_eq!(docs.project_step(id, true, true), ProjectStep::TextWaits);
    }

    #[test]
    fn the_text_view_is_neither_left_nor_shown_anew_while_typed_text_waits() {
        let (show, leave) = (true, false);
        for on in [show, leave] {
            assert_eq!(TextViewRequest::of(on, false), TextViewRequest::Goes);
        }
        assert_eq!(TextViewRequest::of(leave, true), TextViewRequest::Refused);
        assert_eq!(TextViewRequest::of(show, true), TextViewRequest::Stays);
    }

    #[test]
    fn a_project_with_no_edit_has_no_step() {
        let (docs, id) = project();
        assert_eq!(docs.project_history_available(id), (false, false));
        assert!(!docs.project_step_is_rules(id, true));
    }

    #[test]
    fn a_project_steps_whichever_history_holds_the_nearer_edit() {
        let (mut docs, id) = project();
        edit_general(&mut docs, id);
        assert!(!docs.project_step_is_rules(id, true), "only General steps");
        edit_rules(&mut docs, id);
        assert_eq!(docs.project_history_available(id), (true, false));
        assert!(docs.project_step_is_rules(id, true), "the newer edit");

        let history = docs.rules_history.get_mut(&id).expect("a history");
        history.undo(rules()).expect("a step");
        assert_eq!(docs.project_history_available(id), (true, true));
        assert!(!docs.project_step_is_rules(id, true), "General is next");
        assert!(
            docs.project_step_is_rules(id, false),
            "the redo is a rule's"
        );
    }

    #[test]
    fn a_held_project_keeps_both_its_steps() {
        let (mut docs, id) = project();
        edit_general(&mut docs, id);
        edit_rules(&mut docs, id);
        let described = |docs: &DocumentState| docs.projects[0].data.description.is_some();
        assert!(docs.take_general_step(id, true, StepLease::Held).is_none());
        assert!(docs.take_rule_step(id, true, StepLease::Held).is_none());
        assert!(described(&docs), "nothing moved");
        assert_eq!(docs.general_steps(id), (true, false));
        assert_eq!(docs.rules_steps(id), (true, false));

        let step = docs.take_general_step(id, true, StepLease::Granted);
        assert!(step.is_some_and(|step| step.moved && !step.rules_moved));
        assert!(!described(&docs), "the description is taken back");
        let restored = docs.take_rule_step(id, true, StepLease::Granted);
        assert!(restored.is_some());
        assert_eq!(docs.project_history_available(id), (false, true));
    }

    #[test]
    fn a_project_with_no_step_left_says_that_nothing_moved() {
        let (mut docs, id) = project();
        let step = docs.take_general_step(id, true, StepLease::Granted);
        assert!(step.is_some_and(|step| !step.moved && !step.defaults_moved));
        assert!(docs.take_rule_step(id, true, StepLease::Granted).is_none());
    }
}

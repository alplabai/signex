//! Which of a project's two histories an undo or redo steps: its General
//! history and its rules' (the Rules tab, `rules_*`, the ERC dialog). They
//! are one timeline to the person.

use super::{DocumentState, ProjectId};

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
}

#[cfg(test)]
mod tests {
    use signex_engine::ProjectGeneralCommand;

    use super::*;
    use crate::app::core::rule_state::RuleState;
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
}

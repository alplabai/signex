//! Undo / redo of a project's stored rule set (#1085). The type lives in
//! `app::core::rules_history`.

pub use crate::app::core::rule_state::RuleState;
pub use crate::app::core::rules_history::RulesHistory;

use super::{DocumentState, ProjectId};

impl DocumentState {
    /// Take back the newest rules step of `project`, made from `current`,
    /// as if it never happened: no redo brings it back.
    pub(crate) fn take_back_rules_step(&mut self, project: ProjectId, current: RuleState) {
        if let Some(history) = self.rules_history.get_mut(&project) {
            history.take_back(current);
        }
    }
}

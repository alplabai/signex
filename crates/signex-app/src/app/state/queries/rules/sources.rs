//! What the Rules tab and the `rules_*` reads read rules from: the
//! project's stored rule text (or this machine's, which Run DRC reads while
//! the project stores none), its board and its net classes.

use std::path::PathBuf;

use signex_drc::DrcRules;
use signex_drc_dsl::hermetic::drc_layers;
use signex_types::net_class::NetClass;
use signex_types::pcb::PcbBoard;
use signex_types::project::DrcRuleSet;

use super::BOARD_NOT_OPEN;
use crate::app::TabKind;
use crate::app::state::{DocumentState, ProjectId};

/// Where the rule text shown comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RulesOrigin {
    /// The project stores its rules (`rules.drc.dsl` in the `.snxprj`).
    Project,
    /// The project stores none: Run DRC reads this machine's profile, and
    /// the first edit stores the rules in the project.
    Machine,
}

impl RulesOrigin {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            RulesOrigin::Project => "project",
            RulesOrigin::Machine => "machine",
        }
    }
}

impl DocumentState {
    /// The DRC rule text of `id` as Run DRC reads it, and where it is from.
    pub(crate) fn rules_text(&self, id: ProjectId) -> Option<(&str, RulesOrigin)> {
        let origin = match self.project_by_id(id)?.data.rules {
            Some(_) => RulesOrigin::Project,
            None => RulesOrigin::Machine,
        };
        let text = self.drc_rules_of(id)?.dsl.as_deref().unwrap_or_default();
        Some((text, origin))
    }

    /// The path of `id`'s board: its `pcb_file`, else an open board tab of
    /// the project.
    pub(crate) fn rules_board_path(&self, id: ProjectId) -> Option<PathBuf> {
        let project = self.project_by_id(id)?;
        let named = (project.data.pcb_file.as_ref()).map(|file| project.dir().join(file));
        if let Some(path) = &named
            && self.pcb_board(path).is_some()
        {
            return named;
        }
        self.tabs
            .iter()
            .find(|tab| matches!(tab.kind, TabKind::Pcb) && tab.project_id == Some(id))
            .map(|tab| tab.path.clone())
            .or(named)
    }

    /// `id`'s board when it is open (or parked with edits).
    pub(crate) fn rules_board(&self, id: ProjectId) -> Option<(PathBuf, &PcbBoard)> {
        let path = self.rules_board_path(id)?;
        let board = self.pcb_board(&path)?;
        Some((path, board))
    }

    /// The net classes of `id`, in table order.
    pub(crate) fn rules_net_classes(&self, id: ProjectId) -> &[NetClass] {
        self.project_by_id(id)
            .map_or(&[], |project| project.data.net_classes.as_slice())
    }

    /// The DRC rule layer `id`'s rules are read from: the project's, else
    /// this machine's. Its `severity` entries outrank a rule's own word.
    pub(crate) fn rules_drc_layer(&self, id: ProjectId) -> Option<&DrcRuleSet> {
        let project = self.project_by_id(id)?;
        let (profile, layer) = drc_layers(project.data.rules.as_ref(), &self.machine_rules.drc);
        layer.or(profile)
    }

    /// The rules Run DRC would check `id`'s board against, resolved
    /// against the board's nets, or why there are none.
    pub(crate) fn rules_resolved(&self, id: ProjectId) -> Result<DrcRules, String> {
        let (_, board) = (self.rules_board(id)).ok_or(BOARD_NOT_OPEN)?;
        let project = (self.project_by_id(id)).ok_or("the project is no longer open")?;
        let classes = &project.data.net_classes;
        let (profile, layer) = drc_layers(project.data.rules.as_ref(), &self.machine_rules.drc);
        let written = signex_drc_dsl::compile_layers(profile, layer);
        let rules = DrcRules::for_board(board, classes)
            .map_err(|e| format!("the board's clearance rules are not usable: {e}"))?;
        Ok(rules.with_user_rules(board, classes, written.rules))
    }
}

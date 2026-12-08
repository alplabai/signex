//! Length Matching beyond the board's groups (#3462, mockup row 107): a
//! member highlighted on the board, Show on board, a group's Open in Rules
//! and Delete group taking the group's rule from the project's rule text
//! when the confirm's "Also delete rule" is ticked.

use std::path::Path;

use iced::Task;
use signex_drc::WrittenRuleEdit;
use signex_drc_dsl::table::catalog::Domain;
use signex_drc_dsl::table::{self, RuleTable};
use uuid::Uuid;

use crate::app::rules_tab::{RulesOrigin, edit_refusal};
use crate::app::state::pcb_query::BoardNetHighlight;
use crate::app::{Message, Signex, TabKind};

impl Signex {
    /// The rule table the project the board in view belongs to stores;
    /// `None` while it stores none and the machine's rules stand in, so a
    /// machine rule is never offered as the project's (#3519).
    pub(super) fn length_rules_table(&self) -> Option<RuleTable> {
        let project = self.rules_project_for(None)?;
        let (text, origin) = self.rules_text_of(project)?;
        (origin == RulesOrigin::Project).then(|| table::table(&text))
    }

    /// Keep the net called `net` bright on the board at `path`; already
    /// bright, it stays so (a row press never turns it off). A timing
    /// lane's click highlights its board net through it too (#3522).
    pub(crate) fn highlight_length_member(&mut self, path: &Path, net: &str) {
        let Some(number) = self
            .document_state
            .pcb_board(path)
            .and_then(|board| pcb_geom::net_named(board, net))
        else {
            return;
        };
        self.interaction_state.pcb_query.net_highlight = Some(BoardNetHighlight {
            path: path.to_path_buf(),
            net: number,
            name: net.to_string(),
        });
        self.refresh_pcb_highlight();
    }

    /// Show on board: the board's PCB tab in front, the net highlighted.
    pub(super) fn show_length_member(&mut self, path: &Path, net: &str) {
        let docs = &self.document_state;
        let board_tab = docs
            .tabs
            .iter()
            .position(|tab| matches!(tab.kind, TabKind::Pcb) && tab.path == path);
        if let Some(idx) = board_tab
            && idx != docs.active_tab
        {
            self.park_active_schematic_session();
            self.document_state.active_tab = idx;
            self.sync_active_tab();
        }
        self.highlight_length_member(path, net);
    }

    /// Open in Rules: the Rules manager on High Speed, the group's rule
    /// selected when the project writes it.
    pub(super) fn open_length_group_rule(&mut self, group: Uuid) -> Task<Message> {
        let Some(row) = self
            .document_view
            .panel_ctx
            .length_matching
            .as_ref()
            .and_then(|facts| facts.group(group))
        else {
            return Task::none();
        };
        let rule = row.has_rule.then(|| row.rule.clone());
        self.open_rules_at(Domain::HighSpeed, rule)
    }

    /// The confirm's Delete group: the group goes from the board, and its
    /// rule from the project's rule text when `also_rule`. A rule that
    /// cannot go is said in the Messages panel; the group is gone anyway.
    pub(super) fn delete_length_group(&mut self, path: &Path, group: Uuid, also_rule: bool) {
        let Some(row) = self
            .document_view
            .panel_ctx
            .length_matching
            .as_ref()
            .and_then(|facts| facts.group(group))
            .cloned()
        else {
            return;
        };
        if let Err(why) = self.remove_length_group_on(path, &row.name) {
            self.refuse_length_edit(why);
            return;
        }
        if !(also_rule && row.has_rule) {
            return;
        }
        if let Err(why) = self.remove_project_rule(&row.rule) {
            self.refuse_length_edit(why);
        }
    }

    /// Remove the rule called `rule` from the project of the board in view.
    fn remove_project_rule(&mut self, rule: &str) -> Result<(), String> {
        let project = self
            .rules_project_for(None)
            .ok_or_else(|| "no project is open".to_string())?;
        let (text, origin) = self
            .rules_text_of(project)
            .ok_or_else(|| "the project is no longer open".to_string())?;
        if origin != RulesOrigin::Project {
            return Err(format!("the project stores no rule {rule}"));
        }
        let edited = table::remove_rule(&text, rule).map_err(|e| edit_refusal(&e))?;
        self.commit_rules_text(project, edited, &[WrittenRuleEdit::Dropped(rule)])
    }
}

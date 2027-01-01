//! The Length Matching tab's and panel's events (#2797, mockup row 107).
//! View state goes to `PanelContext::length_matching_ui`; every edit is a
//! length-matching group edit (`signex_engine::pcb::length_match`) landed
//! as one board undo step, planned as `set_length_group` and
//! `remove_length_group` plan it (`state/commands/length_groups.rs`), so both
//! views and an agent see one result.
//! What reaches past the board (the Rules manager, the board tab, the
//! confirm's rule removal) is in `links`.

mod links;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use iced::Task;
use signex_drc::DrcRules;
use signex_drc_dsl::table::RuleTable;
use signex_engine::pcb::length_match::{self, AppliedSkew, GroupEdit, LengthGroupRefusal};
use signex_engine::pcb::route::{diff_pair_of, pair_name};
use signex_i18n::{ids, t};
use signex_types::net_class::NetClass;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_options::BoardOptions;

use crate::app::core::typed_mm::{parse_number, parse_typed_number};
use crate::app::state::commands::length_groups::groups_command;
use crate::app::state::pcb_edit::CheckedStep;
use crate::app::{Message, Signex, TabKind};
use crate::panels::PanelKind;
use crate::panels::length_matching::{
    LengthField, LengthGroupRow, LengthMatchingFacts, LengthMatchingMsg, LengthMemberRow,
};

/// The rows of `board`'s groups, each member with the pair it is half of;
/// `rules` is the project's rule table, for which group rules it writes,
/// and `checked` the rules a check of the board applies, for the skew a
/// written rule holds a group to (#4454).
fn facts_of(
    board: &PcbBoard,
    classes: &[NetClass],
    rules: Option<&RuleTable>,
    checked: Option<&DrcRules>,
    path: PathBuf,
) -> LengthMatchingFacts {
    let groups = length_match::report(board)
        .into_iter()
        .map(|report| {
            let applied = length_match::applied_skew(board, &report.group, checked);
            group_row(board, classes, rules, report, applied)
        })
        .collect();
    let mut nets: Vec<String> = board
        .nets
        .iter()
        .filter(|n| n.number != 0 && !n.name.is_empty())
        .map(|n| n.name.clone())
        .collect();
    nets.sort();
    nets.dedup();
    LengthMatchingFacts {
        board: path,
        read_only: board.unknown.newer_minor_source.is_some(),
        groups,
        nets,
        routing: Vec::new(),
    }
}

/// One group's row: its members, and its spread against the skew `applied`
/// holds it to, the check's pick (#4454).
fn group_row(
    board: &PcbBoard,
    classes: &[NetClass],
    rules: Option<&RuleTable>,
    report: length_match::GroupReport,
    applied: Option<AppliedSkew>,
) -> LengthGroupRow {
    LengthGroupRow {
        spread: (applied.as_ref()).and_then(|a| report.skew_against(a.skew_mm)),
        spread_mm: report.spread_mm(),
        skew_mm: report.group.skew_mm,
        applied_skew_mm: applied.as_ref().map(|a| a.skew_mm),
        skew_rule: (applied.as_ref())
            .and_then(|a| a.source.rule_name())
            .map(str::to_string),
        uuid: report.group.uuid,
        has_rule: rules.is_some_and(|t| t.row(&report.group.rule_name()).is_some()),
        rule: report.group.rule_name(),
        name: report.group.name,
        target_mm: report.group.target_mm,
        tolerance_mm: report.group.tolerance_mm,
        topology: report.group.topology,
        members: report
            .members
            .into_iter()
            .map(|m| LengthMemberRow {
                pair: pair_of_net(board, classes, &m.net),
                net: m.net,
                length_mm: m.length_mm,
                delta_mm: m.delta_mm,
                status: m.status,
            })
            .collect(),
    }
}

/// The name of the differential pair the net called `net` is half of.
fn pair_of_net(board: &PcbBoard, classes: &[NetClass], net: &str) -> Option<String> {
    let number = board
        .nets
        .iter()
        .find(|n| n.name == net && n.number != 0)?
        .number;
    let pair = diff_pair_of(board, classes, number)?;
    let name = |wanted: u32| {
        board
            .nets
            .iter()
            .find(|n| n.number == wanted)
            .map(|n| n.name.as_str())
    };
    Some(pair_name(name(pair.positive)?, name(pair.negative)?))
}

/// Whether `msg` can change the length report: an edit, or a move to
/// another tab or panel. Typing, picking, folding, filtering, dragging and
/// the delete confirm change only the views' own state, so the report is
/// not rebuilt for them; a change made elsewhere reaches it through
/// `after_board_change` and the panel context rebuild.
fn rebuilds_facts(msg: &LengthMatchingMsg) -> bool {
    use LengthMatchingMsg as M;
    match msg {
        M::TabOpened
        | M::PanelShown
        | M::FieldSubmitted(_)
        | M::TopologyPicked { .. }
        | M::RulesOpened(_)
        | M::MemberShown { .. }
        | M::MemberDropped(_)
        | M::NetAdded { .. }
        | M::MemberRemoved { .. }
        | M::GroupAdded
        | M::GroupDeleted(_) => true,
        M::FilterPicked(_)
        | M::GroupToggled(_)
        | M::GroupPicked(_)
        | M::MemberClicked { .. }
        | M::FieldTyped { .. }
        | M::RuleTyped { .. }
        | M::MemberDragged { .. }
        | M::DragEnded
        | M::GroupDeleteAsked(_)
        | M::DeleteRuleToggled(_)
        | M::GroupDeleteCancelled => false,
    }
}

impl Signex {
    pub(crate) fn handle_length_matching(&mut self, msg: LengthMatchingMsg) -> Task<Message> {
        use LengthMatchingMsg as M;
        let board = self
            .document_view
            .panel_ctx
            .length_matching
            .as_ref()
            .map(|facts| facts.board.clone());
        let ui = &mut self.document_view.panel_ctx.length_matching_ui;
        if let Some(board) = &board {
            ui.follow(board);
        }
        // What the drop and the confirm act on, before `apply` clears it.
        let (dragged, asked) = (ui.dragging.clone(), ui.deleting);
        ui.apply(&msg);
        let rebuild = rebuilds_facts(&msg);
        let task = match (msg, board) {
            (M::TabOpened, _) => {
                self.open_board_page_tab(TabKind::LengthMatching);
                Task::none()
            }
            (M::PanelShown, _) => self.show_panel(PanelKind::LengthMatching),
            (M::FieldSubmitted(field), Some(board)) => {
                self.submit_length_field(&board, field);
                Task::none()
            }
            (M::TopologyPicked { group, topology }, Some(board)) => {
                self.edit_length_group(&board, group, |edit, _| {
                    edit.topology = Some(topology);
                });
                Task::none()
            }
            (M::NetAdded { group, net }, Some(board)) => {
                self.edit_length_group(&board, group, |edit, members| {
                    let mut members = members.to_vec();
                    members.push(net);
                    edit.members = Some(members);
                });
                Task::none()
            }
            (M::MemberRemoved { group, net }, Some(board)) => {
                self.edit_length_group(&board, group, |edit, members| {
                    edit.members = Some(members.iter().filter(|m| **m != net).cloned().collect());
                });
                Task::none()
            }
            (M::GroupAdded, Some(board)) => {
                self.add_length_group(&board);
                Task::none()
            }
            (M::GroupDeleted(group), Some(board)) => {
                let also_rule = asked.is_some_and(|a| a.group == group && a.also_rule);
                self.delete_length_group(&board, group, also_rule);
                Task::none()
            }
            (M::MemberDropped(group), Some(board)) => {
                if let Some(drag) = dragged.filter(|d| d.from != group) {
                    self.edit_length_group(&board, group, |edit, members| {
                        let mut members = members.to_vec();
                        members.push(drag.net);
                        edit.members = Some(members);
                    });
                }
                Task::none()
            }
            (M::MemberClicked { net, .. }, Some(board)) => {
                self.highlight_length_member(&board, &net);
                Task::none()
            }
            (M::MemberShown { net }, Some(board)) => {
                self.show_length_member(&board, &net);
                Task::none()
            }
            (M::RulesOpened(group), Some(_)) => self.open_length_group_rule(group),
            _ => Task::none(),
        };
        if rebuild {
            self.document_view.panel_ctx.length_matching = self.length_matching_facts();
        }
        task
    }

    /// A left release anywhere ends a member drag (#3519). One let go
    /// over a group was dropped there first, by that group's own release.
    pub(crate) fn end_length_member_drag(&mut self) {
        self.document_view.panel_ctx.length_matching_ui.dragging = None;
    }

    /// The groups of the board in view, on its PCB tab or its Length
    /// Matching tab; `None` without one.
    pub(crate) fn length_matching_facts(&self) -> Option<LengthMatchingFacts> {
        let docs = &self.document_state;
        let tab = docs.tabs.get(docs.active_tab)?;
        if !matches!(tab.kind, TabKind::Pcb | TabKind::LengthMatching) {
            return None;
        }
        let board = docs.pcb_board(&tab.path)?;
        // The project's rule table only matters when there are groups.
        let rules = (!board.options.length_groups.is_empty())
            .then(|| self.length_rules_table())
            .flatten();
        // The rules a check applies, for a group a written rule holds to a
        // skew (#4454); only a group with no skew of its own reads them.
        let checked = (board.options.length_groups.iter())
            .any(|g| g.skew_mm.is_none())
            .then(|| docs.board_design_rules(&tab.path, board).ok())
            .flatten();
        let mut facts = facts_of(
            board,
            self.board_net_classes(&tab.path),
            rules.as_ref(),
            checked.as_ref().map(|(rules, _)| rules),
            tab.path.clone(),
        );
        facts.routing = self
            .board_routing_nets(&tab.path)
            .into_iter()
            .filter_map(|net| board.nets.iter().find(|n| n.number == net))
            .map(|n| n.name.clone())
            .collect();
        Some(facts)
    }

    /// Edit the group `uuid`: `fill` sets the fields of the edit from the
    /// group's members.
    fn edit_length_group(
        &mut self,
        board: &Path,
        uuid: uuid::Uuid,
        fill: impl FnOnce(&mut GroupEdit, &[String]),
    ) {
        let Some(facts) = self.document_view.panel_ctx.length_matching.as_ref() else {
            return;
        };
        let Some(group) = facts.group(uuid) else {
            return;
        };
        let members: Vec<String> = group.members.iter().map(|m| m.net.clone()).collect();
        let mut edit = GroupEdit {
            name: group.name.clone(),
            ..GroupEdit::default()
        };
        fill(&mut edit, &members);
        if let Err(why) = self.set_length_group_on(board, &edit) {
            self.refuse_length_edit(why);
        }
    }

    /// Enter in the picked group's Name, Target, Tolerance or Skew (an empty
    /// Skew clears it).
    fn submit_length_field(&mut self, board: &Path, field: LengthField) {
        if !field.is_group_field() {
            return;
        }
        let ui = &self.document_view.panel_ctx.length_matching_ui;
        let (Some(text), Some(group)) = (ui.drafts.get(&field).cloned(), ui.current) else {
            return;
        };
        // A skew that is not finite goes to the engine, which refuses it
        // with the board file's wording.
        let length = || {
            let read = if field == LengthField::Skew {
                parse_typed_number(&text)
            } else {
                parse_number(&text)
            };
            read.ok_or_else(|| {
                t!(self.ui_state.i18n, ids::PCB_PRIM_NOT_A_NUMBER, "text" => text.clone())
                    .into_string()
            })
        };
        // An empty Target drops the band of a group that keeps a skew
        // (#4365 item 1); the engine refuses it for one without. An empty
        // Tolerance is not a number, as before.
        let is_empty = text.trim().is_empty();
        let value = match field {
            LengthField::Name => Ok(None),
            LengthField::Skew | LengthField::Target if is_empty => Ok(None),
            _ => length().map(Some),
        };
        let value = match value {
            Ok(value) => value,
            Err(why) => {
                self.refuse_length_edit(why);
                return;
            }
        };
        let rename = text.clone();
        self.edit_length_group(board, group, |edit, _| match field {
            LengthField::Name => edit.rename = Some(rename),
            LengthField::Target if is_empty => edit.clear_band = true,
            LengthField::Target => edit.target_mm = value,
            LengthField::Skew => edit.skew_mm = Some(value),
            _ => edit.tolerance_mm = value,
        });
        self.document_view
            .panel_ctx
            .length_matching_ui
            .drop_drafts(&[field]);
    }

    /// Add Group: the New group row's name with its target and tolerance,
    /// its skew, or both (#4365 item 1). An empty target, tolerance or skew
    /// is left out; the engine refuses a group with neither a band nor a
    /// skew.
    fn add_length_group(&mut self, board: &Path) {
        let ui = &self.document_view.panel_ctx.length_matching_ui;
        let typed = |field| ui.drafts.get(&field).cloned().unwrap_or_default();
        let name = typed(LengthField::NewName);
        let mut values = [None; 3];
        let fields = [
            LengthField::NewTarget,
            LengthField::NewTolerance,
            LengthField::NewSkew,
        ];
        for (value, field) in values.iter_mut().zip(fields) {
            let text = typed(field);
            if text.trim().is_empty() {
                continue;
            }
            // A skew that is not finite goes to the engine, which refuses it
            // with the board file's wording.
            let read = if field == LengthField::NewSkew {
                parse_typed_number(&text)
            } else {
                parse_number(&text)
            };
            let Some(mm) = read else {
                let why = t!(self.ui_state.i18n, ids::PCB_PRIM_NOT_A_NUMBER, "text" => text);
                self.refuse_length_edit(why.into_string());
                return;
            };
            *value = Some(mm);
        }
        let [target_mm, tolerance_mm, skew_mm] = values;
        let edit = GroupEdit {
            name: name.clone(),
            target_mm,
            tolerance_mm,
            skew_mm: skew_mm.map(Some),
            ..GroupEdit::default()
        };
        match self.set_length_group_on(board, &edit) {
            Ok(()) => {
                let made = self.document_state.pcb_board(board).and_then(|b| {
                    let name = name.trim();
                    b.options
                        .length_groups
                        .iter()
                        .find(|g| g.name == name)
                        .map(|g| g.uuid)
                });
                let ui = &mut self.document_view.panel_ctx.length_matching_ui;
                ui.drop_drafts(&[
                    LengthField::NewName,
                    LengthField::NewTarget,
                    LengthField::NewTolerance,
                    LengthField::NewSkew,
                ]);
                if let Some(made) = made {
                    ui.apply(&LengthMatchingMsg::GroupPicked(made));
                }
            }
            Err(why) => self.refuse_length_edit(why),
        }
    }

    fn refuse_length_edit(&self, why: String) {
        self.refuse_primitive_edit(ids::PANELS_PAIRED_LENGTH_MATCHING, why);
    }

    /// Make or change a group of the board at `path` as one undo step.
    pub(crate) fn set_length_group_on(
        &mut self,
        path: &Path,
        edit: &GroupEdit,
    ) -> Result<(), String> {
        self.land_length_groups(path, |board| {
            length_match::set_group(board, edit, uuid::Uuid::now_v7)
        })
    }

    /// Remove the group `name` of the board at `path` as one undo step.
    pub(crate) fn remove_length_group_on(&mut self, path: &Path, name: &str) -> Result<(), String> {
        self.land_length_groups(path, |board| length_match::remove_group(board, name))
    }

    /// The options `build` makes from the board at `path`, landed as one
    /// undo step labelled Length Matching; nothing when they are the same.
    fn land_length_groups(
        &mut self,
        path: &Path,
        build: impl FnOnce(&PcbBoard) -> Result<BoardOptions, LengthGroupRefusal>,
    ) -> Result<(), String> {
        let Some(engine) = self.document_state.board_engine(path) else {
            return Err(crate::app::BoardEditError::NotLoaded(path.to_path_buf()).to_string());
        };
        let board = engine.board();
        if board.unknown.newer_minor_source.is_some() {
            return Err(t!(self.ui_state.i18n, ids::PCB_PRIM_READ_ONLY).into_string());
        }
        let revision = engine.revision();
        let Some(command) = groups_command(board, build)? else {
            return Ok(());
        };
        let label = t!(self.ui_state.i18n, ids::PANELS_PAIRED_LENGTH_MATCHING).into_string();
        let step = CheckedStep {
            label: &label,
            expected_revision: revision,
        };
        self.execute_board_commands(path, vec![command], Some(step))
            .map_err(|error| error.to_string())?;
        self.document_view.panel_ctx.length_matching = self.length_matching_facts();
        Ok(())
    }
}

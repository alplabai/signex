//! Routing the sourcing events of a BOM Studio tab (#2793). A pick rule, a
//! fixed cell, a bulk pick and a change of the approved list are edits of
//! the project's BOM lines: each goes through the project's General history
//! (`apply_bom_alternate`), so it is one undo step, and the tab follows what
//! the project then stores. The view events only change the tab.

use iced::Task;
use signex_engine::ProjectBomCommand;
use signex_i18n::{ids, t};
use signex_output::bom::studio::{CellKey, rule_from_stored};
use signex_types::project::{BomFixedCell, BomPickRule};

use super::{RuleChoice, SourcingEvent};
use crate::app::bom_tab::state::BomStudioTab;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// Route one sourcing event of `id`'s tab. A build off the update thread
    /// follows an edit of the approved list (`sync_bom_studio`).
    pub(in crate::app::bom_tab) fn bom_studio_sourcing(
        &mut self,
        id: ProjectId,
        event: SourcingEvent,
    ) -> Task<Message> {
        match event {
            SourcingEvent::RulePicked { line, rule } => self.bom_rule_picked(id, &line, rule),
            SourcingEvent::CellPicked { line, cell } => self.bom_cell_picked(id, &line, cell),
            SourcingEvent::PartDropped { line, onto } => self.bom_part_dropped(id, &line, onto),
            SourcingEvent::PartRemoved { line, part } => self.bom_part_removed(id, &line, part),
            SourcingEvent::CheapestPickRequested => self.bom_cheapest_picked(id),
            SourcingEvent::PreferredPicked { line, part } => {
                return self.bom_preferred_picked(id, &line, part);
            }
            SourcingEvent::LineOverageEdited { line, text } => {
                return self.bom_line_overage_edited(id, line, text);
            }
            view @ (SourcingEvent::ModePicked(_)
            | SourcingEvent::PartGripPressed { .. }
            | SourcingEvent::BreaksToggled
            | SourcingEvent::DividerPressed
            | SourcingEvent::DividerMoved(_)
            | SourcingEvent::DividerReleased
            | SourcingEvent::PaneToggled) => {
                if let Some(tab) = self.document_view.bom_studio_tabs.get_mut(&id) {
                    follow_view_event(tab, view);
                }
            }
        }
        Task::none()
    }

    /// The key the project stores `line`'s alternates and pick under.
    fn bom_stored_key(&self, id: ProjectId, line: &str) -> Option<String> {
        let tab = self.document_view.bom_studio_tabs.get(&id)?;
        tab.built.as_ref()?.sourcing.line(line)?.stored_key.clone()
    }

    /// Apply one edit as one undo step; a refusal is said in Messages and
    /// changes nothing. `true` when it was not refused.
    pub(super) fn bom_edit(&mut self, id: ProjectId, command: &ProjectBomCommand) -> bool {
        let command = self.bom_in_shown_variant(id, command);
        match self.apply_bom_alternate(id, &command) {
            Ok(_) => true,
            Err(problem) => {
                let words = t!(
                    self.ui_state.i18n,
                    ids::BOM_ALTERNATE_REFUSED,
                    "why" => problem.to_string()
                );
                crate::diagnostics::log_error_line(words.into_string());
                self.sync_diagnostics_panel_ctx();
                false
            }
        }
    }

    /// `command` as an edit of what the tab shows: while a variant other
    /// than Base is shown, it writes that variant's override.
    pub(super) fn bom_in_shown_variant(
        &self,
        id: ProjectId,
        command: &ProjectBomCommand,
    ) -> ProjectBomCommand {
        match self.bom_shown_variant(id) {
            Some(variant) => ProjectBomCommand::InVariant {
                variant,
                edit: Box::new(command.clone()),
            },
            None => command.clone(),
        }
    }

    /// The variant the tab shows, `None` for Base.
    pub(super) fn bom_shown_variant(&self, id: ProjectId) -> Option<String> {
        let tab = self.document_view.bom_studio_tabs.get(&id)?;
        tab.variant
            .clone()
            .filter(|name| !signex_types::project::is_base_variant(name))
    }

    /// Read the rule the project stores for each of `lines` back into the
    /// tab, and write the picks into the lines. The project is the one
    /// place a rule lives, so a refused or leased edit shows as no change.
    fn bom_follow_stored(&mut self, id: ProjectId, lines: &[String]) {
        let variant = self.bom_shown_variant(id);
        let rules: Vec<_> = {
            let Some(project) = self.document_state.project_by_id(id) else {
                return;
            };
            let Some(built) = self
                .document_view
                .bom_studio_tabs
                .get(&id)
                .and_then(|tab| tab.built.as_ref())
            else {
                return;
            };
            lines
                .iter()
                .filter_map(|line| {
                    let key = built.sourcing.line(line)?.stored_key.as_deref()?;
                    let (pick, fixed) = project.data.bom_pick_in(variant.as_deref(), key);
                    Some((line.clone(), rule_from_stored(pick, fixed)))
                })
                .collect()
        };
        let Some(built) = self
            .document_view
            .bom_studio_tabs
            .get_mut(&id)
            .and_then(|tab| tab.built.as_mut())
        else {
            return;
        };
        for (line, rule) in rules {
            built.sourcing.set_rule(&line, rule);
        }
        built.model.apply_sourcing(&built.sourcing);
    }

    fn bom_rule_picked(&mut self, id: ProjectId, line: &str, rule: RuleChoice) {
        let Some(key) = self.bom_stored_key(id, line) else {
            return;
        };
        let command = match rule {
            RuleChoice::PreferredFirst => ProjectBomCommand::SetPick {
                line: key,
                pick: BomPickRule::PreferredFirst,
            },
            RuleChoice::CheapestInStock => ProjectBomCommand::SetPick {
                line: key,
                pick: BomPickRule::CheapestInStock,
            },
            RuleChoice::Fixed => {
                let variant = self.bom_shown_variant(id);
                let remembered = self
                    .document_state
                    .project_by_id(id)
                    .is_some_and(|project| {
                        project
                            .data
                            .bom_pick_in(variant.as_deref(), &key)
                            .1
                            .is_some()
                    });
                if remembered {
                    ProjectBomCommand::SetPick {
                        line: key,
                        pick: BomPickRule::Fixed,
                    }
                } else if let Some(cell) = self.bom_current_cell(id, line) {
                    ProjectBomCommand::FixCell { line: key, cell }
                } else {
                    return;
                }
            }
        };
        if self.bom_edit(id, &command) {
            self.bom_follow_stored(id, &[line.to_string()]);
        }
    }

    /// The cell `line` buys from now, as a stored cell.
    fn bom_current_cell(&self, id: ProjectId, line: &str) -> Option<BomFixedCell> {
        let built = self
            .document_view
            .bom_studio_tabs
            .get(&id)?
            .built
            .as_ref()?;
        let cell = built.sourcing.pick(line)?.cell.as_ref()?;
        Some(BomFixedCell {
            mpn: cell.mpn.clone(),
            distributor: cell.distributor.clone(),
            unknown: Default::default(),
        })
    }

    fn bom_cell_picked(&mut self, id: ProjectId, line: &str, cell: CellKey) {
        let Some(key) = self.bom_stored_key(id, line) else {
            return;
        };
        let command = ProjectBomCommand::FixCell {
            line: key,
            cell: BomFixedCell {
                mpn: cell.mpn,
                distributor: cell.distributor,
                unknown: Default::default(),
            },
        };
        if self.bom_edit(id, &command) {
            self.bom_follow_stored(id, &[line.to_string()]);
        }
    }

    /// "Pick cheapest in stock" for the ticked lines: each takes the cell it
    /// would choose, fixed, all in one undo step. A ticked line with no
    /// cell in stock is left as it was.
    fn bom_cheapest_picked(&mut self, id: ProjectId) {
        let Some(bulk) = self.document_view.bom_studio_tabs.get(&id).and_then(|tab| {
            let built = tab.built.as_ref()?;
            Some(built.sourcing.cheapest_for(&tab.checked))
        }) else {
            return;
        };
        let (mut cells, mut lines) = (Vec::new(), Vec::new());
        for pick in bulk {
            let Some(key) = self.bom_stored_key(id, &pick.id) else {
                continue;
            };
            cells.push((
                key,
                BomFixedCell {
                    mpn: pick.cell.mpn,
                    distributor: pick.cell.distributor,
                    unknown: Default::default(),
                },
            ));
            lines.push(pick.id);
        }
        if cells.is_empty() {
            return;
        }
        if self.bom_edit(id, &ProjectBomCommand::FixCells { cells }) {
            self.bom_follow_stored(id, &lines);
        }
    }

    /// The held part of `line` was dropped on the part at `onto`: it takes
    /// that place among the line's alternates.
    fn bom_part_dropped(&mut self, id: ProjectId, line: &str, onto: usize) {
        let Some(tab) = self.document_view.bom_studio_tabs.get_mut(&id) else {
            return;
        };
        let Some((held, from)) = tab.sourcing.part_drag.take() else {
            return;
        };
        if held != line || from == onto {
            return;
        }
        let Some(sourced) = tab.built.as_ref().and_then(|b| b.sourcing.line(line)) else {
            return;
        };
        let (Some(key), Some(row)) = (
            sourced.stored_key.clone(),
            sourced.facts.get(from).and_then(|facts| facts.row.clone()),
        ) else {
            return;
        };
        let last = onto.min(sourced.facts.len().saturating_sub(1));
        // The place among the alternates: the own part is no alternate, so a
        // drop on it is the first place.
        let position = sourced.facts[..=last]
            .iter()
            .filter(|facts| facts.row.is_some())
            .count()
            .max(1);
        let command = ProjectBomCommand::MoveAlternate {
            line: key,
            row,
            position,
        };
        self.bom_edit(id, &command);
    }

    fn bom_part_removed(&mut self, id: ProjectId, line: &str, part: usize) {
        let Some(sourced) = self
            .document_view
            .bom_studio_tabs
            .get(&id)
            .and_then(|tab| tab.built.as_ref())
            .and_then(|built| built.sourcing.line(line))
        else {
            return;
        };
        let (Some(key), Some(row)) = (
            sourced.stored_key.clone(),
            sourced.facts.get(part).and_then(|facts| facts.row.clone()),
        ) else {
            return;
        };
        self.bom_edit(id, &ProjectBomCommand::RemoveAlternate { line: key, row });
    }
}

/// The events that change only the tab.
fn follow_view_event(tab: &mut BomStudioTab, event: SourcingEvent) {
    let view = &mut tab.sourcing;
    match event {
        SourcingEvent::ModePicked(mode) => {
            view.mode = mode;
            tab.menu = None;
        }
        SourcingEvent::PartGripPressed { line, part } => view.part_drag = Some((line, part)),
        SourcingEvent::BreaksToggled => view.breaks_open = !view.breaks_open,
        SourcingEvent::DividerPressed => view.divider_held = true,
        SourcingEvent::DividerMoved(from_top) => {
            if view.divider_held {
                view.move_divider(from_top);
            }
        }
        SourcingEvent::DividerReleased => view.divider_held = false,
        SourcingEvent::PaneToggled => view.collapsed = !view.collapsed,
        SourcingEvent::RulePicked { .. }
        | SourcingEvent::CellPicked { .. }
        | SourcingEvent::PartDropped { .. }
        | SourcingEvent::PartRemoved { .. }
        | SourcingEvent::CheapestPickRequested
        | SourcingEvent::PreferredPicked { .. }
        | SourcingEvent::LineOverageEdited { .. } => {}
    }
}

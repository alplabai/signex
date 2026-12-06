//! The Preferred radio of the Sourcing pane (decision 1: a line's parts live
//! in the schematic). Making an approved part the preferred one is an MPN
//! edit of every part of the line, through the edits' own commit path
//! (`bom_write_line_field`: one undo step across the sheets), followed by one
//! step of the project's General history: the list follows the MPN
//! (`MoveList`), the old preferred part takes the new one's place in it
//! (`AddAlternate`, `MoveAlternate`) and the new one leaves it. The old part
//! needs a library row to be listed, so a swap that cannot list it is
//! refused before anything changes, as is a swap in a variant view (the
//! sheet's MPN applies to every variant) and one on a line named by its
//! library row (its MPN comes from the library part). See
//! docs/BOM_STUDIO.md, "The Preferred radio".

use iced::Task;
use signex_engine::ProjectBomCommand;
use signex_i18n::{ids, t};
use signex_output::bom::studio::StudioLine;
use signex_types::project::bom_mpn_key;

use crate::app::bom_tab::edit::{EditField, id_after_mpn};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::extension::EditKind;

/// A row of an open library: its key and MPN.
struct LibraryRow {
    key: String,
    mpn: String,
}

/// What a swap changes, worked out before anything is.
struct Swap {
    line: StudioLine,
    /// The key the project stores the line's list under.
    key: String,
    /// The key once the new MPN names the line, for a line named by its MPN.
    next_key: Option<String>,
    new_row: String,
    new_mpn: String,
    /// The part that was preferred: its MPN and the library row it is listed
    /// as; `None` for a line with no part of its own.
    old: Option<(String, String)>,
    /// The new part's place among the alternates, 1 being the first.
    position: usize,
    /// The old part is in the list already.
    is_old_listed: bool,
}

impl Swap {
    /// The project's side of the swap as one command.
    fn command(&self) -> ProjectBomCommand {
        let mut steps = Vec::new();
        let at = match &self.next_key {
            Some(next) => {
                steps.push(ProjectBomCommand::MoveList {
                    from: self.key.clone(),
                    to: next.clone(),
                });
                next.clone()
            }
            None => self.key.clone(),
        };
        if let Some((_, row)) = self.old.as_ref().filter(|_| !self.is_old_listed) {
            steps.push(ProjectBomCommand::AddAlternate {
                line: at.clone(),
                row: row.clone(),
            });
            steps.push(ProjectBomCommand::MoveAlternate {
                line: at.clone(),
                row: row.clone(),
                position: self.position,
            });
        }
        steps.push(ProjectBomCommand::RemoveAlternate {
            line: at,
            row: self.new_row.clone(),
        });
        ProjectBomCommand::Steps(steps)
    }
}

impl Signex {
    /// Every row of every open library.
    fn bom_library_rows(&self) -> Vec<LibraryRow> {
        self.library
            .open_libraries
            .iter()
            .flat_map(|open| {
                open.tables.values().flatten().map(move |row| LibraryRow {
                    key: format!("{}/{}", open.library_id, row.row_id),
                    mpn: row.primary_mpn.mpn.trim().to_string(),
                })
            })
            .collect()
    }

    /// The radio of the approved part `part` of line `line`: it becomes the
    /// line's preferred part. A refusal says why in Messages and changes
    /// nothing.
    pub(super) fn bom_preferred_picked(
        &mut self,
        id: ProjectId,
        line: &str,
        part: usize,
    ) -> Task<Message> {
        // The sheet's MPN is the same for every variant: only Base changes it.
        if self.bom_shown_variant(id).is_some() {
            crate::diagnostics::log_warning(
                t!(self.ui_state.i18n, ids::BOM_STUDIO_PREFER_NEEDS_BASE).into_string(),
            );
            return Task::none();
        }
        let Some(swap) = self.bom_plan_swap(id, line, part) else {
            return Task::none();
        };
        // Everything that can refuse is asked before the sheets change.
        if self.refuse_if_project_leased(id, EditKind::Edit).is_some() {
            return Task::none();
        }
        let command = self.bom_in_shown_variant(id, &swap.command());
        let trial = self.document_state.project_by_id(id).map(|project| {
            let mut data = project.data.clone();
            command.apply(&mut data)
        });
        match trial {
            Some(Ok(())) => {}
            Some(Err(problem)) => {
                let words = t!(
                    self.ui_state.i18n,
                    ids::BOM_ALTERNATE_REFUSED,
                    "why" => problem.to_string()
                );
                crate::diagnostics::log_error_line(words.into_string());
                self.sync_diagnostics_panel_ctx();
                return Task::none();
            }
            None => return Task::none(),
        }
        if !self.bom_write_line_field(id, &swap.line, EditField::Mpn, &swap.new_mpn) {
            return Task::none();
        }
        self.bom_edit(id, &swap.command());
        if let (Some(next), Some(tab)) = (
            &swap.next_key,
            self.document_view.bom_studio_tabs.get_mut(&id),
        ) {
            tab.selected = Some(next.clone());
        }
        self.bom_say_swapped(&swap);
        self.request_bom_studio_build(id)
    }

    /// What `part` of `line` becoming preferred would change; `None`, with a
    /// Messages line when it is a refusal, when there is nothing to do.
    fn bom_plan_swap(&self, id: ProjectId, line: &str, part: usize) -> Option<Swap> {
        let found = self.bom_edit_line(id, line)?;
        let built = self
            .document_view
            .bom_studio_tabs
            .get(&id)?
            .built
            .as_ref()?;
        let sourced = built.sourcing.line(line)?;
        // The line's own part is preferred already.
        let new_row = sourced.facts.get(part)?.row.clone()?;
        let Some(key) = sourced.stored_key.clone() else {
            crate::diagnostics::log_warning(
                t!(self.ui_state.i18n, ids::BOM_STUDIO_ADD_NO_KEY).into_string(),
            );
            return None;
        };
        let rows = self.bom_library_rows();
        let Some(new_mpn) = rows
            .iter()
            .find(|row| row.key == new_row)
            .map(|row| row.mpn.clone())
            .filter(|mpn| !mpn.is_empty())
        else {
            let named = sourced.sourcing.parts[part].mpn.clone();
            self.bom_warn(ids::BOM_STUDIO_PREFER_NO_ROW, &named, "");
            return None;
        };
        let old_mpn = found
            .mpn
            .as_deref()
            .map(str::trim)
            .filter(|mpn| !mpn.is_empty())
            .map(str::to_string);
        if old_mpn
            .as_deref()
            .is_some_and(|old| bom_mpn_key(old) == bom_mpn_key(&new_mpn))
        {
            return None;
        }
        let old = match old_mpn {
            None => None,
            Some(mpn) => {
                let listed = rows.iter().find(|row| {
                    row.key != new_row
                        && row.key != key
                        && bom_mpn_key(&row.mpn) == bom_mpn_key(&mpn)
                });
                let Some(listed) = listed else {
                    self.bom_warn(ids::BOM_STUDIO_PREFER_OLD_UNLISTED, &new_mpn, &mpn);
                    return None;
                };
                Some((mpn, listed.key.clone()))
            }
        };
        let position = sourced.facts[..part]
            .iter()
            .filter(|facts| facts.row.is_some())
            .count()
            + 1;
        let is_old_listed = old.as_ref().is_some_and(|(_, row)| {
            sourced
                .facts
                .iter()
                .any(|facts| facts.row.as_deref() == Some(row.as_str()))
        });
        Some(Swap {
            next_key: id_after_mpn(&found.id, &new_mpn),
            line: found,
            key,
            new_row,
            new_mpn,
            old,
            position,
            is_old_listed,
        })
    }

    /// A refusal of a swap: `new` and `old` are the MPNs it names.
    fn bom_warn(&self, id: signex_i18n::MessageId, new: &str, old: &str) {
        let words = t!(
            self.ui_state.i18n,
            id,
            "new" => new.to_string(),
            "old" => old.to_string()
        );
        crate::diagnostics::log_warning(words.into_string());
    }

    /// Say in Messages what the swap changed.
    fn bom_say_swapped(&self, swap: &Swap) {
        let done = t!(
            self.ui_state.i18n,
            ids::BOM_STUDIO_PREFER_DONE,
            "new" => swap.new_mpn.clone(),
            "line" => swap.line.value.clone()
        );
        crate::diagnostics::log_info(done.into_string());
        if let Some((old, _)) = &swap.old {
            let listed = t!(
                self.ui_state.i18n,
                ids::BOM_STUDIO_PREFER_DONE_LISTED,
                "old" => old.clone(),
                "new" => swap.new_mpn.clone()
            );
            crate::diagnostics::log_info(listed.into_string());
        }
    }
}

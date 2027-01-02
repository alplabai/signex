//! Values typed for a sheet and not entered yet (title block, sheet
//! variables, notes, zones, a timing diagram's Source, a drawing's number
//! boxes). The typed text is the interface's (ADR-0006, H7): it says which
//! sheets have some and hands each value over. Which of them land with a save,
//! a close or an export, what landing one does to the sheet, and what a
//! recovery copy holds of one is decided here.

use std::path::{Path, PathBuf};

use signex_engine::{Command, DocumentPatch};
use signex_types::schematic::TextProbe;

use super::{DocumentState, ProjectId};
use crate::app::core::event::{Notice, engine_notices};
use crate::app::core::rail_rename::RailRename;
use crate::autosave::DocStamp;

/// The command that writes one named document.
const SAVE: &str = "save_document";

/// Whether `command` first writes the person's typed timing source on the
/// sheet it acts on, as its own undo step: the operand edits of timing
/// diagrams, a delete by ids and an agent's save (#3522). The edit then
/// applies over the typed text instead of being overwritten by it later.
/// `apply_edits` lands every sheet's drafts itself, after its revision
/// checks (`agent_edits::apply`, #3577).
pub(crate) fn lands_timing_source_first(command: &str) -> bool {
    matches!(
        command,
        "place_timing_diagram" | "set_timing_diagram" | "delete_selection" | SAVE
    )
}

/// The sheets whose typed values land before a request runs.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct LandsFirst {
    /// Its drawing value, committed or put back as the person's own Save
    /// would (#3231).
    pub(crate) drawing_value: Option<PathBuf>,
    /// Its timing source (#3522).
    pub(crate) timing_source: Option<PathBuf>,
}

/// What handing a typed value to its sheet did, for the Messages panel.
#[derive(Debug, Default)]
#[must_use = "what the sheet said is shown"]
pub(crate) struct ValueLanded {
    pub(crate) notices: Vec<Notice>,
    /// The line of a value that did not land.
    pub(crate) dropped: Option<String>,
}

/// What ending a typed drawing value did.
#[derive(Debug)]
#[must_use = "a sheet that went back is repainted"]
pub(crate) enum DrawingValueEnd {
    /// It landed as one undo step, or there was none open in the sheet.
    Landed,
    /// The sheet went back to the value from before the edit.
    PutBack(Option<DocumentPatch>),
}

/// A recovery copy of a sheet to write.
#[derive(Debug)]
pub(crate) struct SheetCopy {
    pub(crate) stamp: DocStamp,
    pub(crate) bytes: Vec<u8>,
}

impl DocumentState {
    /// Whether a value typed for `sheet` has a sheet to land on. One typed
    /// for a sheet no longer held is dropped.
    pub(crate) fn takes_typed_values(&self, sheet: &Path) -> bool {
        self.engines.contains_key(sheet)
    }

    /// Of the sheets in `typed`, those that are no longer held.
    pub(crate) fn typed_sheets_gone(&self, mut typed: Vec<PathBuf>) -> Vec<PathBuf> {
        typed.retain(|sheet| !self.takes_typed_values(sheet));
        typed
    }

    /// The power rail renames, waiting or running, of sheets no longer held.
    pub(crate) fn rail_renames_gone(&self) -> Vec<RailRename> {
        let rails = &self.rail_rename;
        let running = rails.running.as_ref().map(|r| &r.rename);
        (rails.queue.iter())
            .chain(running)
            .filter(|rename| !self.takes_typed_values(&rename.sheet))
            .cloned()
            .collect()
    }

    /// Of the sheets in `typed`, those that land before `project` is closed,
    /// for good or to be opened again: every one that may close with it
    /// ([`Self::sheet_may_close_with`]).
    pub(crate) fn typed_sheets_of_project(
        &self,
        mut typed: Vec<PathBuf>,
        project: ProjectId,
    ) -> Vec<PathBuf> {
        typed.retain(|sheet| self.sheet_may_close_with(sheet, project));
        typed
    }

    /// Of the sheets in `typed`, those that land before `anchor` is read by
    /// an export or a check: its own, and every one of its project.
    pub(crate) fn typed_sheets_read_with(
        &self,
        mut typed: Vec<PathBuf>,
        anchor: &Path,
    ) -> Vec<PathBuf> {
        let project = self.document_project(anchor).map(|project| project.id);
        typed.retain(|sheet| {
            sheet == anchor || project.is_some_and(|id| self.is_document_of(sheet, id))
        });
        typed
    }

    fn is_document_of(&self, sheet: &Path, project: ProjectId) -> bool {
        (self.document_project(sheet)).is_some_and(|owner| owner.id == project)
    }

    /// Which typed values land before `command` runs for a client. `named`
    /// is the document it names. Without one a timing source is that of
    /// `in_view`, the sheet in view.
    pub(crate) fn typed_values_before(
        &self,
        command: &str,
        named: impl FnOnce() -> Option<PathBuf>,
        in_view: Option<&Path>,
    ) -> LandsFirst {
        if !lands_timing_source_first(command) {
            return LandsFirst::default();
        }
        let named = named();
        LandsFirst {
            drawing_value: named.clone().filter(|_| command == SAVE),
            timing_source: named.or_else(|| in_view.map(Path::to_path_buf)),
        }
    }

    /// Run the command a typed value became on `sheet`, which need not be in
    /// view. The step is in the sheet's history: undo back to the save point
    /// clears the mark.
    pub(crate) fn land_typed_value(&mut self, sheet: &Path, command: Command) -> ValueLanded {
        let Some(engine) = self.engines.get_mut(sheet) else {
            return ValueLanded {
                notices: Vec::new(),
                dropped: Some(format!(
                    "A pending edit of {} was dropped: the sheet is no longer open.",
                    sheet.display()
                )),
            };
        };
        let result = engine.execute(command);
        let notices = engine_notices(engine);
        let dropped = match result {
            Ok(result) => {
                if result.changed {
                    self.mark_history_edit_dirty(sheet);
                }
                None
            }
            Err(error) => Some(format!(
                "A pending edit on {} could not be applied: {error}",
                sheet.display()
            )),
        };
        ValueLanded { notices, dropped }
    }

    /// Whether `sheet` shows a typed drawing value its history has no step
    /// for yet.
    pub(crate) fn shows_typed_drawing_value(&self, sheet: &Path) -> bool {
        (self.engines.get(sheet)).is_some_and(|engine| engine.live_edit_drawing().is_some())
    }

    /// End the drawing value typed on `sheet`. `lands`: its text reads and
    /// nothing refuses the edit. Otherwise the sheet goes back: a value that
    /// does not read never commits the last one that did.
    pub(crate) fn end_drawing_value(&mut self, sheet: &Path, lands: bool) -> DrawingValueEnd {
        if !lands && self.shows_typed_drawing_value(sheet) {
            return DrawingValueEnd::PutBack(self.put_back_drawing_value(sheet));
        }
        if let Some(engine) = self.engines.get_mut(sheet) {
            engine.commit_live_edit();
            self.mark_history_edit_dirty(sheet);
        }
        DrawingValueEnd::Landed
    }

    /// Put `sheet` back as it was before the drawing value typed on it.
    pub(crate) fn put_back_drawing_value(&mut self, sheet: &Path) -> Option<DocumentPatch> {
        let pair = self.engines.get_mut(sheet)?.cancel_live_edit()?;
        Some(pair.document)
    }

    /// The recovery copy `sheet` is due, `None` when the last one still
    /// holds. A value still being typed is not an edit yet: the copy holds
    /// the sheet without it, stamped by content because the revision moves
    /// with each keystroke and does not move again on the commit (#2768).
    pub(crate) fn sheet_copy_due(
        &self,
        sheet: &Path,
        measure: impl FnMut(&TextProbe<'_>) -> Option<f64>,
    ) -> Option<Result<SheetCopy, String>> {
        let engine = self.engines.get(sheet)?;
        if engine.live_edit_drawing().is_some() {
            let bytes = match engine.serialize_committed_with_extents(measure) {
                Ok(text) => text.into_bytes(),
                Err(error) => return Some(Err(error.to_string())),
            };
            let stamp = DocStamp::of_bytes(&bytes);
            let due = self.autosave.needs_write(sheet, stamp);
            return due.then_some(Ok(SheetCopy { stamp, bytes }));
        }
        let stamp = DocStamp {
            revision: engine.revision(),
        };
        if !self.autosave.needs_write(sheet, stamp) {
            return None;
        }
        Some(match engine.serialize_with_extents(measure) {
            Ok(text) => Ok(SheetCopy {
                stamp,
                bytes: text.into_bytes(),
            }),
            Err(error) => Err(format!("{error:#}")),
        })
    }

    /// The sheet at `old` is now at `new`: the channel it shows, a power rail
    /// rename waiting on its reads, its preview and its engine go with it. The
    /// typed values kept in the interface are the caller's to move.
    pub(crate) fn rekey_sheet(&mut self, old: &Path, new: &Path) {
        // The channel the sheet shows goes with it (#2737).
        self.rekey_channel_view(old, new);
        // Left at the old path the rename would be refused (#3320).
        self.rekey_rail_renames(old, new);
        // Before the engine moves: dropping it at the old path drops its preview.
        self.rekey_preview(old, new);
        if let Some(mut engine) = self.remove_engine(old) {
            // `Engine::save` writes to its own path; leaving the old one
            // would write the renamed sheet back under its old filename.
            engine.set_path(Some(new.to_path_buf()));
            self.insert_engine(new.to_path_buf(), engine);
        }
    }
}

#[cfg(test)]
#[path = "typed_sheet_values_tests.rs"]
mod tests;

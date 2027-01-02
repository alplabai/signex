//! What a symbol's or footprint's save leaves in the document state once its
//! write ended: whether the draft counts as saved, which library rows are
//! still owed, and what a failed or stopped save keeps. The app side
//! (`dispatch/library/editor/primitive_save.rs`) words it, refreshes the
//! libraries and starts what follows.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use super::DocumentState;
use crate::persist::{PrimitiveWritten, WrittenContainer};

/// How a written container was settled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SettledPrimitive {
    /// The editor the save was taken from is still the open one. `false`:
    /// it was closed, reopened or restored while the write ran, and the
    /// document open now was left as it is.
    pub(crate) edited_in_place: bool,
    /// The rows the file itself goes on owing: an editor that is still open
    /// carries them, so then there are none.
    pub(crate) file_owes: Vec<Uuid>,
}

impl DocumentState {
    /// Whether the editor at `path` is the one the save of `generation` was
    /// taken from. Only that editor is the save's to settle.
    pub(crate) fn is_primitive_saved_from(&self, path: &Path, generation: u64) -> bool {
        self.primitive_save_generation(path) == Some(generation)
    }

    /// The save of `generation` is on disk at `path`; a Save As came
    /// `from` another file. What an earlier failure left is over.
    pub(crate) fn primitive_write_landed(
        &mut self,
        path: &Path,
        generation: u64,
        from: Option<&Path>,
    ) {
        self.document_saves.clear_failure(path);
        // The repair is on disk now: the draft takes edits again.
        if let Some(editor) = self.symbol_editors.get_mut(path)
            && editor.draft.save_generation == generation
        {
            editor.draft.repair_written();
        }
        // A Save As moved the draft off `from`: a failure recorded there (a
        // save refused over a changed file) is not its own.
        if let Some(from) = from
            && !self.symbol_editors.contains_key(from)
            && !self.footprint_editors.contains_key(from)
        {
            self.document_saves.clear_failure(from);
        }
    }

    /// Settle the document at `path` with what the save of `generation`
    /// wrote. `undocked`: the documents an undocked window shows.
    pub(crate) fn settle_written_primitive(
        &mut self,
        path: &Path,
        generation: u64,
        written: PrimitiveWritten,
        undocked: &HashSet<PathBuf>,
    ) -> SettledPrimitive {
        // The bytes landed, but the baseline, versions and dirty state of an
        // editor that replaced the saved one are not this save's to set.
        let edited_in_place = self.is_primitive_saved_from(path, generation);
        if edited_in_place {
            self.settle_saved_editor(path, written, undocked);
            return SettledPrimitive {
                edited_in_place,
                file_owes: Vec::new(),
            };
        }
        self.pay_debt_of_replacement(path, &written.cascade_owed, undocked);
        SettledPrimitive {
            edited_in_place,
            file_owes: written.cascade_owed,
        }
    }

    /// The editor the snapshot came from takes the written baseline and
    /// versions, and is marked clean unless it was edited meanwhile.
    fn settle_saved_editor(
        &mut self,
        path: &Path,
        written: PrimitiveWritten,
        undocked: &HashSet<PathBuf>,
    ) {
        let PrimitiveWritten {
            file,
            versions,
            cascade_owed: owed,
            ..
        } = written;
        let owes_rows = !owed.is_empty();
        let edited_since = match file {
            WrittenContainer::Symbol(saved) => self.symbol_editors.get_mut(path).map(|editor| {
                // Every undo step takes the bump too, so the saved depth
                // still reproduces the file (#3935).
                editor.draft.take_saved_versions(&versions);
                editor.draft.baseline = saved;
                editor.draft.cascade_owed = owed;
                editor.is_dirty()
            }),
            WrittenContainer::Footprint(saved) => {
                self.footprint_editors.get_mut(path).map(|editor| {
                    editor.draft.take_saved_versions(&versions);
                    editor.draft.take_saved_models(&saved.models);
                    editor.draft.baseline = saved;
                    editor.draft.is_baseline_saved = true;
                    editor.draft.cascade_owed = owed;
                    editor.is_dirty()
                })
            }
        };
        // Rows a failed cascade left behind are an unsaved obligation: the
        // tab dot, the close prompt and the quit guard cover it, and the
        // prompt's Save is the retry.
        match edited_since {
            Some(_) if owes_rows => self.mark_primitive_owes_rows(path),
            Some(false) => self.mark_primitive_clean(path, undocked),
            Some(true) => self.release_save_hold(path),
            None => {}
        }
    }

    /// The write finished for an editor that was replaced meanwhile. If the
    /// replacement was handed the debt this write paid, drop what is paid,
    /// and let it read clean when that debt was all that kept it unsaved.
    /// Edits it holds stay unsaved (#2004).
    fn pay_debt_of_replacement(
        &mut self,
        path: &Path,
        still_owed: &[Uuid],
        undocked: &HashSet<PathBuf>,
    ) {
        let is_settled = if let Some(editor) = self.symbol_editors.get_mut(path) {
            let draft = &mut editor.draft;
            pay_rows(&mut draft.cascade_owed, still_owed)
                && draft.file.changed_since(&draft.baseline).is_empty()
        } else if let Some(editor) = self.footprint_editors.get_mut(path) {
            let draft = &mut editor.draft;
            pay_rows(&mut draft.cascade_owed, still_owed)
                && draft.file.changed_since(&draft.baseline).is_empty()
        } else {
            false
        };
        if is_settled {
            self.mark_primitive_clean(path, undocked);
        }
    }

    /// The file at `path` is saved but its rows are not all moved: keep the
    /// draft marked unsaved.
    pub(crate) fn mark_primitive_owes_rows(&mut self, path: &Path) {
        self.mark_document_dirty(path);
        // The editor flag carries the dirt now; the snapshot's hold is done.
        self.release_save_hold(path);
    }

    /// The draft at `path` matches disk: drop its dirty markers, and the
    /// editor itself when it was closed while dirty and parked for Save All.
    fn mark_primitive_clean(&mut self, path: &Path, undocked: &HashSet<PathBuf>) {
        self.mark_landed_draft_clean(path);
        if !self.is_held_open(path, undocked) {
            self.symbol_editors.remove(path);
            self.footprint_editors.remove(path);
        }
    }

    /// The write of `path` failed. `draft`: where the unsaved draft is now,
    /// `None` when its editor is gone. The failure is kept either way.
    pub(crate) fn primitive_save_failed(
        &mut self,
        path: &Path,
        draft: Option<&Path>,
        reason: String,
    ) {
        if let Some(draft) = draft {
            self.keep_unwritten_primitive(draft);
        }
        let failed = draft.unwrap_or(path).to_path_buf();
        self.document_saves.record_failure(failed, reason);
    }

    /// The save of `path` wrote nothing: another writer changed the same
    /// primitive. A failure is kept only for a `draft` that is still open.
    pub(crate) fn primitive_save_stopped(
        &mut self,
        path: &Path,
        draft: Option<&Path>,
        reason: String,
    ) {
        // A queued follow-up would only stop at the same conflict.
        self.document_saves.discard_follow_up(path);
        if let Some(draft) = draft {
            self.keep_unwritten_primitive(draft);
            self.document_saves
                .record_failure(draft.to_path_buf(), reason);
        }
    }

    /// The snapshot cleared the draft's flag, and it is still unsaved. Its
    /// save point names content that never reached disk, so Undo back to
    /// that depth must not read clean.
    fn keep_unwritten_primitive(&mut self, draft: &Path) {
        if let Some(editor) = self.symbol_editors.get_mut(draft) {
            editor.draft.history.forget();
        } else if let Some(editor) = self.footprint_editors.get_mut(draft) {
            editor.draft.history.forget();
        }
        self.mark_document_dirty(draft);
    }
}

/// Keep of `owed` only what is `still_owed`; whether that paid the last row.
fn pay_rows(owed: &mut Vec<Uuid>, still_owed: &[Uuid]) -> bool {
    let had_rows = !owed.is_empty();
    owed.retain(|id| still_owed.contains(id));
    had_rows && owed.is_empty()
}

#[cfg(test)]
#[path = "primitive_landing_tests.rs"]
mod tests;

//! A save of a symbol or footprint file, as core operations of
//! [`DocumentState`]: may it be saved, what the save writes, which queued
//! saves follow it, and what a discard leaves. The library state is not the
//! core's yet, so its answers arrive as arguments. Whether a save may start
//! over one still running is `write_start.rs`; the shell runs the write
//! (`dispatch/library/editor/primitive_save.rs`).

use std::path::Path;

use chrono::{DateTime, Utc};
use signex_library::{FootprintFile, SymbolFile};
use uuid::Uuid;

use super::DocumentState;
use crate::app::core::save_refusal::LibraryRefusal;
use crate::app::{FootprintContent, TabKind};
use crate::persist::FollowUp;

/// Who asked for a primitive save. Only an explicit Save of the document
/// writes a file that opened repaired (#3129); Save All, closes, follow-ups
/// and command or agent saves are refused for it until then.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveCause {
    /// The person's Save (Ctrl+S, the editor's Save button) or Save As.
    Explicit,
    /// Any other write: Save All, a close prompt, a follow-up, a command.
    Other,
}

/// Why a symbol or footprint is not saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PrimitiveRefusal {
    Library(LibraryRefusal),
    /// It opened repaired, and this is not the person's own Save.
    Repaired,
}

/// A container as the editor held it when the save began.
pub(crate) enum PrimitiveSnapshot {
    Symbol {
        file: SymbolFile,
        baseline: SymbolFile,
        name: String,
        owed: Vec<Uuid>,
        /// The draft opened repaired and this is the person's Save: read the
        /// file on disk leniently so the write replaces it with the repair
        /// (#3129). Every other save reads it strictly and is refused.
        write_repair: bool,
    },
    Footprint {
        file: FootprintFile,
        baseline: FootprintFile,
        name: String,
        owed: Vec<Uuid>,
    },
}

impl DocumentState {
    /// Why the symbol or footprint at `path` is not saved for `cause`;
    /// `library` is why its library takes no save of it, which is said
    /// first.
    pub(crate) fn primitive_save_refusal(
        &self,
        path: &Path,
        cause: SaveCause,
        library: Option<LibraryRefusal>,
    ) -> Option<PrimitiveRefusal> {
        if let Some(refusal) = library {
            return Some(PrimitiveRefusal::Library(refusal));
        }
        (cause != SaveCause::Explicit && self.symbol_save_refusal(path).is_some())
            .then_some(PrimitiveRefusal::Repaired)
    }

    /// What the save `generation` of the editor at `path` writes: its
    /// container, the changed primitives stamped `now`, and the row updates
    /// owed by the editor and by the file (`kept`). Clears the editor's dirty
    /// flag and makes the snapshot's undo depth its save point: any edit from
    /// here on sets the flag again, and Undo back to the depth clears it
    /// (#1854). The document stays unsaved until the write lands.
    pub(crate) fn take_primitive_snapshot(
        &mut self,
        path: &Path,
        now: DateTime<Utc>,
        generation: u64,
        kept: &[Uuid],
    ) -> anyhow::Result<PrimitiveSnapshot> {
        let snapshot = (self.take_symbol_snapshot(path, now, generation, kept))
            .or_else(|| self.take_footprint_snapshot(path, now, generation, kept));
        let Some(snapshot) = snapshot else {
            // Reporting success here would log a write that never happened.
            anyhow::bail!(
                "no open editor backs {}; close the tab and reopen it",
                path.display()
            );
        };
        self.keep_document_dirty_until_saved(path);
        Ok(snapshot)
    }

    fn take_symbol_snapshot(
        &mut self,
        path: &Path,
        now: DateTime<Utc>,
        generation: u64,
        kept: &[Uuid],
    ) -> Option<PrimitiveSnapshot> {
        let editor = self.symbol_editors.get_mut(path)?;
        // Stamp the changed symbols so downstream consumers can
        // detect the rewrite.
        let changed = editor.draft.file.changed_since(&editor.draft.baseline);
        for symbol in &mut editor.draft.file.symbols {
            if changed.contains(&symbol.uuid) {
                symbol.updated = now;
            }
        }
        // A retry with no edit writes nothing, so it is not a change.
        if !changed.is_empty() {
            editor.draft.file.updated = now;
        }
        editor.mark_saved();
        editor.draft.save_generation = generation;
        Some(PrimitiveSnapshot::Symbol {
            // Only an explicit Save reaches here for a repaired draft.
            write_repair: editor.draft.is_read_only(),
            file: editor.draft.file.clone(),
            baseline: editor.draft.baseline.clone(),
            name: editor.primitive().name.clone(),
            owed: with_kept(&editor.draft.cascade_owed, kept),
        })
    }

    fn take_footprint_snapshot(
        &mut self,
        path: &Path,
        now: DateTime<Utc>,
        generation: u64,
        kept: &[Uuid],
    ) -> Option<PrimitiveSnapshot> {
        let editor = self.footprint_editors.get_mut(path)?;
        // A drag solve still owed would be written unsolved, with the
        // pads of the previous solve, and the dirty flag cleared under
        // it: finish it first, rejection included.
        editor.settle_pending_solve();
        // The draft's `content.pads` is authoritative; without this
        // sync, in-editor pad edits would not persist.
        {
            let (content, primitive) = editor.draft.content_and_primitive_mut();
            FootprintContent::sync_pads_to_primitive(content, primitive);
        }
        // Only the changed footprints are merged into the file on
        // disk, as for symbols (#902).
        let changed = editor.draft.file.changed_since(&editor.draft.baseline);
        // The file's own time moves for a change of its snap grids too.
        let is_changed = (editor.draft.file).is_changed_since(&editor.draft.baseline);
        for footprint in &mut editor.draft.file.footprints {
            if changed.contains(&footprint.uuid) {
                footprint.updated = now;
            }
        }
        if is_changed {
            editor.draft.file.updated = now;
        }
        editor.mark_saved();
        editor.draft.save_generation = generation;
        Some(PrimitiveSnapshot::Footprint {
            file: editor.draft.file.clone(),
            baseline: editor.draft.baseline.clone(),
            name: editor.primitive().name.clone(),
            owed: with_kept(&editor.draft.cascade_owed, kept),
        })
    }

    /// The saves that waited for the write of `path`, one for each spelling
    /// that asked. None while another write of it runs: they wait on.
    pub(crate) fn take_follow_up_saves(&mut self, path: &Path) -> Vec<FollowUp> {
        if self.document_saves.is_saving(path) {
            return Vec::new();
        }
        self.document_saves.take_asked_follow_ups(path)
    }

    /// Is the queued save `ask` still to run? Only the editor that asked may
    /// be saved: one that replaced it since holds a draft nobody asked to
    /// save. And only while it holds something to write.
    pub(crate) fn is_follow_up_due(&self, ask: &FollowUp) -> bool {
        self.primitive_save_generation(&ask.path) == Some(ask.generation)
            && self.is_document_dirty(&ask.path)
    }

    /// The row updates the symbol or footprint editor at `path` still owes.
    pub(crate) fn primitive_owed_rows(&self, path: &Path) -> &[Uuid] {
        let symbol = (self.symbol_editors.get(path)).map(|editor| &editor.draft.cascade_owed);
        let footprint = self.footprint_editors.get(path);
        (symbol.or_else(|| footprint.map(|editor| &editor.draft.cascade_owed)))
            .map_or(&[], Vec::as_slice)
    }

    /// A discard of the symbol at `path`: its draft goes. The tab to close
    /// with it ([`Self::draft_tab_at`]).
    pub(crate) fn discard_symbol_draft(&mut self, path: &Path) -> Option<usize> {
        self.symbol_editors.remove(path);
        self.draft_tab_at(path, |tab| matches!(tab, TabKind::SymbolEditor(_)))
    }

    /// A discard of the footprint at `path`, as of a symbol.
    pub(crate) fn discard_footprint_draft(&mut self, path: &Path) -> Option<usize> {
        self.footprint_editors.remove(path);
        self.draft_tab_at(path, |tab| matches!(tab, TabKind::FootprintEditor(_)))
    }

    /// The tab at `path` that `is_editor` accepts. It closes with a discarded
    /// draft, which would linger as a clean-looking editor that a later edit
    /// would re-dirty and Ctrl+S would write. Such a tab can have
    /// `project_id: None` (a library nested under the project), so the
    /// project-close sweep by `project_id` would never reach it.
    fn draft_tab_at(&self, path: &Path, is_editor: fn(&TabKind) -> bool) -> Option<usize> {
        (self.tabs.iter()).position(|tab| tab.path == path && is_editor(&tab.kind))
    }
}

/// The draft a save asked on `tab` is of: the one its editor shows, or the
/// one at the tab's own path when the tab is a page of it (the Pin table).
pub(crate) fn draft_saved_on<'a>(tab: &'a TabKind, tab_path: &'a Path) -> &'a Path {
    match tab {
        TabKind::SymbolEditor(path) | TabKind::FootprintEditor(path) => path,
        _ => tab_path,
    }
}

/// What the editor owes plus what the file kept after an editor of it closed.
fn with_kept(editor: &[Uuid], kept: &[Uuid]) -> Vec<Uuid> {
    let mut all = editor.to_vec();
    all.extend(kept.iter().filter(|id| !editor.contains(id)));
    all
}

#[cfg(test)]
#[path = "primitive_saves_tests.rs"]
mod tests;

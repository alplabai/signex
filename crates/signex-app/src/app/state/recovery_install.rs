//! A recovery copy goes into its open document (ADR-0006), as core operations
//! of [`DocumentState`]: whether it may now that it was read, what each kind
//! keeps of the document it replaces, and what holds once it is in. The copy
//! always comes in as unsaved edits and no file is written.
//!
//! The steps before the read are `recovery_landing.rs`. The app side, which
//! asks the extensions, shows the tab and draws the result, is
//! `handlers/autosave_recovery.rs` and the `handlers/autosave_*.rs` of the
//! kinds.

use std::path::Path;

use signex_i18n_ids::{Translatable, ids};
use signex_library::{ComponentRow, FootprintFile, SymbolFile};
use signex_notebook::{HeaderError, NotebookFile, NotebookFileError, NotebookLoad};
use signex_types::format_version::FormatVersionError;
use signex_types::pcb::PcbBoard;
use signex_types::project::ProjectData;

use super::document_kinds::copy_kind;
use super::recovery_landing::takes_copy;
use super::sheet_refs::file_label;
use super::{DocumentState, ProjectId, untranslated};
use crate::app::core::recovery_names::CopyKey;
use crate::app::{FootprintDocument, SymbolDocument, TabKind};
use crate::autosave::{RecoveryOffer, RestoredDocument};

/// Whether a copy that was read and fits goes in now. One that does not is on
/// offer again.
#[derive(Debug)]
pub(crate) enum CopyPlace {
    /// It goes in, after its tab was brought to the front.
    InItsTab,
    /// It goes in behind the tab in view: the document has no tab of its own.
    BehindTheView,
    /// An extension holds the document, in its own words (#3076).
    Held(Translatable),
    /// The document shows its copies in a tab, and has none.
    NoTab(Translatable),
}

/// Why a copy that was read and fits did not go in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CopyNotTaken {
    /// The kind of its document does not read what it holds.
    OfAnotherKind,
    /// No engine could be started on it; the open document was kept.
    NotLoaded,
    /// A newer Signex wrote it: this one would drop what it does not know.
    NewerFormat,
}

impl CopyNotTaken {
    /// Why `copy`, given back by the kind of its document, did not go in.
    pub(crate) fn of(copy: &RestoredDocument) -> Self {
        match copy {
            RestoredDocument::Notebook(text) if is_newer_notebook(text) => Self::NewerFormat,
            _ => Self::OfAnotherKind,
        }
    }
}

/// Did a newer Signex write `text`, a notebook's file? One of a newer major
/// does not parse here; one of a newer minor opens read-only.
pub(crate) fn is_newer_notebook(text: &str) -> bool {
    match NotebookFile::parse(text) {
        Ok(file) => file.is_read_only(),
        Err(NotebookFileError::Header(HeaderError::Version(error))) => {
            matches!(error, FormatVersionError::Newer { .. })
        }
        Err(_) => false,
    }
}

/// What a recovery copy did to the open notebook.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum NotebookCopy {
    /// The notebook of this project holds its text, unsaved.
    Replaced(ProjectId),
    /// Nothing: its text is what the file holds.
    SameText,
}

impl DocumentState {
    /// Whether the copy `offer` names goes into the document at `path`.
    /// `holder` is the line of the extension that holds the document. It is
    /// asked first, so a held document keeps its tab where it is.
    pub(crate) fn place_copy(
        &mut self,
        path: &Path,
        offer: &RecoveryOffer,
        holder: Option<String>,
    ) -> CopyPlace {
        let place = if let Some(line) = holder {
            CopyPlace::Held(untranslated(line))
        } else if !copy_kind(path).shows_restored_copy() {
            return CopyPlace::BehindTheView;
        } else if self.tab_holding(path).is_some() {
            return CopyPlace::InItsTab;
        } else {
            CopyPlace::NoTab(
                Translatable::new(ids::NOTICE_RECOVERY_TAB_NOT_ACTIVATED)
                    .arg("name", file_label(path)),
            )
        };
        self.offer_copy_again(offer.clone());
        place
    }

    /// The copy of `path` did not go in, because of `why`, so it stays on
    /// offer: it may be all that is left of the edits. What to say.
    pub(crate) fn copy_not_taken(
        &mut self,
        path: &Path,
        offer: RecoveryOffer,
        why: CopyNotTaken,
    ) -> Translatable {
        self.offer_copy_again(offer);
        let (file, noun) = (path.display(), copy_kind(path).noun());
        let reason = match why {
            CopyNotTaken::OfAnotherKind => format!("the recovery copy of {file} holds no {noun}"),
            CopyNotTaken::NotLoaded => format!(
                "the {noun} in the recovery copy of {file} could not be loaded; Messages says why"
            ),
            CopyNotTaken::NewerFormat => format!(
                "the recovery copy of {file} was written by a newer Signex, and this one cannot \
                 edit such a {noun}: restore it in that version"
            ),
        };
        Translatable::new(ids::NOTICE_RECOVERY_COPY_UNREADABLE).arg("reason", reason)
    }

    /// The copy is in the document at `path`: autosave may write for it
    /// again. A copy whose move failed was read where it was; the keys it
    /// goes on from and to, if so.
    pub(crate) fn copy_taken(&mut self, path: &Path) -> Option<(CopyKey, CopyKey)> {
        self.recovery_copy_restored(path);
        self.copy_left_behind(path)
    }

    /// Put a symbol copy into the open editor at `path` as unsaved edits. The
    /// baseline stays the file on disk, so a save still writes exactly the
    /// symbols the copy changed. `false` when no editor is open.
    pub(crate) fn take_symbol_copy(&mut self, path: &Path, file: SymbolFile) -> bool {
        let Some(old) = self.symbol_editors.get(path) else {
            return false;
        };
        let (baseline, generation, zoom_step) = (
            old.draft.baseline.clone(),
            old.draft.save_generation,
            old.gui.zoom_step,
        );
        // A new counter value, so a delete warning raised on the old editor
        // reads stale (#1903).
        let history_generation = old.draft.history_generation + 1;
        let mut editor = SymbolDocument::new(path.to_path_buf(), file);
        editor.draft.baseline = baseline;
        editor.draft.save_generation = generation;
        editor.draft.history_generation = history_generation;
        editor.gui.zoom_step = zoom_step;
        editor.mark_dirty();
        self.symbol_editors.insert(path.to_path_buf(), editor);
        true
    }

    /// Footprint counterpart of [`Self::take_symbol_copy`]. `is_snap_enabled`
    /// is the person's own switch, which a new editor follows.
    pub(crate) fn take_footprint_copy(
        &mut self,
        path: &Path,
        file: FootprintFile,
        is_snap_enabled: bool,
    ) -> bool {
        let Some(old) = self.footprint_editors.get(path) else {
            return false;
        };
        let (baseline, disk_grids, generation, zoom_step) = (
            old.draft.baseline.clone(),
            old.draft.disk_grids.clone(),
            old.draft.save_generation,
            old.gui.zoom_step,
        );
        let mut editor = FootprintDocument::reloaded(path.to_path_buf(), file)
            .with_global_snap_disabled(!is_snap_enabled);
        editor.draft.baseline = baseline;
        editor.draft.disk_grids = disk_grids;
        editor.draft.save_generation = generation;
        editor.gui.zoom_step = zoom_step;
        editor.mark_dirty();
        self.footprint_editors.insert(path.to_path_buf(), editor);
        true
    }

    /// Put a row copy into the open Component Preview at `path` as unsaved
    /// edits, as one undo step. The copy keeps its own versions and base
    /// revision: if the stored row moved since the copy was written, the next
    /// save is refused as stale (or rebased when only this session's cascade
    /// moved it) instead of writing over the newer row.
    pub(crate) fn take_row_copy(&mut self, path: &Path, row: ComponentRow) -> bool {
        let Some(address) = (self.row_drafts.keys())
            .find(|address| address.synthetic_tab_path() == path)
            .cloned()
        else {
            return false;
        };
        let Some(draft) = self.row_drafts.get_mut(&address) else {
            return false;
        };
        let scope = draft.begin_edit();
        draft.row = row;
        draft.mark_dirty();
        draft.finish_edit(scope);
        true
    }

    /// Put a project copy in the place of the project loaded from `path`, as
    /// unsaved edits. The undo steps recorded against the data it replaces
    /// go. The project, or `None` when none is loaded from `path`.
    pub(crate) fn take_project_copy(
        &mut self,
        path: &Path,
        data: ProjectData,
    ) -> Option<ProjectId> {
        let project = (self.projects.iter_mut()).find(|project| project.path == path)?;
        let id = project.id;
        let fonts_moved = data.project_fonts_raw() != project.data.project_fonts_raw();
        project.data = data;
        // A copy with another font list reads the files, as an undo of the
        // list does, so the boards draw from the fonts it lists (#4408).
        if fonts_moved {
            self.owe_font_read(id);
        }
        self.general_history.remove(&id);
        self.rules_history.remove(&id);
        self.net_class_history
            .entry(id)
            .and_modify(signex_engine::NetClassHistory::restart);
        self.mark_document_dirty(path);
        Some(id)
    }

    /// Put `text`, the copy of a notebook's file, into the open notebook at
    /// `path` as unsaved text. `None` when none is open there that takes it:
    /// its file is being read or could not be, or a newer Signex wrote the
    /// file or the copy.
    pub(crate) fn take_notebook_copy(&mut self, path: &Path, text: &str) -> Option<NotebookCopy> {
        let held = self.notebooks.iter_mut().find(|(_, doc)| doc.path == path);
        let (id, doc) = held.filter(|(_, doc)| takes_copy(doc))?;
        let id = *id;
        let mut restored = doc.clone();
        if restored.replace_file_text(text).is_err() || restored.is_read_only() {
            return None;
        }
        if !restored.is_unsaved() {
            return Some(NotebookCopy::SameText);
        }
        restored.load = NotebookLoad::Open;
        *doc = restored;
        self.mark_document_dirty(path);
        Some(NotebookCopy::Replaced(id))
    }

    /// Put a board copy into the PCB tab at `path` as unsaved edits. `false`
    /// when there is no such tab.
    pub(crate) fn take_board_copy(&mut self, path: &Path, board: PcbBoard) -> bool {
        let Some(idx) =
            (self.tabs.iter()).position(|tab| matches!(tab.kind, TabKind::Pcb) && tab.path == path)
        else {
            return false;
        };
        self.set_unsaved_pcb_board(idx, board);
        self.mark_document_dirty(path);
        true
    }
}

#[cfg(test)]
#[path = "recovery_install_tests.rs"]
mod tests;

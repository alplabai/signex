//! What the end of a save means for its document (#859), as core operations
//! of [`DocumentState`]: whether it was written, what a write that landed
//! leaves saved, and why one that did not keeps the document unsaved. The app
//! side, which tells the person and runs what follows, is
//! `handlers/document_files/save_async.rs` and `project_save.rs`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use signex_types::path_key::CaseFold;
use uuid::Uuid;

use super::document_kinds::save_landed_of;
use super::sheet_refs::file_label;
use super::{CommitBytes, DocumentState, ProjectId};
use crate::library::commands::PendingLibrarySpec;
use crate::persist::{ContentHash, DiskDrift, SaveOutcome};

/// How the write of a sheet or board ended.
#[derive(Debug)]
pub(crate) enum SaveEnd {
    /// Its bytes are on disk.
    Written,
    /// A newer snapshot of the document reached the file first; its own
    /// completion decides. Nothing of this one landed.
    Superseded,
    /// Not written: the file of the document at `path` holds something else.
    DiskChanged { path: PathBuf, drift: DiskDrift },
    /// Not written, for this reason, which the save records hold now.
    Failed(String),
}

/// How the write of a project file ended.
#[derive(Debug)]
pub(crate) enum ProjectWriteEnd {
    Written,
    /// A newer write landed first; its completion decides.
    Superseded,
    /// Not written: the file holds something else.
    DiskChanged(DiskDrift),
    /// It failed after a newer write began, whose result counts.
    FailedBeforeNewer(String),
    /// Not written, for this reason, which the save records hold now.
    Failed(String),
}

/// What a rewrite of a parent sheet's file means for its next save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParentRewrite {
    /// No save of it compares with a file.
    NotCompared,
    /// The next save compares with the rewritten file.
    Followed,
    /// Another program changed the file first: the next save asks.
    OfAnotherFile,
}

impl DocumentState {
    /// The write of the sheet or board at `path` ended with `result`;
    /// `save_as_from` is the document a Save As wrote there.
    pub(crate) fn document_save_ended(
        &mut self,
        path: &Path,
        save_as_from: Option<&Path>,
        result: Result<SaveOutcome, String>,
    ) -> SaveEnd {
        self.document_saves.finish(path);
        // A lane scope's read of this file is read again (#3626).
        self.forget_closed_lane_sheet(path);
        let reason = match result {
            Ok(SaveOutcome::Written) => {
                self.document_saves.clear_failure(path);
                return SaveEnd::Written;
            }
            Ok(SaveOutcome::Superseded) if save_as_from.is_none() => {
                self.document_saves.defer_superseded(path.to_path_buf());
                return SaveEnd::Superseded;
            }
            Ok(SaveOutcome::Superseded) => format!(
                "{} was not written: a newer write to it landed first",
                path.display()
            ),
            // Only a save onto the sheet's own file compares, so a Save As
            // under another spelling names the document by the key it holds.
            Ok(SaveOutcome::DiskChanged(drift)) => {
                let path = save_as_from.unwrap_or(path).to_path_buf();
                self.save_found_drift(&path, drift);
                return SaveEnd::DiskChanged { path, drift };
            }
            Err(reason) => reason,
        };
        (self.document_saves).record_failure(path.to_path_buf(), reason.clone());
        // The file is unchanged, so an Undo back to the save point that the
        // write was holding dirty may now read clean.
        self.sync_history_dirty(path);
        SaveEnd::Failed(reason)
    }

    /// A save of the document at `path` wrote nothing because its file
    /// drifted: the document stays unsaved, for that reason.
    pub(crate) fn save_found_drift(&mut self, path: &Path, drift: DiskDrift) {
        let reason = format!("{} {}", file_label(path), drift.describe());
        (self.document_saves).record_failure(path.to_path_buf(), reason);
        self.sync_history_dirty(path);
    }

    /// The write `saved` of the file at `path` landed at `now`: later saves
    /// compare with it, unless a newer write of the file began.
    pub(crate) fn note_written_version(
        &mut self,
        path: &Path,
        saved: &CommitBytes,
        now: SystemTime,
    ) {
        if !self.document_saves.is_newest_begun(path, saved.sequence) {
            return;
        }
        (self.document_saves).set_baseline(path.to_path_buf(), ContentHash::of(&saved.bytes));
        // The write just landed: the file's modified time is now, well
        // within the day `${ModifiedDate}` shows.
        self.times.set_modified(path, now);
    }

    /// The file of the parent sheet at `path` was rewritten as `bytes`, from
    /// the file as it `read`, to name a renamed child. A save compares with
    /// the new bytes only when that was the file the document knew: one
    /// another program changed first keeps its old version, so the next save
    /// asks instead of overwriting.
    pub(crate) fn note_parent_rewritten(
        &mut self,
        path: &Path,
        read: ContentHash,
        bytes: &[u8],
    ) -> ParentRewrite {
        if self.document_saves.baseline(path).is_none() {
            return ParentRewrite::NotCompared;
        }
        if !self.document_saves.knows(path, read) {
            return ParentRewrite::OfAnotherFile;
        }
        (self.document_saves).set_baseline_from_read(path.to_path_buf(), ContentHash::of(bytes));
        ParentRewrite::Followed
    }

    /// The document at `path` landed as it was at `revision`: whether that
    /// may leave it clean, as its kind says. Never for a file nothing holds
    /// whose name is of a kind that is not saved the way a sheet is.
    pub(crate) fn save_landed(&mut self, path: &Path, revision: u64) -> bool {
        let Some(landed) = save_landed_of(self, path) else {
            // A sheet closed meanwhile: what a sheet's landing leaves behind
            // with no engine.
            self.note_documents_changed();
            self.forget_parked_mark(path);
            return false;
        };
        landed(self, path, revision)
    }

    /// The sheet at `path` landed as it was at `revision`. True when the
    /// sheet still is that revision, so the save may leave it clean.
    pub(crate) fn sheet_save_landed(&mut self, path: &Path, revision: u64) -> bool {
        // The file on disk now differs from what any earlier read saw.
        self.note_documents_changed();
        // Whatever revision this was, the file no longer holds what the run
        // that parked the sheet read: an undo cannot read clean (#2760).
        self.forget_parked_mark(path);
        // No engine backs `path` any more (renamed or closed meanwhile): the
        // bytes landed, but there is nothing to mark clean or to commit
        // under a name that no longer describes the document.
        let Some(engine) = self.engines.get_mut(path) else {
            return false;
        };
        // A different revision means the engine was replaced (History
        // restore) or edited; "Save X" would mislabel what is committed.
        if engine.revision() == revision {
            return true;
        }
        // The bytes that landed are a snapshot the document has moved
        // past: no undo or redo step reproduces the file now.
        // An undo during the write may have cleared the mark against the
        // old save point: the file holds the snapshot, the document
        // does not, so it is dirty again.
        engine.forget_save_point();
        self.sync_history_dirty(path);
        false
    }

    /// The board at `path` landed as it was at `revision`; as
    /// [`Self::sheet_save_landed`]. Asked by path, so a tab closed mid-write
    /// (no tab left) still counts as unchanged.
    pub(crate) fn board_save_landed(&mut self, path: &Path, revision: u64) -> bool {
        if self.board_holds_content_of(path, revision) {
            return true;
        }
        // The file now holds a snapshot the board has moved past: no
        // history step reproduces it, so undo must not read clean.
        self.forget_board_save_point(path);
        self.sync_history_dirty(path);
        false
    }

    /// Whether the board at `path` still holds what it held at `revision`:
    /// its revision is unchanged, or only derived data (the strings'
    /// glyphs, #4383) moved since and the revision moved only through its
    /// engine. A missing key reads as 0 on both sides (begin uses the same
    /// fallback), so it can never pin a tab dirty.
    pub(crate) fn board_holds_content_of(&self, path: &Path, revision: u64) -> bool {
        let current = self.pcb_revisions.get(path).copied().unwrap_or(0);
        current == revision
            || (self.board_engine(path)).is_some_and(|engine| {
                engine.revision() == current && engine.is_content_at(revision)
            })
    }

    /// Whether `key` is a board that still holds what it held at
    /// `revision` ([`Self::board_holds_content_of`]): the rule an agent's
    /// revision is compared by.
    pub(crate) fn key_holds_content_of(
        &self,
        key: Option<&crate::app::core::document_key::DocumentKey>,
        revision: u64,
    ) -> bool {
        matches!(
            key,
            Some(crate::app::core::document_key::DocumentKey::Pcb(path))
                if self.board_holds_content_of(path, revision)
        )
    }

    /// The bytes on disk at `path` match its document: clear its dirty
    /// markers and release a parked engine nothing holds open; `undocked` are
    /// the documents a window of their own holds open. While a picture the
    /// sheet shows still owes its copy (`owes_copy`), the sheet stays unsaved
    /// and its engine stays, so a later save can write it (#3249).
    pub(crate) fn finish_clean_save(
        &mut self,
        path: &Path,
        owes_copy: bool,
        undocked: &HashSet<PathBuf>,
    ) {
        if owes_copy {
            return;
        }
        self.mark_document_clean(path);
        if self.is_held_open(path, undocked) {
            return;
        }
        // The tab closed mid-save and parked the engine because it was
        // dirty; now it is clean nothing needs it. A group undo that needed
        // it is then refused whole (#2760).
        let twins = self.held_spellings(path, CaseFold::from_probe(true));
        let is_held_by_a_twin = twins.len() > 1 && self.ensure_variants_agree(&twins).is_ok();
        self.remove_engine(path);
        if is_held_by_a_twin {
            self.document_saves.forget_read_records(path);
        } else {
            self.document_saves.forget_disk_records(path);
        }
    }

    /// Whether a tab, or one of the `undocked` windows, shows `path`.
    pub(crate) fn is_held_open(&self, path: &Path, undocked: &HashSet<PathBuf>) -> bool {
        self.tabs.iter().any(|tab| tab.path == path) || undocked.contains(path)
    }

    /// A save outside the async path wrote `path`: as
    /// [`Self::finish_clean_save`] does, end its parked mark and release an
    /// engine nothing holds open, so a group undo that needs it is refused
    /// whole.
    pub(crate) fn release_saved_sheet(&mut self, path: &Path, undocked: &HashSet<PathBuf>) {
        self.forget_parked_mark(path);
        if self.engines.contains_key(path)
            && !self.is_document_dirty(path)
            && !self.is_held_open(path, undocked)
        {
            self.remove_engine(path);
            self.document_saves.forget_disk_records(path);
        }
    }

    /// Once no write to the file `path` names (under any spelling) is still
    /// owed: every spelling whose snapshot lost the ordering race and is
    /// still modified. A sibling spelling's newer bytes are on disk instead
    /// of its own, so it must be saved again. A same-document rapid Ctrl+S
    /// loser is not listed: its winner's completion has cleaned it by now.
    pub(crate) fn take_unwritten_spellings(&mut self, path: &Path) -> Vec<PathBuf> {
        let mut unwritten = self.document_saves.take_superseded(path);
        unwritten.retain(|path| self.is_document_dirty(path));
        unwritten
    }

    /// The worker that wrote the project file at `path` reported.
    pub(crate) fn project_write_reported(&mut self, path: &Path) {
        self.document_saves.finish(path);
    }

    /// List a created library on the project that still has it pending and
    /// drop the pending entry. False when that project is gone or no longer
    /// wants it.
    pub(crate) fn register_created_library(
        &mut self,
        project_id: ProjectId,
        path: &Path,
        library_id: Uuid,
        spec: &PendingLibrarySpec,
    ) -> bool {
        let Some(loaded) =
            (self.project_by_id_mut(project_id)).filter(|loaded| loaded.path == path)
        else {
            return false;
        };
        if loaded.pending_libraries.remove(&library_id).is_none() {
            return false;
        }
        crate::library::commands::register_library_entry(
            &mut loaded.data,
            &spec.lib_path,
            library_id,
            loaded.case_fold,
        );
        true
    }

    /// The write `sequence` of the project file at `path` ended with
    /// `result`.
    pub(crate) fn project_save_ended(
        &mut self,
        path: &Path,
        sequence: u64,
        result: Result<SaveOutcome, String>,
    ) -> ProjectWriteEnd {
        match result {
            Ok(SaveOutcome::Written) => {
                // The file on disk changed behind every engine (#1401).
                self.note_documents_changed();
                self.document_saves.clear_failure(path);
                ProjectWriteEnd::Written
            }
            // Defensive: one writer per file, so no newer write can have
            // landed first. If one ever did, its completion decides.
            Ok(SaveOutcome::Superseded) => ProjectWriteEnd::Superseded,
            // The state this write carried never reached the file.
            Ok(SaveOutcome::DiskChanged(drift)) => {
                self.forget_project_saved_state(path);
                self.save_found_drift(path, drift);
                ProjectWriteEnd::DiskChanged(drift)
            }
            // Defensive, same reason: only the newest write's failure counts.
            Err(reason) if !self.document_saves.is_newest_begun(path, sequence) => {
                ProjectWriteEnd::FailedBeforeNewer(reason)
            }
            Err(reason) => {
                // The state this write carried never reached the file.
                self.forget_project_saved_state(path);
                (self.document_saves).record_failure(path.to_path_buf(), reason.clone());
                ProjectWriteEnd::Failed(reason)
            }
        }
    }

    /// The write `saved` of project `project_id`'s file at `path` landed. The
    /// dirty marker clears, and the answer is true, only for the newest write
    /// begun, of the same loaded project, whose bytes are exactly what the
    /// project encodes to now
    /// (`docs/superpowers/specs/2026-10-26-project-tab-shell-design.md` §3).
    pub(crate) fn project_save_landed(
        &mut self,
        project_id: ProjectId,
        path: &Path,
        saved: &CommitBytes,
    ) -> bool {
        self.note_project_id_in_file(project_id, saved);
        // The file holds these library symbol bodies now (#2212).
        let bodies = signex_types::project::written_body_refs(&saved.bytes);
        if !bodies.is_empty() {
            self.note_project_bodies_on_disk(project_id, path, bodies);
        }
        let is_newest = self.document_saves.is_newest_begun(path, saved.sequence);
        let is_unchanged = is_newest
            && self.project_by_id(project_id).is_some_and(|project| {
                project.path == path
                    && project.pending_libraries.is_empty()
                    && signex_types::project::encode_project(&project.data)
                        .is_ok_and(|now| now == *saved.bytes)
            });
        if is_unchanged {
            self.mark_document_clean(path);
        } else {
            // The file now holds `saved`: undoing back to it is clean unless
            // a non-history edit is pending.
            self.note_project_bytes_on_disk(path, saved.bytes.to_vec(), is_newest);
        }
        is_unchanged
    }
}

#[cfg(test)]
#[path = "save_landing_tests.rs"]
mod tests;

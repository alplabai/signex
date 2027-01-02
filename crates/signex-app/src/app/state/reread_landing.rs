//! What a file read back does to the document held (ADR-0006), as core
//! operations of [`DocumentState`]: a board, symbol or footprint read again
//! from disk or restored, an Export Job's read, and which documents a branch
//! switch reads again. A sheet read again is `document_load/reload.rs`; a
//! first read is `first_reads.rs`.
//!
//! The app side, which reads, says what was repaired and redraws, is
//! `handlers/document_files/reload_install.rs`, `output_job/document.rs`,
//! `output_job/disk.rs` and `project_git/switch.rs`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_library::{FootprintFile, SymbolFile};
use signex_types::output_job::OutputJob;

use super::DocumentState;
use super::document_kinds::{LandedRead, follows_disk};
use super::reads::ReadRevision;
use crate::app::{FootprintDocument, SymbolDocument};
use crate::persist::ContentHash;

/// What the read of an Export Job for its tab does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JobRead {
    /// A run record is being written to the file: read it again after that.
    AfterRecord,
    /// A record landed while the read ran, which may predate it: read again.
    Again,
    /// The read lands.
    Land,
}

/// What a Reload of the Export Job held at a path does.
#[derive(Debug, PartialEq)]
pub(crate) enum JobReload {
    /// No draft is held there.
    NotHeld,
    /// The job is still being saved: its file is not read.
    Saving,
    /// Read the file; the answer replaces this draft, if it is still held.
    Read(Box<OutputJob>),
}

/// What a branch switch does with a document whose file it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SwitchReread {
    /// A tab shows it: read its file again into the tab.
    Tab(PathBuf),
    /// No tab shows it: its kind decides.
    Untabbed(PathBuf),
}

impl DocumentState {
    /// What the read of the Export Job at `path` does next. `is_read`: the
    /// file could be read. `is_raced`: a run record landed in it while the
    /// read ran. A failed read, and one behind a held draft, land at once.
    ///
    /// The file's fingerprint becomes the baseline of the job's saves, so it
    /// must be the one after the last record.
    pub(crate) fn plan_read_output_job(
        &self,
        path: &Path,
        is_read: bool,
        is_raced: bool,
    ) -> JobRead {
        if !is_read || self.output_jobs.contains_key(path) {
            JobRead::Land
        } else if self.is_output_job_recording(path) {
            JobRead::AfterRecord
        } else if is_raced {
            JobRead::Again
        } else {
            JobRead::Land
        }
    }

    /// Hold `job`, read from `path` for its tab, as its draft; `hash` is what
    /// the read took. A draft held meanwhile stays, with its own baseline.
    pub(crate) fn hold_read_output_job(&mut self, path: &Path, job: OutputJob, hash: ContentHash) {
        if self.output_jobs.contains_key(path) {
            return;
        }
        self.install_read_output_job(path.to_path_buf(), job, hash);
        self.owe_recovery_check(path);
    }

    /// What a Reload of the Export Job at `path` does.
    pub(crate) fn plan_output_job_reload(&self, path: &Path) -> JobReload {
        let Some(draft) = self.output_jobs.get(path) else {
            return JobReload::NotHeld;
        };
        if self.has_output_job_save(path) {
            return JobReload::Saving;
        }
        JobReload::Read(Box::new(draft.clone()))
    }

    /// `job`, the file at `path` read again over `draft`, whose bytes hash to
    /// `hash`, takes the draft's place, or lets it go when no tab shows it.
    /// The revision the file's content was found at.
    ///
    /// `None`: the draft was edited, or a save of it began, while the read
    /// ran. Nothing changes then, so no edit is lost.
    pub(crate) fn replace_reread_output_job(
        &mut self,
        path: &Path,
        draft: &OutputJob,
        job: &OutputJob,
        hash: ContentHash,
    ) -> Option<ReadRevision> {
        if self.output_jobs.get(path) != Some(draft) || self.has_output_job_save(path) {
            return None;
        }
        self.set_save_baseline_from_read(path.to_path_buf(), hash);
        let found_at = self.read_revision();
        self.mark_document_clean(path);
        // The edits it drops are a change of the job (ADR-0008 D7).
        self.note_document_changed(path);
        let held = self.has_output_job_tab(path).then(|| job.clone());
        self.set_output_job(path.to_path_buf(), held);
        Some(found_at)
    }

    /// The board at `path` was replaced by its file read back. Leaving it
    /// dirty would let a save encode the board again and drop the restored
    /// file's comments and formatting, so a restore commits the bytes on disk
    /// as they are. A board repaired on load (`is_repaired`, #1886) is the
    /// exception: the file does not hold the repair, so it stays modified.
    pub(crate) fn settle_reread_board(&mut self, path: &Path, is_repaired: bool) -> LandedRead {
        self.set_reread_dirty(path, is_repaired);
        LandedRead {
            is_installed: true,
            is_repaired,
            commits: !is_repaired,
        }
    }

    /// The footprint file read back from `path` replaces the editor. A load
    /// repair makes it differ from disk, so it is dirty, after a Reload too
    /// (#3197); otherwise it matches disk and the stale marker must go. A
    /// restore commits it either way (#1025). `is_snap_enabled` is the
    /// person's own switch, which the new editor follows.
    pub(crate) fn replace_reread_footprint(
        &mut self,
        path: &Path,
        file: FootprintFile,
        is_snap_enabled: bool,
    ) -> LandedRead {
        let editor = FootprintDocument::reloaded(path.to_path_buf(), file)
            .with_global_snap_disabled(!is_snap_enabled);
        let is_repaired = editor.is_dirty();
        self.footprint_editors.insert(path.to_path_buf(), editor);
        self.set_reread_dirty(path, is_repaired);
        LandedRead {
            is_repaired,
            ..LandedRead::CLEAN
        }
    }

    /// The symbol file read back from `path` replaces the editor, clean. The
    /// history counter goes on from the replaced editor's, so that a delete
    /// warning raised on that one reads stale (#1903).
    pub(crate) fn replace_reread_symbol(&mut self, path: &Path, file: SymbolFile) -> LandedRead {
        let mut editor = SymbolDocument::new(path.to_path_buf(), file);
        let replaced = self.symbol_editors.get(path);
        let carried = replaced.map(|old| old.draft.history_generation + 1);
        editor.draft.history_generation =
            carried.unwrap_or_else(|| self.next_symbol_history_base());
        self.symbol_editors.insert(path.to_path_buf(), editor);
        self.set_reread_dirty(path, false);
        LandedRead::CLEAN
    }

    /// Record whether a document just read back is dirty. Every kind but a
    /// sheet, which `replace_reloaded_sheet` settles, goes through here so a
    /// stale marker cannot outlive the read (#780).
    fn set_reread_dirty(&mut self, path: &Path, is_dirty: bool) {
        if is_dirty {
            self.mark_document_dirty(path);
        } else {
            self.mark_document_clean(path);
        }
    }

    /// What a branch switch that changed the files `changed`, relative to
    /// `root`, does with each, in that order. A document with unsaved edits
    /// is left out and keeps them. It is found by identity, not by spelling:
    /// one reached through another spelling of the folder is not reloaded
    /// over its edits.
    pub(crate) fn plan_switch_rereads(
        &self,
        root: &Path,
        changed: &[PathBuf],
    ) -> Vec<SwitchReread> {
        let dirty: HashSet<String> = (self.dirty_document_paths().iter())
            .map(|path| self.document_path_key(path))
            .collect();
        (changed.iter().map(|rel| root.join(rel)))
            .filter(|path| !dirty.contains(&self.document_path_key(path)))
            .map(|path| {
                let mut tabs = self.tabs.iter();
                if tabs.any(|tab| tab.path == path && follows_disk(&tab.kind)) {
                    SwitchReread::Tab(path)
                } else {
                    SwitchReread::Untabbed(path)
                }
            })
            .collect()
    }

    /// Drop the sheet held at `path`, which no tab shows, with its disk
    /// records: a branch switch changed its file, and the next open reads it.
    /// False when none is held.
    pub(crate) fn drop_parked_sheet(&mut self, path: &Path) -> bool {
        let is_held = self.engines.contains_key(path);
        if is_held {
            self.remove_engine(path);
            self.document_saves.forget_disk_records(path);
        }
        is_held
    }
}

#[cfg(test)]
#[path = "reread_landing_tests.rs"]
mod tests;

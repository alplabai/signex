//! The core's records of saves that write through the document store
//! (write-ledger.md, Stage C) and of the person's open documents that lie in
//! no project. The save adapters call these; they are the only writes of
//! those records.

use std::path::{Path, PathBuf};

use super::DocumentState;
use crate::app::contracts::SaveAllSettle;
use crate::persist::{AskedSave, ContentHash, DocumentSaveJob, QueuedAfter, SeenVersion};

impl DocumentState {
    /// The person saves the loose document at `path`: its folder is wanted.
    pub(crate) fn want_loose_document(&mut self, path: &Path) {
        self.person_loose_documents.insert(path.to_path_buf());
    }

    /// The person sees each of the loose documents `shown`.
    pub(crate) fn note_loose_documents(&mut self, shown: Vec<PathBuf>) {
        self.person_loose_documents.extend(shown);
    }

    /// Nothing holds the loose documents `closed` any more.
    pub(crate) fn forget_loose_documents(&mut self, closed: &[PathBuf]) {
        for path in closed {
            self.person_loose_documents.remove(path);
        }
    }

    /// Begin a store write of `bytes` to `path`, compared with `recorded`.
    pub(crate) fn begin_store_job(
        &mut self,
        path: &Path,
        bytes: Vec<u8>,
        recorded: Option<ContentHash>,
    ) -> DocumentSaveJob {
        self.document_saves.store_write_started(path);
        (self.document_saves.begin(path.to_path_buf(), bytes)).expecting(recorded)
    }

    /// Queue `asked` behind the store write of its file; `mark` is the next
    /// path operation's id.
    pub(crate) fn queue_store_save(&mut self, asked: AskedSave, mark: u64) {
        self.document_saves.queue_behind_store_write(asked, mark);
    }

    /// Keep `asked` until its folder's bind answers.
    pub(crate) fn hold_save_for_bind(&mut self, asked: AskedSave, from: Option<PathBuf>) {
        self.document_saves.wait_for_bind(asked, from);
    }

    /// Every save that waited for a bind.
    pub(crate) fn take_saves_after_bind(&mut self) -> Vec<(AskedSave, Option<PathBuf>)> {
        self.document_saves.take_after_bind()
    }

    /// The store write of `path` passed its deadline; the save queued behind
    /// it, which is refused.
    pub(crate) fn store_save_overdue(&mut self, path: &Path) -> Option<AskedSave> {
        self.document_saves.record_failure(
            path.to_path_buf(),
            "the store has not answered its save yet".into(),
        );
        self.document_saves.store_write_overdue(path)
    }

    /// The store write of `path` ended: `seen` is what the store found
    /// instead of the expected version, `lost` the hash of a write whose
    /// answer was lost.
    pub(crate) fn store_save_ended(
        &mut self,
        path: &Path,
        lost: Option<ContentHash>,
        seen: Option<SeenVersion>,
    ) -> QueuedAfter {
        if let Some(seen) = seen {
            self.document_saves.note_seen_version(path, seen);
        }
        self.document_saves.store_write_ended(path, lost)
    }

    /// The bytes of the save of `path` landed: an earlier lost write of the
    /// file needs no read any more.
    pub(crate) fn store_save_landed(&mut self, path: &Path) {
        self.document_saves.store_write_verified(path);
    }

    /// The restore of `path` ended, as [`Self::store_save_ended`]; `landed`
    /// when the store answered that it wrote.
    pub(crate) fn store_restore_ended(
        &mut self,
        path: &Path,
        landed: bool,
        lost: Option<ContentHash>,
        seen: Option<SeenVersion>,
    ) -> QueuedAfter {
        self.document_saves.finish(path);
        let after = self.store_save_ended(path, lost, seen);
        if landed {
            self.store_save_landed(path);
            self.document_saves.clear_failure(path);
        }
        after
    }

    /// The save queued behind `path`'s write began its own job, or was
    /// refused.
    pub(crate) fn queued_save_handed_over(&mut self, path: &Path) {
        self.document_saves.queued_handed_over(path);
    }

    /// The save of `path` failed for the reason `why`.
    pub(crate) fn store_save_failed(&mut self, path: PathBuf, why: String) {
        self.document_saves.record_failure(path, why);
    }

    /// A read after the lost write of `path` found `found` there; the write
    /// landed when the file holds the bytes it carried.
    pub(crate) fn lost_save_read(&mut self, path: &Path, found: Option<ContentHash>) {
        let carried = self.document_saves.lost_store_write(path);
        self.document_saves.store_write_verified(path);
        if let Some(hash) = found.filter(|hash| Some(*hash) == carried) {
            (self.document_saves).set_baseline_from_read(path.to_path_buf(), hash);
        }
    }

    /// Keep `settle` until the writes it waits for ended.
    pub(crate) fn park_save_all(&mut self, settle: SaveAllSettle) {
        self.parked_save_all_settles.insert(settle.batch, settle);
    }

    /// Take the parked Save All `batch` to go on with it.
    pub(crate) fn take_parked_save_all(&mut self, batch: u64) -> Option<SaveAllSettle> {
        self.parked_save_all_settles.remove(&batch)
    }

    /// The file at `from` is at `to` now, with what it held: later saves
    /// compare with it.
    pub(crate) fn follow_moved_file(&mut self, from: &Path, to: &Path) {
        self.document_saves.rekey_disk_records(from, to, None);
    }

    /// The recovery copy of the file now at `to` is owed a move there, one an
    /// earlier run left too. `autosave_flush_moves` starts it.
    pub(crate) fn owe_recovery_copy_move(&mut self, from: &Path, to: &Path) {
        self.autosave.rekey(from, to);
    }

    /// An editor moved to `to` before its Save As wrote there: autosave leaves
    /// the replaced file's recovery copy alone until
    /// [`Self::save_as_target_settled`].
    pub(crate) fn hold_save_as_target(&mut self, to: &Path) {
        self.autosave.begin_check(to);
    }

    /// The Save As over `to` ended, written or not.
    pub(crate) fn save_as_target_settled(&mut self, to: &Path) {
        self.autosave.finish_check(to);
    }
}

//! What an earlier run's recovery copy means for its open document, as core
//! operations of [`DocumentState`]: whether it is offered, what the person's
//! answer starts, and whether a copy that was read may replace the document.
//! A copy that may still hold edits is protected from autosave by every one
//! of them. The app side, which reads and removes the copies, asks the
//! extensions and draws the result, is `handlers/autosave_recovery.rs`.

use std::path::{Path, PathBuf};

use signex_i18n_ids::{Translatable, ids};
use signex_notebook::{NotebookDocument, NotebookLoad};

use super::document_kinds::{NeverSaved, recovery_kinds};
use super::sheet_refs::file_label;
use super::{DocumentState, ProjectId, untranslated};
use crate::app::core::recovery_names::CopyKey;
use crate::autosave::recovery::LoadError;
use crate::autosave::{
    RecoveryChecked, RecoveryChoice, RecoveryOffer, RestoreLoaded, RestoredDocument,
};
use crate::library::state::{EditorAddress, RowDraft};

/// How a recovery check ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CheckEnd {
    /// The copy is on offer, or there is none to offer.
    Settled,
    /// The copy could not be judged, for this reason.
    Unjudged(String),
    /// The first save of the document, or a save of its project with another
    /// id, landed while its copy was looked for: the copy is to move to the
    /// key of now, and to be looked at there.
    KeyChanged {
        path: PathBuf,
        from: CopyKey,
        to: CopyKey,
    },
    /// None was found under the key the document had then, and it has
    /// another now: look there before autosave may write.
    LookAgain { path: PathBuf },
}

/// What the person's answer to an offered copy starts.
#[derive(Debug)]
pub(crate) enum RecoveryAnswer {
    /// Nothing more: no copy was on offer, or it is kept for later.
    Nothing,
    /// Remove the copy of `path`.
    Remove { path: PathBuf },
    /// Read the offered copy.
    Read { offer: RecoveryOffer },
    /// The copy cannot be restored now, for this reason.
    Refused(Translatable),
    /// The copy still sits under the document's old name: say so, and start
    /// the moves owed.
    StillMoving(Translatable),
}

/// How the read of a copy chosen for Restore ended.
#[derive(Debug)]
pub(crate) enum CopyRead {
    /// It may replace the open document at `path`. `offer` puts it back on
    /// offer when that is refused after all.
    Fits {
        path: PathBuf,
        offer: RecoveryOffer,
        document: RestoredDocument,
    },
    /// The open document stays as it is, for this reason.
    Refused(Translatable),
    /// The copy was gone from the key the document had then, and it has
    /// another now: look there before autosave may write.
    LookAgain { path: PathBuf },
}

impl DocumentState {
    /// The documents opened since the last call whose recovery check is due.
    pub(crate) fn take_due_recovery_checks(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.recovery_check_due)
    }

    /// The document at `path` is held from now on: autosave waits until an
    /// earlier run's copy of it was looked for, and the look is due.
    pub(crate) fn owe_recovery_check(&mut self, path: &Path) {
        if self.autosave.dir().is_none() {
            return;
        }
        // A document New made here before, and closed, was never saved; this
        // one was read from its file.
        if !self.autosave.has_written(path) {
            self.autosave.file_copy_under(path, CopyKey::Path);
        }
        self.autosave.begin_check(path);
        self.recovery_check_due.push(path.to_path_buf());
    }

    /// [`Self::owe_recovery_check`] for a document New made at `path` in
    /// `project`. Until its first save its copy is filed under the project's
    /// id too, so no copy of another project that had this path is found.
    pub(crate) fn owe_new_document_check(&mut self, path: &Path, project: Option<ProjectId>) {
        // The id in the file, which the next run reads, not one given since.
        let in_file = (project.and_then(|id| self.project_by_id(id))).and_then(|project| {
            (self.document_ids).id_in_project_file(project.id, project.data.document_id)
        });
        self.owe_recovery_check(path);
        let key = CopyKey::NeverSaved { project: in_file };
        self.autosave.file_new_copy_under(path, key, project);
    }

    /// The tab of `id`'s notebook, whose file is `path`, was opened: the
    /// person is asked again about a copy they kept with "Decide later".
    /// Unsaved text would be lost to it, so then it waits for the next time.
    pub(crate) fn notebook_tab_opened(&mut self, id: ProjectId, path: &Path) {
        let held = self.notebooks.get(&id);
        if held.is_some_and(NotebookDocument::is_unsaved) || !self.autosave.is_kept_for_later(path)
        {
            return;
        }
        // With no text here there is none to copy, so nothing replaces the
        // copy until the read that follows looks at it.
        let is_open = held.is_some_and(|doc| doc.load == NotebookLoad::Open);
        self.autosave.allow_writes(path);
        if is_open {
            self.owe_recovery_check(path);
        }
    }

    /// A read of `id`'s notebook landed: an earlier run's copy of it is
    /// looked for. Not again for one the person was asked about already, nor
    /// once this run wrote a copy, which took the place of any other. A
    /// notebook that takes no text is not offered its copy, and the copy
    /// stays.
    pub(crate) fn owe_notebook_check(&mut self, id: ProjectId) {
        let Some(doc) = self.notebooks.get(&id).filter(|doc| takes_copy(doc)) else {
            return;
        };
        let (path, has_file) = (doc.path.clone(), doc.load == NotebookLoad::Open);
        if self.autosave.has_written(&path) || self.autosave.has_unanswered_copy(&path) {
            return;
        }
        if !has_file {
            self.owe_new_document_check(&path, Some(id));
        } else if self.autosave.copy_key(&path) == CopyKey::Path {
            self.owe_recovery_check(&path);
        } else if self.autosave.dir().is_some() {
            // Its file came from elsewhere. A copy from before is still
            // under the key of a notebook with none: look there first.
            self.autosave.begin_check(&path);
            self.recovery_check_due.push(path);
        }
    }

    /// The document held at `path` has no file yet, and what that means for
    /// a copy; `None` for any other.
    pub(crate) fn never_saved(&self, path: &Path) -> Option<NeverSaved> {
        recovery_kinds().find_map(|kind| kind.never_saved(self, path))
    }

    /// The copy of `path` could not be judged, so it may hold edits nobody
    /// has seen: no autosave write may replace it. Closing the document drops
    /// the pause; reopening it checks again.
    pub(crate) fn keep_unjudged_copy(&mut self, path: &Path) {
        self.autosave.finish_check(path);
        self.autosave.defer(path);
    }

    /// A recovery check ended: offer the copy it found when the document is
    /// still held (`is_held`, a parked one too).
    pub(crate) fn recovery_check_ended(
        &mut self,
        checked: RecoveryChecked,
        is_held: bool,
    ) -> CheckEnd {
        let RecoveryChecked {
            path,
            looked_under,
            result,
        } = checked;
        let found = match result {
            Ok(found) => found,
            Err(reason) => {
                self.keep_unjudged_copy(&path);
                return CheckEnd::Unjudged(reason);
            }
        };
        // An offer queued here takes over the protection of the copy.
        self.autosave.finish_check(&path);
        if !is_held {
            return CheckEnd::Settled;
        }
        let Some(copy) = found else {
            // Made here, and its file came from elsewhere: from now on the
            // next run looks for the copy by the path alone.
            if self.never_saved(&path).is_none() && !self.autosave.has_written(&path) {
                self.file_copy_by_path(&path);
            }
            // The copy may have moved to the new key before the look.
            return match self.autosave.copy_key(&path) == looked_under {
                true => CheckEnd::Settled,
                false => CheckEnd::LookAgain { path },
            };
        };
        let filed_as = copy.filed_as;
        let now = match self.never_saved(&path) {
            Some(_) => self.autosave.copy_key(&path),
            None => CopyKey::Path,
        };
        if filed_as != CopyKey::Path && !now.looked_up().contains(&filed_as) {
            let from = filed_as;
            return CheckEnd::KeyChanged {
                path,
                from,
                to: now,
            };
        }
        // What the answer reads or removes is this very copy.
        self.autosave.file_copy_under(&path, filed_as);
        self.autosave.offer(RecoveryOffer::new(path, &copy));
        CheckEnd::Settled
    }

    /// The person answered the offer shown; `is_held` says whether its
    /// document is held, open or parked.
    pub(crate) fn answer_recovery_offer(
        &mut self,
        choice: RecoveryChoice,
        is_held: bool,
    ) -> RecoveryAnswer {
        let Some(offer) = self.autosave.pop_offer() else {
            return RecoveryAnswer::Nothing;
        };
        if self.autosave.dir().is_none() {
            return RecoveryAnswer::Nothing;
        }
        match choice {
            // Esc: nothing is deleted or loaded; the copy is offered again
            // the next time the document opens. Until then no autosave may
            // overwrite it, and a save must not drop it.
            RecoveryChoice::Later => {
                self.autosave.defer(&offer.path);
                RecoveryAnswer::Nothing
            }
            RecoveryChoice::Discard => RecoveryAnswer::Remove { path: offer.path },
            RecoveryChoice::Restore => self.begin_copy_restore(offer, is_held),
        }
    }

    fn begin_copy_restore(&mut self, offer: RecoveryOffer, is_held: bool) -> RecoveryAnswer {
        // A project has no tab of its own; every other kind does.
        let is_shown = self.is_project_loaded(&offer.path)
            || self.tabs.iter().any(|tab| tab.path == offer.path);
        if !is_shown {
            if !is_held {
                return RecoveryAnswer::Refused(restore_target_closed(&offer.path));
            }
            // A dirty tab closed meanwhile leaves its engine parked and still
            // autosaved: keep the copy protected (the offer blocks writes)
            // and offered for the reopen.
            let name = file_label(&offer.path);
            self.autosave.offer(offer);
            return RecoveryAnswer::Refused(
                Translatable::new(ids::NOTICE_RECOVERY_NEEDS_OPEN).arg("name", name),
            );
        }
        // After a rename the copy may still sit under the old name.
        if self.autosave.move_owed(&offer.path) {
            let name = file_label(&offer.path);
            self.autosave.offer(offer);
            return RecoveryAnswer::StillMoving(
                Translatable::new(ids::NOTICE_RECOVERY_STILL_MOVING).arg("name", name),
            );
        }
        self.autosave.begin_restore(&offer.path);
        // The copy is read off-thread; no write may replace it meanwhile, and
        // none may if the restore is then refused.
        self.autosave.defer(&offer.path);
        RecoveryAnswer::Read { offer }
    }

    /// The read of a copy chosen for Restore ended. A copy that does not go
    /// in is on offer again when it may still hold edits; one that holds none
    /// hands its place back to autosave.
    ///
    /// `owed_sketch` is the board whose open sketch holds changes it has not
    /// taken, as the interface says at this moment; `None` says no board owes
    /// one. Only the interface holds it, so it is no default here: a sketch
    /// this is not told of would be dropped with the board.
    pub(crate) fn recovery_copy_read(
        &mut self,
        loaded: RestoreLoaded,
        owed_sketch: Option<&Path>,
    ) -> CopyRead {
        let RestoreLoaded {
            path: read_at,
            mut offer,
            looked_under,
            result,
        } = loaded;
        let path = self.autosave.finish_restore(&read_at);
        if path != read_at {
            // Renamed while the copy was read: the copy moves to the new
            // path, so a read that missed it says nothing about it.
            offer.path = path.clone();
            if result.is_err() {
                let text = Translatable::new(ids::NOTICE_RECOVERY_RENAMED_WHILE_READING)
                    .arg("name", file_label(&path));
                return self.refuse_copy(offer, text);
            }
        }
        let document = match result {
            Ok(document) => document,
            Err(LoadError::Missing(_)) if self.autosave.copy_key(&path) != looked_under => {
                self.autosave.allow_writes(&path);
                return CopyRead::LookAgain { path };
            }
            Err(error) => return self.copy_not_read(&path, offer, error),
        };
        if !self.holds_document_of(&path, &document) {
            // Closed while the copy was read; the copy stays for the next open.
            self.autosave.allow_writes(&path);
            return CopyRead::Refused(restore_target_closed(&path));
        }
        if self.has_edits_a_copy_would_drop(&path, owed_sketch) {
            // Both versions are worth keeping: the edits live in the open
            // document, the earlier ones in the copy. Autosave stays off for
            // this document (the one sidecar is that copy) and the prompt
            // comes back, so Discard (which resumes autosave) is one click away.
            let text = Translatable::new(ids::NOTICE_RECOVERY_EDITED_DURING_PROMPT)
                .arg("name", file_label(&path));
            return self.refuse_copy(offer, text);
        }
        CopyRead::Fits {
            path,
            offer,
            document,
        }
    }

    fn copy_not_read(&mut self, path: &Path, offer: RecoveryOffer, error: LoadError) -> CopyRead {
        match error {
            // A copy that cannot be parsed protects nothing, and keeping
            // autosave off for it would leave this session's edits
            // unprotected: autosave resumes and replaces it. The reason
            // already says so.
            LoadError::Invalid(reason) => {
                self.autosave.allow_writes(path);
                CopyRead::Refused(untranslated(reason))
            }
            // Nothing left to protect or offer: autosave resumes.
            LoadError::Missing(reason) => {
                self.autosave.allow_writes(path);
                CopyRead::Refused(
                    Translatable::new(ids::NOTICE_RECOVERY_COPY_GONE).arg("reason", reason),
                )
            }
            // The copy may be intact (a lock, permissions): do not let
            // autosave replace it. Offer it again and stay paused.
            LoadError::Unreadable(reason) => {
                let text =
                    Translatable::new(ids::NOTICE_RECOVERY_COPY_UNREADABLE).arg("reason", reason);
                self.refuse_copy(offer, text)
            }
        }
    }

    fn refuse_copy(&mut self, offer: RecoveryOffer, text: Translatable) -> CopyRead {
        self.offer_copy_again(offer);
        CopyRead::Refused(text)
    }

    /// A copy that did not go in is on offer again, which keeps autosave from
    /// replacing it.
    pub(crate) fn offer_copy_again(&mut self, offer: RecoveryOffer) {
        self.autosave.offer(offer);
    }

    /// The document at `path` now holds its copy. The copy is still on disk:
    /// it is tracked, so the next save removes it, and autosave may write
    /// again.
    pub(crate) fn recovery_copy_restored(&mut self, path: &Path) {
        self.autosave.adopt_on_disk(path);
        self.autosave.allow_writes(path);
    }

    /// Is the document at `path` held as the kind `copy` restores?
    fn holds_document_of(&self, path: &Path, copy: &RestoredDocument) -> bool {
        recovery_kinds().any(|kind| kind.holds_as(self, path, copy))
    }

    /// Does the document at `path` hold edits its file or library does not?
    /// The sketch a board owes is one: it goes with the board a copy replaces
    /// (#4562).
    fn has_edits_a_copy_would_drop(&self, path: &Path, owed_sketch: Option<&Path>) -> bool {
        if owed_sketch == Some(path) {
            return true;
        }
        if self.never_saved(path) == Some(NeverSaved::TakesCopy) {
            return false;
        }
        self.is_document_dirty(path)
            || (self.document_saves.is_saving(path)
                && recovery_kinds().any(|kind| kind.waits_for_its_save(self, path)))
            || self.is_row_unsaved(path)
    }

    /// Is a project loaded from the `.snxprj` at `path`?
    pub(crate) fn is_project_loaded(&self, path: &Path) -> bool {
        self.projects.iter().any(|project| project.path == path)
    }

    /// The draft of the open Component Preview whose tab path is `path`.
    pub(crate) fn row_draft_at(&self, path: &Path) -> Option<&RowDraft> {
        if !EditorAddress::is_synthetic_tab_path(path) {
            return None;
        }
        self.row_drafts
            .iter()
            .find(|(address, _)| address.synthetic_tab_path() == path)
            .map(|(_, draft)| draft)
    }

    /// Does the row editor at `path` hold edits that are not in the library?
    /// A save in flight still counts: if it fails the row stays dirty.
    pub(crate) fn is_row_unsaved(&self, path: &Path) -> bool {
        self.row_draft_at(path)
            .is_some_and(|draft| draft.dirty || draft.saving_row.is_some())
    }
}

/// Can the text of a recovery copy go into `notebook`? Not while its file is
/// read, nor when that failed or a newer Signex wrote the file.
pub(super) fn takes_copy(notebook: &NotebookDocument) -> bool {
    let is_read = matches!(notebook.load, NotebookLoad::Open | NotebookLoad::Missing);
    is_read && !notebook.is_read_only()
}

/// The document closed before its copy could go in; the copy stays.
fn restore_target_closed(path: &Path) -> Translatable {
    Translatable::new(ids::NOTICE_RECOVERY_TARGET_CLOSED).arg("name", file_label(path))
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;
    use crate::app::{Signex, SymbolDocument};
    use crate::autosave::DocStamp;
    use crate::autosave::recovery::Recoverable;

    const STAMP: DocStamp = DocStamp { revision: 1 };

    fn offer(path: &Path) -> RecoveryOffer {
        RecoveryOffer::new(path.to_path_buf(), &copy())
    }

    fn copy() -> Recoverable {
        Recoverable {
            age_secs: 0,
            older_than_file: false,
            saved_age_secs: Some(0),
            checked_at: SystemTime::UNIX_EPOCH,
            filed_as: CopyKey::Path,
        }
    }

    /// A symbol save clears the editor's own flag when it starts. A copy that
    /// lands before the write has must not replace what is being saved.
    #[test]
    fn a_copy_read_while_its_symbol_is_being_saved_is_offered_again() {
        let path = PathBuf::from("/w/saving.snxsym");
        let mut app = Signex::new().0;
        let docs = &mut app.document_state;
        let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("A"));
        let editor = SymbolDocument::new(path.clone(), file.clone());
        docs.symbol_editors.insert(path.clone(), editor);
        let _writing = docs.document_saves.begin(path.clone(), Vec::new());
        assert!(!docs.is_document_dirty(&path));

        let loaded = RestoreLoaded {
            path: path.clone(),
            offer: offer(&path),
            looked_under: Default::default(),
            result: Ok(RestoredDocument::Symbol(Box::new(file))),
        };
        let read = docs.recovery_copy_read(loaded, None);

        assert!(matches!(read, CopyRead::Refused(_)));
        assert_eq!(docs.autosave.current_offer(), Some(&offer(&path)));
        assert!(!docs.autosave.needs_write(&path, STAMP), "still protected");
    }

    /// The document closed while its check ran: nothing asks about it, and
    /// the check no longer holds autosave back.
    #[test]
    fn a_check_that_ends_after_its_document_closed_offers_nothing() {
        let path = PathBuf::from("/w/closed.snxsch");
        let mut app = Signex::new().0;
        let docs = &mut app.document_state;
        docs.autosave.begin_check(&path);

        let ended = docs.recovery_check_ended(
            RecoveryChecked {
                path: path.clone(),
                looked_under: CopyKey::Path,
                result: Ok(Some(copy())),
            },
            false,
        );

        assert_eq!(ended, CheckEnd::Settled);
        assert!(docs.autosave.current_offer().is_none());
        assert!(docs.autosave.needs_write(&path, STAMP));
    }

    /// A notebook of a loaded project at the path that is returned, and a
    /// recovery folder. `text` is its file's.
    fn with_notebook(text: Option<&str>) -> (Signex, ProjectId, PathBuf) {
        let mut app =
            crate::app::handlers::menu::export::tests::app_workspace("/w/recovery-owed", &[]);
        let docs = &mut app.document_state;
        docs.autosave.set_dir(Some(PathBuf::from("/w/recovery")));
        let id = docs.projects[0].id;
        let path = docs.notebook_path_of(id).expect("a loaded project");
        let mut notebook = NotebookDocument::reading(path.clone());
        match text {
            Some(text) => notebook.open_text(text).expect("a notebook"),
            None => notebook.load = NotebookLoad::Missing,
        }
        docs.notebooks.insert(id, notebook);
        (app, id, path)
    }

    /// What the next `update` looks for.
    fn due(docs: &mut DocumentState) -> Vec<PathBuf> {
        std::mem::take(&mut docs.recovery_check_due)
    }

    #[test]
    fn a_read_notebook_is_looked_up_by_path_and_a_missing_one_by_its_project() {
        let (mut app, id, path) = with_notebook(Some("= A\n"));
        let docs = &mut app.document_state;
        docs.owe_notebook_check(id);
        assert_eq!(due(docs), std::slice::from_ref(&path));
        assert_eq!(docs.autosave.copy_key(&path), CopyKey::Path);

        let (mut app, id, path) = with_notebook(None);
        let docs = &mut app.document_state;
        docs.owe_notebook_check(id);
        assert_eq!(due(docs), std::slice::from_ref(&path));
        let key = CopyKey::NeverSaved { project: None };
        assert_eq!(docs.autosave.copy_key(&path), key);

        // Its file came from elsewhere: nothing is found under the old key,
        // so the copy is looked for by the path.
        let notebook = docs.notebooks.get_mut(&id).expect("held");
        notebook.open_text("= A\n").expect("a notebook");
        docs.owe_notebook_check(id);
        assert_eq!(due(docs), std::slice::from_ref(&path));
        let ended = docs.recovery_check_ended(
            RecoveryChecked {
                path: path.clone(),
                looked_under: key,
                result: Ok(None),
            },
            true,
        );
        assert_eq!(ended, CheckEnd::LookAgain { path: path.clone() });
        assert_eq!(docs.autosave.copy_key(&path), CopyKey::Path);
    }

    /// While it is read, when that failed, with a newer Signex's file, and
    /// with a copy the person was asked about already.
    #[test]
    fn a_notebook_that_takes_no_copy_now_is_not_looked_up() {
        for load in [NotebookLoad::Reading, NotebookLoad::Failed("why".into())] {
            let (mut app, id, _) = with_notebook(None);
            let docs = &mut app.document_state;
            docs.notebooks.get_mut(&id).expect("held").load = load;
            docs.owe_notebook_check(id);
            assert!(due(docs).is_empty());
        }
        let newer = "+++\nformat = \"snxnbk/1.99\"\n+++\n= A\n";
        let (mut app, id, _) = with_notebook(Some(newer));
        let docs = &mut app.document_state;
        assert!(docs.notebooks[&id].is_read_only(), "fixture");
        docs.owe_notebook_check(id);
        assert!(due(docs).is_empty());

        let (mut app, id, path) = with_notebook(Some("= A\n"));
        let docs = &mut app.document_state;
        docs.autosave.offer(offer(&path));
        docs.owe_notebook_check(id);
        assert!(due(docs).is_empty());
    }

    /// A copy kept for later is asked about again when the tab opens, and not
    /// over unsaved text.
    #[test]
    fn a_reopened_notebook_tab_asks_again_about_a_copy_kept_for_later() {
        let (mut app, id, path) = with_notebook(Some("= A\n"));
        let docs = &mut app.document_state;
        docs.notebook_tab_opened(id, &path);
        assert!(due(docs).is_empty(), "there is none");

        docs.autosave.defer(&path);
        docs.notebooks.get_mut(&id).expect("held").body = Some("= Typed\n".into());
        docs.notebook_tab_opened(id, &path);
        assert!(due(docs).is_empty());
        assert!(!docs.autosave.needs_write(&path, STAMP), "still protected");

        docs.notebooks.get_mut(&id).expect("held").body = Some("= A\n".into());
        docs.notebook_tab_opened(id, &path);
        assert_eq!(due(docs), std::slice::from_ref(&path));
        assert!(!docs.autosave.needs_write(&path, STAMP), "while it looks");
    }

    /// The answer takes the first offer and leaves the next one waiting.
    #[test]
    fn an_answer_is_for_the_offer_shown_only() {
        let (first, second) = (PathBuf::from("/w/a.snxsch"), PathBuf::from("/w/b.snxsch"));
        let mut app = Signex::new().0;
        let docs = &mut app.document_state;
        docs.autosave.set_dir(Some(PathBuf::from("/w/recovery")));
        docs.autosave.offer(offer(&first));
        docs.autosave.offer(offer(&second));

        let answer = docs.answer_recovery_offer(RecoveryChoice::Discard, true);

        assert!(matches!(answer, RecoveryAnswer::Remove { path, .. } if path == first));
        assert_eq!(docs.autosave.current_offer(), Some(&offer(&second)));
    }
}

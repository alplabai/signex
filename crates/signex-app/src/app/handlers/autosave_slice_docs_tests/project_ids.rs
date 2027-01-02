//! The copy of a document that was never saved is filed by the id in the file
//! of its project as well as by its path (#4512), so a new project at the
//! path of a deleted one is offered none of its copies and writes over none.
//! From the first save on the path alone decides, as for every document with
//! a file.

use super::*;

impl Bench {
    /// [`Self::start`] with the id `project` in the project's file.
    fn start_as(&self, project: DocumentId) -> Run<'_> {
        let mut run = self.start();
        run.app.document_state.projects[0].data.document_id = Some(project);
        run
    }

    /// [`Self::start_as`] for the copy of a project folder, opened beside
    /// its original: both files hold `shared`, and two open projects do not
    /// share an id, so this one has another in memory, which is the answer
    /// too. The original is the first of the open projects.
    fn start_beside_original(&self, shared: DocumentId) -> (Run<'_>, DocumentId) {
        let mut run = self.start_as(shared);
        let folder = self.root.path().join("original");
        std::fs::create_dir_all(&folder).expect("the original's folder");
        let mut other = app_workspace(&folder.to_string_lossy(), &[]);
        let mut original = other.document_state.projects.remove(0);
        original.id = run.app.document_state.mint_project_id();
        original.data.document_id = Some(shared);
        run.app.document_state.projects.insert(0, original);
        run.app.reconcile_document_ids();
        let projects = &run.app.document_state.projects;
        assert_eq!(projects[0].data.document_id, Some(shared), "fixture");
        let own = projects[1].data.document_id.expect("an id");
        assert_ne!(own, shared, "fixture");
        (run, own)
    }

    /// Where the original's document of the same name is.
    fn file_of_original(&self) -> PathBuf {
        self.file_in(&self.root.path().join("original"))
    }
}

/// Save the project that [`Bench::start_beside_original`] opened beside its
/// original: its file holds `own` from here on. With `is_edited` the project
/// is edited while the save runs, and stays unsaved.
fn save_duplicated_project(run: &mut Run<'_>, own: DocumentId, is_edited: bool) {
    let docs = &mut run.app.document_state;
    let (id, path) = (docs.projects[1].id, docs.projects[1].path.clone());
    docs.mark_document_dirty(&path);
    crate::test_adapter::saves_to_disk(&mut run.app);
    let task = run.app.begin_project_save(id).expect("the save starts");
    if is_edited {
        run.app.document_state.projects[1].data.description = Some("typed meanwhile".into());
    }
    settle_task(&mut run.app, task);
    let is_dirty = run.app.document_state.is_document_dirty(&path);
    assert_eq!(is_dirty, is_edited, "unsaved after an edit only");
    let written = bytes(&path);
    let in_file = signex_types::format::document_id_in_header("snxprj", &written);
    assert_eq!(in_file, Some(own), "the file holds the new id");
}

#[test]
fn a_new_project_at_the_path_of_a_deleted_one_is_offered_nothing() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let (deleted, new) = (DocumentId::new(), DocumentId::new());
        let mut run = bench.start_as(deleted);
        run.new_document();
        run.edit();
        run.tick();
        let left = bytes(&bench.new_copy(Some(deleted)));
        drop(run);

        let mut run = bench.start_as(new);
        run.new_document();
        assert_eq!(run.offered(), None, "{kind:?}");
        run.edit();
        run.edit();
        run.tick();
        assert_ne!(bytes(&bench.new_copy(Some(new))), left, "{kind:?}: its own");
        assert_eq!(bytes(&bench.new_copy(Some(deleted))), left, "{kind:?}");
        drop(run);

        let mut run = bench.start_as(new);
        run.new_document();
        run.answer(RecoveryChoice::Restore);
        assert_eq!(run.shown(), 2, "{kind:?}: its own comes back");
        run.save();
        assert!(!bench.new_copy(Some(new)).exists(), "{kind:?}: saved");
        assert_eq!(run.offered(), None, "{kind:?}: nor after the save");
        assert_eq!(bytes(&bench.new_copy(Some(deleted))), left, "{kind:?}");
    }
}

/// Discard removes the copy that was offered and not the other project's.
#[test]
fn a_discard_removes_the_offered_copy_only() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let (one, other) = (DocumentId::new(), DocumentId::new());
        for project in [one, other] {
            let mut run = bench.start_as(project);
            run.new_document();
            run.edit();
            run.tick();
        }
        let mut run = bench.start_as(one);
        run.new_document();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
        run.answer(RecoveryChoice::Discard);
        assert!(!bench.new_copy(Some(one)).exists(), "{kind:?}");
        assert!(bench.new_copy(Some(other)).is_file(), "{kind:?}");
    }
}

/// The file of an older project holds no id until it is saved; the one made
/// at its open names nothing a later run could find. The copy of then is
/// found once the file has an id, and removed where it was found.
#[test]
fn a_project_that_gets_its_id_later_is_still_offered_its_copy() {
    for kind in KINDS {
        for choice in [RecoveryChoice::Restore, RecoveryChoice::Discard] {
            let what = format!("{kind:?}, {choice:?}");
            let bench = Bench::empty(kind);
            let id = DocumentId::new();
            let mut run = bench.start_as(id);
            let project = run.app.document_state.projects[0].id;
            (run.app.document_state.document_ids).project_id_replaced(project, None);
            run.new_document();
            run.edit();
            run.tick();
            assert!(bench.new_copy(None).is_file(), "{what}");
            assert!(!bench.new_copy(Some(id)).exists(), "{what}");
            drop(run);

            let mut run = bench.start_as(id);
            run.new_document();
            assert_eq!(run.offered(), Some(bench.file()), "{what}");
            run.answer(choice);
            if choice == RecoveryChoice::Restore {
                assert_eq!(run.shown(), 1, "{what}");
                assert!(bench.new_copy(None).is_file(), "{what}: until a save");
                run.save();
            }
            assert!(!bench.new_copy(None).exists(), "{what}");
        }
    }
}

/// The copy of a document that had a file is not the new document's: it is
/// left alone, and offered when the new one gets its file there.
#[test]
fn a_copy_left_by_a_deleted_file_waits_for_the_first_save() {
    for kind in KINDS {
        let bench = Bench::saved(kind);
        bench.crash_after_an_edit();
        let left = bytes(&bench.copy());
        std::fs::remove_file(bench.file()).expect("deleted");

        let mut run = bench.start_as(DocumentId::new());
        run.new_document();
        assert_eq!(run.offered(), None, "{kind:?}: never saved");
        run.edit();
        run.edit();
        run.tick();
        run.save();

        assert_eq!(bytes(&bench.copy()), left, "{kind:?}");
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
    }
}

/// A copy kept for later is found again after the document was saved.
#[test]
fn a_first_save_takes_an_unanswered_copy_along() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let id = DocumentId::new();
        let mut run = bench.start_as(id);
        run.new_document();
        run.edit();
        run.tick();
        let copy = bytes(&bench.new_copy(Some(id)));
        drop(run);

        let mut run = bench.start_as(id);
        run.new_document();
        run.answer(RecoveryChoice::Later);
        run.edit();
        run.edit();
        run.save();
        assert_eq!(bytes(&bench.copy()), copy, "{kind:?}: filed by its path");
        assert!(!bench.new_copy(Some(id)).exists(), "{kind:?}");
        drop(run);

        let run = bench.run();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
    }
}

/// Edits made while the first save ran keep their copy, which the next open
/// of the file finds.
#[test]
fn a_first_save_keeps_the_copy_of_edits_it_does_not_write() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let id = DocumentId::new();
        let mut run = bench.start_as(id);
        run.new_document();
        run.edit();
        let save = run.begin_save();
        run.edit();
        run.tick();
        settle_task(&mut run.app, save);
        assert!(run.is_dirty(), "{kind:?}: the later edit");
        assert!(bench.copy().is_file(), "{kind:?}: filed by its path");
        assert!(!bench.new_copy(Some(id)).exists(), "{kind:?}");
        drop(run);

        let mut run = bench.run();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
        run.answer(RecoveryChoice::Restore);
        assert_eq!(run.shown(), 2, "{kind:?}");
    }
}

/// Two open projects do not share an id: the later one gets another in
/// memory, as a duplicated folder does beside its original. Its file still
/// holds the shared one, and so does the name of its copy.
#[test]
fn a_duplicated_project_beside_its_original_is_offered_its_copy() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let shared = DocumentId::new();
        let mut run = bench.start_as(shared);
        run.new_document();
        run.edit();
        run.tick();
        assert!(bench.new_copy(Some(shared)).is_file(), "{kind:?}");
        drop(run);

        let (mut run, _) = bench.start_beside_original(shared);
        run.new_document();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
        run.answer(RecoveryChoice::Restore);
        assert_eq!(run.shown(), 1, "{kind:?}");
    }
}

/// The save of the duplicated project writes its own id into the file, where
/// the next run reads it: the copy from before the save moves there, and the
/// one after it is written there. The original has the shared id still, and
/// its copy stays.
#[test]
fn the_copies_follow_the_id_a_save_of_the_project_writes() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let shared = DocumentId::new();
        let (mut run, own) = bench.start_beside_original(shared);
        run.new_document();
        run.edit();
        let docs = &mut run.app.document_state;
        docs.active_path = None;
        docs.active_project = Some(docs.projects[0].id);
        run.new_document();
        let other = bench.file_of_original();
        run.edit_at(other.clone());
        run.tick();
        let others = sidecar::never_saved_path(&bench.recovery(), &other, Some(shared));
        let kept = bytes(&others);
        let before = bytes(&bench.new_copy(Some(shared)));

        save_duplicated_project(&mut run, own, false);
        assert_eq!(bytes(&bench.new_copy(Some(own))), before, "{kind:?}: moved");
        assert!(!bench.new_copy(Some(shared)).exists(), "{kind:?}");

        run.edit();
        run.tick();
        assert_ne!(bytes(&bench.new_copy(Some(own))), before, "{kind:?}: newer");
        assert!(!bench.new_copy(Some(shared)).exists(), "{kind:?}");
        assert_eq!(bytes(&others), kept, "{kind:?}: the original's");
        let strayed = sidecar::never_saved_path(&bench.recovery(), &other, Some(own));
        assert!(!strayed.exists(), "{kind:?}");
        drop(run);

        let mut run = bench.start_as(own);
        run.new_document();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
        run.answer(RecoveryChoice::Restore);
        assert_eq!(run.shown(), 2, "{kind:?}: both edits");
    }
}

/// A copy is being written while the project is saved: it lands under the
/// old id, moves to the new one, and not to the path, where New does not
/// look.
#[test]
fn a_copy_written_while_the_project_is_saved_follows_its_id() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let shared = DocumentId::new();
        let (mut run, own) = bench.start_beside_original(shared);
        run.new_document();
        run.edit();
        let write = run.app.update(Message::Autosave(AutosaveMsg::Ticked));
        save_duplicated_project(&mut run, own, false);
        settle_task(&mut run.app, write);

        assert!(bench.new_copy(Some(own)).is_file(), "{kind:?}");
        assert!(!bench.new_copy(Some(shared)).exists(), "{kind:?}");
        assert!(!bench.copy().exists(), "{kind:?}: never saved");
        drop(run);

        let mut run = bench.start_as(own);
        run.new_document();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
    }
}

/// A copy kept for later moves with the id too, as it is, also when the
/// project was edited while its save ran.
#[test]
fn an_unanswered_copy_follows_the_id_a_save_of_the_project_writes() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let shared = DocumentId::new();
        let mut run = bench.start_as(shared);
        run.new_document();
        run.edit();
        run.tick();
        let left = bytes(&bench.new_copy(Some(shared)));
        drop(run);

        let (mut run, own) = bench.start_beside_original(shared);
        run.new_document();
        run.answer(RecoveryChoice::Later);
        save_duplicated_project(&mut run, own, true);
        run.edit();
        run.edit();
        run.tick();
        assert_eq!(bytes(&bench.new_copy(Some(own))), left, "{kind:?}");
        assert!(!bench.new_copy(Some(shared)).exists(), "{kind:?}");
    }
}

/// The project is saved, and the copy of an earlier run moved, before a look
/// for it or a read of it under the old id runs: the copy is found under the
/// new one. It is not said to be gone, and no autosave writes over it.
#[test]
fn a_copy_that_moved_before_it_was_looked_at_is_found_at_its_new_id() {
    for kind in KINDS {
        for is_read in [false, true] {
            let what = format!("{kind:?}, read: {is_read}");
            let bench = Bench::empty(kind);
            let shared = DocumentId::new();
            let mut run = bench.start_as(shared);
            run.new_document();
            run.edit();
            run.tick();
            let filed = bench.new_copy(Some(shared));
            let left = bytes(&filed);
            drop(run);

            let (mut run, own) = bench.start_beside_original(shared);
            let late = if is_read {
                run.new_document();
                let restore = AutosaveMsg::Recovery(RecoveryChoice::Restore);
                run.app.update(Message::Autosave(restore))
            } else {
                // New's own check finds nothing; the one held back is late.
                std::fs::remove_file(&filed).expect("removed");
                run.new_document();
                std::fs::write(&filed, &left).expect("back");
                run.app.autosave_check_recovery(&bench.file())
            };
            save_duplicated_project(&mut run, own, false);
            assert!(!filed.exists(), "{what}: moved");
            settle_task(&mut run.app, late);

            assert_eq!(run.offered(), Some(bench.file()), "{what}");
            let notice = &run.app.document_view.error_notice;
            assert!(notice.is_none(), "{what}: not gone");
            run.edit();
            run.edit();
            run.tick();
            assert_eq!(bytes(&bench.new_copy(Some(own))), left, "{what}");
        }
    }
}

/// The copy is discarded while its move to another key runs: the move itself
/// removes what it brought, and leaves a newer copy that was there already.
#[test]
fn a_move_of_a_discarded_copy_leaves_only_what_was_there_before() {
    use crate::app::core::recovery_names::CopyKey;
    use crate::app::handlers::autosave_filing::file_copy_to;

    for kind in KINDS {
        for is_taken in [false, true] {
            let what = format!("{kind:?}, taken: {is_taken}");
            let bench = Bench::empty(kind);
            let (old, new) = (DocumentId::new(), DocumentId::new());
            let mut run = bench.start_as(old);
            run.new_document();
            run.edit();
            run.tick();
            let (from, to) = (bench.new_copy(Some(old)), bench.new_copy(Some(new)));
            if is_taken {
                let hour = std::time::Duration::from_secs(3600);
                let earlier = std::time::SystemTime::now() - hour;
                let copy = std::fs::File::options().write(true).open(&from);
                let aged = copy.and_then(|copy| copy.set_modified(earlier));
                aged.expect("the moving copy is the older one");
                std::fs::write(&to, "there before").expect("written");
            }

            let [from_key, to_key] = [old, new].map(|id| CopyKey::NeverSaved { project: Some(id) });
            let moving = file_copy_to(&mut run.app, bench.file(), from_key, to_key);
            // As a discard does first; the removal it also starts is left
            // out, so that the move is alone with the copy.
            run.app.document_state.autosave.forget(&bench.file());
            settle_task(&mut run.app, moving);

            assert!(!from.exists(), "{what}");
            let kept = to.exists().then(|| bytes(&to));
            let expected = is_taken.then(|| b"there before".to_vec());
            assert_eq!(kept, expected, "{what}");
        }
    }
}

/// The look for a copy ends after the first save landed: the copy is filed
/// by the path of the file, and offered as a copy of it.
#[test]
fn a_check_that_ends_after_the_first_save_files_the_copy_by_path() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let id = DocumentId::new();
        let mut run = bench.start_as(id);
        run.new_document();
        run.edit();
        run.tick();
        let filed = bench.new_copy(Some(id));
        let left = bytes(&filed);
        drop(run);

        // New's own check finds nothing; the one held back finds the copy.
        std::fs::remove_file(&filed).expect("removed");
        let mut run = bench.start_as(id);
        run.new_document();
        std::fs::write(&filed, &left).expect("back");
        let check = run.app.autosave_check_recovery(&bench.file());
        run.edit();
        run.edit();
        run.save();
        assert!(filed.is_file(), "{kind:?}: not looked at yet");
        settle_task(&mut run.app, check);

        assert!(!filed.exists(), "{kind:?}");
        assert_eq!(bytes(&bench.copy()), left, "{kind:?}: filed by its path");
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
        run.answer(RecoveryChoice::Discard);
        assert!(!bench.copy().exists(), "{kind:?}: the one offered");
    }
}

/// A newer copy is being written while the first save lands: it goes to the
/// path of the file too, over the older one the save took along.
#[test]
fn a_copy_written_while_the_first_save_lands_is_filed_by_path() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let id = DocumentId::new();
        let mut run = bench.start_as(id);
        run.new_document();
        run.edit();
        run.tick();
        let save = run.begin_save();
        run.edit();
        let write = run.app.update(Message::Autosave(AutosaveMsg::Ticked));
        settle_task(&mut run.app, save);
        assert!(run.is_dirty(), "{kind:?}: the later edit");
        settle_task(&mut run.app, write);
        assert!(!bench.new_copy(Some(id)).exists(), "{kind:?}");
        drop(run);

        let mut run = bench.run();
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
        run.answer(RecoveryChoice::Restore);
        assert_eq!(run.shown(), 2, "{kind:?}: the newer copy");
    }
}

/// A new document that takes a file another program put at its path has a
/// file from then on, as after its first save.
#[test]
fn a_new_document_that_takes_a_file_from_disk_is_filed_by_path() {
    for kind in KINDS {
        let bench = Bench::saved(kind);
        bench.crash_after_an_edit();
        let left = bytes(&bench.copy());
        std::fs::remove_file(bench.file()).expect("deleted");

        let id = DocumentId::new();
        let mut run = bench.start_as(id);
        run.new_document();
        run.edit();
        run.tick();
        bench.write_outside();
        // A job and a notebook have a reload of their own, which the card's
        // Reload asks first.
        let reload = match kind {
            Kind::Diagram => run.app.start_disk_reload(bench.file()),
            Kind::Job => (run.app.reload_output_job_at(&bench.file())).expect("the job is held"),
            Kind::Notebook => (run.app.reload_notebook_at(&bench.file())).expect("it is held"),
        };
        settle_task(&mut run.app, reload);

        assert_eq!(run.shown(), 2, "{kind:?}: the file's");
        assert!(
            !bench.new_copy(Some(id)).exists(),
            "{kind:?}: its edits went"
        );
        assert_eq!(bytes(&bench.copy()), left, "{kind:?}");
        assert_eq!(run.offered(), Some(bench.file()), "{kind:?}");
    }
}

/// A rename of the folder takes the copy along under the same project.
#[test]
fn the_copy_of_a_new_document_follows_its_renamed_folder() {
    for kind in KINDS {
        let bench = Bench::empty(kind);
        let id = DocumentId::new();
        let mut run = bench.start_as(id);
        run.new_document();
        run.edit();
        run.tick();
        let old = bench.new_copy(Some(id));
        let left = bytes(&old);

        let folder = bench.root.path().join("renamed");
        std::fs::rename(bench.project(), &folder).expect("renamed");
        let moved = bench.file_in(&folder);
        let project = &run.app.document_state.projects[0];
        let job = crate::app::ProjectRenameJob {
            project_id: project.id,
            recent_key: project.path.clone(),
            old_dir: bench.project(),
            new_dir: folder,
            old_stem: "ProjectA".into(),
            new_stem: "ProjectA".into(),
        };
        run.app.rekey_project_folder(0, &job);
        let moves = run.app.autosave_flush_moves();
        settle_task(&mut run.app, moves);

        assert!(!old.exists(), "{kind:?}");
        let new = sidecar::never_saved_path(&bench.recovery(), &moved, Some(id));
        assert_eq!(bytes(&new), left, "{kind:?}");
    }
}

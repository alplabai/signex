//! The order a project's save asks its questions in, and the order its
//! worker's report is taken in. The project's folder is a real one, bound;
//! nothing is written to it.

use std::path::PathBuf;
use std::time::SystemTime;

use super::{
    LibraryEnd, ProjectEnd, ProjectLanding, ProjectLeft, ProjectSaveAnswers, ProjectSaveRequest,
    ProjectSaveWrite, ended_before_libraries,
};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{
    DiskCheck, ProjectId, ProjectWriteEnd, SaveExpect, SaveStep, StoreAnswers,
};
use crate::app::{Message, ProjectMsg, ProjectTabMsg, Signex};
use crate::library::NewLibraryDefaults;
use crate::library::commands::PendingLibrarySpec;
use crate::persist::{ContentHash, DiskDrift, LibraryCreated, ProjectSaveDone, SaveOutcome};

/// A bound project, unsaved.
struct Scene {
    app: Signex,
    id: ProjectId,
    file: PathBuf,
    dir: tempfile::TempDir,
}

fn scene() -> Scene {
    let dir = tempfile::tempdir().expect("dir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    bound_project(&mut app, dir.path());
    let id = app.document_state.projects[0].id;
    let file = app.document_state.projects[0].path.clone();
    // Known as its file holds it, and changed since.
    app.document_state.mark_document_clean(&file);
    app.document_state.mark_document_dirty(&file);
    assert!(app.document_state.has_project_saved_state(&file));
    Scene { app, id, file, dir }
}

impl Scene {
    fn plan(&mut self, has_store: bool) -> anyhow::Result<SaveStep<ProjectSaveWrite>> {
        let request = ProjectSaveRequest {
            project_id: self.id,
            check: DiskCheck::Compare,
            asked_by: self.app.window_subject(),
        };
        let answers = ProjectSaveAnswers {
            store: StoreAnswers {
                has_store,
                is_binding: &|_| false,
            },
            left: None,
            defaults: &NewLibraryDefaults::default(),
        };
        self.app.document_state.plan_project_save(request, answers)
    }

    fn step(&mut self, has_store: bool) -> SaveStep<ProjectSaveWrite> {
        self.plan(has_store).expect("not refused")
    }

    /// The person types `text` as the project's description.
    fn describe(&mut self, text: &str) {
        let edit = ProjectTabMsg::DescriptionEdited {
            project_id: self.id,
            text: text.into(),
        };
        drop(self.app.update(Message::Project(ProjectMsg::Tab(edit))));
    }

    fn undo_steps(&self) -> usize {
        self.app.document_state.general_history[&self.id].position()
    }

    /// The project asks for the library `name`, which the worker created or
    /// could not.
    fn pending(&mut self, name: &str, result: Result<(), String>) -> LibraryCreated {
        let library_id = uuid::Uuid::now_v7();
        let spec = PendingLibrarySpec {
            lib_path: self.dir.path().join(format!("{name}.snxlib")),
            enable_git: false,
            use_lfs: false,
            display_name: name.into(),
        };
        let pending = &mut self.app.document_state.projects[0].pending_libraries;
        pending.insert(library_id, spec.clone());
        LibraryCreated {
            library_id,
            spec,
            result,
            lfs_rules_skipped: false,
        }
    }

    /// The worker of a write of `bytes` reported.
    fn land(
        &mut self,
        bytes: Vec<u8>,
        libraries: Vec<LibraryCreated>,
        result: Result<SaveOutcome, String>,
    ) -> ProjectLanding {
        let docs = &mut self.app.document_state;
        let sequence = (docs.begin_store_job(&self.file, Vec::new(), None)).sequence();
        let done = ProjectSaveDone {
            project_id: self.id,
            path: self.file.clone(),
            sequence,
            bytes,
            libraries,
            result,
        };
        docs.land_project_save(done, None, SystemTime::UNIX_EPOCH)
    }

    fn encoded(&self) -> Vec<u8> {
        let data = &self.app.document_state.projects[0].data;
        signex_types::project::encode_project(data).expect("encode")
    }

    fn failure(&self) -> Option<&str> {
        self.app.document_state.document_saves.failure(&self.file)
    }
}

#[test]
fn a_clean_project_has_nothing_to_write_whatever_would_refuse_it() {
    let mut s = scene();
    s.app.document_state.branch_switch = Some(s.dir.path().into());
    assert!(s.plan(true).is_err(), "unsaved: the switch refuses it");

    s.app.document_state.mark_document_clean(&s.file);
    assert!(matches!(s.step(false), SaveStep::NothingToWrite));
}

/// What would refuse it now may have passed when it runs.
#[test]
fn a_project_save_behind_its_own_write_is_queued_unchecked() {
    let mut s = scene();
    s.app.document_state.branch_switch = Some(s.dir.path().into());
    (s.app.document_state.document_saves).store_write_started(&s.file);
    assert!(matches!(s.step(true), SaveStep::Queued));
}

#[test]
fn a_project_that_is_written_carries_its_plan_and_what_it_compares_with() {
    let mut s = scene();
    let loaded = ContentHash::of(b"loaded");
    (s.app.document_state.document_saves).set_baseline(s.file.clone(), loaded);
    let SaveStep::Write(write) = s.step(true) else {
        panic!("it is written now");
    };
    assert_eq!(write.plan.path, s.file);
    assert_eq!(write.expect, SaveExpect::Recorded);
    assert_eq!(write.recorded, Some(loaded));
    // Only planned: the token is taken after this.
    let saves = &s.app.document_state.document_saves;
    assert!(!saves.is_store_writing(&s.file));
}

/// A library made for a project whose own write is then refused would be
/// listed nowhere.
#[test]
fn a_changed_project_file_ends_the_save_before_a_library_is_created() {
    let mut s = scene();
    let SaveStep::Write(write) = s.step(true) else {
        panic!("it is written now");
    };
    let unread = || panic!("a save that creates no library does not look");
    assert!(ended_before_libraries(&write.plan, unread).is_none());

    s.pending("Made", Ok(()));
    let SaveStep::Write(write) = s.step(true) else {
        panic!("it is written now");
    };
    let plan = &write.plan;
    assert_eq!(plan.pending.len(), 1);
    assert!(
        ended_before_libraries(plan, || Ok(None)).is_none(),
        "as known"
    );

    let theirs = Some(ContentHash::of(b"theirs"));
    let changed = || Ok(Some((DiskDrift::Changed, theirs)));
    let ended = ended_before_libraries(plan, changed).expect("ended");
    let drift = SaveOutcome::DiskChanged(DiskDrift::Changed);
    assert_eq!(ended.result, Ok(drift));
    assert_eq!(ended.seen, Some(theirs), "the card offers what was found");

    let failed = ended_before_libraries(plan, || Err("not read".into())).expect("ended");
    assert_eq!(failed.result, Err("not read".into()));
    assert_eq!(failed.seen, None);
}

/// What is typed after a save is its own undo step, but only after one that
/// writes: a queued save encodes the project when it runs.
#[test]
fn only_a_save_that_is_written_ends_the_typing_run() {
    let mut s = scene();
    s.describe("a");
    let typed = s.undo_steps();
    assert!(s.plan(false).is_err(), "no store");
    s.describe("ab");
    assert_eq!(s.undo_steps(), typed, "still one run");

    assert!(matches!(s.step(true), SaveStep::Write(_)));
    s.describe("abc");
    assert_eq!(s.undo_steps(), typed + 1);
}

#[test]
fn a_landed_write_leaves_the_project_clean_and_the_file_known() {
    let mut s = scene();
    let bytes = s.encoded();
    let landing = s.land(bytes.clone(), Vec::new(), Ok(SaveOutcome::Written));
    let ProjectEnd::Written { left, .. } = landing.end else {
        panic!("it was written");
    };
    assert_eq!(left, ProjectLeft::Clean);
    assert!(!s.app.document_state.is_document_dirty(&s.file));
    let saves = &s.app.document_state.document_saves;
    assert_eq!(saves.baseline(&s.file), Some(ContentHash::of(&bytes)));

    s.app.document_state.mark_document_dirty(&s.file);
    let landing = s.land(b"older".to_vec(), Vec::new(), Ok(SaveOutcome::Written));
    let ProjectEnd::Written { left, .. } = landing.end else {
        panic!("it was written");
    };
    assert_eq!(left, ProjectLeft::Unsaved, "it changed meanwhile");
}

/// The library is on disk, so a next save must not create it again.
#[test]
fn a_created_library_is_listed_also_when_the_write_failed() {
    let mut s = scene();
    let made = s.pending("Made", Ok(()));
    let landing = s.land(Vec::new(), vec![made], Err("disk full".into()));
    assert_eq!(landing.libraries[0].end, LibraryEnd::Listed);
    let project = &s.app.document_state.projects[0];
    assert!(project.pending_libraries.is_empty());
    assert_eq!(project.data.libraries.len(), 1);
    assert_eq!(s.failure(), Some("disk full"));
}

/// The libraries are taken before the project is compared with what was
/// written, which lists them.
#[test]
fn a_project_written_with_its_new_library_is_clean() {
    let mut s = scene();
    let made = s.pending("Made", Ok(()));
    let mut twin = s.app.document_state.projects[0].data.clone();
    crate::library::commands::register_library_entry(
        &mut twin,
        &made.spec.lib_path,
        made.library_id,
        s.app.document_state.projects[0].case_fold,
    );
    let bytes = signex_types::project::encode_project(&twin).expect("encode");
    let landing = s.land(bytes, vec![made], Ok(SaveOutcome::Written));
    let is_clean = matches!(
        landing.end,
        ProjectEnd::Written {
            left: ProjectLeft::Clean,
            ..
        }
    );
    assert!(is_clean);
}

/// A Save All names the reason recorded last: the missing library.
#[test]
fn a_library_that_was_not_created_is_the_reason_kept() {
    for result in [
        Ok(SaveOutcome::Written),
        Ok(SaveOutcome::DiskChanged(DiskDrift::Changed)),
        Err("disk full".to_string()),
    ] {
        let mut s = scene();
        let lost = s.pending("Lost", Err("no space".into()));
        let bytes = s.encoded();
        let landing = s.land(bytes, vec![lost], result);
        let why = landing.unmade.expect("said");
        assert!(why.contains("1 new library") && why.contains("Lost (no space)"));
        assert_eq!(s.failure(), Some(why.as_str()));
        let project = &s.app.document_state.projects[0];
        assert_eq!(project.pending_libraries.len(), 1, "tried again");
        assert!(s.app.document_state.is_document_dirty(&s.file));
    }
}

#[test]
fn a_drifted_file_keeps_the_project_unsaved_for_that_reason() {
    let mut s = scene();
    let drifted = Ok(SaveOutcome::DiskChanged(DiskDrift::Changed));
    let landing = s.land(Vec::new(), Vec::new(), drifted);
    let is_said = matches!(
        landing.end,
        ProjectEnd::NotWritten(ProjectWriteEnd::DiskChanged(DiskDrift::Changed))
    );
    assert!(is_said);
    assert!(landing.unmade.is_none());
    assert!(s.failure().expect("kept").contains("changed on disk"));
    assert!(s.app.document_state.is_document_dirty(&s.file));
    let is_file_known = s.app.document_state.has_project_saved_state(&s.file);
    assert!(!is_file_known, "no undo reads clean any more");
}

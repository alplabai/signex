//! The order an Export Job's save asks its questions in, when it counts as
//! running, and that a recovered job is only written. The project's folder is
//! a real one, bound; nothing is written to it.

use std::path::PathBuf;

use signex_commands::admission::Subject;
use signex_types::output_job::{
    OutputJob, RunRecord, RunResult, RunTrigger, encode_output_job, parse_output_job,
};

use super::{JobSaveStep, JobSaveWrite};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::{
    DiskCheck, DocumentState, FileSaveAnswers, FileSaveRequest, SaveExpect, SaveStep, StoreAnswers,
};
use crate::app::{TabInfo, TabKind};
use crate::persist::ContentHash;

/// A bound project with the job `fab.snxout` read from its file and changed
/// since.
struct Scene {
    docs: DocumentState,
    asked_by: Subject,
    job: PathBuf,
    dir: tempfile::TempDir,
}

/// What the app answers.
#[derive(Default)]
struct Answers {
    has_no_store: bool,
    is_binding: bool,
}

fn run(started: &str) -> RunRecord {
    RunRecord {
        started: started.into(),
        profile: None,
        variant: String::new(),
        trigger: RunTrigger::Manual,
        result: RunResult::Complete,
        outputs: 1,
        files: 1,
        warnings: 0,
        errors: 0,
        seconds: 1,
        folder: "fab".into(),
        zip: None,
        stopped_at: None,
        reason: None,
        viewable: Vec::new(),
        warning_lines: Vec::new(),
        unknown: Default::default(),
    }
}

fn read_hash(job: &OutputJob) -> ContentHash {
    let text = encode_output_job(job).expect("encodes");
    ContentHash::of(text.as_bytes())
}

fn scene() -> Scene {
    let dir = tempfile::tempdir().expect("dir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    bound_project(&mut app, dir.path());
    let asked_by = app.window_subject();
    let mut docs = app.document_state;
    let path = dir.path().join("fab.snxout");
    let read = OutputJob {
        history: vec![run("2027-01-01 10:00:00")],
        ..OutputJob::default()
    };
    docs.install_read_output_job(path.clone(), read.clone(), read_hash(&read));
    assert!(!docs.is_document_dirty(&path), "as its file");
    assert!(!docs.has_output_job_save(&path));
    let mut changed = read;
    changed.folder = "out".into();
    docs.set_output_job(path.clone(), Some(changed));
    docs.mark_document_dirty(&path);
    Scene {
        docs,
        asked_by,
        job: path,
        dir,
    }
}

impl Scene {
    fn save(&mut self, check: DiskCheck, answers: &Answers) -> anyhow::Result<JobSaveStep> {
        let request = FileSaveRequest {
            path: self.job.clone(),
            check,
            asked_by: self.asked_by.clone(),
            queued_before: None,
        };
        let answers = FileSaveAnswers {
            store: StoreAnswers {
                has_store: !answers.has_no_store,
                is_binding: &|_| answers.is_binding,
            },
            moved_away: None,
        };
        self.docs.plan_job_save(request, answers)
    }

    fn write(&mut self, check: DiskCheck) -> JobSaveWrite {
        match self.save(check, &Answers::default()) {
            Ok(JobSaveStep::Store(SaveStep::Write(write))) => *write,
            _ => panic!("it is written now"),
        }
    }

    fn refusal(&mut self, answers: &Answers) -> String {
        let refused = self.save(DiskCheck::Compare, answers);
        let why = format!("{:#}", refused.err().expect("refused"));
        assert!(!self.docs.has_output_job_save(&self.job), "{why}");
        why
    }

    fn held(&mut self) -> &mut OutputJob {
        self.docs.output_jobs.get_mut(&self.job).expect("held")
    }
}

fn parsed(bytes: &[u8]) -> OutputJob {
    let text = std::str::from_utf8(bytes).expect("text");
    parse_output_job(text).expect("parses")
}

#[test]
fn a_job_that_is_written_runs_until_it_lands_and_the_next_save_waits_for_it() {
    let mut s = scene();
    let write = s.write(DiskCheck::Compare);
    assert_eq!(&write.job, s.held());
    assert_eq!(parsed(&write.bytes).folder, "out");
    assert_eq!(write.hash, ContentHash::of(&write.bytes));
    assert_eq!(write.expect, SaveExpect::Recorded);
    assert!(s.docs.has_output_job_save(&s.job));
    assert!(s.docs.is_document_dirty(&s.job), "until it lands");

    let shown = Some(ContentHash::of(b"another tool's"));
    (s.docs.document_saves).note_seen_version(&s.job, shown);
    let next = s.save(DiskCheck::Overwrite, &Answers::default());
    assert!(matches!(next, Ok(JobSaveStep::BehindOwnWrite)));
    let ended = s.docs.output_job_save_ended(&s.job);
    let waited = ended.next(true, true).expect("it goes on");
    assert!(waited.overwrite, "as it was asked");

    let write = s.write(DiskCheck::Overwrite);
    assert_eq!(write.expect, SaveExpect::Seen(shown));
}

/// What holds the folder refuses a save before it could wait for the job's
/// own write; the store is asked last.
#[test]
fn each_reason_is_named_in_its_turn() {
    let mut s = scene();
    let bad = Answers {
        has_no_store: true,
        is_binding: true,
    };
    s.docs.branch_switch = Some(s.dir.path().into());
    let folder = std::mem::replace(&mut s.held().folder, "../out".into());
    let unwritable = s.save(DiskCheck::Compare, &bad);
    let Ok(JobSaveStep::Unwritable(why)) = unwritable else {
        panic!("its folder is outside");
    };
    assert!(why.contains("../out"), "{why}");

    s.held().folder = folder;
    let why = s.refusal(&bad);
    assert!(why.contains("branch switch"), "{why}");

    s.docs.output_job_record_begun(&s.job);
    let why = s.refusal(&bad);
    assert!(why.contains("branch switch"), "{why}");
    s.docs.branch_switch = None;
    let waits = s.save(DiskCheck::Compare, &bad);
    assert!(matches!(waits, Ok(JobSaveStep::BehindOwnWrite)));
    s.docs.output_job_record_ended(&s.job);
    assert!(s.docs.take_save_after_records(&s.job).is_some());

    let why = s.refusal(&bad);
    assert!(why.contains("no document store is installed"), "{why}");

    s.docs.output_jobs.clear();
    let closed = s.save(DiskCheck::Compare, &bad);
    assert!(matches!(closed, Ok(JobSaveStep::NotOpen)));
}

/// It is asked again by itself, and would wait for its own mark.
#[test]
fn a_job_whose_save_waits_for_the_store_is_not_being_saved() {
    let mut s = scene();
    let binding = Answers {
        is_binding: true,
        ..Answers::default()
    };
    let waits = s.save(DiskCheck::Compare, &binding);
    assert!(matches!(
        waits,
        Ok(JobSaveStep::Store(SaveStep::WaitsForBind))
    ));
    assert!(!s.docs.has_output_job_save(&s.job));

    s.docs.document_saves.store_write_started(&s.job);
    let queued = s.save(DiskCheck::Compare, &Answers::default());
    assert!(matches!(queued, Ok(JobSaveStep::Store(SaveStep::Queued))));
    assert!(!s.docs.has_output_job_save(&s.job));
}

/// A recovery copy is held unsaved and nothing begins; its save writes the
/// runs there were, adds none, and nothing follows it.
#[test]
fn a_recovered_job_is_written_when_asked_and_never_run() {
    let mut s = scene();
    let copy = OutputJob {
        folder: "recovered".into(),
        history: vec![run("2027-01-02 10:00:00")],
        ..OutputJob::default()
    };
    let job = s.job.clone();
    s.docs.take_output_job_copy(&job, copy);
    assert!(s.docs.is_document_dirty(&job));
    assert!(!s.docs.has_output_job_save(&job), "nothing began");

    let write = s.write(DiskCheck::Compare);
    let written = parsed(&write.bytes);
    assert_eq!(written.folder, "recovered");
    let started = |job: &OutputJob| -> Vec<String> {
        job.history.iter().map(|run| run.started.clone()).collect()
    };
    let runs = ["2027-01-02 10:00:00", "2027-01-01 10:00:00"];
    assert_eq!(started(&written), runs);
    assert!(!s.docs.is_output_job_recording(&job));
    let ended = s.docs.output_job_save_ended(&job);
    assert_eq!(ended.next(true, true), None);
    assert!(!s.docs.has_output_job_save(&job));
}

impl Scene {
    fn show_tab(&mut self) {
        self.docs.tabs.push(TabInfo {
            title: String::new(),
            path: self.job.clone(),
            project_id: None,
            kind: TabKind::OutputJob,
        });
    }
}

/// Without its tab the draft was read for a command alone, and goes.
#[test]
fn a_written_job_matches_its_file_and_is_held_for_its_tab_alone() {
    for has_tab in [true, false] {
        let mut s = scene();
        if has_tab {
            s.show_tab();
        }
        let write = s.write(DiskCheck::Compare);
        let next = s.docs.land_job_save(&s.job, Some((&write.job, write.hash)));
        assert_eq!(next, None);
        assert!(!s.docs.has_output_job_save(&s.job));
        assert!(!s.docs.is_document_dirty(&s.job));
        assert_eq!(s.docs.output_jobs.contains_key(&s.job), has_tab);
        let baseline = s.docs.document_saves.baseline(&s.job);
        assert_eq!(baseline, Some(write.hash));
    }
}

#[test]
fn a_job_changed_while_it_was_written_is_held_unsaved_and_written_again() {
    let mut s = scene();
    let write = s.write(DiskCheck::Compare);
    s.held().folder = "later".into();
    let queued = s.save(DiskCheck::Compare, &Answers::default());
    assert!(matches!(queued, Ok(JobSaveStep::BehindOwnWrite)));

    let next = s.docs.land_job_save(&s.job, Some((&write.job, write.hash)));
    assert_eq!(next.expect("it goes on").asked_by, s.asked_by);
    assert!(s.docs.is_document_dirty(&s.job));
    assert_eq!(s.held().folder, "later");
}

/// The change that asked to be saved meanwhile was taken back: the file holds
/// the draft, which goes with no tab to show it, and nothing is left to write.
#[test]
fn a_job_let_go_as_it_lands_is_not_written_again() {
    let mut s = scene();
    let write = s.write(DiskCheck::Compare);
    let queued = s.save(DiskCheck::Compare, &Answers::default());
    assert!(matches!(queued, Ok(JobSaveStep::BehindOwnWrite)));
    let next = s.docs.land_job_save(&s.job, Some((&write.job, write.hash)));
    assert_eq!(next, None);
    assert!(!s.docs.output_jobs.contains_key(&s.job));
}

#[test]
fn a_job_that_was_not_written_stays_unsaved_and_drops_the_save_behind_it() {
    let mut s = scene();
    let read = s.docs.document_saves.baseline(&s.job);
    assert!(read.is_some(), "as it was read");
    s.write(DiskCheck::Compare);
    let queued = s.save(DiskCheck::Compare, &Answers::default());
    assert!(matches!(queued, Ok(JobSaveStep::BehindOwnWrite)));

    assert_eq!(s.docs.land_job_save(&s.job, None), None);
    assert!(!s.docs.has_output_job_save(&s.job), "it can be saved again");
    assert!(s.docs.is_document_dirty(&s.job));
    assert_eq!(s.held().folder, "out");
    assert_eq!(s.docs.document_saves.baseline(&s.job), read);
}

/// The record is the app's own write only over the file the draft was read
/// from; over any other the next save still refuses.
#[test]
fn a_run_record_moves_the_baseline_only_from_the_file_that_was_read() {
    let after = ContentHash::of(b"with the run");
    for is_as_read in [true, false] {
        let mut s = scene();
        let read = s.docs.document_saves.baseline(&s.job).expect("read");
        let other = ContentHash::of(b"another tool's");
        let before = if is_as_read { read } else { other };
        s.docs.output_job_record_begun(&s.job);
        assert!(s.docs.is_output_job_recording(&s.job));
        let next = s.docs.land_run_record(&s.job, Some((before, after)));
        assert_eq!(next, None);
        assert!(!s.docs.is_output_job_recording(&s.job));
        let expected = if is_as_read { after } else { read };
        let baseline = s.docs.document_saves.baseline(&s.job);
        assert_eq!(baseline, Some(expected));
    }
}

/// A record that failed lets the save go on all the same.
#[test]
fn a_save_waits_for_the_last_run_record() {
    let mut s = scene();
    s.docs.output_job_record_begun(&s.job);
    s.docs.output_job_record_begun(&s.job);
    let queued = s.save(DiskCheck::Compare, &Answers::default());
    assert!(matches!(queued, Ok(JobSaveStep::BehindOwnWrite)));
    assert_eq!(s.docs.land_run_record(&s.job, None), None, "one still runs");
    let next = s.docs.land_run_record(&s.job, None);
    assert_eq!(next.expect("it goes on").asked_by, s.asked_by);
}

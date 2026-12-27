//! IO grant series S4: every journal line is written through the
//! `JournalSink` port under a stamp admission makes for one project
//! instance, tied to that project's own bind. Two projects in one folder
//! keep their lines, stamps and closes apart; a close writes its project's
//! lines before its folder is released; a stamp never outlives its
//! project's bind, and a reopen does not revive it.

use std::path::Path;
use std::time::{Duration, Instant};

use signex_io::{Failure, JournalAppend, JournalKind, JournalOutcome, NotAppended};

use super::super::Journal;
use super::super::tests_support::{
    another_bound_project, bound_project, hold_line, loaded, queue_line_for, with_native_ports,
};
use super::edit;
use crate::app::core::ports::effect::{Effect, EffectResult, Issued};
use crate::app::handlers::menu::export::settle;
use crate::app::root_binding::{folder_key, run_effect};
use crate::app::{ProjectId, Signex};

fn new_app() -> Signex {
    let _ = crate::diagnostics::init_logging();
    Signex::new().0
}

fn edit_line(command: &str) -> String {
    edit(command, 1).to_line()
}

/// The lines of `journal` in `dir`.
fn lines(dir: &Path, journal: Journal) -> Vec<String> {
    std::fs::read_to_string(dir.join(".signex").join(journal.file_name()))
        .map(|text| text.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// An append stamped for `project` now, kept to be performed later.
fn stamped_append(app: &Signex, project: ProjectId, dir: &Path) -> Issued {
    let admitted = app
        .document_state
        .admission
        .admit_journal(&app.agent_subject(), project)
        .expect("a bound project's line is admitted");
    Effect::AppendJournal(JournalAppend {
        project: folder_key(dir).expect("a key"),
        kind: JournalKind::Edits,
        line: edit_line("old_stamp"),
        max_lines: 100,
        cutoff: signex_io::AppendCutoff::default(),
    })
    .issue(&admitted)
    .expect("an append within its stamp")
}

fn perform(app: &Signex, issued: Issued) -> JournalOutcome {
    match futures::executor::block_on(run_effect(app.effect_ports.clone(), issued)) {
        Ok(EffectResult::JournalAppended(outcome)) => outcome,
        other => panic!("not a journal answer: {:?}", other.is_ok()),
    }
}

/// Close `project` as the window does: out of the list, then its root.
fn close(app: &mut Signex, project: ProjectId) {
    app.document_state
        .projects
        .retain(|open| open.id != project);
    let closed = app.release_project_root(project).expect("a bound root");
    settle(app, closed);
}

#[test]
fn a_closed_projects_old_stamp_is_refused_while_its_folder_mate_writes_on() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    let (_, a) = bound_project(&mut app, dir.path());
    let b = another_bound_project(&mut app, &dir.path().join("b.snxprj"));
    let old = stamped_append(&app, a, dir.path());

    close(&mut app, a);

    assert_eq!(
        perform(&app, old),
        Err(NotAppended::Refused(Failure::RefusedReference))
    );
    let written = queue_line_for(&mut app, b, Journal::Edits, edit_line("b_works"));
    settle(&mut app, written);
    let kept = lines(dir.path(), Journal::Edits);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].contains("b_works"));
}

#[test]
fn a_reopen_does_not_revive_the_old_stamp() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    let (file, a) = bound_project(&mut app, dir.path());
    let old = stamped_append(&app, a, dir.path());
    close(&mut app, a);

    let again = loaded(&mut app, &file);
    super::super::tests_support::bind(&mut app, again, dir.path());

    assert_eq!(
        perform(&app, old),
        Err(NotAppended::Refused(Failure::RefusedReference))
    );
    let written = queue_line_for(&mut app, again, Journal::Edits, edit_line("reopened"));
    settle(&mut app, written);
    let kept = lines(dir.path(), Journal::Edits);
    assert_eq!(kept.len(), 1, "only the new open's line: {kept:?}");
    assert!(kept[0].contains("reopened"));
}

#[test]
fn lines_queued_before_a_close_are_written_before_the_folder_is_released() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    let (_, a) = bound_project(&mut app, dir.path());
    hold_line(&mut app, dir.path(), Journal::Edits, edit_line("first"));
    hold_line(&mut app, dir.path(), Journal::Edits, edit_line("second"));
    let subject = app.agent_subject();
    let file = dir.path().join("journal.snxprj");
    app.hold_journal_line(&file, Journal::Admission, edit_line("decided"), subject);

    close(&mut app, a);

    let edits = lines(dir.path(), Journal::Edits);
    assert_eq!(edits.len(), 2, "{edits:?}");
    assert!(edits[0].contains("first") && edits[1].contains("second"));
    assert_eq!(lines(dir.path(), Journal::Admission).len(), 1);
    assert_eq!(app.document_state.admission.project_root(a), None);
}

#[test]
fn a_close_does_not_wait_for_another_projects_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    let (_, a) = bound_project(&mut app, dir.path());
    let b = another_bound_project(&mut app, &dir.path().join("b.snxprj"));
    hold_line(&mut app, dir.path(), Journal::Edits, edit_line("a_line"));
    // B's write is in flight and never finishes while A closes.
    let _b_never_runs = queue_line_for(&mut app, b, Journal::Edits, edit_line("b_line"));

    let started = Instant::now();
    close(&mut app, a);

    assert!(
        started.elapsed() < Duration::from_secs(5),
        "A's close waited on B's write"
    );
    assert!(lines(dir.path(), Journal::Edits)[0].contains("a_line"));
    assert_eq!(app.document_state.admission.project_root(a), None);
}

#[test]
fn a_close_that_outwaits_its_write_in_flight_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    let (_, a) = bound_project(&mut app, dir.path());
    let _in_flight = queue_line_for(&mut app, a, Journal::Edits, edit_line("in_flight"));
    let mut taken = app.agent.journal.take_project(a);
    taken.extend(app.agent.admission_journal.take_project(a));
    let flush = app
        .agent
        .journal
        .close_flush(a, taken)
        .expect("a write in flight");

    let failures = flush.run_within(Duration::from_millis(100));

    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("still running"), "{failures:?}");
    assert!(
        failures[0].starts_with("Journal write could not be confirmed"),
        "a write outwaited is not known either way: {failures:?}"
    );
    assert!(!failures[0].contains("not written"), "{failures:?}");
}

#[test]
fn a_line_that_fails_at_close_is_said_in_messages() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    let (_, a) = bound_project(&mut app, dir.path());
    hold_line(
        &mut app,
        dir.path(),
        Journal::Edits,
        edit_line("cannot_land"),
    );
    std::fs::write(dir.path().join(".signex"), "a file, not a folder").unwrap();
    let needle = dir.path().join(".signex").join("agent-edits.jsonl");
    let needle = needle.display().to_string();
    let before = crate::diagnostics::logged_count(&needle);

    close(&mut app, a);

    assert_eq!(crate::diagnostics::logged_count(&needle) - before, 1);
}

#[test]
fn a_line_for_a_project_with_no_bind_is_said_and_never_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    with_native_ports(&mut app);
    let file = dir.path().join("unbound.snxprj");
    let project = loaded(&mut app, &file);
    let needle = dir.path().join(".signex").join("agent-edits.jsonl");
    let needle = needle.display().to_string();
    let before = crate::diagnostics::logged_count(&needle);

    let said = queue_line_for(&mut app, project, Journal::Edits, edit_line("lost"));
    settle(&mut app, said);
    // A later bind of the project does not write it either.
    super::super::tests_support::bind(&mut app, project, dir.path());

    assert_eq!(crate::diagnostics::logged_count(&needle) - before, 1);
    assert!(lines(dir.path(), Journal::Edits).is_empty());
}

/// Hakan, 2026-12-22: what is said of the line names no bind state, as
/// for a refused reference (S3's contract), and still says it was not
/// written.
#[test]
fn a_line_for_a_project_with_no_bind_names_no_bind_state() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    with_native_ports(&mut app);
    let file = dir.path().join("unbound.snxprj");
    let _ = loaded(&mut app, &file);
    let subject = app.agent_subject();

    app.hold_journal_line(&file, Journal::Edits, edit_line("lost"), subject);

    let said: Vec<&str> = (app.agent.journal_refused.iter())
        .map(|(_, _, _, line)| line.as_str())
        .collect();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains(
            "was not written: the journal cannot be reached within the permitted project folder"
        ),
        "{said:?}"
    );
    assert!(
        !said[0].contains("bound") && !said[0].contains("store root"),
        "{said:?}"
    );
}

#[test]
fn a_line_queued_while_its_bind_runs_waits_and_is_written_under_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    with_native_ports(&mut app);
    let file = dir.path().join("binding.snxprj");
    let project = loaded(&mut app, &file);
    let bind = app.bind_project_root(project, dir.path());

    let waiting = queue_line_for(&mut app, project, Journal::Edits, edit_line("waited"));
    assert!(lines(dir.path(), Journal::Edits).is_empty());
    settle(&mut app, iced::Task::batch([waiting, bind]));

    let kept = lines(dir.path(), Journal::Edits);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].contains("waited"));
}

#[test]
fn writing_an_admission_line_journals_nothing_more() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    let (file, _) = bound_project(&mut app, dir.path());
    let subject = app.agent_subject();
    app.hold_journal_line(&file, Journal::Admission, edit_line("decided"), subject);

    for _ in 0..3 {
        let next = app.start_admission_lines();
        settle(&mut app, next);
    }

    assert_eq!(lines(dir.path(), Journal::Admission).len(), 1);
    assert_eq!(app.agent.admission_journal.outstanding(), 0);
    assert_eq!(app.agent.journal.outstanding(), 0);
}

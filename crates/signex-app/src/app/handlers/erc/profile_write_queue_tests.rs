//! The profile write queue as the app drives it: quit and New Project wait
//! for the queued writes, and what a failed write leaves. These pin today's
//! behaviour before the queue moves to the application core (ADR-0006).
//!
//! The profile library here is the per-process test config root. The writes
//! these tests run name a profile no library holds, so they fail without
//! touching a file.

use iced::Task;
use signex_erc::{RuleKind, Severity};

use crate::app::state::rule_profile_ui::{QueuedWrite, WriteOutcome};
use crate::app::{ErcMsg, FileMsg, Message, Signex};
use crate::persist::run_task::outputs;
use crate::rule_profiles::RuleEdit;

fn app() -> Signex {
    let (mut app, _) = Signex::new();
    app.document_state.machine_rules.severity.clear();
    app.document_state.machine_rules.pin_matrix.clear();
    app
}

/// A profile name no library holds, unique to the calling test.
fn missing_profile(tag: &str) -> String {
    format!("Missing {tag} {}", uuid::Uuid::now_v7())
}

fn cell_edit(name: &str) -> QueuedWrite {
    QueuedWrite::ProfileEdit {
        name: name.into(),
        edit: RuleEdit::PinCell(1, 1, Severity::Off),
    }
}

fn end_marker() -> Message {
    Message::File(FileMsg::DocumentSaveWaitFailed(
        "after the profile writes".into(),
    ))
}

fn is_end_marker(message: &Message) -> bool {
    matches!(message, Message::File(FileMsg::DocumentSaveWaitFailed(text))
        if text == "after the profile writes")
}

/// Where the flush of the queued profile writes reported an error naming
/// `needle`, if it did.
fn flush_failure_naming(messages: &[Message], needle: &str) -> Option<usize> {
    messages.iter().position(|message| {
        matches!(message, Message::Erc(ErcMsg::ProfileWritesFlushed(result))
            if result.as_ref().as_ref().is_err_and(|why| why.contains(needle)))
    })
}

// ---- quit ----

#[test]
fn quit_runs_the_queued_profile_writes_before_it_goes_on() {
    let mut app = app();
    let name = missing_profile("quit");
    let worker = app.submit_profile_write(&name, cell_edit(&name));
    assert_eq!(worker.units(), 1, "the queue's worker, never run here");
    let _ = app.submit_profile_write("Other", cell_edit("Other"));

    let quit = app.flush_quit_writes_then(Task::done(end_marker()));
    let messages = outputs(quit);

    let flushed = flush_failure_naming(&messages, &name).expect("the queued write ran");
    let end = messages
        .iter()
        .position(is_end_marker)
        .expect("a failed write does not stop the quit");
    assert!(flushed < end, "the writes ran before the quit went on");
}

#[test]
fn the_profile_wait_leaves_the_queue_as_it_was_and_its_worker_then_skips() {
    let mut app = app();
    let name = missing_profile("wait");
    let _worker = app.submit_profile_write(&name, cell_edit(&name));
    let running = app.running_profile_write().unwrap();

    let messages = outputs(app.wait_for_profile_writes_then(Task::done(end_marker())));
    assert!(flush_failure_naming(&messages, &name).is_some());
    assert!(is_end_marker(messages.last().unwrap()));
    assert_eq!(
        app.pending_profile_writes().len(),
        1,
        "the wait does not drain the queue"
    );

    // The queue's worker, when it runs, finds the write already run.
    let dir = crate::rule_profiles::profiles_dir().expect("the test config root");
    assert_eq!(running.run(&dir).unwrap(), WriteOutcome::Skipped);
}

#[test]
fn quit_goes_straight_on_when_no_profile_write_is_queued() {
    let mut app = app();
    assert!(app.document_state.profile_writes_idle());
    let messages = outputs(app.wait_for_profile_writes_then(Task::done(end_marker())));
    assert_eq!(messages.len(), 1, "only the next step ran: {messages:?}");
    assert!(is_end_marker(&messages[0]));
}

// ---- New Project ----

fn new_project_written(messages: &[Message]) -> &Result<std::path::PathBuf, String> {
    messages
        .iter()
        .find_map(|message| match message {
            Message::File(FileMsg::NewProjectWritten { result, .. }) => Some(result),
            _ => None,
        })
        .expect("the New Project worker reported")
}

#[test]
fn new_project_runs_the_queued_profile_writes_first_and_a_failed_one_does_not_stop_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let name = missing_profile("new project");
    let _worker = app.submit_profile_write(&name, cell_edit(&name));
    let before = crate::diagnostics::logged_count(&name);

    let create = app
        .start_new_project(tmp.path().join("Seeded.snxprj"), Default::default())
        .expect("started");
    let messages = outputs(create);

    assert!(new_project_written(&messages).is_ok(), "{messages:?}");
    let line = crate::diagnostics::recent_entries()
        .into_iter()
        .rev()
        .find(|e| e.message.contains(&name))
        .expect("the failed write is logged");
    assert!(
        line.message
            .starts_with("[new project] a queued profile change was not saved first"),
        "{}",
        line.message
    );
    assert!(crate::diagnostics::logged_count(&name) > before);
    assert!(
        !app.document_state.profile_writes_idle(),
        "New Project leaves the queue as it was"
    );
}

#[test]
fn a_profile_write_queued_after_new_project_started_is_not_waited_for() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let create = app
        .start_new_project(tmp.path().join("Early.snxprj"), Default::default())
        .expect("started");
    let name = missing_profile("later");
    let _worker = app.submit_profile_write(&name, cell_edit(&name));
    let before = crate::diagnostics::logged_count(&name);

    let messages = outputs(create);

    assert!(new_project_written(&messages).is_ok(), "{messages:?}");
    assert_eq!(
        crate::diagnostics::logged_count(&name),
        before,
        "the writes are taken when New Project starts"
    );
}

// ---- the update thread never writes ----

/// Submit, a completion and every drain (the queue's worker, New Project,
/// the quit's profile step and the whole quit flush) hand their work back as
/// a Task, and none of them runs a write on the way. Detected through the
/// shared gate: a write any runner has run comes back `Skipped`, one nobody
/// ran fails here (its profile is missing). The log is also untouched until
/// a Task runs.
#[test]
fn submit_completion_and_every_drain_return_a_task_and_run_no_write_inside_update() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let names = [
        missing_profile("first"),
        missing_profile("second"),
        missing_profile("third"),
    ];
    let logged: Vec<usize> = names
        .iter()
        .map(|n| crate::diagnostics::logged_count(n))
        .collect();

    let submitted = app.submit_profile_write(&names[0], cell_edit(&names[0]));
    assert_eq!(submitted.units(), 1, "submit returns the worker as a Task");
    let first = app.running_profile_write().unwrap();
    for name in &names[1..] {
        let waiting = app.submit_profile_write(name, cell_edit(name));
        assert_eq!(waiting.units(), 0, "a waiting write starts nothing");
    }

    let completed = app.handle_profile_write_finished(&Ok(WriteOutcome::Done(None)));
    assert_eq!(
        completed.units(),
        1,
        "completion returns the next worker as a Task"
    );
    let new_project = app
        .start_new_project(tmp.path().join("Never run.snxprj"), Default::default())
        .expect("started");
    assert!(new_project.units() >= 1, "New Project's drain is a Task");
    let profile_step = app.wait_for_profile_writes_then(Task::none());
    assert!(
        profile_step.units() >= 1,
        "the quit's profile drain is a Task"
    );
    let quit = app.flush_quit_writes_then(Task::none());
    assert!(quit.units() >= 1, "the quit flush is a Task");

    let dir = crate::rule_profiles::profiles_dir().expect("the test config root");
    let owed = std::iter::once(first).chain(app.pending_profile_writes());
    for (write, name) in owed.zip(&names) {
        assert_eq!(write.key, name.to_lowercase());
        assert!(
            matches!(write.run(&dir), Err(why) if why.contains(name.as_str())),
            "the write of {name} already ran inside update"
        );
    }
    for (name, before) in names.iter().zip(logged) {
        assert_eq!(
            crate::diagnostics::logged_count(name),
            before,
            "nothing about {name} was logged before a Task ran"
        );
    }
}

// ---- a failed write ----

#[test]
fn a_failed_write_is_not_retried_and_the_next_waiting_write_starts() {
    let mut app = app();
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Off);
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);
    let failed = app.document_state.running_profile_write().unwrap().seq;

    let next = app.handle_profile_write_finished(&Err("disk full".into()));

    assert_eq!(next.units(), 1, "the waiting write starts");
    let pending: Vec<u64> = app.pending_profile_writes().iter().map(|d| d.seq).collect();
    assert_eq!(pending.len(), 1);
    assert!(
        pending[0] > failed,
        "the failed write is dropped, not retried"
    );
    assert_eq!(
        app.ui_state.machine_rules_problem.as_deref(),
        Some("disk full")
    );
    assert_eq!(
        app.ui_state.profile_manager.failed_write, None,
        "a machine-rules failure does not mark a library profile"
    );

    let last = app.handle_profile_write_finished(&Ok(WriteOutcome::Done(None)));
    assert_eq!(last.units(), 0, "no listing is owed: the pane never loaded");
    assert!(app.document_state.profile_writes_idle());
    assert_eq!(app.ui_state.machine_rules_problem, None);
}

#[test]
fn a_failed_pane_write_marks_its_profile_until_a_later_write_of_it_lands() {
    let mut app = app();
    let _ = app.submit_profile_write("Company", cell_edit("Company"));
    let _ = app.handle_profile_write_finished(&Err("disk full".into()));
    let manager = &app.ui_state.profile_manager;
    assert_eq!(manager.failed_write.as_deref(), Some("company"));
    assert_eq!(manager.status, Some((true, "disk full".to_string())));
    assert_eq!(app.ui_state.machine_rules_problem, None);

    // A write of another profile, or one another runner already ran, says
    // nothing about this profile's file.
    let _ = app.submit_profile_write("Other", cell_edit("Other"));
    let _ = app.handle_profile_write_finished(&Ok(WriteOutcome::Done(None)));
    let _ = app.submit_profile_write("Company", cell_edit("Company"));
    let _ = app.handle_profile_write_finished(&Ok(WriteOutcome::Skipped));
    assert_eq!(
        app.ui_state.profile_manager.failed_write.as_deref(),
        Some("company")
    );

    // A landed write of it, under any spelling of the name, clears the mark.
    let _ = app.submit_profile_write("COMPANY", cell_edit("Company"));
    let _ = app.handle_profile_write_finished(&Ok(WriteOutcome::Done(None)));
    assert_eq!(app.ui_state.profile_manager.failed_write, None);
    assert!(app.document_state.profile_writes_idle());
}

#[test]
fn a_failed_write_owes_an_open_pane_a_new_listing_once_the_queue_drains() {
    let mut app = app();
    app.ui_state.profile_manager.loaded = true;
    let _ = app.submit_profile_write("Company", cell_edit("Company"));
    let _ = app.submit_profile_write("Other", cell_edit("Other"));

    let next = app.handle_profile_write_finished(&Err("disk full".into()));
    assert_eq!(next.units(), 1, "the waiting write, not the listing yet");
    assert!(app.ui_state.profile_manager.relist_pending);

    let last = app.handle_profile_write_finished(&Ok(WriteOutcome::Done(None)));
    assert_eq!(last.units(), 1, "the library is read again");
    assert!(!app.ui_state.profile_manager.relist_pending);
}

// ---- a drain's failure that arrives after a newer write landed ----

/// The New Project worker's report, taken out of its messages to be applied
/// later.
fn take_new_project_written(messages: Vec<Message>) -> Message {
    messages
        .into_iter()
        .find(|message| matches!(message, Message::File(FileMsg::NewProjectWritten { .. })))
        .expect("the New Project worker reported")
}

/// New Project's drain fails write 1 of a library profile; the person edits
/// the profile again and write 2 lands; only then does New Project report.
/// The old failure is logged but marks nothing.
#[test]
fn a_new_project_failure_older_than_a_landed_write_of_its_profile_marks_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let name = missing_profile("stale");
    let _worker = app.submit_profile_write(&name, cell_edit(&name));
    let before = crate::diagnostics::logged_count(&name);

    // 1. New Project drains; write 1 fails.
    let create = app
        .start_new_project(tmp.path().join("Stale.snxprj"), Default::default())
        .expect("started");
    let written = take_new_project_written(outputs(create));
    assert!(
        matches!(&written, Message::File(FileMsg::NewProjectWritten { profile_failures: Some(f), .. })
            if f.contains(&name)),
        "setup: the drain reports write 1: {written:?}"
    );
    let dir = crate::rule_profiles::profiles_dir().expect("the test config root");
    let first = app.running_profile_write().unwrap().run(&dir);
    assert_eq!(first, Ok(WriteOutcome::Skipped), "setup: the drain ran it");
    let _ = app.handle_profile_write_finished(&first);

    // 2. The person edits it again; write 2 lands.
    let _ = app.submit_profile_write(&name, cell_edit(&name));
    let _ = app.handle_profile_write_finished(&Ok(WriteOutcome::Done(None)));
    assert!(app.document_state.profile_writes_idle());

    // 3. New Project reports.
    let _ = app.update(written);

    let manager = &app.ui_state.profile_manager;
    assert_eq!(manager.failed_write, None, "write 2 landed after it");
    assert_eq!(manager.status, None);
    assert!(
        crate::diagnostics::logged_count(&name) > before,
        "the failure is still logged"
    );
}

/// As above for the machine's rules: the old failure neither says they are
/// not saving nor marks them unsaved.
#[test]
fn a_new_project_failure_older_than_a_landed_write_of_the_machine_rules_marks_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let create = app
        .start_new_project(tmp.path().join("Stale machine.snxprj"), Default::default())
        .expect("started");
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Off);
    let first = app.running_profile_write().unwrap();

    // 1. New Project's drain fails write 1: its report carries that failure.
    let failed = crate::app::state::rule_profile_ui::FailedWrites::all(
        std::slice::from_ref(&first),
        "disk full",
    );
    let written = match take_new_project_written(outputs(create)) {
        Message::File(FileMsg::NewProjectWritten { path, result, .. }) => {
            Message::File(FileMsg::NewProjectWritten {
                path,
                result,
                profile_failures: Some(failed),
            })
        }
        _ => unreachable!(),
    };
    let _ = app.handle_profile_write_finished(&Ok(WriteOutcome::Skipped));

    // 2. The person edits them again; write 2 lands.
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);
    assert!(app.running_profile_write().unwrap().seq > first.seq);
    let _ = app.handle_profile_write_finished(&Ok(WriteOutcome::Done(None)));
    assert_eq!(app.ui_state.machine_rules_problem, None);

    // 3. New Project reports.
    let _ = app.update(written);

    assert_eq!(app.ui_state.machine_rules_problem, None);
    assert_eq!(
        app.document_state.machine_rules.rule_source(false),
        "user_default",
        "the rules that run are the saved ones"
    );
}

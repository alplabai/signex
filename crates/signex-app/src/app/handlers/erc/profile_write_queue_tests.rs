//! The profile write queue as the app drives it: quit and New Project wait
//! for the queued writes, and what a failed write leaves. These pin today's
//! behaviour before the queue moves to the application core (ADR-0006).
//!
//! The profile library here is the per-process test config root. The writes
//! these tests run name a profile no library holds, so they fail without
//! touching a file.

use iced::Task;
use signex_erc::{RuleKind, Severity};

use crate::app::core::checks::profile_writes::ProfileWriteTarget;
use crate::app::state::rule_profile_ui::{FailedWrite, FailedWrites, QueuedWrite, WriteOutcome};
use crate::app::{ErcMsg, FileMsg, Message, Signex};
use crate::persist::run_task::outputs;
use crate::rule_profiles::RuleEdit;
use crate::test_scope::{OwnLines, TestScope};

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
fn the_profile_wait_leaves_the_queue_as_it_was_and_its_worker_then_gets_the_same_failure() {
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

    // The queue's worker, when it runs, finds the write already run and
    // gets its failure.
    let dir = crate::rule_profiles::profiles_dir().expect("the test config root");
    assert!(
        matches!(running.run(&dir), Err(why) if why.contains(&name)),
        "the wait's failure, not a skip"
    );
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
/// shared gate: it has run none of them, and each then fails here (its
/// profile is missing). The log is also untouched until a Task runs.
#[test]
fn submit_completion_and_every_drain_return_a_task_and_run_no_write_inside_update() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let names = [
        missing_profile("first"),
        missing_profile("second"),
        missing_profile("third"),
    ];
    // A write run inside `update` would be logged on this thread.
    let caught = OwnLines::begin();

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
        // A write that ran and failed comes back as its failure too, so the
        // gate is asked first whether any runner ran it.
        assert!(
            !app.profile_write_gate.has_run(&write.key, write.seq),
            "the write of {name} already ran inside update"
        );
        assert!(
            matches!(write.run(&dir), Err(why) if why.contains(name.as_str())),
            "the write of {name} already ran inside update"
        );
    }
    for name in &names {
        assert_eq!(
            caught.count(name),
            0,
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

/// New Project's drain fails write 1 of a library profile; the queue's
/// worker reports the same failure; the person edits the profile again and
/// write 2 lands; only then does New Project report. The old failure is
/// logged but marks nothing and puts back no result line.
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
        matches!(&written, Message::File(FileMsg::NewProjectWritten { profile_writes: Some(ended), .. })
            if ended.failures().is_err_and(|failed| failed.contains(&name))),
        "setup: the drain reports write 1: {written:?}"
    );
    let dir = crate::rule_profiles::profiles_dir().expect("the test config root");
    let first = app.running_profile_write().unwrap().run(&dir);
    assert!(
        matches!(&first, Err(why) if why.contains(&name)),
        "setup: the drain ran it and the worker gets its failure: {first:?}"
    );
    let _ = app.handle_profile_write_finished(&first);

    // 2. The person edits it again; write 2 lands.
    let _ = app.submit_profile_write(&name, cell_edit(&name));
    let _ = app.handle_profile_write_finished(&Ok(WriteOutcome::Done(None)));
    assert!(app.document_state.profile_writes_idle());
    let reason = first.clone().unwrap_err();
    assert_eq!(
        app.ui_state.profile_manager.status,
        Some((true, reason)),
        "the worker's report showed the drain's failure"
    );
    // The person reopens Preferences: the worker's result line goes.
    app.ui_state.profile_manager.clear_transient();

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
/// not saving nor marks them unsaved. The writes run on the test's own
/// library; write 1 fails through the gate (`WriteGate::fail_write`), since a
/// disk failure that fails one write of a profile and lets the next land
/// cannot be set up within one run of the queue.
#[test]
fn a_new_project_failure_older_than_a_landed_write_of_the_machine_rules_marks_nothing() {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Off);
    let first = app.running_profile_write().unwrap();
    app.profile_write_gate.fail_write(first.seq, "disk full");

    // 1. New Project's drain runs write 1, which fails.
    let written = new_project_report(&mut app, tmp.path(), "Stale machine");
    assert_eq!(ran_writes(&written), [(first.seq, false)], "setup");
    let worker = first.run(&lib);
    assert_eq!(
        worker,
        Err("disk full".to_string()),
        "setup: the drain ran it and the worker gets its failure"
    );
    let _ = app.handle_profile_write_finished(&worker);

    // 2. The person edits them again; write 2 lands.
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);
    let second = app.running_profile_write().unwrap();
    assert!(second.seq > first.seq);
    let landed = second.run(&lib);
    assert_eq!(
        landed,
        Ok(WriteOutcome::Done(None)),
        "setup: write 2 landed"
    );
    let _ = app.handle_profile_write_finished(&landed);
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

// ---- one New Project drain that lands one write and fails another ----

/// New Project, started now and run to its report: its drain runs every
/// profile write queued so far.
fn new_project_report(app: &mut Signex, dir: &std::path::Path, name: &str) -> Message {
    let create = app
        .start_new_project(dir.join(format!("{name}.snxprj")), Default::default())
        .expect("started");
    take_new_project_written(outputs(create))
}

/// The writes New Project's drain ran, in order: `(seq, landed)`.
fn ran_writes(message: &Message) -> Vec<(u64, bool)> {
    match message {
        Message::File(FileMsg::NewProjectWritten {
            profile_writes: Some(ended),
            ..
        }) => ended
            .0
            .iter()
            .map(|w| (w.seq, w.failed.is_none()))
            .collect(),
        other => panic!("no New Project report of profile writes: {other:?}"),
    }
}

/// The sequence numbers of the profile writes queued now, oldest first.
fn queued_seqs(app: &Signex) -> Vec<u64> {
    app.pending_profile_writes().iter().map(|d| d.seq).collect()
}

/// Two writes of the library profile "Company" in the test's own library,
/// the `failing` one (0 or 1) made to fail through the gate. Returns the app
/// after New Project's drain ran both and its report was applied.
fn new_project_runs_two_company_writes(failing: usize) -> Signex {
    new_project_runs_two_company_writes_failing_for(failing, "disk full")
}

/// [`new_project_runs_two_company_writes`], the failing write failing for
/// `why`.
fn new_project_runs_two_company_writes_failing_for(failing: usize, why: &str) -> Signex {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    std::fs::create_dir_all(&lib).unwrap();
    crate::rule_profiles::save_named_profile(&lib, "Company", "1.0", Default::default(), false)
        .unwrap();
    let _ = app.submit_profile_write("Company", cell_edit("Company"));
    let _ = app.submit_profile_write("Company", cell_edit("Company"));
    let seqs = queued_seqs(&app);
    app.profile_write_gate.fail_write(seqs[failing], why);

    let written = new_project_report(&mut app, tmp.path(), "Company writes");
    let landed = [failing != 0, failing != 1];
    assert_eq!(
        ran_writes(&written),
        [(seqs[0], landed[0]), (seqs[1], landed[1])],
        "setup: the drain ran both"
    );
    let _ = app.update(written);
    app
}

/// Two writes of the machine's rules, the `failing` one (0 or 1) made to
/// fail through the gate. Returns the app after New Project's drain ran both
/// and its report was applied.
fn new_project_runs_two_machine_writes(failing: usize) -> Signex {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Off);
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);
    let seqs = queued_seqs(&app);
    assert_eq!(seqs.len(), 2, "setup: both writes are queued");
    app.profile_write_gate
        .fail_write(seqs[failing], "disk full");

    let written = new_project_report(&mut app, tmp.path(), "Machine writes");
    let landed = [failing != 0, failing != 1];
    assert_eq!(
        ran_writes(&written),
        [(seqs[0], landed[0]), (seqs[1], landed[1])],
        "setup: the drain ran both"
    );
    let _ = app.update(written);
    app
}

/// The drain fails write 1 and lands write 2 of a library profile: its "not
/// saved" mark is cleared, as the worker's reports in that order clear it.
/// Write 1's failure is in Messages exactly once, naming the profile and
/// the reason.
#[test]
fn a_new_project_drain_that_fails_a_profile_write_then_lands_a_newer_one_clears_its_not_saved_mark()
{
    let _scope = TestScope::begin();
    let reason = format!("disk full {}", uuid::Uuid::now_v7());
    let app = new_project_runs_two_company_writes_failing_for(0, &reason);
    assert_eq!(app.ui_state.profile_manager.failed_write, None);
    let lines: Vec<String> = crate::diagnostics::recent_entries()
        .into_iter()
        .map(|entry| entry.message)
        .filter(|message| message.contains(&reason))
        .collect();
    assert_eq!(lines.len(), 1, "one Messages line for write 1: {lines:?}");
    assert!(
        lines[0].contains("\"company\""),
        "the line names the profile: {lines:?}"
    );
}

/// The drain lands write 1 and fails write 2 of a library profile: the
/// profile shows "not saved".
#[test]
fn a_new_project_drain_that_lands_a_profile_write_then_fails_a_newer_one_shows_it_not_saved() {
    let _scope = TestScope::begin();
    let app = new_project_runs_two_company_writes(1);
    let manager = &app.ui_state.profile_manager;
    assert_eq!(manager.failed_write.as_deref(), Some("company"));
    assert_eq!(manager.status, Some((true, "disk full".to_string())));
}

/// The drain fails write 1 and lands write 2 of the machine's rules: they
/// are saved, and the rules that run are the profile's.
#[test]
fn a_new_project_drain_that_fails_a_machine_rules_write_then_lands_a_newer_one_leaves_them_saved() {
    let _scope = TestScope::begin();
    let app = new_project_runs_two_machine_writes(0);
    assert_eq!(app.ui_state.machine_rules_problem, None);
    assert_eq!(
        app.document_state.machine_rules.rule_source(false),
        "user_default"
    );
}

/// The drain lands write 1 and fails write 2 of the machine's rules: they
/// are not saving, and the edited rules run unsaved.
#[test]
fn a_new_project_drain_that_lands_a_machine_rules_write_then_fails_a_newer_one_shows_them_not_saving()
 {
    let _scope = TestScope::begin();
    let app = new_project_runs_two_machine_writes(1);
    assert_eq!(
        app.ui_state.machine_rules_problem.as_deref(),
        Some("disk full")
    );
    assert_eq!(
        app.document_state.machine_rules.rule_source(false),
        "edited_unsaved"
    );
}

// ---- a write that already ran ends the same for every runner ----

/// The profile "Company", with no rules of its own, in the test's own
/// library. Returns the library folder.
fn library_with_company() -> std::path::PathBuf {
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    std::fs::create_dir_all(&lib).unwrap();
    crate::rule_profiles::save_named_profile(&lib, "Company", "1.0", Default::default(), false)
        .unwrap();
    lib
}

/// The pin matrix the "Company" file holds.
fn company_pin_matrix(lib: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    let file = lib.join(crate::rule_profiles::file_name_for("Company"));
    let bytes = std::fs::read(file).unwrap();
    let profile = signex_types::project::RuleProfile::from_json_bytes(&bytes).unwrap();
    profile.erc.pin_matrix
}

fn pin_cell(name: &str, cell: u8, severity: Severity) -> QueuedWrite {
    QueuedWrite::ProfileEdit {
        name: name.into(),
        edit: RuleEdit::PinCell(cell, cell, severity),
    }
}

/// New Project's drain runs write 1 of "Company" and it fails, through the
/// gate's hook: the hook fails one run only, so were the write run again it
/// would land. The queue's worker then gets that failure, not a skip.
/// Ended through the app's completion, the profile shows "not saved" once:
/// the repeated report neither puts the result line back nor clears the
/// mark.
#[test]
fn the_worker_gets_the_failure_new_projects_drain_met_and_the_profile_is_marked_once() {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let lib = library_with_company();
    let _ = app.submit_profile_write("Company", cell_edit("Company"));
    let running = app.running_profile_write().unwrap();
    app.profile_write_gate.fail_write(running.seq, "disk full");

    let written = new_project_report(&mut app, tmp.path(), "Drain first");
    assert_eq!(ran_writes(&written), [(running.seq, false)], "setup");
    let _ = app.update(written);
    let manager = &app.ui_state.profile_manager;
    assert_eq!(manager.failed_write.as_deref(), Some("company"), "setup");
    assert_eq!(manager.status, Some((true, "disk full".to_string())));
    // The person reopens Preferences: the result line goes, the mark stays.
    app.ui_state.profile_manager.clear_transient();

    let worker = running.run(&lib);
    assert_eq!(
        worker,
        Err("disk full".to_string()),
        "the drain's failure, not a skip"
    );
    let next = app.handle_profile_write_finished(&worker);

    assert_eq!(next.units(), 0, "nothing else is queued");
    assert!(app.document_state.profile_writes_idle());
    let manager = &app.ui_state.profile_manager;
    assert_eq!(
        manager.failed_write.as_deref(),
        Some("company"),
        "the mark is not cleared"
    );
    assert_eq!(
        manager.status, None,
        "the failure is not shown a second time"
    );
    assert!(
        company_pin_matrix(&lib).is_empty(),
        "the edit was not run again"
    );
    assert_eq!(
        app.profile_write_gate.kept_failures(),
        0,
        "the gate let the ended write go"
    );
}

/// The quit's profile drain, run to its end: what it reported, and every
/// message it sent, to be applied in order.
fn quit_drain(app: &mut Signex) -> (Vec<Result<(), FailedWrites>>, Vec<Message>) {
    let messages = outputs(app.wait_for_profile_writes_then(Task::none()));
    let flushed = messages
        .iter()
        .filter_map(|message| match message {
            Message::Erc(ErcMsg::ProfileWritesFlushed(result)) => Some(result.as_ref().clone()),
            _ => None,
        })
        .collect();
    (flushed, messages)
}

/// The queue's worker runs each write still queued, in order, and the app
/// ends it. Returns what each run gave.
fn work_off(app: &mut Signex, lib: &std::path::Path) -> Vec<Result<WriteOutcome, String>> {
    let mut seen = Vec::new();
    while let Some(write) = app.running_profile_write() {
        let outcome = write.run(lib);
        let _ = app.handle_profile_write_finished(&outcome);
        seen.push(outcome);
    }
    seen
}

/// Edit 1 of the library profile "Company" (cell 1) fails through the
/// gate's hook, edit 2 (cell 2) lands, then the person quits. Edit 1 fails
/// either on the queue's worker just before the quit (`worker_first`) or in
/// the quit's own drain; edit 2 lands in the quit's drain. Edit 2 is one
/// change on the file and does not hold edit 1, so the quit reports edit
/// 1's failure with its reason, logs it and marks the profile not saved.
/// The worker gets that failure for edit 1, never runs it again, and the
/// mark stays.
fn a_failed_profile_edit_is_reported_at_quit_after_a_later_edit_landed(worker_first: bool) {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company();
    let _ = app.submit_profile_write("Company", pin_cell("Company", 1, Severity::Off));
    let _ = app.submit_profile_write("Company", pin_cell("Company", 2, Severity::Warning));
    let seqs = queued_seqs(&app);
    let reason = format!("disk full {}", uuid::Uuid::now_v7());
    app.profile_write_gate.fail_write(seqs[0], &reason);
    // The worker's report is not applied before the quit runs.
    let worker = worker_first.then(|| app.running_profile_write().unwrap().run(&lib));
    if let Some(ran) = &worker {
        assert_eq!(ran, &Err(reason.clone()), "setup: edit 1 failed");
    }

    let (flushed, messages) = quit_drain(&mut app);
    let edit_1 = FailedWrite {
        key: "company".into(),
        seq: seqs[0],
        target: ProfileWriteTarget::LibraryProfile,
        why: reason.clone(),
    };
    assert_eq!(flushed, [Err(FailedWrites(vec![edit_1]))]);
    let before = crate::diagnostics::logged_count(&reason);
    for message in messages {
        let _ = app.update(message);
    }
    assert!(
        crate::diagnostics::logged_count(&reason) > before,
        "logged at quit"
    );
    let manager = &app.ui_state.profile_manager;
    assert_eq!(manager.failed_write.as_deref(), Some("company"));
    assert_eq!(manager.status, Some((true, reason.clone())));

    let mut seen = Vec::new();
    if let Some(ran) = worker {
        let _ = app.handle_profile_write_finished(&ran);
        seen.push(ran);
    }
    seen.extend(work_off(&mut app, &lib));
    assert_eq!(seen, [Err(reason.clone()), Ok(WriteOutcome::Skipped)]);
    assert!(app.document_state.profile_writes_idle());
    assert_eq!(
        app.ui_state.profile_manager.failed_write.as_deref(),
        Some("company"),
        "edit 1 is not in the file, so the mark stays"
    );
    let mut expected = signex_types::project::ErcRules::default();
    RuleEdit::PinCell(2, 2, Severity::Warning).apply(&mut expected);
    assert!(!expected.pin_matrix.is_empty(), "setup: edit 2 changes it");
    assert_eq!(
        company_pin_matrix(&lib),
        expected.pin_matrix,
        "edit 2 on the file as it was; edit 1 was never applied"
    );
    assert_eq!(app.profile_write_gate.kept_failures(), 0);
}

#[test]
fn a_profile_edit_failed_in_the_quit_drain_is_reported_although_a_later_edit_landed() {
    a_failed_profile_edit_is_reported_at_quit_after_a_later_edit_landed(false);
}

#[test]
fn a_profile_edit_the_worker_failed_is_reported_at_quit_although_a_later_edit_landed() {
    a_failed_profile_edit_is_reported_at_quit_after_a_later_edit_landed(true);
}

/// Write 1 of the machine's rules fails through the gate's hook, and write
/// 2 lands in the same quit drain. Write 2 is the whole rule set, so write
/// 1's failure is stale: the drain reports none, the worker meets both as
/// run, nothing says the rules are not saving, and the file holds write 2.
#[test]
fn a_failed_machine_rules_write_a_later_landed_one_replaced_leaves_no_mark() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Off);
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);
    let queued = app.pending_profile_writes();
    let seqs: Vec<u64> = queued.iter().map(|write| write.seq).collect();
    assert_eq!(seqs.len(), 2, "setup: both writes are queued");
    let QueuedWrite::UserDefault(newest) = &queued[1].write else {
        panic!("setup: not a machine-rules write");
    };
    let newest = newest.severity.get("unused_pin").cloned();
    assert!(newest.is_some(), "setup");
    app.profile_write_gate.fail_write(seqs[0], "disk full");

    let (flushed, messages) = quit_drain(&mut app);
    assert!(
        matches!(flushed.as_slice(), [Ok(())]),
        "write 2 replaced write 1: {flushed:?}"
    );
    for message in messages {
        let _ = app.update(message);
    }

    let seen = work_off(&mut app, &lib);
    assert_eq!(seen, [Ok(WriteOutcome::Skipped), Ok(WriteOutcome::Skipped)]);
    assert_eq!(app.ui_state.machine_rules_problem, None);
    let stored = crate::rule_profiles::load_user_default(&lib)
        .unwrap()
        .expect("written");
    assert_eq!(stored.erc.severity.get("unused_pin").cloned(), newest);
    assert_eq!(app.profile_write_gate.kept_failures(), 0);
}

/// The queue's worker runs a write first and it fails (its profile is in
/// no library); the quit drain meets it before the worker's report has been
/// applied. The quit reports and marks the worker's failure with the same
/// reason; the worker's report then changes nothing more.
#[test]
fn a_quit_drain_after_the_worker_failed_a_write_reports_that_failure() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    let name = missing_profile("worker first");
    let _ = app.submit_profile_write(&name, cell_edit(&name));
    let worker = app.running_profile_write().unwrap().run(&lib);
    let reason = worker.clone().expect_err("setup: the write failed");

    let (flushed, messages) = quit_drain(&mut app);
    assert!(
        matches!(flushed.as_slice(), [Err(failed)]
            if failed.0.len() == 1 && failed.0[0].why == reason),
        "the quit reports the worker's failure: {flushed:?}"
    );
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(
        app.ui_state.profile_manager.failed_write,
        Some(name.to_lowercase())
    );
    app.ui_state.profile_manager.clear_transient();

    let _ = app.handle_profile_write_finished(&worker);
    let manager = &app.ui_state.profile_manager;
    assert_eq!(manager.failed_write, Some(name.to_lowercase()));
    assert_eq!(manager.status, None, "not shown a second time");
    assert_eq!(app.profile_write_gate.kept_failures(), 0);
}

// ---- one Messages line per failure ----

/// How many Messages lines contain the failure reason `why`.
fn reports_of(why: &str) -> usize {
    let _ = crate::diagnostics::init_logging();
    crate::diagnostics::recent_entries()
        .iter()
        .filter(|entry| entry.message.contains(why))
        .count()
}

/// The queue's worker runs write 1 of "Company" and it fails; its report is
/// not applied yet. Returns the app, the worker's result and the reason.
fn worker_failed_a_company_write() -> (Signex, Result<WriteOutcome, String>, String) {
    let mut app = app();
    let lib = library_with_company();
    let _ = app.submit_profile_write("Company", cell_edit("Company"));
    let running = app.running_profile_write().unwrap();
    let reason = format!("disk full {}", uuid::Uuid::now_v7());
    app.profile_write_gate.fail_write(running.seq, &reason);
    let worker = running.run(&lib);
    assert_eq!(
        worker,
        Err(reason.clone()),
        "setup: the worker's write failed"
    );
    (app, worker, reason)
}

/// The worker fails a write and the quit's drain meets the same failure.
/// The worker's report is applied first and logs it; the quit's report,
/// applied after the queue ended the write, adds no line.
#[test]
fn a_failure_the_worker_and_the_quit_both_meet_is_logged_once() {
    let _scope = TestScope::begin();
    let (mut app, worker, reason) = worker_failed_a_company_write();
    // Each report is logged in `update`, on this thread.
    let caught = OwnLines::begin();

    let (flushed, messages) = quit_drain(&mut app);
    assert!(
        matches!(flushed.as_slice(), [Err(failed)] if failed.contains(&reason)),
        "setup: the quit met the failure: {flushed:?}"
    );
    let _ = app.handle_profile_write_finished(&worker);
    assert_eq!(caught.count(&reason), 1, "the worker logged it");
    for message in messages {
        let _ = app.update(message);
    }

    assert_eq!(caught.count(&reason), 1, "logged once");
    assert_eq!(
        app.ui_state.profile_manager.failed_write.as_deref(),
        Some("company")
    );
}

/// The quit's drain runs a write first and it fails; the quit's report is
/// applied, then the worker meets the same failure. The quit's line is the
/// only one, and it names the profile and says the write failed at quit.
#[test]
fn a_failure_the_quit_meets_first_is_logged_once_at_quit_naming_the_profile() {
    let _scope = TestScope::begin();
    let mut app = app();
    let lib = library_with_company();
    let _ = app.submit_profile_write("Company", cell_edit("Company"));
    let running = app.running_profile_write().unwrap();
    let reason = format!("disk full {}", uuid::Uuid::now_v7());
    app.profile_write_gate.fail_write(running.seq, &reason);
    // Each report is logged in `update`, on this thread.
    let caught = OwnLines::begin();

    let (flushed, messages) = quit_drain(&mut app);
    assert!(
        matches!(flushed.as_slice(), [Err(failed)] if failed.contains(&reason)),
        "setup: the quit's write failed: {flushed:?}"
    );
    for message in messages {
        let _ = app.update(message);
    }
    let worker = running.run(&lib);
    assert_eq!(worker, Err(reason.clone()), "setup: the worker met it");
    let _ = app.handle_profile_write_finished(&worker);

    let lines: Vec<String> = (caught.messages().into_iter())
        .filter(|message| message.contains(&reason))
        .collect();
    assert_eq!(lines.len(), 1, "one line: {lines:?}");
    let line = lines.last().unwrap();
    assert!(line.contains("at quit"), "{line}");
    assert!(line.contains("\"company\""), "names the profile: {line}");
}

/// The worker fails a write, New Project's drain meets the same failure,
/// then the worker's report is applied: the failure is in Messages once.
#[test]
fn a_failure_the_worker_and_new_project_both_meet_is_logged_once() {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, worker, reason) = worker_failed_a_company_write();
    let before = reports_of(&reason);

    let written = new_project_report(&mut app, tmp.path(), "Logged once");
    assert!(
        matches!(&written, Message::File(FileMsg::NewProjectWritten { profile_writes: Some(ended), .. })
            if ended.failures().is_err_and(|failed| failed.contains(&reason))),
        "setup: New Project met the failure: {written:?}"
    );
    let _ = app.update(written);
    let _ = app.handle_profile_write_finished(&worker);

    assert_eq!(reports_of(&reason), before + 1, "logged once");
    assert_eq!(
        app.ui_state.profile_manager.failed_write.as_deref(),
        Some("company")
    );
}

// ---- New Project fails a newer write; the worker's older landed write reports late ----

/// Library profile "Company": the worker lands write 1 but its report is
/// late. New Project's drain then fails write 2, and its report is applied
/// first. The worker's late report that write 1 landed clears neither the
/// "not saved" mark nor the result line, since write 2 is not in the file.
#[test]
fn a_late_landed_report_older_than_a_new_project_failure_leaves_the_profile_not_saved() {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let lib = library_with_company();
    let _ = app.submit_profile_write("Company", pin_cell("Company", 1, Severity::Off));
    let _ = app.submit_profile_write("Company", pin_cell("Company", 2, Severity::Warning));
    let seqs = queued_seqs(&app);
    let landed = app.running_profile_write().unwrap().run(&lib);
    assert!(
        matches!(landed, Ok(WriteOutcome::Done(Some(_)))),
        "setup: write 1 landed"
    );
    app.profile_write_gate.fail_write(seqs[1], "disk full");

    let written = new_project_report(&mut app, tmp.path(), "Late landed");
    assert_eq!(ran_writes(&written), [(seqs[1], false)], "setup");
    let _ = app.update(written);
    assert_eq!(
        app.ui_state.profile_manager.failed_write.as_deref(),
        Some("company"),
        "setup: New Project marked write 2"
    );

    let _ = app.handle_profile_write_finished(&landed);
    let manager = &app.ui_state.profile_manager;
    assert_eq!(manager.failed_write.as_deref(), Some("company"));
    assert_eq!(manager.status, Some((true, "disk full".to_string())));

    let seen = work_off(&mut app, &lib);
    assert_eq!(
        seen,
        [Err("disk full".to_string())],
        "write 2, not run again"
    );
    assert_eq!(
        app.ui_state.profile_manager.failed_write.as_deref(),
        Some("company")
    );
}

/// The machine's rules, in the same order: the worker lands write 1 late,
/// New Project fails write 2 and reports first. The late landed report does
/// not clear the machine-rules problem, and the rules still run unsaved.
#[test]
fn a_late_landed_report_older_than_a_new_project_failure_leaves_the_machine_rules_not_saving() {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    // The boot read's origin: `Signex::new` leaves it `NotRead`, which no
    // edit in the app meets (edits wait for the boot read).
    app.document_state.set_machine_rules_origin(
        crate::app::core::checks::machine_rules::MachineRulesOrigin::UserDefault,
    );
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Off);
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);
    let seqs = queued_seqs(&app);
    assert_eq!(seqs.len(), 2, "setup: both writes are queued");
    let landed = app.running_profile_write().unwrap().run(&lib);
    assert_eq!(
        landed,
        Ok(WriteOutcome::Done(None)),
        "setup: write 1 landed"
    );
    app.profile_write_gate.fail_write(seqs[1], "disk full");

    let written = new_project_report(&mut app, tmp.path(), "Late landed machine");
    assert_eq!(ran_writes(&written), [(seqs[1], false)], "setup");
    let _ = app.update(written);
    assert_eq!(
        app.ui_state.machine_rules_problem.as_deref(),
        Some("disk full"),
        "setup: New Project's failure shows"
    );

    let _ = app.handle_profile_write_finished(&landed);
    assert_eq!(
        app.ui_state.machine_rules_problem.as_deref(),
        Some("disk full"),
        "the late landed report does not clear it"
    );
    assert_eq!(
        app.document_state.machine_rules.rule_source(false),
        "edited_unsaved"
    );

    let seen = work_off(&mut app, &lib);
    assert_eq!(
        seen,
        [Err("disk full".to_string())],
        "write 2, not run again"
    );
    assert_eq!(
        app.ui_state.machine_rules_problem.as_deref(),
        Some("disk full")
    );
}

// ---- a snapshot taken before the worker failed runs after the queue ended the write ----

/// Write 1, the first queued write, of "Company" (cell 1) or of the
/// machine's rules (`unused_pin` off), made to fail through the gate's hook
/// with a reason unique to the test. The hook fails one run only, so were
/// the write run again it would land. Returns the app, the library and the
/// reason.
fn write_1_will_fail(machine: bool) -> (Signex, std::path::PathBuf, String) {
    let mut app = app();
    let lib = library_with_company();
    if machine {
        // The boot read's origin, as the edited-rules tests above start from.
        app.document_state.set_machine_rules_origin(
            crate::app::core::checks::machine_rules::MachineRulesOrigin::UserDefault,
        );
        let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Off);
    } else {
        let _ = app.submit_profile_write("Company", pin_cell("Company", 1, Severity::Off));
    }
    let seqs = queued_seqs(&app);
    assert_eq!(seqs.len(), 1, "setup: write 1 alone is queued");
    let reason = format!("disk full {}", uuid::Uuid::now_v7());
    app.profile_write_gate.fail_write(seqs[0], &reason);
    (app, lib, reason)
}

/// The queue's worker runs write 1, it fails, and the app processes its
/// completion: the queue has ended the write and the gate let go of it.
fn worker_fails_write_1_and_it_ends(app: &mut Signex, lib: &std::path::Path, reason: &str) {
    let ran = app.running_profile_write().unwrap().run(lib);
    assert_eq!(ran, Err(reason.to_string()), "setup: write 1 failed");
    let _ = app.handle_profile_write_finished(&ran);
    assert!(app.document_state.profile_writes_idle(), "setup: ended");
    assert_eq!(app.profile_write_gate.kept_failures(), 0, "setup");
}

/// A newer write of the same profile lands and the app processes its
/// completion: "Company" cell 2, or the machine's rules with `unused_pin`
/// at info.
fn newer_write_lands(app: &mut Signex, lib: &std::path::Path, machine: bool) {
    if machine {
        let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);
    } else {
        let _ = app.submit_profile_write("Company", pin_cell("Company", 2, Severity::Warning));
    }
    let landed = app.running_profile_write().unwrap().run(lib);
    assert!(
        matches!(landed, Ok(WriteOutcome::Done(_))),
        "setup: the newer write landed: {landed:?}"
    );
    let _ = app.handle_profile_write_finished(&landed);
    assert!(app.document_state.profile_writes_idle(), "setup");
}

/// What [`late_report`] reads from a New Project report.
type LateReport = (Vec<(u64, Option<String>)>, Result<(), FailedWrites>);

/// What a New Project report says of each write its drain met:
/// `(seq, why it failed)`, and the failures it reports.
fn late_report(message: &Message) -> LateReport {
    match message {
        Message::File(FileMsg::NewProjectWritten {
            profile_writes: Some(ended),
            ..
        }) => (
            ended.0.iter().map(|w| (w.seq, w.failed.clone())).collect(),
            ended.failures(),
        ),
        other => panic!("no New Project report of profile writes: {other:?}"),
    }
}

/// What a quit drain reported, from its messages.
fn flushed_of(messages: &[Message]) -> Vec<Result<(), FailedWrites>> {
    let flushed = messages.iter().filter_map(|message| match message {
        Message::Erc(ErcMsg::ProfileWritesFlushed(result)) => Some(result.as_ref().clone()),
        _ => None,
    });
    flushed.collect()
}

/// Write 1 of "Company" as the late drain reports it.
fn company_write_1(seq: u64, reason: &str) -> FailedWrites {
    FailedWrites(vec![FailedWrite {
        key: "company".into(),
        seq,
        target: ProfileWriteTarget::LibraryProfile,
        why: reason.to_string(),
    }])
}

/// The "Company" pin matrix without write 1 (cell 1): empty, or with only
/// the edit of `newer_write_lands` (cell 2) when `newer`.
fn company_matrix_with(newer: bool) -> std::collections::BTreeMap<String, String> {
    let mut expected = signex_types::project::ErcRules::default();
    if newer {
        RuleEdit::PinCell(2, 2, Severity::Warning).apply(&mut expected);
    }
    expected.pin_matrix
}

/// The quit takes its snapshot of the queue; the worker fails write 1 of
/// "Company" and the app processes that completion; then the quit's drain
/// runs. It reports the worker's failure, never runs the write again, and
/// adds no Messages line; on screen the profile stays marked as the worker
/// left it, and no result line comes back.
#[test]
fn a_quit_snapshot_taken_before_the_worker_failed_gets_that_failure_after_the_queue_ended_it() {
    let _scope = TestScope::begin();
    let (mut app, lib, reason) = write_1_will_fail(false);
    let seq = queued_seqs(&app)[0];
    let quit = app.wait_for_profile_writes_then(Task::none());
    // Each report is logged in `update`, on this thread.
    let caught = OwnLines::begin();

    worker_fails_write_1_and_it_ends(&mut app, &lib, &reason);
    assert_eq!(caught.count(&reason), 1, "setup: the worker logged it");
    app.ui_state.profile_manager.clear_transient();

    let messages = outputs(quit);
    assert_eq!(flushed_of(&messages), [Err(company_write_1(seq, &reason))]);
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(
        company_pin_matrix(&lib),
        company_matrix_with(false),
        "not run again"
    );
    assert_eq!(caught.count(&reason), 1, "one Messages line");
    let manager = &app.ui_state.profile_manager;
    assert_eq!(manager.failed_write.as_deref(), Some("company"));
    assert_eq!(manager.status, None, "the late report shows nothing again");
}

/// As above for New Project: its snapshot is taken when it starts, its
/// drain runs after the worker's failure was processed.
#[test]
fn a_new_project_snapshot_taken_before_the_worker_failed_gets_that_failure_after_the_queue_ended_it()
 {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, lib, reason) = write_1_will_fail(false);
    let seq = queued_seqs(&app)[0];
    let create = app
        .start_new_project(tmp.path().join("Late.snxprj"), Default::default())
        .expect("started");
    let before = reports_of(&reason);

    worker_fails_write_1_and_it_ends(&mut app, &lib, &reason);
    app.ui_state.profile_manager.clear_transient();

    let written = take_new_project_written(outputs(create));
    let (met, failures) = late_report(&written);
    assert_eq!(met, [(seq, Some(reason.clone()))], "the worker's failure");
    assert_eq!(failures, Err(company_write_1(seq, &reason)));
    let _ = app.update(written);
    assert_eq!(
        company_pin_matrix(&lib),
        company_matrix_with(false),
        "not run again"
    );
    assert_eq!(reports_of(&reason), before + 1, "one Messages line");
    let manager = &app.ui_state.profile_manager;
    assert_eq!(manager.failed_write.as_deref(), Some("company"));
    assert_eq!(manager.status, None, "the late report shows nothing again");
}

/// The quit's snapshot holds write 1 of "Company"; the worker fails it and
/// its completion is processed; a newer edit of "Company" lands; then the
/// quit's drain runs. The newer edit is one change on the file and does not
/// hold write 1, so the drain reports write 1's failure. It is not run again
/// and gets no second line; the late report leaves the profile saved, as
/// the newer edit left it.
#[test]
fn a_late_quit_drain_reports_a_failed_profile_edit_although_a_newer_edit_landed_first() {
    let _scope = TestScope::begin();
    let (mut app, lib, reason) = write_1_will_fail(false);
    let seq = queued_seqs(&app)[0];
    let quit = app.wait_for_profile_writes_then(Task::none());
    // Each report is logged in `update`, on this thread.
    let caught = OwnLines::begin();
    worker_fails_write_1_and_it_ends(&mut app, &lib, &reason);
    newer_write_lands(&mut app, &lib, false);
    assert_eq!(app.ui_state.profile_manager.failed_write, None, "setup");
    app.ui_state.profile_manager.clear_transient();

    let messages = outputs(quit);
    assert_eq!(flushed_of(&messages), [Err(company_write_1(seq, &reason))]);
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(
        company_pin_matrix(&lib),
        company_matrix_with(true),
        "write 1 not run again"
    );
    assert_eq!(caught.count(&reason), 1, "one Messages line");
    let manager = &app.ui_state.profile_manager;
    assert_eq!(
        manager.failed_write, None,
        "the late report changes nothing"
    );
    assert_eq!(manager.status, None);
}

/// As above for New Project.
#[test]
fn a_late_new_project_drain_reports_a_failed_profile_edit_although_a_newer_edit_landed_first() {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, lib, reason) = write_1_will_fail(false);
    let seq = queued_seqs(&app)[0];
    let create = app
        .start_new_project(tmp.path().join("Late newer.snxprj"), Default::default())
        .expect("started");
    let before = reports_of(&reason);
    worker_fails_write_1_and_it_ends(&mut app, &lib, &reason);
    newer_write_lands(&mut app, &lib, false);
    app.ui_state.profile_manager.clear_transient();

    let written = take_new_project_written(outputs(create));
    let (met, failures) = late_report(&written);
    assert_eq!(met, [(seq, Some(reason.clone()))], "the worker's failure");
    assert_eq!(failures, Err(company_write_1(seq, &reason)));
    let _ = app.update(written);
    assert_eq!(
        company_pin_matrix(&lib),
        company_matrix_with(true),
        "write 1 not run again"
    );
    assert_eq!(reports_of(&reason), before + 1, "one Messages line");
    let manager = &app.ui_state.profile_manager;
    assert_eq!(
        manager.failed_write, None,
        "the late report changes nothing"
    );
    assert_eq!(manager.status, None);
}

/// The machine's rules as written by the newer write, from their file.
fn stored_unused_pin(lib: &std::path::Path) -> Option<String> {
    let stored = crate::rule_profiles::load_user_default(lib).unwrap();
    stored.and_then(|profile| profile.erc.severity.get("unused_pin").cloned())
}

/// The quit's snapshot holds write 1 of the machine's rules; the worker
/// fails it and its completion is processed; a newer machine-rules write
/// lands; then the quit's drain runs. A runner joined with the snapshot
/// still sees the original failure, but the drain reports none: the newer
/// write holds the whole rule set, so the rules are saved. Write 1 is not
/// run again, gets no second line, and the rules stay saved.
#[test]
fn a_late_quit_drain_meets_a_replaced_machine_rules_failure_and_reports_none() {
    let _scope = TestScope::begin();
    let (mut app, lib, reason) = write_1_will_fail(true);
    let quit = app.wait_for_profile_writes_then(Task::none());
    let snapshot = app.pending_profile_writes();
    // Each report is logged in `update`, on this thread.
    let caught = OwnLines::begin();
    worker_fails_write_1_and_it_ends(&mut app, &lib, &reason);
    newer_write_lands(&mut app, &lib, true);
    assert_eq!(app.ui_state.machine_rules_problem, None, "setup");
    let stored = stored_unused_pin(&lib);
    assert!(stored.is_some(), "setup: the newer write is on file");

    let messages = outputs(quit);
    assert_eq!(flushed_of(&messages), [Ok(())], "the rules are saved");
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(
        snapshot[0].run(&lib),
        Err(reason.clone()),
        "a runner joined with the snapshot sees the original failure"
    );
    assert_eq!(stored_unused_pin(&lib), stored, "write 1 not run again");
    assert_eq!(caught.count(&reason), 1, "one Messages line");
    // The quit's `Ok` report ends nothing; the New Project twin below is the
    // check that a late end changes nothing on screen (`ended`).
    assert_eq!(app.ui_state.machine_rules_problem, None);
    assert_eq!(
        app.document_state.machine_rules.rule_source(false),
        "user_default"
    );
}

/// As above for New Project: its drain meets write 1 as the original
/// failure, and its report lists no failure.
#[test]
fn a_late_new_project_drain_meets_a_replaced_machine_rules_failure_and_reports_none() {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, lib, reason) = write_1_will_fail(true);
    let seq = queued_seqs(&app)[0];
    let create = app
        .start_new_project(tmp.path().join("Late machine.snxprj"), Default::default())
        .expect("started");
    let before = reports_of(&reason);
    worker_fails_write_1_and_it_ends(&mut app, &lib, &reason);
    newer_write_lands(&mut app, &lib, true);
    let stored = stored_unused_pin(&lib);
    assert!(stored.is_some(), "setup: the newer write is on file");

    let written = take_new_project_written(outputs(create));
    let (met, failures) = late_report(&written);
    assert_eq!(met, [(seq, Some(reason.clone()))], "the original failure");
    assert_eq!(failures, Ok(()), "the rules are saved");
    let _ = app.update(written);
    assert_eq!(stored_unused_pin(&lib), stored, "write 1 not run again");
    assert_eq!(reports_of(&reason), before + 1, "one Messages line");
    assert_eq!(app.ui_state.machine_rules_problem, None);
    assert_eq!(
        app.document_state.machine_rules.rule_source(false),
        "user_default"
    );
}

/// The worker fails machine-rules write 1 and its completion waits. New
/// Project's drain meets write 1 as failed, then lands write 2, which
/// replaces write 1 while the gate still holds it. New Project logs write
/// 1's failure; the worker's late completion of write 1 adds no second
/// line, as the replaced failure keeps its logged mark. The rules end
/// saved, and the worker meets write 2 as already landed.
#[test]
fn a_machine_rules_failure_new_project_replaced_before_the_workers_report_is_logged_once() {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let (mut app, lib, reason) = write_1_will_fail(true);
    let before = reports_of(&reason);
    let worker = app.running_profile_write().unwrap().run(&lib);
    assert_eq!(worker, Err(reason.clone()), "setup: write 1 failed");
    let _ = app.handle_erc_severity_changed(RuleKind::UnusedPin, Severity::Info);
    let seqs = queued_seqs(&app);
    assert_eq!(seqs.len(), 2, "setup: write 2 waits behind write 1");

    let create = app
        .start_new_project(tmp.path().join("Replaced.snxprj"), Default::default())
        .expect("started");
    let written = take_new_project_written(outputs(create));
    let (met, failures) = late_report(&written);
    assert_eq!(
        met,
        [(seqs[0], Some(reason.clone())), (seqs[1], None)],
        "setup: New Project met write 1 failed and landed write 2"
    );
    assert_eq!(failures, Ok(()), "setup: write 2 replaced write 1");
    assert_eq!(reports_of(&reason), before + 1, "New Project logged it");
    let _ = app.update(written);

    let _ = app.handle_profile_write_finished(&worker);
    assert_eq!(reports_of(&reason), before + 1, "one Messages line");
    let seen = work_off(&mut app, &lib);
    assert_eq!(seen, [Ok(WriteOutcome::Skipped)], "write 2 not run again");
    assert_eq!(app.ui_state.machine_rules_problem, None);
    assert_eq!(
        app.document_state.machine_rules.rule_source(false),
        "user_default"
    );
}

//! Quit waits for the rule-profile writes before any teardown (#4269). With
//! the main window open a write that did not save keeps the app open and the
//! Exit confirm lists it; without one, or in the flush after it closed, the
//! failure or timeout is logged and the quit goes on.
//!
//! A library-profile write that names a profile no library holds fails
//! without touching a file. A machine-rules write lands in the test's own
//! config root; the gate fails or stalls it when a test asks.

use std::sync::Arc;
use std::time::Duration;

use iced::Task;
use signex_erc::Severity;

use super::profile_quit_wait::{flush_then, listed, timed_out_line, wait_before_quit_within};
use crate::app::state::rule_profile_ui::QueuedWrite;
use crate::app::state::{Collected, NotSavedAtQuit, ProfileQuitRun};
use crate::app::{ErcMsg, FileMsg, Message, ProjectCloseChoice, ProjectMsg, Signex, WindowMsg};
use crate::config_root::scoped::TestConfigRoot;
use crate::persist::run_task::outputs;
use crate::rule_profiles::RuleEdit;
use crate::task_driver::TaskDriver;

/// A booted app with its main window open, in a config root of its own.
/// Closing the window is `iced::exit()` here (no window id), so the driver's
/// `has_exited` says whether the quit closed it.
fn app_with_a_window() -> (TestConfigRoot, Signex) {
    let root = TestConfigRoot::fresh();
    let (mut app, _boot) = Signex::new();
    app.ui_state.main_window_opened = true;
    app.ui_state.main_window_id = None;
    (root, app)
}

fn missing_profile(tag: &str) -> String {
    format!("Missing {tag} {}", uuid::Uuid::now_v7())
}

/// Queue an edit of `name`, which no library holds, so it fails; the
/// queue's worker is returned, not run.
fn queue_failing_edit(app: &mut Signex, name: &str) -> Task<Message> {
    let edit = QueuedWrite::ProfileEdit {
        name: name.into(),
        edit: RuleEdit::PinCell(1, 1, Severity::Off),
    };
    app.submit_profile_write(name, edit)
}

/// Queue a write of the machine's rules; the queue's worker and the
/// write's place in the order are returned.
fn queue_machine_rules(app: &mut Signex) -> (Task<Message>, u64) {
    let worker = app.persist_machine_rules();
    let seq = app
        .running_profile_write()
        .expect("setup: the write was not queued")
        .seq;
    (worker, seq)
}

fn rows(app: &Signex) -> Vec<(Option<String>, NotSavedAtQuit)> {
    (app.ui_state.quit_profile_writes.as_deref())
        .map(|writes| {
            (writes.rows.iter())
                .map(|(write, how)| (write.profile_name().map(str::to_string), *how))
                .collect()
        })
        .unwrap_or_default()
}

/// The quit's wait messages in `messages`: the one the wait sent, and the
/// one a run sent that ended after the wait gave up.
fn waited_and_late(messages: &[Message]) -> (Arc<ProfileQuitRun>, Option<Arc<ProfileQuitRun>>) {
    let waited = messages.iter().find_map(|message| match message {
        Message::Erc(ErcMsg::ProfileWritesWaitedAtQuit(run)) => Some(run.clone()),
        _ => None,
    });
    let late = messages.iter().find_map(|message| match message {
        Message::Erc(ErcMsg::ProfileWritesRanAtQuit(run)) => Some(run.clone()),
        _ => None,
    });
    (waited.expect("the wait reported"), late)
}

/// The wait's limit in the tests of a stalled write.
const TEST_LIMIT: Duration = Duration::from_millis(50);

/// When a stalled write is released: far past [`TEST_LIMIT`], so the wait
/// has given up by then on a loaded machine too.
const STALL: Duration = Duration::from_secs(2);

/// Release a stalled write after [`STALL`], from another thread.
fn release_later(release: std::sync::mpsc::Sender<()>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        std::thread::sleep(STALL);
        drop(release);
    })
}

/// Done when 1: the write fails while the quit waits. The app stays open (no
/// exit), and the Exit confirm opens listing the profile as not saved.
#[test]
fn a_failed_profile_write_keeps_the_app_open_and_the_exit_confirm_lists_it() {
    let (_root, mut app) = app_with_a_window();
    let name = missing_profile("quit hold");
    let worker = queue_failing_edit(&mut app, &name);
    let mut driver = TaskDriver::new();

    let quit = app.handle_app_quit_started();
    driver
        .settle(&mut app, Task::batch([worker, quit]))
        .expect("the quit settles");

    assert!(
        !driver.has_exited(),
        "the quit closed the app over a failed profile write"
    );
    assert!(
        app.ui_state.app_quit_confirm.is_some(),
        "the Exit confirm opened"
    );
    assert_eq!(
        rows(&app),
        vec![(Some(name.clone()), NotSavedAtQuit::Failed)]
    );
    assert_eq!(
        app.ui_state.profile_manager.failed_write,
        Some(name.to_lowercase()),
        "the profile stays marked as not saved"
    );
}

/// Done when 1, the other way: a write that lands lets the quit go on and
/// close the app without asking.
#[test]
fn a_profile_write_that_lands_lets_the_quit_close_the_app() {
    let (_root, mut app) = app_with_a_window();
    let (worker, _) = queue_machine_rules(&mut app);
    let mut driver = TaskDriver::new();

    let quit = app.handle_app_quit_started();
    driver
        .settle(&mut app, Task::batch([worker, quit]))
        .expect("the quit settles");

    assert!(driver.has_exited(), "the quit went on to close the app");
    assert!(rows(&app).is_empty());
    assert!(app.ui_state.app_quit_confirm.is_none());
}

/// Done when 3: a write still running at the wait's limit keeps the app open
/// and is listed as not saved yet.
#[test]
fn a_profile_write_still_running_at_the_limit_is_listed_as_not_saved_yet() {
    let (_root, mut app) = app_with_a_window();
    let (_worker, seq) = queue_machine_rules(&mut app);
    let release = app.profile_write_gate.stall_write(seq);
    let releaser = release_later(release);

    let wait = wait_before_quit_within(&mut app, TEST_LIMIT).expect("the quit waits");
    let messages = outputs(wait);
    releaser.join().unwrap();
    let (waited, _late) = waited_and_late(&messages);
    assert!(
        matches!(waited.got, Collected::GaveUp),
        "setup: the wait gave up: {:?}",
        waited.got
    );
    let shown = app.update(Message::Erc(ErcMsg::ProfileWritesWaitedAtQuit(waited)));

    assert!(
        app.ui_state.app_quit_confirm.is_some(),
        "the Exit confirm opened"
    );
    assert_eq!(rows(&app), vec![(None, NotSavedAtQuit::StillRunning)]);
    let mut driver = TaskDriver::new();
    driver.settle(&mut app, shown).expect("settles");
    assert!(
        !driver.has_exited(),
        "the quit closed the app over a write still running"
    );
}

/// Done when 3: a write the wait gave up on lands later. Its row and its
/// profile's "not saved" mark go, and with nothing else unsaved the Exit
/// confirm closes, the app staying open.
#[test]
fn a_profile_write_landing_after_the_wait_gave_up_leaves_the_exit_confirm() {
    let (_root, mut app) = app_with_a_window();
    let (_worker, seq) = queue_machine_rules(&mut app);
    // An earlier write of the machine's rules failed.
    app.ui_state.machine_rules_problem = Some("an earlier write failed".into());
    let release = app.profile_write_gate.stall_write(seq);
    let releaser = release_later(release);

    let wait = wait_before_quit_within(&mut app, TEST_LIMIT).expect("the quit waits");
    let messages = outputs(wait);
    releaser.join().unwrap();
    let (waited, late) = waited_and_late(&messages);
    let _ = app.update(Message::Erc(ErcMsg::ProfileWritesWaitedAtQuit(waited)));
    assert_eq!(
        rows(&app),
        vec![(None, NotSavedAtQuit::StillRunning)],
        "setup"
    );
    let late = late.expect("the run reported once it ended");
    assert!(
        matches!(&late.got, Collected::Ran(Ok(ended)) if ended.failures().is_ok()),
        "setup: the write landed: {:?}",
        late.got
    );
    let _ = app.update(Message::Erc(ErcMsg::ProfileWritesRanAtQuit(late)));

    assert!(rows(&app).is_empty(), "the row went");
    assert_eq!(app.ui_state.machine_rules_problem, None, "the mark went");
    assert!(
        app.ui_state.app_quit_confirm.is_none(),
        "nothing is left to ask about"
    );
}

/// Done when 2: after Cancel the app stays open; the next quit runs the
/// failed write again before it asks, and once it saves, the app closes
/// without asking.
#[test]
fn after_cancel_the_next_quit_runs_the_failed_write_again_and_closes() {
    let (_root, mut app) = app_with_a_window();
    let (worker, seq) = queue_machine_rules(&mut app);
    app.profile_write_gate.fail_write(seq, "the disk was full");
    let mut driver = TaskDriver::new();
    let quit = app.handle_app_quit_started();
    driver
        .settle(&mut app, Task::batch([worker, quit]))
        .expect("the quit settles");
    assert_eq!(rows(&app), vec![(None, NotSavedAtQuit::Failed)], "setup");

    let cancel = app.handle_app_quit_confirm(ProjectCloseChoice::Cancel);
    driver.settle(&mut app, cancel).expect("settles");
    assert!(!driver.has_exited(), "Cancel keeps the app open");
    assert!(app.ui_state.app_quit_confirm.is_none());

    let again = app.handle_app_quit_started();
    driver
        .settle(&mut app, again)
        .expect("the second quit settles");

    assert!(
        driver.has_exited(),
        "the write saved, so the quit closed the app"
    );
    assert!(rows(&app).is_empty());
    assert_eq!(app.ui_state.machine_rules_problem, None);
}

/// Discard All gives the listed writes up: the quit goes on and closes the
/// app without waiting for them again.
#[test]
fn discard_all_gives_the_failed_profile_write_up_and_closes() {
    let (_root, mut app) = app_with_a_window();
    let name = missing_profile("quit discard");
    let worker = queue_failing_edit(&mut app, &name);
    let mut driver = TaskDriver::new();
    let quit = app.handle_app_quit_started();
    driver
        .settle(&mut app, Task::batch([worker, quit]))
        .expect("the quit settles");
    assert_eq!(rows(&app).len(), 1, "setup");

    let discard = app.handle_app_quit_confirm(ProjectCloseChoice::DiscardAll);
    driver.settle(&mut app, discard).expect("settles");

    assert!(driver.has_exited(), "Discard All closed the app");
    assert!(rows(&app).is_empty());
}

/// Discard All gives up only what the prompt listed: a write made behind it
/// is still waited for, and when it fails the prompt asks about it.
#[test]
fn discard_all_still_waits_for_a_write_made_behind_the_prompt() {
    let (_root, mut app) = app_with_a_window();
    let listed_name = missing_profile("listed");
    let worker = queue_failing_edit(&mut app, &listed_name);
    let mut driver = TaskDriver::new();
    let quit = app.handle_app_quit_started();
    driver
        .settle(&mut app, Task::batch([worker, quit]))
        .expect("the quit settles");
    assert_eq!(rows(&app).len(), 1, "setup");
    let behind_name = missing_profile("behind");
    let behind = queue_failing_edit(&mut app, &behind_name);

    let discard = app.handle_app_quit_confirm(ProjectCloseChoice::DiscardAll);
    driver
        .settle(&mut app, Task::batch([behind, discard]))
        .expect("settles");

    assert!(
        !driver.has_exited(),
        "the quit closed over a write it never showed"
    );
    assert_eq!(
        rows(&app),
        vec![(Some(behind_name), NotSavedAtQuit::Failed)]
    );
}

/// Done when 3, a run in part: of two writes, the first lands and the
/// second is still running at the limit. Only the second is listed.
#[test]
fn only_the_writes_not_ended_by_the_limit_are_listed_as_not_saved_yet() {
    let (_root, mut app) = app_with_a_window();
    let (_machine, _) = queue_machine_rules(&mut app);
    let name = missing_profile("stalled second");
    let _second = queue_failing_edit(&mut app, &name);
    let second = (app.pending_profile_writes().into_iter())
        .find(|write| write.key == name.to_lowercase())
        .expect("setup: queued second");
    let releaser = release_later(app.profile_write_gate.stall_write(second.seq));

    // Long enough for the first write to land on a loaded machine, and
    // still well short of the stall.
    let limit = STALL / 2;
    let wait = wait_before_quit_within(&mut app, limit).expect("the quit waits");
    let messages = outputs(wait);
    releaser.join().unwrap();
    let (waited, _late) = waited_and_late(&messages);
    assert!(
        matches!(waited.got, Collected::GaveUp),
        "setup: {:?}",
        waited.got
    );
    let _ = app.update(Message::Erc(ErcMsg::ProfileWritesWaitedAtQuit(waited)));

    assert_eq!(rows(&app), vec![(Some(name), NotSavedAtQuit::StillRunning)]);
}

/// The pin matrix the "Company" profile file holds.
fn company_pin_matrix(lib: &std::path::Path) -> std::collections::BTreeMap<String, String> {
    let file = lib.join(crate::rule_profiles::file_name_for("Company"));
    let bytes = std::fs::read(file).unwrap();
    let profile = signex_types::project::RuleProfile::from_json_bytes(&bytes).unwrap();
    profile.erc.pin_matrix
}

fn company_cell(severity: Severity) -> QueuedWrite {
    QueuedWrite::ProfileEdit {
        name: "Company".into(),
        edit: RuleEdit::PinCell(1, 1, severity),
    }
}

/// A failed edit is never run again over a newer edit of its profile: edit
/// A fails at quit and is listed; after Cancel, edit B of the same cell
/// lands; the next quit leaves the file holding B and still lists A.
#[test]
fn a_failed_edit_is_not_run_again_over_a_newer_edit_of_its_profile() {
    let (_root, mut app) = app_with_a_window();
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    std::fs::create_dir_all(&lib).unwrap();
    crate::rule_profiles::save_named_profile(&lib, "Company", "1.0", Default::default(), false)
        .unwrap();
    let mut driver = TaskDriver::new();
    let edit_a = app.submit_profile_write("Company", company_cell(Severity::Warning));
    let seq_a = app.running_profile_write().expect("setup: A queued").seq;
    app.profile_write_gate
        .fail_write(seq_a, "the disk was full");
    let quit = app.update(Message::Window(WindowMsg::CloseMainWindow));
    driver
        .settle(&mut app, Task::batch([edit_a, quit]))
        .expect("the quit settles");
    assert_eq!(
        rows(&app),
        vec![(Some("Company".into()), NotSavedAtQuit::Failed)],
        "setup"
    );
    let cancel = app.update(Message::Project(ProjectMsg::AppQuitConfirm(
        ProjectCloseChoice::Cancel,
    )));
    driver.settle(&mut app, cancel).expect("settles");

    let edit_b = app.submit_profile_write("Company", company_cell(Severity::Error));
    driver.settle(&mut app, edit_b).expect("B lands");
    let mut with_b = signex_types::project::ErcRules::default();
    RuleEdit::PinCell(1, 1, Severity::Error).apply(&mut with_b);
    assert_eq!(
        company_pin_matrix(&lib),
        with_b.pin_matrix,
        "setup: B landed"
    );
    let again = app.update(Message::Window(WindowMsg::CloseMainWindow));
    driver
        .settle(&mut app, again)
        .expect("the second quit settles");

    assert_eq!(
        company_pin_matrix(&lib),
        with_b.pin_matrix,
        "the file keeps B"
    );
    assert!(!driver.has_exited(), "A is still not saved");
    assert!(
        app.ui_state.app_quit_confirm.is_some(),
        "the Exit confirm asks"
    );
    assert_eq!(
        rows(&app),
        vec![(Some("Company".into()), NotSavedAtQuit::Failed)]
    );
}

fn quit_end() -> Message {
    Message::File(FileMsg::DocumentSaveWaitFailed("the quit went on".into()))
}

fn is_quit_end(message: &Message) -> bool {
    matches!(message, Message::File(FileMsg::DocumentSaveWaitFailed(text))
        if text == "the quit went on")
}

/// Done when 4: with no window, the wait before teardown does not run.
#[test]
fn without_a_window_the_quit_does_not_wait_before_teardown() {
    let (_root, mut app) = app_with_a_window();
    app.ui_state.main_window_opened = false;
    let _worker = queue_failing_edit(&mut app, &missing_profile("no window"));

    assert!(wait_before_quit_within(&mut app, Duration::from_millis(50)).is_none());
}

/// Done when 4: in the flush, a failed write is logged with its profile's
/// name and the quit goes on.
#[test]
fn the_flush_logs_a_failed_profile_write_and_goes_on() {
    let (_root, mut app) = app_with_a_window();
    app.ui_state.main_window_opened = false;
    let name = missing_profile("flush failed");
    let _worker = queue_failing_edit(&mut app, &name);
    let before = crate::diagnostics::logged_count(&name);

    for message in outputs(app.flush_quit_writes_then(Task::done(quit_end()))) {
        if !is_quit_end(&message) {
            let _ = app.update(message);
            continue;
        }
        assert!(
            crate::diagnostics::logged_count(&name) > before,
            "the failure was logged before the quit went on"
        );
        return;
    }
    panic!("the quit did not go on");
}

/// Done when 4: in the flush, a write still running at the limit is logged
/// with its profile's name, and the quit goes on without it.
#[test]
fn the_flush_logs_a_profile_write_still_running_at_the_limit_and_goes_on() {
    let (_root, mut app) = app_with_a_window();
    app.ui_state.main_window_opened = false;
    let name = missing_profile("flush stalled");
    let _worker = queue_failing_edit(&mut app, &name);
    let running = app.running_profile_write().expect("setup: queued");
    let release = app.profile_write_gate.stall_write(running.seq);
    let releaser = release_later(release);
    let dir = crate::rule_profiles::profiles_dir().expect("setup: a config root");
    let line = timed_out_line(&listed(&running), TEST_LIMIT);
    assert!(
        line.contains(&name),
        "setup: the line names the profile: {line}"
    );
    let before = crate::diagnostics::logged_count(&line);

    let messages = outputs(flush_then(
        dir,
        vec![running],
        TEST_LIMIT,
        Task::done(quit_end()),
    ));
    releaser.join().unwrap();

    assert!(messages.iter().any(is_quit_end), "the quit went on");
    assert!(
        crate::diagnostics::logged_count(&line) > before,
        "the timeout was logged with the profile's name"
    );
}

/// In the flush, a write that failed before the limit is logged as failed
/// although another write is still running when the wait gives up: the app
/// exits, so the late run may never report it.
#[test]
fn the_flush_logs_a_write_that_failed_before_it_gave_up_on_another() {
    let (_root, mut app) = app_with_a_window();
    app.ui_state.main_window_opened = false;
    let failing = missing_profile("flush fails first");
    let stalled = missing_profile("flush stalls second");
    let _first = queue_failing_edit(&mut app, &failing);
    let _second = queue_failing_edit(&mut app, &stalled);
    let writes = app.pending_profile_writes();
    assert_eq!(writes.len(), 2, "setup: both queued");
    let id = uuid::Uuid::now_v7().simple().to_string();
    let reason = format!("disk full {}", &id[20..]);
    app.profile_write_gate.fail_write(writes[0].seq, &reason);
    let releaser = release_later(app.profile_write_gate.stall_write(writes[1].seq));
    // Long enough for the first write to fail on a loaded machine, and
    // still well short of the stall.
    let limit = STALL / 2;
    let line = timed_out_line(&listed(&writes[1]), limit);
    let (failed_before, timed_out_before) = (
        crate::diagnostics::logged_count(&reason),
        crate::diagnostics::logged_count(&line),
    );
    let dir = crate::rule_profiles::profiles_dir().expect("setup: a config root");

    let messages = outputs(flush_then(dir, writes, limit, Task::done(quit_end())));
    releaser.join().unwrap();
    // The app exits at the quit's end: the late run's report, which comes
    // after it, is not processed.
    let before_end = messages
        .into_iter()
        .take_while(|message| !is_quit_end(message));
    for message in before_end {
        let _ = app.update(message);
    }

    assert!(
        crate::diagnostics::logged_count(&reason) > failed_before,
        "the failure was logged"
    );
    assert!(
        crate::diagnostics::logged_count(&line) > timed_out_before,
        "the timeout was logged"
    );
}

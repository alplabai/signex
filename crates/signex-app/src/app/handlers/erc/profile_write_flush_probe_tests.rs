//! Probes: a profile write that fails while quit or New Project runs the
//! queued writes ("the flush"). Today the flush marks the write as run, the
//! queue's own worker then reports it `Skipped`, and the failure reaches only
//! the log: the edit is lost and nobody is told. These tests assert what the
//! person should get, so they fail on trunk and are ignored.
//!
//! As in `profile_write_queue_tests`, the writes name a profile no library
//! holds, so they fail without touching a file.

use iced::Task;
use signex_erc::Severity;

use crate::app::state::rule_profile_ui::{Dispatch, QueuedWrite, WriteOutcome};
use crate::app::{ErcMsg, FileMsg, Message, Signex};
use crate::persist::run_task::outputs;
use crate::rule_profiles::RuleEdit;

fn app() -> Signex {
    let (app, _) = Signex::new();
    app
}

fn missing_profile(tag: &str) -> String {
    format!("Missing {tag} {}", uuid::Uuid::now_v7())
}

fn cell_edit(name: &str) -> QueuedWrite {
    QueuedWrite::ProfileEdit {
        name: name.into(),
        edit: RuleEdit::PinCell(1, 1, Severity::Off),
    }
}

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// Whether a surface the person sees names the failed write of `name`: the
/// Rule Profiles page's result line, the machine rules' problem (ERC dialog),
/// or the window's notice.
fn shown_to_the_person(app: &Signex, name: &str) -> bool {
    let manager = &app.ui_state.profile_manager;
    let on_the_page = manager
        .status
        .as_ref()
        .is_some_and(|(is_error, text)| *is_error && plain(text).contains(name));
    let in_the_erc_dialog = app
        .ui_state
        .machine_rules_problem
        .as_deref()
        .is_some_and(|why| plain(why).contains(name));
    let in_a_notice = app
        .document_view
        .error_notice
        .as_ref()
        .is_some_and(|notice| plain(&notice.detail_text(&app.ui_state.i18n)).contains(name));
    on_the_page || in_the_erc_dialog || in_a_notice
}

#[test]
#[ignore = "probe: profile write failing during the New Project flush"]
fn a_profile_write_failing_in_the_new_project_flush_is_shown_to_the_person() {
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app();
    let name = missing_profile("new project");
    let running = queue_failing_write(&mut app, &name);
    let flush_line = "[new project] a queued profile change was not saved first";
    let before = crate::diagnostics::logged_count(&name);

    let create = app
        .start_new_project(tmp.path().join("Probe.snxprj"), Default::default())
        .expect("setup: New Project did not start");
    for message in outputs(create) {
        if matches!(message, Message::File(FileMsg::NewProjectWritten { .. })) {
            let _ = app.update(message);
        }
    }
    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.starts_with(flush_line) && e.message.contains(&name)),
        "setup: the write did not fail in the New Project flush"
    );
    assert!(
        crate::diagnostics::logged_count(&name) > before,
        "setup: the flush failure was not logged"
    );
    // The queue's own worker reports afterwards, as it does in the app.
    let dir = crate::rule_profiles::profiles_dir().expect("setup: no test config root");
    let outcome = running.run(&dir);
    assert_eq!(
        outcome,
        Ok(WriteOutcome::Skipped),
        "setup: the write did not run in the New Project flush"
    );
    let _ = app.handle_profile_write_finished(&outcome);

    assert!(
        shown_to_the_person(&app, &name),
        "the failed profile write is shown, not only logged"
    );
    assert_eq!(
        app.ui_state.profile_manager.failed_write,
        Some(name.to_lowercase()),
        "the profile stays marked as not saved, as a failed write outside the flush leaves it"
    );
}

fn quit_end() -> Message {
    Message::File(FileMsg::DocumentSaveWaitFailed("the quit went on".into()))
}

fn is_quit_end(message: &Message) -> bool {
    matches!(message, Message::File(FileMsg::DocumentSaveWaitFailed(text))
        if text == "the quit went on")
}

/// Queue a write of `name` that will fail, and check it is the running one.
fn queue_failing_write(app: &mut Signex, name: &str) -> Dispatch {
    let _worker = app.submit_profile_write(name, cell_edit(name));
    let running = app
        .ui_state
        .profile_writes
        .running()
        .cloned()
        .expect("setup: the write was not queued");
    assert_eq!(
        running.key,
        name.to_lowercase(),
        "setup: another write was queued"
    );
    running
}

/// Run the quit flush (`quit_end` stands for closing the main window) and
/// check the queued write ran in it and failed.
fn quit_with_a_failing_write(app: &mut Signex, name: &str) -> Vec<Message> {
    let running = queue_failing_write(app, name);
    let messages = outputs(app.flush_quit_writes_then(Task::done(quit_end())));
    assert!(
        messages.iter().any(|message| matches!(
            message,
            Message::Erc(ErcMsg::ProfileWritesFlushed(result))
                if result.as_ref().as_ref().is_err_and(|why| why.contains(name))
        )),
        "setup: the write did not fail in the quit flush"
    );
    let dir = crate::rule_profiles::profiles_dir().expect("setup: no test config root");
    assert_eq!(
        running.run(&dir),
        Ok(WriteOutcome::Skipped),
        "setup: the write did not run in the quit flush"
    );
    messages
}

/// The window quit (`close_main_window_now`) runs the flush before it closes
/// the main window, so the window is still there to say what was lost. This
/// asserts only that the person is told by then, not how (holding the quit
/// is one way, see the next probe).
#[test]
#[ignore = "probe: profile write failing during the quit flush"]
fn a_profile_write_failing_in_the_quit_flush_is_told_to_the_person_before_the_app_is_gone() {
    let mut app = app();
    let name = missing_profile("quit told");
    let messages = quit_with_a_failing_write(&mut app, &name);

    // Apply the flush's messages in order, as the runtime delivers them, and
    // look at the screen when the window would close.
    let mut told_at_close = None;
    for message in &messages {
        if is_quit_end(message) {
            told_at_close = Some(shown_to_the_person(&app, &name));
            break;
        }
        if matches!(message, Message::Erc(ErcMsg::ProfileWritesFlushed(_))) {
            let _ = app.update(message.clone());
        }
    }
    let told = told_at_close.unwrap_or_else(|| shown_to_the_person(&app, &name));
    assert!(
        told,
        "the failed profile write is shown before the main window closes"
    );
}

#[test]
#[ignore = "probe: the quit goes on over a failed profile write; holding it (before teardown, not in the flush) is the follow-up to #4197"]
fn a_profile_write_failing_in_the_quit_flush_holds_the_quit() {
    let mut app = app();
    let name = missing_profile("quit hold");
    let messages = quit_with_a_failing_write(&mut app, &name);

    assert!(
        !messages.iter().any(is_quit_end),
        "the quit does not go on to close the window over a profile edit it could not save"
    );
}

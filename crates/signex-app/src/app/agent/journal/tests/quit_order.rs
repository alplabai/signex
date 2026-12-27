//! The quit path keeps the close order (IO grant series S4): every line
//! queued before quit is written before what follows the journal step
//! runs, a line waiting for its project's bind holds the quit until the
//! bind answers and is then written, and a line that is not written is
//! said, never dropped in silence.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::super::Journal;
use super::super::tests_support::{hold_line, loaded, queue_line_for, with_native_ports};
use super::edit;
use crate::app::handlers::menu::export::settle;
use crate::app::{Message, Signex};

fn new_app() -> Signex {
    let _ = crate::diagnostics::init_logging();
    Signex::new().0
}

fn edit_line(command: &str) -> String {
    edit(command, 1).to_line()
}

fn edits_in(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(".signex").join(Journal::Edits.file_name()))
        .map(|text| text.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// A `next` step that, when it runs, notes the edit lines on disk in `dir`.
fn noting_lines(dir: PathBuf, seen: Arc<Mutex<Option<usize>>>) -> iced::Task<Message> {
    iced::Task::perform(async move { edits_in(&dir).len() }, move |count| {
        *seen.lock().expect("lock") = Some(count);
        Message::noop()
    })
}

#[test]
fn every_line_queued_before_quit_is_on_disk_before_the_next_step_runs() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    for n in 0..40 {
        hold_line(
            &mut app,
            dir.path(),
            Journal::Edits,
            edit_line(&format!("l{n}")),
        );
    }
    let seen = Arc::new(Mutex::new(None));

    let quit = app.wait_for_journal_then(noting_lines(dir.path().into(), Arc::clone(&seen)));
    settle(&mut app, quit);

    assert_eq!(*seen.lock().expect("lock"), Some(40));
}

#[test]
fn a_line_waiting_for_its_bind_at_quit_is_written_once_the_bind_answers() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    with_native_ports(&mut app);
    let project = loaded(&mut app, &dir.path().join("binding.snxprj"));
    let bind = app.bind_project_root(project, dir.path());
    let waiting = queue_line_for(&mut app, project, Journal::Edits, edit_line("waited"));
    settle(&mut app, waiting);
    let admission = app.agent.admission_journal.take_for_quit();
    let flush = app.agent.journal.take_for_quit().and(admission);
    let folder = dir.path().to_path_buf();

    // The quit's flush waits on a worker while the bind answers here.
    let quit = std::thread::spawn(move || {
        let failures = flush.run();
        (failures, edits_in(&folder))
    });
    settle(&mut app, bind);
    let (failures, at_quit) = quit.join().expect("the flush ran");

    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(at_quit.len(), 1, "{at_quit:?}");
    assert!(at_quit[0].contains("waited"));
}

#[test]
fn a_line_not_written_is_said_at_quit_with_no_other_line_to_carry_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    with_native_ports(&mut app);
    let file = dir.path().join("unbound.snxprj");
    let _ = loaded(&mut app, &file);
    let subject = app.agent_subject();
    // Held where no task can be returned: its refusal waits to be said.
    app.hold_journal_line(&file, Journal::Admission, edit_line("lost"), subject);
    let needle = dir.path().join(".signex").join("agent-admission.jsonl");
    let needle = needle.display().to_string();
    let before = crate::diagnostics::logged_count(&needle);

    let quit = app.wait_for_journal_then(iced::Task::none());
    settle(&mut app, quit);

    assert_eq!(crate::diagnostics::logged_count(&needle) - before, 1);
}

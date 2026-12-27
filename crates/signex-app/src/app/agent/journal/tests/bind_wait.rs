//! Lines that wait for their project's bind (IO grant series S4): a bind
//! that is refused writes none of them and says each once, releasing the
//! quit's hold; a commit's journal mark taken while they wait counts them;
//! the admission journal's failures are said once per project instance,
//! not per folder.

use std::path::Path;
use std::time::Duration;

use super::super::Journal;
use super::super::tests_support::{loaded, queue_line_for, with_native_ports};
use super::edit;
use crate::app::agent::AgentMsg;
use crate::app::agent::journal::Lane;
use crate::app::handlers::menu::export::settle;
use crate::app::{Message, ProjectId, Signex};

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

#[test]
fn a_line_waiting_for_a_bind_that_is_refused_is_said_once_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("gone");
    std::fs::create_dir(&folder).unwrap();
    let mut app = new_app();
    with_native_ports(&mut app);
    let project = loaded(&mut app, &folder.join("gone.snxprj"));
    let bind = app.bind_project_root(project, &folder);
    let waiting = queue_line_for(&mut app, project, Journal::Edits, edit_line("waits"));
    settle(&mut app, waiting);
    assert!(app.agent.journal_waiting.contains_key(&project), "it waits");
    // The folder goes before the bind runs: the bind is refused.
    std::fs::remove_dir_all(&folder).unwrap();
    let needle = folder.join(".signex").join("agent-edits.jsonl");
    let needle = needle.display().to_string();
    let before = crate::diagnostics::logged_count(&needle);

    settle(&mut app, bind);

    assert_eq!(app.document_state.admission.project_root(project), None);
    assert_eq!(crate::diagnostics::logged_count(&needle) - before, 1);
    assert!(!folder.join(".signex").exists(), "nothing was made");
    assert!(app.agent.journal_waiting.is_empty());
    assert!(
        app.agent.journal.take_for_quit().is_idle(),
        "the quit's hold is released"
    );
}

#[test]
fn a_commit_mark_taken_while_a_line_waits_for_its_bind_waits_for_that_line() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    with_native_ports(&mut app);
    let project = loaded(&mut app, &dir.path().join("binding.snxprj"));
    let bind = app.bind_project_root(project, dir.path());
    let waiting = queue_line_for(&mut app, project, Journal::Edits, edit_line("waited"));
    settle(&mut app, waiting);
    let mark = app.agent.journal.mark(dir.path());
    let folder = dir.path().to_path_buf();

    // The commit worker waits on the mark while the bind answers here.
    let commit = std::thread::spawn(move || {
        let done = mark.wait(Duration::from_secs(20));
        (done, edits_in(&folder))
    });
    settle(&mut app, bind);
    let (done, at_commit) = commit.join().expect("the commit ran");

    assert!(done, "the mark's wait ended in time");
    assert_eq!(at_commit.len(), 1, "{at_commit:?}");
    assert!(at_commit[0].contains("waited"));
}

/// `failure` said by the admission lane of `owner`'s lines in `folder`.
fn admission_failure(app: &mut Signex, folder: &Path, owner: ProjectId, failure: &str) {
    let _ = app.update(Message::Agent(AgentMsg::JournalDrained {
        project: folder.to_path_buf(),
        queue: None,
        owner: Some(owner),
        lane: Lane::Admission,
        failures: vec![failure.to_string()],
        kept: None,
    }));
}

#[test]
fn admission_failures_are_said_once_per_project_instance_not_per_folder() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = new_app();
    let a = loaded(&mut app, &dir.path().join("a.snxprj"));
    let b = loaded(&mut app, &dir.path().join("b.snxprj"));
    let needle = format!("disk full {}", uuid::Uuid::now_v7().simple());
    let before = crate::diagnostics::logged_count(&needle);

    admission_failure(&mut app, dir.path(), a, &needle);
    admission_failure(&mut app, dir.path(), a, &needle);
    admission_failure(&mut app, dir.path(), b, &needle);

    assert_eq!(
        crate::diagnostics::logged_count(&needle) - before,
        2,
        "A's run of failures once, B's own once"
    );
}

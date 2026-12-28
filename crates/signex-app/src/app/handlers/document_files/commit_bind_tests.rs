//! Commits and the bind of their project's folder: a close and the quit wait
//! for a bind that still runs, within the time they give the journal; a
//! commit whose folder is not bound, or whose asker may no longer save, is
//! refused and said, and its file stays. docs/DECISIONS.md, "Commits waiting
//! for a project's folder".

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Task;
use signex_commands::admission::Subject;
use signex_io::ActorId;

use super::git_summary_close_tests::close;
use super::git_summary_tests::{
    edit_line, messages, queue_save, refusals_since, said_since, write_journal,
};
use crate::app::agent::journal::tests_support::{bind, with_native_ports};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::CommitBytes;
use crate::app::{Message, ProjectId, Signex};
use crate::ignore::IgnoreResult as _;
use crate::task_driver::TaskDriver;

/// How long a wait lasts whose bind never answers.
const SHORT: Duration = Duration::from_millis(300);

/// Long enough that a wait which ends by it is a failure, not a slow run.
const LONG: Duration = Duration::from_secs(60);

const UNREACHABLE: &str =
    "the project folder cannot be reached until the project is closed and opened again";

/// A git project on native ports, its commits without a summary, and the
/// bind of its folder, not run yet.
struct Scene {
    app: Signex,
    dir: tempfile::TempDir,
    project: ProjectId,
    bind: Task<Message>,
    before: Option<u64>,
}

fn scene() -> Scene {
    signex_library::git_identity::test_identity::install();
    crate::diagnostics::init_logging().ignore("the logger may already be installed");
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.document_state.projects[0].data.enable_git = true;
    (app.document_state.projects[0].data.agent_journal).summarise_in_commit = false;
    with_native_ports(&mut app);
    let project = app.document_state.projects[0].id;
    let bind = app.bind_project_root(project, dir.path());
    Scene {
        app,
        dir,
        project,
        bind,
        before: crate::diagnostics::newest_entry_id(),
    }
}

/// Write `a.snxsch` and queue its commit, which waits for the bind.
fn save_and_wait(app: &mut Signex, dir: &Path) {
    std::fs::write(dir.join("a.snxsch"), "a").expect("the save");
    queue_save(app, dir, "a.snxsch", "Save A", "a");
    let held = app.drain_pending_git_commits();
    settle(app, held);
    assert_eq!(app.document_state.version_queue.queued().len(), 1);
}

fn is_bound(app: &Signex, project: ProjectId) -> bool {
    (app.document_state.admission.project_root(project)).is_some()
}

#[test]
fn a_close_waits_for_the_bind_and_commits_the_save() {
    let mut s = scene();
    s.app.agent.close_journal_wait = LONG;
    save_and_wait(&mut s.app, s.dir.path());

    let _timer_never_ends = close(&mut s.app, s.project);
    settle(&mut s.app, s.bind);

    assert_eq!(messages(s.dir.path()), ["Save A"]);
    assert!(!is_bound(&s.app, s.project), "the folder is let go");
}

#[test]
fn a_commit_that_waited_at_a_close_says_that_its_summary_is_missing() {
    let mut s = scene();
    s.app.agent.close_journal_wait = LONG;
    (s.app.document_state.projects[0].data.agent_journal).summarise_in_commit = true;
    write_journal(
        s.dir.path(),
        &[edit_line(s.dir.path(), "a.snxsch", "color_net")],
    );
    save_and_wait(&mut s.app, s.dir.path());

    let _timer_never_ends = close(&mut s.app, s.project);
    settle(&mut s.app, s.bind);

    assert_eq!(messages(s.dir.path()), ["Save A"]);
    let left_out = "The commit of a.snxsch was made without the agent edit summary: ";
    assert!(said_since(s.before, left_out));
}

#[test]
fn a_close_whose_bind_never_answers_refuses_the_commit_after_its_wait() {
    let mut s = scene();
    s.app.agent.close_journal_wait = SHORT;
    save_and_wait(&mut s.app, s.dir.path());

    let close = close(&mut s.app, s.project);
    settle(&mut s.app, close);

    assert_eq!(refusals_since(s.before, s.dir.path()), [UNREACHABLE]);
    assert!(s.app.document_state.version_queue.files().next().is_none());
    assert!(s.dir.path().join("a.snxsch").exists(), "the save stands");
}

#[test]
fn a_quit_waits_for_the_bind_and_commits_the_save() {
    let mut s = scene();
    s.app.agent.quit_journal_wait = LONG;
    save_and_wait(&mut s.app, s.dir.path());

    let quit = s.app.wait_for_journal_then(Task::none());
    let (ended, end) = std::sync::mpsc::channel();
    let quit = std::thread::spawn(move || {
        let ran = TaskDriver::new().outputs(quit).map(|_| ());
        ended.send(ran).expect("the test listens");
    });
    assert!(end.recv_timeout(SHORT).is_err(), "it waits for the bind");
    settle(&mut s.app, s.bind);
    let ran = end.recv_timeout(LONG / 2).expect("the answer ends it");

    ran.expect("the quit settled");
    quit.join().expect("the quit ran");
    assert_eq!(messages(s.dir.path()), ["Save A"]);
}

/// Two files saved while the bind runs, and the bind's answer handled: the
/// first commit is taken out to run (the task returned), the second queued.
fn first_of_two_running(s: &mut Scene) -> Task<Message> {
    save_and_wait(&mut s.app, s.dir.path());
    queue_save(&mut s.app, s.dir.path(), "b.snxsch", "Save B", "b");
    let bind = std::mem::replace(&mut s.bind, Task::none());
    let answers = TaskDriver::new().outputs(bind).expect("the bind answers");
    let commits = Task::batch(answers.into_iter().map(|answer| s.app.update(answer)));
    assert_eq!(s.app.document_state.version_queue.queued().len(), 1);
    commits
}

#[test]
fn a_quit_waits_for_every_commit_that_waited_for_the_bind() {
    let mut s = scene();
    s.app.agent.quit_journal_wait = LONG;
    let commits = first_of_two_running(&mut s);

    let quit = s.app.wait_for_journal_then(Task::none());
    let (ended, end) = std::sync::mpsc::channel();
    let quit = std::thread::spawn(move || {
        let ran = TaskDriver::new().outputs(quit).map(|_| ());
        ended.send(ran).expect("the test listens");
    });
    assert!(end.recv_timeout(SHORT).is_err(), "one commit still waits");
    settle(&mut s.app, commits);
    let ran = end.recv_timeout(LONG / 2).expect("the last commit ends it");

    ran.expect("the quit settled");
    quit.join().expect("the quit ran");
    assert_eq!(messages(s.dir.path()), ["Save A", "Save B"]);
}

#[test]
fn a_quit_whose_time_ends_says_the_commits_it_leaves() {
    let mut s = scene();
    s.app.agent.quit_journal_wait = SHORT;
    let _never_ends = first_of_two_running(&mut s);

    let quit = s.app.wait_for_journal_then(Task::none());
    settle(&mut s.app, quit);

    let said = refusals_since(s.before, s.dir.path());
    assert_eq!(said, ["the app quit before its turn came"]);
    let running = format!("a.snxsch in {} may not be", s.dir.path().display());
    assert_eq!(crate::diagnostics::logged_count(&running), 1);
}

/// Two files of a bound project saved and the app quit in one update, as
/// Save All in the Exit prompt does: the quit, and the commits started at the
/// end of that update (the first runs, the second is queued).
fn quit_right_after_two_saves(s: &mut Scene) -> (Task<Message>, Task<Message>) {
    let bind = std::mem::replace(&mut s.bind, Task::none());
    settle(&mut s.app, bind);
    for (file, message, text) in [("a.snxsch", "Save A", "a"), ("b.snxsch", "Save B", "b")] {
        std::fs::write(s.dir.path().join(file), text).expect("the save");
        queue_save(&mut s.app, s.dir.path(), file, message, text);
    }
    let quit = s.app.wait_for_journal_then(Task::none());
    let commits = s.app.drain_pending_git_commits();
    assert_eq!(s.app.document_state.version_queue.queued().len(), 1);
    (quit, commits)
}

#[test]
fn a_quit_right_after_two_saves_waits_for_both_commits() {
    let mut s = scene();
    s.app.agent.quit_journal_wait = LONG;
    let (quit, commits) = quit_right_after_two_saves(&mut s);

    let (ended, end) = std::sync::mpsc::channel();
    let quit = std::thread::spawn(move || {
        let ran = TaskDriver::new().outputs(quit).map(|_| ());
        ended.send(ran).expect("the test listens");
    });
    assert!(end.recv_timeout(SHORT).is_err(), "the commits still run");
    settle(&mut s.app, commits);
    let ran = end.recv_timeout(LONG / 2).expect("the last commit ends it");

    ran.expect("the quit settled");
    quit.join().expect("the quit ran");
    assert_eq!(messages(s.dir.path()), ["Save A", "Save B"]);
}

#[test]
fn a_quit_right_after_two_saves_names_the_commits_its_time_leaves() {
    let mut s = scene();
    s.app.agent.quit_journal_wait = SHORT;
    let (quit, _never_ends) = quit_right_after_two_saves(&mut s);

    settle(&mut s.app, quit);

    let root = s.dir.path().display();
    let queued = format!("b.snxsch in {root} was not committed: the app quit before its turn came");
    let running = format!("a.snxsch in {root} may not be committed: the app quit while");
    assert_eq!(crate::diagnostics::logged_count(&queued), 1);
    assert_eq!(crate::diagnostics::logged_count(&running), 1);
}

#[test]
fn a_quit_whose_bind_never_answers_refuses_the_commit_after_its_wait() {
    let mut s = scene();
    s.app.agent.quit_journal_wait = SHORT;
    save_and_wait(&mut s.app, s.dir.path());
    let started = Instant::now();

    let quit = s.app.wait_for_journal_then(Task::none());
    settle(&mut s.app, quit);

    assert!(started.elapsed() >= SHORT, "it waited");
    assert_eq!(refusals_since(s.before, s.dir.path()), [UNREACHABLE]);
    assert!(s.dir.path().join("a.snxsch").exists(), "the save stands");
}

#[test]
fn a_commit_whose_asker_may_not_save_any_more_is_refused_and_the_next_one_made() {
    let mut s = scene();
    settle(&mut s.app, s.bind);
    let file = s.dir.path().join("a.snxsch");
    std::fs::write(&file, "a").expect("the save");
    let stranger = ActorId::opaque("not-a-member").expect("an id");
    let content = CommitBytes {
        bytes: Arc::new(b"a".to_vec()),
        sequence: 1,
        asked_by: Some(Subject::agent(stranger)),
    };
    s.app.commit_bytes_to_project_git(&file, "Save A", content);
    queue_save(&mut s.app, s.dir.path(), "b.snxsch", "Save B", "b");

    let commits = s.app.drain_pending_git_commits();
    settle(&mut s.app, commits);

    let said = refusals_since(s.before, s.dir.path());
    assert_eq!(said.len(), 1, "{said:?}");
    assert_ne!(said[0], UNREACHABLE, "it says what was refused");
    assert_eq!(messages(s.dir.path()), ["Save B"]);
    assert!(file.exists(), "the save stands");
}

/// The project is opened again while a commit from before its close runs:
/// the end of that commit lets go of the old bind alone.
#[test]
fn a_project_opened_again_while_its_last_commit_runs_stays_bound() {
    let mut s = scene();
    settle(&mut s.app, s.bind);
    let mut reopened = s.app.document_state.projects[0].clone();
    queue_save(&mut s.app, s.dir.path(), "a.snxsch", "Save A", "a");
    let running = s.app.drain_pending_git_commits();
    let close = close(&mut s.app, s.project);

    reopened.id = s.app.document_state.mint_project_id();
    let id = reopened.id;
    s.app.document_state.projects.push(reopened);
    bind(&mut s.app, id, s.dir.path());
    settle(&mut s.app, Task::batch([close, running]));
    queue_save(&mut s.app, s.dir.path(), "a.snxsch", "Save again", "2");
    let commits = s.app.drain_pending_git_commits();
    settle(&mut s.app, commits);

    assert!(!is_bound(&s.app, s.project), "the old bind is let go");
    assert!(is_bound(&s.app, id));
    assert_eq!(messages(s.dir.path()), ["Save A", "Save again"]);
}

//! S5a: the commit summary reads the edit journal through the
//! `JournalReader` port, at the project's own bind; a project's close
//! reads once for the commits still waiting, before its release. Real
//! repositories and the native adapters, with a reader that counts its
//! reads and can drop or keep its answer.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use iced::Task;
use signex_io::{EffectScope, JournalRead, JournalReadOutcome, JournalReader, Reply};
use signex_io_native::{
    NativeArtifactSink, NativeDocumentStore, NativeJournalReader, NativeJournalSink, NativeRoots,
    ScopedFs,
};

use super::git_summary_tests::{edit_line, messages, queue_save, said_since, write_journal};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::core::ports::effect::PortSet;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, ProjectId, Signex};
use crate::ignore::IgnoreResult as _;

/// What the reader does with a read.
#[derive(Clone, Copy)]
enum Answers {
    /// The native reader's answer.
    Native,
    /// Drops its reply unanswered.
    Drops,
    /// Never returns until the test ends.
    Never,
}

struct Watched {
    inner: NativeJournalReader,
    answers: Answers,
    reads: Arc<AtomicUsize>,
    let_go: Arc<AtomicBool>,
}

impl JournalReader for Watched {
    fn read(&self, scope: &EffectScope, read: JournalRead, reply: Reply<JournalReadOutcome>) {
        self.reads.fetch_add(1, Ordering::SeqCst);
        match self.answers {
            Answers::Native => self.inner.read(scope, read, reply),
            Answers::Drops => drop(reply),
            Answers::Never => {
                while !self.let_go.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(10));
                }
                drop(reply);
            }
        }
    }
}

/// A git project in a folder of its own, summary on, on native ports whose
/// reader is watched.
struct Scene {
    app: Signex,
    dir: tempfile::TempDir,
    project: ProjectId,
    reads: Arc<AtomicUsize>,
    let_go: Arc<AtomicBool>,
}

impl Drop for Scene {
    fn drop(&mut self) {
        self.let_go.store(true, Ordering::SeqCst);
    }
}

/// The scene, its project not bound yet.
fn unbound_scene(answers: Answers) -> Scene {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.document_state.projects[0].data.enable_git = true;
    (app.document_state.projects[0].data.agent_journal).summarise_in_commit = true;
    let (reads, let_go) = (Arc::default(), Arc::<AtomicBool>::default());
    let held = Arc::new(ScopedFs::default());
    let reader = Watched {
        inner: NativeJournalReader::new(Arc::clone(&held)),
        answers,
        reads: Arc::clone(&reads),
        let_go: Arc::clone(&let_go),
    };
    let ports = PortSet::default()
        .with_document_store(Box::new(NativeDocumentStore::new(Arc::clone(&held))))
        .with_artifact_sink(Box::new(NativeArtifactSink::new(Arc::clone(&held))))
        .with_journal_sink(Box::new(NativeJournalSink::new(Arc::clone(&held))))
        .with_journal_reader(Box::new(reader))
        .with_store_roots(Box::new(NativeRoots::new(held)));
    app.configure_ports(ports).expect("every required port");
    let project = app.document_state.projects[0].id;
    Scene {
        app,
        dir,
        project,
        reads,
        let_go,
    }
}

fn scene(answers: Answers) -> Scene {
    let mut scene = unbound_scene(answers);
    bound_project(&mut scene.app, scene.dir.path());
    scene
}

/// Close the project as Close Project does: out of the list, then its
/// release, which flushes and reads first.
pub(super) fn close(app: &mut Signex, project: ProjectId) -> Task<Message> {
    app.document_state
        .projects
        .retain(|open| open.id != project);
    app.release_project_root(project).expect("a bound root")
}

fn logging() -> Option<u64> {
    crate::diagnostics::init_logging().ignore("the logger may already be installed");
    crate::diagnostics::newest_entry_id()
}

#[test]
fn a_save_all_then_close_lists_each_commits_edits_from_one_read_at_the_close() {
    let mut s = scene(Answers::Native);
    let d = s.dir.path().to_path_buf();
    write_journal(
        &d,
        &[
            edit_line(&d, "a.snxsch", "color_net"),
            edit_line(&d, "b.snxsch", "apply_edits"),
        ],
    );
    queue_save(&mut s.app, &d, "a.snxsch", "Save A", "a");
    queue_save(&mut s.app, &d, "b.snxsch", "Save B", "b");

    let close = close(&mut s.app, s.project);
    let commits = s.app.drain_pending_git_commits();
    settle(&mut s.app, Task::batch([close, commits]));

    let commits = messages(&d);
    assert_eq!(commits.len(), 2, "{commits:?}");
    assert!(commits[0].contains("command=color_net"), "{commits:?}");
    assert!(commits[1].contains("command=apply_edits"), "{commits:?}");
    assert_eq!(s.reads.load(Ordering::SeqCst), 1, "one read, at the close");
    assert!(
        s.app
            .document_state
            .admission
            .project_root(s.project)
            .is_none()
    );
}

#[test]
fn a_close_while_a_commit_runs_keeps_its_summary() {
    let mut s = scene(Answers::Native);
    let d = s.dir.path().to_path_buf();
    write_journal(&d, &[edit_line(&d, "a.snxsch", "color_net")]);
    queue_save(&mut s.app, &d, "a.snxsch", "Save A", "a");
    let commit = s.app.drain_pending_git_commits();
    // Another update's drain while the commit runs keeps its read.
    let nothing_queued = s.app.drain_pending_git_commits();

    // The close's flush, read and release run before the commit's read.
    let close = close(&mut s.app, s.project);
    settle(&mut s.app, Task::batch([nothing_queued, close, commit]));

    let commits = messages(&d);
    assert!(commits[0].contains("command=color_net"), "{commits:?}");
}

#[test]
fn a_closing_read_that_never_returns_holds_neither_the_release_nor_the_commit() {
    let mut s = scene(Answers::Never);
    s.app.agent.close_journal_wait = Duration::from_millis(300);
    let d = s.dir.path().to_path_buf();
    write_journal(&d, &[edit_line(&d, "a.snxsch", "color_net")]);
    queue_save(&mut s.app, &d, "a.snxsch", "Save A", "a");
    let before = logging();

    let started = Instant::now();
    let close = close(&mut s.app, s.project);
    let commits = s.app.drain_pending_git_commits();
    settle(&mut s.app, Task::batch([close, commits]));

    assert!(started.elapsed() < Duration::from_secs(5), "bounded");
    assert_eq!(messages(&d), ["Save A"]);
    assert!(said_since(before, "did not finish"), "the warning says why");
    assert!(
        s.app
            .document_state
            .admission
            .project_root(s.project)
            .is_none()
    );
}

/// The project's folder moved and no rebind was issued: the recorded bind
/// is the old folder's, which is never read.
#[test]
fn a_rebind_never_issued_gives_the_plain_message_without_reading_the_old_folder() {
    let mut s = scene(Answers::Native);
    let old = s.dir.path().to_path_buf();
    write_journal(&old, &[edit_line(&old, "a.snxsch", "color_net")]);
    let moved = tempfile::tempdir().unwrap();
    let new = moved.path().to_path_buf();
    write_journal(&new, &[edit_line(&new, "a.snxsch", "color_net")]);
    let open = &mut s.app.document_state.projects[0];
    open.data.dir = new.display().to_string();
    open.path = new.join("ProjectA.snxprj");
    let before = logging();

    queue_save(&mut s.app, &new, "a.snxsch", "Save A", "a");
    assert!(s.app.agent.journal_binds_running.is_empty());
    let commits = s.app.drain_pending_git_commits();
    settle(&mut s.app, commits);

    assert_eq!(messages(&new), ["Save A"]);
    assert!(said_since(before, "cannot be reached"));
    assert_eq!(
        s.reads.load(Ordering::SeqCst),
        0,
        "the old folder is not read"
    );
}

/// A refused rebind releases the old bind: its close finds the recorded
/// root is not the folder's, fills the read with the refusal and reads
/// nothing; the commit does not wait.
#[test]
fn a_refused_rebind_gives_the_plain_message_without_reading_the_old_folder() {
    let mut s = scene(Answers::Native);
    let old = s.dir.path().to_path_buf();
    write_journal(&old, &[edit_line(&old, "a.snxsch", "color_net")]);
    let moved = tempfile::tempdir().unwrap();
    let new = moved.path().to_path_buf();
    let open = &mut s.app.document_state.projects[0];
    open.data.dir = new.display().to_string();
    open.path = new.join("ProjectA.snxprj");
    queue_save(&mut s.app, &new, "a.snxsch", "Save A", "a");
    let before = logging();

    let release = s.app.release_project_root(s.project).expect("a bound root");
    let commits = s.app.drain_pending_git_commits();
    settle(&mut s.app, Task::batch([release, commits]));

    assert_eq!(messages(&new), ["Save A"]);
    assert!(said_since(before, "cannot be reached"));
    assert_eq!(
        s.reads.load(Ordering::SeqCst),
        0,
        "the old folder is not read"
    );
}

#[test]
fn a_bind_that_runs_holds_the_repositorys_commits_in_order_until_it_answers() {
    let mut s = unbound_scene(Answers::Native);
    let d = s.dir.path().to_path_buf();
    write_journal(
        &d,
        &[
            edit_line(&d, "a.snxsch", "color_net"),
            edit_line(&d, "b.snxsch", "apply_edits"),
        ],
    );
    let bind = s.app.bind_project_root(s.project, &d);
    queue_save(&mut s.app, &d, "a.snxsch", "Save A", "a");
    queue_save(&mut s.app, &d, "b.snxsch", "Save B", "b");

    let held = s.app.drain_pending_git_commits();
    assert_eq!(
        s.app.document_state.pending_git_commits.len(),
        2,
        "both wait"
    );
    assert!(
        s.app.document_state.active_git_repos.is_empty(),
        "none started"
    );
    settle(&mut s.app, Task::batch([held, bind]));

    let commits = messages(&d);
    assert_eq!(commits.len(), 2, "{commits:?}");
    assert!(commits[0].starts_with("Save A\n\n") && commits[0].contains("color_net"));
    assert!(commits[1].starts_with("Save B\n\n") && commits[1].contains("apply_edits"));
}

/// The addendum's quit rule: at quit nothing is held; a commit waiting for
/// its summary's read is made with the plain message, and that is said.
#[test]
fn a_commit_held_at_quit_is_made_with_the_plain_message_and_said() {
    let mut s = unbound_scene(Answers::Native);
    let d = s.dir.path().to_path_buf();
    write_journal(&d, &[edit_line(&d, "a.snxsch", "color_net")]);
    let _bind_never_answers = s.app.bind_project_root(s.project, &d);
    queue_save(&mut s.app, &d, "a.snxsch", "Save A", "a");
    let held = s.app.drain_pending_git_commits();
    assert_eq!(s.app.document_state.pending_git_commits.len(), 1, "held");
    let before = logging();

    let _quit = s.app.wait_for_journal_then(Task::none());
    let commits = s.app.drain_pending_git_commits();
    settle(&mut s.app, Task::batch([held, commits]));

    assert_eq!(messages(&d), ["Save A"]);
    assert!(said_since(before, "quit"), "the warning says the app quit");
}

#[test]
fn a_reader_that_drops_its_reply_gives_the_plain_message_and_says_why() {
    let mut s = scene(Answers::Drops);
    let d = s.dir.path().to_path_buf();
    write_journal(&d, &[edit_line(&d, "a.snxsch", "color_net")]);
    let before = logging();

    queue_save(&mut s.app, &d, "a.snxsch", "Save A", "a");
    let commits = s.app.drain_pending_git_commits();
    settle(&mut s.app, commits);

    assert_eq!(messages(&d), ["Save A"]);
    assert!(said_since(before, "dropped the read"));
}

#[test]
fn with_no_bind_the_summary_is_left_out_and_said_only_with_the_option_on() {
    for on in [true, false] {
        let mut s = unbound_scene(Answers::Native);
        (s.app.document_state.projects[0].data.agent_journal).summarise_in_commit = on;
        let d = s.dir.path().to_path_buf();
        write_journal(&d, &[edit_line(&d, "a.snxsch", "color_net")]);
        let before = logging();

        queue_save(&mut s.app, &d, "a.snxsch", "Save A", "a");
        let commits = s.app.drain_pending_git_commits();
        settle(&mut s.app, commits);

        assert_eq!(messages(&d), ["Save A"]);
        assert_eq!(said_since(before, "cannot be reached"), on, "on: {on}");
        assert_eq!(s.reads.load(Ordering::SeqCst), 0);
    }
}

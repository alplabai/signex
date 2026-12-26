//! What the project's history holds after saves, read back from real
//! repositories of a bound project, whatever route the commits take. A
//! restore behind a queued save is in `commit_bytes_tests.rs`; a commit asked
//! for during a folder rename is in `project_rename_inflight_tests.rs`.

use iced::Task;

use super::commit_bytes_tests::log_of;
use super::git_summary_close_tests::close;
use super::git_summary_tests::{messages, queue_save};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{ProjectId, Signex};

/// A git project whose folder is bound, its commits without a summary.
struct Scene {
    app: Signex,
    dir: tempfile::TempDir,
    project: ProjectId,
}

fn scene() -> Scene {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.document_state.projects[0].data.enable_git = true;
    (app.document_state.projects[0].data.agent_journal).summarise_in_commit = false;
    let (_, project) = bound_project(&mut app, dir.path());
    Scene { app, dir, project }
}

impl Scene {
    fn save(&mut self, file: &str, message: &str, text: &str) {
        queue_save(&mut self.app, self.dir.path(), file, message, text);
    }

    fn is_bound(&self) -> bool {
        let admission = &self.app.document_state.admission;
        admission.project_root(self.project).is_some()
    }
}

#[test]
fn rapid_saves_are_committed_in_the_order_they_were_made() {
    let mut s = scene();
    s.save("a.snxsch", "Save A", "a");
    s.save("b.snxsch", "Save B", "b");
    s.save("c.snxsch", "Save C", "c");

    let commits = s.app.drain_pending_git_commits();
    settle(&mut s.app, commits);

    assert_eq!(messages(s.dir.path()), ["Save A", "Save B", "Save C"]);
}

#[test]
fn a_save_behind_a_running_commit_gets_a_commit_of_its_own() {
    let mut s = scene();
    s.save("a.snxsch", "Save one", "one");
    let running = s.app.drain_pending_git_commits();
    s.save("a.snxsch", "Save two", "two");
    let waits = s.app.drain_pending_git_commits();

    settle(&mut s.app, Task::batch([waits, running]));

    assert_eq!(
        log_of(s.dir.path(), "a.snxsch"),
        [
            ("Save two".to_owned(), b"two".to_vec()),
            ("Save one".to_owned(), b"one".to_vec()),
        ]
    );
}

#[test]
fn a_save_all_then_close_project_is_committed_with_the_saved_bytes() {
    let mut s = scene();
    s.save("a.snxsch", "Save A", "a");
    s.save("b.snxsch", "Save B", "b");

    let close = close(&mut s.app, s.project);
    let commits = s.app.drain_pending_git_commits();
    settle(&mut s.app, Task::batch([close, commits]));

    assert_eq!(messages(s.dir.path()), ["Save A", "Save B"]);
    assert_eq!(log_of(s.dir.path(), "a.snxsch")[0].1, b"a");
    assert!(!s.is_bound(), "the closed project's folder is let go");
}

#[test]
fn a_save_queued_behind_a_running_commit_is_committed_after_its_project_closed() {
    let mut s = scene();
    s.save("a.snxsch", "Save one", "one");
    let running = s.app.drain_pending_git_commits();
    s.save("a.snxsch", "Save two", "two");

    let close = close(&mut s.app, s.project);
    settle(&mut s.app, Task::batch([close, running]));

    assert_eq!(messages(s.dir.path()), ["Save one", "Save two"]);
    assert_eq!(log_of(s.dir.path(), "a.snxsch")[0].1, b"two");
    assert!(!s.is_bound(), "the closed project's folder is let go");
}

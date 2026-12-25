//! One test per rule of the queue.

use signex_commands::admission::{RootRole, ScopeRefusal, Subject};
use signex_io::ActorId;

use super::*;

const P: ProjectId = ProjectId::test_id(1);
const Q: ProjectId = ProjectId::test_id(2);

fn commit_in(project: ProjectId, root: &str, path: &str, message: &str) -> QueuedCommit {
    QueuedCommit {
        project,
        file: RepoFile {
            root: root.into(),
            path: path.into(),
        },
        removed: None,
        message: message.to_owned(),
        content: Some(Arc::new(message.as_bytes().to_vec())),
        with_summary: false,
        asked_by: None,
        admitted_at_close: None,
    }
}

fn commit(path: &str, message: &str) -> QueuedCommit {
    commit_in(P, "/p", path, message)
}

/// A commit that reads the working file.
fn unbound(path: &str, message: &str) -> QueuedCommit {
    QueuedCommit {
        content: None,
        ..commit(path, message)
    }
}

fn save(queue: &mut VersionQueue, commit: QueuedCommit, sequence: u64) {
    let enqueued = queue.enqueue(commit, sequence, OnMerge::Relabel);
    assert_eq!(enqueued, Enqueued::Waits);
}

/// The messages of the commits whose turn it is, all ready.
fn started(queue: &mut VersionQueue) -> Vec<String> {
    let started = queue.start(|_| Some(()));
    started.into_iter().map(|(c, ())| c.message).collect()
}

fn queued(queue: &VersionQueue) -> Vec<&str> {
    let messages = queue.queued().iter().map(|c| c.message.as_str());
    messages.collect()
}

fn agent() -> Subject {
    Subject::agent(ActorId::default_local())
}

fn not_bound() -> NotAdmitted {
    NotAdmitted::Scope(ScopeRefusal::RootNotBound(RootRole::Project))
}

#[test]
fn a_repository_runs_one_commit_at_a_time_in_order() {
    let mut queue = VersionQueue::default();
    save(&mut queue, commit("a", "A"), 1);
    save(&mut queue, commit("b", "B"), 1);

    assert_eq!(started(&mut queue), ["A"]);
    assert!(started(&mut queue).is_empty(), "one is running");
    queue.finish(Path::new("/p"));
    assert_eq!(started(&mut queue), ["B"]);
}

#[test]
fn repositories_do_not_wait_for_each_other() {
    let mut queue = VersionQueue::default();
    save(&mut queue, commit("a", "A"), 1);
    save(&mut queue, commit_in(Q, "/q", "a", "Q"), 1);

    assert_eq!(started(&mut queue), ["A", "Q"]);
}

#[test]
fn a_commit_that_must_wait_holds_the_later_ones_of_its_repository_only() {
    let mut queue = VersionQueue::default();
    save(&mut queue, commit("a", "A"), 1);
    save(&mut queue, commit("b", "B"), 1);
    save(&mut queue, commit_in(Q, "/q", "a", "Q"), 1);

    let ready = queue.start(|commit| (commit.message != "A").then_some(()));

    assert_eq!(ready.len(), 1);
    assert_eq!(ready[0].0.message, "Q");
    assert_eq!(queued(&queue), ["A", "B"], "in order");
    assert_eq!(started(&mut queue), ["A"]);
}

#[test]
fn a_newer_save_takes_the_place_of_the_queued_one_with_its_asker() {
    let mut queue = VersionQueue::default();
    save(&mut queue, commit("a", "first"), 1);
    let second = QueuedCommit {
        with_summary: true,
        asked_by: Some(agent()),
        ..commit("a", "second")
    };
    save(&mut queue, second, 2);

    let [only] = queue.queued() else {
        panic!("one commit: {:?}", queue.queued());
    };
    assert_eq!(only.message, "second");
    assert_eq!(only.content.as_deref(), Some(&b"second".to_vec()));
    assert!(only.with_summary);
    assert_eq!(only.asked_by, Some(agent()));
}

#[test]
fn a_save_never_changes_a_running_commit_and_gets_its_own() {
    let mut queue = VersionQueue::default();
    save(&mut queue, commit("a", "first"), 1);
    assert_eq!(started(&mut queue), ["first"]);

    save(&mut queue, commit("a", "second"), 2);

    assert_eq!(queued(&queue), ["second"]);
    assert_eq!(queue.files_committing(|_| true), 1, "one file");
    queue.finish(Path::new("/p"));
    assert_eq!(started(&mut queue), ["second"]);
}

#[test]
fn an_older_save_is_dropped_whether_the_newer_one_waits_or_ended() {
    let mut queue = VersionQueue::default();
    save(&mut queue, commit("a", "new"), 5);
    let older = queue.enqueue(commit("a", "old"), 3, OnMerge::Relabel);
    assert_eq!(older, Enqueued::Outdated);
    assert_eq!(queued(&queue), ["new"]);

    started(&mut queue);
    queue.finish(Path::new("/p"));
    let older = queue.enqueue(commit("a", "old"), 4, OnMerge::Relabel);
    assert_eq!(older, Enqueued::Outdated);
    assert!(queue.queued().is_empty());
}

#[test]
fn a_restore_queues_behind_a_save_that_carries_its_bytes() {
    let mut queue = VersionQueue::default();
    save(&mut queue, commit("a", "Save"), 1);
    save(&mut queue, commit("a", "Restore"), 0);
    assert_eq!(queued(&queue), ["Save", "Restore"]);

    save(&mut queue, commit("a", "Save again"), 2);
    assert_eq!(queued(&queue), ["Save", "Save again"], "the newest merges");
}

#[test]
fn a_restore_merges_into_a_commit_that_only_reads_the_file() {
    let mut queue = VersionQueue::default();
    save(&mut queue, unbound("a", "Save"), 0);
    save(&mut queue, commit("a", "Restore"), 0);
    assert_eq!(queued(&queue), ["Restore"]);
}

#[test]
fn a_write_that_keeps_the_message_still_brings_its_bytes_and_asker() {
    let mut queue = VersionQueue::default();
    save(&mut queue, commit("a", "Restore"), 0);
    let newer = QueuedCommit {
        asked_by: Some(agent()),
        ..unbound("a", "Save")
    };
    let enqueued = queue.enqueue(newer, 0, OnMerge::KeepMessage);
    assert_eq!(enqueued, Enqueued::Waits);

    let [only] = queue.queued() else {
        panic!("one commit: {:?}", queue.queued());
    };
    assert_eq!(only.message, "Restore");
    assert!(only.content.is_none(), "the newer write is read from disk");
    assert_eq!(only.asked_by, Some(agent()));
}

#[test]
fn a_rename_that_absorbs_a_save_still_removes_the_old_name_and_reads_the_file() {
    let mut queue = VersionQueue::default();
    let rename = QueuedCommit {
        removed: Some("old".into()),
        ..unbound("a", "Rename")
    };
    save(&mut queue, rename, 0);
    save(&mut queue, commit("a", "Save"), 1);

    let [only] = queue.queued() else {
        panic!("one commit: {:?}", queue.queued());
    };
    assert_eq!(only.removed.as_deref(), Some(Path::new("old")));
    assert!(only.reads_working_file());
}

#[test]
fn a_file_is_read_from_disk_until_its_last_such_commit_ended() {
    let mut queue = VersionQueue::default();
    save(&mut queue, unbound("a", "Save"), 0);
    save(&mut queue, commit("b", "B"), 1);
    let reads = |queue: &VersionQueue| queue.files_read_from_disk().count();
    assert_eq!(reads(&queue), 1, "only the one without bytes");

    started(&mut queue);
    assert_eq!(reads(&queue), 1, "running");
    queue.finish(Path::new("/p"));
    assert_eq!(reads(&queue), 0);
}

#[test]
fn files_are_counted_once_and_by_repository() {
    let mut queue = VersionQueue::default();
    save(&mut queue, commit("a", "Save"), 1);
    save(&mut queue, commit("a", "Restore"), 0);
    save(&mut queue, commit_in(Q, "/q", "a", "Q"), 1);

    assert_eq!(queue.files_committing(|_| true), 2);
    assert_eq!(queue.files_committing(|root| root == Path::new("/p")), 1);
}

#[test]
fn a_projects_deferred_commits_come_out_once_in_order_with_their_askers() {
    let deferred = |project, message: &str| DeferredCommit {
        project,
        file: "/p/a".into(),
        removed: None,
        message: message.to_owned(),
        on_merge: OnMerge::Relabel,
        may_summarise: true,
        asked_by: Some(agent()),
    };
    let mut queue = VersionQueue::default();
    queue.defer(deferred(P, "first"));
    queue.defer(deferred(Q, "other"));
    queue.defer(deferred(P, "second"));

    let taken = queue.take_deferred(P);

    let messages: Vec<_> = taken.iter().map(|c| c.message.as_str()).collect();
    assert_eq!(messages, ["first", "second"]);
    assert!(taken.iter().all(|c| c.asked_by == Some(agent())));
    assert!(!queue.has_deferred(P));
    assert!(queue.has_deferred(Q));
}

#[test]
fn a_closing_project_has_its_queued_commits_admitted_for_their_askers() {
    let mut queue = VersionQueue::default();
    let asked = QueuedCommit {
        asked_by: Some(agent()),
        ..commit("a", "A")
    };
    save(&mut queue, asked, 1);
    save(&mut queue, commit("b", "B"), 1);
    save(&mut queue, commit_in(Q, "/q", "a", "Q"), 1);

    let mut askers = Vec::new();
    queue.admit_closing(P, |commit| {
        askers.push(commit.asked_by.clone());
        Err(not_bound())
    });

    assert_eq!(askers, [Some(agent()), None]);
    let answered = queue.queued().iter().map(|c| c.admitted_at_close.is_some());
    assert_eq!(answered.collect::<Vec<_>>(), [true, true, false]);
}

/// The project opened again while its last commits were queued: the new
/// write is admitted at its own turn, not under the old close's answer.
#[test]
fn a_save_after_a_reopen_drops_the_answer_of_the_close() {
    let mut queue = VersionQueue::default();
    save(&mut queue, commit("a", "before"), 1);
    queue.admit_closing(P, |_| Err(not_bound()));

    save(&mut queue, commit_in(Q, "/p", "a", "after"), 2);

    assert!(queue.queued()[0].admitted_at_close.is_none());
    assert!(!queue.has_commits_of(P), "nothing holds the old release");
    assert!(queue.has_commits_of(Q));
}

#[test]
fn a_project_has_commits_until_the_running_one_ended() {
    let mut queue = VersionQueue::default();
    save(&mut queue, commit("a", "A"), 1);
    assert!(queue.has_commits_of(P));
    started(&mut queue);
    assert!(queue.has_commits_of(P));
    queue.finish(Path::new("/p"));
    assert!(!queue.has_commits_of(P));
}

#[test]
fn a_refused_folder_is_news_once_until_it_is_forgotten() {
    let mut queue = VersionQueue::default();
    let root = Path::new("/p");
    assert!(queue.pause(root));
    assert!(!queue.pause(root));
    assert!(queue.is_paused(root));
    queue.forget_pause(root);
    assert!(queue.pause(root));
}

//! `NativeVersionHistory`: a document of a bound project at one commit; it
//! writes nothing, reaches nothing outside the root, and names a revision
//! it does not have.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use git2::{IndexAddOption, Repository, Signature};
use signex_io::{EffectScope, Failure, Reply, StoreKey};
use signex_vcs::{
    LastRecordedOutcome, VersionFailure, VersionHistory, VersionRead, VersionReadOutcome,
};

use crate::tests::{key_in, root_key, scope_at};
use crate::{NativeVersionHistory, ScopedFs};

/// A bound project folder whose one commit holds `sheets/a.snxsch` as `old`;
/// the working file holds `new`.
struct Project {
    dir: tempfile::TempDir,
    history: NativeVersionHistory,
    scope: EffectScope,
    commit: String,
}

fn commit_all(dir: &Path) -> String {
    let repository = Repository::init(dir).expect("a repository");
    let mut index = repository.index().expect("an index");
    index
        .add_all(["*"], IndexAddOption::DEFAULT, None)
        .expect("staged");
    let tree = index.write_tree().expect("a tree");
    let tree = repository.find_tree(tree).expect("the tree");
    let who = Signature::now("Test", "test@example.invalid").expect("a signature");
    repository
        .commit(Some("HEAD"), &who, &who, "first", &tree, &[])
        .expect("a commit")
        .to_string()
}

fn project() -> Project {
    let dir = tempfile::tempdir().expect("a folder");
    let sheet = dir.path().join("sheets").join("a.snxsch");
    std::fs::create_dir(dir.path().join("sheets")).expect("sheets");
    std::fs::write(&sheet, "old").expect("the old version");
    let commit = commit_all(dir.path());
    std::fs::write(&sheet, "new").expect("the working file");

    let fs = Arc::new(ScopedFs::default());
    let epoch = fs.bind(root_key(dir.path())).expect("bound");
    let scope = scope_at(dir.path(), epoch).held_by(root_key(dir.path()), epoch);
    Project {
        history: NativeVersionHistory::new(fs),
        dir,
        scope,
        commit,
    }
}

impl Project {
    fn sheet(&self) -> StoreKey {
        key_in(self.dir.path(), &["sheets", "a.snxsch"])
    }

    fn read(&self, document: StoreKey, revision: &str) -> VersionReadOutcome {
        self.read_by(
            document,
            revision,
            Instant::now() + Duration::from_secs(600),
        )
    }

    fn read_by(&self, document: StoreKey, revision: &str, deadline: Instant) -> VersionReadOutcome {
        let answer = Arc::new(Mutex::new(None));
        let kept = Arc::clone(&answer);
        let read = VersionRead {
            document,
            revision: revision.to_owned(),
            deadline,
        };
        self.history.read(
            &self.scope,
            read,
            Reply::new(move |done| *kept.lock().expect("lock") = Some(done)),
        );
        let done = answer.lock().expect("lock").take();
        done.expect("answered inline").expect("not lost")
    }
}

#[test]
fn a_version_is_read_and_the_working_file_is_left_alone() {
    let project = project();

    let read = project.read(project.sheet(), &project.commit);

    assert_eq!(read, Ok(b"old".to_vec()));
    let sheet = project.dir.path().join("sheets").join("a.snxsch");
    assert_eq!(std::fs::read(sheet).expect("the working file"), b"new");
}

#[test]
fn a_revision_the_history_does_not_hold_is_unknown() {
    let project = project();
    for revision in ["1234567890123456789012345678901234567890", "not a commit"] {
        let read = project.read(project.sheet(), revision);
        assert!(
            matches!(read, Err(VersionFailure::UnknownRevision(_))),
            "{revision}: {read:?}"
        );
    }
}

#[test]
fn a_document_the_revision_does_not_hold_is_said_so() {
    let project = project();
    for names in [&["b.snxsch"][..], &["sheets"][..]] {
        let read = project.read(key_in(project.dir.path(), names), &project.commit);
        assert_eq!(read, Err(VersionFailure::NotInRevision), "{names:?}");
    }
}

#[test]
fn a_document_outside_the_bound_root_is_refused() {
    let project = project();
    let other = tempfile::tempdir().expect("another folder");
    std::fs::write(other.path().join("a.snxsch"), "theirs").expect("their file");
    let theirs = commit_all(other.path());

    let read = project.read(key_in(other.path(), &["a.snxsch"]), &theirs);

    assert_eq!(read, Err(Failure::RefusedReference.into()));
}

#[cfg(unix)]
#[test]
fn a_document_a_link_leads_out_of_the_root_is_refused() {
    let project = project();
    let other = tempfile::tempdir().expect("another folder");
    let sheets = project.dir.path().join("sheets");
    std::fs::remove_dir_all(&sheets).expect("removed");
    std::os::unix::fs::symlink(other.path(), &sheets).expect("a link");

    let read = project.read(project.sheet(), &project.commit);

    assert_eq!(read, Err(Failure::RefusedReference.into()));
}

/// A read starts no repository in a project that has none.
#[test]
fn a_project_without_a_repository_has_no_history() {
    let project = project();
    let git = project.dir.path().join(".git");
    std::fs::remove_dir_all(&git).expect("removed");

    let read = project.read(project.sheet(), &project.commit);

    assert!(
        matches!(read, Err(VersionFailure::NoHistory(_))),
        "{read:?}"
    );
    assert!(!git.exists(), "nothing was created");
}

impl Project {
    fn last_recorded(&self, document: StoreKey) -> LastRecordedOutcome {
        let answer = Arc::new(Mutex::new(None));
        let kept = Arc::clone(&answer);
        self.history.last_recorded(
            &self.scope,
            document,
            Reply::new(move |done| *kept.lock().expect("lock") = Some(done)),
        );
        let done = answer.lock().expect("lock").take();
        done.expect("answered inline").expect("not lost")
    }
}

#[test]
fn a_documents_last_commit_has_the_time_of_that_commit() {
    let project = project();
    let repository = Repository::open(project.dir.path()).expect("the repository");
    let head = repository.head().and_then(|head| head.peel_to_commit());
    let seconds = head.expect("a commit").committer().when().seconds();
    let committed = UNIX_EPOCH + Duration::from_secs(seconds.unsigned_abs());

    assert_eq!(project.last_recorded(project.sheet()), Ok(Some(committed)));
    let never = key_in(project.dir.path(), &["never.snxsch"]);
    assert_eq!(project.last_recorded(never), Ok(None));
}

#[test]
fn a_project_without_a_repository_was_never_recorded_and_gets_none() {
    let project = project();
    let git = project.dir.path().join(".git");
    std::fs::remove_dir_all(&git).expect("removed");

    assert_eq!(project.last_recorded(project.sheet()), Ok(None));
    assert!(!git.exists(), "nothing was created");
}

#[test]
fn a_document_outside_the_root_says_nothing_of_its_last_commit() {
    let project = project();
    let other = tempfile::tempdir().expect("another folder");
    let theirs = key_in(other.path(), &["a.snxsch"]);
    assert_eq!(
        project.last_recorded(theirs),
        Err(Failure::RefusedReference.into())
    );
}

#[test]
fn a_read_past_its_deadline_times_out() {
    let project = project();
    let read = project.read_by(project.sheet(), &project.commit, Instant::now());
    assert_eq!(read, Err(Failure::TimedOut.into()));
}

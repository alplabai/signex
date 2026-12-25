//! `NativeVersionRecorder`: one commit per recording in the repository of a
//! bound project, never one outside it, and none for a file that did not
//! change.

use std::path::Path;
use std::sync::{Arc, Mutex};

use git2::{Commit, Repository};
use signex_io::{EffectScope, Failure, Reply, StoreKey};
use signex_vcs::{
    NotRecorded, RecordOutcome, Recorded, RecordedContent, VersionRecord, VersionRecorder,
};

use crate::tests::{key_in, root_key, scope_at};
use crate::{NativeVersionRecorder, ScopedFs};

/// A bound project folder without a repository, holding `a.snxsch` as
/// `working`.
struct Project {
    dir: tempfile::TempDir,
    recorder: NativeVersionRecorder,
    scope: EffectScope,
}

fn project() -> Project {
    signex_library::git_identity::test_identity::install();
    let dir = tempfile::tempdir().expect("a folder");
    std::fs::write(dir.path().join("a.snxsch"), "working").expect("the working file");
    let fs = Arc::new(ScopedFs::default());
    let epoch = fs.bind(root_key(dir.path())).expect("bound");
    let scope = scope_at(dir.path(), epoch).held_by(root_key(dir.path()), epoch);
    Project {
        recorder: NativeVersionRecorder::new(fs),
        dir,
        scope,
    }
}

fn bytes(text: &str) -> RecordedContent {
    RecordedContent::Bytes(Arc::new(text.as_bytes().to_vec()))
}

impl Project {
    fn key(&self, name: &str) -> StoreKey {
        key_in(self.dir.path(), &[name])
    }

    fn record(&self, document: StoreKey, content: RecordedContent, message: &str) -> RecordOutcome {
        let answer = Arc::new(Mutex::new(None));
        let kept = Arc::clone(&answer);
        let record = VersionRecord {
            document,
            content,
            message: message.to_owned(),
        };
        self.recorder.record(
            &self.scope,
            record,
            Reply::new(move |done| *kept.lock().expect("lock") = Some(done)),
        );
        let done = answer.lock().expect("lock").take();
        done.expect("answered inline").expect("not lost")
    }

    fn has_repository(&self) -> bool {
        self.dir.path().join(".git").exists()
    }
}

/// The bytes of `name` in `commit`, if it holds the file.
fn blob(repository: &Repository, commit: &Commit<'_>, name: &str) -> Option<Vec<u8>> {
    let tree = commit.tree().expect("a tree");
    let entry = tree.get_path(Path::new(name)).ok()?;
    let blob = repository.find_blob(entry.id()).expect("a blob");
    Some(blob.content().to_vec())
}

fn head(repository: &Repository) -> Commit<'_> {
    let head = repository.head().and_then(|head| head.peel_to_commit());
    head.expect("a commit")
}

#[test]
fn a_save_is_committed_with_its_own_bytes_and_the_working_file_is_left_alone() {
    let project = project();

    let recorded = project.record(project.key("a.snxsch"), bytes("saved"), "Save a");

    let repository = Repository::open(project.dir.path()).expect("a repository was started");
    let head = head(&repository);
    assert_eq!(recorded, Ok(Recorded::Version(head.id().to_string())));
    assert_eq!(head.message().ok(), Some("Save a"));
    assert_eq!(
        blob(&repository, &head, "a.snxsch"),
        Some(b"saved".to_vec())
    );
    let file = std::fs::read(project.dir.path().join("a.snxsch"));
    assert_eq!(file.expect("the working file"), b"working");
}

#[test]
fn the_working_file_is_committed_as_it_is() {
    let project = project();

    let recorded = project.record(
        project.key("a.snxsch"),
        RecordedContent::WorkingFile,
        "Save a",
    );

    assert!(matches!(recorded, Ok(Recorded::Version(_))), "{recorded:?}");
    let repository = Repository::open(project.dir.path()).expect("the repository");
    let held = blob(&repository, &head(&repository), "a.snxsch");
    assert_eq!(held, Some(b"working".to_vec()));
}

#[test]
fn an_unchanged_file_makes_no_commit() {
    let project = project();
    let save = || project.record(project.key("a.snxsch"), bytes("saved"), "Save a");
    assert!(matches!(save(), Ok(Recorded::Version(_))));

    assert_eq!(save(), Ok(Recorded::Unchanged));

    let repository = Repository::open(project.dir.path()).expect("the repository");
    assert_eq!(head(&repository).parent_count(), 0, "still the first one");
}

#[test]
fn a_move_is_one_commit_that_removes_the_old_name() {
    let project = project();
    let working = RecordedContent::WorkingFile;
    let first = project.record(project.key("a.snxsch"), working, "Save a");
    assert!(matches!(first, Ok(Recorded::Version(_))), "{first:?}");
    let folder = project.dir.path();
    std::fs::rename(folder.join("a.snxsch"), folder.join("b.snxsch")).expect("moved");

    let from = RecordedContent::MovedFrom(project.key("a.snxsch"));
    let recorded = project.record(project.key("b.snxsch"), from, "Rename a to b");

    assert!(matches!(recorded, Ok(Recorded::Version(_))), "{recorded:?}");
    let repository = Repository::open(folder).expect("the repository");
    let head = head(&repository);
    assert_eq!(head.parent_count(), 1);
    assert_eq!(blob(&repository, &head, "a.snxsch"), None);
    assert_eq!(
        blob(&repository, &head, "b.snxsch"),
        Some(b"working".to_vec())
    );
}

/// The guard's refusal is told apart from a git failure (#1205).
#[test]
fn a_folder_with_two_projects_is_refused_a_repository_and_says_why() {
    let project = project();
    for name in ["A.snxprj", "B.snxprj"] {
        std::fs::write(project.dir.path().join(name), "").expect("a project file");
    }

    let refused = project.record(project.key("a.snxsch"), bytes("saved"), "Save a");

    assert!(
        matches!(&refused, Err(NotRecorded::HistoryRefused(why)) if !why.is_empty()),
        "{refused:?}"
    );
    assert!(!project.has_repository());
}

#[test]
fn a_key_outside_the_root_or_the_root_itself_is_refused_and_starts_no_repository() {
    let project = project();
    let other = tempfile::tempdir().expect("another folder");
    let theirs = key_in(other.path(), &["a.snxsch"]);
    let refused = Err(NotRecorded::Store(Failure::RefusedReference));

    let outside = project.record(theirs.clone(), bytes("saved"), "Save a");
    assert_eq!(outside, refused);
    let moved_in = RecordedContent::MovedFrom(theirs);
    let from_outside = project.record(project.key("a.snxsch"), moved_in, "Rename");
    assert_eq!(from_outside, refused);
    let the_root = project.record(root_key(project.dir.path()), bytes("saved"), "Save");
    assert_eq!(the_root, refused);

    assert!(!project.has_repository());
    assert!(!other.path().join(".git").exists());
}

#[cfg(unix)]
#[test]
fn a_document_a_link_leads_out_of_the_root_is_refused() {
    let project = project();
    let other = tempfile::tempdir().expect("another folder");
    let link = project.dir.path().join("sheets");
    std::os::unix::fs::symlink(other.path(), link).expect("a link");
    let through = key_in(project.dir.path(), &["sheets", "a.snxsch"]);

    let refused = project.record(through, bytes("saved"), "Save a");

    assert_eq!(refused, Err(NotRecorded::Store(Failure::RefusedReference)));
    assert!(!project.has_repository());
}

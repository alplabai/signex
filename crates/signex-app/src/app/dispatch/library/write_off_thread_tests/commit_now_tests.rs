//! "Commit now" of a library inside an open project is admitted into the
//! project's folder, as every other save of that library is (#2326).

use std::time::SystemTime;

use signex_library::ports::LockAsk;
use signex_library::{CommitOutcome, LibraryError};

use super::*;
use crate::app::agent::journal::tests_support::{bound_project, loaded, with_native_ports};
use crate::test_adapter::library::as_person;

/// The fixture with a deleted row that is saved and that no commit holds: a
/// branch lock a crashed git left behind failed the commit.
pub(super) fn uncommitted() -> Fixture {
    let mut f = fixture();
    let git = f.file.parent().expect("the library's folder").join(".git");
    let head = std::fs::read_to_string(git.join("HEAD")).expect("HEAD");
    let branch = head.trim().strip_prefix("ref: ").expect("a branch");
    let lock = git.join(format!("{branch}.lock"));
    let left_behind = std::fs::File::create(&lock).expect("the lock");
    left_behind
        .set_modified(SystemTime::now() - Duration::from_secs(60))
        .expect("its age");
    let task = start_delete_row(&mut f);
    finish(&mut f.app, task);
    drop(left_behind);
    std::fs::remove_file(lock).expect("git repaired");
    assert!(f.app.library.uncommitted_in(&f.file).is_some());
    f
}

pub(super) fn commit_now(f: &mut Fixture) -> Task<Message> {
    f.app
        .update(Message::Library(LibraryMessage::BrowserCommitPending {
            library_path: f.file.clone(),
        }))
}

fn is_saving(f: &Fixture) -> bool {
    f.app.document_state.document_saves.is_saving(&f.file)
}

#[test]
fn commit_now_in_a_bound_project_counts_as_a_save_of_it_and_commits() {
    let mut f = uncommitted();
    let dir = f._dir.path().to_path_buf();
    bound_project(&mut f.app, &dir);

    let task = commit_now(&mut f);

    assert!(is_saving(&f), "under the claim of the project's folder");
    finish(&mut f.app, task);
    assert!(!is_saving(&f));
    assert!(f.app.library.uncommitted_in(&f.file).is_none());
}

#[test]
fn commit_now_in_an_unbound_project_is_refused_and_the_banner_stays() {
    let _ = crate::diagnostics::init_logging();
    let mut f = uncommitted();
    with_native_ports(&mut f.app);
    let project = f._dir.path().join("P.snxprj");
    loaded(&mut f.app, &project);

    let task = commit_now(&mut f);
    finish(&mut f.app, task);

    assert!(!f.app.library.is_committing(&f.file));
    assert!(f.app.library.uncommitted_in(&f.file).is_some());
    let folder = f._dir.path().display().to_string();
    let entries = crate::diagnostics::recent_entries();
    let line = entries
        .iter()
        .map(|entry| entry.message.as_str())
        .find(|line| line.starts_with("Commit now failed for Lib.snxlib") && line.contains(&folder))
        .expect("Messages says why");
    assert!(line.contains("is not bound for writing"), "{line}");
    assert!(!line.contains("was not saved"), "the file is saved: {line}");
}

#[test]
fn commit_now_while_the_folder_is_being_bound_says_the_changes_stay_saved() {
    let binding = super::super::save_admission::NotLetIn::Binding.reason();
    let _ = crate::diagnostics::init_logging();
    let mut f = uncommitted();
    let file = f.file.clone();

    let refused = Ok(CommitOutcome::NotCommitted { reason: binding });
    drop(f.app.handle_browser_commit_pending_done(&file, refused));

    let expected = "Commit now failed for Lib.snxlib: its project folder is still being bound, \
                    try again in a moment. The changes stay saved on disk.";
    let entries = crate::diagnostics::recent_entries();
    assert!(entries.iter().any(|entry| entry.message == expected));
}

/// The library is closed between the click and the start of the job.
#[test]
fn commit_now_of_a_library_closed_before_it_starts_still_commits() {
    let mut f = uncommitted();
    let library_id = f.library_id;
    let at = f.app.library.mounts.open_at(library_id).expect("open");
    let repo = git2::Repository::open(f.file.parent().expect("its folder")).expect("a repository");
    let head = || repo.head().and_then(|h| h.peel_to_commit()).map(|c| c.id());
    let before = head().expect("a commit");
    let is_in_store = || {
        let answer = as_person(|person| at.locks(person).lock(LockAsk::List));
        !matches!(answer, Err(LibraryError::NotFound(_)))
    };

    let task = commit_now(&mut f);
    f.app.library.close_library(&f.file);
    assert!(f.app.library.library_at(&f.file).is_none());
    assert!(is_in_store(), "kept open for the job");
    assert_eq!(head().expect("a commit"), before);
    finish(&mut f.app, task);

    assert_ne!(head().expect("a commit"), before, "the commit landed");
    assert!(!is_in_store(), "and let go of after it");
}

#[test]
fn commit_now_of_a_library_outside_every_project_commits() {
    let mut f = uncommitted();

    let task = commit_now(&mut f);

    assert!(!is_saving(&f));
    finish(&mut f.app, task);
    assert!(f.app.library.uncommitted_in(&f.file).is_none());
}

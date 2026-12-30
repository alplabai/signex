//! "Commit now" of a library inside an open project is admitted into the
//! project's folder, as every other save of that library is (#2326).

use std::time::SystemTime;

use super::*;
use crate::app::agent::journal::tests_support::{bound_project, loaded, with_native_ports};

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
    assert!(
        crate::diagnostics::recent_entries().iter().any(|entry| {
            entry
                .message
                .starts_with("Commit now failed for Lib.snxlib")
                && entry.message.contains(&folder)
        }),
        "Messages says why"
    );
}

#[test]
fn commit_now_of_a_library_outside_every_project_commits() {
    let mut f = uncommitted();

    let task = commit_now(&mut f);

    assert!(!is_saving(&f));
    finish(&mut f.app, task);
    assert!(f.app.library.uncommitted_in(&f.file).is_none());
}

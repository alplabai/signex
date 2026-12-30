//! A library open read-only, as the bundled stock library is: nothing the
//! user starts changes a byte of it, and no banner asks for a commit (#2326).

use super::commit_now_tests::{commit_now, uncommitted};
use super::*;
use crate::library::refresh::{RefreshFollowUp, refresh_task};
use crate::test_adapter::library::bytes_under;

/// Open the library of `f` again, read-only.
fn reopen_read_only(f: &mut Fixture) {
    f.app.library.close_library(&f.file);
    f.app
        .library
        .open_library_read_only(f.file.clone())
        .expect("open");
    let mut browser = LibraryBrowserState::new(f.file.clone());
    browser.active_table = Some(TABLE.to_string());
    f.app
        .library
        .library_browsers
        .insert(f.file.clone(), browser);
}

#[test]
fn no_library_mutation_changes_a_byte_of_a_read_only_library() {
    for (name, start) in MUTATIONS {
        let mut f = fixture();
        reopen_read_only(&mut f);
        let before = bytes_under(f._dir.path());

        let task = start(&mut f);
        finish(&mut f.app, task);

        assert_eq!(bytes_under(f._dir.path()), before, "{name}");
    }
}

#[test]
fn a_read_only_library_shows_no_banner_and_commit_now_leaves_it() {
    let mut f = uncommitted();
    reopen_read_only(&mut f);
    // As the end of every update does.
    f.app.library.sync_uncommitted();
    assert!(f.app.library.uncommitted_in(&f.file).is_none());
    let task = refresh_task(&mut f.app, &f.file, RefreshFollowUp::Nothing);
    finish(&mut f.app, task);
    assert!(f.app.library.uncommitted_in(&f.file).is_none());
    let before = bytes_under(f._dir.path());

    let task = commit_now(&mut f);
    finish(&mut f.app, task);

    assert_eq!(bytes_under(f._dir.path()), before);
}

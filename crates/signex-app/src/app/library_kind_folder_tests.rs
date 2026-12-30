//! #4348: an export is refused in a kind folder of a library the app does
//! not know, at any depth, in a folder still to be made in such a
//! library's own folder, and in the Project route where a link inside the
//! project leads to such a library's own folder.

use std::path::{Path, PathBuf};

#[cfg(unix)]
use super::folder_export::FolderTarget;
#[cfg(unix)]
use super::library_folder_check_tests::fab_command;
use super::library_folder_check_tests::{
    both_targets, library_folder, refused_as_library, write_b,
};
use super::picked_file_tests::window_app;
#[cfg(unix)]
use crate::app::handlers::menu::export::tests::{app_workspace, bind_projects};

/// `Strobe/` holding `Strobe.snxlib`, with `rel` made below it.
fn library_with(dir: &Path, rel: &str) -> (PathBuf, PathBuf) {
    let library = library_folder(dir);
    let folder = library.join(rel);
    std::fs::create_dir_all(&folder).expect("a folder in the library");
    (library, folder)
}

/// A kind folder of a library no list knows, and a folder deep inside
/// one, is refused for a pick and for a command's folder, nothing written.
#[test]
fn a_kind_folder_of_an_unknown_library_is_refused() {
    let app = window_app();
    for rel in [
        "symbols",
        "footprints",
        "symbols/sub/deeper",
        "assets/datasheets",
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        let (_, folder) = library_with(dir.path(), rel);
        for (at, target) in both_targets(&app, &folder).into_iter().enumerate() {
            let refused = write_b(target).expect_err("refused");

            assert_eq!(refused.landed, 0, "{rel}, target {at}");
            refused_as_library(&refused.why, "Strobe");
            assert!(!folder.join("b.gbr").exists(), "{rel}, target {at}");
        }
    }
}

/// A folder below a library's own folder that is no kind folder is not
/// the library's, as #4287 judges a known one: it takes the export.
#[test]
fn another_folder_below_a_library_takes_the_export() {
    let app = window_app();
    for at in 0..2 {
        let dir = tempfile::tempdir().expect("tempdir");
        let (_, folder) = library_with(dir.path(), "Outputs");
        let target = both_targets(&app, &folder).into_iter().nth(at);

        assert_eq!(write_b(target.expect("a target")), Ok(()), "target {at}");
        assert!(folder.join("b.gbr").is_file(), "target {at}");
    }
}

/// A folder still to be made in a library's own folder (`Strobe/symbols2`)
/// is refused: the write would make a new folder in the library. Nothing
/// is made.
#[test]
fn a_missing_folder_in_a_library_folder_is_refused() {
    let app = window_app();
    for at in 0..2 {
        let dir = tempfile::tempdir().expect("tempdir");
        let library = library_folder(dir.path());
        let missing = library.join("symbols2");
        let target = both_targets(&app, &missing).into_iter().nth(at);

        let refused = write_b(target.expect("a target")).expect_err("refused");

        refused_as_library(&refused.why, "Strobe");
        assert!(!missing.exists(), "target {at}: nothing made");
    }
}

/// The same reached through a link with no `..` left to make: `p/ln/new`,
/// `ln` a link to the library's own folder, would make `Strobe/new`.
#[cfg(unix)]
#[test]
fn a_missing_folder_through_a_link_into_a_library_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let library = library_folder(dir.path());
    let p = dir.path().join("p");
    std::fs::create_dir(&p).expect("a folder");
    std::os::unix::fs::symlink(&library, p.join("ln")).expect("a link");
    let named = p.join("ln").join("new");

    let refused = write_b(FolderTarget::outside_projects(&named)).expect_err("refused");

    refused_as_library(&refused.why, "Strobe");
    assert!(!library.join("new").exists(), "nothing made");
}

/// The Project route: a folder inside the open project that is a link to
/// a library's own folder elsewhere in the project is judged where it
/// leads, not by its name: refused, nothing written.
#[cfg(unix)]
#[test]
fn a_project_folder_linked_to_a_library_folder_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    bind_projects(&mut app);
    let library = library_folder(dir.path());
    let out = dir.path().join("out");
    std::os::unix::fs::symlink(&library, &out).expect("a link");
    let waiting = fab_command(&mut app);
    let target = app.admit_command_folder(&waiting, out, None);
    assert!(matches!(target, FolderTarget::Project { .. }));

    let refused = write_b(target).expect_err("refused");

    refused_as_library(&refused.why, "Strobe");
    assert!(!library.join("b.gbr").exists(), "nothing written");
}

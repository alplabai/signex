//! #4348: above a granted folder its listing says only which folders hold
//! the one file named after them, and a folder that is not there is listed
//! at its deepest part that is there, where the write makes it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_io::{ArtifactSink, FolderListAsk, FolderListing};

use crate::scoped_fs::path_of;
use crate::tests::key_in;
use crate::tests_artifacts::answer;
use crate::tests_folder_by_path::{agent_in, listing};
use crate::{NativeArtifactSink, ScopedFs};

/// A library's own folder `libs/X` (holding `X.snxlib`) with
/// `symbols/sub` below it, in `dir` resolved.
fn library_with_kind_folder(dir: &Path) -> PathBuf {
    let real = std::fs::canonicalize(dir).expect("resolved");
    std::fs::create_dir_all(real.join("libs/X/symbols/sub")).expect("folders");
    std::fs::write(real.join("libs/X/X.snxlib"), b"library").expect("a library");
    real
}

fn owners(listed: &FolderListing) -> Vec<PathBuf> {
    (listed.named_after.iter())
        .map(|owner| path_of(owner).expect("a path"))
        .collect()
}

/// A folder deep in a library's kind folder names the library's own
/// folder above it, and no other: a folder named like a library's file is
/// no file named after its folder.
#[test]
fn the_folders_above_holding_a_file_named_after_them_are_named() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let real = library_with_kind_folder(dir.path());
    std::fs::create_dir(real.join("libs/X/symbols/symbols.snxlib")).expect("a folder");

    let sub = key_in(&real, &["libs", "X", "symbols", "sub"]);
    let listed = listing(&agent_in(&real), &sub).expect("listed");

    assert_eq!(owners(&listed), [real.join("libs/X")]);
    assert_eq!(listed.ignores_case, None, "no probe is installed");
}

/// A folder still to be made in a library's own folder is listed there:
/// its entries are the library's folder's, and that folder is named.
#[test]
fn a_missing_folder_in_a_library_folder_is_listed_there() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let real = library_with_kind_folder(dir.path());

    let missing = key_in(&real, &["libs", "X", "symbols2"]);
    let listed = listing(&agent_in(&real), &missing).expect("listed");

    assert_eq!(path_of(&listed.listed), Some(real.join("libs/X")));
    assert_eq!(
        path_of(&listed.resolved),
        Some(real.join("libs/X/symbols2"))
    );
    let names: Vec<&str> = listed.entries.iter().map(|e| e.name.as_str()).collect();
    assert!(names.contains(&"X.snxlib"), "{names:?}");
    assert_eq!(owners(&listed), [real.join("libs/X")]);
}

/// The sink's case probe is asked about the folder listed, and its answer
/// comes back with the listing.
#[test]
fn the_case_probe_is_asked_about_the_folder_listed() {
    let dir = tempfile::tempdir().expect("a temp folder");
    let real = library_with_kind_folder(dir.path());
    let sink = NativeArtifactSink::new(Arc::new(ScopedFs::default()))
        .with_case_probe(|folder| Ok(Some(folder.ends_with("symbols"))));
    let ask = |names: &[&str]| FolderListAsk {
        folder: key_in(&real, names),
        named_after: "snxlib".into(),
    };
    let scope = agent_in(&real);
    let listed = |names: &[&str]| answer(|reply| sink.list_folder(&scope, ask(names), reply));

    let symbols = listed(&["libs", "X", "symbols"]).expect("listed");
    assert_eq!(symbols.ignores_case, Some(true));
    let library = listed(&["libs", "X"]).expect("listed");
    assert_eq!(library.ignores_case, Some(false));
}

//! #2694: the thumbnail cache keeps the files of the recent and pinned
//! projects and loses the rest: a project taken off the recent list, and
//! the old path of a renamed project.

use std::path::{Path, PathBuf};

use super::prune::{
    PruneTicket, PrunedThumbnails, is_cache_file_name, prune, prune_in_order, stale_files,
};
use super::{Thumbnail, ThumbnailKind, cache};

fn thumbnail() -> Thumbnail {
    Thumbnail {
        kind: ThumbnailKind::Sheet,
        view_box: [1000.0, 700.0],
        primitives: Vec::new(),
    }
}

/// A cache file for `project` under `root`.
fn cached(root: &Path, project: &Path) -> PathBuf {
    cache::write(root, project, &thumbnail()).expect("written");
    cache::cache_path(root, project)
}

#[test]
fn only_the_cache_files_own_names_are_cache_files() {
    let name = cache::file_name(Path::new("/work/a.snxprj"));
    assert!(is_cache_file_name(&name));
    assert!(!is_cache_file_name(&format!("{name}.1234-0.tmp")));
    assert!(!is_cache_file_name("notes.json"));
    assert!(!is_cache_file_name("0123456789ABCDEF.json"));
    assert!(!is_cache_file_name("0123456789abcdef0.json"));
}

#[test]
fn stale_files_are_the_cache_files_no_kept_project_owns() {
    let kept = PathBuf::from("/work/kept.snxprj");
    let gone = PathBuf::from("/work/gone.snxprj");
    let names = [
        cache::file_name(&kept),
        cache::file_name(&gone),
        "readme.txt".to_string(),
    ];
    let stale = stale_files(
        names.iter().map(String::as_str),
        std::slice::from_ref(&kept),
    );
    assert_eq!(stale, [cache::file_name(&gone)]);
}

/// A project removed from the recent list loses its file; a recent and a
/// pinned project keep theirs, and a file that is not a cache file stays.
#[test]
fn a_removed_recent_project_loses_its_file_and_the_listed_ones_keep_theirs() {
    let root = tempfile::tempdir().expect("tempdir");
    let recent = PathBuf::from("/work/recent.snxprj");
    let pinned = PathBuf::from("/work/pinned.snxprj");
    let removed = PathBuf::from("/work/removed.snxprj");
    let (recent_file, pinned_file, removed_file) = (
        cached(root.path(), &recent),
        cached(root.path(), &pinned),
        cached(root.path(), &removed),
    );
    let other = root.path().join(cache::CACHE_DIR).join("notes.txt");
    std::fs::write(&other, b"keep me").expect("other file");

    let keep = [recent.clone(), pinned.clone()];
    let pruned = prune(root.path(), &keep).expect("pruned");

    assert_eq!(pruned.removed, [cache::file_name(&removed)]);
    assert!(pruned.failed.is_empty());
    assert!(recent_file.is_file() && pinned_file.is_file());
    assert!(!removed_file.exists());
    assert!(other.is_file(), "only cache files are pruned");
    let loaded = cache::read_all(root.path(), &[recent, pinned]);
    assert_eq!(loaded.found.len(), 2, "the kept previews still read");
}

/// A renamed project's lists name the new path: the old path's file goes,
/// the new path's stays.
#[test]
fn a_renamed_project_loses_the_old_paths_file() {
    let root = tempfile::tempdir().expect("tempdir");
    let old = PathBuf::from("/work/board.snxprj");
    let new = PathBuf::from("/work/renamed/board.snxprj");
    let old_file = cached(root.path(), &old);
    let new_file = cached(root.path(), &new);

    let mut recent = crate::recent_projects::RecentProjects::from_paths([old.clone()]);
    assert!(recent.replace(&old, &new));
    let pruned = prune(root.path(), recent.entries()).expect("pruned");

    assert_eq!(pruned.removed, [cache::file_name(&old)]);
    assert!(!old_file.exists());
    assert!(new_file.is_file());
}

/// A prune taken before a later list change removes nothing, so the file of
/// a project the later list holds again is never lost; the later prune does
/// the removing.
#[test]
fn a_prune_overtaken_by_a_later_list_change_removes_nothing() {
    let root = tempfile::tempdir().expect("tempdir");
    let readded = PathBuf::from("/work/readded.snxprj");
    let file = cached(root.path(), &readded);
    let older = PruneTicket::take();
    let _later = PruneTicket::take();
    let pruned = prune_in_order(root.path(), &[], &older).expect("pruned");
    assert_eq!(pruned, PrunedThumbnails::default());
    assert!(file.is_file());
}

#[test]
fn no_cache_folder_is_nothing_to_prune() {
    let root = tempfile::tempdir().expect("tempdir");
    assert_eq!(prune(root.path(), &[]), Ok(PrunedThumbnails::default()));
}

/// The app keeps exactly what its lists hold: after Remove from Recent the
/// project is no longer kept, while a pinned project is.
#[test]
fn the_app_keeps_what_its_recent_and_pinned_lists_hold() {
    // Booted from this thread's own prefs: no other test's pins (#4133).
    let _scope = crate::test_scope::TestScope::begin();
    let (mut app, _task) = crate::app::Signex::new();
    let (a, b, pin) = (
        PathBuf::from("/work/a.snxprj"),
        PathBuf::from("/work/b.snxprj"),
        PathBuf::from("/work/pin.snxprj"),
    );
    app.ui_state.recent_projects =
        crate::recent_projects::RecentProjects::from_paths([a.clone(), b.clone()]);
    app.ui_state.pinned_projects.pin(&pin);
    assert_eq!(
        app.thumbnail_keep_list(),
        [a.clone(), b.clone(), pin.clone()]
    );

    let _task = app.remove_recent_project(&b);
    assert_eq!(app.thumbnail_keep_list(), [a.clone(), pin.clone()]);

    let root = tempfile::tempdir().expect("tempdir");
    let (a_file, b_file, pin_file) = (
        cached(root.path(), &a),
        cached(root.path(), &b),
        cached(root.path(), &pin),
    );
    let keep = app.thumbnail_keep_list();
    prune(root.path(), &keep).expect("pruned");
    assert!(a_file.is_file() && pin_file.is_file());
    assert!(
        !b_file.exists(),
        "the removed recent project's file is gone"
    );
}

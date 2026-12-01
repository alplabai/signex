//! #2590 — the start-up refresh: a preview older than its board or root sheet
//! is redrawn, a project never saved in Signex gets one, a current one is
//! left alone, and a save this session always wins over the refresh.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use signex_types::format::{SnxPcb, SnxSchematic};
use signex_types::project::{self, ProjectData};

use super::refresh::{is_stale, preview_source, refresh_all};
use super::tests::{small_board, small_sheet};
use super::{ProjectThumbnails, Thumbnail, ThumbnailKind, cache, snapshot};

/// The project data of a project in `dir` naming `board` and `root`.
fn project_data(dir: &Path, board: Option<&str>, root: Option<&str>) -> ProjectData {
    let app = crate::app::app_workspace(
        &dir.to_string_lossy(),
        &root.into_iter().collect::<Vec<_>>(),
    );
    let mut data = app.document_state.projects[0].data.clone();
    data.pcb_file = board.map(str::to_string);
    data
}

/// A project file in `dir` naming `board` and `root`, written to disk.
fn write_project(dir: &Path, board: Option<&str>, root: Option<&str>) -> PathBuf {
    let path = dir.join("P.snxprj");
    let data = project_data(dir, board, root);
    project::write_project(&path, &data).expect("written");
    path
}

fn write_sheet(path: &Path) {
    let sheet = SnxSchematic::new(small_sheet());
    let text = sheet.write_string().expect("sheet");
    std::fs::write(path, text).expect("sheet written");
}

/// The render cached for `project` under `root`, if it reads.
fn cached(root: &Path, project: &Path) -> Option<Thumbnail> {
    let bytes = std::fs::read(cache::cache_path(root, project)).ok()?;
    cache::decode(project, &bytes)
}

fn write_board(path: &Path) {
    let text = SnxPcb::new(small_board()).write_string().expect("board");
    std::fs::write(path, text).expect("board written");
}

/// Set the modification time of `path`.
fn touch(path: &Path, at: SystemTime) {
    let file = File::options().write(true).open(path).expect("open");
    file.set_modified(at).expect("set mtime");
}

#[test]
fn a_preview_is_stale_with_no_cache_or_a_cache_older_than_its_source() {
    let now = SystemTime::now();
    let hour = Duration::from_secs(3600);
    assert!(is_stale(now, None));
    assert!(is_stale(now, Some(now - hour)));
    assert!(!is_stale(now, Some(now)));
    assert!(!is_stale(now - hour, Some(now)));
}

/// The project's board is the cover; its root sheet only when it names no
/// board; nothing when it names neither.
#[test]
fn the_board_is_the_cover_and_the_root_sheet_the_fallback() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let project = tmp.path().join("P.snxprj");
    let both = project_data(tmp.path(), Some("B.snxpcb"), Some("R.snxsch"));
    assert_eq!(
        preview_source(&project, &both),
        Some((ThumbnailKind::Board, tmp.path().join("B.snxpcb")))
    );
    let sheet_only = project_data(tmp.path(), None, Some("R.snxsch"));
    assert_eq!(
        preview_source(&project, &sheet_only),
        Some((ThumbnailKind::Sheet, tmp.path().join("R.snxsch")))
    );
    let neither = project_data(tmp.path(), Some("  "), None);
    assert_eq!(preview_source(&project, &neither), None);
}

#[test]
fn a_project_never_saved_in_signex_gets_a_preview_once() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("config");
    write_sheet(&tmp.path().join("R.snxsch"));
    let project = write_project(tmp.path(), None, Some("R.snxsch"));

    let first = refresh_all(&root, std::slice::from_ref(&project));

    assert!(first.failed.is_empty(), "{:?}", first.failed);
    assert_eq!(first.drawn.len(), 1);
    assert_eq!(first.drawn[0].0, project);
    assert_eq!(first.drawn[0].1.kind, ThumbnailKind::Sheet);
    assert_eq!(cached(&root, &project).as_ref(), Some(&*first.drawn[0].1));

    let again = refresh_all(&root, std::slice::from_ref(&project));
    assert!(again.drawn.is_empty(), "a current preview is not redrawn");
}

#[test]
fn a_board_changed_outside_signex_is_redrawn() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("config");
    let board = tmp.path().join("B.snxpcb");
    write_board(&board);
    let project = write_project(tmp.path(), Some("B.snxpcb"), None);
    // A preview cached an hour before the board last changed.
    let old = snapshot::sheet(&small_sheet());
    cache::write(&root, &project, &old).expect("old preview");
    let now = SystemTime::now();
    touch(
        &cache::cache_path(&root, &project),
        now - Duration::from_secs(3600),
    );
    touch(&board, now);

    let refreshed = refresh_all(&root, std::slice::from_ref(&project));

    assert_eq!(refreshed.drawn.len(), 1, "{:?}", refreshed.failed);
    let drawn = &refreshed.drawn[0].1;
    assert_eq!(drawn.kind, ThumbnailKind::Board);
    assert!(!drawn.primitives.is_empty(), "the board's art");
    assert_eq!(cached(&root, &project).as_ref(), Some(&**drawn));
}

/// A cache file of another version reads as no preview, so it is redrawn
/// whatever its age.
#[test]
fn a_cache_file_that_does_not_read_is_redrawn() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("config");
    write_sheet(&tmp.path().join("R.snxsch"));
    let project = write_project(tmp.path(), None, Some("R.snxsch"));
    let cached = cache::cache_path(&root, &project);
    let folder = cached.parent().expect("folder");
    std::fs::create_dir_all(folder).expect("folder");
    std::fs::write(&cached, b"{\"version\": 0}").expect("junk");

    let refreshed = refresh_all(&root, std::slice::from_ref(&project));

    assert_eq!(refreshed.drawn.len(), 1);
}

/// A missing project keeps its dashed tile and a missing source has nothing
/// to draw: neither is drawn nor reported. A source that does not parse is
/// reported and leaves the cache as it was.
#[test]
fn missing_files_draw_nothing_and_an_unreadable_source_is_reported() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = tmp.path().join("config");
    let gone = tmp.path().join("gone").join("G.snxprj");
    let no_source = write_project(tmp.path(), Some("absent.snxpcb"), None);

    let quiet = refresh_all(&root, &[gone, no_source.clone()]);
    assert!(
        quiet.drawn.is_empty() && quiet.failed.is_empty(),
        "{quiet:?}"
    );

    let junk = tmp.path().join("absent.snxpcb");
    std::fs::write(junk, b"not a board").expect("junk");
    let reported = refresh_all(&root, std::slice::from_ref(&no_source));
    assert!(reported.drawn.is_empty());
    assert_eq!(reported.failed.len(), 1);
    assert_eq!(reported.failed[0].0, no_source);
    assert!(!cache::cache_path(&root, &no_source).exists());
}

/// The refresh replaces a render read from the cache, but never one a save
/// made this session, even after that one moved to the listed spelling.
#[test]
fn a_refreshed_render_replaces_a_cached_one_but_not_a_saved_one() {
    let cached_project = PathBuf::from("/w/cached/a.snxprj");
    let opened = PathBuf::from("/w/link/b.snxprj");
    let listed = PathBuf::from("/w/real/b.snxprj");
    let old = Arc::new(snapshot::sheet(&small_sheet()));
    let fresh = Arc::new(snapshot::board(&small_board()));
    let mut thumbnails = ProjectThumbnails::default();
    thumbnails.insert_cached(cached_project.clone(), Arc::clone(&old));
    thumbnails.insert(opened.clone(), Arc::clone(&old));
    thumbnails.rekey(&opened, listed.clone());

    assert!(thumbnails.insert_refreshed(cached_project.clone(), Arc::clone(&fresh)));
    assert!(!thumbnails.insert_refreshed(listed.clone(), Arc::clone(&fresh)));

    assert_eq!(thumbnails.get(&cached_project), Some(&fresh));
    assert_eq!(thumbnails.get(&listed), Some(&old));
}

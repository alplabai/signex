//! A run that stops while Clear runs never leaves a record of a file it
//! deleted, and a list that cannot be kept deletes nothing (Hakan
//! 2026-12-20). Each failure is made by taking write permission from a
//! folder, so these run on Unix.

use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use signex_i18n::ids;

use super::super::Layout;
use super::super::disk::LocalDisk;
use super::super::package::{Packaged, write_package};
use crate::app::handlers::menu::export::job_outputs::JobFile;

/// A project with a job file, its output folder `out` cleared on every run,
/// and the lists kept in `lists`, outside the project.
fn clearing(project: &Path, lists: &Path, zip: bool) -> Layout {
    std::fs::write(project.join("fab.snxout"), "").expect("the job file");
    Layout {
        project_dir: project.to_path_buf(),
        job_dir: project.to_path_buf(),
        folder: project.join("out"),
        release: None,
        groups: None,
        zip,
        clear: true,
        job: project.join("fab.snxout"),
        written_lists: Some(lists.to_path_buf()),
    }
}

fn run(layout: &Layout, files: &[&str]) -> Result<Packaged, signex_i18n::Translatable> {
    let files = files
        .iter()
        .map(|&file| JobFile {
            output: "PDF".into(),
            file: file.into(),
            bytes: b"%PDF".to_vec(),
        })
        .collect();
    write_package(&LocalDisk, &LocalDisk, layout, files)
}

fn project_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("proj")
        .tempdir()
        .expect("a temp folder")
}

/// Every list in `lists`, as text.
fn lists_text(lists: &Path) -> String {
    std::fs::read_dir(lists)
        .expect("the lists")
        .map(|entry| std::fs::read_to_string(entry.expect("a list").path()).expect("a list"))
        .collect()
}

fn set_mode(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).expect("a mode");
}

/// A first run writes `old.pdf` and `gerber/old.gbr`; a second writes only
/// `new.pdf`, so Clear deletes both, `old.pdf` first.
fn two_files_to_clear(project: &Path, lists: &Path, zip: bool) -> Layout {
    let layout = clearing(project, lists, zip);
    let first = run(&layout, &["old.pdf", "gerber/old.gbr"]).expect("written");
    assert!(first.removed.is_empty() && first.unfinished.is_none());
    layout
}

/// Clear stopping part-way reports the files it deleted before the stop,
/// and the list on disk names neither those nor the ones it did not reach;
/// the person's own file later put at a deleted name survives the next Clear.
#[test]
fn clear_stopping_part_way_reports_its_deletes_and_spares_a_reused_name() {
    let dir = project_dir();
    let lists = tempfile::tempdir().expect("a temp folder");
    let out = dir.path().join("out");
    let layout = two_files_to_clear(dir.path(), lists.path(), false);
    set_mode(&out.join("gerber"), 0o555);

    let stopped = run(&layout, &["new.pdf"]).expect("a part-way result");
    set_mode(&out.join("gerber"), 0o755);

    assert_eq!(stopped.removed, ["old.pdf"]);
    let why = stopped.unfinished.expect("stopped");
    assert_eq!(why.id(), Some(ids::OUTPUT_JOB_PACKAGE_DELETE_FAILED));
    assert!(!out.join("old.pdf").exists());
    let listed = lists_text(lists.path());
    assert!(!listed.contains("old.pdf"), "{listed}");
    assert!(!listed.contains("old.gbr"), "{listed}");

    std::fs::write(out.join("old.pdf"), "mine").expect("the person's file");
    let next = run(&layout, &["new.pdf"]).expect("written");
    assert_eq!(
        std::fs::read_to_string(out.join("old.pdf")).expect("kept"),
        "mine"
    );
    assert!(!next.removed.contains(&"old.pdf".to_string()));
}

/// A zip that fails stops the run before Clear deletes anything, so the
/// list on disk names no deleted file.
#[test]
fn a_failing_zip_stops_the_run_before_clear_deletes_anything() {
    let dir = project_dir();
    let lists = tempfile::tempdir().expect("a temp folder");
    let out = dir.path().join("out");
    let layout = two_files_to_clear(dir.path(), lists.path(), true);
    let listed = lists_text(lists.path());
    set_mode(dir.path(), 0o555);

    let stopped = run(&layout, &["new.pdf"]).expect("a part-way result");
    set_mode(dir.path(), 0o755);

    assert!(stopped.removed.is_empty(), "{:?}", stopped.removed);
    assert!(stopped.unfinished.is_some());
    assert!(out.join("old.pdf").is_file());
    assert!(out.join("gerber").join("old.gbr").is_file());
    assert_eq!(lists_text(lists.path()), listed);
}

/// A list that cannot be kept stops Clear before it deletes anything, and
/// the run says why.
#[test]
fn a_list_that_cannot_be_kept_deletes_nothing() {
    let dir = project_dir();
    let lists = tempfile::tempdir().expect("a temp folder");
    let out = dir.path().join("out");
    let layout = two_files_to_clear(dir.path(), lists.path(), false);
    set_mode(lists.path(), 0o555);

    let stopped = run(&layout, &["new.pdf"]).expect("a part-way result");
    set_mode(lists.path(), 0o755);

    assert!(stopped.removed.is_empty(), "{:?}", stopped.removed);
    let why = stopped.unfinished.expect("stopped");
    assert_eq!(why.id(), Some(ids::OUTPUT_JOB_PACKAGE_CLEAR_UNLISTED));
    assert!(out.join("old.pdf").is_file());
    assert!(out.join("gerber").join("old.gbr").is_file());
    assert!(out.join("new.pdf").is_file());
}

/// A zip that was not written is never added to the list, even with a file
/// already at its name.
#[test]
fn a_zip_not_written_is_not_listed() {
    let dir = project_dir();
    let lists = tempfile::tempdir().expect("a temp folder");
    let layout = two_files_to_clear(dir.path(), lists.path(), false);
    let zipped = Layout {
        zip: true,
        ..layout
    };
    std::fs::write(dir.path().join("out.zip"), "the person's").expect("a file");
    set_mode(dir.path(), 0o555);

    let stopped = run(&zipped, &["new.pdf"]).expect("a part-way result");
    set_mode(dir.path(), 0o755);

    assert!(stopped.unfinished.is_some());
    assert_eq!(stopped.zip, None);
    let listed = lists_text(lists.path());
    assert!(!listed.contains("out.zip"), "{listed}");
}

//! A run that stops while Clear runs never leaves a record of a file it
//! deleted, and a list that cannot be kept deletes nothing (Hakan
//! 2026-12-20). Each failure is made by taking write permission from a
//! folder, so these run on Unix.

use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};

use signex_i18n::{Translatable, ids};

use super::super::Layout;
use super::super::Packaged;
use super::super::disk::LocalDisk;
use super::super::test_package::{package_clearing_with, package_for_parity};
use super::super::written::WrittenList;
use super::{ClearDisk, ClearStep};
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

fn job_files(files: &[&str]) -> Vec<JobFile> {
    files
        .iter()
        .map(|&file| JobFile {
            output: "PDF".into(),
            file: file.into(),
            bytes: b"%PDF".to_vec(),
        })
        .collect()
}

fn run(layout: &Layout, files: &[&str]) -> Result<Packaged, Translatable> {
    package_for_parity(layout, job_files(files))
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

/// The direct disk, with the person's file put at `name` in the output
/// folder right after Clear's find: the window in which the zip and the
/// list are written. The file is written aside and moved in, so it is a
/// new file whatever was at the name.
struct PutAfterFind<'a> {
    out: &'a Path,
    aside: &'a Path,
    name: &'a str,
}

impl ClearDisk for PutAfterFind<'_> {
    fn clear_allowed(&self, folder: &Path, layout: &Layout) -> Result<PathBuf, Translatable> {
        LocalDisk.clear_allowed(folder, layout)
    }

    fn walk(
        &self,
        step: ClearStep<'_>,
        folder: &Path,
        written: &BTreeSet<String>,
        list: &WrittenList,
        found: &mut Vec<String>,
    ) -> Result<(), Translatable> {
        let finding = matches!(step, ClearStep::Find(_));
        LocalDisk.walk(step, folder, written, list, found)?;
        if finding {
            let aside = self.aside.join(self.name);
            std::fs::write(&aside, "mine").expect("the person's file");
            std::fs::rename(&aside, self.out.join(self.name)).expect("put in place");
        }
        Ok(())
    }
}

/// A run with Clear whose find is followed by the person's file at `name`.
fn run_putting(layout: &Layout, aside: &Path, name: &str, files: &[&str]) -> Packaged {
    let out = layout.folder.as_path();
    let clear_disk = PutAfterFind { out, aside, name };
    package_clearing_with(&clear_disk, layout, job_files(files)).expect("written")
}

fn read_mine(path: &Path) -> String {
    std::fs::read_to_string(path).expect("the person's file is kept")
}

/// A listed file already gone when Clear looks, and the person's own file
/// put at its name before Clear deletes: this run's Clear leaves it, and
/// the list no longer names it, so the next run's Clear leaves it too.
#[test]
fn a_file_put_at_a_name_gone_at_find_survives_this_and_the_next_clear() {
    let dir = project_dir();
    let lists = tempfile::tempdir().expect("a temp folder");
    let aside = tempfile::tempdir().expect("a temp folder");
    let out = dir.path().join("out");
    let layout = clearing(dir.path(), lists.path(), false);
    run(&layout, &["a.pdf", "b.pdf"]).expect("written");
    std::fs::remove_file(out.join("a.pdf")).expect("a.pdf gone");

    let this = run_putting(&layout, aside.path(), "a.pdf", &["c.pdf"]);

    assert_eq!(this.removed, ["b.pdf"]);
    assert_eq!(read_mine(&out.join("a.pdf")), "mine");
    let listed = lists_text(lists.path());
    assert!(!listed.contains("a.pdf"), "{listed}");

    let next = run(&layout, &["c.pdf"]).expect("written");

    assert!(next.removed.is_empty(), "{:?}", next.removed);
    assert_eq!(read_mine(&out.join("a.pdf")), "mine");
}

/// A file Clear found, replaced by the person's own at the same name before
/// Clear deletes: the name alone is no proof the file is the job's, so the
/// new file is left, not reported removed, and not listed.
#[test]
fn a_file_replaced_after_find_is_not_deleted_or_reported() {
    let dir = project_dir();
    let lists = tempfile::tempdir().expect("a temp folder");
    let aside = tempfile::tempdir().expect("a temp folder");
    let out = dir.path().join("out");
    let layout = clearing(dir.path(), lists.path(), false);
    run(&layout, &["a.pdf", "b.pdf"]).expect("written");

    let this = run_putting(&layout, aside.path(), "a.pdf", &["c.pdf"]);

    assert_eq!(this.removed, ["b.pdf"]);
    assert!(this.unfinished.is_none());
    assert_eq!(read_mine(&out.join("a.pdf")), "mine");
    let listed = lists_text(lists.path());
    assert!(!listed.contains("a.pdf"), "{listed}");

    let next = run(&layout, &["c.pdf"]).expect("written");

    assert!(next.removed.is_empty(), "{:?}", next.removed);
    assert_eq!(read_mine(&out.join("a.pdf")), "mine");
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

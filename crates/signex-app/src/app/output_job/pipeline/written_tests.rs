//! #3275: Clear the folder deletes only the files earlier runs of the job
//! wrote. A file the job never wrote survives, whatever the deny-list says.

use std::path::Path;

use super::super::Layout;
use super::super::disk::LocalDisk;
use super::super::package::write_package;
use crate::app::handlers::menu::export::job_outputs::JobFile;

/// A project with a job file, its output folder `out` cleared on every run,
/// and the lists kept in `lists`, outside the project.
fn clearing(project: &Path, lists: &Path) -> Layout {
    std::fs::write(project.join("fab.snxout"), "").unwrap();
    Layout {
        project_dir: project.to_path_buf(),
        job_dir: project.to_path_buf(),
        folder: project.join("out"),
        release: None,
        groups: None,
        zip: false,
        clear: true,
        job: project.join("fab.snxout"),
        written_lists: Some(lists.to_path_buf()),
    }
}

fn run(layout: &Layout, files: &[&str]) -> Vec<String> {
    let files = files
        .iter()
        .map(|&file| JobFile {
            output: "PDF".into(),
            file: file.into(),
            bytes: b"%PDF".to_vec(),
        })
        .collect();
    let packaged = write_package(&LocalDisk, &LocalDisk, layout, files).expect("written");
    assert!(packaged.warnings.is_empty(), "{:?}", packaged.warnings);
    packaged.removed
}

fn project_dir() -> tempfile::TempDir {
    tempfile::Builder::new().prefix("proj").tempdir().unwrap()
}

/// Files in the folder that no run of the job wrote (a cloned project's
/// firmware sources) are kept by Clear, at both levels it looks at.
#[test]
fn a_foreign_file_in_the_folder_survives_clear() {
    let dir = project_dir();
    let lists = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir_all(out.join("drivers")).unwrap();
    std::fs::write(out.join("main.c"), "int main;").unwrap();
    std::fs::write(out.join("drivers").join("spi.c"), "spi").unwrap();
    let layout = clearing(dir.path(), lists.path());
    assert!(run(&layout, &["a.pdf"]).is_empty());
    assert_eq!(run(&layout, &["b.pdf"]), ["a.pdf"]);
    assert_eq!(
        std::fs::read_to_string(out.join("main.c")).unwrap(),
        "int main;"
    );
    assert_eq!(
        std::fs::read_to_string(out.join("drivers").join("spi.c")).unwrap(),
        "spi"
    );
}

/// A file an earlier run wrote and this run did not is removed, one level
/// down too; a file put there after that run is not.
#[test]
fn a_file_a_previous_run_wrote_is_removed() {
    let dir = project_dir();
    let lists = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    let layout = clearing(dir.path(), lists.path());
    assert!(run(&layout, &["old.pdf", "gerber/old.gbr", "keep.pdf"]).is_empty());
    std::fs::write(out.join("notes.txt"), "mine").unwrap();
    let removed = run(&layout, &["keep.pdf", "new.pdf"]);
    assert_eq!(removed, ["gerber/old.gbr", "old.pdf"]);
    assert!(!out.join("old.pdf").exists());
    assert!(!out.join("gerber").join("old.gbr").exists());
    assert!(out.join("keep.pdf").is_file());
    assert!(out.join("new.pdf").is_file());
    assert!(out.join("notes.txt").is_file());
    // The list keeps what is still on disk: the third run removes new.pdf.
    assert_eq!(run(&layout, &["keep.pdf"]), ["new.pdf"]);
}

/// With nowhere to keep the lists, Clear deletes nothing at all.
#[test]
fn without_a_list_clear_deletes_nothing() {
    let dir = project_dir();
    let lists = tempfile::tempdir().unwrap();
    let layout = Layout {
        written_lists: None,
        ..clearing(dir.path(), lists.path())
    };
    assert!(run(&layout, &["a.pdf"]).is_empty());
    assert!(run(&layout, &["b.pdf"]).is_empty());
    assert!(dir.path().join("out").join("a.pdf").is_file());
}

/// Each job has its own list: a second job clearing the same folder never
/// deletes the first job's files.
#[test]
fn a_second_job_does_not_clear_the_first_jobs_files() {
    let dir = project_dir();
    let lists = tempfile::tempdir().unwrap();
    let first = clearing(dir.path(), lists.path());
    assert!(run(&first, &["first.pdf"]).is_empty());
    std::fs::write(dir.path().join("other.snxout"), "").unwrap();
    let second = Layout {
        job: dir.path().join("other.snxout"),
        ..first.clone()
    };
    assert!(run(&second, &["second.pdf"]).is_empty());
    assert!(dir.path().join("out").join("first.pdf").is_file());
}

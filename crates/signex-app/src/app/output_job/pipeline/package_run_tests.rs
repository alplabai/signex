//! A package run as a person sees it: the bytes and names it writes, the
//! order it writes and refuses in, and what Clear does with a list it cannot
//! read. Rules: docs/OUTPUT_JOBS.md, "Package".

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use signex_i18n::{MessageId, ids};
use signex_types::output_job::OutputGroup;

use super::super::pipeline_tests::tree;
use super::super::write::WrittenOutput;
use super::test_package::package_for_parity;
use super::{Layout, Packaged};
use crate::app::handlers::menu::export::job_outputs::JobFile;

/// A project folder whose own name is not a dot name.
fn project_dir() -> tempfile::TempDir {
    tempfile::Builder::new()
        .prefix("proj")
        .tempdir()
        .expect("a temp folder")
}

/// A run into `out` below `project`, nothing grouped, zipped or cleared.
fn into_out(project: &Path) -> Layout {
    std::fs::write(project.join("fab.snxout"), "").expect("the job file");
    Layout {
        project_dir: project.to_path_buf(),
        job_dir: project.to_path_buf(),
        folder: project.join("out"),
        release: None,
        groups: None,
        zip: false,
        clear: false,
        job: project.join("fab.snxout"),
        written_lists: None,
    }
}

fn file(output: &str, name: &str) -> JobFile {
    JobFile {
        output: output.into(),
        file: name.into(),
        bytes: format!("bytes of {name}").into_bytes(),
    }
}

fn written(output: &str, files: &[&str]) -> WrittenOutput {
    WrittenOutput {
        name: output.into(),
        files: files.iter().map(ToString::to_string).collect(),
    }
}

fn read_only(path: PathBuf) {
    std::fs::write(&path, "kept").expect("a file");
    let mut permissions = std::fs::metadata(&path).expect("its mode").permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(path, permissions).expect("read-only");
}

fn refused(layout: &Layout, files: &[&str]) -> Option<MessageId> {
    let files = files.iter().map(|name| file("PDF", name)).collect();
    package_for_parity(layout, files)
        .expect_err("the run is refused")
        .id()
}

/// Two outputs in group folders and a zip beside a release folder: every
/// name, every byte and the report.
#[test]
fn a_grouped_zipped_release_writes_these_files_and_bytes() {
    let dir = project_dir();
    let groups = BTreeMap::from([
        ("PDF".to_string(), OutputGroup::Documentation),
        ("BOM".to_string(), OutputGroup::Reports),
    ]);
    let layout = Layout {
        release: Some("ProjectA-A-2026-12-28".into()),
        groups: Some(groups),
        zip: true,
        ..into_out(dir.path())
    };
    let base = dir.path().join("out");
    std::fs::create_dir_all(base.join("ProjectA-A-2026-12-28")).expect("an earlier release");
    let pdf = format!("{}/a.pdf", OutputGroup::Documentation.folder());
    let bom = format!("{}/a.csv", OutputGroup::Reports.folder());
    let gerber = format!("{}/a.gbr", OutputGroup::Reports.folder());

    let files = vec![
        file("PDF", "a.pdf"),
        file("BOM", "a.csv"),
        file("BOM", "a.gbr"),
    ];
    let packaged = package_for_parity(&layout, files).expect("written");

    let release = "ProjectA-A-2026-12-28-2";
    let zip = signex_output::job::zip_files([
        (pdf.as_str(), b"bytes of a.pdf".as_slice()),
        (bom.as_str(), b"bytes of a.csv".as_slice()),
        (gerber.as_str(), b"bytes of a.gbr".as_slice()),
    ])
    .expect("a zip builds");
    let expected = BTreeMap::from([
        (format!("{release}/{pdf}"), b"bytes of a.pdf".to_vec()),
        (format!("{release}/{bom}"), b"bytes of a.csv".to_vec()),
        (format!("{release}/{gerber}"), b"bytes of a.gbr".to_vec()),
        (format!("{release}.zip"), zip),
    ]);
    assert_eq!(tree(&base), expected);
    let report = Packaged {
        folder: base.join(release),
        outputs: vec![
            written("PDF", &[pdf.as_str()]),
            written("BOM", &[bom.as_str(), gerber.as_str()]),
        ],
        zip: Some(format!("{release}.zip")),
        removed: Vec::new(),
        viewable: vec![gerber],
        warnings: Vec::new(),
        unfinished: None,
    };
    assert_eq!(packaged, report);
}

/// The files land in the order of the outputs and the zip last: a file that
/// cannot be replaced stops the run there, with the ones before it written.
#[test]
fn a_run_stops_at_the_first_file_it_cannot_write() {
    let dir = project_dir();
    let layout = Layout {
        zip: true,
        ..into_out(dir.path())
    };
    let out = dir.path().join("out");
    std::fs::create_dir(&out).expect("a folder");
    read_only(out.join("b.pdf"));

    let files = vec![
        file("PDF", "c.pdf"),
        file("PDF", "b.pdf"),
        file("PDF", "a.pdf"),
    ];
    let stopped = package_for_parity(&layout, files).expect("a part-way result");

    let on_disk = tree(&out);
    assert_eq!(on_disk["c.pdf"], b"bytes of c.pdf");
    assert_eq!(on_disk["b.pdf"], b"kept");
    assert!(!on_disk.contains_key("a.pdf"), "{:?}", on_disk.keys());
    assert!(!dir.path().join("out.zip").exists(), "no zip after a stop");
    assert_eq!(stopped.outputs, [written("PDF", &["c.pdf"])]);
    assert_eq!(stopped.zip, None);
    let why = stopped.unfinished.expect("stopped");
    assert_eq!(why.id(), Some(ids::OUTPUT_JOB_PACKAGE_WRITE_FAILED));
}

/// With two things wrong, the run says the one it checks first.
#[test]
fn refusals_are_said_in_this_order() {
    let dir = project_dir();
    let project = dir.path();
    let base = into_out(project);
    let assets = project.join("assets");
    std::fs::create_dir_all(project.join("out").join("a.pdf")).expect("a folder at a name");

    // Every release name taken, then a bad file name.
    let taken = Layout {
        release: Some("rel".into()),
        folder: project.join("taken"),
        ..base.clone()
    };
    for name in signex_types::output_job::release_candidates("rel") {
        std::fs::create_dir_all(taken.folder.join(name)).expect("a release folder");
    }
    assert_eq!(
        refused(&taken, &["../x.pdf"]),
        Some(ids::OUTPUT_JOB_PACKAGE_RELEASE_FULL)
    );
    // A bad file name, then a folder Clear may not run in.
    let cleared = Layout {
        folder: assets.clone(),
        clear: true,
        ..base.clone()
    };
    assert_eq!(
        refused(&cleared, &["../x.pdf"]),
        Some(ids::OUTPUT_JOB_PACKAGE_NOT_A_FILE_NAME)
    );
    // The folder Clear may not run in, then a folder no run writes in.
    assert_eq!(
        refused(&cleared, &["x.pdf"]),
        Some(ids::OUTPUT_JOB_PACKAGE_CLEAR_REFUSED)
    );
    // The folder of the run, then what is at its files' names.
    let owned = Layout {
        folder: assets,
        ..base.clone()
    };
    assert_eq!(
        refused(&owned, &["a.pdf"]),
        Some(ids::OUTPUT_JOB_PACKAGE_OWNED_FOLDER)
    );
    // What is at a file's name, then the zip's.
    let zipped = Layout {
        zip: true,
        ..base.clone()
    };
    std::fs::create_dir(project.join("out.zip")).expect("a folder at the zip's name");
    let at = package_for_parity(&zipped, vec![file("PDF", "a.pdf")]).expect_err("refused");
    let named = super::refusals::is_a_folder(&project.join("out").join("a.pdf"));
    assert_eq!(at, named);
    let at = package_for_parity(&zipped, vec![file("PDF", "b.pdf")]).expect_err("refused");
    assert_eq!(at, super::refusals::is_a_folder(&project.join("out.zip")));
    assert!(!project.join("out").join("b.pdf").exists(), "nothing wrote");
}

/// A list that cannot be read deletes nothing, and the run warns.
#[test]
fn a_list_that_cannot_be_read_deletes_nothing_and_warns() {
    let dir = project_dir();
    let lists = tempfile::tempdir().expect("a temp folder");
    let layout = Layout {
        clear: true,
        written_lists: Some(lists.path().to_path_buf()),
        ..into_out(dir.path())
    };
    package_for_parity(&layout, vec![file("PDF", "old.pdf")]).expect("written");
    for list in std::fs::read_dir(lists.path()).expect("the lists") {
        std::fs::write(list.expect("a list").path(), [0xff, 0xfe]).expect("not text");
    }

    let packaged = package_for_parity(&layout, vec![file("PDF", "new.pdf")]).expect("written");

    assert!(packaged.removed.is_empty(), "{:?}", packaged.removed);
    assert!(packaged.unfinished.is_none());
    let warned: Vec<_> = packaged.warnings.iter().map(|why| why.id()).collect();
    assert_eq!(warned, [Some(ids::OUTPUT_JOB_PACKAGE_WRITTEN_LIST_UNREAD)]);
    assert!(dir.path().join("out").join("old.pdf").is_file());
}

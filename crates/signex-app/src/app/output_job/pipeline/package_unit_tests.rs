//! #3247: Package's refusals are catalog messages, and a file on disk is
//! judged by its real name, so an alias of a kept file (a link, an 8.3
//! short name on Windows) is never replaced.

use std::path::Path;

use signex_i18n::{MessageId, ids};

use super::super::Layout;
use super::super::disk::LocalDisk;
use super::write_package;
use crate::app::handlers::menu::export::job_outputs::JobFile;

/// The job and its files in `project`, nothing grouped, zipped or cleared.
fn layout(project: &Path) -> Layout {
    Layout {
        project_dir: project.to_path_buf(),
        job_dir: project.to_path_buf(),
        folder: project.to_path_buf(),
        release: None,
        groups: None,
        zip: false,
        clear: false,
        job: project.join("fab.snxout"),
        written_lists: None,
    }
}

fn pdf(file: &str) -> JobFile {
    JobFile {
        output: "PDF".into(),
        file: file.into(),
        bytes: b"%PDF".to_vec(),
    }
}

fn refused(layout: &Layout, files: &[&str]) -> Option<MessageId> {
    let files = files.iter().map(|&file| pdf(file)).collect();
    write_package(&LocalDisk, &LocalDisk, layout, files)
        .unwrap_err()
        .id()
}

/// A project folder whose own name is not a dot name (a default temporary
/// folder's is), so the zip named after it is not one either.
fn project_dir() -> tempfile::TempDir {
    tempfile::Builder::new().prefix("proj").tempdir().unwrap()
}

/// Every refusal Package adds for a job file names a catalog id, so it is
/// said in the user's language, not built as English text.
#[test]
fn a_package_refusal_is_a_catalog_message() {
    let dir = project_dir();
    let project = dir.path();
    std::fs::create_dir_all(project.join("out")).unwrap();
    std::fs::write(project.join("out").join("ProjectA.snxprj"), "{}").unwrap();
    let base = layout(project);
    assert_eq!(
        refused(&base, &["ProjectA.snxprj"]),
        Some(ids::OUTPUT_JOB_PACKAGE_KEPT_NAME)
    );
    assert_eq!(
        refused(&base, &["../x.pdf"]),
        Some(ids::OUTPUT_JOB_PACKAGE_NOT_A_FILE_NAME)
    );
    assert_eq!(
        refused(&base, &["a.pdf", "A.PDF"]),
        Some(ids::OUTPUT_JOB_PACKAGE_SAME_FILE)
    );
    let assets = Layout {
        folder: project.join("assets"),
        ..base.clone()
    };
    assert_eq!(
        refused(&assets, &["a.pdf"]),
        Some(ids::OUTPUT_JOB_PACKAGE_OWNED_FOLDER)
    );
    let release = Layout {
        release: Some("../x".into()),
        ..base.clone()
    };
    assert_eq!(
        refused(&release, &["a.pdf"]),
        Some(ids::OUTPUT_JOB_PACKAGE_RELEASE_NOT_PLAIN)
    );
    let clear = Layout {
        folder: project.join("out"),
        clear: true,
        ..base.clone()
    };
    assert_eq!(
        refused(&clear, &["a.pdf"]),
        Some(ids::OUTPUT_JOB_PACKAGE_CLEAR_REFUSED)
    );
    let zip = Layout {
        zip: true,
        ..base.clone()
    };
    let zip_name = format!("{}.zip", project.file_name().unwrap().to_string_lossy());
    assert_eq!(
        refused(&zip, &[zip_name.as_str()]),
        Some(ids::OUTPUT_JOB_PACKAGE_ZIP_CLASH)
    );
    assert!(!project.join("a.pdf").exists(), "nothing is written");
}

/// A name ending in a dot or a space is not a file name: Windows drops
/// them, so `ProjectA.snxprj.` would replace the project file.
#[test]
fn a_file_name_ending_in_a_dot_or_a_space_is_refused() {
    let dir = project_dir();
    std::fs::write(dir.path().join("ProjectA.snxprj"), "{}").unwrap();
    let base = layout(dir.path());
    for file in ["ProjectA.snxprj.", "main.snxsch. ", "report.pdf."] {
        assert_eq!(
            refused(&base, &[file]),
            Some(ids::OUTPUT_JOB_PACKAGE_NOT_A_FILE_NAME),
            "{file:?}"
        );
    }
    let project = std::fs::read_to_string(dir.path().join("ProjectA.snxprj")).unwrap();
    assert_eq!(project, "{}");
}

/// `out/report.pdf` is a link to the project file: its real name is a
/// Signex document, so the run is refused and the link and the project
/// file stay as they are.
#[cfg(unix)]
#[test]
fn a_file_whose_real_name_is_a_signex_document_is_refused() {
    let dir = project_dir();
    let project = dir.path();
    std::fs::write(project.join("ProjectA.snxprj"), "{}").unwrap();
    let out = project.join("out");
    std::fs::create_dir(&out).unwrap();
    let link = out.join("report.pdf");
    std::os::unix::fs::symlink(project.join("ProjectA.snxprj"), &link).unwrap();
    let into_out = Layout {
        folder: out.clone(),
        ..layout(project)
    };
    assert_eq!(
        refused(&into_out, &["report.pdf"]),
        Some(ids::OUTPUT_JOB_PACKAGE_KEPT_ON_DISK)
    );
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    let text = std::fs::read_to_string(project.join("ProjectA.snxprj")).unwrap();
    assert_eq!(text, "{}");
}

/// The short name of a `.git` gitfile on Windows (`GIT~1` when the volume
/// keeps 8.3 names) passes the name check; its real name does not. Skipped
/// when the volume gives no short name.
#[cfg(windows)]
#[test]
fn an_output_named_by_the_short_name_of_the_gitfile_is_refused() {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let dir = project_dir();
    let gitfile = dir.path().join(".git");
    let text = "gitdir: C:/repo/.git/worktrees/proj\n";
    std::fs::write(&gitfile, text).unwrap();
    let long: Vec<u16> = gitfile.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut short = vec![0u16; 1024];
    // SAFETY: `long` is NUL-terminated and `short` holds `short.len()` units.
    let len = unsafe {
        windows_sys::Win32::Storage::FileSystem::GetShortPathNameW(
            long.as_ptr(),
            short.as_mut_ptr(),
            short.len() as u32,
        )
    } as usize;
    if len == 0 || len >= short.len() {
        return;
    }
    let short = std::path::PathBuf::from(std::ffi::OsString::from_wide(&short[..len]));
    let Some(name) = short.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return;
    };
    if name.starts_with('.') {
        return;
    }
    assert_eq!(
        refused(&layout(dir.path()), &[name.as_str()]),
        Some(ids::OUTPUT_JOB_PACKAGE_KEPT_ON_DISK),
        "{name}"
    );
    assert_eq!(std::fs::read_to_string(&gitfile).unwrap(), text);
}

//! #4315: an Output Job's folder, resolved against the job file, is
//! refused as the folder exports refuse theirs (#4287) before anything is
//! written (`Signex::refuse_job_folder`), with the reserved-place rule on
//! the part below the job file only.

use super::package_tests::{pdf_into, run};
use super::pipeline_tests::write_job;
use super::tests::{project_app, refusal};
use crate::app::command::CommandOutcome;
use crate::app::handlers::menu::export::tests::{names_in, open_library_in};

/// A folder below a document's name is refused, and nothing is written.
#[test]
fn a_job_folder_below_a_document_is_refused_and_nothing_is_written() {
    for folder in ["Board.snxpcb/out", "parts.SNXLIB/out"] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = project_app(dir.path());
        let job = write_job(dir.path(), &pdf_into(folder, |_| {}));
        let before = names_in(dir.path());
        let said = refusal(&run(&mut app, &job));
        assert!(
            said.contains("inside a Signex document"),
            "{folder}: {said}"
        );
        assert_eq!(names_in(dir.path()), before, "{folder}: nothing is made");
    }
}

/// A folder in a known library's place is refused: inside one of its
/// kind folders, or its own folder.
#[test]
fn a_job_folder_in_a_known_library_place_is_refused() {
    for folder in ["Lib/footprints/gerbers", "Lib/symbols", "Lib"] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = project_app(dir.path());
        let library = dir.path().join("Lib");
        open_library_in(&mut app, &library);
        let job = write_job(dir.path(), &pdf_into(folder, |_| {}));
        let said = refusal(&run(&mut app, &job));
        assert!(said.contains("a place of the library"), "{folder}: {said}");
        assert_eq!(names_in(&library), ["Lib.snxlib"], "{folder}");
    }
}

/// The reserved-place rule judges only the folder below the job file: a
/// parent folder named `.git` does not stop the run.
#[test]
fn a_job_under_a_parent_with_a_reserved_name_is_written() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join(".git").join("proj");
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = project_app(&dir);
    let job = write_job(&dir, &pdf_into("out", |_| {}));
    let outcome = run(&mut app, &job);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert!(dir.join("out").join("ProjectA.pdf").is_file());
}

/// With no release folder the zip goes beside the run's folder, so a zip
/// that would land in a library's own folder (`Lib/Outputs.zip`) is refused
/// and nothing is written; with a release folder it goes inside the run's
/// folder and the run is written.
#[test]
fn a_zip_beside_the_folder_in_a_library_place_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(dir.path());
    let library = dir.path().join("Lib");
    open_library_in(&mut app, &library);
    let job = write_job(dir.path(), &pdf_into("Lib/Outputs", |p| p.zip = true));
    let said = refusal(&run(&mut app, &job));
    assert!(said.contains("a place of the library"), "{said}");
    assert_eq!(names_in(&library), ["Lib.snxlib"]);
    let released = pdf_into("Lib/Outputs", |p| {
        p.zip = true;
        p.release_folder = true;
    });
    let job = write_job(dir.path(), &released);
    let outcome = run(&mut app, &job);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(names_in(&library), ["Lib.snxlib", "Outputs"]);
}

/// A job whose folder is the job file's own (`folder = ""`) in a project
/// folder that is also a library's own folder (`<Name>/<Name>.snxlib`) is
/// written: that folder is the open project's, not the library's (#4313),
/// while the library's kind folders stay refused.
#[test]
fn the_jobs_own_folder_that_is_also_the_projects_folder_is_written() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("Lib");
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = project_app(&dir);
    open_library_in(&mut app, &dir);
    let job = write_job(&dir, &pdf_into("", |_| {}));
    let outcome = run(&mut app, &job);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert!(dir.join("ProjectA.pdf").is_file());
    let job = write_job(&dir, &pdf_into("symbols", |_| {}));
    let said = refusal(&run(&mut app, &job));
    assert!(said.contains("a place of the library"), "{said}");
    assert!(!dir.join("symbols").exists());
}

/// A folder beside a library, or one only named like a document, is
/// written.
#[test]
fn a_job_folder_beside_a_library_or_only_named_like_a_document_is_written() {
    for folder in ["out", "out.snx_backup", "Lib/Outputs"] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = project_app(dir.path());
        // A project library beside the job file, and one in its own folder.
        open_library_in(&mut app, dir.path());
        open_library_in(&mut app, &dir.path().join("Lib"));
        let job = write_job(dir.path(), &pdf_into(folder, |_| {}));
        let outcome = run(&mut app, &job);
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{folder}: {outcome:?}"
        );
        assert!(
            dir.path().join(folder).join("ProjectA.pdf").is_file(),
            "{folder}"
        );
    }
}

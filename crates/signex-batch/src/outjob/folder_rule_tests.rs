//! #4315: `outjob` refuses the folders the app's Output Job refuses, from
//! the path and the project file alone: a folder named as a Signex document
//! or below one, and a place of a library the project file lists, for the
//! job's folder, `--out` and the folder a zip goes beside.

use super::tests::{NET, flat_with, job_text, json, nothing_written, run_flat, stderr};
use crate::exit::ExitStatus;
use crate::testing::MemoryFiles;

const PROJECT: &str = "/work/p/flat.snxprj";

/// The flat fixture with `job` as its job, its project file listing the
/// project library `Lib/Lib.snxlib`.
fn with_library(job: &str) -> MemoryFiles {
    let text = include_str!("../../tests/fixtures/flat/flat.snxprj");
    let none = r#""libraries": []"#;
    assert!(text.contains(none), "the fixture lists no library");
    let listed = r#""libraries": [{ "path": "Lib/Lib.snxlib", "kind": "project_local" }]"#;
    flat_with(job).with(PROJECT, text.replace(none, listed))
}

/// The job writing the netlist into `folder`, with profile lines `lines`.
fn net_into(folder: &str, lines: &str) -> String {
    let lines = format!("validate = false\n{lines}");
    job_text(
        &format!("folder = \"{folder}\"\n"),
        &[NET],
        Some(("\"Nets\"", &lines)),
    )
}

fn refused(files: &MemoryFiles, out: Option<&str>, why: &str) {
    let outcome = run_flat(files, out);
    assert_eq!(outcome.status, ExitStatus::Usage, "{:?}", outcome.stderr);
    let said = stderr(&outcome);
    assert!(said.contains(why), "{said}");
    nothing_written(files);
}

#[test]
fn a_folder_named_as_or_below_a_document_is_refused() {
    let named = flat_with(&net_into("Board.snxpcb", ""));
    refused(&named, None, "is a Signex document");
    let below = flat_with(&net_into("Board.snxpcb/out", ""));
    refused(&below, None, "inside a Signex document");
    let out = flat_with(&net_into("out", ""));
    refused(&out, Some("p/parts.SNXLIB/out"), "inside a Signex document");
}

#[test]
fn a_place_of_a_listed_library_is_refused() {
    for folder in ["Lib/footprints/gerbers", "Lib"] {
        refused(
            &with_library(&net_into(folder, "")),
            None,
            "a place of the library Lib",
        );
    }
    let out = with_library(&net_into("out", ""));
    refused(&out, Some("p/Lib/symbols"), "a place of the library Lib");
}

/// With no release folder the zip goes beside the folder: `Lib/Outputs.zip`
/// would land in the library's own folder, so the run is refused.
#[test]
fn a_zip_beside_the_folder_in_a_library_place_is_refused() {
    let files = with_library(&net_into("Lib/Outputs", "zip = true\n"));
    refused(&files, None, "a place of the library Lib");
}

/// A folder beside a listed library, or only named like a document, is
/// written; so is a zip that goes inside a release folder.
#[test]
fn a_folder_beside_a_library_or_only_named_like_a_document_is_written() {
    for (folder, lines) in [
        ("Lib/Outputs", ""),
        ("Lib/Outputs", "zip = true\nrelease_folder = true\n"),
        ("out.snx_backup", ""),
    ] {
        let files = with_library(&net_into(folder, lines));
        json(&run_flat(&files, None));
        assert!(!files.written().is_empty(), "{folder}");
    }
}

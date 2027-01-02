//! What a Save Project As carries beyond the project's list (its open
//! block diagram, notebook and Export Job with unsaved edits), and that it
//! says the folder's other files stay. Its shared and global libraries are
//! the files the original names.

use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};
use signex_library::{Footprint, FootprintFile, FpGrid};
use signex_notebook::NotebookDocument;
use signex_types::project::parse_project;

use super::plan::plan_copy;
use super::tests::{newer_project, put};
use super::write::{CopyOutcome, others_stay, write_copy};
use crate::app::FootprintDocument;
use crate::app::core::block_diagram_editor::BlockDiagramEditor;
use crate::app::handlers::menu::export::tests::app_workspace;

#[test]
fn unsaved_diagrams_notebooks_and_export_jobs_are_in_the_copy() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("ProjectA");
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");
    put(&dir.join("a.snxsch"), b"sheet a");
    let mut app = app_workspace(&dir.to_string_lossy(), &["a.snxsch"]);
    let id = app.document_state.projects[0].id;
    let diagram = dir.join("flow.snxblk");
    let job = dir.join("fab.snxout");
    let notebook = dir.join("notebook").join("design.snxnbk");
    let docs = &mut app.document_state;
    (docs.block_diagrams.editors).insert(
        diagram.clone(),
        BlockDiagramEditor::created(Default::default()),
    );
    docs.set_output_job(job.clone(), Some(Default::default()));
    let mut text = NotebookDocument::reading(notebook.clone());
    text.open_text("+++\nformat = \"snxnbk/1\"\n+++\n= Power\n")
        .expect("a notebook");
    text.body = Some("= Edited\n".into());
    docs.notebooks.insert(id, text);
    for path in [&diagram, &job, &notebook] {
        docs.mark_document_dirty(path);
    }

    let data = &app.document_state.projects[0].data;
    let unsaved = app.unsaved_copies(data, &dir).expect("they encode");
    let source = dir.join("ProjectA.snxprj");
    let plan = plan_copy(data, &source, "Copy", &out, unsaved).expect("plan");
    let said = others_stay(&dir);
    // `write_copy` is called directly, so its line is logged on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let CopyOutcome::Written(_) = write_copy(&plan).expect("the copy") else {
        panic!("nothing to agree to");
    };

    let copy = out.join("Copy");
    let kept = fs::read_to_string(copy.join("notebook/design.snxnbk")).expect("the notebook");
    assert!(kept.contains("= Edited"), "{kept}");
    let kept = fs::read_to_string(copy.join("flow.snxblk")).expect("the diagram");
    signex_types::block_diagram::parse_block_diagram(&kept).expect("a block diagram");
    let kept = fs::read_to_string(copy.join("fab.snxout")).expect("the job");
    signex_types::output_job::parse_output_job(&kept).expect("an export job");
    assert!(!diagram.exists(), "the original folder is only read");
    assert_eq!(caught.count(&said), 1, "{said}");
}

/// #4576: a footprint file whose snap grids alone changed is carried with
/// them, and with the time of the copy.
#[test]
fn a_footprint_with_changed_grids_alone_is_stamped_in_the_copy() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (dir, _) = newer_project(tmp.path());
    let data = parse_project(&dir.join("P.snxprj")).expect("parse");
    let path = dir.join("libs/footprints/f.snxfpt");
    let long_ago = chrono::DateTime::from_timestamp(0, 0).expect("a time");
    let mut file = FootprintFile::from_footprint(Footprint::empty("F"));
    file.updated = long_ago;
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let mut editor = FootprintDocument::new(path.clone(), file);
    assert!(!editor.is_dirty(), "as its file");
    let grids = vec![FpGrid::base(), FpGrid::base()];
    editor.draft.file.grids.clone_from(&grids);
    editor.mark_dirty();
    let docs = &mut app.document_state;
    docs.footprint_editors.insert(path.clone(), editor);
    docs.mark_document_dirty(&path);

    let unsaved = app.unsaved_copies(&data, &dir).expect("they encode");
    let [(rel, bytes)] = unsaved.as_slice() else {
        panic!("the footprint alone is unsaved");
    };
    assert_eq!(dir.join(rel), path);
    let copy = FootprintFile::from_bytes(bytes).expect("it reads");
    assert_eq!(copy.grids, grids);
    assert!(copy.updated > long_ago, "{}", copy.updated);
}

/// #4217 (Caner, 2026-12-30): the copy writes a relative shared or global
/// library as the full path it names from the original's folder; read from
/// the copy's folder it would name another library. A project-local, an
/// absolute and a `C:\…` entry stay as written. The rewrite is on purpose,
/// so a newer-minor copy's key check does not name it.
#[test]
fn a_relative_shared_or_global_library_is_written_as_its_full_path() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (dir, on_disk) = newer_project(tmp.path());
    let absolute = tmp.path().join("elsewhere").join("A.snxlib");
    let mut value: Value = serde_json::from_str(&on_disk).expect("json");
    let libraries = value["libraries"].as_array_mut().expect("a list");
    libraries.extend([
        json!({"path": "../common/Power.snxlib", "kind": "shared"}),
        json!({"path": "G.snxlib", "kind": "global"}),
        json!({"path": absolute, "kind": "shared"}),
        json!({"path": "C:\\Libs\\W.snxlib", "kind": "shared"}),
    ]);
    let prj = dir.join("P.snxprj");
    put(&prj, &serde_json::to_vec_pretty(&value).expect("json"));
    let data = parse_project(&prj).expect("parse");
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");

    let plan = plan_copy(&data, &prj, "Copy", &out, Vec::new()).expect("plan");
    let CopyOutcome::Written(written) = write_copy(&plan).expect("the copy") else {
        panic!("the rewrite is not a key the copy drops");
    };

    let copy = parse_project(&written).expect("the copy parses");
    let stored: Vec<PathBuf> = (copy.libraries.iter())
        .map(|entry| entry.path.clone())
        .collect();
    assert_eq!(
        stored,
        [
            PathBuf::from("libs/L.snxlib"),
            tmp.path().join("common").join("Power.snxlib"),
            dir.join("G.snxlib"),
            absolute,
            PathBuf::from("C:\\Libs\\W.snxlib"),
        ]
    );
    // The copy mounts the shared and global libraries the original mounts.
    let files = |project: &signex_types::project::ProjectData| -> Vec<PathBuf> {
        (project.libraries[1..4].iter())
            .map(|entry| project.resolve_library_path(entry))
            .collect()
    };
    assert_eq!(files(&copy), files(&data));
}

/// Review of #4217: on Windows a full path another host wrote (`/opt/…`,
/// rooted but with no drive) is not rewritten onto the copy's drive; the
/// copy keeps its text, as a mixed-OS team needs.
#[cfg(windows)]
#[test]
fn a_rooted_shared_library_with_no_drive_is_written_as_stored() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (dir, on_disk) = newer_project(tmp.path());
    let mut value: Value = serde_json::from_str(&on_disk).expect("json");
    let libraries = value["libraries"].as_array_mut().expect("a list");
    libraries.push(json!({"path": "/opt/libs/X.snxlib", "kind": "shared"}));
    let prj = dir.join("P.snxprj");
    put(&prj, &serde_json::to_vec_pretty(&value).expect("json"));
    let data = parse_project(&prj).expect("parse");
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");

    let plan = plan_copy(&data, &prj, "Copy", &out, Vec::new()).expect("plan");
    let CopyOutcome::Written(written) = write_copy(&plan).expect("the copy") else {
        panic!("nothing is dropped");
    };

    let copy: Value = serde_json::from_slice(&fs::read(&written).expect("read")).expect("json");
    assert_eq!(copy["libraries"][1]["path"], json!("/opt/libs/X.snxlib"));
}

//! What a Save Project As carries beyond the project's list (its open
//! block diagram, notebook and Export Job with unsaved edits), and what it
//! names as left behind.

use std::fs;
use std::path::PathBuf;

use signex_notebook::NotebookDocument;

use super::plan::plan_copy;
use super::tests::put;
use super::write::{CopyOutcome, left_behind, write_copy};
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
}

#[test]
fn what_the_copy_leaves_behind_is_named_folder_by_folder() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path();
    for file in [
        "P.snxprj",
        "a.snxsch",
        "notes.txt",
        "sub/b.snxsch",
        "sub/c.txt",
        "gerbers/top.gbr",
        "gerbers/bottom.gbr",
    ] {
        put(&dir.join(file), b"x");
    }
    let copied = ["P.snxprj", "a.snxsch", "sub/b.snxsch"].map(PathBuf::from);

    let left = left_behind(dir, &copied).expect("the folder reads");

    let expected = ["gerbers", "notes.txt", "sub/c.txt"].map(PathBuf::from);
    assert_eq!(left, expected);
}

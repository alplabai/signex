//! #3080 review: a run while an agent is served runs only the cells of
//! files whose place resolves inside the project. The cells of a chapter
//! the person's tab read through a link out of the project, or of one gone
//! since, are left out; a person's run keeps them all.

use std::path::Path;

use signex_notebook::cell::{PythonCell, Trigger};

use super::jobs::RunJob;

fn cell(file: &str, label: &str) -> PythonCell {
    PythonCell {
        file: file.into(),
        label: label.into(),
        line: 1,
        source_line: 2,
        source: "print(1)\n".into(),
    }
}

fn job(project_dir: &Path, confine: Option<&crate::app::document_ids::ConfineRoots>) -> RunJob {
    RunJob {
        project_dir: project_dir.to_path_buf(),
        cells: vec![
            cell("design.snxnbk", "main"),
            cell("chapters/in.snxnbk", "inside"),
            cell("chapters/out.snxnbk", "linked"),
            cell("chapters/gone.snxnbk", "gone"),
        ],
        trigger: Trigger::All,
        design: None,
        limits: signex_cell_runtime::CellLimits::default(),
        stop: signex_cell_runtime::StopFlag::new(),
        data_dir: None,
        protected: Vec::new(),
        checked: None,
        confine: confine.cloned(),
    }
}

fn labels(cells: &[PythonCell]) -> Vec<&str> {
    cells.iter().map(|cell| cell.label.as_str()).collect()
}

#[test]
fn a_confined_run_leaves_out_the_cells_of_a_chapter_linked_out() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let folder = dir.path().join("notebook");
    std::fs::create_dir_all(folder.join("chapters")).unwrap();
    std::fs::write(folder.join("design.snxnbk"), "").unwrap();
    std::fs::write(folder.join("chapters/in.snxnbk"), "").unwrap();
    std::fs::write(outside.path().join("k.snxnbk"), "").unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("k.snxnbk"),
        folder.join("chapters/out.snxnbk"),
    )
    .unwrap();
    let person = job(dir.path(), None).cells_inside();
    assert_eq!(labels(&person), ["main", "inside", "linked", "gone"]);
    let roots = crate::app::document_ids::ConfineRoots::folder(dir.path());
    let agent = job(dir.path(), Some(&roots)).cells_inside();
    assert_eq!(labels(&agent), ["main", "inside"]);
}

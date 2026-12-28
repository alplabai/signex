//! #3080 review: a run while an agent is served runs only the cells of
//! files whose place resolves inside the project. The cells of a chapter
//! the person's tab read through a link out of the project, or of one gone
//! since, are left out; a person's run keeps them all.

use std::path::Path;

use signex_cell_runtime::notebook_helpers;
use signex_notebook::cell::{PythonCell, RunInputs, Trigger, notebook_cells};

use super::jobs::RunJob;
use super::tests::app_with;
use crate::app::Signex;

fn cell(file: &str, label: &str) -> PythonCell {
    PythonCell {
        file: file.into(),
        label: label.into(),
        line: 1,
        source_line: 2,
        source: "print(1)\n".into(),
    }
}

fn job(project_dir: &Path, confine: Option<&Path>) -> RunJob {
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
        confine: confine.map(Path::to_path_buf),
        clock: crate::io_ports::Clock::System,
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
    let agent = job(dir.path(), Some(dir.path())).cells_inside();
    assert_eq!(labels(&agent), ["main", "inside"]);
}

/// The cells a run ran that started again, because the project changed
/// before it ran, once the call that asked for it was over.
fn ran_after_starting_again(serving: bool) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let cell = |label: &str| format!("#python(label: \"{label}\")[```python\nprint(1)\n```]\n");
    let chapter = outside.path().join("k.snxnbk");
    std::fs::write(&chapter, cell("linked")).unwrap();
    std::fs::create_dir(dir.path().join("notebook")).unwrap();
    std::os::unix::fs::symlink(&chapter, dir.path().join("notebook/out.snxnbk")).unwrap();
    let text = format!(
        "+++\nformat = \"snxnbk/1\"\n+++\n#import \"@signex/notebook:0.1.0\": *\n\
         #include \"out.snxnbk\"\n{}",
        cell("main")
    );
    let (mut app, id) = app_with(dir.path(), &text);
    let root = app.document_state.projects[0]
        .dir()
        .to_string_lossy()
        .into_owned();
    let cells = notebook_cells(&app.document_state.notebooks[&id].compile_sources()).0;
    let answer = |app: &mut Signex, inputs: &RunInputs| {
        let trust = &mut app.ui_state.notebook_tabs.cells.prefs.trust;
        trust.record_project(&root, inputs, true);
    };
    answer(&mut app, &RunInputs::of_cells(&cells));

    app.agent.serving = serving;
    let task = app.run_notebook_cells_by_label(id, None);
    app.agent.serving = false;
    std::fs::write(dir.path().join("notebook/helper.py"), "x = 1\n").unwrap();
    let helpers = notebook_helpers(dir.path()).expect("the helpers");
    answer(&mut app, &RunInputs::new(&cells, &helpers, String::new()));
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the run settles");

    let tab = &app.ui_state.notebook_tabs[&id].cells;
    assert_eq!(tab.generation, 2, "it started again");
    let report = tab.last_run.as_ref().expect("it ran");
    report.cells.iter().map(|cell| cell.label.clone()).collect()
}

#[test]
fn a_run_that_starts_again_keeps_what_the_first_one_was_given() {
    assert_eq!(ran_after_starting_again(true), ["main"]);
    assert_eq!(ran_after_starting_again(false), ["main", "linked"]);
}

//! Import .typ… refused (#3187): the Messages line keeps the whole notebook
//! path after the panel's 160-byte cut, and an import pressed while the
//! notebook is still being read is answered once the read lands.

use std::path::Path;

use signex_notebook::{NotebookLoad, Template};

use super::{NOTEBOOK, app_in, app_with_notebook, body, notebook_file, panel, settle};
use crate::app::{Message, NotebookMsg};
use crate::panels::AnnotationsMsg;
use crate::task_driver::TaskDriver;
use crate::test_scope::OwnLines;

/// The length of a notebook path in a macOS temp folder, plus margin.
const LONG_PATH_BYTES: usize = 90;

/// The Messages lines `caught` holds about Import .typ on the notebook `file`.
fn import_lines(caught: &OwnLines, file: &Path) -> Vec<String> {
    let file = file.display().to_string();
    let mut lines = caught.messages();
    lines.retain(|line| line.contains(&file) && line.contains("Import .typ"));
    lines
}

/// macOS CI: a temp folder there makes an 82-byte notebook path, and the
/// refusal line, cut at 160 bytes, lost the end of it. The project here
/// sits in a folder padded so its notebook path is 90 bytes.
#[test]
fn a_refused_import_names_a_long_notebook_path_whole() {
    let root = tempfile::tempdir().unwrap();
    let base = notebook_file(root.path()).display().to_string().len();
    assert!(base < LONG_PATH_BYTES, "the temp folder is short enough");
    let dir = root.path().join("p".repeat(LONG_PATH_BYTES - base - 1));
    std::fs::create_dir_all(&dir).expect("the project folder");
    assert_eq!(
        notebook_file(&dir).display().to_string().len(),
        LONG_PATH_BYTES
    );
    let (mut app, id, _answers) = app_in(&dir);
    panel(&mut app, AnnotationsMsg::RefreshRequested);
    panel(&mut app, AnnotationsMsg::NewNotebookPressed);
    settle(
        &mut app,
        Message::from(NotebookMsg::TemplatePicked {
            project_id: id,
            template: Template::DesignReport,
        }),
    );
    // The press is handled in `update`, on this thread.
    let caught = OwnLines::begin();
    panel(&mut app, AnnotationsMsg::ImportPressed);
    let said = import_lines(&caught, &notebook_file(&dir));
    assert_eq!(said.len(), 1, "one Messages line: {said:?}");
    assert!(said[0].contains("already holds a notebook"), "{}", said[0]);
}

/// Import .typ… pressed while the notebook file is still being read logs
/// nothing yet; once the read lands with a notebook it says why it did not
/// run, once, and keeps the notebook that was read.
#[test]
fn an_import_during_the_read_is_refused_once_the_read_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path());
    panel(&mut app, AnnotationsMsg::RefreshRequested);
    // The read the open starts is held in flight.
    let read = app.update(Message::from(NotebookMsg::OpenRequested {
        project: Some(id),
    }));
    assert_eq!(
        app.document_state.notebooks[&id].load,
        NotebookLoad::Reading
    );
    // The press and the read's outcome are handled on this thread.
    let caught = OwnLines::begin();
    panel(&mut app, AnnotationsMsg::ImportPressed);
    let file = notebook_file(dir.path());
    assert!(
        import_lines(&caught, &file).is_empty(),
        "nothing said while the read runs"
    );
    assert!(app.ui_state.notebook_tabs[&id].import_pending);
    TaskDriver::new()
        .settle(&mut app, read)
        .expect("the read lands");
    let said = import_lines(&caught, &file);
    assert_eq!(said.len(), 1, "one Messages line: {said:?}");
    assert!(said[0].contains("already holds a notebook"), "{}", said[0]);
    assert!(!app.ui_state.notebook_tabs[&id].import_pending);
    assert!(body(&app, id).contains("= Power stage"), "the read is kept");
    let on_disk = std::fs::read_to_string(&file).expect("the notebook");
    assert_eq!(on_disk, NOTEBOOK, "nothing written");
}

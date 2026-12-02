//! #3213, mockup row 195: fold per section in the code editor. A fold
//! hides lines from the editor only: edits, undo and redo land on the
//! whole body, the saved file is the unfolded text, and going to a hidden
//! line or an undo that touches one unfolds it.

use iced::widget::text_editor::{Action, Edit};

use super::NotebookMsg;
use super::tests::{app_with_notebook, body, is_dirty, notebook_file, send};
use crate::app::Signex;
use crate::app::state::ProjectId;

const HEADER: &str = "+++\nformat = \"snxnbk/1\"\n+++\n";
const BODY: &str = "#import \"@signex/notebook:0.1.0\": *\n\
    = Power\n\
    Power text one.\n\
    Power text two.\n\
    = Layout\n\
    Layout text.\n";

/// The body line of `= Power`, and the 1-based file lines of two others.
const POWER: usize = 1;
const FILE_LINE_POWER_TEXT: u32 = 6;
const FILE_LINE_LAYOUT_TEXT: u32 = 9;

fn fold(app: &mut Signex, id: ProjectId, heading: usize) {
    send(
        app,
        NotebookMsg::SectionFoldToggled {
            project_id: id,
            heading,
        },
    );
}

fn act(app: &mut Signex, id: ProjectId, action: Action) {
    send(
        app,
        NotebookMsg::TextActed {
            project_id: id,
            action,
        },
    );
}

fn go_to(app: &mut Signex, id: ProjectId, line: u32) {
    send(
        app,
        NotebookMsg::LinePicked {
            project_id: id,
            line,
        },
    );
}

fn shown(app: &Signex, id: ProjectId) -> String {
    let text = app.ui_state.notebook_tabs[&id].text.as_ref().expect("text");
    text.folds.editor(&text.content).text()
}

fn is_folded(app: &Signex, id: ProjectId) -> bool {
    let text = app.ui_state.notebook_tabs[&id].text.as_ref().expect("text");
    text.folds.is_folded(POWER)
}

#[test]
fn a_fold_hides_its_section_from_the_editor_and_changes_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &format!("{HEADER}{BODY}"));
    fold(&mut app, id, POWER);
    assert!(is_folded(&app, id));
    assert_eq!(
        shown(&app, id),
        "#import \"@signex/notebook:0.1.0\": *\n= Power\n= Layout\nLayout text.\n"
    );
    assert_eq!(body(&app, id), BODY, "the body keeps every line");
    assert!(!is_dirty(&app, id), "a fold is no edit");
    fold(&mut app, id, POWER);
    assert!(!is_folded(&app, id));
    assert_eq!(shown(&app, id), BODY);
}

#[test]
fn typing_above_and_below_a_fold_then_undo_and_redo_saves_the_unfolded_edit() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &format!("{HEADER}{BODY}"));
    fold(&mut app, id, POWER);
    act(&mut app, id, super::edit::typed('A'));
    go_to(&mut app, id, FILE_LINE_LAYOUT_TEXT);
    act(&mut app, id, super::edit::typed('B'));
    let edited = format!("A{}", BODY.replace("Layout text.", "BLayout text."));
    assert_eq!(body(&app, id), edited);
    assert!(
        is_folded(&app, id),
        "edits outside the section keep it folded"
    );
    assert!(!shown(&app, id).contains("Power text"));

    act(&mut app, id, Action::Edit(Edit::Undo));
    act(&mut app, id, Action::Edit(Edit::Undo));
    assert_eq!(body(&app, id), BODY);
    assert!(is_folded(&app, id));
    act(&mut app, id, Action::Edit(Edit::Redo));
    act(&mut app, id, Action::Edit(Edit::Redo));
    assert_eq!(body(&app, id), edited);
    assert!(is_folded(&app, id));

    send(&mut app, NotebookMsg::SavePressed { project_id: id });
    let written = std::fs::read_to_string(notebook_file(dir.path())).expect("written");
    assert_eq!(written, format!("{HEADER}{edited}"));
}

#[test]
fn an_undo_that_touches_a_hidden_line_unfolds_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &format!("{HEADER}{BODY}"));
    go_to(&mut app, id, FILE_LINE_POWER_TEXT);
    act(&mut app, id, super::edit::typed('x'));
    fold(&mut app, id, POWER);
    assert!(is_folded(&app, id), "the cursor moved to the heading");
    act(&mut app, id, Action::Edit(Edit::Undo));
    assert_eq!(body(&app, id), BODY);
    assert!(!is_folded(&app, id));
    assert_eq!(shown(&app, id), BODY);
}

#[test]
fn going_to_a_hidden_line_unfolds_its_section() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &format!("{HEADER}{BODY}"));
    fold(&mut app, id, POWER);
    go_to(&mut app, id, FILE_LINE_POWER_TEXT);
    assert!(!is_folded(&app, id));
    let text = app.ui_state.notebook_tabs[&id].text.as_ref().expect("text");
    assert_eq!(text.cursor(), (2, 0));
}

#[test]
fn a_heading_line_maps_to_its_shown_line_and_a_hidden_one_to_the_heading() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &format!("{HEADER}{BODY}"));
    fold(&mut app, id, POWER);
    let text = app.ui_state.notebook_tabs[&id].text.as_ref().expect("text");
    // A problem on a hidden line is drawn on the folded heading's line.
    assert_eq!(text.folds.shown_line(3), 1);
    assert_eq!(text.folds.shown_line(4), 2);
    assert_eq!(text.folds.text_line(2), 4);
}

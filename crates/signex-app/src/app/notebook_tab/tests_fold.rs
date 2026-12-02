//! #3213, mockup row 195: fold per section in the code editor. A fold
//! hides lines from the editor only: edits, undo and redo land on the
//! whole body, the saved file is the unfolded text, and going to a hidden
//! line or an undo that touches one unfolds it.

use std::sync::Arc;

use iced::widget::text_editor::{Action, Binding, Edit, Motion};

use super::NotebookMsg;
use super::tests::{app_with_notebook, body, is_dirty, notebook_file, send};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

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

/// The 1-based file line of `= Power`, and the folded section's text from
/// its heading to the next heading.
const FILE_LINE_POWER: u32 = 5;
const POWER_SECTION: &str = "= Power\nPower text one.\nPower text two.\n";

/// Fold `= Power` and select from its heading down to `= Layout` on the
/// shown text, as Shift+Down does.
fn select_across_the_fold(app: &mut Signex, id: ProjectId) {
    fold(app, id, POWER);
    go_to(app, id, FILE_LINE_POWER);
    act(app, id, Action::Select(Motion::Down));
    assert!(is_folded(app, id), "the selection keeps the fold");
}

/// The clipboard after `msg` runs as the runtime runs it.
fn clipboard_after(app: &mut Signex, msg: NotebookMsg) -> Option<String> {
    let task = app.update(Message::from(msg));
    let mut driver = crate::task_driver::TaskDriver::new();
    driver.settle(app, task).expect("the task settles");
    driver.clipboard_text().map(str::to_owned)
}

/// #3428: a Cut across a folded section puts on the clipboard exactly the
/// text it deletes, hidden lines included; pasting it back restores the
/// body, and so does Undo.
#[test]
fn a_cut_across_a_fold_puts_the_hidden_lines_on_the_clipboard() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &format!("{HEADER}{BODY}"));
    select_across_the_fold(&mut app, id);
    let cut = clipboard_after(&mut app, NotebookMsg::SelectionCut { project_id: id });
    assert_eq!(cut.as_deref(), Some(POWER_SECTION));
    assert_eq!(body(&app, id), BODY.replace(POWER_SECTION, ""));
    assert!(is_dirty(&app, id), "a cut is an edit");

    act(
        &mut app,
        id,
        Action::Edit(Edit::Paste(Arc::new(cut.expect("cut")))),
    );
    assert_eq!(body(&app, id), BODY, "the pasted text is the removed text");

    act(&mut app, id, Action::Edit(Edit::Undo));
    act(&mut app, id, Action::Edit(Edit::Undo));
    assert_eq!(body(&app, id), BODY, "undo restores the cut lines");
}

/// #3428: a Copy across a folded section copies the hidden lines too and
/// changes nothing.
#[test]
fn a_copy_across_a_fold_puts_the_hidden_lines_on_the_clipboard() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &format!("{HEADER}{BODY}"));
    select_across_the_fold(&mut app, id);
    let copied = clipboard_after(&mut app, NotebookMsg::SelectionCopied { project_id: id });
    assert_eq!(copied.as_deref(), Some(POWER_SECTION));
    assert_eq!(body(&app, id), BODY);
    assert!(!is_dirty(&app, id), "a copy is no edit");
    assert!(is_folded(&app, id));
}

/// With no selection a Cut writes nothing and deletes nothing, as the
/// editor's own Cut does.
#[test]
fn a_cut_with_no_selection_does_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), &format!("{HEADER}{BODY}"));
    fold(&mut app, id, POWER);
    let cut = clipboard_after(&mut app, NotebookMsg::SelectionCut { project_id: id });
    assert_eq!(cut, None);
    assert_eq!(body(&app, id), BODY);
}

/// The editor's Copy and Cut keys reach the tab only while a section is
/// folded; unfolded, and for every other key, the editor's binding stays.
#[test]
fn copy_and_cut_keys_reach_the_tab_only_while_folding() {
    let id = ProjectId::test_id(7);
    let copy = super::fold::clipboard_binding(Binding::Copy, true, id);
    assert!(matches!(
        copy,
        Binding::Custom(NotebookMsg::SelectionCopied { project_id }) if project_id == id
    ));
    let cut = super::fold::clipboard_binding(Binding::Cut, true, id);
    assert!(matches!(
        cut,
        Binding::Custom(NotebookMsg::SelectionCut { project_id }) if project_id == id
    ));
    assert!(matches!(
        super::fold::clipboard_binding(Binding::Copy, false, id),
        Binding::Copy
    ));
    assert!(matches!(
        super::fold::clipboard_binding(Binding::Cut, false, id),
        Binding::Cut
    ));
    assert!(matches!(
        super::fold::clipboard_binding(Binding::Paste, true, id),
        Binding::Paste
    ));
}

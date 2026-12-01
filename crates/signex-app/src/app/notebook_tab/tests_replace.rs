//! #3389: a programmatic write (a failing Measurement's Issue, a reference
//! fix, a cell label, measurement operands, Mark still valid) is one edit
//! of the editor that leaves the cursor and the selection where they were
//! in the text around the change.

use iced::advanced::text::Position;
use iced::widget::text_editor::{Action, Cursor, Edit};

use super::NotebookMsg;
use super::NotebookText;
use super::edit::replace_in_editor;
use super::tests::{app_with_notebook, body, send};

/// A text holding `body`, its cursor at `line`, `index`, selecting back to
/// `from` when given.
fn text_at(body: &str, line: usize, index: usize, from: Option<(usize, usize)>) -> NotebookText {
    let mut text = NotebookText::new(body);
    text.content.move_to(Cursor {
        position: Position { line, index },
        selection: from.map(|(line, index)| Position { line, index }),
    });
    text
}

fn cursor_of(text: &NotebookText) -> Cursor {
    text.content.cursor()
}

#[test]
fn lines_written_above_the_cursor_move_it_down_with_its_text() {
    let mut text = text_at("a\nbb\ncc\n", 2, 1, None);
    replace_in_editor(&mut text, "a\nnew one\nnew two\nbb\ncc\n");
    assert_eq!(text.body(), "a\nnew one\nnew two\nbb\ncc\n");
    assert_eq!(text.cursor(), (4, 1), "still after the first c");
    assert_eq!(cursor_of(&text).selection, None);
}

#[test]
fn a_write_below_the_cursor_leaves_it_alone() {
    let mut text = text_at("= A\nbody\n= B\n", 1, 2, None);
    replace_in_editor(&mut text, "= A\nbody\n= B\n#issue()\n");
    assert_eq!(text.cursor(), (1, 2));
}

#[test]
fn a_write_on_the_cursor_line_before_it_keeps_it_after_the_same_text() {
    let mut text = text_at("value 3.3 uH here\n", 0, 13, None);
    replace_in_editor(&mut text, "value 4.70 uH here\n");
    assert_eq!(text.cursor(), (0, 14), "still before \"here\"");
}

#[test]
fn a_selection_keeps_both_ends_on_its_text() {
    let mut text = text_at("one\ntwo\nthree\n", 2, 5, Some((1, 0)));
    replace_in_editor(&mut text, "zero\none\ntwo\nthree\n");
    let cursor = cursor_of(&text);
    assert_eq!(cursor.position, Position { line: 3, index: 5 });
    assert_eq!(cursor.selection, Some(Position { line: 2, index: 0 }));
}

#[test]
fn a_cursor_inside_the_replaced_text_stays_inside_the_new_text() {
    let mut text = text_at("keep LONGWORD keep\n", 0, 12, None);
    replace_in_editor(&mut text, "keep W keep\n");
    let (line, index) = text.cursor();
    assert_eq!(line, 0);
    assert!((5..=6).contains(&index), "within the new word: {index}");
}

#[test]
fn undo_still_takes_the_write_back_in_one_step() {
    let mut text = text_at("a\nb\n", 1, 1, None);
    replace_in_editor(&mut text, "a\nwritten\nb\n");
    text.content.perform(Action::Edit(Edit::Undo));
    assert_eq!(text.body(), "a\nb\n");
}

/// A failing Measurement's Issue, written on its own when the compile
/// lands, does not move the cursor (it was at the top of the text).
#[test]
fn the_issue_of_a_failing_measurement_leaves_the_cursor_where_it_was() {
    const FAILING: &str = "+++\nformat = \"snxnbk/1\"\n+++\n\
        #import \"@signex/notebook:0.1.0\": *\n\
        = Bench\n\
        #measurement(id: \"MEAS-1.1\", title: [Rails], rows: ((net(\"VBUS\"), 5.00, 5%, 4.70),), unit: \"V\")\n";
    let dir = tempfile::tempdir().unwrap();
    let (app, id) = app_with_notebook(dir.path(), FAILING);
    assert!(body(&app, id).contains("#issue("), "the Issue is written");
    let tab = &app.ui_state.notebook_tabs[&id];
    assert_eq!(tab.text.as_ref().expect("text").cursor(), (0, 0));
}

/// A write through the tab (as a reference fix does) keeps the cursor on
/// the line it was on, counted in the text around the change.
#[test]
fn a_reference_fix_above_the_cursor_keeps_it_on_its_line() {
    let file = "+++\nformat = \"snxnbk/1\"\n+++\n= Power\nfirst\nsecond\n";
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_notebook(dir.path(), file);
    let tab = app.ui_state.notebook_tabs.get_mut(&id).expect("the tab");
    tab.text.as_mut().expect("text").content.move_to(Cursor {
        position: Position { line: 2, index: 3 },
        selection: None,
    });
    let fixed = "+++\nformat = \"snxnbk/1\"\n+++\n= Power\nadded\nfirst\nsecond\n";
    let _ = app
        .replace_notebook_tab_file_text(id, fixed)
        .expect("written");
    assert!(body(&app, id).contains("added\nfirst"));
    let tab = &app.ui_state.notebook_tabs[&id];
    assert_eq!(
        tab.text.as_ref().expect("text").cursor(),
        (3, 3),
        "still in \"second\""
    );
    send(
        &mut app,
        NotebookMsg::TextActed {
            project_id: id,
            action: Action::Edit(Edit::Undo),
        },
    );
    assert!(!body(&app, id).contains("added"), "one Undo takes it back");
}

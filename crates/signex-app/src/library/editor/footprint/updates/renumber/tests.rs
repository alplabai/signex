//! Mockup row 220: the Renumber Pads tool numbers by click and in one go.

use std::path::PathBuf;

use signex_library::primitive::footprint::Footprint;
use signex_library::{FootprintFile, LayerId, Pad};

use crate::app::FootprintDocument;
use crate::library::editor::footprint::renumber::{EnumerateOrder, RenumberMode, RenumberMsg};
use crate::library::editor::footprint::updates::apply_footprint_primitive_edit as send;
use crate::library::messages::FootprintEditorMsg as M;

/// A DIP-like footprint: two columns of two pads, numbered `a`..`d` down
/// the left column then down the right.
fn editor() -> FootprintDocument {
    let mut footprint = Footprint::empty("t");
    for (name, x, y) in [
        ("a", -2.0, -1.0),
        ("b", -2.0, 1.0),
        ("c", 2.0, -1.0),
        ("d", 2.0, 1.0),
    ] {
        footprint.pads.push(Pad {
            number: name.into(),
            position: [x, y],
            size: [1.0, 1.0],
            layers: vec![LayerId::new("F.Cu")],
            ..Pad::default()
        });
    }
    FootprintDocument::new(
        PathBuf::from("t.snxfpt"),
        FootprintFile::from_footprint(footprint),
    )
}

fn renumber(editor: &mut FootprintDocument, msg: RenumberMsg) {
    send(editor, M::Renumber(msg));
}

fn numbers(editor: &FootprintDocument) -> Vec<&str> {
    editor
        .draft
        .content
        .pads
        .iter()
        .map(|p| p.number.as_str())
        .collect()
}

#[test]
fn each_click_gives_the_next_number_and_backspace_takes_the_last_back() {
    let mut editor = editor();
    renumber(&mut editor, RenumberMsg::Started);
    renumber(&mut editor, RenumberMsg::StartEdited("10".into()));
    renumber(&mut editor, RenumberMsg::PadClicked(2));
    renumber(&mut editor, RenumberMsg::PadClicked(0));
    assert_eq!(numbers(&editor), ["11", "b", "10", "d"]);
    // A pad already numbered in this run takes no second number.
    renumber(&mut editor, RenumberMsg::PadClicked(2));
    assert_eq!(numbers(&editor), ["11", "b", "10", "d"]);

    renumber(&mut editor, RenumberMsg::LastClickUndone);
    assert_eq!(numbers(&editor), ["a", "b", "10", "d"]);
    let session = editor.gui.state.renumber.as_ref().expect("the tool runs");
    assert_eq!(session.next_label().as_deref(), Some("11"));
}

#[test]
fn finishing_keeps_the_numbers_and_ends_the_tool() {
    let mut editor = editor();
    renumber(&mut editor, RenumberMsg::Started);
    renumber(&mut editor, RenumberMsg::PadClicked(1));
    renumber(&mut editor, RenumberMsg::Finished);
    assert!(editor.gui.state.renumber.is_none());
    assert_eq!(numbers(&editor), ["a", "1", "c", "d"]);
}

#[test]
fn apply_writes_the_preview_as_one_undo_step() {
    let mut editor = editor();
    editor.gui.state.selected_pad = Some(0);
    editor.gui.state.selected_pads_extra = vec![1, 2, 3];
    renumber(&mut editor, RenumberMsg::Started);
    renumber(
        &mut editor,
        RenumberMsg::ModeChosen(RenumberMode::Reenumerate),
    );
    renumber(
        &mut editor,
        RenumberMsg::OrderPicked(EnumerateOrder::DownThenUp),
    );
    let before = editor.draft.history.undo_len();
    renumber(&mut editor, RenumberMsg::Applied);
    assert_eq!(numbers(&editor), ["1", "2", "4", "3"]);
    assert_eq!(editor.draft.history.undo_len(), before + 1);
    assert!(editor.gui.state.renumber.is_none());

    assert!(editor.undo());
    assert_eq!(numbers(&editor), ["a", "b", "c", "d"]);
}

#[test]
fn an_unreadable_start_changes_nothing() {
    let mut editor = editor();
    renumber(&mut editor, RenumberMsg::Started);
    renumber(&mut editor, RenumberMsg::StartEdited("?".into()));
    renumber(&mut editor, RenumberMsg::PadClicked(0));
    assert_eq!(numbers(&editor), ["a", "b", "c", "d"]);
    assert_eq!(editor.draft.history.undo_len(), 0);
}

#[test]
fn esc_ends_the_tool_and_keeps_the_selection() {
    let mut editor = editor();
    editor.gui.state.selected_pad = Some(1);
    renumber(&mut editor, RenumberMsg::Started);
    send(&mut editor, M::ToolEscape);
    assert!(editor.gui.state.renumber.is_none());
    assert_eq!(editor.gui.state.selected_pad, Some(1));
}

//! #2586 — a text frame's Text box takes several lines: Enter in it breaks
//! the line, Ctrl+Enter (`FieldSubmitted`) applies the text as one undo
//! step, and the frame holds the line break the drawing and the outputs
//! split on. A one-line text reads as it did.

use std::path::Path;
use std::sync::Arc;

use iced::widget::text_editor::{Action, Edit};
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

use super::form_tests::{form, panel};
use super::tests::{app_with_board, board_of, click, escape, grid_only, run, undo};
use crate::app::{Message, PcbMsg, PcbViewMsg, Signex};
use crate::panels::PcbPrimitiveMsg;
use crate::panels::pcb_primitive_properties::{
    FrameTextBox, PcbPrimitiveFacts, PrimitiveField, PrimitiveTarget,
};

/// A text frame placed on the top overlay from (10, 10) to (20, 16), the
/// tool ended, and the frame selected by a click inside its box.
fn selected_frame(app: &mut Signex) -> PrimitiveTarget {
    grid_only(app);
    let layer = PcbLayer::Technical(TechnicalLayer::SilkscreenTop);
    let _ = app.update(Message::Pcb(PcbMsg::View(PcbViewMsg::ActiveLayerPicked(
        layer,
    ))));
    run(app, "place_board_text_frame");
    click(app, 10.0, 10.0);
    click(app, 20.0, 16.0);
    escape(app);
    escape(app);
    click(app, 15.0, 13.0);
    match form(app) {
        PcbPrimitiveFacts::Graphic(f) => f.common.target,
        other => panic!("the drawing panel, not {other:?}"),
    }
}

fn text_box(app: &Signex) -> FrameTextBox {
    let shown = app.document_view.panel_ctx.pcb_frame_text.clone();
    shown.expect("the frame's Text box")
}

fn act(app: &mut Signex, target: &PrimitiveTarget, action: Action) {
    panel(
        app,
        PcbPrimitiveMsg::FrameTextActed {
            target: target.clone(),
            action,
        },
    );
}

fn paste(app: &mut Signex, target: &PrimitiveTarget, text: &str) {
    let pasted = Edit::Paste(Arc::new(text.into()));
    act(app, target, Action::Edit(pasted));
}

fn frame_text(app: &Signex, path: &Path) -> String {
    board_of(app, path).graphics[0].text.clone()
}

#[test]
fn enter_breaks_the_line_and_ctrl_enter_applies_the_text_as_one_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let target = selected_frame(&mut app);
    let before = frame_text(&app, &path);
    assert!(!before.contains('\n'), "{before:?}");
    let shown = text_box(&app);
    assert_eq!(shown.target, target);
    assert_eq!(shown.text(), before, "the box shows the frame's text");

    act(&mut app, &target, Action::SelectAll);
    paste(&mut app, &target, "REV A");
    act(&mut app, &target, Action::Edit(Edit::Enter));
    paste(&mut app, &target, "BOARD 2");
    assert_eq!(text_box(&app).text(), "REV A\nBOARD 2");
    assert_eq!(frame_text(&app, &path), before, "typing applies nothing");

    panel(
        &mut app,
        PcbPrimitiveMsg::FieldSubmitted {
            target: target.clone(),
            field: PrimitiveField::Text,
        },
    );
    assert_eq!(frame_text(&app, &path), "REV A\nBOARD 2");
    assert_eq!(text_box(&app).text(), "REV A\nBOARD 2");
    assert_eq!(text_box(&app).content.line_count(), 2);

    undo(&mut app);
    assert_eq!(frame_text(&app, &path), before, "one undo step");
    assert_eq!(text_box(&app).text(), before, "the box follows the undo");
}

/// A cursor move is not an edit: it leaves no draft and applies nothing.
#[test]
fn a_cursor_move_types_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let target = selected_frame(&mut app);
    let before = frame_text(&app, &path);
    act(&mut app, &target, Action::SelectAll);
    let drafts = &app.interaction_state.pcb_primitive.drafts;
    assert!(!drafts.contains_key(&PrimitiveField::Text), "{drafts:?}");
    panel(
        &mut app,
        PcbPrimitiveMsg::FieldSubmitted {
            target,
            field: PrimitiveField::Text,
        },
    );
    assert_eq!(frame_text(&app, &path), before);
}

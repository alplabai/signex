//! #4039: on a board in sketch mode, the discard question and the sketch's
//! own menus take Esc before a shown extension panel that answers every
//! Esc; the panel takes the next one.

use super::tests::sketching;
use crate::app::dispatch::escape_popup_tests::{add_answering_panel, taken};
use crate::app::{InputMsg, Message, Signex};

fn esc(app: &mut Signex) {
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window: None }));
}

#[test]
fn the_discard_question_closes_before_an_answering_extension_panel() {
    let (mut app, _tmp) = sketching();
    let count = add_answering_panel(&mut app);
    let session = app.interaction_state.board_sketch.as_mut().expect("on");
    session.editor.gui.state.sketch_exit.confirming_discard = true;
    esc(&mut app);
    let session = app
        .interaction_state
        .board_sketch
        .as_ref()
        .expect("the mode stays on");
    assert!(!session.editor.gui.state.sketch_exit.confirming_discard);
    assert_eq!(taken(&count), 0, "Keep editing took the Esc");

    esc(&mut app);
    assert_eq!(taken(&count), 1, "then the panel");
    assert!(app.interaction_state.board_sketch.is_some(), "still on");
}

#[test]
fn the_sketch_guides_menu_closes_before_an_answering_extension_panel() {
    let (mut app, _tmp) = sketching();
    let count = add_answering_panel(&mut app);
    let session = app.interaction_state.board_sketch.as_mut().expect("on");
    session.editor.gui.state.guide_add.menu_open = true;
    esc(&mut app);
    let session = app
        .interaction_state
        .board_sketch
        .as_ref()
        .expect("the mode stays on");
    assert!(!session.editor.gui.state.guide_add.menu_open, "closed");
    assert_eq!(taken(&count), 0, "the sketch's menu took the Esc");
}

//! #3246 item 3b: Ctrl+A then Delete on a board in sketch mode, through the
//! real key path (`route_key`, then `update`). The board under the sketch is
//! hidden, so no key may delete its items unseen: the sketch selection is
//! what goes, and Cut and Paste are live and say why they do nothing.

use iced::keyboard::{self, Key, key};
use signex_sketch::SketchData;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::pcb::{Point, Segment};
use uuid::Uuid;

use super::tests::{send, sketching_with};
use crate::app::command::enablement::is_enabled;
use crate::app::{BoardSketchMsg, Message, PcbMsg, Signex};
use crate::keymap::AppCommandId;
use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit_with_warnings;
use crate::library::editor::footprint::sketch_mode::SketchEdit;

const TRACK: Uuid = Uuid::from_u128(0x3246_0001);

fn press(key: Key, physical: key::Physical, modifiers: keyboard::Modifiers) -> keyboard::Event {
    keyboard::Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: physical,
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    }
}

fn ctrl_a() -> keyboard::Event {
    press(
        Key::Character("a".into()),
        key::Physical::Code(key::Code::KeyA),
        keyboard::Modifiers::COMMAND,
    )
}

fn ctrl_x() -> keyboard::Event {
    press(
        Key::Character("x".into()),
        key::Physical::Code(key::Code::KeyX),
        keyboard::Modifiers::COMMAND,
    )
}

fn ctrl(letter: &str, code: key::Code) -> keyboard::Event {
    press(
        Key::Character(letter.into()),
        key::Physical::Code(code),
        keyboard::Modifiers::COMMAND,
    )
}

fn delete() -> keyboard::Event {
    press(
        Key::Named(key::Named::Delete),
        key::Physical::Code(key::Code::Delete),
        keyboard::Modifiers::empty(),
    )
}

/// Send `event` from the main window the way the keyboard subscription does.
fn stroke(app: &mut Signex, event: &keyboard::Event) {
    let main = app.ui_state.main_window_id.expect("the main window");
    let message = app
        .route_key_for_test(main, event)
        .expect("the key reaches the keymap");
    send(app, message);
}

/// The board with one track across it, open and in sketch mode, the main
/// window known.
fn board_with_track() -> (Signex, tempfile::TempDir) {
    let (mut app, tmp) = sketching_with(|board| {
        board.segments.push(Segment {
            uuid: TRACK,
            start: Point::new(5.0, 5.0),
            end: Point::new(30.0, 5.0),
            width: 0.25,
            layer: "TopCopper".into(),
            net: 0,
            locked: false,
            attributes: Default::default(),
            unknown_columns: Default::default(),
        });
    });
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    (app, tmp)
}

fn has_track(app: &Signex) -> bool {
    let board = app.active_pcb().expect("the board");
    board.segments.iter().any(|segment| segment.uuid == TRACK)
}

/// Put one sketch point on the sketch and select it.
fn select_a_sketch_point(app: &mut Signex) -> SketchEntityId {
    let plane = PlaneId::new();
    let point = SketchEntityId::new();
    let mut data = SketchData::default();
    data.planes.push(Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    });
    data.entities.push(Entity::new(
        point,
        plane,
        EntityKind::Point { x: 12.0, y: 12.0 },
    ));
    let session = app.interaction_state.board_sketch.as_mut().expect("on");
    let editor = &mut session.editor;
    editor.primitive_mut().sketch = Some(data);
    editor.with_parts(|state, content, primitive| {
        apply_sketch_edit_with_warnings(state, content, primitive, SketchEdit::ForceRebuild);
    });
    editor.gui.state.selected_sketch = Some(point);
    point
}

fn sketch_has(app: &Signex, id: SketchEntityId) -> bool {
    let session = app.interaction_state.board_sketch.as_ref().expect("on");
    let sketch = session.editor.primitive().sketch.as_ref();
    sketch.is_some_and(|sketch| sketch.entities.iter().any(|e| e.id == id))
}

/// Ctrl+A then Delete in sketch mode deletes the sketch selection and leaves
/// the track hidden under the sketch, and the board selection, alone.
#[test]
fn ctrl_a_then_delete_in_board_sketch_deletes_the_sketch_selection_not_the_board() {
    let (mut app, _tmp) = board_with_track();
    let point = select_a_sketch_point(&mut app);
    assert!(has_track(&app) && sketch_has(&app, point));

    stroke(&mut app, &ctrl_a());
    assert!(
        app.interaction_state.pcb_selection.selection().is_empty(),
        "Select All in sketch mode leaves the hidden board selection empty"
    );
    stroke(&mut app, &delete());

    assert!(has_track(&app), "the track under the sketch is untouched");
    assert!(
        !sketch_has(&app, point),
        "Delete took the selected sketch point"
    );
    assert!(app.interaction_state.board_sketch.is_some(), "still on");
}

/// Cut is live in sketch mode but has nothing to cut, as the footprint
/// sketch's Cut takes only pads: Ctrl+X changes neither the sketch nor the
/// board and says why in Messages (#3351, Caner 2026-12-01), while Delete
/// stays live for the same selection.
#[test]
fn cut_is_live_in_board_sketch_mode_and_says_why_it_cuts_nothing() {
    let (mut app, _tmp) = board_with_track();
    let point = select_a_sketch_point(&mut app);
    let main = app.ui_state.main_window_id;
    let enabled = |app: &Signex, id: &str| {
        let command = AppCommandId::new(id).expect("a catalog id");
        is_enabled(&command, &app.command_context(main))
    };
    assert!(enabled(&app, "cut"), "Cut is live in sketch mode");
    assert!(
        enabled(&app, "delete_selection"),
        "Delete takes the sketch's"
    );

    let said = crate::diagnostics::said_on_this_thread();
    let needle = "A board sketch has no pads to cut";
    let logged = crate::diagnostics::logged_count(needle);
    stroke(&mut app, &ctrl_x());
    assert_eq!(
        crate::diagnostics::said_on_this_thread(),
        said + 1,
        "Cut says why it cut nothing"
    );
    assert!(crate::diagnostics::logged_count(needle) > logged);
    assert!(has_track(&app) && sketch_has(&app, point));
    assert!(
        app.interaction_state.pcb_clipboard.is_none(),
        "nothing was copied"
    );
}

fn toggle_sketch_mode(app: &mut Signex) {
    send(
        app,
        Message::Pcb(PcbMsg::Sketch(BoardSketchMsg::ModeToggled)),
    );
}

fn paste_enabled(app: &Signex) -> bool {
    let command = AppCommandId::new("paste").expect("a catalog id");
    is_enabled(&command, &app.command_context(app.ui_state.main_window_id))
}

/// Paste is live in sketch mode even with nothing copied, and pastes
/// nothing: Ctrl+V says why in Messages (#3351, Caner 2026-12-01).
#[test]
fn paste_is_live_in_board_sketch_mode_with_an_empty_clipboard() {
    let (mut app, _tmp) = board_with_track();
    assert!(app.interaction_state.board_sketch.is_some(), "on");
    assert!(app.interaction_state.pcb_clipboard.is_none());
    assert!(paste_enabled(&app), "Paste is live in sketch mode");
    let said = crate::diagnostics::said_on_this_thread();
    stroke(&mut app, &ctrl("v", key::Code::KeyV));
    assert_eq!(
        crate::diagnostics::said_on_this_thread(),
        said + 1,
        "Paste says why it pasted nothing"
    );
    assert!(app.interaction_state.pcb_carry.is_none());
}

/// Paste is live in sketch mode with board objects on the clipboard, and
/// still pastes nothing under the hidden board: Ctrl+V changes nothing and
/// says why. Leaving the mode makes it paste again.
#[test]
fn paste_is_live_in_board_sketch_mode_and_says_why_it_pastes_nothing() {
    let (mut app, _tmp) = board_with_track();
    toggle_sketch_mode(&mut app);
    stroke(&mut app, &ctrl_a());
    stroke(&mut app, &ctrl("c", key::Code::KeyC));
    assert!(
        app.interaction_state.pcb_clipboard.is_some(),
        "the track is on the clipboard"
    );
    assert!(paste_enabled(&app), "Paste is live on the board");

    toggle_sketch_mode(&mut app);
    assert!(app.interaction_state.board_sketch.is_some(), "on");
    assert!(paste_enabled(&app), "Paste is live in sketch mode");
    let tracks = app.active_pcb().expect("the board").segments.len();
    let said = crate::diagnostics::said_on_this_thread();
    let needle = "A board sketch takes no pasted objects";
    let logged = crate::diagnostics::logged_count(needle);
    stroke(&mut app, &ctrl("v", key::Code::KeyV));
    assert_eq!(
        crate::diagnostics::said_on_this_thread(),
        said + 1,
        "Paste says why it pasted nothing"
    );
    assert!(crate::diagnostics::logged_count(needle) > logged);
    assert!(
        app.interaction_state.pcb_carry.is_none(),
        "nothing is on the cursor to drop on the board"
    );
    let board = app.active_pcb().expect("the board");
    assert_eq!(board.segments.len(), tracks, "the board is unchanged");

    toggle_sketch_mode(&mut app);
    assert!(app.interaction_state.board_sketch.is_none(), "left");
    assert!(paste_enabled(&app), "Paste is live again");
}

/// With sketch mode off, the same keys select and delete the board's items.
#[test]
fn ctrl_a_then_delete_with_sketch_mode_off_deletes_the_board_items() {
    let (mut app, _tmp) = board_with_track();
    send(
        &mut app,
        Message::Pcb(PcbMsg::Sketch(BoardSketchMsg::ModeToggled)),
    );
    assert!(app.interaction_state.board_sketch.is_none(), "left");
    assert!(has_track(&app));

    stroke(&mut app, &ctrl_a());
    assert!(
        !app.interaction_state.pcb_selection.selection().is_empty(),
        "Select All selects the board's items"
    );
    stroke(&mut app, &delete());

    assert!(!has_track(&app), "Delete took the track");
}

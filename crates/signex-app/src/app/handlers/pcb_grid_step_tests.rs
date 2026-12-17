//! #3477: the Grid Manager's Global Snap Grid, edited through the drawn
//! board Properties panel. A click in the card's header field (or in its
//! Step field), a new value typed, then Enter or a click elsewhere: the
//! messages the panel sends set the board's snap grid as one undo step, and
//! the board's file keeps it.

use iced::keyboard::Key;
use iced::keyboard::key::Named;
use iced::{Point, Rectangle, Size};
use iced_test::Simulator;
use signex_types::format::SnxPcb;

use super::tests::{app_with_board, panel};
use crate::app::{EditMsg, Message, Signex};
use crate::dock::DockMessage;
use crate::layout_probe::lay_out_inputs;
use crate::panels::{BoardField, GridCard, PanelMsg, PcbBoardMsg, view_properties};

// Tall enough to lay out every section of the board panel.
const WINDOW: Size = Size::new(320.0, 4000.0);
/// The fixture board's grid, as the panel shows it in mm.
const SHOWN: &str = "1.270";

/// How the typed value is applied.
#[derive(Clone, Copy)]
enum Leave {
    Enter,
    ClickElsewhere,
    /// Esc backs out of the field (#3519).
    Escape,
}

/// The board's snap grid in the document.
fn grid(app: &Signex, path: &std::path::Path) -> f64 {
    let board = app.document_state.pcb_board(path).expect("board");
    board.setup.as_ref().expect("a setup").grid_size
}

/// The Global Snap Grid step fields drawn in the panel, header first.
fn step_fields(app: &Signex) -> Vec<Rectangle> {
    fields_showing(app, SHOWN)
}

/// The fields of the drawn panel that show `value`, in tree order.
fn fields_showing(app: &Signex, value: &str) -> Vec<Rectangle> {
    let ctx = &app.document_view.panel_ctx;
    lay_out_inputs(view_properties(ctx), WINDOW)
        .into_iter()
        .filter(|input| input.text == value)
        .map(|input| input.bounds)
        .collect()
}

/// Click the field at `field`, clear it, type `typed` and leave it as
/// `leave` says; the messages the drawn panel sends.
fn type_into(app: &Signex, field: Rectangle, typed: &str, leave: Leave) -> Vec<PanelMsg> {
    let ctx = app.document_view.panel_ctx.clone();
    let settings = iced::Settings::default();
    let mut ui: Simulator<'_, PanelMsg> =
        Simulator::with_size(settings, WINDOW, view_properties(&ctx));
    ui.point_at(field.center());
    let _ = ui.simulate(iced_test::simulator::click());
    for _ in 0..SHOWN.len() {
        let _ = ui.tap_key(Key::Named(Named::Backspace));
        let _ = ui.tap_key(Key::Named(Named::Delete));
    }
    let _ = ui.typewrite(typed);
    match leave {
        Leave::Enter => {
            let _ = ui.tap_key(Key::Named(Named::Enter));
        }
        Leave::ClickElsewhere => {
            ui.point_at(Point::new(2.0, WINDOW.height - 2.0));
            let _ = ui.simulate(iced_test::simulator::click());
        }
        Leave::Escape => {
            let _ = ui.tap_key(Key::Named(Named::Escape));
        }
    }
    ui.into_messages().collect()
}

/// The keypad's decimal key on a comma layout: it types `,`.
fn keypad_decimal_comma() -> iced::Event {
    use iced::keyboard::{self, Location, key};
    iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: Key::Character(",".into()),
        modified_key: Key::Character(",".into()),
        physical_key: key::Physical::Code(key::Code::NumpadDecimal),
        location: Location::Numpad,
        modifiers: keyboard::Modifiers::default(),
        text: Some(",".into()),
        repeat: false,
    })
}

fn send_all(app: &mut Signex, messages: Vec<PanelMsg>) {
    for message in messages {
        let _ = app.update(Message::Dock(DockMessage::Panel(message)));
    }
}

/// The panel has its summary once a panel message ran.
fn shown_app(dir: &std::path::Path) -> (Signex, std::path::PathBuf) {
    let (mut app, path) = app_with_board(dir);
    panel(&mut app, PcbBoardMsg::SearchChanged(String::new()));
    (app, path)
}

fn assert_applied(app: &mut Signex, path: &std::path::Path, messages: &[PanelMsg]) {
    let typed = messages.iter().rev().find_map(|m| match m {
        PanelMsg::PcbBoard(PcbBoardMsg::GridStepTyped(text)) => Some(text.clone()),
        _ => None,
    });
    assert_eq!(typed.as_deref(), Some("0.25"), "{messages:?}");
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, PanelMsg::PcbBoard(PcbBoardMsg::GridStepSubmitted))),
        "the field never applied what was typed: {messages:?}"
    );
    send_all(app, messages.to_vec());
    assert_eq!(grid(app, path), 0.25, "the board's snap grid");
    assert_eq!(app.ui_state.pcb_board_panel.grid_draft, None);
    let summary = app
        .document_view
        .panel_ctx
        .pcb_board
        .as_ref()
        .expect("summary");
    assert_eq!(summary.grid_mm, Some(0.25), "the panel shows the new grid");

    // The board's file keeps it.
    let board = app.document_state.pcb_board(path).expect("board").clone();
    let text = SnxPcb::new(board).write_string().expect("saves");
    let back = SnxPcb::parse(&text).expect("loads").board;
    assert_eq!(back.setup.expect("a setup").grid_size, 0.25);

    // One undo step.
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(grid(app, path), 1.27);
}

#[test]
fn the_header_field_sets_the_grid_on_enter() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = shown_app(dir.path());
    let fields = step_fields(&app);
    assert_eq!(fields.len(), 1, "the header field only: {fields:?}");
    let messages = type_into(&app, fields[0], "0.25", Leave::Enter);
    assert_applied(&mut app, &path, &messages);
}

/// #2182: on a comma layout the keypad's decimal key types `.` in the
/// step field, so `0`, keypad decimal, `25`, Enter sets a 0.25 grid.
#[test]
fn the_keypad_decimal_key_types_a_point_in_the_step_field() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = shown_app(dir.path());
    let field = step_fields(&app)[0];
    let ctx = app.document_view.panel_ctx.clone();
    let settings = iced::Settings::default();
    let mut ui: Simulator<'_, PanelMsg> =
        Simulator::with_size(settings, WINDOW, view_properties(&ctx));
    ui.point_at(field.center());
    let _ = ui.simulate(iced_test::simulator::click());
    for _ in 0..SHOWN.len() {
        let _ = ui.tap_key(Key::Named(Named::Backspace));
        let _ = ui.tap_key(Key::Named(Named::Delete));
    }
    let _ = ui.typewrite("0");
    let _ = ui.simulate([keypad_decimal_comma()]);
    let _ = ui.typewrite("25");
    let _ = ui.tap_key(Key::Named(Named::Enter));
    let messages: Vec<PanelMsg> = ui.into_messages().collect();
    assert_applied(&mut app, &path, &messages);
}

/// The edit Caner lost: a value typed, then a click elsewhere, not Enter.
#[test]
fn the_header_field_sets_the_grid_when_left() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = shown_app(dir.path());
    let fields = step_fields(&app);
    let messages = type_into(&app, fields[0], "0.25", Leave::ClickElsewhere);
    assert_applied(&mut app, &path, &messages);
}

/// The ⋯ menu's Properties shows the Step field under the card; it edits
/// the same grid.
#[test]
fn the_step_field_sets_the_grid() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = shown_app(dir.path());
    panel(&mut app, PcbBoardMsg::GridEditToggled(GridCard::Global));
    let fields = step_fields(&app);
    assert_eq!(fields.len(), 2, "the header and the Step field: {fields:?}");
    let messages = type_into(&app, fields[1], "0.25", Leave::ClickElsewhere);
    assert_applied(&mut app, &path, &messages);
}

/// Every Grid Manager field applies when it is left, as the board's own
/// grid does: an extra grid's step, typed and left with a click elsewhere.
#[test]
fn an_extra_grid_step_applies_when_left() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = shown_app(dir.path());
    panel(&mut app, PcbBoardMsg::GridAdded);
    let extra = |app: &Signex| {
        let board = app.document_state.pcb_board(&path).expect("board");
        let grid = board.options.grids.first().expect("an extra grid");
        (grid.uuid, grid.step_mm)
    };
    let (id, _) = extra(&app);
    let step = BoardField::GridStep(id);
    panel(&mut app, PcbBoardMsg::FieldTyped(step, "0.375".into()));
    panel(&mut app, PcbBoardMsg::FieldSubmitted(step));
    assert_eq!(extra(&app).1, 0.375, "set through Enter first");

    let fields = fields_showing(&app, "0.375");
    assert_eq!(fields.len(), 1, "the extra grid's step field: {fields:?}");
    let messages = type_into(&app, fields[0], "0.3", Leave::ClickElsewhere);
    assert!(
        messages.iter().any(|m| matches!(
            m,
            PanelMsg::PcbBoard(PcbBoardMsg::FieldSubmitted(BoardField::GridStep(_)))
        )),
        "the field never applied what was typed: {messages:?}"
    );
    send_all(&mut app, messages);
    assert_eq!(extra(&app).1, 0.3, "the extra grid's step");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(extra(&app).1, 0.375, "one undo step");
}

/// #3519: Esc backs out of the header field. The blur that Esc causes
/// applies nothing: the grid, the dirty flag and the draft are as before.
#[test]
fn esc_in_the_header_field_drops_the_typed_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = shown_app(dir.path());
    assert_eq!(app.document_state.dirty_document_count(), 0);
    let fields = step_fields(&app);
    let messages = type_into(&app, fields[0], "0.05", Leave::Escape);
    send_all(&mut app, messages);
    assert_eq!(grid(&app, &path), 1.27, "the board's snap grid");
    assert_eq!(app.ui_state.pcb_board_panel.grid_draft, None);
    assert_eq!(app.document_state.dirty_document_count(), 0);
    assert_eq!(step_fields(&app).len(), 1, "the field shows the grid again");
}

/// #3519: an extra grid's field drops its draft on Esc too.
#[test]
fn esc_in_an_extra_grid_field_drops_the_typed_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = shown_app(dir.path());
    panel(&mut app, PcbBoardMsg::GridAdded);
    let extra = |app: &Signex| {
        let board = app.document_state.pcb_board(&path).expect("board");
        let grid = board.options.grids.first().expect("an extra grid");
        (grid.uuid, grid.step_mm)
    };
    let (id, _) = extra(&app);
    let step = BoardField::GridStep(id);
    panel(&mut app, PcbBoardMsg::FieldTyped(step, "0.375".into()));
    panel(&mut app, PcbBoardMsg::FieldSubmitted(step));

    let fields = fields_showing(&app, "0.375");
    assert_eq!(fields.len(), 1, "the extra grid's step field: {fields:?}");
    let messages = type_into(&app, fields[0], "0.3", Leave::Escape);
    send_all(&mut app, messages);
    assert_eq!(extra(&app).1, 0.375, "the extra grid's step");
    assert!(!app.ui_state.pcb_board_panel.drafts.contains_key(&step));
}

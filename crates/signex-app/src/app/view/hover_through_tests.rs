//! A menu or dialog over the schematic canvas takes the cursor: the canvas
//! under it gets no hover, so no card shows through the overlay.

use iced::{Point, Rectangle, Size};
use signex_types::schematic::{Point as SheetPoint, Symbol};

use super::*;
use crate::canvas::CanvasEvent;
use crate::canvas::overlay_camera_tests::graphite_app_showing;
use crate::layout_probe::{
    lay_out_texts, messages_for_moves, messages_on_click_at, messages_on_scroll_at,
};

const WINDOW: Size = Size::new(1400.0, 900.0);
const R6: uuid::Uuid = uuid::Uuid::from_u128(6);

fn app() -> (Signex, iced::window::Id) {
    let (mut app, main) = graphite_app_showing(|sheet| {
        sheet.symbols.push(Symbol {
            uuid: R6,
            lib_id: "Device:R".to_string(),
            reference: "R6".to_string(),
            value: "10k".to_string(),
            footprint: "Chip-0805".to_string(),
            position: SheetPoint::new(40.0, 40.0),
            ..Default::default()
        });
    });
    app.ui_state.window_size = (WINDOW.width, WINDOW.height);
    (app, main)
}

fn saw_cursor_at(messages: &[Message]) -> bool {
    messages
        .iter()
        .any(|m| matches!(m, Message::CanvasEvent(CanvasEvent::CursorAt { .. })))
}

fn saw_cursor_left(messages: &[Message]) -> bool {
    messages
        .iter()
        .any(|m| matches!(m, Message::CanvasEvent(CanvasEvent::CursorLeft)))
}

/// A point on the canvas and the same point shifted into the menu card.
fn open_menu(app: &mut Signex) -> Point {
    let at = app.canvas_bounds().center();
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::Show(at.x, at.y)));
    Point::new(at.x + 6.0, at.y + 6.0)
}

fn rest_on_symbol(app: &mut Signex) {
    let interaction = &mut app.interaction_state;
    interaction.hover_symbol_uuid = Some(R6);
    interaction.hover_started_at =
        Some(std::time::Instant::now() - std::time::Duration::from_secs(2));
    interaction.hover_screen_pos = Some((100.0, 100.0));
}

fn card_shown(app: &Signex, main: iced::window::Id) -> bool {
    lay_out_texts(app.view(main), WINDOW)
        .iter()
        .any(|t| t.text == "R6")
}

#[test]
fn the_canvas_hovers_when_nothing_is_open() {
    let (app, main) = app();
    let at = app.canvas_bounds().center();
    let messages = messages_for_moves(app.view(main), WINDOW, &[at]);
    assert!(saw_cursor_at(&messages), "{messages:?}");
}

#[test]
fn a_menu_stops_the_cursor_reaching_the_canvas() {
    let (mut app, main) = app();
    let over_menu = open_menu(&mut app);
    let messages = messages_for_moves(app.view(main), WINDOW, &[over_menu]);
    assert!(
        !saw_cursor_at(&messages),
        "hover went through: {messages:?}"
    );
}

#[test]
fn hover_resumes_when_the_menu_closes() {
    let (mut app, main) = app();
    let over_menu = open_menu(&mut app);
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::Close));
    let messages = messages_for_moves(app.view(main), WINDOW, &[over_menu]);
    assert!(saw_cursor_at(&messages), "{messages:?}");
}

#[test]
fn a_dialog_stops_the_cursor_reaching_the_canvas() {
    let (mut app, main) = app();
    let at = app.canvas_bounds().center();
    app.ui_state.about_open = true;
    let messages = messages_for_moves(app.view(main), WINDOW, &[at]);
    assert!(
        !saw_cursor_at(&messages),
        "hover went through: {messages:?}"
    );
}

#[test]
fn opening_a_menu_drops_the_hover_that_was_active() {
    let (mut app, main) = app();
    rest_on_symbol(&mut app);
    assert!(card_shown(&app, main), "the fixture shows no card");
    let _ = open_menu(&mut app);
    assert_eq!(app.interaction_state.hover_symbol_uuid, None);
    assert!(!card_shown(&app, main), "the card stayed under the menu");
}

#[test]
fn no_card_is_painted_over_an_open_menu() {
    let (mut app, main) = app();
    let _ = open_menu(&mut app);
    rest_on_symbol(&mut app);
    assert!(!card_shown(&app, main), "the card paints over the menu");
}

/// The card stays away from an open text editor, not from one whose text
/// waits behind another tab (#4571).
#[test]
fn text_edited_on_another_sheet_leaves_the_symbol_card() {
    let (mut app, main) = app();
    rest_on_symbol(&mut app);
    let shown = app.document_state.active_path.clone().expect("a sheet");
    for (sheet, has_card) in [(shown, false), ("behind.snxsch".into(), true)] {
        app.interaction_state.editing_text = Some(crate::app::TextEditState {
            uuid: R6,
            kind: signex_types::schematic::SelectedKind::SymbolValField,
            text: "22k".into(),
            original_text: "10k".into(),
            world_x: 40.0,
            world_y: 40.0,
            sheet: Some(sheet),
            placement: None,
        });
        assert_eq!(card_shown(&app, main), has_card);
    }
}

#[test]
fn leaving_the_canvas_clears_the_symbol_card() {
    let (mut app, main) = app();
    rest_on_symbol(&mut app);
    assert!(card_shown(&app, main), "the fixture shows no card");
    let canvas = app.canvas_bounds();
    let off = Point::new(canvas.x + canvas.width + 20.0, canvas.y + 10.0);
    let moves = [canvas.center(), off];
    let messages = messages_for_moves(app.view(main), WINDOW, &moves);
    assert!(saw_cursor_left(&messages), "{messages:?}");
    for message in messages {
        let _ = app.update(message);
    }
    assert_eq!(app.interaction_state.hover_symbol_uuid, None);
    assert!(!card_shown(&app, main), "the card stayed up");
}

/// The card of the first start lies in one corner (#3951). Everywhere else a
/// hover, a press and the wheel do what they do without it, and a click on
/// the sheet closes it (#1994).
#[test]
fn the_first_start_card_holds_nothing_back_around_it() {
    let notch = iced::mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
    let (mut app, main) = app();
    let canvas = app.canvas_bounds();
    // The canvas, a button of the bar over it, and labels of the menu bar,
    // the panels and the status bar.
    let mut points = vec![
        canvas.center(),
        Point::new(canvas.center().x, canvas.y + 28.0),
    ];
    let labels = lay_out_texts(app.view(main), WINDOW);
    points.extend(labels.iter().step_by(5).map(|label| label.bounds.center()));
    app.ui_state.first_run_tour_open = true;
    let texts = lay_out_texts(app.view(main), WINDOW);
    let title = crate::layout_probe::find(&texts, "Welcome to Signex").bounds;
    let is_around = |at: &Point| at.x < title.x - 30.0 || at.y < title.y - 30.0;
    let mut answered = 0;
    for at in points.into_iter().filter(is_around) {
        let mut with = Vec::new();
        for open in [false, true] {
            // A new one each time: the wheel zooms.
            let (mut app, _) = self::app();
            app.ui_state.main_window_id = Some(main);
            app.ui_state.first_run_tour_open = open;
            let hovered = messages_for_moves(app.view(main), WINDOW, &[at]);
            let pressed = messages_on_click_at(app.view(main), WINDOW, None, at);
            let scrolled = messages_on_scroll_at(app.view(main), WINDOW, at, notch);
            answered += usize::from(open && !pressed.is_empty());
            with.push(format!("{hovered:?} {pressed:?} {scrolled:?}"));
        }
        assert_eq!(with[0], with[1], "at {at}");
    }
    assert!(answered >= 5, "only {answered} places take a press");

    // Over the whole card, also where it doesn't react itself, only the card
    // answers: nothing gets through to what lies under it.
    let got_it = crate::layout_probe::find(&texts, "Got it").bounds;
    let card = Rectangle::new(
        Point::new(title.x - 12.0, title.y - 8.0),
        Size::new(
            got_it.x + got_it.width - title.x + 8.0,
            got_it.y + got_it.height - title.y + 12.0,
        ),
    );
    let at = |app: &Signex, point: Point| {
        let hovered = messages_for_moves(app.view(main), WINDOW, &[point]);
        let pressed = messages_on_click_at(app.view(main), WINDOW, None, point);
        let scrolled = messages_on_scroll_at(app.view(main), WINDOW, point, notch);
        [hovered, pressed, scrolled].concat()
    };
    // The card's own, and the empty message of its wheel guard.
    let its_own = |m: &Message| {
        matches!(
            m,
            Message::Overlay(_) | Message::Ui(crate::app::UiMsg::Noop)
        )
    };
    let mut under = 0;
    for row in 0..(card.height / 12.0) as usize {
        for column in 0..(card.width / 12.0) as usize {
            let point = Point::new(
                card.x + 6.0 + column as f32 * 12.0,
                card.y + 6.0 + row as f32 * 12.0,
            );
            app.ui_state.first_run_tour_open = false;
            under += usize::from(!at(&app, point).is_empty());
            app.ui_state.first_run_tour_open = true;
            let through: Vec<_> = at(&app, point)
                .into_iter()
                .filter(|m| !its_own(m))
                .collect();
            assert!(
                through.is_empty(),
                "through the card at {point}: {through:?}"
            );
        }
    }
    assert!(under >= 5, "only {under} places under the card answer");

    for message in messages_on_click_at(app.view(main), WINDOW, None, canvas.center()) {
        let _ = app.update(message);
    }
    assert!(!app.ui_state.first_run_tour_open, "the card stayed");
}

/// The canvas is not covered by the card of the first start any more, so the
/// card of a symbol shows beside it.
#[test]
fn a_symbol_card_shows_beside_the_first_start_card() {
    let (mut app, main) = app();
    app.ui_state.first_run_tour_open = true;
    rest_on_symbol(&mut app);
    assert!(card_shown(&app, main), "no card of the symbol");
}

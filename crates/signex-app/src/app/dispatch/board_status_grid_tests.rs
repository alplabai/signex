//! #3062, mockup row 164: the board's Grid popover names the key that
//! cycles the grid and lists the grid in effect, checked, even when it is
//! none of the presets.

use crate::app::{Message, UiMsg};
use crate::layout_probe::{LaidOutText, draw_pixels, lay_out_texts, messages_on_click_at};
use crate::status_bar::{BoardCounter, BoardPopoverEvent};

use super::tests::{app_with_board, click, event};

const WINDOW: iced::Size = iced::Size::new(1600.0, 900.0);

/// The laid-out texts with Fluent's isolation marks taken out.
fn plain(texts: Vec<LaidOutText>) -> Vec<LaidOutText> {
    texts
        .into_iter()
        .map(|t| LaidOutText {
            text: t.text.replace(['\u{2068}', '\u{2069}'], ""),
            bounds: t.bounds,
        })
        .collect()
}

fn at<'t>(texts: &'t [LaidOutText], label: &str) -> &'t LaidOutText {
    crate::layout_probe::find(texts, label)
}

/// The pixels of the trailing part of the row whose label is `row`: from
/// past the label to the card's right edge, over the label's height.
fn row_tail(pixels: &[u8], row: iced::Rectangle) -> Vec<u8> {
    let width = WINDOW.width as usize;
    let (x0, x1) = ((row.x + 100.0) as usize, (row.x + 260.0) as usize);
    // Same band height for every row, so two tails compare pixel for pixel.
    let y0 = row.y as usize;
    (y0..y0 + row.height as usize)
        .flat_map(|y| pixels[(y * width + x0) * 4..(y * width + x1) * 4].to_vec())
        .collect()
}

#[test]
fn the_grid_popover_lists_the_current_grid_checked_and_names_its_key() {
    let (mut app, _path, main) = app_with_board();
    click(&mut app, main, BoardCounter::Grid);
    event(&mut app, BoardPopoverEvent::CustomGridEdited("0.05".into()));
    event(&mut app, BoardPopoverEvent::CustomGridSubmitted);
    assert_eq!(app.status_grid(main).size_mm, 0.05);

    let card = app.board_popover_card(main).expect("the Grid popover");
    let texts = plain(lay_out_texts(card, WINDOW));
    // The Signex Standard profile binds G to next_grid on a board.
    assert!(texts.iter().any(|t| t.text == "G cycles"), "{texts:#?}");
    let (current, preset) = (at(&texts, "0.050 mm").bounds, at(&texts, "0.100 mm").bounds);
    assert!(current.y < preset.y, "0.050 sorts before 0.100");

    // The check sits on the current row only.
    let card = app.board_popover_card(main).expect("the Grid popover");
    let pixels = draw_pixels(card, WINDOW);
    assert_ne!(
        row_tail(&pixels, current),
        row_tail(&pixels, preset),
        "the current row carries the check, the preset row none"
    );

    // The row is a pitch to pick like a preset.
    let card = app.board_popover_card(main).expect("the Grid popover");
    let sent = messages_on_click_at(card, WINDOW, None, current.center());
    assert!(
        sent.iter().any(|m| matches!(
            m,
            Message::Ui(UiMsg::StatusBar(crate::app::StatusBarRequest::BoardPopover(
                BoardPopoverEvent::GridPresetPicked(mm)
            ))) if (*mm - 0.05).abs() < 1e-6
        )),
        "{sent:?}"
    );
}

/// The pixels of the band between the title and the first preset row, full
/// window width: where the drawing sits.
fn drawing_band(pixels: &[u8], title: iced::Rectangle, first: iced::Rectangle) -> Vec<u8> {
    let width = WINDOW.width as usize;
    let (y0, y1) = ((title.y + title.height) as usize, first.y as usize);
    pixels[y0 * width * 4..y1 * width * 4].to_vec()
}

/// #2698, mockup row 6: the board's Grid popover draws the grid and snap
/// between its title and its presets, and the drawing follows the Visible
/// grid switch.
#[test]
fn the_grid_popover_draws_the_board_grid_and_follows_its_switch() {
    let (mut app, _path, main) = app_with_board();
    app.ui_state.grid_visible = true;
    click(&mut app, main, BoardCounter::Grid);
    let card = app.board_popover_card(main).expect("the Grid popover");
    let texts = plain(lay_out_texts(card, WINDOW));
    let (title, first) = (at(&texts, "Grid").bounds, at(&texts, "0.100 mm").bounds);
    assert!(
        first.y - (title.y + title.height) > 4.0 * title.height,
        "a drawing sits between the title and the presets: {title:?} {first:?}"
    );
    let shown = drawing_band(
        &draw_pixels(app.board_popover_card(main).unwrap(), WINDOW),
        title,
        first,
    );
    event(&mut app, BoardPopoverEvent::GridVisibilityToggled);
    assert!(!app.ui_state.grid_visible, "the switch hides the grid");
    let hidden = drawing_band(
        &draw_pixels(app.board_popover_card(main).unwrap(), WINDOW),
        title,
        first,
    );
    assert_ne!(shown, hidden, "the hidden grid's dots drop out of the drawing");
    event(&mut app, BoardPopoverEvent::GridVisibilityToggled);
    assert!(app.ui_state.grid_visible);
}

/// The popover reads the grid's visibility and the active layer's colour,
/// which the drawing's track is drawn in; the switch is labelled.
#[test]
fn the_grid_popover_reads_visibility_and_the_layer_colour() {
    let (mut app, path, main) = app_with_board();
    click(&mut app, main, BoardCounter::Grid);
    let Some(crate::status_bar::BoardPopoverModel::Grid(grid)) = app.board_popover_model(main)
    else {
        panic!("the Grid popover");
    };
    assert_eq!(grid.visible, app.ui_state.grid_visible);
    let view = app.pcb_layer_view(&path);
    let colour = crate::pcb_canvas::layer_style::painted_layer_colour(view.paint(), view.active());
    assert_eq!(grid.track, colour);
    let card = app.board_popover_card(main).expect("the Grid popover");
    let texts = plain(lay_out_texts(card, WINDOW));
    assert!(texts.iter().any(|t| t.text == "Visible grid"), "{texts:#?}");
}

/// A hover over the drawing changes nothing and keeps the popover open.
#[test]
fn a_hover_over_the_drawing_changes_nothing() {
    let (mut app, _path, main) = app_with_board();
    click(&mut app, main, BoardCounter::Grid);
    let before = (app.ui_state.grid_visible, app.status_grid(main).size_mm);
    event(&mut app, BoardPopoverEvent::GridDrawingHovered);
    assert!(app.ui_state.board_status.popover.is_some());
    assert_eq!(
        (app.ui_state.grid_visible, app.status_grid(main).size_mm),
        before
    );
}

/// On a preset grid the list is the four presets, as before.
#[test]
fn a_preset_grid_adds_no_row() {
    let (mut app, _path, main) = app_with_board();
    click(&mut app, main, BoardCounter::Grid);
    event(&mut app, BoardPopoverEvent::GridPresetPicked(0.25));
    let card = app.board_popover_card(main).expect("the Grid popover");
    let rows: Vec<String> = plain(lay_out_texts(card, WINDOW))
        .into_iter()
        .map(|t| t.text)
        .filter(|t| t.ends_with(" mm") && t.starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    assert_eq!(rows, ["0.100 mm", "0.250 mm", "0.500 mm", "1.270 mm"]);
}

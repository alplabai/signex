//! Mockup row 61 (#2822) on the board: the Selection Filter opens as a
//! compact card under its bar button, as the schematic's does
//! (`app/view/overlays/filter_menu_tests.rs`).

use super::tests::{bar_of, board_app};
use super::*;
use crate::layout_probe::{find, lay_out_texts};

/// Texts of the board filter card, its first line and a kind chip.
const CONTROLS: [&str; 3] = ["All", "None", "Tracks"];

#[test]
fn the_board_filter_card_opens_compact_under_its_button() {
    let window = iced::Size::new(1440.0, 900.0);
    let mut app = board_app();
    app.ui_state.window_size = (window.width, window.height);
    app.ui_state.pcb_filter_presets.clear();
    app.interaction_state.pcb_bar_menu = Some(PcbBarMenu::Filter);

    let metrics = app.ui_state.active_bar_size.metrics();
    let items = bar_of(&app);
    let (offsets, bar_width) = signex_widgets::active_bar::slot_offsets(&items, &metrics);
    let slot = items
        .iter()
        .position(|item| opens(item, PcbBarMenu::Filter))
        .expect("the bar has the Selection Filter");
    // The bar centres on the canvas between the docks (#2854).
    let button_left = app.active_bar_span_in(None).bar_left(bar_width) + offsets[slot];
    let bar_bottom = app.canvas_bounds().y
        + crate::active_bar::bar_top_margin()
        + crate::active_bar::bar_height_for(&metrics);

    let texts = lay_out_texts(app.pcb_active_bar(), window);
    let shown: Vec<(&str, iced::Rectangle)> = CONTROLS
        .iter()
        .map(|label| (*label, find(&texts, label).bounds))
        .collect();
    for (label, at) in &shown {
        assert!(
            at.x >= button_left - 0.5,
            "{label} left of the button: {at:?} < {button_left}"
        );
        assert!(at.y >= bar_bottom, "{label} over the bar: {at:?}");
        assert!(
            at.x + at.width <= window.width && at.y + at.height <= window.height,
            "{label} outside the window: {at:?}"
        );
    }
    // A compact card, not a sheet stretched across the window.
    let left = shown.iter().map(|(_, at)| at.x).fold(f32::MAX, f32::min);
    let right = shown
        .iter()
        .map(|(_, at)| at.x + at.width)
        .fold(f32::MIN, f32::max);
    assert!(
        right - left <= window.width / 2.0,
        "{left}..{right} is not a compact card in {window:?}"
    );
}

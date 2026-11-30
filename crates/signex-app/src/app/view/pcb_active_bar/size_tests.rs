//! #2710: the PCB Active Bar and its dropdowns draw at the Active bar size
//! the preferences hold, through the mount the board editor shows.

use super::tests::{board_app, rows};
use super::*;
use crate::active_bar::{ActiveBarSize, BAR_DROPDOWN_GAP_PX, bar_top_margin};
use crate::layout_probe::{LaidOutText, lay_out_texts, root_size};

const WINDOW: iced::Size = iced::Size::new(1600.0, 900.0);

/// `text` without the bidi isolates the catalog wraps arguments in.
fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// The first row of the View dropdown as the bar's mount lays it out with
/// the bar at `size`.
fn first_view_row(size: ActiveBarSize) -> LaidOutText {
    let mut app = board_app();
    app.ui_state.active_bar_size = size;
    let _ = app.update(bar_message(PcbBarMsg::MenuToggled(PcbBarMenu::View)));
    assert_eq!(app.interaction_state.pcb_bar_menu, Some(PcbBarMenu::View));
    let label = plain(&rows(&app, PcbBarMenu::View)[0].label);
    let texts = lay_out_texts(app.pcb_active_bar(), WINDOW);
    texts
        .into_iter()
        .find(|text| plain(&text.text) == label)
        .unwrap_or_else(|| panic!("{size:?}: no {label:?} row laid out"))
}

/// The mounted bar is as tall as the metrics of the chosen size say. The
/// mount places the strip by `Translate` (#2854), so the strip itself is
/// measured.
#[test]
fn the_board_bar_draws_at_every_active_bar_size() {
    let mut heights = Vec::new();
    for size in ActiveBarSize::ALL {
        let mut app = board_app();
        app.ui_state.active_bar_size = size;
        let drawn = root_size(app.pcb_bar_strip().element, WINDOW);
        let bar = drawn.height;
        assert!(
            (bar - size.metrics().bar_height()).abs() < 0.5,
            "{size:?}: {drawn:?}"
        );
        heights.push(bar);
    }
    assert!(
        heights[0] < heights[1] && heights[1] < heights[2],
        "{heights:?}"
    );
}

/// The open dropdown's rows grow with the bar and open below the bar of
/// their own size, the gap grown with it.
#[test]
fn the_board_bar_dropdown_grows_with_the_active_bar_size() {
    let rows: Vec<(ActiveBarSize, LaidOutText)> = ActiveBarSize::ALL
        .into_iter()
        .map(|size| (size, first_view_row(size)))
        .collect();
    for (size, row) in &rows {
        let below = bar_top_margin() + size.metrics().bar_height() + size.px(BAR_DROPDOWN_GAP_PX);
        assert!(row.bounds.y >= below, "{size:?}: {row:?} under the bar");
    }
    let heights: Vec<f32> = rows.iter().map(|(_, row)| row.bounds.height).collect();
    assert!(
        heights[0] < heights[1] && heights[1] < heights[2],
        "{heights:?}"
    );
}

//! Mockup row 54 (#3479): the Navigator's Filter sheets field is the kit
//! search field with its leading icon, and SHEETS folds.

use iced::Size;
use signex_types::theme::{ThemeId, theme_tokens};

use super::NavigatorMsg;
use super::view::filter_field;
use crate::kit::metrics::{FIELD_GAP, FIELD_HEIGHT, FIELD_PAD_X, SEARCH_ICON};
use crate::layout_probe::{draw_pixels, lay_out_inputs, root_size};
use crate::styles::Spacing;
use crate::styles::tokens::resolve;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WINDOW: Size = Size::new(240.0, 60.0);
const SP: Spacing = Spacing::DEFAULT;

fn context(id: ThemeId) -> crate::panels::PanelContext {
    let (app, _boot) = crate::app::Signex::new();
    let mut ctx = app.document_view.panel_ctx.clone();
    ctx.tokens = theme_tokens(id);
    ctx
}

/// The input starts after the field padding, the 14 px search icon and the
/// gap; the field is 26 px high. The field itself starts at the pane's side
/// inset, which the pane keeps (#3529), so laid out alone it starts at 0.
#[test]
fn the_filter_is_a_search_field_with_a_leading_icon() {
    for id in THEMES {
        let ctx = context(id);
        let inputs = lay_out_inputs(filter_field(&ctx), WINDOW);
        let lead = FIELD_PAD_X + SEARCH_ICON + FIELD_GAP;
        assert!(inputs[0].bounds.x >= lead - 0.5, "{id:?} {:?}", inputs[0]);
        let size = root_size(filter_field(&ctx), WINDOW);
        assert!(
            (size.height - (FIELD_HEIGHT + SP.m + SP.xs)).abs() < 0.5,
            "{id:?} {size:?}"
        );
    }
}

/// Something is drawn in the icon's box that is not the field fill.
#[test]
fn the_search_icon_is_drawn() {
    for id in THEMES {
        let ctx = context(id);
        let fill = resolve(&ctx.tokens).field;
        let want = [fill.r, fill.g, fill.b].map(|c| (c * 255.0).round() as i32);
        let pixels = draw_pixels(filter_field(&ctx), WINDOW);
        let width = WINDOW.width as usize;
        let x0 = FIELD_PAD_X as usize + 1;
        let y0 = SP.m as usize + 6;
        let drawn = (y0..y0 + SEARCH_ICON as usize).any(|y| {
            (x0..x0 + SEARCH_ICON as usize).any(|x| {
                let at = (y * width + x) * 4;
                (0..3).any(|c| (pixels[at + c] as i32 - want[c]).abs() > 24)
            })
        });
        assert!(drawn, "{id:?}: no icon pixels");
    }
}

/// A press on the SHEETS header folds the list and a second one opens it.
#[test]
fn the_sheets_header_toggles_the_fold() {
    let (mut app, _boot) = crate::app::Signex::new();
    assert!(!app.document_view.panel_ctx.navigator.sheets_collapsed);
    let _ = app.handle_navigator_message(NavigatorMsg::SheetsToggled);
    assert!(app.document_view.panel_ctx.navigator.sheets_collapsed);
    let _ = app.handle_navigator_message(NavigatorMsg::SheetsToggled);
    assert!(!app.document_view.panel_ctx.navigator.sheets_collapsed);
}

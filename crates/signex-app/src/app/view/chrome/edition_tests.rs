//! #4039: the edition label a binary's branding names sits beside the mark.
//! Without one the menu row and the search slot are the built-in ones; with
//! one the label shows in the strip and the search field clears it.

use iced::{Element, Size, Widget as _};

use super::graphite::search_geometry;
use crate::app::{Message, Signex};
use crate::branding::Branding;
use crate::layout_probe::{find, lay_out_texts};
use crate::menu_bar::MenuContext;

/// The label the tests draw: no other text of the title bar.
const LABEL: &str = "Lab";

fn app(edition: Option<&str>, width: f32) -> Signex {
    let (app, _boot) = Signex::new();
    let branding = match edition {
        Some(label) => Branding::default().with_edition(label),
        None => Branding::default(),
    };
    let mut app = app.with_branding(branding);
    app.ui_state.main_window_id = Some(iced::window::Id::unique());
    app.ui_state.window_size = (width, 900.0);
    app
}

/// The in-window menu row as the main window builds it.
fn menu_row(app: &Signex) -> Element<'static, Message> {
    crate::menu_bar::view_with_edition(
        &app.document_view.panel_ctx.tokens,
        &app.document_view.panel_ctx.ui_font_name,
        MenuContext::default(),
        app.ui_state.branding.edition(),
    )
    .map(Message::Menu)
    .boxed()
}

/// The strip with its menu row.
fn chrome(app: &Signex) -> Element<'_, Message> {
    app.view_graphite_window_chrome(Some(menu_row(app)), &app.document_view.panel_ctx.tokens)
}

/// The menu row's width the search slot clears, as the app counts it.
fn counted_menu_w(app: &Signex) -> f32 {
    if app.native_menu.hides_in_window_menu() {
        return 0.0;
    }
    crate::menu_bar::approx_menu_bar_width_with_edition(
        &app.ui_state.i18n,
        app.ui_state.branding.edition(),
    )
}

#[test]
fn without_an_edition_the_menu_row_and_the_search_slot_are_unchanged() {
    let i18n = signex_i18n::I18n::en_us();
    assert_eq!(
        crate::menu_bar::approx_menu_bar_width_with_edition(&i18n, None),
        crate::menu_bar::approx_graphite_menu_bar_width(&i18n)
    );
    assert_eq!(crate::menu_bar::approx_edition_width(None), 0.0);
    for width in [700.0_f32, 1280.0, 1440.0, 1920.0] {
        let app = app(None, width);
        assert_eq!(app.ui_state.branding.edition(), None);
        let (leading, trailing) =
            super::buttons::extents_for(&app.window_controls_layout(), false, true);
        let menu_w = if app.native_menu.hides_in_window_menu() {
            0.0
        } else {
            crate::menu_bar::approx_graphite_menu_bar_width(&app.ui_state.i18n)
        };
        assert_eq!(
            app.chrome_search_slot(),
            search_geometry(width, leading, trailing, menu_w),
            "the search slot moved at {width}"
        );
        let texts = lay_out_texts(chrome(&app), Size::new(width, 900.0));
        assert!(!texts.iter().any(|laid| laid.text == LABEL), "{texts:?}");
    }
}

/// The label adds one text to the row; every other text keeps its place
/// or moves right by the label and its gap, never left.
#[test]
fn the_edition_label_adds_one_text_and_moves_nothing_left() {
    let window = Size::new(1440.0, 900.0);
    let plain = lay_out_texts(menu_row(&app(None, 1440.0)), window);
    let with = lay_out_texts(menu_row(&app(Some(LABEL), 1440.0)), window);
    assert_eq!(with.len(), plain.len() + 1, "{with:?}");
    let label = find(&with, LABEL).bounds;
    let others: Vec<_> = with.iter().filter(|laid| laid.text != LABEL).collect();
    // `approx_edition_width` of an empty label is the gap alone.
    let shift = label.width + crate::menu_bar::approx_edition_width(Some(""));
    for (before, after) in plain.iter().zip(others) {
        assert_eq!(before.text, after.text);
        assert!(
            (after.bounds.x - before.bounds.x - shift).abs() < 0.5,
            "{} moved by {} instead of {shift}",
            before.text,
            after.bounds.x - before.bounds.x
        );
    }
}

#[test]
fn the_edition_label_shows_beside_the_mark_and_the_search_clears_it() {
    for width in [1000.0_f32, 1280.0, 1440.0, 1920.0] {
        let app = app(Some(LABEL), width);
        assert_eq!(app.ui_state.branding.edition(), Some(LABEL));
        let texts = lay_out_texts(chrome(&app), Size::new(width, 900.0));
        let label = find(&texts, LABEL).bounds;
        assert!(
            label.y + label.height <= crate::menu_bar::MENU_BAR_HEIGHT,
            "the label left the strip at {width}: {label:?}"
        );
        // The count is an overestimate of the drawn label.
        assert!(
            crate::menu_bar::approx_edition_width(Some(LABEL)) >= label.width,
            "the label is wider than counted: {label:?}"
        );
        if app.native_menu.hides_in_window_menu() {
            continue;
        }
        let (x, _) = app.chrome_search_slot().anchor();
        assert!(
            x >= label.x + label.width,
            "the search runs under the label at {width}: x={x}, {label:?}"
        );
        let (leading, trailing) =
            super::buttons::extents_for(&app.window_controls_layout(), false, true);
        assert_eq!(
            app.chrome_search_slot(),
            search_geometry(width, leading, trailing, counted_menu_w(&app))
        );
    }
}

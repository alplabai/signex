//! #4153: the title-bar search's lengths and its collapsed button at the
//! default text size, and where the items keep their text: beside the full
//! field by the #4039 order, beside the button wherever the text fits next
//! to it. Pinned at 1024 px and 1440 px windows.

use iced::Size;
use signex_i18n::ids;
use signex_types::theme::{ThemeId, theme_tokens};

use super::graphite::{SEARCH_TEXT_MIN_W, SearchSlot, search_room};
use super::item_sizes::{ItemMeasure, ItemSizes};
use super::search_field::{SearchButton, SearchFieldFonts, SearchFieldMetrics};
use super::title_bar_order_tests::{NARROWEST, four, pill};
use super::unsaved_pill::PillSize;
use crate::app::Signex;
use crate::app::view::CHROME_SEARCH_LEFT_GAP;
use crate::chrome::controls::{ChromePlatform, WindowControlsPlacement, resolve};
use crate::extension::TitleBarItemShape;
use crate::kit::metrics::{
    FIELD_BORDER, FIELD_BUTTON_GAP, FIELD_BUTTON_WIDTH, FIELD_HEIGHT, FIELD_KEY_CAP_PAD_X,
    FIELD_PAD_END, FIELD_PAD_X, KEY_CAP_BORDER,
};
use crate::layout_probe::{
    draw_pixels, frame_around, lay_out_frames, lay_out_inputs, lay_out_texts,
};
use crate::styles::TextScale;

const STRIP_H: f32 = crate::menu_bar::MENU_BAR_HEIGHT;

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

/// At the default size the field draws with the field's kit lengths: the
/// icon 8 px inside the 1 px border (9 px from the outer edge), 4 px inside
/// it after the key cap (5 px), 6 px between icon, input and key cap, the
/// key cap's text 5 px inside its own 1 px border (6 px) and 26 px tall;
/// the button it collapses to is 28 px wide, 12 px left of the next
/// control.
#[test]
fn at_the_default_size_the_field_and_its_button_take_the_field_lengths() {
    let m = SearchFieldMetrics::at(TextScale::DEFAULT);
    let pairs = [
        ("pad_left", m.pad_left, 9.0),
        ("pad_right", m.pad_right, 5.0),
        ("gap", m.gap, 6.0),
        ("cap_pad", m.cap_pad, 6.0),
        ("cap_h", m.cap_h, 18.0),
        ("field_h", m.field_h, 26.0),
        ("button.w", m.button.w, 28.0),
        ("button.gap", m.button.gap, 12.0),
    ];
    for (name, got, want) in pairs {
        assert!(
            near(got, want),
            "{name}: {got}, the field's length is {want}"
        );
    }
    assert_eq!(m.button, SearchButton::at(TextScale::DEFAULT));
}

/// The lengths count the borders the field and its key cap are drawn with:
/// iced draws a container's border over its padding.
#[test]
fn the_field_lengths_count_the_borders_drawn_over_the_padding() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let tokens = theme_tokens(id);
        let field = crate::styles::field(&tokens, false)(&iced::Theme::Dark);
        let cap = crate::styles::key_cap(&tokens)(&iced::Theme::Dark);
        assert_eq!(field.border.width, FIELD_BORDER, "{id:?}: field border");
        assert_eq!(cap.border.width, KEY_CAP_BORDER, "{id:?}: key cap border");
    }
    let m = SearchFieldMetrics::at(TextScale::DEFAULT);
    assert!(
        near(m.pad_left, FIELD_BORDER + FIELD_PAD_X),
        "{}",
        m.pad_left
    );
    assert!(
        near(m.pad_right, FIELD_PAD_END + FIELD_BORDER),
        "{}",
        m.pad_right
    );
    assert!(
        near(m.cap_pad, KEY_CAP_BORDER + FIELD_KEY_CAP_PAD_X),
        "{}",
        m.cap_pad
    );
}

/// The lengths follow the Text size: a larger base widens each of them in
/// proportion, so the measured minimum and the drawn field stay one. The
/// 1 px borders stay 1 px.
#[test]
fn a_larger_text_size_scales_the_field_and_its_button() {
    let (small, large) = (
        SearchFieldMetrics::at(TextScale::DEFAULT),
        SearchFieldMetrics::at(TextScale::from_base(18.0)),
    );
    let ratio = 18.0 / TextScale::DEFAULT.base();
    for (got, base, border) in [
        (large.pad_left, small.pad_left, FIELD_BORDER),
        (large.pad_right, small.pad_right, FIELD_BORDER),
        (large.gap, small.gap, 0.0),
        (large.cap_pad, small.cap_pad, KEY_CAP_BORDER),
        (large.button.w, small.button.w, 0.0),
        (large.button.gap, small.button.gap, 0.0),
    ] {
        assert!(
            near(got - border, (base - border) * ratio),
            "{got} vs {base} x {ratio}, border {border}"
        );
    }
}

/// Laid out in a 1440 px window, the field's input starts its border,
/// padding, icon and gap from the field's outer edge, and the key cap ends
/// the padding and border before it, its text its own border and padding
/// inside the cap: what `content_width` sums is what is drawn.
#[test]
fn the_drawn_field_insets_its_input_and_key_cap_by_its_lengths() {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    app.ui_state.window_size = (1440.0, 900.0);
    let SearchSlot::Field { x, w } = app.chrome_search_slot() else {
        panic!("a 1440 px window shows the search field");
    };
    let m = SearchFieldMetrics::at(app.ui_state.text_scale);
    let hint = app.palette_key_hint();
    let tokens = app.document_view.panel_ctx.tokens;
    let window = Size::new(1440.0, STRIP_H);
    let inputs = lay_out_inputs(app.view_graphite_window_chrome(None, &tokens), window);
    let input = inputs
        .iter()
        .find(|i| i.bounds.x >= x && i.bounds.x < x + w)
        .unwrap_or_else(|| panic!("no input in the field at {x}: {inputs:#?}"));
    let want = x + m.pad_left + m.icon + m.gap;
    assert!(
        (input.bounds.x - want).abs() < 0.5,
        "input at {}, want {want}",
        input.bounds.x
    );
    let texts = lay_out_texts(app.view_graphite_window_chrome(None, &tokens), window);
    let cap_text = texts
        .iter()
        .find(|t| t.text == hint && t.bounds.x >= x && t.bounds.x < x + w)
        .unwrap_or_else(|| panic!("no key cap {hint:?} in the field: {texts:#?}"));
    let frames = lay_out_frames(app.view_graphite_window_chrome(None, &tokens), window);
    let cap = frame_around(&frames, cap_text.bounds);
    assert!(
        (cap.x + cap.width - (x + w - m.pad_right)).abs() < 0.5,
        "key cap ends at {}, the field at {}",
        cap.x + cap.width,
        x + w
    );
    assert!(
        (cap_text.bounds.x - (cap.x + m.cap_pad)).abs() < 0.5,
        "key cap text at {}, the cap at {}",
        cap_text.bounds.x,
        cap.x
    );
}

/// At the default size with the English placeholder, the key cap decides on
/// which side of the 330 px step the field's measured minimum lies: over it
/// with `Ctrl+K`, so the field never shows with the items' text dropped;
/// under it with `⌃K`, the same keys as macOS writes them, where the `Esc`
/// cap is the wider one, so it does. The app measures with the cap its own
/// keymap shows.
/// `narrowing_moves_through_the_stages_once_each` pins the stages on both
/// sides.
#[test]
fn the_key_cap_puts_the_default_field_minimum_over_or_under_the_step() {
    const SPELLED: &str = "Ctrl+K";
    const MAC: &str = "⌃K";
    let (app, _boot) = Signex::new();
    let says = |id| app.ui_state.i18n.message(id, &[]).into_string();
    let placeholder = says(ids::MENU_BAR_SEARCH_PLACEHOLDER);
    let esc = says(signex_i18n::shortcut_ids::PALETTE_KEY_ESC);
    let fonts = SearchFieldFonts {
        input: app.chrome_ui_font(),
        cap: crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT),
    };
    let minimum = |hint: &str| {
        SearchFieldMetrics::at(TextScale::DEFAULT).content_width(
            &placeholder,
            &[hint, esc.as_str()],
            fonts,
        )
    };
    let (spelled, mac) = (minimum(SPELLED), minimum(MAC));
    assert!(spelled > SEARCH_TEXT_MIN_W, "{SPELLED}: {spelled} px");
    assert!(mac < SEARCH_TEXT_MIN_W, "{MAC}: {mac} px");

    let hint = app.palette_key_hint();
    assert!([SPELLED, MAC].contains(&hint.as_str()), "fixture: {hint}");
    assert_eq!(app.search_field_min_w(), minimum(&hint), "{hint}");
}

/// The widest window at or under 1400 px whose search is the button.
fn collapsed() -> Signex {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    for step in (40..=140).rev() {
        app.ui_state.window_size = (step as f32 * 10.0, 900.0);
        if matches!(app.chrome_search_slot(), SearchSlot::Button { .. }) {
            return app;
        }
    }
    panic!("no window down to 400 px shows the search button");
}

/// The collapsed search is laid out as the kit's field button: as wide as
/// the kit says, as tall as the field, its gap before the theme toggle.
#[test]
fn the_collapsed_search_is_the_field_button_with_its_gap() {
    let app = collapsed();
    let width = app.ui_state.window_size.0;
    let SearchSlot::Button { x, w } = app.chrome_search_slot() else {
        unreachable!("collapsed() returns the button");
    };
    assert!(near(w, FIELD_BUTTON_WIDTH), "{w}");
    let tokens = app.document_view.panel_ctx.tokens;
    let chrome = app.view_graphite_window_chrome(None, &tokens);
    let frames = lay_out_frames(chrome, Size::new(width, STRIP_H));
    let button = frames
        .iter()
        .find(|f| (f.x - x).abs() < 0.5 && near(f.width, FIELD_BUTTON_WIDTH))
        .unwrap_or_else(|| panic!("no {FIELD_BUTTON_WIDTH} px frame at {x}: {frames:#?}"));
    assert!(near(button.height, FIELD_HEIGHT), "{button:?}");
    let toggle_x = x + w + FIELD_BUTTON_GAP;
    assert!(
        frames
            .iter()
            .any(|f| (f.x - toggle_x).abs() < 0.5 && near(f.width, super::graphite::THEME_W)),
        "no theme toggle {FIELD_BUTTON_GAP} px right of the button at {toggle_x}: {frames:#?}"
    );
}

/// The RGB at `(x, y)` of a `width`-wide RGBA frame.
fn rgb(pixels: &[u8], width: f32, x: f32, y: f32) -> [u8; 3] {
    let at = (y as usize * width as usize + x as usize) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

fn bytes(c: iced::Color) -> [u8; 3] {
    [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8)
}

/// At rest the collapsed search is faced like the field: the field fill
/// inside it, beside its glyph, not the strip showing through.
#[test]
fn the_collapsed_search_rests_on_the_field_fill() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut app = collapsed();
        app.document_view.panel_ctx.tokens = theme_tokens(id);
        let width = app.ui_state.window_size.0;
        let (x, _) = app.chrome_search_slot().anchor();
        let tokens = app.document_view.panel_ctx.tokens;
        let field = bytes(crate::styles::tokens::resolve(&tokens).field);
        let strip = bytes(crate::styles::ti(tokens.toolbar_bg));
        assert_ne!(field, strip, "fixture {id:?}: the field fill shows");
        let chrome = app.view_graphite_window_chrome(None, &tokens);
        let pixels = draw_pixels(chrome, Size::new(width, STRIP_H));
        // Inside the hairline, left of the centred glyph.
        let inside = rgb(&pixels, width, x.ceil() + 3.0, STRIP_H / 2.0);
        let close = (0..3).all(|c| inside[c].abs_diff(field[c]) <= 3);
        assert!(
            close,
            "{id:?}: {inside:?} inside the button, field {field:?}"
        );
    }
}

/// The four-item title bar with the unsaved pill in a `width` window, laid
/// out with the drawn Linux window controls on every platform.
fn four_items_with_pill(width: f32) -> (ItemSizes, SearchSlot, f32) {
    let app = four(width);
    let pill = pill(&app);
    let linux = resolve(ChromePlatform::Linux, WindowControlsPlacement::Auto, None);
    let (leading, controls) = super::buttons::extents_for(&linux, false, true);
    let trailing = controls + PillSize::room(pill);
    let measures = super::title_bar_item_measures(&app);
    let menu_w = app.ui_state.menu_row_width();
    let button = SearchButton::at(app.ui_state.text_scale);
    let field_min = app.search_field_min_w();
    let (sizes, slot) = ItemSizes::lay_out(
        &measures, width, leading, trailing, menu_w, field_min, button,
    );
    (sizes, slot, leading + menu_w + CHROME_SEARCH_LEFT_GAP)
}

/// A 1024 px window: the search is its button and the items keep their
/// text beside it, the button clear of the menu row.
#[test]
fn at_1024_the_search_is_its_button_and_the_items_keep_their_text() {
    let (sizes, slot, menu_end) = four_items_with_pill(1024.0);
    let SearchSlot::Button { x, .. } = slot else {
        panic!("the field at 1024: {slot:?}");
    };
    assert!(sizes.with_text(), "the labels dropped beside the button");
    assert!(
        x >= menu_end,
        "the button runs under the menu: {x} < {menu_end}"
    );
}

/// A 1440 px window: the full field, at least 330 px, and the items keep
/// their text.
#[test]
fn at_1440_the_field_stays_and_the_items_keep_their_text() {
    let (sizes, slot, _) = four_items_with_pill(1440.0);
    let SearchSlot::Field { w, .. } = slot else {
        panic!("the button at 1440: {slot:?}");
    };
    assert!(w >= SEARCH_TEXT_MIN_W, "{w}");
    assert!(sizes.with_text(), "the labels dropped beside the field");
}

/// A split item with a short text, one with a long text and a square.
fn items() -> [ItemMeasure; 3] {
    [
        ItemMeasure {
            shape: TitleBarItemShape::SQUARE.with_text(ids::PDF_NOTES).split(),
            text_w: Some(36.0),
        },
        ItemMeasure {
            shape: TitleBarItemShape::SQUARE.with_text(ids::NOTEBOOK_DESIGN_NOTES_OPEN),
            text_w: Some(96.0),
        },
        ItemMeasure {
            shape: TitleBarItemShape::SQUARE,
            text_w: None,
        },
    ]
}

/// The search and the item text at one width, in the order narrowing goes
/// through them: field with text, field without, button with text, button
/// without.
pub(super) fn stage(sizes: &ItemSizes, slot: SearchSlot) -> u8 {
    match (slot, sizes.with_text()) {
        (SearchSlot::Field { .. }, true) => 0,
        (SearchSlot::Field { .. }, false) => 1,
        (SearchSlot::Button { .. }, true) => 2,
        (SearchSlot::Button { .. }, false) => 3,
    }
}

/// The items keep their text with exactly 330 px of room for the field and
/// drop it with half a pixel less (#4039). The sweeps never land on the
/// step itself: the item gaps are fractional.
#[test]
fn exactly_330_px_of_room_keeps_the_item_text() {
    const WINDOW: f32 = 800.0;
    let items = items();
    let texted = ItemSizes::of(&items, true).total();
    let room = |leading| search_room(WINDOW, leading, texted, 0.0);
    let leading = room(0.0) - SEARCH_TEXT_MIN_W;
    assert_eq!(room(leading), SEARCH_TEXT_MIN_W, "fixture: at the step");
    let keeps_text = |leading| ItemSizes::fit(&items, WINDOW, leading, 0.0, 0.0).with_text();
    assert!(keeps_text(leading), "at the step");
    assert!(!keeps_text(leading + 0.5), "under the step");
}

/// From 2400 px down, one pixel at a time, for field minimums under the
/// 330 px step, exactly at it and over it, with the menu row in the window
/// and with the menus in the system menu bar (no row): each width has one
/// layout and the stages only ever move forward, so the bar never flips
/// between the button with text and the field without. Up to the step, the
/// text the items dropped for the field comes back beside the button; over
/// it, the field never shows without the text. The field is never narrower
/// than its minimum, nor than 330 px beside the text.
#[test]
fn narrowing_moves_through_the_stages_once_each() {
    const IN_WINDOW_MENU: f32 = 420.0;
    const SYSTEM_MENU: f32 = 0.0;
    let step = SEARCH_TEXT_MIN_W;
    for menu_w in [IN_WINDOW_MENU, SYSTEM_MENU] {
        for field_min in [300.0, step - 1.0, step, step + 1.0, 380.0] {
            narrowing_moves_forward(menu_w, field_min);
        }
    }
}

fn narrowing_moves_forward(menu_w: f32, field_min: f32) {
    const LEADING: f32 = 0.0;
    const TRAILING: f32 = 138.0;
    let case = format!("menu {menu_w}, minimum {field_min}");
    let button = SearchButton::at(TextScale::DEFAULT);
    let mut seen = [false; 4];
    let mut last = 0;
    for step in (NARROWEST..=2400).rev() {
        let width = step as f32;
        let lay_out = || {
            ItemSizes::lay_out(
                &items(),
                width,
                LEADING,
                TRAILING,
                menu_w,
                field_min,
                button,
            )
        };
        let (sizes, slot) = lay_out();
        assert_eq!(
            (sizes.clone(), slot),
            lay_out(),
            "two layouts at {width}: {case}"
        );
        let now = stage(&sizes, slot);
        assert!(now >= last, "stage {now} after {last} at {width}: {case}");
        last = now;
        seen[now as usize] = true;
        if let SearchSlot::Field { w, .. } = slot {
            assert!(w >= field_min, "the field is {w} px at {width}: {case}");
            assert!(
                w >= SEARCH_TEXT_MIN_W || !sizes.with_text(),
                "the field is {w} px beside the text at {width}: {case}"
            );
        }
    }
    // Without the text the field is capped at the step, and only a minimum
    // wider than the step makes it the button (#4153): at the step it fits.
    let field_without_text = field_min <= SEARCH_TEXT_MIN_W;
    assert_eq!(seen, [true, field_without_text, true, true], "{case}");
}

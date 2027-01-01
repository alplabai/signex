//! Graphite title and menu bar: 38 px strip with the mark and menus, a
//! centred search field (a search icon button where the field and its
//! whole placeholder do not fit), a light/dark toggle and the window
//! controls. While the command palette is open in the main window the field
//! is its query input. Legacy themes keep `view_main_window_chrome`.

use std::sync::LazyLock;

use iced::widget::{Space, container, mouse_area, row, svg};
use iced::{Alignment, Background, Border, Color, Element, Length, Widget as _};
use signex_i18n::{I18n, ids, shortcut_ids, t};
use signex_widgets::{button, raw, text, text_input, tooltip};

use super::search_field::{SearchButton, SearchFieldFonts, SearchFieldMetrics};
use super::{TS, buttons, unsaved_pill};
use crate::app::view::{CHROME_SEARCH_LEFT_GAP, CHROME_SEARCH_RIGHT_GAP};
use crate::app::{CommandPaletteMsg, Message, Signex, UiMsg, WindowMsg};
use crate::styles::{self, ChromeMetrics, Radii, ti, tokens::resolve};

/// Side of the square theme toggle.
pub(super) const THEME_W: f32 = 28.0;
/// Padding after the theme toggle (and any extension item after it).
pub(super) const CLUSTER_PAD: f32 = 6.0;
/// Widest the search field gets (mockup row 4: 400 px with eight menu
/// roots), unless its content needs more.
pub(super) const SEARCH_MAX_W: f32 = 400.0;
/// Narrowest the field gets while extension items keep their text; below
/// it the items drop their text first (#4039, docs/EXTENSION_API.md).
pub(super) const SEARCH_TEXT_MIN_W: f32 = 330.0;

/// Room the theme toggle takes left of the window controls.
pub(super) const RIGHT_CLUSTER_W: f32 = THEME_W + CLUSTER_PAD;

/// Where the title bar offers the command palette's search.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::app::view) enum SearchSlot {
    /// The search field, its left edge at `x`, `w` wide.
    Field { x: f32, w: f32 },
    /// Too little room between the menu roots and the right cluster for the
    /// field: the search button at `x`, `w` wide, first in the right
    /// cluster.
    Button { x: f32, w: f32 },
}

impl SearchSlot {
    /// `(x, width)` of what the palette card centres under.
    pub(in crate::app::view) fn anchor(self) -> (f32, f32) {
        match self {
            Self::Field { x, w } | Self::Button { x, w } => (x, w),
        }
    }
}

static MOON: LazyLock<svg::Handle> = LazyLock::new(|| {
    svg::Handle::from_memory(
        include_bytes!("../../../../assets/icons/chrome/theme_moon.svg").as_slice(),
    )
});
static SUN: LazyLock<svg::Handle> = LazyLock::new(|| {
    svg::Handle::from_memory(
        include_bytes!("../../../../assets/icons/chrome/theme_sun.svg").as_slice(),
    )
});

/// Where the Graphite search goes. The field is at most [`SEARCH_MAX_W`],
/// centred on the window when that clears the menu row, otherwise flush
/// right of the menu; it only shrinks when the room between the menu row and
/// the right cluster plus window controls is really short. Below `min_w`
/// of room, the field's measured content (`Signex::search_field_min_w`, #4153),
/// it becomes `button`, so its placeholder is never cut off and it never
/// runs under the roots.
pub(super) fn search_geometry(
    window_w: f32,
    leading_w: f32,
    trailing_w: f32,
    menu_w: f32,
    min_w: f32,
    button: SearchButton,
) -> SearchSlot {
    search_geometry_within(
        window_w,
        leading_w,
        trailing_w,
        menu_w,
        SEARCH_MAX_W,
        min_w,
        button,
    )
}

/// [`search_geometry`] with the field at most `max_w` wide, or `min_w`
/// where its content needs more: the title bar items cap it at
/// [`SEARCH_TEXT_MIN_W`] once they dropped their text, so the field never
/// widens as the window narrows.
pub(super) fn search_geometry_within(
    window_w: f32,
    leading_w: f32,
    trailing_w: f32,
    menu_w: f32,
    max_w: f32,
    min_w: f32,
    button: SearchButton,
) -> SearchSlot {
    let max_w = max_w.max(min_w);
    let (menu_end, right_limit) = search_bounds(window_w, leading_w, trailing_w, menu_w);
    let room = right_limit - menu_end;
    if room < min_w {
        return search_button_slot(window_w, trailing_w, button);
    }
    let w = room.min(max_w);
    let centred = (window_w - w) / 2.0;
    let x = centred.min(right_limit - w).max(menu_end);
    SearchSlot::Field { x, w }
}

/// Room for the search field between the menu row (with `leading_w` before
/// it) and the right cluster (with `trailing_w` after it).
pub(super) fn search_room(window_w: f32, leading_w: f32, trailing_w: f32, menu_w: f32) -> f32 {
    let (menu_end, right_limit) = search_bounds(window_w, leading_w, trailing_w, menu_w);
    right_limit - menu_end
}

/// `(menu_end, right_limit)`: where the search may start, after the menu
/// row and its gap, and where a field must end, before its gap to the
/// right cluster.
fn search_bounds(window_w: f32, leading_w: f32, trailing_w: f32, menu_w: f32) -> (f32, f32) {
    let menu_end = leading_w + menu_w + CHROME_SEARCH_LEFT_GAP;
    let right_limit = window_w - (trailing_w + RIGHT_CLUSTER_W + CHROME_SEARCH_RIGHT_GAP);
    (menu_end, right_limit)
}

/// `button` in a `window_w` window with `trailing_w` of window controls
/// and items: first in the right cluster, its gap left of the toggle.
pub(super) fn search_button_slot(
    window_w: f32,
    trailing_w: f32,
    button: SearchButton,
) -> SearchSlot {
    let x = window_w - trailing_w - RIGHT_CLUSTER_W - button.gap - button.w;
    SearchSlot::Button { x, w: button.w }
}

/// Whether `button`, placed by [`search_button_slot`], starts at or right
/// of where the search may start: after the menu row and its gap.
pub(super) fn search_button_clears_menu(
    window_w: f32,
    leading_w: f32,
    trailing_w: f32,
    menu_w: f32,
    button: SearchButton,
) -> bool {
    let (menu_end, _) = search_bounds(window_w, leading_w, trailing_w, menu_w);
    let (x, _) = search_button_slot(window_w, trailing_w, button).anchor();
    x >= menu_end
}

/// Narrowest the field is with its whole placeholder and its key cap at the
/// live text scale (#4153): the window width below which the title bar
/// shows the search button. The cap counts the wider of the palette's key
/// binding and the Esc cap it shows while open, so opening the palette
/// never clips the placeholder or moves the slot.
fn search_field_min_w(app: &Signex) -> f32 {
    let i18n = &app.ui_state.i18n;
    let placeholder = i18n
        .message(ids::MENU_BAR_SEARCH_PLACEHOLDER, &[])
        .into_string();
    let esc = i18n
        .message(shortcut_ids::PALETTE_KEY_ESC, &[])
        .into_string();
    let hint = app.palette_key_hint();
    SearchFieldMetrics::at(app.ui_state.text_scale).content_width(
        &placeholder,
        &[hint.as_str(), esc.as_str()],
        search_field_fonts(app),
    )
}

/// The fonts the field draws in: the input in the UI font the chrome
/// measures with, the key cap in the chrome mono font.
fn search_field_fonts(app: &Signex) -> SearchFieldFonts {
    SearchFieldFonts {
        input: app.chrome_ui_font(),
        cap: crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT),
    }
}

/// Whether a theme-bar colour is dark (picks the sun or moon glyph).
fn is_dark(c: signex_types::theme::Color) -> bool {
    !styles::tokens::is_light_colour(ti(c))
}

impl Signex {
    /// The Graphite main-window strip; see the module docs.
    pub(super) fn view_graphite_window_chrome<'a>(
        &'a self,
        menu_row: Option<Element<'a, Message>>,
        tokens: &signex_types::theme::ThemeTokens,
    ) -> Element<'a, Message> {
        view_graphite_window_chrome(self, menu_row, tokens)
    }

    /// The palette's key binding as the live keymap writes it, empty when
    /// nothing binds it. The key cap and the search button's tooltip name it,
    /// so they never promise a chord the keymap does not have.
    pub(super) fn palette_key_hint(&self) -> String {
        palette_key_hint(self)
    }

    /// Narrowest the search field is with its whole placeholder and key cap
    /// at the live text scale: below it the title bar shows the search
    /// button (#4153).
    pub(super) fn search_field_min_w(&self) -> f32 {
        search_field_min_w(self)
    }

    /// The command-palette field: icon, input and a key cap, on the `field`
    /// fill with a radius-7 hairline. While the palette is open in the main
    /// window the field is its query input: an accent focus border and an
    /// Esc cap in place of the palette's binding `hint`.
    fn graphite_search_field<'a>(
        &'a self,
        tokens: &signex_types::theme::ThemeTokens,
        width: f32,
        hint: String,
    ) -> Element<'a, Message> {
        graphite_search_field(self, tokens, width, hint)
    }
}

fn view_graphite_window_chrome<'a>(
    app: &'a Signex,
    menu_row: Option<Element<'a, Message>>,
    tokens: &signex_types::theme::ThemeTokens,
) -> Element<'a, Message> {
    let theme_id = app.ui_state.effective_theme_id();
    let r = resolve(tokens);
    let ink3 = r.ink3;
    let palette = buttons::Palette {
        theme_id,
        text: ink3,
        hover: ti(tokens.hover),
        close_hover: Color::from_rgba(0.78, 0.22, 0.22, 1.0),
        graphite: true,
    };
    let layout = app.window_controls_layout();
    let fullscreen = app.ui_state.main_window_is_fullscreen();
    let leading_controls = buttons::leading(&layout, palette, fullscreen);
    let trailing_controls = buttons::trailing(&layout, palette);

    let menu_padded = menu_row.map(|row| {
        container(row).padding(iced::Padding {
            left: 10.0,
            ..iced::Padding::ZERO
        })
    });
    let hint = app.palette_key_hint();
    // Mockup row 4: the unsaved pill sits just left of the theme toggle.
    // Measured once: the slot counts its room, so the field stays clear.
    let pill = app.unsaved_pill_size();
    let slot = app.search_slot_beside(pill);
    let metrics = SearchFieldMetrics::at(app.ui_state.text_scale);
    let search_btn = matches!(slot, SearchSlot::Button { .. })
        .then(|| search_button(tokens, &app.ui_state.i18n, theme_id, &metrics, &hint, ink3));

    let drag_zone = || -> Element<'static, Message> {
        mouse_area(
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::Window(WindowMsg::StartMainWindowDrag))
        .on_double_click(Message::Window(WindowMsg::ToggleMaximizeMainWindow))
        .boxed()
    };
    let dark = is_dark(tokens.toolbar_bg);
    let toggle = theme_toggle(
        tokens,
        &app.ui_state.i18n,
        theme_id.light_dark_counterpart(),
        dark,
        ink3,
    );
    let mut cluster_row = row![].align_y(Alignment::Center);
    if let Some(search_btn) = search_btn {
        cluster_row = cluster_row
            .push(search_btn)
            .push(Space::new().width(metrics.button.gap).boxed());
    }
    if let Some(pill) = unsaved_pill::unsaved_pill(tokens, &app.ui_state.i18n, pill) {
        cluster_row = cluster_row
            .push(pill)
            .push(Space::new().width(unsaved_pill::PILL_GAP).boxed());
    }
    cluster_row = cluster_row.push(toggle);
    // Extension items sit after the toggle, before the window controls.
    if let Some(items) = app.title_bar_items_row(ink3) {
        cluster_row = cluster_row.push(items);
    }
    let cluster = container(cluster_row).padding(iced::Padding {
        right: CLUSTER_PAD,
        ..iced::Padding::ZERO
    });

    // The roots sit in the row, so the search button can never overlap
    // them; the field floats over the drag zones at its own x.
    let strip = row![leading_controls]
        .push(menu_padded.boxed())
        .push(drag_zone())
        .push(drag_zone())
        .push(cluster.boxed())
        .push(trailing_controls)
        .width(Length::Fill)
        .align_y(Alignment::Center);
    let mut inner = iced::widget::Stack::new().push(strip.boxed());
    if let SearchSlot::Field { x, w } = slot {
        let field = container(app.graphite_search_field(tokens, w, hint))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                left: x,
                ..iced::Padding::ZERO
            })
            .align_y(iced::alignment::Vertical::Center);
        inner = inner.push(field.boxed());
    }
    container(inner)
        .width(Length::Fill)
        .height(crate::menu_bar::MENU_BAR_HEIGHT)
        .style(styles::toolbar_strip(tokens))
        .boxed()
}

fn palette_key_hint(app: &Signex) -> String {
    app.ui_state.active_keymap.shortcut_label_preferring(
        "open_command_palette",
        "Ctrl+K",
        &app.ui_state.i18n,
    )
}

fn graphite_search_field<'a>(
    app: &'a Signex,
    tokens: &signex_types::theme::ThemeTokens,
    width: f32,
    hint: String,
) -> Element<'a, Message> {
    let r = resolve(tokens);
    let (ink, ink4) = (ti(tokens.text), r.ink4);
    // The same lengths `search_field_min_w` sums, so the breakpoint is the
    // field as drawn at the live text scale.
    let metrics = SearchFieldMetrics::at(app.ui_state.text_scale);
    let fonts = search_field_fonts(app);
    let icon = styles::tinted_glyph(
        crate::icons::icon_chrome_search(app.ui_state.effective_theme_id()),
        metrics.icon,
        crate::kit::field_icon_ink(tokens),
    );
    let palette = &app.ui_state.command_palette;
    let open_here = palette.open && palette.window.is_none();
    let query: &'a str = if palette.window.is_none() {
        &palette.query
    } else {
        ""
    };
    let input = text_input(
        t!(app.ui_state.i18n, ids::MENU_BAR_SEARCH_PLACEHOLDER),
        query,
    )
    .id(crate::app::command_palette::COMMAND_PALETTE_INPUT_ID.clone())
    .on_input(|q| Message::CommandPalette(CommandPaletteMsg::QueryChanged(q)))
    .on_submit(Message::CommandPalette(CommandPaletteMsg::ExecuteSelected))
    .padding(iced::Padding::ZERO)
    .size(metrics.input_text)
    .font(fonts.input)
    .width(Length::Fill)
    .style(move |_: &iced::Theme, _| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: ink4,
        value: ink,
        selection: Color { a: 0.4, ..ink },
    });
    let mut content = row![icon, input]
        .spacing(metrics.gap)
        .align_y(Alignment::Center);
    let cap_label = if open_here {
        Some(signex_widgets::Label::from(t!(
            app.ui_state.i18n,
            shortcut_ids::PALETTE_KEY_ESC
        )))
    } else if hint.is_empty() {
        None
    } else {
        // raw: the key chord, already rendered for the locale by the keymap.
        Some(raw(hint))
    };
    if let Some(label) = cap_label {
        let cap = container(text(label).size(metrics.cap_text).font(fonts.cap))
            .padding(crate::kit::inset::horizontal(metrics.cap_pad))
            .height(metrics.cap_h)
            .align_y(iced::alignment::Vertical::Center)
            .style(styles::key_cap(tokens));
        content = content.push(cap.boxed());
    }
    container(content)
        .padding(iced::Padding {
            right: metrics.pad_right,
            left: metrics.pad_left,
            ..iced::Padding::ZERO
        })
        .width(width)
        .height(metrics.field_h)
        .align_y(iced::alignment::Vertical::Center)
        .style(styles::field(tokens, open_here))
        .boxed()
}

/// The search button shown where the field does not fit (#4153): the kit's
/// field-faced icon button, as tall as the field with the field's glyph at
/// the live text scale (`metrics`), opening the palette as the field does,
/// with a "Search (Ctrl+K)" tooltip from the live keymap.
fn search_button(
    tokens: &signex_types::theme::ThemeTokens,
    i18n: &I18n,
    theme_id: signex_types::theme::ThemeId,
    metrics: &SearchFieldMetrics,
    hint: &str,
    ink: Color,
) -> Element<'static, Message> {
    let hover = ti(tokens.hover);
    let border = ti(tokens.border);
    let label = if hint.is_empty() {
        t!(i18n, ids::MENU_BAR_SEARCH_BUTTON)
    } else {
        t!(i18n, ids::MENU_BAR_SEARCH_BUTTON_KEY, "key" => hint)
    };
    let size = crate::kit::FieldIconSize {
        width: metrics.button.w,
        height: metrics.field_h,
        glyph: metrics.icon,
    };
    let btn = crate::kit::field_icon_button(
        tokens,
        crate::icons::icon_chrome_search(theme_id),
        size,
        Some(Message::CommandPalette(CommandPaletteMsg::Open)),
    );
    chrome_tooltip(btn, label, hover, border, ink)
}

/// A title-bar button with its tooltip below it.
pub(super) fn chrome_tooltip<'a>(
    btn: Element<'a, Message>,
    label: signex_i18n::Localized,
    hover: Color,
    border: Color,
    ink: Color,
) -> Element<'a, Message> {
    let hint = container(text(label).size(TS.caption).color(ink))
        .padding([3, 8])
        .style(signex_widgets::active_bar_dropdown::tooltip_style(
            hover, border,
        ));
    tooltip(btn, hint, tooltip::Position::Bottom).gap(4).boxed()
}

/// Light/dark toggle: sends the existing `ThemeChanged` with the Graphite
/// twin of the opposite lightness. Moon on a light bar, sun on a dark one.
fn theme_toggle(
    tokens: &signex_types::theme::ThemeTokens,
    i18n: &I18n,
    target: signex_types::theme::ThemeId,
    dark_bar: bool,
    ink: Color,
) -> Element<'static, Message> {
    let hover = ti(tokens.hover);
    let border = ti(tokens.border);
    let label = t!(
        i18n,
        if dark_bar {
            ids::MENU_BAR_LIGHT_THEME
        } else {
            ids::MENU_BAR_DARK_THEME
        }
    );
    let glyph = styles::tinted_glyph(if dark_bar { SUN.clone() } else { MOON.clone() }, 15.0, ink);
    let btn = button(
        container(glyph)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill),
    )
    .width(THEME_W)
    .height(ChromeMetrics::DEFAULT.field)
    .padding(iced::Padding::ZERO)
    .on_press(Message::Ui(UiMsg::ThemeChanged(target)))
    .style(move |_: &iced::Theme, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        text_color: ink,
        border: Border {
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..button::Style::default()
    });
    chrome_tooltip(btn.boxed(), label, hover, border, ink)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A field minimum for the geometry tests: the app measures its own
    /// (`Signex::search_field_min_w`); these hold for any minimum.
    const FIELD_MIN: f32 = 160.0;

    /// The search button at the default text size.
    const BUTTON: SearchButton = SearchButton::at(styles::TextScale::DEFAULT);

    /// [`super::search_geometry`] with the search button at the default
    /// text size.
    fn search_geometry(
        window_w: f32,
        leading_w: f32,
        trailing_w: f32,
        menu_w: f32,
        min_w: f32,
    ) -> SearchSlot {
        super::search_geometry(window_w, leading_w, trailing_w, menu_w, min_w, BUTTON)
    }

    /// `(x, w)` of a slot that must be the field.
    fn field(slot: SearchSlot) -> (f32, f32) {
        match slot {
            SearchSlot::Field { x, w } => (x, w),
            SearchSlot::Button { .. } => panic!("expected the field, got {slot:?}"),
        }
    }

    /// The en-US in-window menu row (eight roots once Reports and Window
    /// fold into Tools and View).
    fn menu_row_w() -> f32 {
        crate::menu_bar::approx_graphite_menu_bar_width(&signex_i18n::I18n::en_us())
    }

    #[test]
    fn the_field_is_at_most_400_and_centred_on_a_wide_window() {
        let (x, w) = field(search_geometry(1600.0, 0.0, 132.0, 440.0, FIELD_MIN));
        assert_eq!(w, 400.0);
        assert_eq!(x, (1600.0 - 400.0) / 2.0);
    }

    #[test]
    fn eight_menu_roots_do_not_shrink_the_field_on_a_laptop_window() {
        let menu_w = menu_row_w();
        let (x, w) = field(search_geometry(1440.0, 0.0, 138.0, menu_w, FIELD_MIN));
        assert_eq!(w, 400.0);
        assert!(x >= menu_w);
        assert!(x + w <= 1440.0 - 138.0 - RIGHT_CLUSTER_W);
    }

    #[test]
    fn the_field_clears_the_right_cluster_on_a_narrow_window() {
        let (x, w) = field(search_geometry(900.0, 0.0, 132.0, 440.0, FIELD_MIN));
        assert!(x + w <= 900.0 - 132.0 - RIGHT_CLUSTER_W);
        assert!(x >= 440.0);
    }

    /// Mockup row 4, narrow window: below the field's minimum the title bar shows
    /// the square search button first in the right cluster, left of the
    /// theme toggle, and draws no field.
    #[test]
    fn a_window_too_narrow_for_the_field_shows_the_search_button() {
        let trailing_w = 138.0;
        let window_w = 700.0;
        let slot = search_geometry(window_w, 0.0, trailing_w, menu_row_w(), FIELD_MIN);
        let SearchSlot::Button { x, .. } = slot else {
            panic!("expected the search button, got {slot:?}");
        };
        let toggle_x = window_w - trailing_w - RIGHT_CLUSTER_W;
        assert!(
            (x + BUTTON.w + BUTTON.gap - toggle_x).abs() < 0.01,
            "the button does not sit just left of the theme toggle: x={x}"
        );
        assert_eq!(slot.anchor(), (x, BUTTON.w));
    }

    /// The field shows down to exactly its minimum width; one pixel less of
    /// room and it becomes the button.
    #[test]
    fn the_field_collapses_to_the_button_just_below_its_minimum() {
        // No controls: the right limit is the window less the cluster and gap.
        let right_limit = 1000.0 - RIGHT_CLUSTER_W - CHROME_SEARCH_RIGHT_GAP;
        let menu_w = right_limit - CHROME_SEARCH_LEFT_GAP - FIELD_MIN;
        let (_, w) = field(search_geometry(1000.0, 0.0, 0.0, menu_w, FIELD_MIN));
        assert_eq!(w, FIELD_MIN);
        assert!(matches!(
            search_geometry(1000.0, 0.0, 0.0, menu_w + 1.0, FIELD_MIN),
            SearchSlot::Button { .. }
        ));
    }

    /// #4153: a field whose content needs more than the 400 px cap is as
    /// wide as its content where the window has room, and the button where
    /// it has not; it is never narrower than its content.
    #[test]
    fn a_minimum_above_the_cap_widens_the_field_to_it() {
        let min_w = SEARCH_MAX_W + 50.0;
        let (_, w) = field(search_geometry(3840.0, 0.0, 0.0, 0.0, min_w));
        assert_eq!(w, min_w);
        let right_limit = 1000.0 - RIGHT_CLUSTER_W - CHROME_SEARCH_RIGHT_GAP;
        let menu_w = right_limit - CHROME_SEARCH_LEFT_GAP - min_w;
        assert_eq!(
            field(search_geometry(1000.0, 0.0, 0.0, menu_w, min_w)).1,
            min_w
        );
        assert!(matches!(
            search_geometry(1000.0, 0.0, 0.0, menu_w + 1.0, min_w),
            SearchSlot::Button { .. }
        ));
    }

    /// The field is centred on the window, shrinks monotonically as the
    /// window narrows, and never runs under the menu items or the right
    /// cluster, for every window-control layout; where it would have to, the
    /// button stands in.
    #[test]
    fn search_bar_stays_centred_and_clamped() {
        let in_window = menu_row_w();
        // Windows-style: nothing leading, 138 px of controls trailing.
        search_bar_invariants(0.0, 138.0, in_window);
        // Native macOS lights: room leading, nothing trailing.
        search_bar_invariants(78.0, 0.0, in_window);
        // Round buttons on both sides.
        search_bar_invariants(56.0, 40.0, in_window);
        // The system menu bar carries the menus: nothing to clear.
        search_bar_invariants(78.0, 0.0, 0.0);
    }

    fn search_bar_invariants(leading_w: f32, trailing_w: f32, menu_w: f32) {
        let menu_end = leading_w + menu_w + CHROME_SEARCH_LEFT_GAP;
        for window_w in [700.0_f32, 1000.0, 1280.0, 1440.0, 1920.0, 3840.0] {
            let right_limit = window_w - (trailing_w + RIGHT_CLUSTER_W + CHROME_SEARCH_RIGHT_GAP);
            let (x, w) = match search_geometry(window_w, leading_w, trailing_w, menu_w, FIELD_MIN) {
                SearchSlot::Field { x, w } => (x, w),
                SearchSlot::Button { .. } => {
                    assert!(
                        right_limit - menu_end < FIELD_MIN,
                        "the button replaced a field that had room at {window_w}"
                    );
                    continue;
                }
            };
            assert!(
                (FIELD_MIN..=SEARCH_MAX_W).contains(&w),
                "bar width {w} out of range at {window_w}"
            );
            assert!(
                x >= menu_end,
                "bar slid under the menu at {window_w}: x={x}"
            );
            assert!(x + w <= window_w, "bar overflows the window at {window_w}");
            assert!(
                x + w <= right_limit.max(menu_end + w),
                "bar runs under the right cluster at {window_w}: x={x} w={w}"
            );
            // Centred whenever the window is wide enough for it.
            let centred = (window_w - w) / 2.0;
            if centred >= menu_end && centred + w <= right_limit {
                assert!(
                    (x + w / 2.0 - window_w / 2.0).abs() < 0.01,
                    "bar off window centre at {window_w}: x={x} w={w}"
                );
            }
        }
        // Narrowing the window never widens the bar (the button is narrower
        // than any field).
        let width =
            |window_w| match search_geometry(window_w, leading_w, trailing_w, menu_w, FIELD_MIN) {
                SearchSlot::Field { w, .. } => w,
                SearchSlot::Button { .. } => 0.0,
            };
        assert!(
            width(1100.0) <= width(1920.0),
            "bar grew as the window shrank"
        );
    }

    #[test]
    fn the_toggle_glyph_follows_the_bar_lightness() {
        use signex_types::theme::Color as C;
        let c = |v| C {
            r: v,
            g: v,
            b: v,
            a: 255,
        };
        assert!(is_dark(c(0x17)));
        assert!(!is_dark(c(0xFB)));
    }

    /// #4177: the shipped themes keep their glyph, and a mid-tone bar
    /// (#9A9A9A) is dark by the shared light test, as everywhere else.
    #[test]
    fn the_toggle_glyph_uses_the_shared_light_test() {
        use signex_types::theme::{Color as C, ThemeId, theme_tokens};
        assert!(!is_dark(theme_tokens(ThemeId::GraphiteLight).toolbar_bg));
        assert!(is_dark(theme_tokens(ThemeId::GraphiteDark).toolbar_bg));
        let mid = C::new(0x9A, 0x9A, 0x9A, 0xFF);
        assert!(is_dark(mid));
        assert_eq!(is_dark(mid), !styles::tokens::is_light_colour(ti(mid)));
    }
}

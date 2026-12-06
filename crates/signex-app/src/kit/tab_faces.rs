//! Faces and insets the document tabs (Project tab, Rules tab, Gerber
//! viewer) draw with: a ruled band, an edged box, a bare or inline text
//! field, an overlay button and the canvas chrome of the board cards. Each
//! takes the colours its caller resolved from the theme tokens, so a tab
//! names the face it wants instead of building a style by hand. An edged
//! box is `prefs_faces::framed_with_width`, a framed ground with ink
//! `frame::framed_ink`, a bare field `form::frameless_input_with_selection`.

use iced::border::{Radius, Side};
use iced::widget::{button, container, pick_list, text_editor, text_input};
use iced::{Background, Border, Color, Padding, Shadow, Theme, Vector};
use signex_widgets::constraint_grid::GridMetrics;
use signex_widgets::dropdown_style::DropdownLook;

use super::inset;
use crate::styles::{HAIRLINE, Radii, Spacing};

const SP: Spacing = Spacing::DEFAULT;

/// Gap between a glyph and its words: the small step and half the tiny one.
pub const GLYPH_GAP: f32 = SP.s + SP.xs * 0.5;

/// The gap inside a Rules grid cell and the side room of its headers: half
/// the cell's padding.
pub fn grid_half_pad(m: GridMetrics) -> f32 {
    m.pad / 2.0
}

/// The padding of a Project tab page: a large step over twice that across.
pub fn tab_page_pad() -> Padding {
    inset::xy(SP.xl * 2.0, SP.xl + SP.s)
}

/// The padding of a variant summary card.
pub fn summary_card_pad() -> Padding {
    inset::xy(SP.m, SP.s * 1.5)
}

/// The fill and edge of the cards over the board: the canvas chrome, one
/// dark palette in both themes.
pub const CANVAS_CARD: Color = Color::from_rgba8(0x1D, 0x1F, 0x23, 0.92);
/// A board card's edge.
pub const CANVAS_EDGE: Color = Color::from_rgb8(0x34, 0x36, 0x3C);
/// Text on a board card.
pub const CANVAS_INK: Color = Color::from_rgb8(0xEC, 0xEA, 0xE5);
/// A fact's name on a board card.
pub const CANVAS_KEY: Color = Color::from_rgb8(0x8E, 0x90, 0x97);

/// `ink` text on `fill` with rounded corners.
pub fn tinted_radius(
    fill: Color,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// [`tinted_radius`] while `tint` is set, else a bare box with the corners.
pub fn tint_when(
    tint: Option<(Color, Color)>,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: tint.map(|(fill, _)| Background::Color(fill)),
        text_color: tint.map(|(_, ink)| ink),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `fill` with a rule of `width` under it; `radius` shapes the corners.
pub fn banded(
    fill: Option<Color>,
    radius: Radius,
    width: f32,
    color: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: Border {
            color,
            radius,
            ..Border::default()
        }
        .bottom(Side::default().width(width)),
        ..container::Style::default()
    }
}

/// `fill` with a rule of `width` along the bottom; no rule when `color` is none.
pub fn rule_below(
    fill: Option<Color>,
    width: f32,
    color: Option<Color>,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: color.map_or_else(Border::default, |color| {
            Border::default().bottom(Side::default().width(width).color(color))
        }),
        ..container::Style::default()
    }
}

/// `fill` with a rule of `width` along the top.
pub fn rule_above(
    fill: Option<Color>,
    width: f32,
    color: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: Border::default().top(Side::default().width(width).color(color)),
        ..container::Style::default()
    }
}

/// `fill` with a rule of `width` down the left edge.
pub fn rule_left(
    fill: Option<Color>,
    width: f32,
    color: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: Border::default().left(Side::default().width(width).color(color)),
        ..container::Style::default()
    }
}

/// `fill` with a rule of `width` down the right edge.
pub fn rule_right(
    fill: Option<Color>,
    width: f32,
    color: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: Border::default().right(Side::default().width(width).color(color)),
        ..container::Style::default()
    }
}

/// `fill` with rounded corners and a bar of `width` down the left edge.
pub fn rule_left_rounded(
    fill: Option<Color>,
    radius: f32,
    width: f32,
    color: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: Border::default()
            .rounded(radius)
            .left(Side::default().width(width).color(color)),
        ..container::Style::default()
    }
}

/// The card laid over a board's corner: canvas chrome, ink and a hairline.
pub fn canvas_card() -> impl Fn(&Theme) -> container::Style + 'static {
    super::frame::framed_ink(CANVAS_CARD, CANVAS_INK, CANVAS_EDGE, Radii::GRAPHITE.button)
}

/// The frame a drop target takes over its tab: an `accent` edge of `width`
/// and a faint wash of the same colour.
pub fn drop_zone(
    accent: Color,
    width: f32,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        border: Border {
            color: accent,
            width,
            radius: radius.into(),
            ..Border::default()
        },
        // ast-grep-ignore: no-copper-wash
        background: Some(Background::Color(Color { a: 0.06, ..accent })),
        ..container::Style::default()
    }
}

/// A square swatch button: `colour` inside a hairline of `line`.
pub fn swatch_button(
    colour: Color,
    line: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| button::Style {
        background: Some(Background::Color(colour)),
        border: Border {
            color: line,
            width: HAIRLINE,
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

fn overlay_fill(
    selected: Option<Color>,
    hover: Color,
    pressed: Color,
    status: button::Status,
) -> Option<Background> {
    selected
        .or(match status {
            button::Status::Hovered => Some(hover),
            button::Status::Pressed => Some(pressed),
            _ => None,
        })
        .map(Background::Color)
}

/// A bare button with rounded corners: `selected` when it is, else the
/// `hover` or `pressed` overlay under the pointer.
pub fn overlay_button(
    selected: Option<Color>,
    hover: Color,
    pressed: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: overlay_fill(selected, hover, pressed, status),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The colours of a [`choice_card`].
#[derive(Debug, Clone, Copy)]
pub struct ChoiceCard {
    /// The card at rest.
    pub fill: Color,
    /// The card while it is the chosen one.
    pub wash: Color,
    /// The card under the pointer when it is not chosen.
    pub hover: Color,
    /// Its words.
    pub ink: Color,
    /// Its hairline.
    pub edge: Color,
}

/// A button card: `wash` while `on`, `hover` under the pointer otherwise.
pub fn choice_card(
    card: ChoiceCard,
    on: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let background = match status {
            button::Status::Hovered | button::Status::Pressed if !on => card.hover,
            _ if on => card.wash,
            _ => card.fill,
        };
        button::Style {
            background: Some(Background::Color(background)),
            text_color: card.ink,
            border: Border {
                width: HAIRLINE,
                color: card.edge,
                radius: Radii::GRAPHITE.card.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A text input with no frame at rest, the `field` fill and a `line`
/// hairline on hover, the `accent` frame while focused.
pub fn hover_framed_field(
    field: Color,
    line: Color,
    accent: Color,
    placeholder: Color,
    value: Color,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |_: &Theme, status: text_input::Status| {
        let (background, frame) = match status {
            text_input::Status::Focused { .. } => (field, accent),
            text_input::Status::Hovered => (field, line),
            text_input::Status::Active | text_input::Status::Disabled => {
                (Color::TRANSPARENT, Color::TRANSPARENT)
            }
        };
        text_input::Style {
            background: Background::Color(background),
            border: Border {
                width: HAIRLINE,
                color: frame,
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            placeholder,
            value,
            selection: Color { a: 0.4, ..accent },
        }
    }
}

/// A multi-line editor with no fill or edge of its own.
pub fn bare_editor(
    placeholder: Color,
    value: Color,
    selection: Color,
) -> impl Fn(&Theme, text_editor::Status) -> text_editor::Style + 'static {
    move |_: &Theme, _: text_editor::Status| text_editor::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder,
        value,
        selection,
    }
}

/// A closed pick list that reads in the quiet ink while it holds the
/// built-in value.
pub fn built_in_pick(
    look: DropdownLook,
    built_in: bool,
) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style + 'static {
    move |_: &Theme, status: pick_list::Status| {
        let mut style = look.field_style(status);
        if built_in {
            style.text_color = look.ink3;
        }
        style
    }
}

/// A form text input that turns to the error colours while its value is
/// `refused`.
pub fn error_tinted_input(
    refused: bool,
    err: Color,
    err_soft: Color,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |theme: &Theme, status: text_input::Status| {
        let mut look = crate::panels::form_look::text_input_style(theme, status);
        if refused {
            look.border.color = err;
            look.background = Background::Color(err_soft);
            look.value = err;
        }
        look
    }
}

/// Gap between the items of a small popover menu.
pub const MENU_STACK_GAP: f32 = 2.0;

/// Padding of a text input in a form row (4 above and below, 6 at the sides).
pub fn form_input_pad() -> Padding {
    inset::xy(6.0, 4.0)
}

/// Padding of a one-line row, `x` at the sides and 2 above and below.
pub fn line_pad(x: f32) -> Padding {
    inset::xy(x, 2.0)
}

/// Padding of a drop-down toggle's face: the medium step at the sides, 4
/// above and below.
pub fn toggle_pad() -> Padding {
    inset::xy(SP.m, 4.0)
}

/// Padding of a preview box (6 above and below, 8 at the sides).
pub fn preview_pad() -> Padding {
    inset::xy(8.0, 6.0)
}

/// A bare button in `ink` that takes `hover` (when there is one) under the
/// pointer, not while pressed, with corners of `radius`.
pub fn hover_ink_rounded(
    hover: Option<Color>,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let lit = matches!(status, button::Status::Hovered);
        rounded_ink(hover.filter(|_| lit), ink, radius)
    }
}

/// [`hover_ink_rounded`] that holds the `hover` fill while pressed too.
pub fn hover_press_ink_rounded(
    hover: Option<Color>,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
        rounded_ink(hover.filter(|_| lit), ink, radius)
    }
}

fn rounded_ink(background: Option<Color>, ink: Color, radius: f32) -> button::Style {
    button::Style {
        background: background.map(Background::Color),
        text_color: ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A button on `rest` that takes `over` under the pointer (not while
/// pressed), inside a hairline `edge`, `ink` text, corners of `radius`.
pub fn hover_swap_button(
    (rest, over): (Color, Color),
    edge: Color,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let fill = if matches!(status, button::Status::Hovered) {
            over
        } else {
            rest
        };
        button::Style {
            background: Some(Background::Color(fill)),
            text_color: ink,
            border: Border {
                width: HAIRLINE,
                color: edge,
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A table line as a button: its `rest` fill (a flagged or selected line
/// keeps it), else `hover` under the pointer or while pressed, with `ink`
/// text and no edge.
pub fn line_button(
    rest: Option<Color>,
    hover: Color,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: rest.or(lit.then_some(hover)).map(Background::Color),
            text_color: ink,
            ..button::Style::default()
        }
    }
}

/// A small popover menu card: `fill` inside a hairline `edge` at the button
/// radius, a `shadow` colour dropped 4 below and blurred over 14.
pub fn menu_popover(
    fill: Color,
    edge: Color,
    shadow: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    super::view_faces::shadowed(
        super::surface::framed(Some(fill), edge, Radii::GRAPHITE.button),
        Shadow {
            color: shadow,
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::bar_faces::{card_button, lit_cell};
    use crate::kit::chrome_faces::dialog_faces::row_ground;
    use crate::kit::form::frameless_input_with_selection;
    use crate::kit::frame::framed_ink;
    use crate::kit::prefs_faces::framed_with_width;

    const A: Color = Color::from_rgb(1.0, 0.0, 0.0);
    const B: Color = Color::from_rgb(0.0, 1.0, 0.0);
    const C: Color = Color::from_rgb(0.0, 0.0, 1.0);

    #[test]
    fn the_steps_keep_their_values() {
        let m = GridMetrics::for_text(12.0);
        assert_eq!(grid_half_pad(m), m.pad / 2.0);
        assert!((GLYPH_GAP - (SP.s + SP.xs / 2.0)).abs() < f32::EPSILON);
        assert_eq!(tab_page_pad(), Padding::from([SP.xl + SP.s, SP.xl * 2.0]));
        assert_eq!(summary_card_pad(), Padding::from([SP.s * 1.5, SP.m]));
    }

    #[test]
    fn an_edged_box_has_its_fill_width_and_radius() {
        let s = framed_with_width(Some(A), B, 1.5, 4.0)(&Theme::Dark);
        assert_eq!(s.background, Some(Background::Color(A)));
        assert_eq!((s.border.width, s.border.color), (1.5, B));
        assert_eq!(s.border.radius, Radius::from(4.0));
        assert!(
            framed_with_width(None, B, 1.0, 0.0)(&Theme::Dark)
                .background
                .is_none()
        );
    }

    #[test]
    fn a_rule_is_drawn_on_its_side_only() {
        let below = rule_below(Some(A), 2.0, Some(B))(&Theme::Dark);
        assert_eq!(below.background, Some(Background::Color(A)));
        assert_eq!(below.border.bottom.width, Some(2.0));
        assert!(below.border.top.width.is_none());
        let none = rule_below(None, 2.0, None)(&Theme::Dark);
        assert!(none.border.bottom.width.is_none());
        let left = rule_left(None, 1.0, B)(&Theme::Dark);
        assert_eq!(left.border.left.color, Some(B));
        let right = rule_right(None, 1.0, B)(&Theme::Dark);
        assert_eq!(right.border.right.width, Some(1.0));
        let above = rule_above(None, 1.0, B)(&Theme::Dark);
        assert_eq!(above.border.top.width, Some(1.0));
        let bar = rule_left_rounded(Some(A), 3.0, 2.0, C)(&Theme::Dark);
        assert_eq!(bar.border.left.width, Some(2.0));
        assert_eq!(bar.border.radius, Radius::from(3.0));
    }

    #[test]
    fn a_band_rules_its_bottom_in_the_border_colour() {
        let s = banded(Some(A), Radius::from(2.0), 1.0, B)(&Theme::Dark);
        assert_eq!(s.border.color, B);
        assert_eq!(s.border.bottom.width, Some(1.0));
        assert_eq!(s.border.radius, Radius::from(2.0));
    }

    #[test]
    fn a_tint_carries_its_ink_only_while_set() {
        let on = tint_when(Some((A, B)), 2.0)(&Theme::Dark);
        assert_eq!(
            (on.background, on.text_color),
            (Some(Background::Color(A)), Some(B))
        );
        let off = tint_when(None, 2.0)(&Theme::Dark);
        assert_eq!((off.background, off.text_color), (None, None));
        let s = tinted_radius(A, B, 5.0)(&Theme::Dark);
        assert_eq!(s.text_color, Some(B));
        let f = framed_ink(A, B, C, 3.0)(&Theme::Dark);
        assert_eq!((f.border.color, f.border.width), (C, HAIRLINE));
        assert!(
            row_ground(None, Radius::from(1.0))(&Theme::Dark)
                .background
                .is_none()
        );
    }

    #[test]
    fn the_board_card_takes_the_canvas_chrome() {
        let s = canvas_card()(&Theme::Light);
        assert_eq!(s.background, Some(Background::Color(CANVAS_CARD)));
        assert_eq!(s.text_color, Some(CANVAS_INK));
        assert_eq!(s.border.color, CANVAS_EDGE);
    }

    /// A fact's name on a board card keeps its grey, #8E9097.
    #[test]
    fn the_board_card_key_keeps_its_grey() {
        assert_eq!(CANVAS_KEY.into_rgba8(), [0x8E, 0x90, 0x97, 0xFF]);
    }

    #[test]
    fn a_drop_zone_washes_in_its_accent() {
        let s = drop_zone(A, 2.0, 4.0)(&Theme::Dark);
        assert_eq!(
            s.background,
            Some(Background::Color(Color { a: 0.06, ..A }))
        );
        assert_eq!(s.border.width, 2.0);
    }

    #[test]
    fn the_overlay_button_lights_under_the_pointer_unless_selected() {
        let rest = overlay_button(None, A, B, 2.0);
        assert!(
            rest(&Theme::Dark, button::Status::Active)
                .background
                .is_none()
        );
        assert_eq!(
            rest(&Theme::Dark, button::Status::Hovered).background,
            Some(Background::Color(A))
        );
        assert_eq!(
            rest(&Theme::Dark, button::Status::Pressed).background,
            Some(Background::Color(B))
        );
        let chosen = overlay_button(Some(C), A, B, 2.0);
        assert_eq!(
            chosen(&Theme::Dark, button::Status::Hovered).background,
            Some(Background::Color(C))
        );
        let inked = crate::kit::button_faces::washed(A, B, Some(C), 2.0)(
            &Theme::Dark,
            button::Status::Active,
        );
        assert_eq!(inked.text_color, C);
    }

    #[test]
    fn the_plain_buttons_keep_their_fill_and_edge() {
        let r = card_button(A, B, (C, C), 0.0)(&Theme::Dark, button::Status::Active);
        assert_eq!((r.border.color, r.border.width), (C, HAIRLINE));
        assert!(
            lit_cell(None, 0.0)(&Theme::Dark, button::Status::Active)
                .background
                .is_none()
        );
        let w = swatch_button(A, B, 3.0)(&Theme::Dark, button::Status::Active);
        assert_eq!(w.border.radius, Radius::from(3.0));
    }

    #[test]
    fn a_choice_card_washes_when_on_and_hovers_when_not() {
        let card = ChoiceCard {
            fill: A,
            wash: B,
            hover: C,
            ink: A,
            edge: B,
        };
        let bg = |on, status| choice_card(card, on)(&Theme::Dark, status).background;
        assert_eq!(
            bg(true, button::Status::Hovered),
            Some(Background::Color(B))
        );
        assert_eq!(
            bg(false, button::Status::Hovered),
            Some(Background::Color(C))
        );
        assert_eq!(
            bg(false, button::Status::Active),
            Some(Background::Color(A))
        );
    }

    #[test]
    fn the_bare_fields_draw_no_frame_and_the_inline_one_frames_on_focus() {
        let bare =
            frameless_input_with_selection(A, B, C)(&Theme::Dark, text_input::Status::Active);
        assert_eq!(bare.background, Background::Color(Color::TRANSPARENT));
        assert_eq!((bare.placeholder, bare.value, bare.selection), (A, B, C));
        let rest = hover_framed_field(A, B, C, A, B)(&Theme::Dark, text_input::Status::Active);
        assert_eq!(rest.border.color, Color::TRANSPARENT);
        let hovered = hover_framed_field(A, B, C, A, B)(&Theme::Dark, text_input::Status::Hovered);
        assert_eq!(
            (hovered.background, hovered.border.color),
            (Background::Color(A), B)
        );
        let editor = bare_editor(A, B, C)(&Theme::Dark, text_editor::Status::Active);
        assert_eq!(editor.value, B);
    }

    #[test]
    fn a_built_in_pick_reads_in_the_quiet_ink() {
        let look = DropdownLook::of_theme(&Theme::Dark);
        let quiet = built_in_pick(look, true)(&Theme::Dark, pick_list::Status::Active);
        assert_eq!(quiet.text_color, look.ink3);
        let set = built_in_pick(look, false)(&Theme::Dark, pick_list::Status::Active);
        assert_eq!(
            set.text_color,
            look.field_style(pick_list::Status::Active).text_color
        );
    }

    #[test]
    fn a_refused_input_turns_to_the_error_colours() {
        let s = error_tinted_input(true, A, B)(&Theme::Dark, text_input::Status::Active);
        assert_eq!((s.border.color, s.value), (A, A));
        assert_eq!(s.background, Background::Color(B));
        let ok = error_tinted_input(false, A, B)(&Theme::Dark, text_input::Status::Active);
        assert_ne!(ok.value, A);
    }

    #[test]
    fn the_bom_insets_keep_their_values() {
        assert_eq!(MENU_STACK_GAP, 2.0);
        assert_eq!(form_input_pad(), Padding::from([4.0, 6.0]));
        assert_eq!(line_pad(SP.s), Padding::from([2.0, SP.s]));
        assert_eq!(toggle_pad(), Padding::from([4.0, SP.m]));
        assert_eq!(preview_pad(), Padding::from([6.0, 8.0]));
    }

    #[test]
    fn a_hover_ink_button_fills_under_the_pointer_only() {
        let theme = Theme::Dark;
        let at = |status| hover_ink_rounded(Some(A), B, 3.0)(&theme, status);
        assert_eq!(
            at(button::Status::Hovered).background,
            Some(Background::Color(A))
        );
        assert!(at(button::Status::Active).background.is_none());
        assert!(at(button::Status::Pressed).background.is_none());
        assert_eq!(at(button::Status::Active).text_color, B);
        assert_eq!(at(button::Status::Active).border.radius, Radius::from(3.0));
        let held = hover_press_ink_rounded(Some(A), B, 3.0)(&theme, button::Status::Pressed);
        assert_eq!(held.background, Some(Background::Color(A)));
        let none = hover_press_ink_rounded(None, B, 3.0)(&theme, button::Status::Hovered);
        assert!(none.background.is_none());
    }

    #[test]
    fn a_hover_swap_button_lights_on_hover_only() {
        let theme = Theme::Dark;
        let at = |status| hover_swap_button((A, B), C, A, 3.0)(&theme, status);
        assert_eq!(
            at(button::Status::Hovered).background,
            Some(Background::Color(B))
        );
        let rest = at(button::Status::Active);
        assert_eq!(rest.background, Some(Background::Color(A)));
        assert_eq!(at(button::Status::Pressed).background, rest.background);
        assert_eq!((rest.border.color, rest.border.width), (C, HAIRLINE));
        assert_eq!(rest.border.radius, Radius::from(3.0));
    }

    #[test]
    fn a_line_button_keeps_its_rest_fill_under_the_pointer() {
        let theme = Theme::Dark;
        let kept = line_button(Some(A), B, C)(&theme, button::Status::Hovered);
        assert_eq!(kept.background, Some(Background::Color(A)));
        let hot = line_button(None, B, C)(&theme, button::Status::Pressed);
        assert_eq!(hot.background, Some(Background::Color(B)));
        let idle = line_button(None, B, C)(&theme, button::Status::Active);
        assert!(idle.background.is_none());
        assert_eq!(idle.text_color, C);
    }

    #[test]
    fn a_popover_has_its_edge_and_shadow() {
        let s = menu_popover(A, B, C)(&Theme::Dark);
        assert_eq!(s.background, Some(Background::Color(A)));
        assert_eq!(s.border.color, B);
        assert_eq!(s.shadow.color, C);
        assert_eq!(s.shadow.offset, Vector::new(0.0, 4.0));
        assert_eq!(s.shadow.blur_radius, 14.0);
    }
}

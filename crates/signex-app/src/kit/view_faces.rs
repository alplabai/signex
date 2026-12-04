//! Faces and lengths the app's own views (dialogs, overlays, notebook and
//! channel views) share, so a view names what it draws instead of building
//! a style by hand: framed and lifted containers, plain-ink buttons, a
//! gradient channel slider, a flat editor, the board-material colours and
//! the few insets that belong to one view.
//!
//! Every face is a plain function of resolved colours; none reads state.

use iced::advanced::text::highlighter;
use iced::widget::{button, checkbox, container, slider, svg, text_editor, text_input};
use iced::{Background, Border, Color, Padding, Shadow, Theme};
use signex_types::theme::ThemeId;

use super::inset;
use crate::styles::{HAIRLINE, Radii, Spacing};

const SP: Spacing = Spacing::DEFAULT;

/// A button's look, named here so a view's own face function can return it.
pub type ButtonLook = button::Style;

/// A checkbox's look, named for the same reason.
pub type CheckboxLook = checkbox::Style;

/// A highlighted span's look, named for a view's own token-to-look function.
pub type SpanLook = highlighter::Style;

/// Half the extra-small step: the gap between a name and its caption line.
pub const LINE_GAP: f32 = SP.xs / 2.0;

/// The gap of a form's rows in a profile dialog.
pub const FORM_GAP: f32 = 6.0;

/// The gap of the stack-up's layer rows.
pub const STACK_GAP: f32 = 3.0;

/// The vertical padding of the canvas text editor's field.
pub const EDITOR_PAD_Y: f32 = 1.0;

/// The horizontal padding of a tab-title tooltip pill.
pub const TAB_TIP_PAD_X: f32 = 10.0;

/// Padding of a profile form's panel: 14 at the sides, 8 above and below.
pub fn profile_form_pad() -> Padding {
    inset::xy(14.0, 8.0)
}

/// Padding of the path field of the child-sheet dialog.
pub fn path_field_pad() -> Padding {
    inset::xy(8.0, 6.0)
}

/// Padding of a badge in the sheet-sync table: three quarters of the
/// medium step at the sides.
pub fn sync_badge_pad() -> Padding {
    inset::horizontal(SP.m * 0.75)
}

/// Padding of a key cap inside running text, `caption` being the text size.
pub fn key_cap_span_pad(caption: f32) -> Padding {
    inset::xy(caption * 0.25, caption * 0.1)
}

/// `fill` (none paints nothing) inside an `edge` of `width` at `radius`.
pub fn outlined(
    fill: Option<Color>,
    edge: Color,
    width: f32,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: Border {
            width,
            color: edge,
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A `background` (a colour or a gradient) at `radius`, no edge.
pub fn backed(
    background: Background,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(background),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A floating card: `fill` inside a hairline `edge` at `radius`, with
/// `shadow`.
pub fn lifted(
    fill: Color,
    edge: Color,
    radius: f32,
    shadow: Shadow,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: radius.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// [`lifted`] that also sets the text ink of what it holds.
pub fn lifted_ink(
    fill: Color,
    ink: Color,
    edge: Color,
    radius: f32,
    shadow: Shadow,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        text_color: Some(ink),
        ..lifted(fill, edge, radius, shadow)(&Theme::Dark)
    }
}

/// `base` with `shadow` under it.
pub fn shadowed(
    base: impl Fn(&Theme) -> container::Style + 'static,
    shadow: Shadow,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| container::Style {
        shadow,
        ..base(theme)
    }
}

/// A ground of `fill` with `ink` text at `radius`, no edge, under `shadow`
/// (a toast).
pub fn ground_ink(
    fill: Color,
    ink: Color,
    radius: f32,
    shadow: Shadow,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// [`ground_ink`] with no shadow: a banner's ground and its ink at `radius`.
pub fn tinted_at(
    fill: Color,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    ground_ink(fill, ink, radius, Shadow::default())
}

/// A hairline of `color` along the top edge only.
pub fn top_rule(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        border: Border::default().top(iced::border::Side::default().width(HAIRLINE).color(color)),
        ..container::Style::default()
    }
}

/// A rule of `color` and `width` along the right edge only.
pub fn right_rule(color: Color, width: f32) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        border: Border::default().right(iced::border::Side::default().width(width).color(color)),
        ..container::Style::default()
    }
}

/// A button on `background` (none: bare) with `ink` text, no edge.
pub fn washed(
    background: Option<Color>,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| washed_look(background, ink)
}

/// The look [`washed`] gives every status.
pub fn washed_look(background: Option<Color>, ink: Color) -> ButtonLook {
    button::Style {
        background: background.map(Background::Color),
        text_color: ink,
        ..button::Style::default()
    }
}

/// A button whose look is `look(status)` (a face that ignores the theme).
pub fn button_by(
    look: impl Fn(button::Status) -> ButtonLook + 'static,
) -> impl Fn(&Theme, button::Status) -> ButtonLook + 'static {
    move |_: &Theme, status: button::Status| look(status)
}

/// A checkbox whose look is `face(theme, status, ink)`.
pub fn checkbox_by(
    face: fn(&Theme, checkbox::Status, Color) -> CheckboxLook,
    ink: Color,
) -> impl Fn(&Theme, checkbox::Status) -> CheckboxLook + 'static {
    move |theme: &Theme, status: checkbox::Status| face(theme, status, ink)
}

/// A thumbnail button of a picker: `selected` while `chosen` with a 1.5 px
/// `accent` ring, `hover` under the pointer, at the control radius.
pub fn thumb_button(
    chosen: bool,
    selected: Color,
    hover: Color,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered);
        let fill = match (chosen, hovered) {
            (true, _) => Some(selected),
            (false, true) => Some(hover),
            (false, false) => None,
        };
        button::Style {
            background: fill.map(Background::Color),
            border: Border {
                width: if chosen { 1.5 } else { 0.0 },
                color: accent,
                radius: Radii::GRAPHITE.control.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A small action of a layer-set form: `primary` fills it, otherwise it
/// takes `hover` under the pointer and a `line` edge, at the small radius.
pub fn set_button(
    primary: Option<Color>,
    hover: Color,
    line: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: if primary.is_some() {
            primary.map(Background::Color)
        } else {
            matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(Background::Color(hover))
        },
        border: Border {
            width: if primary.is_some() { 0.0 } else { 1.0 },
            color: line,
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A colour swatch that is a button: `fill` inside a hairline `line`, the
/// corner a quarter of its `side`.
pub fn swatch_button(
    fill: Color,
    line: Color,
    side: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| button::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: line,
            width: HAIRLINE,
            radius: (side / 4.0).into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A glyph tinted `ink`.
pub fn svg_ink(ink: Color) -> impl Fn(&Theme, svg::Status) -> svg::Style + 'static {
    move |_: &Theme, _: svg::Status| svg::Style {
        color: Some(ink),
        ..svg::Style::default()
    }
}

/// The form text input, its edge in `error` while `error` is set.
pub fn flagged_input(
    error: Option<Color>,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |theme: &Theme, status: text_input::Status| {
        let mut style = crate::panels::form_look::text_input_style(theme, status);
        if let Some(error) = error {
            style.border.color = error;
        }
        style
    }
}

/// The canvas text editor's field: `paper` inside an `edge` of one pixel at
/// `radius`.
pub fn inline_editor(
    paper: Color,
    edge: Color,
    radius: f32,
    placeholder: Color,
    ink: Color,
    selection: Color,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |_: &Theme, _: text_input::Status| text_input::Style {
        background: Background::Color(paper),
        border: Border {
            color: edge,
            width: 1.0,
            radius: radius.into(),
            ..Border::default()
        },
        placeholder,
        value: ink,
        selection,
    }
}

/// A multi-line editor with no ground and no edge, so the box it sits in
/// shows.
pub fn clear_editor(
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

/// A highlighted span's look: `color` and a font `style`.
pub fn span_look(color: Option<Color>, style: Option<iced::font::Style>) -> SpanLook {
    highlighter::Style { color, style }
}

/// The slider of a colour channel: no rail of its own (a gradient sits
/// under it), a raised round handle ringed in `ring`.
pub fn channel_slider(
    knob: Color,
    ring: Color,
    rail: f32,
    radius: f32,
) -> impl Fn(&Theme, slider::Status) -> slider::Style + 'static {
    move |_: &Theme, _: slider::Status| slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(Color::TRANSPARENT),
                Background::Color(Color::TRANSPARENT),
            ),
            width: rail,
            border: Border::default(),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius },
            background: Background::Color(knob),
            border_width: HAIRLINE,
            border_color: ring,
        },
    }
}

/// A colour of the board materials as the new-project preview draws them.
pub const BOARD_SILK: Color = Color::from_rgb(0.91, 0.91, 0.91);
/// Solder mask green.
pub const BOARD_MASK: Color = Color::from_rgb(0.18, 0.48, 0.26);
/// Copper.
pub const BOARD_COPPER: Color = Color::from_rgb(0.79, 0.54, 0.23);
/// Dielectric core.
pub const BOARD_DIELECTRIC: Color = Color::from_rgb(0.36, 0.35, 0.27);

/// Inks of the printed page of the board-output dialog (white paper in
/// both themes): the outline, the holes and the title-block stub.
pub const PRINT_OUTLINE_INK: Color = Color::from_rgb8(0x99, 0x99, 0x99);
/// The drill holes' ink on the printed page.
pub const PRINT_HOLE_INK: Color = Color::from_rgb8(0x55, 0x55, 0x55);
/// The title-block stub's ink on the printed page.
pub const PRINT_TITLE_INK: Color = Color::from_rgb8(0xBB, 0xBB, 0xBB);

/// The custom net colour a fresh picker opens on.
pub const NET_COLOR_SEED: Color = Color::from_rgb(0.40, 0.40, 0.93);

/// An opaque colour from 8-bit channels.
pub fn rgb8(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

/// The iced theme of a Graphite look, seeded with its palette.
pub fn graphite_theme(id: ThemeId) -> Theme {
    use iced::theme::palette::Seed;
    match id {
        ThemeId::GraphiteLight => Theme::custom(
            "Graphite Light".to_string(),
            Seed {
                background: rgb8(0xF6, 0xF5, 0xF1),
                text: rgb8(0x15, 0x17, 0x1A),
                primary: rgb8(0xC2, 0x55, 0x2D),
                success: rgb8(0x24, 0x61, 0x3A),
                danger: rgb8(0xA8, 0x30, 0x1F),
                warning: rgb8(0x8A, 0x5A, 0x10),
            },
        ),
        ThemeId::GraphiteDark => Theme::custom(
            "Graphite Dark".to_string(),
            Seed {
                background: rgb8(0x11, 0x12, 0x14),
                text: rgb8(0xEC, 0xEA, 0xE5),
                primary: rgb8(0xC2, 0x55, 0x2D),
                success: rgb8(0x7F, 0xD1, 0xA0),
                danger: rgb8(0xF2, 0xA0, 0x93),
                warning: rgb8(0xE8, 0xC9, 0x7A),
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An outline carries its width and radius; a ring paints no fill.
    #[test]
    fn the_outline_carries_its_edge() {
        let s = outlined(None, Color::BLACK, 2.0, 4.0)(&Theme::Dark);
        assert_eq!(s.background, None);
        assert_eq!(s.border.width, 2.0);
        assert_eq!(s.border.radius, 4.0_f32.into());
        let s = lifted_ink(Color::WHITE, Color::BLACK, Color::BLACK, 3.0, Shadow::default())(
            &Theme::Dark,
        );
        assert_eq!(s.text_color, Some(Color::BLACK));
        assert_eq!(s.border.width, HAIRLINE);
    }

    /// A washed button is bare but for its ground and ink; a flagged input
    /// recolours only its edge.
    #[test]
    fn the_button_and_input_faces_change_only_what_they_name() {
        let b = washed_look(Some(Color::WHITE), Color::BLACK);
        assert_eq!(b.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(b.text_color, Color::BLACK);
        assert_eq!(b.border, Border::default());
        assert!(washed(None, Color::BLACK)(&Theme::Dark, button::Status::Active)
            .background
            .is_none());
        let plain = flagged_input(None)(&Theme::Dark, text_input::Status::Active);
        let red = flagged_input(Some(Color::from_rgb(1.0, 0.0, 0.0)))(
            &Theme::Dark,
            text_input::Status::Active,
        );
        assert_eq!(red.border.color, Color::from_rgb(1.0, 0.0, 0.0));
        assert_eq!(red.border.width, plain.border.width);
    }

    /// The set button fills when primary and otherwise lights on hover; the
    /// thumbnail rings only the chosen one.
    #[test]
    fn the_picker_buttons_light_by_state() {
        let set = set_button(None, Color::WHITE, Color::BLACK);
        assert!(set(&Theme::Dark, button::Status::Active).background.is_none());
        assert!(set(&Theme::Dark, button::Status::Hovered).background.is_some());
        let primary = set_button(Some(Color::WHITE), Color::BLACK, Color::BLACK);
        assert_eq!(primary(&Theme::Dark, button::Status::Active).border.width, 0.0);
        let thumb = thumb_button(true, Color::WHITE, Color::BLACK, Color::BLACK);
        assert_eq!(thumb(&Theme::Dark, button::Status::Active).border.width, 1.5);
        let off = thumb_button(false, Color::WHITE, Color::BLACK, Color::BLACK);
        assert_eq!(off(&Theme::Dark, button::Status::Active).border.width, 0.0);
    }

    /// The view insets are the values the views drew by hand.
    #[test]
    fn the_view_insets_keep_their_values() {
        assert_eq!(profile_form_pad(), Padding::from([8.0, 14.0]));
        assert_eq!(path_field_pad(), Padding::from([6.0, 8.0]));
        assert_eq!(sync_badge_pad().left, SP.m * 0.75);
        assert_eq!(sync_badge_pad().top, 0.0);
        assert_eq!(key_cap_span_pad(10.0), Padding::from([1.0, 2.5]));
        assert_eq!(LINE_GAP, SP.xs / 2.0);
    }

    /// Each Graphite look keeps its own name, and the colour helper is
    /// opaque.
    #[test]
    fn the_graphite_themes_keep_their_names() {
        assert_eq!(
            graphite_theme(ThemeId::GraphiteLight).to_string(),
            "Graphite Light"
        );
        assert_eq!(
            graphite_theme(ThemeId::GraphiteDark).to_string(),
            "Graphite Dark"
        );
        assert_eq!(rgb8(0xFF, 0, 0).a, 1.0);
    }
}

//! Faces of the library editors' own chrome: the layer toggle pills, the
//! washed and outlined buttons of the footprint and symbol editors, the
//! rows that tint under the pointer, and the text field that turns red when
//! its value is bad. Each is a plain style built from colours the caller
//! reads from the theme tokens, so an editor names the face instead of
//! writing the style out.

use iced::widget::{button, container, text, text_input};
use iced::{Background, Border, Color, Padding, Theme};
use signex_types::theme::ThemeTokens;
use signex_widgets::theme_ext;

use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, Radii, Spacing};

/// Vertical inset of a one-line note in a side panel.
pub const NOTE_PAD_Y: f32 = 6.0;

/// Padding of a one-line note in a side panel: [`NOTE_PAD_Y`] above and
/// below, the medium step at the sides.
pub fn note_pad() -> Padding {
    super::inset::xy(Spacing::DEFAULT.m, NOTE_PAD_Y)
}

/// White at `alpha`, the veil under a toggle or a wash button.
fn white(alpha: f32) -> Color {
    Color {
        a: alpha,
        ..Color::WHITE
    }
}

/// A layer toggle pill: a faint wash, and a hairline rim in the layer's
/// `swatch` colour while the layer is `on`, in a half-strength `edge`
/// otherwise.
pub fn layer_pill(
    on: bool,
    swatch: Color,
    edge: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| button::Style {
        background: Some(Background::Color(white(if on { 0.05 } else { 0.01 }))),
        border: Border {
            width: 1.0,
            radius: radius.into(),
            color: if on { swatch } else { Color { a: 0.5, ..edge } },
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A button on a white wash of `alpha` inside a 1 px `edge` at `radius`.
pub fn wash_button(
    alpha: f32,
    edge: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| button::Style {
        background: Some(Background::Color(white(alpha))),
        border: Border {
            width: 1.0,
            radius: radius.into(),
            color: edge,
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// An outlined destructive button: bare at rest, the hover or pressed
/// overlay under the pointer, its text and rim in `danger` (`disabled`
/// while inert), at the button radius.
pub fn outline_danger(
    danger: Color,
    disabled: Color,
    hover: Color,
    pressed: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let ink = if status == button::Status::Disabled {
            disabled
        } else {
            danger
        };
        button::Style {
            background: match status {
                button::Status::Hovered => Some(Background::Color(hover)),
                button::Status::Pressed => Some(Background::Color(pressed)),
                _ => None,
            },
            text_color: ink,
            border: Border {
                width: HAIRLINE,
                radius: Radii::GRAPHITE.button.into(),
                color: ink,
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A flat row button: `background(status)` behind it, its text in `ink`,
/// no edge.
pub fn row_face(
    background: impl Fn(button::Status) -> Option<Background> + 'static,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: background(status),
        text_color: ink,
        border: Border::default(),
        ..button::Style::default()
    }
}

/// A container style that only paints `background` (`None` paints nothing).
pub fn fill_background(
    background: Option<Background>,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background,
        ..container::Style::default()
    }
}

/// A bare button that takes `hover` while the pointer is over it, rounded
/// at `radius` (a pill that opens something).
pub fn hover_round(
    hover: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered).then_some(Background::Color(hover)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A bare button that takes `hover` while the pointer is over it and keeps
/// its text in `ink`.
pub fn hover_ink(
    hover: Color,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered).then_some(Background::Color(hover)),
        text_color: ink,
        ..button::Style::default()
    }
}

/// A row button that washes `ink` at 8 % under the pointer and at 16 %
/// while it is `active` (the draw layer), its text in `label_ink`, rounded
/// at `radius`.
pub fn wash_row(
    active: bool,
    ink: Color,
    label_ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: match (active, status) {
            (true, _) => Some(Background::Color(Color { a: 0.16, ..ink })),
            (false, button::Status::Hovered) => Some(Background::Color(Color { a: 0.08, ..ink })),
            _ => None,
        },
        text_color: label_ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// An action button of a side panel: a wash of `ink` (10 % hovered, 3 %
/// at rest) inside a 20 % rim of it, at `radius`.
pub fn ink_wash_frame(
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: Some(Background::Color(Color {
            a: if status == button::Status::Hovered {
                0.10
            } else {
                0.03
            },
            ..ink
        })),
        text_color: ink,
        border: Border {
            width: 1.0,
            color: Color { a: 0.2, ..ink },
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A ghost button: bare at rest, `hover` while hovered or pressed, its
/// text in `ink` inside a hairline `line` at `radius`.
pub fn outline_ghost(
    hover: Color,
    ink: Color,
    line: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        text_color: ink,
        border: Border {
            width: HAIRLINE,
            radius: radius.into(),
            color: line,
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// One cell of a segmented switch: `raised` while `active`, `hover` while
/// the pointer is over another cell, the text in `ink` (`dim` when not
/// active), rounded at `radius`.
pub fn segment_cell(
    active: bool,
    raised: Color,
    hover: Color,
    ink: Color,
    dim: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: if active {
            Some(Background::Color(raised))
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(hover))
        } else {
            None
        },
        text_color: if active { ink } else { dim },
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A floating link: `rest` at rest, `hover` or `pressed` under the pointer,
/// its text in `ink` inside a hairline `rim` at `radius`.
pub fn rimmed_link(
    rest: Color,
    hover: Color,
    pressed: Color,
    ink: Color,
    rim: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let fill = match status {
            button::Status::Hovered => hover,
            button::Status::Pressed => pressed,
            _ => rest,
        };
        button::Style {
            background: Some(Background::Color(fill)),
            text_color: ink,
            border: Border {
                radius: radius.into(),
                width: 1.0,
                color: rim,
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A round dot whose fill is `pick(theme)`, read at draw time, at the
/// pill radius.
pub fn pill_fill_by(
    pick: impl Fn(&Theme) -> Color + 'static,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| container::Style {
        background: Some(Background::Color(pick(theme))),
        border: Border {
            radius: Radii::GRAPHITE.pill.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Text inked in `pick(theme)`, read at draw time.
pub fn text_ink_by(
    pick: impl Fn(&Theme) -> Color + 'static,
) -> impl Fn(&Theme) -> text::Style + 'static {
    move |theme: &Theme| text::Style {
        color: Some(pick(theme)),
        selection: None,
    }
}

/// A form field whose rim and text turn the error colour when `bad`.
pub fn checked_field(
    tokens: &ThemeTokens,
    bad: bool,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    let r = resolve(tokens);
    let (field, line_strong, placeholder) = (r.field, r.line_strong, r.ink4);
    let accent = theme_ext::accent(tokens);
    let line = theme_ext::border_color(tokens);
    let error = theme_ext::error_color(tokens);
    let ink = theme_ext::text_primary(tokens);
    move |_: &Theme, status: text_input::Status| {
        let border = match status {
            _ if bad => error,
            text_input::Status::Focused { .. } => accent,
            text_input::Status::Hovered => line_strong,
            _ => line,
        };
        text_input::Style {
            background: field.into(),
            border: Border {
                width: 1.0,
                radius: Radii::GRAPHITE.control.into(),
                color: border,
                ..Border::default()
            },
            placeholder,
            value: if bad { error } else { ink },
            selection: Color { a: 0.4, ..accent },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDGE: Color = Color::from_rgb(0.2, 0.4, 0.6);
    const INK: Color = Color::from_rgb(0.9, 0.8, 0.7);

    fn face(
        f: impl Fn(&Theme, button::Status) -> button::Style,
        status: button::Status,
    ) -> button::Style {
        f(&Theme::Dark, status)
    }

    /// A pill is rimmed in its swatch while on, in half its edge otherwise.
    #[test]
    fn a_layer_pill_rims_in_the_swatch_only_while_on() {
        let on = face(layer_pill(true, INK, EDGE, 2.0), button::Status::Active);
        let off = face(layer_pill(false, INK, EDGE, 2.0), button::Status::Active);
        assert_eq!(on.border.color, INK);
        assert_eq!(off.border.color, Color { a: 0.5, ..EDGE });
        assert_eq!(on.background, Some(Background::Color(white(0.05))));
        assert_eq!(off.background, Some(Background::Color(white(0.01))));
    }

    /// A wash button is the white veil in a 1 px edge.
    #[test]
    fn a_wash_button_is_a_veil_in_an_edge() {
        let s = face(wash_button(0.02, EDGE, 3.0), button::Status::Active);
        assert_eq!(s.background, Some(Background::Color(white(0.02))));
        assert_eq!(s.border.color, EDGE);
        assert_eq!(s.border.width, 1.0);
    }

    /// The danger outline greys when inert and lights under the pointer.
    #[test]
    fn the_danger_outline_greys_when_inert() {
        let f = outline_danger(INK, EDGE, Color::WHITE, Color::BLACK);
        assert_eq!(face(&f, button::Status::Disabled).text_color, EDGE);
        assert_eq!(face(&f, button::Status::Active).text_color, INK);
        assert_eq!(
            face(&f, button::Status::Hovered).background,
            Some(Background::Color(Color::WHITE))
        );
        assert_eq!(
            face(&f, button::Status::Pressed).background,
            Some(Background::Color(Color::BLACK))
        );
    }

    /// A row face asks its callback for the fill and keeps no edge.
    #[test]
    fn a_row_face_takes_its_fill_from_the_callback() {
        let f = row_face(
            |s| (s == button::Status::Hovered).then_some(Background::Color(EDGE)),
            INK,
        );
        assert_eq!(
            face(&f, button::Status::Hovered).background,
            Some(Background::Color(EDGE))
        );
        assert_eq!(face(&f, button::Status::Active).background, None);
        assert_eq!(face(&f, button::Status::Active).text_color, INK);
        let bare = fill_background(None)(&Theme::Dark);
        assert_eq!(bare.background, None);
    }

    /// The hover faces show their fill only while hovered.
    #[test]
    fn the_hover_faces_show_only_under_the_pointer() {
        let round = hover_round(EDGE, 4.0);
        assert!(face(&round, button::Status::Active).background.is_none());
        assert!(face(&round, button::Status::Hovered).background.is_some());
        let ink = hover_ink(EDGE, INK);
        assert!(face(&ink, button::Status::Pressed).background.is_none());
        assert_eq!(face(&ink, button::Status::Hovered).text_color, INK);
    }

    /// The wash row is 16 % while active and 8 % when hovered.
    #[test]
    fn the_wash_row_is_stronger_while_active() {
        let on = face(wash_row(true, INK, EDGE, 2.0), button::Status::Active);
        assert_eq!(
            on.background,
            Some(Background::Color(Color { a: 0.16, ..INK }))
        );
        let hovered = face(wash_row(false, INK, EDGE, 2.0), button::Status::Hovered);
        assert_eq!(
            hovered.background,
            Some(Background::Color(Color { a: 0.08, ..INK }))
        );
        assert!(
            face(wash_row(false, INK, EDGE, 2.0), button::Status::Active)
                .background
                .is_none()
        );
    }

    /// The action button washes stronger when hovered and rims at 20 %.
    #[test]
    fn the_action_button_washes_stronger_when_hovered() {
        let f = ink_wash_frame(INK, 3.0);
        assert_eq!(
            face(&f, button::Status::Hovered).background,
            Some(Background::Color(Color { a: 0.10, ..INK }))
        );
        let rest = face(&f, button::Status::Active);
        assert_eq!(
            rest.background,
            Some(Background::Color(Color { a: 0.03, ..INK }))
        );
        assert_eq!(rest.border.color, Color { a: 0.2, ..INK });
    }

    /// The ghost lights on hover and press and is rimmed at rest.
    #[test]
    fn the_ghost_lights_on_hover_and_press() {
        let f = outline_ghost(EDGE, INK, Color::BLACK, 7.0);
        assert!(face(&f, button::Status::Active).background.is_none());
        assert!(face(&f, button::Status::Pressed).background.is_some());
        assert_eq!(face(&f, button::Status::Active).border.color, Color::BLACK);
    }

    /// The active segment is raised and inked; the others dim.
    #[test]
    fn the_active_segment_is_raised() {
        let on = face(
            segment_cell(true, EDGE, Color::WHITE, INK, Color::BLACK, 6.0),
            button::Status::Active,
        );
        assert_eq!(on.background, Some(Background::Color(EDGE)));
        assert_eq!(on.text_color, INK);
        let off = face(
            segment_cell(false, EDGE, Color::WHITE, INK, Color::BLACK, 6.0),
            button::Status::Hovered,
        );
        assert_eq!(off.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(off.text_color, Color::BLACK);
    }

    /// The link takes the hover and pressed fills and keeps its rim.
    #[test]
    fn the_link_takes_hover_and_pressed_fills() {
        let f = rimmed_link(EDGE, Color::WHITE, Color::BLACK, INK, INK, 2.0);
        assert_eq!(
            face(&f, button::Status::Active).background,
            Some(Background::Color(EDGE))
        );
        assert_eq!(
            face(&f, button::Status::Hovered).background,
            Some(Background::Color(Color::WHITE))
        );
        assert_eq!(
            face(&f, button::Status::Pressed).background,
            Some(Background::Color(Color::BLACK))
        );
        assert_eq!(face(&f, button::Status::Active).border.color, INK);
    }

    /// The by-theme faces read their colour from the theme at draw time.
    #[test]
    fn the_by_theme_faces_read_the_theme() {
        let dot = pill_fill_by(|_| INK)(&Theme::Dark);
        assert_eq!(dot.background, Some(Background::Color(INK)));
        assert_eq!(
            dot.border.radius,
            iced::border::Radius::from(Radii::GRAPHITE.pill)
        );
        assert_eq!(text_ink_by(|_| EDGE)(&Theme::Dark).color, Some(EDGE));
    }

    /// A bad value takes the error colour, a good one the ink.
    #[test]
    fn a_bad_field_takes_the_error_colour() {
        use signex_types::theme::{ThemeId, theme_tokens};
        let t = theme_tokens(ThemeId::GraphiteDark);
        let status = text_input::Status::Active;
        let bad = checked_field(&t, true)(&Theme::Dark, status);
        let good = checked_field(&t, false)(&Theme::Dark, status);
        assert_eq!(bad.value, theme_ext::error_color(&t));
        assert_eq!(good.value, theme_ext::text_primary(&t));
        assert_ne!(bad.border.color, good.border.color);
    }

    /// The note pad is six above and below, the medium step at the sides.
    #[test]
    fn the_note_pad_is_six_by_the_medium_step() {
        let p = note_pad();
        assert_eq!((p.top, p.bottom), (NOTE_PAD_Y, NOTE_PAD_Y));
        assert_eq!((p.left, p.right), (Spacing::DEFAULT.m, Spacing::DEFAULT.m));
    }
}

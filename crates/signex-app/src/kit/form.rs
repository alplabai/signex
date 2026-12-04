//! Looks of the Properties form controls that read the Graphite form look
//! from the theme at draw time (`FormLook`), as the selection and symbol
//! editor forms do: the count pill, a segmented cell, a ghost button and a
//! text input that may show `<mixed>`.
//!
//! Each is a style to pass to `.style(..)`, so a form names what a control
//! is instead of building the style by hand.

use iced::widget::{button, checkbox, container, text, text_input};
use iced::{Background, Border, Color, Theme};

use crate::panels::form_look::FormLook;
use crate::panels::graphite::PROPERTY_FIELD_RADIUS;

/// The read-only pill of a count: the sunken fill, `ink3` text, the field
/// radius.
pub fn sunken_pill(theme: &Theme) -> container::Style {
    let l = FormLook::of(theme);
    container::Style {
        background: Some(Background::Color(l.sunken)),
        text_color: Some(l.ink3),
        border: Border {
            radius: PROPERTY_FIELD_RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A cell of a segmented control: `cell` draws it for `(theme, active,
/// hovered)` and only a plain hover on an inactive cell lights it. A cell
/// that is not `enabled` greys its text.
pub fn segment_cell(
    active: bool,
    enabled: bool,
    cell: fn(&Theme, bool, bool) -> button::Style,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered);
        let mut style = cell(theme, active, hovered && !active);
        if !enabled {
            style.text_color = FormLook::of(theme).ink4;
        }
        style
    }
}

/// A form button in the `base` look, its text greyed when not `enabled`.
pub fn greyable_button(
    enabled: bool,
    base: fn(&Theme, button::Status) -> button::Style,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, status: button::Status| {
        let mut style = base(theme, status);
        if !enabled {
            style.text_color = FormLook::of(theme).ink4;
        }
        style
    }
}

/// A form text input in the `base` look; a mixed field's placeholder takes
/// the muted `ink3`.
pub fn mixed_input(
    mixed: bool,
    base: fn(&Theme, text_input::Status) -> text_input::Style,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |theme: &Theme, status: text_input::Status| {
        let mut style = base(theme, status);
        if mixed {
            style.placeholder = FormLook::of(theme).ink3;
        }
        style
    }
}

/// The ink of a constraint row: the palette's danger colour when `danger`,
/// else its text colour.
pub fn palette_text(danger: bool) -> impl Fn(&Theme) -> text::Style + 'static {
    move |theme: &Theme| text::Style {
        color: Some(if danger {
            theme.palette().danger.base.color
        } else {
            theme.palette().background.base.text
        }),
        selection: None,
    }
}

/// A form checkbox in the `base` look with its label in `ink`.
pub fn checkbox_ink(
    ink: Color,
    base: fn(&Theme, checkbox::Status) -> checkbox::Style,
) -> impl Fn(&Theme, checkbox::Status) -> checkbox::Style + 'static {
    move |theme: &Theme, status: checkbox::Status| {
        let mut style = base(theme, status);
        style.text_color = Some(ink);
        style
    }
}

/// A form text input in the `base` look whose edge takes `refusal` while
/// the text is refused.
pub fn refused_input(
    refusal: Option<Color>,
    base: fn(&Theme, text_input::Status) -> text_input::Style,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |theme: &Theme, status: text_input::Status| {
        let mut style = base(theme, status);
        if let Some(edge) = refusal {
            style.border.color = edge;
        }
        style
    }
}

/// A form button in the `base` look with its text in `ink(theme)`; `quiet`
/// drops the outline but keeps the corner.
pub fn inked_button(
    quiet: bool,
    ink: fn(&Theme) -> Color,
    base: fn(&Theme, button::Status) -> button::Style,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, status: button::Status| {
        let mut style = base(theme, status);
        if quiet {
            style.border = Border {
                radius: style.border.radius,
                ..Border::default()
            };
        }
        style.text_color = ink(theme);
        style
    }
}

#[cfg(test)]
mod footprint_properties_tests {
    use super::*;

    fn outlined(_: &Theme, _: button::Status) -> button::Style {
        button::Style {
            border: Border {
                width: 1.0,
                radius: 4.0.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }

    fn field(_: &Theme, _: text_input::Status) -> text_input::Style {
        text_input::Style {
            background: Background::Color(Color::BLACK),
            border: Border::default(),
            placeholder: Color::BLACK,
            value: Color::BLACK,
            selection: Color::BLACK,
        }
    }

    /// Quiet drops the outline but keeps the corner; the ink always lands.
    #[test]
    fn a_quiet_button_keeps_its_corner_only() {
        let theme = Theme::Dark;
        let loud = inked_button(false, |_| Color::WHITE, outlined)(&theme, button::Status::Active);
        let quiet = inked_button(true, |_| Color::WHITE, outlined)(&theme, button::Status::Active);
        assert_eq!(loud.border.width, 1.0);
        assert_eq!(quiet.border.width, 0.0);
        assert_eq!(quiet.border.radius, loud.border.radius);
        assert_eq!(quiet.text_color, Color::WHITE);
    }

    /// A refusal recolours the edge; none leaves the base look.
    #[test]
    fn a_refused_input_takes_the_edge() {
        let theme = Theme::Dark;
        let red = Color::from_rgb(1.0, 0.0, 0.0);
        let st = text_input::Status::Active;
        assert_eq!(refused_input(Some(red), field)(&theme, st).border.color, red);
        assert_eq!(
            refused_input(None, field)(&theme, st).border.color,
            Border::default().color
        );
    }

    /// The danger ink differs from the plain text ink.
    #[test]
    fn a_danger_row_is_inked_apart() {
        let theme = Theme::Dark;
        assert_ne!(
            palette_text(true)(&theme).color,
            palette_text(false)(&theme).color
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Color;

    fn flat(_: &Theme, active: bool, hovered: bool) -> button::Style {
        button::Style {
            text_color: if active || hovered {
                Color::WHITE
            } else {
                Color::BLACK
            },
            ..button::Style::default()
        }
    }

    fn plain(_: &Theme, _: button::Status) -> button::Style {
        button::Style {
            text_color: Color::WHITE,
            ..button::Style::default()
        }
    }

    fn input(_: &Theme, _: text_input::Status) -> text_input::Style {
        text_input::Style {
            background: Background::Color(Color::BLACK),
            border: Border::default(),
            placeholder: Color::BLACK,
            value: Color::BLACK,
            selection: Color::BLACK,
        }
    }

    /// The pill is the sunken fill with `ink3` text and the field radius.
    #[test]
    fn the_pill_is_sunken_with_the_field_radius() {
        let theme = Theme::Dark;
        let l = FormLook::of(&theme);
        let s = sunken_pill(&theme);
        assert_eq!(s.background, Some(Background::Color(l.sunken)));
        assert_eq!(s.text_color, Some(l.ink3));
        assert_eq!(s.border.radius, PROPERTY_FIELD_RADIUS.into());
    }

    /// A hover lights only an inactive cell; a disabled cell greys its text.
    #[test]
    fn a_segment_cell_lights_on_hover_and_greys_when_disabled() {
        let theme = Theme::Dark;
        let on = segment_cell(true, true, flat);
        assert_eq!(on(&theme, button::Status::Hovered).text_color, Color::WHITE);
        let off = segment_cell(false, true, flat);
        assert_eq!(off(&theme, button::Status::Active).text_color, Color::BLACK);
        assert_eq!(
            off(&theme, button::Status::Hovered).text_color,
            Color::WHITE
        );
        let grey = segment_cell(false, false, flat);
        assert_eq!(
            grey(&theme, button::Status::Hovered).text_color,
            FormLook::of(&theme).ink4
        );
    }

    /// A button keeps its base look while enabled and greys its text when not.
    #[test]
    fn a_greyable_button_greys_only_when_disabled() {
        let theme = Theme::Dark;
        let live = greyable_button(true, plain);
        assert_eq!(
            live(&theme, button::Status::Active).text_color,
            Color::WHITE
        );
        let dead = greyable_button(false, plain);
        assert_eq!(
            dead(&theme, button::Status::Active).text_color,
            FormLook::of(&theme).ink4
        );
    }

    /// Only a mixed field changes its placeholder.
    #[test]
    fn a_mixed_input_mutes_its_placeholder() {
        let theme = Theme::Dark;
        let status = text_input::Status::Active;
        assert_eq!(
            mixed_input(false, input)(&theme, status).placeholder,
            Color::BLACK
        );
        assert_eq!(
            mixed_input(true, input)(&theme, status).placeholder,
            FormLook::of(&theme).ink3
        );
    }
}

//! Looks of the Properties form controls that read the Graphite form look
//! from the theme at draw time (`FormLook`), as the selection and symbol
//! editor forms do: the count pill, a segmented cell, a ghost button and a
//! text input that may show `<mixed>`.
//!
//! Each is a style to pass to `.style(..)`, so a form names what a control
//! is instead of building the style by hand.

use iced::widget::{button, container, text_input};
use iced::{Background, Border, Theme};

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

//! Faces of the Annotations panel: a band with one edge, a selectable row,
//! the reference chip, the raised action box, a glyph in one ink and the
//! frameless search input. Colours come in resolved from the theme tokens.

use iced::widget::{button, container, svg, text_input};
use iced::{Background, Border, Color, Shadow, Theme};

/// `fill` with `border` and nothing else (a file header, a kind box).
pub fn band(fill: Color, border: Border) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border,
        ..container::Style::default()
    }
}

/// A svg glyph drawn in `ink`.
pub fn glyph_ink(ink: Color) -> impl Fn(&Theme, svg::Status) -> svg::Style + 'static {
    move |_: &Theme, _| svg::Style {
        color: Some(ink),
        ..svg::Style::default()
    }
}

/// A list row that is a button: `selected` while `expanded`, `hover` while
/// hovered or pressed, bare otherwise; `border` is its rule.
pub fn selectable_row(
    expanded: bool,
    selected: Color,
    hover: Color,
    ink: Color,
    border: Border,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let fill = match status {
            _ if expanded => Some(selected),
            button::Status::Hovered | button::Status::Pressed => Some(hover),
            _ => None,
        };
        button::Style {
            background: fill.map(Background::Color),
            text_color: ink,
            border,
            ..button::Style::default()
        }
    }
}

/// A list row that only lights on hover or press.
pub fn hover_row(
    hover: Color,
    ink: Color,
    border: Border,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        text_color: ink,
        border,
        ..button::Style::default()
    }
}

/// A row button that takes `hover` on hover or press and keeps the button's
/// own ink and no edge.
pub fn hover_fill(hover: Color) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        border: Border::default(),
        ..button::Style::default()
    }
}

/// The colours of a reference chip.
#[derive(Debug, Clone, Copy)]
pub struct RefChipLook {
    /// Fill, or none.
    pub fill: Option<Color>,
    /// Text at rest.
    pub ink: Color,
    /// Edge at rest.
    pub line: Color,
    /// Edge while hovered.
    pub accent: Color,
    /// Text while hovered.
    pub accent_text: Color,
    /// A reference the design lost: it does not light.
    pub gone: bool,
    /// Corner radius.
    pub radius: f32,
}

/// A reference chip: a 1 px edge that takes the accent on hover.
pub fn ref_chip(
    look: RefChipLook,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let hovered =
            !look.gone && matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: look.fill.map(Background::Color),
            text_color: if hovered { look.accent_text } else { look.ink },
            border: Border {
                color: if hovered { look.accent } else { look.line },
                width: 1.0,
                radius: look.radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// The raised box of row actions: `fill` inside a 1 px `edge` at `radius`,
/// with a soft drop `shadow`.
pub fn raised_box(
    fill: Color,
    edge: Color,
    radius: f32,
    shadow: Shadow,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: edge,
            width: 1.0,
            radius: radius.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// A text input without a frame of its own (the field around it draws it).
pub fn frameless_input(
    placeholder: Color,
    value: Color,
    accent: Color,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |_, _| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder,
        value,
        selection: Color { a: 0.4, ..accent },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An expanded row takes the selected fill whatever the hover; a hovered
    /// one the hover fill; a resting one none.
    #[test]
    fn a_row_is_selected_hovered_or_bare() {
        let (sel, hov) = (Color::WHITE, Color::BLACK);
        let row = |expanded, status| {
            selectable_row(expanded, sel, hov, Color::BLACK, Border::default())(&Theme::Dark, status)
                .background
        };
        assert_eq!(
            row(true, button::Status::Hovered),
            Some(Background::Color(sel))
        );
        assert_eq!(
            row(false, button::Status::Hovered),
            Some(Background::Color(hov))
        );
        assert_eq!(row(false, button::Status::Active), None);
    }

    /// A lost reference does not light on hover; a live one does.
    #[test]
    fn a_lost_reference_does_not_light() {
        let look = |gone| RefChipLook {
            fill: None,
            ink: Color::BLACK,
            line: Color::BLACK,
            accent: Color::WHITE,
            accent_text: Color::WHITE,
            gone,
            radius: 4.0,
        };
        let hovered = |gone| ref_chip(look(gone))(&Theme::Dark, button::Status::Hovered);
        assert_eq!(hovered(false).border.color, Color::WHITE);
        assert_eq!(hovered(true).border.color, Color::BLACK);
        assert_eq!(hovered(false).border.width, 1.0);
    }

    /// The fill-only row lights on hover and press and is bare at rest.
    #[test]
    fn a_fill_row_lights_only_when_hovered_or_pressed() {
        let face = |s| hover_fill(Color::WHITE)(&Theme::Dark, s).background;
        assert_eq!(
            face(button::Status::Pressed),
            Some(Background::Color(Color::WHITE))
        );
        assert_eq!(face(button::Status::Active), None);
    }

    /// The frameless input paints nothing of its own.
    #[test]
    fn the_frameless_input_has_no_frame() {
        let s = frameless_input(Color::BLACK, Color::WHITE, Color::WHITE)(
            &Theme::Dark,
            text_input::Status::Active,
        );
        assert_eq!(s.background, Background::Color(Color::TRANSPARENT));
        assert_eq!(s.border, Border::default());
        assert_eq!(s.selection.a, 0.4);
    }
}

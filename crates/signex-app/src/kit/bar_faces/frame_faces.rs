//! The container and text-input faces of the bars, and the menu bar's
//! frame. Each takes ready colours.

use iced::border::Radius;
use iced::widget::{container, text_input};
use iced::{Background, Border, Color, Shadow, Theme};

use crate::styles::HAIRLINE;

/// `fill` with its top corners rounded by `corner` (no ink, unlike
/// `chrome_faces::dialog_faces::head_row_ground`).
pub fn top_rounded(fill: Color, corner: f32) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: Radius {
                top_left: corner,
                top_right: corner,
                bottom_right: 0.0,
                bottom_left: 0.0,
            },
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A popover: `fill`, `ink` text, a hairline `edge`, `shadow`. At the card
/// radius it is also the floating dock card.
pub fn popover(
    fill: Color,
    ink: Color,
    edge: Color,
    (radius, shadow): (f32, Shadow),
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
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

/// A label with no fill: `ink` text, corners at `radius`.
pub fn label_frame(ink: Color, radius: f32) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: None,
        text_color: Some(ink),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `fill` inside a hairline `edge` at `radius`, with a `shadow`.
pub fn framed_shadow(
    fill: Color,
    edge: Color,
    (radius, shadow): (f32, Shadow),
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: edge,
            width: HAIRLINE,
            radius: radius.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// The inks of a text field.
#[derive(Debug, Clone, Copy)]
pub struct InputInk {
    /// The placeholder.
    pub placeholder: Color,
    /// The typed value.
    pub value: Color,
    /// The selection highlight.
    pub selection: Color,
}

/// A field on `fill` inside a hairline that takes `focus` while focused,
/// else `edge` (unlike `form::outlined_input`, which recolours a base face
/// for an error).
pub fn focus_edged_input(
    fill: Color,
    (edge, focus): (Color, Color),
    radius: f32,
    ink: InputInk,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |_, status| text_input::Style {
        background: Background::Color(fill),
        border: Border {
            width: HAIRLINE,
            color: match status {
                text_input::Status::Focused { .. } => focus,
                _ => edge,
            },
            radius: radius.into(),
            ..Border::default()
        },
        placeholder: ink.placeholder,
        value: ink.value,
        selection: ink.selection,
    }
}

/// The colours and radii of the menu bar's frame.
#[derive(Debug, Clone, Copy)]
pub struct MenuFrame {
    /// The bar's fill.
    pub bar: Color,
    /// A dropdown's fill.
    pub panel: Color,
    /// A dropdown's edge.
    pub edge: Color,
    /// The fill behind the open root.
    pub hover: Color,
    /// A dropdown's shadow.
    pub shadow: Shadow,
    /// A dropdown's radius.
    pub dropdown_radius: f32,
    /// The open root's radius.
    pub item_radius: f32,
}

/// The menu bar's frame: a plain bar, a dropdown with a hairline and a
/// shadow, a rounded highlight behind the open root.
pub fn menu_frame(
    frame: MenuFrame,
) -> impl Fn(&Theme, iced_aw::style::Status) -> iced_aw::style::menu_bar::Style + 'static {
    move |_, _| iced_aw::style::menu_bar::Style {
        bar_background: Background::Color(frame.bar),
        bar_border: Border::default(),
        bar_shadow: Shadow::default(),
        menu_background: Background::Color(frame.panel),
        menu_border: Border {
            width: HAIRLINE,
            radius: frame.dropdown_radius.into(),
            color: frame.edge,
            ..Border::default()
        },
        menu_shadow: frame.shadow,
        path: Background::Color(frame.hover),
        path_border: Border {
            radius: frame.item_radius.into(),
            ..Border::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Color = Color::from_rgb(0.1, 0.2, 0.3);
    const B: Color = Color::from_rgb(0.4, 0.5, 0.6);
    const C: Color = Color::from_rgb(0.7, 0.8, 0.9);

    #[test]
    fn the_container_faces_paint_their_fill() {
        let theme = Theme::Light;
        let band = top_rounded(A, 5.0)(&theme);
        assert_eq!(band.border.radius.top_left, 5.0);
        assert_eq!(band.border.radius.bottom_left, 0.0);
        let pop = popover(A, B, C, (4.0, Shadow::default()))(&theme);
        assert_eq!(pop.text_color, Some(B));
        let label = label_frame(B, 2.0)(&theme);
        assert_eq!((label.background, label.text_color), (None, Some(B)));
        let tile = framed_shadow(A, B, (6.0, Shadow::default()))(&theme);
        assert_eq!(tile.border.color, B);
    }

    #[test]
    fn the_input_faces_follow_the_focus() {
        let theme = Theme::Light;
        let ink = InputInk {
            placeholder: A,
            value: B,
            selection: C,
        };
        let face = focus_edged_input(A, (B, C), 2.0, ink);
        assert_eq!(face(&theme, text_input::Status::Active).border.color, B);
        assert_eq!(
            face(&theme, text_input::Status::Focused { is_hovered: false })
                .border
                .color,
            C
        );
    }

    #[test]
    fn the_menu_frame_holds_its_colours() {
        let frame = MenuFrame {
            bar: A,
            panel: B,
            edge: C,
            hover: A,
            shadow: Shadow::default(),
            dropdown_radius: 10.0,
            item_radius: 6.0,
        };
        let style = menu_frame(frame)(&Theme::Light, iced_aw::style::Status::Active);
        assert_eq!(style.menu_border.color, C);
        assert_eq!(style.path, Background::Color(A));
    }
}

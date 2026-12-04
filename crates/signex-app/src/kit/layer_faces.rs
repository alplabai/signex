//! Faces of the PCB Layers, Layer Stack, Polygons and Length Matching
//! panels that no other kit piece draws: a ringed or outlined button, a
//! palette swatch button, a card under a shadow, a bottom rule, a sized
//! slider, a greyed checkbox and segment cell, and a colour from channels
//! that a panel keeps as data.

use iced::widget::{button, checkbox, container, slider};
use iced::{Background, Border, Color, Shadow, Theme};

use super::form_face::{checkbox_face, segment_face};
use crate::panels::form_look::FormLook;
use crate::styles::{HAIRLINE, Radii};

/// A colour from channels in 0..=1 (a stack material, a shade of one).
pub const fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::from_rgb(r, g, b)
}

/// A round button with no fill and a ring of `width`: `accent` while `open`,
/// `hover` under the pointer, none otherwise (a colour dot).
pub fn ring_button(
    width: f32,
    open: bool,
    accent: Color,
    hover: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let ring = if open {
            accent
        } else if matches!(status, button::Status::Hovered) {
            hover
        } else {
            Color::TRANSPARENT
        };
        button::Style {
            border: Border {
                width,
                color: ring,
                radius: Radii::GRAPHITE.pill.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A small-radius button inside a `line` hairline: `open_fill` while `open`,
/// else the `wash` under the pointer (a menu button).
pub fn toggle_outline(
    open: bool,
    open_fill: Color,
    wash: Color,
    line: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: if open {
                Some(Background::Color(open_fill))
            } else {
                hovered.then_some(Background::Color(wash))
            },
            border: Border {
                width: HAIRLINE,
                color: line,
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A palette cell of `fill` at `radius`: a 2 px `accent` edge while `on`, a
/// 2 px `ring` edge under the pointer, a hairline `ring` otherwise.
pub fn ring_swatch(
    fill: Color,
    on: bool,
    accent: Color,
    ring: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered);
        let (width, edge) = match (on, hovered) {
            (true, _) => (2.0, accent),
            (false, true) => (2.0, ring),
            (false, false) => (HAIRLINE, ring),
        };
        button::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                width,
                color: edge,
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A form button in the `base` look drawn inside a ring of `width` and
/// `ring` at `radius` (a button that has the focus).
pub fn ringed(
    base: fn(&Theme, button::Status) -> button::Style,
    width: f32,
    ring: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, status: button::Status| {
        let mut style = base(theme, status);
        style.border = Border {
            width,
            color: ring,
            radius: radius.into(),
            ..Border::default()
        };
        style
    }
}

/// A card: `fill` inside a hairline `edge` at the card radius, under
/// `shadow`.
pub fn lifted_card(
    fill: Color,
    edge: Color,
    shadow: Shadow,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: Radii::GRAPHITE.card.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// A hairline `color` along the bottom edge only.
pub fn bottom_rule(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        border: Border {
            bottom: iced::border::Side::default().width(HAIRLINE).color(color),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The Graphite slider at `rail` thick and a `handle` wide: the accent
/// fill, or the faint ink when `faint`, on the strong rule.
pub fn sized_slider(
    faint: bool,
    rail: f32,
    handle: f32,
) -> impl Fn(&Theme, slider::Status) -> slider::Style + 'static {
    move |theme: &Theme, _: slider::Status| {
        let look = FormLook::of(theme);
        let ink = if faint { look.ink4 } else { look.accent };
        slider::Style {
            rail: slider::Rail {
                backgrounds: (Background::Color(ink), Background::Color(look.line_strong)),
                width: rail,
                border: Border {
                    radius: (rail / 2.0).into(),
                    ..Border::default()
                },
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle {
                    radius: handle / 2.0,
                },
                background: Background::Color(look.raised),
                border_width: HAIRLINE,
                border_color: ink,
            },
        }
    }
}

/// A form checkbox the view cannot honour yet: the faint ink and the
/// plain line.
pub fn greyed_checkbox(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    let mut style = checkbox_face(theme, status);
    let look = FormLook::of(theme);
    style.text_color = Some(look.ink4);
    style.border.color = look.line;
    style
}

/// A cell of a small segmented switch: `on` chosen, lit under the pointer,
/// the whole cell faded when `greyed`.
pub fn dimmed_segment(
    on: bool,
    greyed: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, status: button::Status| {
        let style = segment_face(theme, on, matches!(status, button::Status::Hovered));
        if greyed {
            crate::styles::dimmed_button(style)
        } else {
            style
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACTIVE: button::Status = button::Status::Active;
    const HOVERED: button::Status = button::Status::Hovered;

    /// The dot ring is the accent open, the hover colour under the pointer
    /// and clear otherwise.
    #[test]
    fn the_dot_ring_follows_open_and_hover() {
        let on = ring_button(2.0, true, Color::WHITE, Color::BLACK)(&Theme::Dark, ACTIVE);
        assert_eq!((on.border.width, on.border.color), (2.0, Color::WHITE));
        let hover = ring_button(2.0, false, Color::WHITE, Color::BLACK)(&Theme::Dark, HOVERED);
        assert_eq!(hover.border.color, Color::BLACK);
        let idle = ring_button(2.0, false, Color::WHITE, Color::BLACK)(&Theme::Dark, ACTIVE);
        assert_eq!(idle.border.color, Color::TRANSPARENT);
        assert!(idle.background.is_none());
    }

    /// The menu button fills open, washes on hover and keeps its hairline.
    #[test]
    fn the_menu_button_fills_open_and_washes_on_hover() {
        let face = |open, status| {
            toggle_outline(open, Color::WHITE, Color::BLACK, Color::BLACK)(&Theme::Dark, status)
        };
        assert_eq!(
            face(true, ACTIVE).background,
            Some(Background::Color(Color::WHITE))
        );
        assert_eq!(
            face(false, HOVERED).background,
            Some(Background::Color(Color::BLACK))
        );
        assert_eq!(face(false, ACTIVE).background, None);
        assert_eq!(face(false, ACTIVE).border.width, HAIRLINE);
    }

    /// A swatch is thick when chosen or hovered and takes the accent only
    /// when chosen.
    #[test]
    fn a_swatch_thickens_when_chosen_or_hovered() {
        let face = |on, status| {
            ring_swatch(Color::WHITE, on, Color::BLACK, Color::WHITE, 3.0)(&Theme::Dark, status)
        };
        assert_eq!(
            (face(true, ACTIVE).border.width, face(true, ACTIVE).border.color),
            (2.0, Color::BLACK)
        );
        assert_eq!(face(false, HOVERED).border.width, 2.0);
        assert_eq!(face(false, ACTIVE).border.width, HAIRLINE);
        assert_eq!(face(false, ACTIVE).border.radius, 3.0.into());
    }

    /// A ringed button keeps the base face's fill and swaps its edge.
    #[test]
    fn a_ringed_button_swaps_only_the_edge() {
        fn base(_: &Theme, _: button::Status) -> button::Style {
            button::Style {
                background: Some(Background::Color(Color::WHITE)),
                ..button::Style::default()
            }
        }
        let s = ringed(base, 2.0, Color::BLACK, 4.0)(&Theme::Dark, ACTIVE);
        assert_eq!(s.background, Some(Background::Color(Color::WHITE)));
        assert_eq!((s.border.width, s.border.color), (2.0, Color::BLACK));
        assert_eq!(s.border.radius, 4.0.into());
    }

    /// The card is its fill in a hairline under the given shadow; the rule
    /// is on the bottom side only.
    #[test]
    fn the_card_and_the_rule_draw_what_they_name() {
        let shadow = Shadow {
            blur_radius: 7.0,
            ..Shadow::default()
        };
        let card = lifted_card(Color::WHITE, Color::BLACK, shadow)(&Theme::Dark);
        assert_eq!(card.shadow, shadow);
        assert_eq!(card.border.width, HAIRLINE);
        assert_eq!(card.border.radius, Radii::GRAPHITE.card.into());
        let rule = bottom_rule(Color::BLACK)(&Theme::Dark);
        assert_eq!(rule.border.width, 0.0);
        assert_eq!(rule.border.bottom.width, HAIRLINE);
        assert_eq!(rule.border.bottom.color, Color::BLACK);
    }

    /// The slider's rail and handle follow the sizes given; a faint one
    /// draws the faint ink on both.
    #[test]
    fn the_slider_follows_its_sizes() {
        let s = sized_slider(false, 4.0, 12.0)(&Theme::Dark, slider::Status::Active);
        assert_eq!(s.rail.width, 4.0);
        assert_eq!(s.rail.border.radius, 2.0.into());
        assert!(matches!(
            s.handle.shape,
            slider::HandleShape::Circle { radius } if radius == 6.0
        ));
        let faint = sized_slider(true, 4.0, 12.0)(&Theme::Dark, slider::Status::Active);
        assert_eq!(
            faint.handle.border_color,
            FormLook::of(&Theme::Dark).ink4
        );
    }

    /// A greyed checkbox reads in the faint ink; a segment fades only when
    /// greyed; `rgb` keeps its channels.
    #[test]
    fn greyed_pieces_fade_and_rgb_keeps_channels() {
        let tick = greyed_checkbox(&Theme::Dark, checkbox::Status::Active { is_checked: false });
        assert_eq!(tick.text_color, Some(FormLook::of(&Theme::Dark).ink4));
        let plain = dimmed_segment(true, false)(&Theme::Dark, ACTIVE);
        let faded = dimmed_segment(true, true)(&Theme::Dark, ACTIVE);
        let want = segment_face(&Theme::Dark, true, false);
        assert_eq!(plain.background, want.background);
        assert_eq!(plain.text_color, want.text_color);
        assert_eq!(
            faded.text_color,
            crate::styles::dimmed_button(want).text_color
        );
        assert_eq!(rgb(0.1, 0.2, 0.3), Color::from_rgb(0.1, 0.2, 0.3));
    }
}

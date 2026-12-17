//! The button faces of the bars. Each takes ready colours; a plain hover row
//! or a row with a selected fill is `note_face::hover_row` /
//! `note_face::selectable_row`, a bare button that only washes under the
//! pointer is `button_faces::washed`.

use iced::widget::{button, container};
use iced::{Background, Border, Color, Shadow, Theme, Vector};

use crate::styles::HAIRLINE;
use crate::styles::tokens::composite_over;

type ButtonFace = dyn Fn(&Theme, button::Status) -> button::Style;

fn lit(status: button::Status) -> bool {
    matches!(status, button::Status::Hovered | button::Status::Pressed)
}

/// A card as a button: `fill`, a hairline of `line` (`strong` under the
/// pointer). A face for a whole card that is pressable, not the small
/// action button `signex_widgets::cards::card_button` lays out.
pub fn card_button(
    fill: Color,
    ink: Color,
    (line, strong): (Color, Color),
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: Some(Background::Color(fill)),
        text_color: ink,
        border: Border {
            width: HAIRLINE,
            color: if lit(status) { strong } else { line },
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A card drawn by `card` as a button: its ground, the `hover` veil over
/// it under the pointer.
pub fn card_hover_button(
    card: impl Fn(&Theme) -> container::Style + 'static,
    hover: Color,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme, status| {
        let base = card(theme);
        button::Style {
            background: if lit(status) {
                Some(Background::Color(composite_over(
                    hover,
                    match base.background {
                        Some(Background::Color(c)) => c,
                        _ => Color::TRANSPARENT,
                    },
                )))
            } else {
                base.background
            },
            text_color: ink,
            border: base.border,
            ..button::Style::default()
        }
    }
}

/// A bordered button: `rest` fill, `over` under the pointer, a hairline of
/// `edge`.
pub fn bordered_swap(
    (rest, over): (Color, Color),
    edge: Color,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: Some(Background::Color(if lit(status) { over } else { rest })),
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

/// A borderless button: `rest` fill, `over` under the pointer.
pub fn flat_swap(
    (rest, over): (Color, Color),
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: Some(Background::Color(if lit(status) { over } else { rest })),
        text_color: ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A link: no fill, `hover` under the pointer, `muted` when greyed.
pub fn ghost_link(
    ink: Color,
    hover: Color,
    muted: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: lit(status).then_some(Background::Color(hover)),
        text_color: if matches!(status, button::Status::Disabled) {
            muted
        } else {
            ink
        },
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The snap toggle: `fill` (none: free) with `hover` under the pointer
/// when it has none.
pub fn snap_pill(
    fill: Option<Color>,
    ink: Color,
    hover: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let fill = fill.map(Background::Color);
    move |_, status| button::Style {
        background: match (status, fill) {
            (button::Status::Hovered, None) => Some(Background::Color(hover)),
            _ => fill,
        },
        text_color: ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// One fill whatever the pointer does.
pub fn solid_face(
    fill: Color,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, _| button::Style {
        background: Some(Background::Color(fill)),
        text_color: ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// `fill` (none: nothing) whatever the pointer does, the text colour left
/// to the button.
pub fn lit_cell(
    fill: Option<Color>,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, _| button::Style {
        background: fill.map(Background::Color),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A segment of a mode switch: `field` while `on`, else `hover` under the
/// pointer, with a soft shadow of `shadow` while on.
pub fn mode_segment(
    on: bool,
    (field, hover, shadow): (Color, Color, Color),
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: if on {
            Some(Background::Color(field))
        } else if status == button::Status::Hovered {
            Some(Background::Color(hover))
        } else {
            None
        },
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        shadow: if on {
            Shadow {
                color: shadow,
                offset: Vector::new(0.0, 1.0),
                blur_radius: 2.0,
            }
        } else {
            Shadow::default()
        },
        ..button::Style::default()
    }
}

/// The tab overflow button: lit while `open` or hovered, a `line` on its
/// left edge.
pub fn overflow_button(
    hover: Color,
    line: Color,
    open: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| button::Style {
        background: (open || lit(status)).then_some(Background::Color(hover)),
        border: Border {
            left: iced::border::Side::default().color(line).width(HAIRLINE),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A menu row whose ink follows the pointer: `hover` under the pointer
/// while `enabled`, its ink from `ink_of(hovered)` (the other menu rows,
/// `panel_faces::overlay_menu_row` and `swatch::sunken_menu_row`, keep one
/// ink).
pub fn hover_inked_menu_row(
    hover: Color,
    enabled: bool,
    radius: f32,
    ink_of: impl Fn(bool) -> Color + 'static,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_, status| {
        let hovered = enabled && lit(status);
        button::Style {
            background: hovered.then_some(Background::Color(hover)),
            text_color: ink_of(hovered),
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// `look` with its corners at `radius`, or nothing but a clear ink while
/// `visible` is false (a button that only reserves room).
pub fn sized_face(
    look: Box<ButtonFace>,
    visible: bool,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        if !visible {
            return button::Style {
                text_color: Color::TRANSPARENT,
                ..button::Style::default()
            };
        }
        let mut face = look(theme, status);
        face.border.radius = radius.into();
        face
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::border::Radius;

    const A: Color = Color::from_rgb(0.1, 0.2, 0.3);
    const B: Color = Color::from_rgb(0.4, 0.5, 0.6);
    const C: Color = Color::from_rgb(0.7, 0.8, 0.9);

    #[test]
    fn the_swap_faces_change_fill_under_the_pointer() {
        let theme = Theme::Light;
        let flat = flat_swap((A, B), C, 2.0);
        assert_eq!(
            flat(&theme, button::Status::Active).background,
            Some(Background::Color(A))
        );
        assert_eq!(
            flat(&theme, button::Status::Hovered).background,
            Some(Background::Color(B))
        );
        let edged = bordered_swap((A, B), C, C, 2.0)(&theme, button::Status::Active);
        assert_eq!((edged.border.width, edged.border.color), (HAIRLINE, C));
        let outline = bordered_swap((A, B), C, C, 2.0);
        assert_eq!(
            outline(&theme, button::Status::Hovered).background,
            Some(Background::Color(B))
        );
        assert_eq!(
            outline(&theme, button::Status::Active).background,
            Some(Background::Color(A))
        );
        let card = card_button(A, B, (B, C), 4.0);
        assert_eq!(card(&theme, button::Status::Hovered).border.color, C);
        assert_eq!(card(&theme, button::Status::Active).border.color, B);
        // One edge for both states: a card that is a button (a theme card).
        let still = card_button(A, B, (C, C), 6.0)(&theme, button::Status::Hovered);
        assert_eq!(still.background, Some(Background::Color(A)));
        assert_eq!(still.text_color, B);
    }

    #[test]
    fn the_fixed_faces_ignore_the_pointer() {
        let theme = Theme::Light;
        let solid = solid_face(A, B, 2.0);
        assert_eq!(
            solid(&theme, button::Status::Hovered).background,
            Some(Background::Color(A))
        );
        assert_eq!(solid(&theme, button::Status::Active).text_color, B);
        let bare = lit_cell(None, 2.0);
        assert_eq!(bare(&theme, button::Status::Hovered).background, None);
        let lit = lit_cell(Some(C), 2.0);
        assert_eq!(
            lit(&theme, button::Status::Active).background,
            Some(Background::Color(C))
        );
    }

    #[test]
    fn a_mode_segment_lifts_only_while_on() {
        let theme = Theme::Light;
        let on = mode_segment(true, (A, B, C), 2.0)(&theme, button::Status::Active);
        assert_eq!(on.background, Some(Background::Color(A)));
        assert_eq!(on.shadow.color, C);
        let off = mode_segment(false, (A, B, C), 2.0);
        assert_eq!(off(&theme, button::Status::Active).background, None);
        assert_eq!(
            off(&theme, button::Status::Hovered).background,
            Some(Background::Color(B))
        );
    }

    #[test]
    fn the_overflow_button_stays_lit_while_open() {
        let theme = Theme::Light;
        let open = overflow_button(A, B, true)(&theme, button::Status::Active);
        assert_eq!(open.background, Some(Background::Color(A)));
        assert_eq!(open.border.left.color, Some(B));
        let shut = overflow_button(A, B, false)(&theme, button::Status::Active);
        assert_eq!(shut.background, None);
    }

    /// The line is one hairline on the left edge, open or shut: the other
    /// sides set nothing and the border itself has no width to inherit.
    #[test]
    fn the_overflow_line_is_a_hairline_on_the_left_only() {
        let theme = Theme::Light;
        let line = iced::border::Side {
            color: Some(B),
            width: Some(HAIRLINE),
        };
        for open in [true, false] {
            for status in [button::Status::Active, button::Status::Hovered] {
                let border = overflow_button(A, B, open)(&theme, status).border;
                assert_eq!(border.left, line);
                assert_eq!(border.left.width, Some(HAIRLINE));
                assert_eq!(border.top, iced::border::Side::default());
                assert_eq!(border.right, iced::border::Side::default());
                assert_eq!(border.bottom, iced::border::Side::default());
                assert_eq!(border.width, 0.0);
            }
        }
    }

    #[test]
    fn a_card_hover_button_veils_its_card_under_the_pointer() {
        let theme = Theme::Light;
        let card = |_: &Theme| container::Style {
            background: Some(Background::Color(A)),
            ..container::Style::default()
        };
        let face = card_hover_button(card, B, C);
        assert_eq!(
            face(&theme, button::Status::Active).background,
            Some(Background::Color(A))
        );
        assert_eq!(
            face(&theme, button::Status::Hovered).background,
            Some(Background::Color(composite_over(B, A)))
        );
    }

    #[test]
    fn the_snap_pill_lights_a_free_toggle_on_hover() {
        let theme = Theme::Light;
        let free = snap_pill(None, A, B, 2.0);
        assert_eq!(free(&theme, button::Status::Active).background, None);
        assert_eq!(
            free(&theme, button::Status::Hovered).background,
            Some(Background::Color(B))
        );
        let on = snap_pill(Some(C), A, B, 2.0);
        assert_eq!(
            on(&theme, button::Status::Hovered).background,
            Some(Background::Color(C))
        );
    }

    #[test]
    fn a_hidden_sized_face_draws_nothing_but_a_clear_ink() {
        let theme = Theme::Light;
        let look: Box<ButtonFace> = Box::new(ghost_link(B, A, C, 1.0));
        let hidden = sized_face(look, false, 9.0)(&theme, button::Status::Hovered);
        assert_eq!(hidden.text_color, Color::TRANSPARENT);
        assert_eq!(hidden.background, None);
        let look: Box<ButtonFace> = Box::new(ghost_link(B, A, C, 1.0));
        let shown = sized_face(look, true, 9.0)(&theme, button::Status::Hovered);
        assert_eq!(shown.border.radius, Radius::from(9.0));
    }

    #[test]
    fn the_menu_row_greys_without_a_message() {
        let theme = Theme::Light;
        let row = hover_inked_menu_row(A, false, 2.0, |hovered| if hovered { B } else { C });
        let face = row(&theme, button::Status::Hovered);
        assert_eq!((face.background, face.text_color), (None, C));
        let row = hover_inked_menu_row(A, true, 2.0, |hovered| if hovered { B } else { C });
        let face = row(&theme, button::Status::Hovered);
        assert_eq!(
            (face.background, face.text_color),
            (Some(Background::Color(A)), B)
        );
    }
}

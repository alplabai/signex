//! The one family of dialog footer buttons (#2397): every role has the
//! same corner radius and border width (the size and padding come from
//! `dialog_kit::button_metrics`). Roles differ only in fill and colour,
//! and every role steps rest, hover, pressed the same way: a stronger fill
//! at each step.

use iced::widget::button;
use iced::{Background, Border, Color, Theme};
use signex_types::theme::ThemeTokens;

use super::DialogButtonKind;
use super::radii::Radii;
use super::ti;
use super::tokens::{self, Overlay};

/// Border width of every dialog button, whether the border shows or not.
pub(super) const BORDER_WIDTH: f32 = 1.0;

/// Black laid over a solid fill (primary, solid danger) on hover and pressed.
const SOLID_STEP: [f32; 2] = [0.08, 0.16];

/// Rest, hover and pressed fill, border colour and label colour of a role.
struct Look {
    fills: [Color; 3],
    border: Color,
    text: Color,
}

/// A solid `fill` with `text` on it, darker on hover and darker still when
/// pressed; the border is the fill, so none shows.
fn solid(fill: Color, text: Color) -> Look {
    let step = |a: f32| tokens::composite_over(Color::from_rgba(0.0, 0.0, 0.0, a), fill);
    Look {
        fills: [fill, step(SOLID_STEP[0]), step(SOLID_STEP[1])],
        border: fill,
        text,
    }
}

fn look(kind: DialogButtonKind, tokens: &ThemeTokens) -> Look {
    let overlays =
        || [Overlay::Faint, Overlay::Hover, Overlay::Pressed].map(|o| tokens::overlay(tokens, o));
    match kind.resolved() {
        // The theme's primary: the ink on Graphite (mockup row 16, Save
        // All), the accent fill on a theme that sets none.
        DialogButtonKind::Primary => {
            let r = tokens::resolve(tokens);
            solid(r.primary, r.primary_ink)
        }
        DialogButtonKind::Accent => {
            let fill = tokens::accent_fill(tokens);
            Look {
                fills: [
                    fill,
                    tokens::accent_fill_hover(tokens),
                    tokens::accent_fill_pressed(tokens),
                ],
                // The border is the fill: none shows.
                border: fill,
                text: tokens::on_accent(tokens),
            }
        }
        // Drawn by `kit::button::danger`: ink text, an error edge.
        DialogButtonKind::Danger => Look {
            fills: overlays(),
            border: tokens::danger(tokens),
            text: ti(tokens.text),
        },
        DialogButtonKind::DangerSolid => {
            let danger = tokens::danger(tokens);
            // White on the light theme's deep red, the dark ink on the dark
            // theme's pale red.
            let text = tokens::keep_readable_on(tokens::resolve(tokens).primary_ink, danger);
            solid(danger, text)
        }
        DialogButtonKind::Ghost => Look {
            fills: [Color::TRANSPARENT, overlays()[1], overlays()[2]],
            border: Color::TRANSPARENT,
            // The accent text, as every mockup draws `.btn.ghost` (mockup
            // row 150, Reset to Defaults…).
            text: tokens::resolve(tokens).accent_text,
        },
        // Mockup `.btn.quiet`: the secondary ink, never the accent.
        DialogButtonKind::Quiet => Look {
            fills: [Color::TRANSPARENT, overlays()[1], overlays()[2]],
            border: Color::TRANSPARENT,
            text: ti(tokens.text_secondary),
        },
        DialogButtonKind::Link => Look {
            fills: [Color::TRANSPARENT, overlays()[1], overlays()[2]],
            border: Color::TRANSPARENT,
            text: tokens::resolve(tokens).accent_text,
        },
        DialogButtonKind::Secondary | DialogButtonKind::Cancel => Look {
            fills: overlays(),
            border: ti(tokens.border),
            text: ti(tokens.text),
        },
    }
}

/// The label colour of an enabled button of `kind`.
pub(super) fn dialog_label_color(kind: DialogButtonKind, tokens: &ThemeTokens) -> Color {
    look(kind, tokens).text
}

/// A button style closure.
pub(super) type ButtonStyle = Box<dyn Fn(&Theme, button::Status) -> button::Style + 'static>;

/// The style of an enabled dialog button of `kind`. Primary, Secondary,
/// Cancel and Danger are the kit's `.btn` looks; the rest are drawn here.
pub(super) fn dialog_button_style(kind: DialogButtonKind, tokens: &ThemeTokens) -> ButtonStyle {
    use crate::kit::button as kit;
    match kind.resolved() {
        DialogButtonKind::Primary => Box::new(kit::primary(tokens)),
        DialogButtonKind::Secondary | DialogButtonKind::Cancel => Box::new(kit::secondary(tokens)),
        DialogButtonKind::Danger => Box::new(kit::danger(tokens)),
        other => Box::new(drawn_style(other, tokens)),
    }
}

fn drawn_style(
    kind: DialogButtonKind,
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let Look {
        fills,
        border,
        text,
    } = look(kind, tokens);
    move |_: &Theme, status: button::Status| {
        let fill = match status {
            button::Status::Hovered => fills[1],
            button::Status::Pressed => fills[2],
            button::Status::Active | button::Status::Disabled => fills[0],
        };
        button::Style {
            background: (fill.a > 0.0).then_some(Background::Color(fill)),
            text_color: text,
            border: dialog_border(border),
            ..button::Style::default()
        }
    }
}

/// The border every dialog button draws, in `color`.
pub(super) fn dialog_border(color: Color) -> Border {
    Border {
        width: BORDER_WIDTH,
        radius: Radii::GRAPHITE.button.into(),
        color,
        ..Border::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::ThemeId;

    const KINDS: [DialogButtonKind; 9] = [
        DialogButtonKind::Primary,
        DialogButtonKind::Secondary,
        DialogButtonKind::Danger,
        DialogButtonKind::DangerSolid,
        DialogButtonKind::Accent,
        DialogButtonKind::Ghost,
        DialogButtonKind::Quiet,
        DialogButtonKind::Link,
        DialogButtonKind::Cancel,
    ];

    /// Mockup row 71: a Link is accent text with no fill and no visible
    /// border at rest; hover gives it the Ghost's fill.
    #[test]
    fn a_link_is_accent_text_without_a_frame() {
        for &id in ThemeId::BUILTINS {
            let tokens = signex_types::theme::theme_tokens(id);
            let rest = style(DialogButtonKind::Link, id, button::Status::Active);
            assert_eq!(fill(&rest), None, "{id:?}");
            assert_eq!(rest.border.color, Color::TRANSPARENT, "{id:?}");
            assert_eq!(
                rest.text_color,
                tokens::resolve(&tokens).accent_text,
                "{id:?}"
            );
            assert_eq!(
                dialog_label_color(DialogButtonKind::Link, &tokens),
                tokens::resolve(&tokens).accent_text,
                "{id:?}"
            );
            let hover = |kind| fill(&style(kind, id, button::Status::Hovered));
            assert_eq!(
                hover(DialogButtonKind::Link),
                hover(DialogButtonKind::Ghost),
                "{id:?}"
            );
        }
    }

    fn style(kind: DialogButtonKind, id: ThemeId, status: button::Status) -> button::Style {
        let tokens = signex_types::theme::theme_tokens(id);
        dialog_button_style(kind, &tokens)(&Theme::Dark, status)
    }

    fn fill(style: &button::Style) -> Option<Color> {
        match style.background {
            Some(Background::Color(c)) => Some(c),
            _ => None,
        }
    }

    /// One family: every role, theme and state has the same border width
    /// and corner radius.
    #[test]
    fn every_role_shares_the_border_width_and_radius() {
        for &id in ThemeId::BUILTINS {
            for kind in KINDS {
                for status in [
                    button::Status::Active,
                    button::Status::Hovered,
                    button::Status::Pressed,
                ] {
                    let border = style(kind, id, status).border;
                    // The kit's primary is a solid fill with no drawn edge.
                    let want = if kind == DialogButtonKind::Primary {
                        0.0
                    } else {
                        BORDER_WIDTH
                    };
                    assert_eq!(border.width, want, "{id:?} {kind:?} {status:?}");
                    assert_eq!(
                        border.radius,
                        iced::border::Radius::from(Radii::GRAPHITE.button),
                        "{id:?} {kind:?} {status:?}"
                    );
                }
            }
        }
    }

    /// Hover and pressed follow one rule for every role: each changes the
    /// fill, and pressed differs from hover.
    #[test]
    fn hover_and_pressed_step_the_fill_for_every_role() {
        for &id in ThemeId::BUILTINS {
            for kind in KINDS {
                let [rest, hover, pressed] = [
                    button::Status::Active,
                    button::Status::Hovered,
                    button::Status::Pressed,
                ]
                .map(|s| fill(&style(kind, id, s)));
                assert!(hover.is_some() && pressed.is_some(), "{id:?} {kind:?}");
                assert_ne!(rest, hover, "{id:?} {kind:?}");
                assert_ne!(hover, pressed, "{id:?} {kind:?}");
            }
        }
    }

    /// Cancel is a Secondary: the field fill and the standard border. Danger
    /// at rest is the field fill, ink label and a faint red edge. Primary is
    /// the theme's primary fill (mockup row 16).
    #[test]
    fn the_roles_differ_only_in_fill_and_colour() {
        for &id in ThemeId::BUILTINS {
            let tokens = signex_types::theme::theme_tokens(id);
            let rest = |kind| style(kind, id, button::Status::Active);

            let cancel = rest(DialogButtonKind::Cancel);
            assert_eq!(cancel, rest(DialogButtonKind::Secondary), "{id:?}");
            let r = tokens::resolve(&tokens);
            assert_eq!(
                fill(&cancel),
                Some(r.field),
                "{id:?}: Cancel is field-filled"
            );
            assert_eq!(cancel.border.color, ti(tokens.border), "{id:?}");

            let danger = rest(DialogButtonKind::Danger);
            let red = tokens::danger(&tokens);
            assert_eq!(fill(&danger), Some(r.field), "{id:?}: no red fill at rest");
            assert_eq!(danger.text_color, ti(tokens.text), "{id:?}");
            assert_eq!(
                (
                    danger.border.color.r,
                    danger.border.color.g,
                    danger.border.color.b
                ),
                (red.r, red.g, red.b),
                "{id:?}"
            );
            assert!(danger.border.color.a < 0.5, "{id:?}: a faint edge");
            let hot = style(DialogButtonKind::Danger, id, button::Status::Hovered);
            assert_eq!(hot.border.color, red, "{id:?}");

            let primary = rest(DialogButtonKind::Primary);
            assert_eq!(fill(&primary), Some(r.primary), "{id:?}");
            assert_eq!(primary.text_color, r.primary_ink, "{id:?}");
            // The kit's primary is a solid fill with no drawn edge.
            assert_eq!(primary.border.width, 0.0, "{id:?}");
        }
    }

    /// Mockup row 16: on Graphite the primary action (Save All) is the ink
    /// fill with the paper label, not the accent; the Accent role keeps the
    /// accent fill beside it.
    #[test]
    fn the_graphite_primary_is_the_ink_not_the_accent() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = signex_types::theme::theme_tokens(id);
            let r = tokens::resolve(&tokens);
            let primary = style(DialogButtonKind::Primary, id, button::Status::Active);
            let accent = style(DialogButtonKind::Accent, id, button::Status::Active);
            assert_eq!(fill(&primary), Some(r.primary), "{id:?}");
            assert_eq!(primary.text_color, r.primary_ink, "{id:?}");
            assert_ne!(fill(&primary), fill(&accent), "{id:?}");
            assert_eq!(fill(&accent), Some(tokens::accent_fill(&tokens)), "{id:?}");
        }
        let light = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let ink = style(
            DialogButtonKind::Primary,
            ThemeId::GraphiteLight,
            button::Status::Active,
        );
        let ink_fill = fill(&ink).expect("a fill");
        assert!(
            tokens::relative_luminance(ink_fill)
                < tokens::relative_luminance(tokens::accent_fill(&light)),
            "the light primary is darker than the accent: {ink_fill:?}"
        );
    }

    /// The solid danger role is the full `error` fill, darker on hover and
    /// darker still when pressed, with a label that reads on the fill: white
    /// on Graphite Light, the dark ink on Graphite Dark. The soft Danger role
    /// is unchanged beside it.
    #[test]
    fn solid_danger_is_the_error_fill_with_a_readable_label() {
        for &id in ThemeId::BUILTINS {
            let tokens = signex_types::theme::theme_tokens(id);
            let red = tokens::danger(&tokens);
            let [rest, hover, pressed] = [
                button::Status::Active,
                button::Status::Hovered,
                button::Status::Pressed,
            ]
            .map(|s| style(DialogButtonKind::DangerSolid, id, s));
            assert_eq!(fill(&rest), Some(red), "{id:?}");
            assert_eq!(rest.border.color, red, "{id:?}");
            let lum = |s: &button::Style| tokens::relative_luminance(fill(s).expect("a fill"));
            assert!(lum(&hover) < lum(&rest), "{id:?}: hover is darker");
            assert!(
                lum(&pressed) < lum(&hover),
                "{id:?}: pressed is darker still"
            );
            assert!(
                tokens::contrast_ratio(rest.text_color, red) >= tokens::UNREADABLE_CONTRAST,
                "{id:?}: the label reads on the fill"
            );
            assert_ne!(
                style(DialogButtonKind::Danger, id, button::Status::Active),
                rest,
                "{id:?}: soft and solid danger differ"
            );
        }
        let light = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        let dark = signex_types::theme::theme_tokens(ThemeId::GraphiteDark);
        assert_eq!(
            dialog_label_color(DialogButtonKind::DangerSolid, &light),
            Color::WHITE
        );
        assert_eq!(
            dialog_label_color(DialogButtonKind::DangerSolid, &dark),
            tokens::resolve(&dark).primary_ink
        );
    }

    /// Mockup row 150: a ghost button (Reset to Defaults…) draws its label
    /// in the accent text with no fill or border at rest, in every theme.
    #[test]
    fn a_ghost_button_draws_the_accent_text() {
        for &id in ThemeId::BUILTINS {
            let tokens = signex_types::theme::theme_tokens(id);
            let accent = tokens::resolve(&tokens).accent_text;
            let rest = style(DialogButtonKind::Ghost, id, button::Status::Active);
            assert_eq!(rest.text_color, accent, "{id:?}");
            assert_eq!(fill(&rest), None, "{id:?}");
            assert_eq!(rest.border.color, Color::TRANSPARENT, "{id:?}");
            assert_eq!(
                dialog_label_color(DialogButtonKind::Ghost, &tokens),
                accent,
                "{id:?}"
            );
        }
        let light = signex_types::theme::theme_tokens(ThemeId::GraphiteLight);
        assert_ne!(
            dialog_label_color(DialogButtonKind::Ghost, &light),
            ti(light.text),
            "the ghost label is not the body text"
        );
    }

    /// Mockup row 130 (#3011): a quiet button (Reload saved version) has no
    /// fill or border at rest and the secondary ink, never the accent, in
    /// both Graphite themes; hover gives it the Ghost's fill.
    #[test]
    fn a_quiet_button_draws_the_secondary_ink_without_a_frame() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = signex_types::theme::theme_tokens(id);
            let rest = style(DialogButtonKind::Quiet, id, button::Status::Active);
            assert_eq!(fill(&rest), None, "{id:?}");
            assert_eq!(rest.border.color, Color::TRANSPARENT, "{id:?}");
            assert_eq!(rest.text_color, ti(tokens.text_secondary), "{id:?}");
            assert_ne!(
                dialog_label_color(DialogButtonKind::Quiet, &tokens),
                tokens::resolve(&tokens).accent_text,
                "{id:?}: not the accent"
            );
            let hover = |kind| fill(&style(kind, id, button::Status::Hovered));
            assert_eq!(
                hover(DialogButtonKind::Quiet),
                hover(DialogButtonKind::Ghost),
                "{id:?}"
            );
        }
    }
}

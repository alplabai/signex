//! Faces of the Library surfaces (panel, pickers, import and edit dialogs):
//! a row that lights, a rule on one edge, a pill that toggles, a joined
//! number field. Each takes resolved colours, so a surface names what it
//! draws instead of building a style by hand.

use iced::border::Side;
use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Padding, Theme};
use signex_types::theme::ThemeTokens;

use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, Radii, Spacing, ti};

const SP: Spacing = Spacing::DEFAULT;

/// The padding of a small text action beside a number field ("Done", the
/// clear cross): 2 px above and below, 6 px at the sides.
pub fn bound_action() -> Padding {
    Padding::from([2.0, 6.0])
}

/// The padding of a confirm dialog's body: 14 px above and below, the
/// dialog inset at the sides.
pub fn confirm_body() -> Padding {
    Padding::from([14.0, SP.xl])
}

fn edge(color: Color) -> Side {
    Side::default().width(HAIRLINE).color(color)
}

/// A hairline on the top edge only.
pub fn top_rule(rule: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        border: Border::default().top(edge(rule)),
        ..container::Style::default()
    }
}

/// A hairline on the left edge only.
pub fn left_rule(rule: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        border: Border::default().left(edge(rule)),
        ..container::Style::default()
    }
}

/// A band of `fill` (none: the card's own) and text in `ink`, with a hairline
/// under it while `below`.
pub fn ruled_band(
    fill: Option<Color>,
    ink: Option<Color>,
    rule: Color,
    below: bool,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| {
        let mut border = Border {
            color: rule,
            ..Border::default()
        };
        if below {
            border.bottom = Side::default().width(HAIRLINE);
        }
        container::Style {
            background: fill.map(Background::Color),
            text_color: ink,
            border,
            ..container::Style::default()
        }
    }
}

/// A row button on the small corner: `selected_fill` while it is the picked
/// one, else `hover` under the pointer (a press too while `press_lights`).
pub fn lit_row(
    selected_fill: Option<Color>,
    hover: Color,
    ink: Color,
    press_lights: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered)
            || (press_lights && matches!(status, button::Status::Pressed));
        button::Style {
            background: selected_fill
                .or(hovered.then_some(hover))
                .map(Background::Color),
            text_color: ink,
            border: Border {
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// The colours of a picker row that carries a hairline under it.
#[derive(Debug, Clone, Copy)]
pub struct RuledRow {
    /// Fill of the picked row.
    pub tint: Color,
    /// Fill under the pointer.
    pub hover: Color,
    /// The hairline under every row.
    pub rule: Color,
    /// The bar on the left of the picked row.
    pub bar: Color,
    /// Width of that bar.
    pub bar_width: f32,
    /// Text.
    pub ink: Color,
}

/// A picker row with a hairline under it: tinted and barred on the left
/// while `selected`, lit by the pointer otherwise.
pub fn ruled_row(
    look: RuledRow,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let background = match (selected, status) {
            (true, _) => Some(Background::Color(look.tint)),
            (false, button::Status::Hovered) => Some(Background::Color(look.hover)),
            _ => None,
        };
        let mut border = Border::default().bottom(edge(look.rule));
        if selected {
            border = border.left(Side::default().width(look.bar_width).color(look.bar));
        }
        button::Style {
            background,
            border,
            text_color: look.ink,
            ..button::Style::default()
        }
    }
}

/// A flat button with only its text ink (a chip's open and remove text).
pub fn flat_ink(ink: Color) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| button::Style {
        background: None,
        text_color: ink,
        ..button::Style::default()
    }
}

/// A button on `hover` while hovered or pressed, in `ink`, at `radius`.
pub fn hover_flat(
    hover: Color,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        text_color: ink,
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A square button that holds `hover` while `on` and while the pointer is
/// over it (one side of a two-way switch).
pub fn lit_when(
    on: bool,
    hover: Color,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: (on || matches!(status, button::Status::Hovered | button::Status::Pressed))
            .then_some(Background::Color(hover)),
        text_color: ink,
        ..button::Style::default()
    }
}

/// A toolbar icon button: `fill` with a hairline `line`, `hover` under the
/// pointer, dimmed while disabled; `ink` is its text.
pub fn tool_face(
    fill: Color,
    hover: Color,
    ink: Color,
    line: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let style = button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered | button::Status::Pressed => hover,
                _ => fill,
            })),
            text_color: ink,
            border: Border {
                width: HAIRLINE,
                color: line,
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        };
        if status == button::Status::Disabled {
            crate::styles::dimmed_button(style)
        } else {
            style
        }
    }
}

/// A pill-shaped choice: filled in `fill` with `on_ink` while `on`, else
/// bare with `off_ink` text inside a hairline `line`.
pub fn choice_pill(
    on: bool,
    fill: Color,
    on_ink: Color,
    off_ink: Color,
    line: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| button::Style {
        background: on.then_some(Background::Color(fill)),
        text_color: if on { on_ink } else { off_ink },
        border: Border {
            width: if on { 0.0 } else { HAIRLINE },
            color: line,
            radius: Radii::GRAPHITE.pill.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A button with no fill, its text in `ink`, inside a hairline `line` at
/// `radius`, at every status.
pub fn outlined_card(
    ink: Color,
    line: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| button::Style {
        background: None,
        text_color: ink,
        border: Border {
            width: HAIRLINE,
            color: line,
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The right segment of a joined field: bare, `ink` text, an `accent`
/// ring on its rounded right side while its menu `is_open`.
pub fn open_edge(
    ink: Color,
    accent: Color,
    is_open: bool,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| button::Style {
        background: None,
        text_color: ink,
        border: Border {
            width: if is_open { HAIRLINE } else { 0.0 },
            color: accent,
            radius: iced::border::right(radius),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// `idle`'s look on the control corner, on `soft` while `is_current` (a
/// menu entry that marks the current choice).
pub fn current_row<F>(
    idle: F,
    is_current: bool,
    soft: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static
where
    F: Fn(&Theme, button::Status) -> button::Style + 'static,
{
    move |theme: &Theme, status: button::Status| {
        let mut style = idle(theme, status);
        if is_current {
            style.background = Some(Background::Color(soft));
        }
        style.border.radius = Radii::GRAPHITE.control.into();
        style
    }
}

/// `base`'s look with its corner set to `radius`.
pub fn rounded<F>(
    base: F,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static
where
    F: Fn(&Theme, button::Status) -> button::Style + 'static,
{
    move |theme: &Theme, status: button::Status| {
        let mut style = base(theme, status);
        style.border.radius = radius.into();
        style
    }
}

/// A number field on its own: `base` at `radius`, its outline in `refusal`
/// while its text is refused.
pub fn slot_input(
    base: fn(&Theme, text_input::Status) -> text_input::Style,
    radius: f32,
    refusal: Option<Color>,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |theme: &Theme, status: text_input::Status| {
        let mut style = base(theme, status);
        style.border.radius = radius.into();
        if let Some(error) = refusal {
            style.border.color = error;
            style.border.width = HAIRLINE;
        }
        style
    }
}

/// A number field joined to a segment on its right: only its left side is
/// rounded, and its own outline shows as the focus ring alone.
pub fn joined_input(
    base: fn(&Theme, text_input::Status) -> text_input::Style,
    radius: f32,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |theme: &Theme, status: text_input::Status| {
        let mut style = base(theme, status);
        style.border.radius = iced::border::left(radius);
        if !matches!(status, text_input::Status::Focused { .. }) {
            style.border.width = 0.0;
        }
        style
    }
}

/// A text field: the field fill in a hairline, the accent outline while
/// focused, a 30% accent selection.
pub fn field_face(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    let r = resolve(tokens);
    let (fill, line, focus, ink, hint) = (
        r.field,
        ti(tokens.border),
        ti(tokens.accent),
        ti(tokens.text),
        r.ink4,
    );
    move |_: &Theme, status: text_input::Status| text_input::Style {
        background: Background::Color(fill),
        border: Border {
            width: HAIRLINE,
            color: if matches!(status, text_input::Status::Focused { .. }) {
                focus
            } else {
                line
            },
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        placeholder: hint,
        value: ink,
        selection: Color { a: 0.3, ..focus },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Color = Color::WHITE;
    const B: Color = Color::BLACK;

    #[test]
    fn a_lit_row_is_picked_hovered_or_bare() {
        let row =
            |picked, press, status| lit_row(picked, A, B, press)(&Theme::Dark, status).background;
        assert_eq!(
            row(Some(B), false, button::Status::Hovered),
            Some(Background::Color(B))
        );
        assert_eq!(
            row(None, false, button::Status::Hovered),
            Some(Background::Color(A))
        );
        assert_eq!(row(None, false, button::Status::Pressed), None);
        assert_eq!(
            row(None, true, button::Status::Pressed),
            Some(Background::Color(A))
        );
        assert_eq!(row(None, true, button::Status::Active), None);
    }

    #[test]
    fn a_ruled_row_carries_its_bar_only_while_picked() {
        let look = RuledRow {
            tint: A,
            hover: A,
            rule: B,
            bar: A,
            bar_width: 3.0,
            ink: B,
        };
        let picked = ruled_row(look, true)(&Theme::Dark, button::Status::Active);
        let bare = ruled_row(look, false)(&Theme::Dark, button::Status::Active);
        assert_eq!(picked.background, Some(Background::Color(A)));
        let barred = Border::default()
            .bottom(edge(B))
            .left(Side::default().width(3.0).color(A));
        assert_eq!(picked.border, barred);
        assert_eq!(bare.background, None);
        assert_eq!(bare.border, Border::default().bottom(edge(B)));
    }

    #[test]
    fn the_rules_sit_on_one_edge() {
        assert_eq!(
            top_rule(B)(&Theme::Dark).border,
            Border::default().top(edge(B))
        );
        assert_eq!(
            left_rule(B)(&Theme::Dark).border,
            Border::default().left(edge(B))
        );
        let band = ruled_band(Some(A), Some(B), B, true)(&Theme::Dark);
        assert_eq!(band.background, Some(Background::Color(A)));
        assert_eq!(band.text_color, Some(B));
        let last = ruled_band(None, None, B, false)(&Theme::Dark);
        assert_eq!(last.border.bottom, Side::default());
    }

    #[test]
    fn a_choice_pill_fills_only_while_on() {
        let on = choice_pill(true, A, B, A, B)(&Theme::Dark, button::Status::Active);
        let off = choice_pill(false, A, B, A, B)(&Theme::Dark, button::Status::Active);
        assert_eq!(on.background, Some(Background::Color(A)));
        assert_eq!((on.text_color, on.border.width), (B, 0.0));
        assert_eq!((off.background, off.text_color), (None, A));
        assert_eq!(off.border.width, HAIRLINE);
    }

    #[test]
    fn the_hover_faces_light_on_hover_and_press() {
        let flat = hover_flat(A, B, 3.0);
        assert_eq!(
            flat(&Theme::Dark, button::Status::Pressed).background,
            Some(Background::Color(A))
        );
        assert_eq!(flat(&Theme::Dark, button::Status::Active).background, None);
        let on = lit_when(true, A, B)(&Theme::Dark, button::Status::Active);
        assert_eq!(on.background, Some(Background::Color(A)));
        let tool = tool_face(B, A, B, A, 2.0);
        assert_eq!(
            tool(&Theme::Dark, button::Status::Hovered).background,
            Some(Background::Color(A))
        );
        assert_eq!(
            tool(&Theme::Dark, button::Status::Active).background,
            Some(Background::Color(B))
        );
    }

    #[test]
    fn the_inputs_follow_their_arguments() {
        let base = crate::kit::form_face::text_input_face;
        let alone = slot_input(base, 4.0, Some(A))(&Theme::Dark, text_input::Status::Active);
        assert_eq!(alone.border.color, A);
        assert_eq!(alone.border.width, HAIRLINE);
        assert_eq!(alone.border.radius, 4.0.into());
        let joined = joined_input(base, 4.0)(&Theme::Dark, text_input::Status::Active);
        assert_eq!(joined.border.width, 0.0);
        assert_eq!(joined.border.radius, iced::border::left(4.0));
    }

    #[test]
    fn the_small_pads_keep_their_values() {
        assert_eq!(bound_action(), Padding::from([2.0, 6.0]));
        assert_eq!(confirm_body(), Padding::from([14.0, SP.xl]));
    }
}

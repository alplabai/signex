//! Faces of the Library surfaces (panel, pickers, import and edit dialogs):
//! a row that lights, a rule on one edge, a pill that toggles, a joined
//! number field. Each takes resolved colours, so a surface names what it
//! draws instead of building a style by hand. A rule on one edge alone is
//! [`super::frame`], a bare inked button [`super::button::flat_ink`].

use iced::border::Side;
use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Padding, Theme};
use signex_types::theme::ThemeTokens;

use super::bar_faces::{InputInk, focus_edged_input};
use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, Radii, Spacing, ti};

const SP: Spacing = Spacing::DEFAULT;

/// The padding of a confirm dialog's body: 14 px above and below, the
/// dialog inset at the sides.
pub fn confirm_body() -> Padding {
    Padding::from([14.0, SP.xl])
}

/// The padding of a text button inside a browser grid cell: 2 above and
/// below, 6 at the sides.
pub fn cell_button_pad() -> Padding {
    Padding::from([2.0, 6.0])
}

/// The padding of the grid cell that holds [`cell_button_pad`]'s button:
/// 2 on every side.
pub fn cell_button_slot() -> Padding {
    Padding::new(2.0)
}

/// The padding of the browser's empty-state "Add Component" button.
pub fn empty_action_pad() -> Padding {
    Padding::from([6.0, 14.0])
}

/// The padding of the browser's empty-state card.
pub fn empty_card_pad() -> Padding {
    Padding::new(28.0)
}

/// The padding around the browser's empty-state card.
pub fn empty_page_pad() -> Padding {
    Padding::new(32.0)
}

/// A pane of `fill` with a hairline `rule` on its left side only (the
/// browser's preview pane).
pub fn left_ruled(fill: Color, rule: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: rule,
            left: Side::default().width(HAIRLINE),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

fn edge(color: Color) -> Side {
    Side::default().width(HAIRLINE).color(color)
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
pub fn picked_row(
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
pub fn ruled_picker_row(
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
/// `radius`, at every status (with a fill:
/// [`super::bar_faces::card_button`]).
pub fn outlined_card_button(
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
pub fn with_radius<F>(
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

/// A number field on its own: `base` at `radius`, its outline a hairline
/// in `refusal` while its text is refused (unlike
/// [`super::form::outlined_input`], which keeps the base corner and width).
pub fn refusable_input(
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

/// A text field read from the tokens whose edge changes only on focus: the
/// field fill in a hairline, the accent outline while focused, a 30% accent
/// selection (no hover edge, unlike [`super::form_face::text_input_face`]
/// and [`super::editor_faces::checked_field`]): the token colours of
/// [`super::bar_faces::focus_edged_input`].
pub fn focus_ring_field(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    let r = resolve(tokens);
    let focus = ti(tokens.accent);
    let ink = InputInk {
        placeholder: r.ink4,
        value: ti(tokens.text),
        selection: Color { a: 0.3, ..focus },
    };
    focus_edged_input(
        r.field,
        (ti(tokens.border), focus),
        Radii::GRAPHITE.control,
        ink,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Color = Color::WHITE;
    const B: Color = Color::BLACK;

    #[test]
    fn a_picked_row_is_picked_hovered_or_bare() {
        let row = |picked, press, status| {
            picked_row(picked, A, B, press)(&Theme::Dark, status).background
        };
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
        let picked = ruled_picker_row(look, true)(&Theme::Dark, button::Status::Active);
        let bare = ruled_picker_row(look, false)(&Theme::Dark, button::Status::Active);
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
        let flat = crate::kit::note_face::hover_row(A, B, iced::border::rounded(3.0));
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
        let alone = refusable_input(base, 4.0, Some(A))(&Theme::Dark, text_input::Status::Active);
        assert_eq!(alone.border.color, A);
        assert_eq!(alone.border.width, HAIRLINE);
        assert_eq!(alone.border.radius, 4.0.into());
        let joined = joined_input(base, 4.0)(&Theme::Dark, text_input::Status::Active);
        assert_eq!(joined.border.width, 0.0);
        assert_eq!(joined.border.radius, iced::border::left(4.0));
    }

    #[test]
    fn the_small_pads_keep_their_values() {
        assert_eq!(confirm_body(), Padding::from([14.0, SP.xl]));
    }

    /// The browser's cell and empty-state pads keep the values the views
    /// drew by hand.
    #[test]
    fn the_browser_pads_keep_their_values() {
        assert_eq!(cell_button_pad(), Padding::from([2.0, 6.0]));
        assert_eq!(cell_button_slot(), Padding::new(2.0));
        assert_eq!(empty_action_pad(), Padding::from([6.0, 14.0]));
        assert_eq!(empty_card_pad(), Padding::new(28.0));
        assert_eq!(empty_page_pad(), Padding::new(32.0));
    }

    /// The pane rule sits on the left side only, on the pane's fill.
    #[test]
    fn a_left_ruled_pane_draws_one_edge() {
        let pane = left_ruled(A, B)(&Theme::Dark);
        assert_eq!(pane.background, Some(Background::Color(A)));
        assert_eq!(pane.border.color, B);
        assert_eq!(pane.border.left.width, Some(HAIRLINE));
        assert_eq!(pane.border.top.width, None);
        assert_eq!(pane.border.bottom.width, None);
        assert_eq!(pane.border.right.width, None);
    }

    /// The outlined card keeps one look at every status.
    #[test]
    fn the_still_buttons_keep_one_look() {
        for status in [button::Status::Active, button::Status::Hovered] {
            let card = outlined_card_button(A, B, 5.0)(&Theme::Dark, status);
            assert_eq!((card.background, card.text_color), (None, A));
            assert_eq!((card.border.color, card.border.width), (B, HAIRLINE));
            assert_eq!(card.border.radius, 5.0.into());
        }
    }

    /// The open edge rings its right side only while its menu is open.
    #[test]
    fn the_open_edge_rings_only_while_open() {
        let open = open_edge(A, B, true, 4.0)(&Theme::Dark, button::Status::Active);
        let shut = open_edge(A, B, false, 4.0)(&Theme::Dark, button::Status::Active);
        assert_eq!((open.border.width, open.border.color), (HAIRLINE, B));
        assert_eq!(open.border.radius, iced::border::right(4.0));
        assert_eq!(shut.border.width, 0.0);
    }

    /// The corner wrappers keep the base look and set the corner; the
    /// current entry takes the soft fill.
    #[test]
    fn the_corner_wrappers_set_the_corner() {
        let base = |_: &Theme, _: button::Status| button::Style::default();
        let current = current_row(base, true, A)(&Theme::Dark, button::Status::Active);
        assert_eq!(current.background, Some(Background::Color(A)));
        assert_eq!(current.border.radius, Radii::GRAPHITE.control.into());
        let idle = current_row(base, false, A)(&Theme::Dark, button::Status::Active);
        assert_eq!(idle.background, None);
        let round = with_radius(base, 7.0)(&Theme::Dark, button::Status::Active);
        assert_eq!(round.border.radius, 7.0.into());
    }

    /// The focus-ring field takes the accent edge only while focused.
    #[test]
    fn the_focus_ring_field_lights_only_on_focus() {
        use signex_types::theme::{ThemeId, theme_tokens};
        let t = theme_tokens(ThemeId::GraphiteDark);
        let face = focus_ring_field(&t);
        let focused = text_input::Status::Focused { is_hovered: false };
        assert_eq!(face(&Theme::Dark, focused).border.color, ti(t.accent));
        let hovered = face(&Theme::Dark, text_input::Status::Hovered);
        assert_eq!(hovered.border.color, ti(t.border));
        assert_eq!(hovered.border.width, HAIRLINE);
    }
}

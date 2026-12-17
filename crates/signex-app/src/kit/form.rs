//! Looks of the Properties form controls that read the Graphite form look
//! from the theme at draw time (`FormLook`), as the selection and symbol
//! editor forms do: the count pill, a segmented cell, a ghost button and a
//! text input that may show `<mixed>`.
//!
//! Each is a style to pass to `.style(..)`, so a form names what a control
//! is instead of building the style by hand.

use iced::widget::{button, checkbox, container, text, text_input};
use iced::{Background, Border, Color, Theme};

use signex_types::theme::ThemeTokens;

use crate::styles::radii::Radii;
use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, ti};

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

/// Text in the form's primary ink.
pub fn ink(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(FormLook::of(theme).ink),
        ..text::Style::default()
    }
}

/// Text in the form's third ink (labels, read-only values, a popover
/// caption).
pub fn ink3(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(FormLook::of(theme).ink3),
        ..text::Style::default()
    }
}

/// Text in the form's faint fourth ink (tags, units, captions).
pub fn ink4(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(FormLook::of(theme).ink4),
        ..text::Style::default()
    }
}

/// The pill beside a section title that counts its rows: the sunken fill
/// at the pill radius.
pub fn count_pill(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(FormLook::of(theme).sunken)),
        border: Border {
            radius: Radii::GRAPHITE.pill.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A flat segment cell in the faint ink: how a disabled style button reads.
pub fn disabled_face(theme: &Theme) -> button::Style {
    button::Style {
        text_color: FormLook::of(theme).ink4,
        ..super::form_face::segment_face(theme, false, false)
    }
}

/// [`disabled_face`] as a button style, the same at every status.
pub fn disabled_cell(theme: &Theme, _: button::Status) -> button::Style {
    disabled_face(theme)
}

/// A cell of a segmented control as [`segment_cell`], but a `faint` cell
/// keeps its own ink at `alpha` instead of the form's faint ink.
pub fn faint_segment_cell(
    active: bool,
    faint: bool,
    alpha: f32,
    cell: fn(&Theme, bool, bool) -> button::Style,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered);
        let mut style = cell(theme, active, hovered && !active);
        if faint {
            style.text_color = style.text_color.scale_alpha(alpha);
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

/// A form text input in the `base` look whose outline takes `error` while
/// there is one (an error, or a refused text).
pub fn outlined_input(
    error: Option<Color>,
    base: fn(&Theme, text_input::Status) -> text_input::Style,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |theme: &Theme, status: text_input::Status| {
        let mut style = base(theme, status);
        if let Some(error) = error {
            style.border.color = error;
        }
        style
    }
}

/// A text input with no fill and no edge of its own, for one drawn inside
/// a frame (the field around it draws it): `value` text, `placeholder`, a
/// 40% `accent` selection.
pub fn frameless_input(
    placeholder: Color,
    value: Color,
    accent: Color,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    // The text-input selection highlight, the kept copper (#3245).
    let selection = Color { a: 0.4, ..accent };
    frameless_input_with_selection(placeholder, value, selection)
}

/// [`frameless_input`] with the `selection` colour as given, for a field
/// whose selection is a theme tint of its own.
pub fn frameless_input_with_selection(
    placeholder: Color,
    value: Color,
    selection: Color,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |_: &Theme, _: text_input::Status| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder,
        value,
        selection,
    }
}

/// The face of a drop-down field: the field fill, the text ink on it (the
/// button default is black, unreadable on the dark field) and a hairline at
/// the control radius that takes the accent while its menu `is_open`.
pub fn dropdown_face(tokens: &ThemeTokens, is_open: bool) -> button::Style {
    let res = resolve(tokens);
    let edge = if is_open {
        ti(tokens.accent)
    } else {
        res.line_soft
    };
    button::Style {
        background: Some(Background::Color(res.field)),
        text_color: ti(tokens.text),
        border: Border {
            color: edge,
            width: HAIRLINE,
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A button that looks the same at every status.
pub fn fixed_button(
    face: button::Style,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| face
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
        assert_eq!(
            outlined_input(Some(red), field)(&theme, st).border.color,
            red
        );
        assert_eq!(
            outlined_input(None, field)(&theme, st).border.color,
            Border::default().color
        );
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

    /// The frameless input with a given selection paints nothing of its own
    /// and keeps each colour where it is given.
    #[test]
    fn the_frameless_input_keeps_a_given_selection() {
        let (a, b, c) = (
            Color::from_rgb(1.0, 0.0, 0.0),
            Color::from_rgb(0.0, 1.0, 0.0),
            Color::from_rgba(0.0, 0.0, 1.0, 0.7),
        );
        let s = frameless_input_with_selection(a, b, c)(&Theme::Dark, text_input::Status::Active);
        assert_eq!(s.background, Background::Color(Color::TRANSPARENT));
        assert_eq!(s.border, Border::default());
        assert_eq!((s.placeholder, s.value, s.selection), (a, b, c));
        let accent = frameless_input(a, b, c)(
            &Theme::Dark,
            text_input::Status::Focused { is_hovered: false },
        );
        assert_eq!(accent.selection, Color::from_rgba(0.0, 0.0, 1.0, 0.4));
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
    use signex_types::theme::{ThemeId, theme_tokens};

    /// The inks read the form look; the count pill is sunken at the pill
    /// radius; the faint cell scales its own ink; an error recolours the
    /// outline; the frameless input is clear; the field button is edged.
    #[test]
    fn the_form_inks_and_faces_keep_their_values() {
        let theme = Theme::Dark;
        let l = FormLook::of(&theme);
        assert_eq!(ink(&theme).color, Some(l.ink));
        assert_eq!(ink3(&theme).color, Some(l.ink3));
        assert_eq!(ink4(&theme).color, Some(l.ink4));
        let pill = count_pill(&theme);
        assert_eq!(pill.background, Some(Background::Color(l.sunken)));
        assert_eq!(pill.border.radius, Radii::GRAPHITE.pill.into());
        let at_rest = button::Status::Active;
        let faint = faint_segment_cell(false, true, 0.5, flat)(&theme, at_rest);
        assert_eq!(faint.text_color, Color::BLACK.scale_alpha(0.5));
        let kept = faint_segment_cell(false, false, 0.5, flat)(&theme, at_rest);
        assert_eq!(kept.text_color, Color::BLACK);
        let red = Color::from_rgb(1.0, 0.0, 0.0);
        let typing = text_input::Status::Active;
        let outlined = outlined_input(Some(red), input)(&theme, typing);
        assert_eq!(outlined.border.color, red);
        let clear = frameless_input(Color::BLACK, Color::WHITE, Color::WHITE)(&theme, typing);
        assert_eq!(clear.background, Background::Color(Color::TRANSPARENT));
        assert_eq!(clear.selection.a, 0.4);
        let tokens = theme_tokens(ThemeId::GraphiteDark);
        let shut = dropdown_face(&tokens, false);
        let open = dropdown_face(&tokens, true);
        assert_eq!(open.border.color, ti(tokens.accent));
        assert_ne!(shut.border.color, open.border.color);
        assert_eq!(shut.border.width, HAIRLINE);
        assert_eq!(fixed_button(open)(&theme, at_rest), open);
        assert_eq!(disabled_cell(&theme, at_rest).text_color, l.ink4);
    }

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

    /// A greyable ghost (the net class list's actions) mutes its label while
    /// disabled.
    #[test]
    fn a_disabled_ghost_mutes() {
        use crate::kit::form_face::ghost_face;
        let live = greyable_button(true, ghost_face)(&Theme::Dark, button::Status::Active);
        let off = greyable_button(false, ghost_face)(&Theme::Dark, button::Status::Disabled);
        assert_ne!(live.text_color, off.text_color);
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

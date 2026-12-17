//! Faces and lengths the app's own views (dialogs, overlays, notebook and
//! channel views) share, so a view names what it draws instead of building
//! a style by hand: shadowed containers, plain-ink buttons, the setup cards,
//! the channel strip's tabs, a gradient channel slider and the few insets
//! that belong to one view. A lifted card with ink is `bar_faces::popover`,
//! an edged editor `bar_faces::focus_edged_input` with one edge colour.
//!
//! Every face is a plain function of resolved colours or theme tokens; none
//! reads state.

use iced::advanced::text::highlighter;
use iced::widget::{button, checkbox, container, slider};
use iced::{Background, Border, Color, Padding, Shadow, Theme};
use signex_types::theme::{ThemeId, ThemeTokens};

use super::inset;
use crate::styles::{HAIRLINE, Radii, ti, tokens};

/// The gap of a form's rows in a profile dialog.
pub const FORM_GAP: f32 = 6.0;

/// The gap of the stack-up's layer rows.
pub const STACK_GAP: f32 = 3.0;

/// The horizontal padding of a tab-title tooltip pill.
pub const TAB_TIP_PAD_X: f32 = 10.0;

/// Width of a picked setup card's border: the mockup's 1 px `ink4` edge.
pub const SETUP_CARD_PICKED_BORDER: f32 = 1.0;

/// Share of the `selected` fill mixed over the panel in a picked setup card.
const SETUP_CARD_PICKED_TINT: f32 = 0.4;

/// The quiet caption on the board 3D view (its interaction hint): the board
/// canvas label grey, readable on every lighting backdrop. A UI colour, the
/// same in both themes, since the backdrop under it follows the lighting
/// preset only (Caner, 2026-12-05).
pub const BOARD_3D_CAPTION: Color = Color::from_rgb8(0x5C, 0x5E, 0x63);

/// Padding of a profile form's panel: 14 at the sides, 8 above and below.
pub fn profile_form_pad() -> Padding {
    inset::xy(14.0, 8.0)
}

/// Padding of the path field of the child-sheet dialog.
pub fn path_field_pad() -> Padding {
    inset::xy(8.0, 6.0)
}

/// Padding of a key cap inside running text, `caption` being the text size.
pub fn key_cap_span_pad(caption: f32) -> Padding {
    inset::xy(caption * 0.25, caption * 0.1)
}

/// A `background` (a colour or a gradient) at `radius`, no edge.
pub fn backed(
    background: Background,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(background),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `base` with `shadow` under it.
pub fn shadowed(
    base: impl Fn(&Theme) -> container::Style + 'static,
    shadow: Shadow,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| container::Style {
        shadow,
        ..base(theme)
    }
}

/// A ground of `fill` with `ink` text at `radius`, no edge, under `shadow`
/// (a toast).
pub fn ground_ink(
    fill: Color,
    ink: Color,
    radius: f32,
    shadow: Shadow,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// A button on `background` (none: bare) with `ink` text, no edge.
pub fn fill_ink(
    background: Option<Color>,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| fill_ink_look(background, ink)
}

/// The look [`fill_ink`] gives every status.
pub fn fill_ink_look(background: Option<Color>, ink: Color) -> button::Style {
    button::Style {
        background: background.map(Background::Color),
        text_color: ink,
        ..button::Style::default()
    }
}

/// A channel strip tab's fill and ink: the chosen tab is `selected` with its
/// ink, an off tab is unfilled (the hover fill under the pointer) in the
/// secondary text token, so its label reads on the strip in either theme
/// (mockup row 151).
pub fn channel_tab_look(tokens: &ThemeTokens, is_on: bool, hovered: bool) -> button::Style {
    let res = tokens::resolve(tokens);
    let (background, text_color) = match (is_on, hovered) {
        (true, _) => (Some(res.selected), res.selected_ink),
        (false, true) => (Some(ti(tokens.hover)), ti(tokens.text_secondary)),
        (false, false) => (None, ti(tokens.text_secondary)),
    };
    fill_ink_look(background, text_color)
}

/// A channel strip tab: [`channel_tab_look`] with the hover the pointer gives.
pub fn channel_tab(
    tokens: ThemeTokens,
    is_on: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        channel_tab_look(&tokens, is_on, matches!(status, button::Status::Hovered))
    }
}

/// Look of a setup card (a fab tier or a template): the panel fill and a
/// hairline at rest, the hover token on hover; a picked card has the neutral
/// `ink4` border and the `selected` fill mixed over the panel (mockup
/// `.pcard.on`).
pub fn setup_card_look(
    tokens: &ThemeTokens,
    selected: bool,
    status: button::Status,
) -> button::Style {
    let r = tokens::resolve(tokens);
    let panel = ti(tokens.panel_bg);
    let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let (fill, line, width) = if selected {
        let picked = Color {
            a: r.selected.a * SETUP_CARD_PICKED_TINT,
            ..r.selected
        };
        (
            tokens::composite_over(picked, panel),
            r.ink4,
            SETUP_CARD_PICKED_BORDER,
        )
    } else if hovered {
        (
            tokens::composite_over(ti(tokens.hover), panel),
            ti(tokens.border),
            1.0,
        )
    } else {
        (panel, ti(tokens.border), 1.0)
    };
    button::Style {
        background: Some(Background::Color(fill)),
        text_color: ti(tokens.text),
        border: Border {
            width,
            color: line,
            radius: Radii::GRAPHITE.card.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A setup card button: [`setup_card_look`] for each status.
pub fn setup_card(
    tokens: ThemeTokens,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| setup_card_look(&tokens, selected, status)
}

/// Look of a saved profile's row: a [`setup_card_look`] with a one pixel
/// edge at the button radius.
pub fn profile_row_look(
    tokens: &ThemeTokens,
    picked: bool,
    status: button::Status,
) -> button::Style {
    let mut style = setup_card_look(tokens, picked, status);
    style.border.width = 1.0;
    style.border.radius = Radii::GRAPHITE.button.into();
    style
}

/// A saved profile's row button: [`profile_row_look`] for each status.
pub fn profile_row(
    tokens: ThemeTokens,
    picked: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| profile_row_look(&tokens, picked, status)
}

/// The form checkbox with its label in `ink`, as one status's look.
pub fn inked_checkbox_look(theme: &Theme, status: checkbox::Status, ink: Color) -> checkbox::Style {
    super::form::checkbox_ink(ink, crate::panels::form_look::checkbox_style)(theme, status)
}

/// A thumbnail button of a picker: `selected` while `chosen` with a 1.5 px
/// `accent` ring, `hover` under the pointer, at the control radius.
pub fn thumb_button(
    chosen: bool,
    selected: Color,
    hover: Color,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered);
        let fill = match (chosen, hovered) {
            (true, _) => Some(selected),
            (false, true) => Some(hover),
            (false, false) => None,
        };
        button::Style {
            background: fill.map(Background::Color),
            border: Border {
                width: if chosen { 1.5 } else { 0.0 },
                color: accent,
                radius: Radii::GRAPHITE.control.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A small action of a layer-set form: `primary` fills it, otherwise it
/// takes `hover` under the pointer and a `line` edge, at the small radius.
pub fn set_button(
    primary: Option<Color>,
    hover: Color,
    line: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: if primary.is_some() {
            primary.map(Background::Color)
        } else {
            matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then_some(Background::Color(hover))
        },
        border: Border {
            width: if primary.is_some() { 0.0 } else { 1.0 },
            color: line,
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A highlighted span's look: `color` and a font `style`.
pub fn span_look(color: Option<Color>, style: Option<iced::font::Style>) -> highlighter::Style {
    highlighter::Style { color, style }
}

/// The slider of a colour channel: no rail of its own (a gradient sits
/// under it), a raised round handle ringed in `ring`.
pub fn channel_slider(
    knob: Color,
    ring: Color,
    rail: f32,
    radius: f32,
) -> impl Fn(&Theme, slider::Status) -> slider::Style + 'static {
    move |_: &Theme, _: slider::Status| slider::Style {
        rail: slider::Rail {
            backgrounds: (
                Background::Color(Color::TRANSPARENT),
                Background::Color(Color::TRANSPARENT),
            ),
            width: rail,
            border: Border::default(),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius },
            background: Background::Color(knob),
            border_width: HAIRLINE,
            border_color: ring,
        },
    }
}

/// The iced theme of a Graphite look, seeded with its palette.
pub fn graphite_theme(id: ThemeId) -> Theme {
    use iced::theme::palette::Seed;
    match id {
        ThemeId::GraphiteLight => Theme::custom(
            "Graphite Light".to_string(),
            Seed {
                background: Color::from_rgb8(0xF6, 0xF5, 0xF1),
                text: Color::from_rgb8(0x15, 0x17, 0x1A),
                primary: Color::from_rgb8(0xC2, 0x55, 0x2D),
                success: Color::from_rgb8(0x24, 0x61, 0x3A),
                danger: Color::from_rgb8(0xA8, 0x30, 0x1F),
                warning: Color::from_rgb8(0x8A, 0x5A, 0x10),
            },
        ),
        ThemeId::GraphiteDark => Theme::custom(
            "Graphite Dark".to_string(),
            Seed {
                background: Color::from_rgb8(0x11, 0x12, 0x14),
                text: Color::from_rgb8(0xEC, 0xEA, 0xE5),
                primary: Color::from_rgb8(0xC2, 0x55, 0x2D),
                success: Color::from_rgb8(0x7F, 0xD1, 0xA0),
                danger: Color::from_rgb8(0xF2, 0xA0, 0x93),
                warning: Color::from_rgb8(0xE8, 0xC9, 0x7A),
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use iced::widget::text_input;
    use signex_types::theme::theme_tokens;

    use super::*;

    /// The board 3D caption keeps its grey, #5C5E63, in the kit.
    #[test]
    fn the_board_3d_caption_keeps_its_grey() {
        assert_eq!(BOARD_3D_CAPTION.into_rgba8(), [0x5C, 0x5E, 0x63, 0xFF]);
    }

    /// A lifted card (a popover at its radius) keeps the hairline and adds
    /// its ink.
    #[test]
    fn the_lifted_card_carries_its_ink_and_edge() {
        let s = crate::kit::bar_faces::popover(
            Color::WHITE,
            Color::BLACK,
            Color::BLACK,
            (3.0, Shadow::default()),
        )(&Theme::Dark);
        assert_eq!(s.text_color, Some(Color::BLACK));
        assert_eq!(s.border.width, HAIRLINE);
        assert_eq!(s.border.radius, 3.0_f32.into());
    }

    /// A washed button is bare but for its ground and ink.
    #[test]
    fn the_washed_button_changes_only_what_it_names() {
        let b = fill_ink_look(Some(Color::WHITE), Color::BLACK);
        assert_eq!(b.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(b.text_color, Color::BLACK);
        assert_eq!(b.border, Border::default());
        assert!(
            fill_ink(None, Color::BLACK)(&Theme::Dark, button::Status::Active)
                .background
                .is_none()
        );
    }

    /// The set button fills when primary and otherwise lights on hover; the
    /// thumbnail rings only the chosen one.
    #[test]
    fn the_picker_buttons_light_by_state() {
        let set = set_button(None, Color::WHITE, Color::BLACK);
        assert!(
            set(&Theme::Dark, button::Status::Active)
                .background
                .is_none()
        );
        assert!(
            set(&Theme::Dark, button::Status::Hovered)
                .background
                .is_some()
        );
        let primary = set_button(Some(Color::WHITE), Color::BLACK, Color::BLACK);
        assert_eq!(
            primary(&Theme::Dark, button::Status::Active).border.width,
            0.0
        );
        let thumb = thumb_button(true, Color::WHITE, Color::BLACK, Color::BLACK);
        assert_eq!(
            thumb(&Theme::Dark, button::Status::Active).border.width,
            1.5
        );
        let off = thumb_button(false, Color::WHITE, Color::BLACK, Color::BLACK);
        assert_eq!(off(&Theme::Dark, button::Status::Active).border.width, 0.0);
    }

    /// A chosen channel tab takes the `selected` fill and ink; an off tab is
    /// bare at rest and takes the hover fill under the pointer.
    #[test]
    fn a_channel_tab_fills_when_chosen_or_hovered() {
        let tokens = theme_tokens(ThemeId::GraphiteDark);
        let r = tokens::resolve(&tokens);
        let on = channel_tab_look(&tokens, true, false);
        assert_eq!(on.background, Some(Background::Color(r.selected)));
        assert_eq!(on.text_color, r.selected_ink);
        assert!(channel_tab_look(&tokens, false, false).background.is_none());
        let face = channel_tab(tokens, false);
        assert_eq!(
            face(&Theme::Dark, button::Status::Hovered).background,
            Some(Background::Color(ti(tokens.hover)))
        );
    }

    /// A picked setup card has the `ink4` edge; a saved profile's row keeps
    /// the card's fill at the button radius.
    #[test]
    fn the_setup_cards_edge_by_pick() {
        let tokens = theme_tokens(ThemeId::GraphiteLight);
        let r = tokens::resolve(&tokens);
        let picked = setup_card_look(&tokens, true, button::Status::Active);
        assert_eq!(picked.border.color, r.ink4);
        assert_eq!(picked.border.width, SETUP_CARD_PICKED_BORDER);
        assert_eq!(picked.border.radius, Radii::GRAPHITE.card.into());
        let rest = setup_card(tokens, false)(&Theme::Light, button::Status::Active);
        assert_eq!(
            rest.background,
            Some(Background::Color(ti(tokens.panel_bg)))
        );
        let row = profile_row_look(&tokens, true, button::Status::Active);
        assert_eq!(row.background, picked.background);
        assert_eq!(row.border.radius, Radii::GRAPHITE.button.into());
        let face = profile_row(tokens, false)(&Theme::Light, button::Status::Hovered);
        assert_eq!(face.border.width, 1.0);
    }

    /// The inked checkbox is the form checkbox with its label in the ink.
    #[test]
    fn the_inked_checkbox_keeps_the_form_look() {
        let status = checkbox::Status::Active { is_checked: true };
        let form = crate::panels::form_look::checkbox_style(&Theme::Dark, status);
        let inked = inked_checkbox_look(&Theme::Dark, status, Color::WHITE);
        assert_eq!(inked.background, form.background);
        assert_eq!(inked.border, form.border);
        assert_eq!(inked.text_color, Some(Color::WHITE));
    }

    /// The edged editor and the span look keep what they are given.
    #[test]
    fn the_editor_and_span_faces_keep_their_colours() {
        let (w, k) = (Color::WHITE, Color::BLACK);
        let ink = crate::kit::bar_faces::InputInk {
            placeholder: k,
            value: k,
            selection: w,
        };
        let editor = crate::kit::bar_faces::focus_edged_input(w, (k, k), 0.0, ink);
        let e = editor(&Theme::Dark, text_input::Status::Active);
        assert_eq!(e.background, Background::Color(w));
        assert_eq!((e.border.width, e.border.color), (1.0, k));
        let s = span_look(Some(w), Some(iced::font::Style::Italic));
        assert_eq!(
            (s.color, s.style),
            (Some(w), Some(iced::font::Style::Italic))
        );
    }

    /// The view insets are the values the views drew by hand.
    #[test]
    fn the_view_insets_keep_their_values() {
        assert_eq!(profile_form_pad(), Padding::from([8.0, 14.0]));
        assert_eq!(path_field_pad(), Padding::from([6.0, 8.0]));
        assert_eq!(key_cap_span_pad(10.0), Padding::from([1.0, 2.5]));
    }

    /// The view gaps are the values the views spaced by hand.
    #[test]
    fn the_view_gaps_keep_their_values() {
        assert_eq!(FORM_GAP, 6.0);
        assert_eq!(STACK_GAP, 3.0);
        assert_eq!(TAB_TIP_PAD_X, 10.0);
    }

    fn toast_shadow() -> Shadow {
        Shadow {
            color: Color::BLACK,
            offset: iced::Vector::new(0.0, 2.0),
            blur_radius: 6.0,
        }
    }

    /// A backed container has its background at its radius and no edge.
    #[test]
    fn a_backed_container_has_its_background_and_radius_only() {
        let s = backed(Background::Color(Color::WHITE), 4.0)(&Theme::Dark);
        assert_eq!(s.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(s.border.radius, 4.0_f32.into());
        assert_eq!(s.border.width, 0.0);
        assert_eq!(s.text_color, None);
        assert_eq!(s.shadow, Shadow::default());
    }

    /// A shadowed face is its base with the shadow added.
    #[test]
    fn a_shadowed_face_keeps_its_base_and_adds_the_shadow() {
        let s =
            shadowed(backed(Background::Color(Color::WHITE), 4.0), toast_shadow())(&Theme::Dark);
        assert_eq!(s.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(s.border.radius, 4.0_f32.into());
        assert_eq!(s.shadow, toast_shadow());
    }

    /// A toast ground carries its fill, ink, radius and shadow, no edge.
    #[test]
    fn a_toast_ground_carries_its_fill_ink_and_shadow() {
        let s = ground_ink(Color::WHITE, Color::BLACK, 5.0, toast_shadow())(&Theme::Dark);
        assert_eq!(s.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(s.text_color, Some(Color::BLACK));
        assert_eq!(s.border.radius, 5.0_f32.into());
        assert_eq!(s.border.width, 0.0);
        assert_eq!(s.shadow, toast_shadow());
    }

    /// A channel slider draws no rail of its own and a round knob ringed in
    /// a hairline of its ring colour, whatever the status.
    #[test]
    fn a_channel_slider_has_a_clear_rail_and_a_ringed_knob() {
        let face = channel_slider(Color::WHITE, Color::BLACK, 8.0, 7.0);
        for status in [slider::Status::Active, slider::Status::Dragged] {
            let s = face(&Theme::Dark, status);
            assert_eq!(
                s.rail.backgrounds,
                (
                    Background::Color(Color::TRANSPARENT),
                    Background::Color(Color::TRANSPARENT)
                )
            );
            assert_eq!(s.rail.width, 8.0);
            assert_eq!(s.handle.shape, slider::HandleShape::Circle { radius: 7.0 });
            assert_eq!(s.handle.background, Background::Color(Color::WHITE));
            assert_eq!(s.handle.border_width, HAIRLINE);
            assert_eq!(s.handle.border_color, Color::BLACK);
        }
    }

    /// Each Graphite look keeps its own name.
    #[test]
    fn the_graphite_themes_keep_their_names() {
        assert_eq!(
            graphite_theme(ThemeId::GraphiteLight).to_string(),
            "Graphite Light"
        );
        assert_eq!(
            graphite_theme(ThemeId::GraphiteDark).to_string(),
            "Graphite Dark"
        );
    }
}

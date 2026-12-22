//! The button looks of mockup v16's `.btn`: primary (`--primary` fill, near
//! black on light and near white on dark, never the copper accent),
//! secondary (field fill and border), ghost, link (`.btn.ghost`, accent
//! text), danger and small (`.btn.sm`). Each is a style closure for
//! `button(..).style(..)`; [`size`] gives the height and padding.

use iced::widget::button;
use iced::{Background, Border, Color, Length, Padding, Theme};
use signex_types::theme::ThemeTokens;

use super::metrics;
use crate::styles::radii::Radii;
use crate::styles::ti;
use crate::styles::tokens::{self, Overlay, composite_over, resolve};

/// Height and padding of a button: the regular `.btn` or `.btn.sm`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonSize {
    pub height: Length,
    pub padding: Padding,
}

/// Regular (`small` false) or small (`small` true) button size.
pub fn size(small: bool) -> ButtonSize {
    let (height, pad_x) = if small {
        (metrics::BUTTON_SMALL_HEIGHT, metrics::BUTTON_SMALL_PAD_X)
    } else {
        (metrics::BUTTON_HEIGHT, metrics::BUTTON_PAD_X)
    };
    ButtonSize {
        height: Length::Fixed(height),
        padding: Padding::from([0.0, pad_x]),
    }
}

/// `face` stretched to a kit button's fixed height and centred in it. The
/// fork's button lays its content out at the top of the padded area and
/// [`size`] pads only the sides, so a bare face hugs the top edge (#3844).
/// Only for a button of fixed height: in a fitted one the face would grow.
pub fn centred<'a, W>(face: W) -> iced::widget::Container<'a, W> {
    iced::widget::container(face)
        .height(Length::Fill)
        .align_y(iced::Alignment::Center)
}

fn fill(c: Color) -> Option<Background> {
    Some(Background::Color(c))
}

fn rounded(radius: f32) -> Border {
    Border {
        radius: radius.into(),
        ..Border::default()
    }
}

fn edged(color: Color, radius: f32) -> Border {
    Border {
        width: metrics::BUTTON_BORDER,
        color,
        radius: radius.into(),
        ..Border::default()
    }
}

/// Opacity of a disabled primary (mockup `.btn.dis`).
pub const PRIMARY_DISABLED_ALPHA: f32 = 0.45;

/// The theme's `primary` / `primary_ink` button. Hover and press darken the
/// fill toward black; disabled fades the fill and the ink to
/// [`PRIMARY_DISABLED_ALPHA`].
pub fn primary(tokens: &ThemeTokens) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    filled_primary(tokens, Radii::GRAPHITE.button)
}

/// [`primary`]'s fill and ink, every state, with the radius of [`small`]:
/// the primary choice beside small buttons (#4171).
pub fn small_primary(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    filled_primary(tokens, Radii::GRAPHITE.small)
}

/// The body of [`primary`] and [`small_primary`] at `radius`.
fn filled_primary(
    tokens: &ThemeTokens,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let (base, ink) = (r.primary, r.primary_ink);
    let black = |a: f32| composite_over(Color { a, ..Color::BLACK }, base);
    let (hover, pressed) = (black(0.08), black(0.16));
    let paper = ti(tokens.panel_bg);
    // The ink keeps its alpha so it dims against the faded fill; flattening it
    // over the paper would leave a white ink white on the light theme.
    let disabled = composite_over(
        Color {
            a: PRIMARY_DISABLED_ALPHA,
            ..base
        },
        paper,
    );
    let disabled_ink = Color {
        a: PRIMARY_DISABLED_ALPHA,
        ..ink
    };
    move |_: &Theme, status: button::Status| button::Style {
        background: fill(match status {
            button::Status::Hovered => hover,
            button::Status::Pressed => pressed,
            button::Status::Disabled => disabled,
            button::Status::Active => base,
        }),
        text_color: if status == button::Status::Disabled {
            disabled_ink
        } else {
            ink
        },
        border: rounded(radius),
        ..button::Style::default()
    }
}

/// Field-filled bordered button of `radius`: the body of [`secondary`] and
/// [`small`].
fn bordered(
    tokens: &ThemeTokens,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let (field, edge, ink) = (r.field, ti(tokens.border), ti(tokens.text));
    let hover = composite_over(tokens::hover_overlay(tokens), field);
    let pressed = composite_over(tokens::overlay(tokens, Overlay::Pressed), field);
    let disabled = r.ink4;
    move |_: &Theme, status: button::Status| button::Style {
        background: fill(match status {
            button::Status::Hovered => hover,
            button::Status::Pressed => pressed,
            _ => field,
        }),
        text_color: if status == button::Status::Disabled {
            disabled
        } else {
            ink
        },
        border: edged(edge, radius),
        ..button::Style::default()
    }
}

/// `.btn`: field fill, the border token, ink text, the button radius; hover
/// washes the field.
pub fn secondary(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    bordered(tokens, Radii::GRAPHITE.button)
}

/// A button faced like a field: the field fill, the border hairline and the
/// control radius at rest, the hover wash over the fill. For a field
/// collapsed to its icon, so both states read as the same control.
pub fn field_faced(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    bordered(tokens, Radii::GRAPHITE.control)
}

/// `.btn.sm`: [`secondary`] with the small radius.
pub fn small(tokens: &ThemeTokens) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    bordered(tokens, Radii::GRAPHITE.small)
}

/// An open toggle button (a `.btn` that is on): the `selected` fill with
/// its ink and a neutral `ink4` edge, never the accent.
pub fn selected(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let (base, ink, edge) = (r.selected, r.selected_ink, r.ink4);
    move |_: &Theme, _: button::Status| button::Style {
        background: fill(base),
        text_color: ink,
        border: edged(edge, Radii::GRAPHITE.button),
        ..button::Style::default()
    }
}

/// An option card (mockup `.opt`: an order choice, a direction, a
/// numbering scheme): selected takes the `selected` fill, its ink and a
/// neutral `ink4` edge (`.opt.on`, never the accent); unselected is a field
/// box with a `line-soft` edge that a hover washes and strengthens.
pub fn option(
    tokens: &ThemeTokens,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let ink = ti(tokens.text);
    let hover = tokens::hover_overlay(tokens);
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let (base, edge, text) = if selected {
            (r.selected, r.ink4, r.selected_ink)
        } else if hovered {
            (hover, r.line_strong, ink)
        } else {
            (r.field, r.line_soft, ink)
        };
        button::Style {
            background: fill(base),
            text_color: text,
            border: edged(edge, Radii::GRAPHITE.button),
            ..button::Style::default()
        }
    }
}

/// A bare button: no fill, no border, the default ink. For a face that
/// draws itself (a checkbox pip).
pub fn bare(_: &Theme, _: button::Status) -> button::Style {
    button::Style::default()
}

/// Quiet action ("Decide later"): no fill or border at rest, a hover overlay.
pub fn ghost(tokens: &ThemeTokens) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let ink = ti(tokens.text);
    let disabled = resolve(tokens).ink4;
    let hover = tokens::overlay(tokens, Overlay::Hover);
    let pressed = tokens::overlay(tokens, Overlay::Pressed);
    move |_: &Theme, status: button::Status| button::Style {
        background: match status {
            button::Status::Hovered => fill(hover),
            button::Status::Pressed => fill(pressed),
            _ => None,
        },
        text_color: if status == button::Status::Disabled {
            disabled
        } else {
            ink
        },
        border: rounded(Radii::GRAPHITE.button),
        ..button::Style::default()
    }
}

/// Borderless accent-text link button (mockup `.btn.ghost`): no fill and no
/// border at rest, a hover wash.
pub fn link(tokens: &ThemeTokens) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let (ink, disabled) = (r.accent_text, r.ink4);
    let hover = tokens::overlay(tokens, Overlay::Hover);
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hovered.then_some(Background::Color(hover)),
            text_color: if status == button::Status::Disabled {
                disabled
            } else {
                ink
            },
            border: rounded(Radii::GRAPHITE.small),
            ..button::Style::default()
        }
    }
}

/// Alpha of a danger button's error edge at rest (mockup `.btn.danger`).
pub const DANGER_EDGE_ALPHA: f32 = 0.35;

/// Destructive action (mockup `.btn.danger`): the field fill, ink text and
/// a 35 % error edge at rest; hover and press take the `err_soft` fill and
/// the full error edge.
pub fn danger(tokens: &ThemeTokens) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let (field, soft, err, ink) = (r.field, r.err_soft, tokens::danger(tokens), ti(tokens.text));
    let rest_edge = Color {
        a: DANGER_EDGE_ALPHA,
        ..err
    };
    let hover = composite_over(soft, field);
    let pressed = composite_over(tokens::overlay(tokens, Overlay::Pressed), hover);
    let disabled = r.ink4;
    move |_: &Theme, status: button::Status| {
        let (background, edge, text) = match status {
            button::Status::Active => (field, rest_edge, ink),
            button::Status::Hovered => (hover, err, ink),
            button::Status::Pressed => (pressed, err, ink),
            button::Status::Disabled => (field, disabled, disabled),
        };
        button::Style {
            background: fill(background),
            text_color: text,
            border: edged(edge, Radii::GRAPHITE.button),
            ..button::Style::default()
        }
    }
}

/// A text button at the small size (`.btn.sm`: 22 px tall, padded 8) in the
/// given look; inert without `on_press`.
pub fn small_labelled<'a, M: Clone + 'a>(
    label: signex_widgets::Label<'a>,
    look: impl Fn(&Theme, button::Status) -> button::Style + 'static,
    on_press: Option<M>,
) -> iced::Element<'a, M> {
    use iced::Widget as _;
    let size = size(true);
    signex_widgets::button(centred(
        signex_widgets::text(label).size(crate::styles::TypeScale::DEFAULT.caption),
    ))
    .height(size.height)
    .padding(size.padding)
    .style(look)
    .on_press_maybe(on_press)
    .boxed()
}

/// [`small_labelled`] with a chevron after the label: a button that opens
/// a menu (mockup `.lsm-menu`).
pub fn small_menu<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    label: signex_widgets::Label<'a>,
    on_press: Option<M>,
) -> iced::Element<'a, M> {
    use iced::Widget as _;
    let size = size(true);
    let ts = crate::styles::TypeScale::DEFAULT;
    let ink = if on_press.is_some() {
        ti(tokens.text)
    } else {
        resolve(tokens).ink4
    };
    let face = iced::widget::row![
        signex_widgets::text(label).size(ts.caption).boxed(),
        signex_widgets::chevron::chevron(true, ts.caption, ink).boxed(),
    ]
    .spacing(metrics::BUTTON_GAP)
    .align_y(iced::Alignment::Center);
    signex_widgets::button(centred(face))
        .height(size.height)
        .padding(size.padding)
        .style(small(tokens))
        .on_press_maybe(on_press)
        .boxed()
}

/// A `.btn.sm` around `face`: bordered (the [`small`] look), the small
/// height and padding, hugging its content. `on_press: None` greys it.
pub fn small_face<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    face: impl Into<iced::Element<'a, M>>,
    on_press: Option<M>,
) -> iced::Element<'a, M> {
    use iced::Widget as _;
    let size = size(true);
    signex_widgets::button(centred(face.into()))
        .padding(size.padding)
        .height(size.height)
        .style(small(tokens))
        .on_press_maybe(on_press)
        .boxed()
}

/// The face of a list row that is a button: the `selected` fill when
/// `selected`, the `hover` token under the pointer, else bare; ink in the
/// text token; the small corner. It is the table's
/// [`super::table::RowFace::MenuItem`] face.
pub fn list_row(
    tokens: &ThemeTokens,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    super::table::face_style(tokens, super::table::RowFace::MenuItem, selected)
}

/// An accent text link ("Edit in Sketch"): accent text on no fill, the soft
/// accent behind it while hovered or pressed, no edge.
pub fn wash_link(tokens: &ThemeTokens) -> impl Fn(&Theme, button::Status) -> button::Style + use<> {
    let r = resolve(tokens);
    // A text action's hover keeps the copper wash (#3245 ruling 4).
    // ast-grep-ignore: no-copper-wash
    let (ink, hover) = (r.accent_text, r.accent_soft);
    move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        text_color: ink,
        ..button::Style::default()
    }
}

/// A bare button that takes `fill` only while hovered, not while pressed
/// (a section head).
pub fn hover_fill(fill: Color) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered).then_some(Background::Color(fill)),
        ..button::Style::default()
    }
}

/// A bare row button that takes `fill` while hovered or pressed, keeping
/// the button's own ink and no edge.
pub fn hover_press_fill(fill: Color) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(fill)),
        border: Border::default(),
        ..button::Style::default()
    }
}

/// A bare button on `pick(theme)` at `alpha` (a row that is itself a
/// warning).
pub fn tint_by(
    pick: fn(&Theme) -> Color,
    alpha: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, _: button::Status| button::Style {
        background: Some(Background::Color(pick(theme).scale_alpha(alpha))),
        ..button::Style::default()
    }
}

/// A bare button in `ink`: no fill, no edge, the same at every status (a
/// glyph or a link inside a chip).
pub fn flat_ink(ink: Color) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| button::Style {
        background: None,
        text_color: ink,
        ..button::Style::default()
    }
}

/// A bare row button: `lit` paints it `tint`, else a hover (not a press)
/// paints `hover`; the ink stays the button's own.
pub fn lit_row(
    lit: bool,
    tint: Color,
    hover: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: if lit {
            Some(Background::Color(tint))
        } else {
            matches!(status, button::Status::Hovered).then_some(Background::Color(hover))
        },
        ..button::Style::default()
    }
}

/// `base` that, while `on`, takes `fill` and `ink` inside its own edge (a
/// tool button whose popover is open).
pub fn lit(
    base: impl Fn(&Theme, button::Status) -> button::Style + 'static,
    on: bool,
    fill: Color,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, status: button::Status| {
        let mut style = base(theme, status);
        if on {
            style.background = Some(Background::Color(fill));
            style.text_color = ink;
        }
        style
    }
}

#[cfg(test)]
mod lit_tests {
    use super::*;

    #[test]
    fn a_lit_row_takes_the_tint_before_the_hover() {
        let at = |lit, status| lit_row(lit, Color::WHITE, Color::BLACK)(&Theme::Dark, status);
        assert_eq!(
            at(true, button::Status::Active).background,
            Some(Background::Color(Color::WHITE))
        );
        assert_eq!(
            at(false, button::Status::Hovered).background,
            Some(Background::Color(Color::BLACK))
        );
        assert_eq!(at(false, button::Status::Pressed).background, None);
    }

    #[test]
    fn a_lit_button_keeps_its_edge_and_a_flat_one_has_none() {
        let edged = |_: &Theme, _: button::Status| button::Style {
            border: Border {
                width: 1.0,
                ..Border::default()
            },
            ..button::Style::default()
        };
        let on = lit(edged, true, Color::WHITE, Color::BLACK)(&Theme::Dark, button::Status::Active);
        assert_eq!(on.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(on.text_color, Color::BLACK);
        assert_eq!(on.border.width, 1.0);
        let flat = flat_ink(Color::WHITE)(&Theme::Dark, button::Status::Hovered);
        assert_eq!((flat.background, flat.text_color), (None, Color::WHITE));
        let still = flat_ink(Color::WHITE)(&Theme::Dark, button::Status::Active);
        assert_eq!((still.background, still.text_color), (None, Color::WHITE));
    }
}

#[cfg(test)]
mod footprint_properties_tests {
    use super::*;

    /// A hover-only fill is bare at rest; a tint is bare but for its fill.
    #[test]
    fn the_hover_fill_shows_only_under_the_pointer() {
        let f = hover_fill(Color::WHITE);
        assert!(f(&Theme::Dark, button::Status::Active).background.is_none());
        assert!(
            f(&Theme::Dark, button::Status::Hovered)
                .background
                .is_some()
        );
        let t = tint_by(|_| Color::WHITE, 0.5)(&Theme::Dark, button::Status::Active);
        assert_eq!(
            t.background,
            Some(Background::Color(Color::WHITE.scale_alpha(0.5)))
        );
    }

    /// The fill-only row lights on hover and press and is bare at rest.
    #[test]
    fn a_fill_row_lights_only_when_hovered_or_pressed() {
        let face = |s| hover_press_fill(Color::WHITE)(&Theme::Dark, s).background;
        assert_eq!(
            face(button::Status::Pressed),
            Some(Background::Color(Color::WHITE))
        );
        assert_eq!(face(button::Status::Active), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::root_size;
    use iced::Widget as _;
    use signex_types::theme::{ThemeId, theme_tokens};

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

    /// A toolbar tool is a bordered `.btn.sm`: 22 px high in both themes,
    /// hugging its label rather than filling the bar.
    #[test]
    fn a_small_face_is_the_small_height_and_hugs_its_label() {
        for id in THEMES {
            let t = theme_tokens(id);
            let face = signex_widgets::text(signex_i18n::UserText::new("Remove selection"));
            let el = small_face(&t, face.boxed(), Some(()));
            let s = root_size(el, iced::Size::new(600.0, 100.0));
            assert!(
                (s.height - metrics::BUTTON_SMALL_HEIGHT).abs() < 0.5,
                "{id:?} {s:?}"
            );
            assert!(s.width < 300.0, "{id:?} {s:?}");
            let style = active(small(&t));
            assert_ne!(style.border.width, 0.0, "{id:?}: bordered");
        }
    }

    /// #3844: a small kit button's label is drawn centred in its 22 px, not
    /// against the top edge, in both themes (the ink of "Clear", which has
    /// no descender).
    #[test]
    fn a_small_buttons_label_is_centred_in_it() {
        use crate::layout_probe::{
            draw_pixels, find, frame_around, ink_offset, lay_out_frames, lay_out_texts,
        };
        let window = iced::Size::new(600.0, 100.0);
        for id in THEMES {
            let t = theme_tokens(id);
            let el = || {
                small_labelled(
                    signex_i18n::UserText::new("Clear").into(),
                    small(&t),
                    Some(()),
                )
            };
            let label = find(&lay_out_texts(el(), window), "Clear").bounds;
            let frame = frame_around(&lay_out_frames(el(), window), label);
            assert!(
                (frame.height - metrics::BUTTON_SMALL_HEIGHT).abs() < 0.5,
                "{id:?} {frame:?}"
            );
            let pixels = draw_pixels(el(), window);
            let cols = label.x.ceil() as usize..(label.x + label.width) as usize;
            let off = ink_offset(&pixels, window.width as usize, frame, cols);
            assert!(off.abs() <= 1.0, "{id:?}: {off} px off centre");
        }
    }

    fn active<F: Fn(&Theme, button::Status) -> button::Style>(style: F) -> button::Style {
        style(&Theme::Dark, button::Status::Active)
    }

    /// A list row is bare at rest, washed under the pointer, and on the
    /// `selected` fill when selected, always at the small corner.
    #[test]
    fn a_list_row_is_bare_hovered_or_selected() {
        for id in THEMES {
            let t = theme_tokens(id);
            let rest = active(list_row(&t, false));
            assert_eq!(rest.background, None, "{id:?}");
            assert_eq!(rest.border.radius, Radii::GRAPHITE.small.into(), "{id:?}");
            let hot = list_row(&t, false)(&Theme::Dark, button::Status::Hovered);
            assert_eq!(hot.background, fill(ti(t.hover)), "{id:?}");
            let on = list_row(&t, true)(&Theme::Dark, button::Status::Hovered);
            assert_eq!(
                on.background,
                fill(signex_widgets::theme_ext::selected(&t)),
                "{id:?}"
            );
            assert_eq!(on.text_color, ti(t.text), "{id:?}");
        }
    }

    /// A selected option card takes the `selected` fill and ink with a
    /// neutral `ink4` edge whatever the pointer does; an unselected one is a
    /// field box whose hover washes it and strengthens its edge.
    #[test]
    fn an_option_card_is_selected_or_a_field_box() {
        for id in THEMES {
            let t = theme_tokens(id);
            let r = resolve(&t);
            let on = active(option(&t, true));
            assert_eq!(on.background, fill(r.selected), "{id:?}");
            assert_eq!(on.text_color, r.selected_ink, "{id:?}");
            assert_eq!(on.border.color, r.ink4, "{id:?}");
            let on_hover = option(&t, true)(&Theme::Dark, button::Status::Hovered);
            assert_eq!(on_hover.background, fill(r.selected), "{id:?}");
            let off = active(option(&t, false));
            assert_eq!(off.background, fill(r.field), "{id:?}");
            assert_eq!(off.border.color, r.line_soft, "{id:?}");
            assert_eq!(off.border.width, metrics::BUTTON_BORDER, "{id:?}");
            let off_hover = option(&t, false)(&Theme::Dark, button::Status::Hovered);
            assert_eq!(
                off_hover.background,
                fill(tokens::hover_overlay(&t)),
                "{id:?}"
            );
            assert_eq!(off_hover.border.color, r.line_strong, "{id:?}");
        }
        assert_eq!(active(bare), button::Style::default());
    }

    /// The primary fill is the `primary` token (near black on light, near
    /// white on dark), not the copper accent.
    #[test]
    fn primary_fills_with_the_primary_token_not_the_accent() {
        for id in THEMES {
            let t = theme_tokens(id);
            let r = resolve(&t);
            let s = active(primary(&t));
            assert_eq!(s.background, fill(r.primary), "{id:?}");
            assert_eq!(s.text_color, r.primary_ink, "{id:?}");
            assert_ne!(r.primary, ti(t.accent), "{id:?}");
            assert_eq!(s.border.radius, Radii::GRAPHITE.button.into(), "{id:?}");
        }
        let light = resolve(&theme_tokens(ThemeId::GraphiteLight)).primary;
        let dark = resolve(&theme_tokens(ThemeId::GraphiteDark)).primary;
        assert!(light.r < 0.2, "light primary is near black");
        assert!(dark.r > 0.8, "dark primary is near white");
    }

    /// #4171: small primary is primary's fill and ink in every state, at
    /// small's radius; primary keeps the button radius.
    #[test]
    fn small_primary_has_primarys_fill_and_smalls_radius() {
        for id in THEMES {
            let t = theme_tokens(id);
            for status in [
                button::Status::Active,
                button::Status::Hovered,
                button::Status::Pressed,
                button::Status::Disabled,
            ] {
                let s = small_primary(&t)(&Theme::Dark, status);
                let p = primary(&t)(&Theme::Dark, status);
                assert_eq!(s.background, p.background, "{id:?} {status:?}");
                assert_eq!(s.text_color, p.text_color, "{id:?} {status:?}");
                let sm = small(&t)(&Theme::Dark, status);
                assert_eq!(s.border.radius, sm.border.radius, "{id:?} {status:?}");
                assert_eq!(s.border.width, 0.0, "{id:?} {status:?}: no edge");
            }
            let s = active(small_primary(&t));
            assert_eq!(s.background, fill(resolve(&t).primary), "{id:?}");
            assert_eq!(s.border.radius, Radii::GRAPHITE.small.into(), "{id:?}");
            assert_eq!(
                active(primary(&t)).border.radius,
                Radii::GRAPHITE.button.into(),
                "{id:?}: primary unchanged"
            );
        }
        assert_ne!(Radii::GRAPHITE.small, Radii::GRAPHITE.button);
    }

    /// Secondary is the field fill with a border-token edge at the button
    /// radius; small keeps the fill and takes the small radius.
    #[test]
    fn secondary_and_small_are_field_filled_and_bordered() {
        for id in THEMES {
            let t = theme_tokens(id);
            let r = resolve(&t);
            let s = active(secondary(&t));
            assert_eq!(s.background, fill(r.field), "{id:?}");
            assert_eq!(s.border.width, metrics::BUTTON_BORDER, "{id:?}");
            assert_eq!(s.border.color, ti(t.border), "{id:?}");
            assert_eq!(s.border.radius, Radii::GRAPHITE.button.into(), "{id:?}");
            let sm = active(small(&t));
            assert_eq!(sm.background, fill(r.field), "{id:?}");
            assert_eq!(sm.border.radius, Radii::GRAPHITE.small.into(), "{id:?}");
            let hot = secondary(&t)(&Theme::Dark, button::Status::Hovered);
            assert_ne!(hot.background, s.background, "{id:?}");
        }
    }

    /// #4153: a field-faced button at rest is the field frame (its fill,
    /// border hairline and control radius); hover washes the fill.
    #[test]
    fn a_field_faced_button_rests_as_the_field_frame() {
        for id in THEMES {
            let t = theme_tokens(id);
            let s = active(field_faced(&t));
            let frame = crate::styles::field(&t, false)(&Theme::Dark);
            assert_eq!(s.background, frame.background, "{id:?}");
            assert_eq!(s.border, frame.border, "{id:?}");
            assert_eq!(s.border.width, metrics::FIELD_BORDER, "{id:?}");
            assert_eq!(s.border.radius, Radii::GRAPHITE.control.into(), "{id:?}");
            let hot = field_faced(&t)(&Theme::Dark, button::Status::Hovered);
            assert_ne!(hot.background, s.background, "{id:?}");
        }
    }

    /// Ghost and link have no fill or edge at rest; link reads in the accent
    /// text ink, ghost in the body ink.
    #[test]
    fn ghost_and_link_are_borderless_at_rest() {
        for id in THEMES {
            let t = theme_tokens(id);
            let g = active(ghost(&t));
            let l = active(link(&t));
            assert!(g.background.is_none() && l.background.is_none(), "{id:?}");
            assert_eq!(g.border.width, 0.0, "{id:?}");
            assert_eq!(l.border.width, 0.0, "{id:?}");
            assert_eq!(l.text_color, resolve(&t).accent_text, "{id:?}");
            assert_eq!(g.text_color, ti(t.text), "{id:?}");
            let hot = ghost(&t)(&Theme::Dark, button::Status::Hovered);
            assert!(hot.background.is_some(), "{id:?}");
        }
    }

    /// Danger at rest is the field fill with ink text and a faint error edge;
    /// hover takes the soft error fill and the full edge.
    #[test]
    fn danger_is_quiet_at_rest_and_soft_red_on_hover() {
        for id in THEMES {
            let t = theme_tokens(id);
            let r = resolve(&t);
            let s = active(danger(&t));
            assert_eq!(s.background, fill(r.field), "{id:?}");
            assert_eq!(s.text_color, ti(t.text), "{id:?}");
            assert_eq!(s.border.color.a, DANGER_EDGE_ALPHA, "{id:?}");
            let hot = danger(&t)(&Theme::Dark, button::Status::Hovered);
            assert_ne!(hot.background, s.background, "{id:?}");
            assert_eq!(hot.border.color, tokens::danger(&t), "{id:?}");
        }
    }

    /// A disabled primary is the primary faded to 45 %: still filled, never
    /// an outline.
    #[test]
    fn disabled_primary_is_a_faded_fill() {
        for id in THEMES {
            let t = theme_tokens(id);
            let live = active(primary(&t));
            let off = primary(&t)(&Theme::Dark, button::Status::Disabled);
            assert!(off.background.is_some(), "{id:?}");
            assert_ne!(off.background, live.background, "{id:?}");
            assert_ne!(off.text_color, live.text_color, "{id:?}");
        }
    }

    /// Heights and padding are the mockup's: 26 px / 0 10 and 22 px / 0 8.
    #[test]
    fn sizes_match_the_mockup() {
        let regular = size(false);
        assert_eq!(regular.height, Length::Fixed(26.0));
        assert_eq!(regular.padding, Padding::from([0.0, 10.0]));
        let sm = size(true);
        assert_eq!(sm.height, Length::Fixed(22.0));
        assert_eq!(sm.padding, Padding::from([0.0, 8.0]));
    }
}

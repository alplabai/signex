//! The search field of mockup v16's `.field`: the field frame, a leading
//! search icon, then a bare input. 26px high, 0 8 padding, 6px between the
//! icon and the input.

use iced::widget::{container, row, svg};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme, Widget as _};
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::{Label, text_input};

use super::metrics::{FIELD_GAP, FIELD_HEIGHT, FIELD_PAD_X, SEARCH_ICON};
use crate::styles::tokens::{resolve, selection_tint};
use crate::styles::{TypeScale, field, ti};

const TS: TypeScale = TypeScale::DEFAULT;

/// A search field: `placeholder` while `value` is empty, `on_input` on every
/// edit and `on_submit` on Enter. `value` is a `&str` or an owned `String`.
pub fn search_field<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    placeholder: impl Into<Label<'a>>,
    value: impl iced::advanced::text::IntoFragment<'a>,
    on_input: impl Fn(String) -> M + 'a,
    on_submit: Option<M>,
) -> Element<'a, M> {
    search_field_enabled(tokens, placeholder, value, true, on_input, on_submit)
}

/// [`search_field`] that takes no input while `enabled` is false: it draws
/// the same, and sends nothing.
pub fn search_field_enabled<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    placeholder: impl Into<Label<'a>>,
    value: impl iced::advanced::text::IntoFragment<'a>,
    enabled: bool,
    on_input: impl Fn(String) -> M + 'a,
    on_submit: Option<M>,
) -> Element<'a, M> {
    search_field_in(
        tokens,
        &SearchLook::KIT,
        placeholder,
        value,
        enabled,
        on_input,
        on_submit,
    )
}

/// The measures and glyph of a search field. A panel that keeps another look
/// starts from [`SearchLook::KIT`] and sets what differs.
#[derive(Debug, Clone)]
pub struct SearchLook {
    /// Side of the glyph's box.
    pub icon: f32,
    /// Padding at the frame's left.
    pub pad_left: f32,
    /// Padding at the frame's right.
    pub pad_right: f32,
    /// Room between the glyph and the input.
    pub gap: f32,
    /// Padding at the input's left and right.
    pub input_pad_x: f32,
    /// Height of the field.
    pub height: f32,
    /// Width of the field.
    pub width: Length,
    /// The glyph in front of the input; the search icon when `None`.
    pub glyph: Option<svg::Handle>,
    /// The input's widget id, for a key that focuses it; none by default.
    pub id: Option<&'static str>,
}

impl SearchLook {
    /// The mockup field: 14 px icon, 8 px padding, 6 px gap, 26 px high, as
    /// wide as the room it has, the search icon, an input with no padding.
    pub const KIT: Self = Self {
        icon: SEARCH_ICON,
        pad_left: FIELD_PAD_X,
        pad_right: FIELD_PAD_X,
        gap: FIELD_GAP,
        input_pad_x: 0.0,
        height: FIELD_HEIGHT,
        width: Length::Fill,
        glyph: None,
        id: None,
    };
}

/// [`search_field_enabled`] in `look`.
pub fn search_field_in<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    look: &SearchLook,
    placeholder: impl Into<Label<'a>>,
    value: impl iced::advanced::text::IntoFragment<'a>,
    enabled: bool,
    on_input: impl Fn(String) -> M + 'a,
    on_submit: Option<M>,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let (ink, muted) = (ti(tokens.text), r.ink4);
    // The text input's selection highlight, which the rule allows (not a row or selected state).
    // ast-grep-ignore: no-copper-wash
    let selection = selection_tint(tokens);
    let mut input = text_input(placeholder, value);
    if let Some(id) = look.id {
        input = input.id(iced::widget::Id::new(id));
    }
    let input = input
        .on_input_maybe(enabled.then_some(on_input))
        .on_submit_maybe(on_submit.filter(|_| enabled))
        .padding(super::inset::horizontal(look.input_pad_x))
        .size(TS.body)
        .width(Length::Fill)
        .style(move |_: &Theme, _| iced::widget::text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder: muted,
            value: ink,
            selection,
        });
    let glyph = look
        .glyph
        .clone()
        .unwrap_or_else(|| crate::icons::icon_chrome_search(ThemeId::GraphiteDark));
    let icon = svg(glyph)
        .width(look.icon)
        .height(look.icon)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(muted),
            ..Default::default()
        });
    container(
        row![icon, input]
            .spacing(look.gap)
            .align_y(Alignment::Center),
    )
    .padding(Padding {
        left: look.pad_left,
        right: look.pad_right,
        ..Padding::ZERO
    })
    .width(look.width)
    .center_y(Length::Fixed(look.height))
    .style(field(tokens, false))
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{draw_pixels, lay_out_inputs};
    use signex_i18n::UserText;
    use signex_types::theme::theme_tokens;

    const WINDOW: iced::Size = iced::Size::new(200.0, 40.0);

    fn view<'a>(t: &ThemeTokens) -> Element<'a, ()> {
        search_field(t, UserText::new("Search"), "", |_| (), None)
    }

    /// The input starts after the padding, the icon and the gap: the icon's
    /// room is there, 26px field height included.
    #[test]
    fn the_input_sits_after_the_icon() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let inputs = lay_out_inputs(view(&t), WINDOW);
            let input = &inputs[0];
            let lead = FIELD_PAD_X + SEARCH_ICON + FIELD_GAP;
            assert!(input.bounds.x >= lead - 0.5, "{id:?} {input:?}");
            assert_eq!(input.text, "Search", "{id:?}");
            let size = crate::layout_probe::root_size(view(&t), WINDOW);
            assert!((size.height - 26.0).abs() < 0.5, "{id:?} {size:?}");
        }
    }

    /// A look sets the icon, padding, gap, height and width of the field.
    #[test]
    fn a_look_sets_the_size_of_the_field() {
        let look = SearchLook {
            icon: 20.0,
            pad_left: 12.0,
            pad_right: 12.0,
            gap: 10.0,
            height: 32.0,
            width: Length::Fixed(150.0),
            ..SearchLook::KIT
        };
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let field =
                || search_field_in(&t, &look, UserText::new("Search"), "", true, |_| (), None);
            let size = crate::layout_probe::root_size(field(), WINDOW);
            assert!((size.height - 32.0).abs() < 0.5, "{id:?} {size:?}");
            assert!((size.width - 150.0).abs() < 0.5, "{id:?} {size:?}");
            let inputs = lay_out_inputs(field(), WINDOW);
            assert!(inputs[0].bounds.x >= 12.0 + 20.0 + 10.0 - 0.5, "{id:?}");
        }
    }

    fn custom_look() -> SearchLook {
        SearchLook {
            icon: 12.0,
            pad_left: 10.0,
            pad_right: 0.0,
            gap: 0.0,
            input_pad_x: 4.0,
            height: 30.0,
            glyph: Some(crate::icons::static_glyph(
                br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="7" cy="7" r="4"/></svg>"#,
            )),
            ..SearchLook::KIT
        }
    }

    fn custom_field<'a>(t: &ThemeTokens, enabled: bool) -> Element<'a, ()> {
        search_field_in(
            t,
            &custom_look(),
            UserText::new("Find"),
            "",
            enabled,
            |_| (),
            None,
        )
    }

    /// A look with its own glyph, uneven side padding and input padding is as
    /// high as the look says, and its input box starts after the left
    /// padding, the glyph and the gap (the input's own padding is inside its
    /// box).
    #[test]
    fn the_field_takes_the_looks_measures() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let size = crate::layout_probe::root_size(custom_field(&t, true), WINDOW);
            assert!((size.height - 30.0).abs() < 0.5, "{id:?} {size:?}");
            let inputs = lay_out_inputs(custom_field(&t, true), WINDOW);
            let lead = 10.0 + 12.0 + 0.0;
            assert!(inputs[0].bounds.x >= lead - 0.5, "{id:?} {:?}", inputs[0]);
            assert!(inputs[0].bounds.x < lead + 4.0, "{id:?} {:?}", inputs[0]);
        }
    }

    /// A disabled field with a custom look lays out as the enabled one does.
    #[test]
    fn a_disabled_custom_field_keeps_the_layout() {
        let t = theme_tokens(ThemeId::GraphiteDark);
        let off = crate::layout_probe::root_size(custom_field(&t, false), WINDOW);
        let on = crate::layout_probe::root_size(custom_field(&t, true), WINDOW);
        assert_eq!(off, on);
    }

    /// A disabled field lays out as the enabled one does.
    #[test]
    fn a_disabled_field_keeps_the_same_layout() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let off = search_field_enabled(&t, UserText::new("Search"), "", false, |_| (), None);
            let off_size = crate::layout_probe::root_size(off, WINDOW);
            let on_size = crate::layout_probe::root_size(view(&t), WINDOW);
            assert_eq!(off_size, on_size, "{id:?}");
            let off = search_field_enabled(&t, UserText::new("Search"), "", false, |_| (), None);
            let inputs = lay_out_inputs(off, WINDOW);
            assert_eq!(inputs[0].text, "Search", "{id:?}");
        }
    }

    /// The icon is drawn: some pixel in its box differs from the field fill.
    #[test]
    fn the_icon_is_drawn_in_its_box() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let fill = resolve(&t).field;
            let want = [fill.r, fill.g, fill.b].map(|c| (c * 255.0).round() as i32);
            let pixels = draw_pixels(view(&t), WINDOW);
            let width = WINDOW.width as usize;
            let (x0, y0) = (FIELD_PAD_X as usize + 1, 6);
            let drawn = (y0..y0 + SEARCH_ICON as usize).any(|y| {
                (x0..x0 + SEARCH_ICON as usize).any(|x| {
                    let at = (y * width + x) * 4;
                    (0..3).any(|c| (pixels[at + c] as i32 - want[c]).abs() > 24)
                })
            });
            assert!(drawn, "{id:?}: no icon pixels");
        }
    }
}

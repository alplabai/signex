//! A search field whose measures and glyph the caller sets: the field frame,
//! a leading glyph, a bare input. [`super::search_field`] is the kit's own
//! look; this one is for a panel that keeps another.

use iced::widget::{container, row, svg};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text_input};

use crate::styles::tokens::{resolve, selection_tint};
use crate::styles::{TypeScale, field, ti};

const TS: TypeScale = TypeScale::DEFAULT;

/// The measures of a search field, in pixels.
#[derive(Debug, Clone)]
pub struct SearchFieldLook {
    /// Height of the field frame.
    pub height: f32,
    /// Padding at the frame's left.
    pub pad_left: f32,
    /// Padding at the frame's right.
    pub pad_right: f32,
    /// Side of the glyph's box.
    pub glyph_size: f32,
    /// Room between the glyph and the input.
    pub glyph_gap: f32,
    /// Padding at the input's left and right.
    pub input_pad_x: f32,
    /// The glyph drawn in front of the input.
    pub glyph: svg::Handle,
}

/// A search field in `look`. It takes no input and sends nothing while
/// `enabled` is false, and draws the same.
pub fn search_field_looking<'a, M: Clone + 'a>(
    tokens: &ThemeTokens,
    look: &SearchFieldLook,
    placeholder: impl Into<Label<'a>>,
    value: impl iced::advanced::text::IntoFragment<'a>,
    enabled: bool,
    on_input: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let muted = resolve(tokens).ink4;
    let ink = ti(tokens.text);
    // The text input's selection highlight, which the rule allows (not a row or selected state).
    // ast-grep-ignore: no-copper-wash
    let selection = selection_tint(tokens);
    let input = text_input(placeholder, value)
        .on_input_maybe(enabled.then_some(on_input))
        .size(TS.body)
        .padding(super::inset::horizontal(look.input_pad_x))
        .width(Length::Fill)
        .style(move |_: &Theme, _| iced::widget::text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder: muted,
            value: ink,
            selection,
        });
    let glyph = svg(look.glyph.clone())
        .width(look.glyph_size)
        .height(look.glyph_size)
        .style(move |_: &Theme, _| svg::Style {
            color: Some(muted),
            ..Default::default()
        });
    container(
        row![glyph, input]
            .spacing(look.glyph_gap)
            .align_y(Alignment::Center),
    )
    .padding(Padding {
        left: look.pad_left,
        right: look.pad_right,
        ..Padding::ZERO
    })
    .width(Length::Fill)
    .center_y(Length::Fixed(look.height))
    .style(field(tokens, false))
    .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{lay_out_inputs, root_size};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    const WINDOW: iced::Size = iced::Size::new(200.0, 60.0);

    fn look() -> SearchFieldLook {
        SearchFieldLook {
            height: 30.0,
            pad_left: 10.0,
            pad_right: 0.0,
            glyph_size: 12.0,
            glyph_gap: 0.0,
            input_pad_x: 4.0,
            glyph: crate::icons::static_glyph(
                br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="7" cy="7" r="4"/></svg>"#,
            ),
        }
    }

    fn field_of<'a>(t: &ThemeTokens, enabled: bool) -> Element<'a, ()> {
        search_field_looking(t, &look(), UserText::new("Find"), "", enabled, |_| ())
    }

    /// The field is as high as the look says, and the input starts after
    /// the left padding, the glyph and the input's own padding.
    #[test]
    fn the_field_takes_the_looks_measures() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            let size = root_size(field_of(&t, true), WINDOW);
            assert!((size.height - 30.0).abs() < 0.5, "{id:?} {size:?}");
            let inputs = lay_out_inputs(field_of(&t, true), WINDOW);
            let lead = 10.0 + 12.0 + 4.0;
            assert!(inputs[0].bounds.x >= lead - 0.5, "{id:?} {:?}", inputs[0]);
            assert!(inputs[0].bounds.x < lead + 4.0, "{id:?} {:?}", inputs[0]);
        }
    }

    /// A disabled field lays out as the enabled one does.
    #[test]
    fn a_disabled_field_keeps_the_layout() {
        let t = theme_tokens(ThemeId::GraphiteDark);
        let off = root_size(field_of(&t, false), WINDOW);
        let on = root_size(field_of(&t, true), WINDOW);
        assert_eq!(off, on);
    }
}

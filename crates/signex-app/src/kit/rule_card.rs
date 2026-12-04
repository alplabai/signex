//! A rule card (mockup row 223's `.gcard`): the rule's name and its value in
//! the mono face on the first line, where it comes from in a caption under
//! it, and an arrow that opens it where it is edited. A context card (a
//! rule that applies only in another mode, `.gcard.ctx`) has a dashed edge.

use iced::font::Weight;
use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{Column, Row, container, svg};
use iced::{Alignment, Element, Font, Length, Padding, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use super::card;
use super::icon_button::icon_button;
use super::metrics::{
    RULE_CARD_LINE_GAP, RULE_CARD_PAD_LEFT, RULE_CARD_PAD_RIGHT, RULE_CARD_PAD_Y,
};
use crate::styles::tokens::resolve;
use crate::styles::{DashedOutline, Spacing, TypeScale, dashed_frame, ti};

const TS: TypeScale = TypeScale::DEFAULT;

/// What a rule card shows.
pub struct RuleCard<'a, M> {
    pub name: Label<'a>,
    pub value: Label<'a>,
    pub source: Label<'a>,
    /// A context card: dashed, not a rule this route uses.
    pub is_context: bool,
    /// The arrow's message: open the rule where it is edited.
    pub on_open: Option<M>,
    /// The arrow's glyph.
    pub open_glyph: svg::Handle,
}

/// Padding inside a rule card.
pub fn padding() -> Padding {
    Padding {
        top: RULE_CARD_PAD_Y,
        bottom: RULE_CARD_PAD_Y,
        left: RULE_CARD_PAD_LEFT,
        right: RULE_CARD_PAD_RIGHT,
    }
}

/// The dashed edge of a context card.
pub fn context_outline(tokens: &ThemeTokens) -> DashedOutline {
    card::dashed_outline(tokens)
}

/// The card, full width.
pub fn rule_card<'a, M: Clone + 'a>(tokens: &ThemeTokens, spec: RuleCard<'a, M>) -> Element<'a, M> {
    let r = resolve(tokens);
    let name = text(spec.name)
        .size(TS.body)
        .color(ti(tokens.text))
        .font(Font {
            weight: Weight::Medium,
            ..signex_widgets::ui_font::regular()
        })
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End);
    let value = text(spec.value)
        .size(TS.body)
        .font(crate::fonts::iced_font_for_family(
            crate::fonts::CHROME_MONO_FONT,
        ))
        .color(ti(tokens.text))
        .wrapping(Wrapping::None);
    let first = Row::<Element<'a, M>>::new()
        .spacing(Spacing::DEFAULT.s)
        .align_y(Alignment::Center)
        .push(container(name).width(Length::Fill).clip(true).boxed())
        .push(value.boxed())
        .push(icon_button(tokens, spec.open_glyph, spec.on_open));
    let source = text(spec.source)
        .size(TS.caption)
        .color(r.ink4)
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End);
    let body = Column::<Element<'a, M>>::new()
        .spacing(RULE_CARD_LINE_GAP)
        .width(Length::Fill)
        .push(first.boxed())
        .push(source.boxed());
    let inner = container(body).padding(padding()).width(Length::Fill);
    if spec.is_context {
        dashed_frame(inner.boxed(), context_outline(tokens))
    } else {
        inner.style(card::style(tokens)).boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_probe::{find, lay_out_texts};
    use signex_i18n::UserText;
    use signex_types::theme::{ThemeId, theme_tokens};

    fn glyph() -> svg::Handle {
        svg::Handle::from_memory(&b"<svg xmlns='http://www.w3.org/2000/svg'/>"[..])
    }

    /// The name and the value share the first line, the source sits under
    /// them, plain or as a context card, in both Graphite themes.
    #[test]
    fn the_value_shares_the_first_line_and_the_source_sits_under_it() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let t = theme_tokens(id);
            for is_context in [false, true] {
                let card = rule_card(
                    &t,
                    RuleCard {
                        name: UserText::new("Width").into(),
                        value: UserText::new("0.200 mm").into(),
                        source: UserText::new("Physical · net class I2C").into(),
                        is_context,
                        on_open: Some(()),
                        open_glyph: glyph(),
                    },
                );
                let laid = lay_out_texts(card, iced::Size::new(300.0, 80.0));
                let (name, value) = (find(&laid, "Width"), find(&laid, "0.200 mm"));
                let source = find(&laid, "Physical · net class I2C");
                assert!(value.bounds.x > name.bounds.x, "{id:?}");
                assert!((value.bounds.y - name.bounds.y).abs() < 2.0, "{id:?}");
                assert!(source.bounds.y > name.bounds.y, "{id:?}");
            }
        }
    }
}

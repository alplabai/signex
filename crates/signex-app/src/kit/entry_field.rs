//! A one-line entry field (#3505): an optional leading glyph, then a
//! borderless input on the Graphite field frame, accent-framed while
//! `focused`. Enter runs `on_submit`; an `id` lets `update` focus it.

use iced::widget::{Row, container};
use iced::{Alignment, Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_i18n::Localized;
use signex_types::theme::ThemeTokens;
use signex_widgets::text_input;

use crate::styles::{ChromeMetrics, Spacing, TypeScale, field, ti, tinted_glyph, tokens::resolve};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// What the field shows and sends.
pub(crate) struct EntryField<'a, M> {
    pub glyph: Option<&'static [u8]>,
    pub placeholder: Localized,
    pub value: &'a str,
    pub on_input: Box<dyn Fn(String) -> M + 'a>,
    pub on_submit: Option<M>,
    pub id: Option<iced::widget::Id>,
    pub focused: bool,
}

pub(crate) fn entry_field<'a, M: Clone + 'a>(
    entry: EntryField<'a, M>,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    let r = resolve(tokens);
    let (ink, placeholder) = (ti(tokens.text), r.ink4);
    let selection = Color {
        a: 0.4,
        ..ti(tokens.accent)
    };
    let mut input = text_input(entry.placeholder, entry.value)
        .on_input(entry.on_input)
        .on_submit_maybe(entry.on_submit)
        .padding([SP.xs, SP.s])
        .size(TS.body)
        .width(Length::Fill)
        .style(move |_: &Theme, _| iced::widget::text_input::Style {
            background: Background::Color(Color::TRANSPARENT),
            border: Border::default(),
            placeholder,
            value: ink,
            selection,
        });
    if let Some(id) = entry.id {
        input = input.id(id);
    }
    let mut line = Row::new().spacing(SP.xs).align_y(Alignment::Center);
    if let Some(glyph) = entry.glyph {
        line = line.push(tinted_glyph(
            crate::icons::static_glyph(glyph),
            TS.body,
            r.ink4,
        ));
    }
    container(line.push(input.boxed()))
        .padding([0.0, SP.s])
        .width(Length::Fill)
        .center_y(Length::Fixed(ChromeMetrics::DEFAULT.field))
        .style(field(tokens, entry.focused))
        .boxed()
}

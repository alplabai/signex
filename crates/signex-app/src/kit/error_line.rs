//! An error line under a field (mockup #m231's `.errl`, #3522 W5): a bold
//! title, the message in mono error ink after it, and an optional note in
//! the faint ink under them. A drawing only; it takes no input.

use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container};
use iced::{Element, Length, Widget as _};
use signex_types::theme::ThemeTokens;
use signex_widgets::{Label, text};

use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};

const SP: Spacing = Spacing::DEFAULT;
const TS: TypeScale = TypeScale::DEFAULT;

/// `title` ("JSON error"), then `message` ("line 5, column 5: …"), then
/// `note` under them.
pub fn error_line<'a, M: 'a>(
    tokens: &ThemeTokens,
    title: impl Into<Label<'a>>,
    message: impl Into<Label<'a>>,
    note: Option<Label<'a>>,
) -> Element<'a, M> {
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let bold = iced::Font {
        weight: iced::font::Weight::Semibold,
        ..signex_widgets::ui_font::regular()
    };
    let head = Row::<Element<'a, M>>::new()
        .spacing(SP.xs)
        .push(
            text(title)
                .size(TS.caption)
                .color(ti(tokens.text))
                .font(bold)
                .boxed(),
        )
        .push(
            text(message)
                .size(TS.caption)
                .color(ti(tokens.error))
                .font(mono)
                .wrapping(Wrapping::WordOrGlyph)
                .boxed(),
        );
    let mut body = Column::<Element<'a, M>>::new()
        .spacing(SP.xs)
        .push(head.wrap().boxed());
    if let Some(note) = note {
        body = body.push(
            text(note)
                .size(TS.caption)
                .color(resolve(tokens).ink4)
                .boxed(),
        );
    }
    container(body)
        .padding([SP.xs, SP.l])
        .width(Length::Fill)
        .boxed()
}

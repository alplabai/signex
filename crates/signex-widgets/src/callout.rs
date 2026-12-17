//! A note in a dialog body or a panel: a tone glyph in the tone's ink, then
//! the message in the body ink, on the tone's soft fill at the button
//! radius. The app kit's `kit::callout` picks the glyph and the tone colours
//! and draws it with [`callout`], so there is one callout.

use iced::widget::{Row, container, svg};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Theme, Widget};
use signex_types::theme::ThemeTokens;

use crate::theme_ext::{self, LINE_HEIGHT, Radii, Spacing, TypeScale, chrome_px};
use crate::{Label, text};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Horizontal padding of a callout (10 px at the 12 px base).
pub const PAD_X: f32 = chrome_px(10.0 * 11.0 / 12.0);

/// The padding of a callout: `SP.m` above and below, [`PAD_X`] at the
/// sides.
pub fn padding() -> Padding {
    Padding::from([SP.m, PAD_X])
}

/// Side of the glyph: one body line, so it sits on the first line.
pub fn glyph_side() -> f32 {
    TS.body * LINE_HEIGHT
}

/// The ground of a callout: `fill` at the button radius, no edge.
pub fn ground(fill: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: Radii::GRAPHITE.button.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The callout: `glyph` in the tone's `ink`, one body line tall, then
/// `message` in the body ink, on the tone's soft `fill`, across the width.
pub fn callout<'a, M: 'a>(
    glyph: svg::Handle,
    (fill, ink): (Color, Color),
    message: impl Into<Label<'a>>,
    tokens: &ThemeTokens,
) -> Element<'a, M> {
    let side = glyph_side();
    let mark = svg(glyph)
        .width(Length::Fixed(side))
        .height(Length::Fixed(side))
        .style(move |_: &Theme, _| svg::Style {
            color: Some(ink),
            ..svg::Style::default()
        });
    let line = Row::<Element<'a, M>>::new()
        .spacing(SP.m)
        .align_y(Alignment::Start)
        .push(mark.boxed())
        .push(
            text(message)
                .size(TS.body)
                .color(theme_ext::text_primary(tokens))
                .width(Length::Fill)
                .boxed(),
        );
    container(line)
        .padding(padding())
        .width(Length::Fill)
        .style(ground(fill))
        .boxed()
}

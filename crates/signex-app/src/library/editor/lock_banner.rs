//! The read-only banner of a row another user holds (#3437, mockup row 222): at
//! the top of the editor body, a lock and who is editing the row. The editor
//! opens read-only with it ([`crate::library::edit_locks::Block::Refused`]).

use iced::widget::{container, row};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use crate::library::lock_glyph::lock_glyph;
use crate::library::messages::LibraryMessage;
use crate::styles::{PillTone, Radii, Spacing, TypeScale, pill_colors};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// Side of the banner's lock glyph.
pub(super) const BANNER_ICON_SIDE: f32 = 16.0;

/// The banner naming `holder`, on the soft info fill.
pub(super) fn view<'a>(
    holder: &str,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let (fill, ink) = pill_colors(tokens, PillTone::Info);
    let line = row![
        lock_glyph(BANNER_ICON_SIDE, ink),
        text(t!(i18n, ids::EDITORS_COMPONENT_LOCK_REFUSED, "holder" => holder))
            .size(TS.body)
            .color(ink),
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center);
    container(line)
        .padding([SP.s, SP.l])
        .width(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: Radii::GRAPHITE.button.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .boxed()
}

//! The readout card over the board's top-left corner while measuring
//! (mockup row 193c): the live result while a first point is placed, else
//! the selected one. The distance (or the gap) in large type, then dX, dY
//! and Angle (or the centres), then its name and what it runs between.

use iced::font::Weight;
use iced::widget::{Row, column, row};
use iced::{Alignment, Element, Font, Widget as _};
use signex_i18n::UserText;
use signex_widgets::text;

use super::facts;
use crate::app::gerber_viewer::view::Look;
use crate::app::gerber_viewer::view::board_overlay::{self, INK, KEY, STRONG, mono};
use crate::app::gerber_viewer::{GerberViewerMsg, LengthUnit, OpenPackage};
use crate::styles::{Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// The card; `None` while not measuring or with nothing to read.
pub(in crate::app::gerber_viewer) fn readout<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    open: &OpenPackage,
) -> Option<Element<'a, GerberViewerMsg>> {
    if !open.measure.active {
        return None;
    }
    let words = facts::readout(look.i18n, unit, open)?;
    let big = text(UserText::new(words.value))
        .size(TS.title)
        .font(Font {
            weight: Weight::Semibold,
            ..mono()
        })
        .color(STRONG);
    let mut values: Row<Element<'a, GerberViewerMsg>> =
        Row::new().spacing(SP.s).align_y(Alignment::Center);
    for (name, value) in words.facts {
        values = values
            .push(text(look.t(name)).size(TS.caption).color(KEY).boxed())
            .push(
                text(UserText::new(value))
                    .size(TS.caption)
                    .font(mono())
                    .color(INK)
                    .boxed(),
            );
    }
    let named = row![
        text(UserText::new(words.tag)).size(TS.caption).color(KEY),
        text(UserText::new(words.ends)).size(TS.caption).color(INK),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    Some(board_overlay::card(
        column![big, values.boxed(), named.boxed()].spacing(SP.xs),
    ))
}

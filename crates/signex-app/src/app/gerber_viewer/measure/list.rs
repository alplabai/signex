//! The Measurements list in the right column (mockup row 193c): one row
//! per result, and for the selected one both ends with their X and Y, the
//! readout, Copy and Delete.

use iced::widget::{Column, column, container, row, scrollable};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{UserText, ids};
use signex_widgets::{button, text};

use super::MeasureMsg;
use super::facts::{Fact, facts, row_name, row_summary};
use crate::app::gerber_viewer::view::Look;
use crate::app::gerber_viewer::{GerberViewerMsg, LengthUnit, OpenPackage};
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

pub(in crate::app::gerber_viewer) fn list<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    open: &'a OpenPackage,
) -> Element<'a, GerberViewerMsg> {
    let measure = &open.measure;
    let mut rows: Column<Element<'a, GerberViewerMsg>> = column![
        text(look.t(ids::GERBER_MEASURE_TITLE))
            .size(TS.section)
            .color(resolve(look.tokens).ink3)
            .boxed()
    ]
    .spacing(SP.xs);
    if measure.items.is_empty() {
        rows = rows.push(
            text(look.t(ids::GERBER_MEASURE_EMPTY))
                .size(TS.dense)
                .color(ti(look.tokens.text_secondary))
                .boxed(),
        );
    }
    for (place, item) in measure.items.iter().enumerate() {
        let picked = measure.selected == Some(place);
        rows = rows.push(item_row(look, unit, open, place, item, picked));
        if picked {
            rows = rows.push(detail(look, unit, open, item));
        }
    }
    container(scrollable(rows.padding(SP.s)).height(Length::Fill))
        .height(Length::Fill)
        .style(crate::styles::panel_region(look.tokens))
        .boxed()
}

/// One result: its name and a line saying what it is. The selected row
/// takes the accent.
fn item_row<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    open: &OpenPackage,
    place: usize,
    item: &super::Measurement,
    picked: bool,
) -> Element<'a, GerberViewerMsg> {
    let ink = if picked {
        ti(look.tokens.accent)
    } else {
        ti(look.tokens.text)
    };
    let name = text(UserText::new(row_name(look.i18n, place)))
        .size(TS.dense)
        .color(ink);
    let summary = text(UserText::new(row_summary(look.i18n, unit, open, item)))
        .size(TS.dense)
        .color(ink)
        .width(Length::Fill);
    button(row![name.boxed(), summary.boxed()].spacing(SP.s))
        .padding([SP.xs, SP.s])
        .width(Length::Fill)
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(GerberViewerMsg::Measure(MeasureMsg::RowPicked(place)))
        .boxed()
}

/// The selected result's facts, then Copy and Delete.
fn detail<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    open: &OpenPackage,
    item: &super::Measurement,
) -> Element<'a, GerberViewerMsg> {
    let mut body: Column<Element<'a, GerberViewerMsg>> = Column::new().spacing(SP.xs);
    for (name, value) in facts(look.i18n, unit, open, item) {
        body = body.push(fact_row(look, (name, value)));
    }
    let buttons = row![
        action(look, ids::GERBER_MEASURE_COPY, MeasureMsg::CopyPressed),
        action(look, ids::GERBER_MEASURE_DELETE, MeasureMsg::DeletePressed),
    ]
    .spacing(SP.s)
    .boxed();
    container(body.push(buttons).padding(SP.s))
        .width(Length::Fill)
        .style(crate::styles::card(look.tokens))
        .boxed()
}

fn fact_row<'a>(look: Look<'a>, (name, value): Fact) -> Element<'a, GerberViewerMsg> {
    row![
        text(look.t(name))
            .size(TS.dense)
            .color(resolve(look.tokens).ink3)
            .width(Length::FillPortion(2))
            .boxed(),
        text(UserText::new(value))
            .size(TS.dense)
            .color(ti(look.tokens.text))
            .width(Length::FillPortion(3))
            .boxed(),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Start)
    .boxed()
}

fn action<'a>(
    look: Look<'a>,
    label: signex_i18n::MessageId,
    press: MeasureMsg,
) -> Element<'a, GerberViewerMsg> {
    button(text(look.t(label)).size(TS.dense))
        .padding([SP.xs, SP.s])
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(GerberViewerMsg::Measure(press))
        .boxed()
}

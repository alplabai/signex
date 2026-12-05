//! The Measurements list in the right column (mockup row 193c): a header
//! with the count and Clear all; one row per result ("M1 · Point to point"
//! over what it runs between, its value and a trash button); the note that
//! nothing is written; and for the selected result a details card with
//! Copy, both ends with their X and Y over the name of what they snapped
//! to, and the readout.

use iced::widget::{Column, Space, column, container, row, scrollable};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{Arg, UserText, ids};
use signex_widgets::{button, text};

use super::MeasureMsg;
use super::facts::{Fact, facts, row_ends, row_head, row_name, row_value};
use crate::app::gerber_viewer::view::Look;
use crate::app::gerber_viewer::view::icons::{Icon, icon};
use crate::app::gerber_viewer::{GerberViewerMsg, LengthUnit, OpenPackage};
use crate::kit::inset;
use crate::panels::graphite::hint_tooltip;
use crate::styles::tokens::resolve;
use crate::styles::{PillTone, Spacing, TypeScale, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

fn press(msg: MeasureMsg) -> GerberViewerMsg {
    GerberViewerMsg::Measure(msg)
}

pub(in crate::app::gerber_viewer) fn list<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    open: &'a OpenPackage,
) -> Element<'a, GerberViewerMsg> {
    let measure = &open.measure;
    let mut rows: Column<Element<'a, GerberViewerMsg>> =
        column![header(look, measure.items.len())].spacing(SP.xs);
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
    }
    rows = rows.push(
        text(look.t(ids::GERBER_MEASURE_KEPT))
            .size(TS.caption)
            .color(resolve(look.tokens).ink3)
            .boxed(),
    );
    let picked = measure
        .selected
        .and_then(|place| Some((place, measure.items.get(place)?)));
    if let Some((place, item)) = picked {
        rows = rows.push(detail(look, unit, open, place, item));
    }
    container(scrollable(rows.padding(SP.s)).height(Length::Fill))
        .height(Length::Fill)
        .style(crate::styles::panel_region(look.tokens))
        .boxed()
}

/// "Measurements", the count, and Clear all (greyed with none).
fn header<'a>(look: Look<'a>, count: usize) -> Element<'a, GerberViewerMsg> {
    let pill = container(text(UserText::new(count.to_string())).size(TS.caption))
        .padding(inset::horizontal(SP.xs))
        .style(crate::styles::pill(look.tokens, PillTone::Neutral));
    let clear = button(text(look.t(ids::GERBER_MEASURE_CLEAR_ALL)).size(TS.dense))
        .padding([SP.xs, SP.s])
        .style(crate::styles::ghost_button(look.tokens))
        .on_press_maybe((count > 0).then_some(press(MeasureMsg::ClearPressed)));
    row![
        text(look.t(ids::GERBER_MEASURE_TITLE))
            .size(TS.section)
            .color(resolve(look.tokens).ink3),
        pill,
        Space::new().width(Length::Fill),
        clear,
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center)
    .boxed()
}

/// One result: "M1 · Point to point" over its ends, its value, and a trash
/// button. The selected row takes the accent.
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
    let words = column![
        text(UserText::new(row_head(look.i18n, place, item)))
            .size(TS.dense)
            .color(ink),
        text(UserText::new(row_ends(look.i18n, open, item)))
            .size(TS.caption)
            .color(resolve(look.tokens).ink3),
    ]
    .width(Length::Fill);
    let value = text(UserText::new(row_value(look.i18n, unit, item)))
        .size(TS.dense)
        .color(ink);
    let face = button(row![words, value].spacing(SP.s).align_y(Alignment::Center))
        .padding([SP.xs, SP.s])
        .width(Length::Fill)
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(press(MeasureMsg::RowPicked(place)));
    let trash = button(icon(Icon::Trash, TS.body, resolve(look.tokens).ink3))
        .padding(SP.xs)
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(press(MeasureMsg::RowDeletePressed(place)));
    let trash = hint_tooltip(
        trash.boxed(),
        look.t(ids::GERBER_MEASURE_REMOVE_TIP),
        look.tokens,
        iced::widget::tooltip::Position::Left,
    );
    row![face, trash]
        .spacing(SP.xs)
        .align_y(Alignment::Center)
        .boxed()
}

/// The selected result's card: "M1 details" with Copy, then its facts.
fn detail<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    open: &OpenPackage,
    place: usize,
    item: &super::Measurement,
) -> Element<'a, GerberViewerMsg> {
    let copy = button(
        row![
            icon(Icon::Copy, TS.body, ti(look.tokens.text)),
            text(look.t(ids::GERBER_MEASURE_COPY)).size(TS.dense),
        ]
        .spacing(SP.xs)
        .align_y(Alignment::Center),
    )
    .padding([SP.xs, SP.s])
    .style(crate::styles::ghost_button(look.tokens))
    .on_press(press(MeasureMsg::CopyPressed));
    let title = look.i18n.message_plain(
        ids::GERBER_MEASURE_DETAILS,
        &[("name", Arg::from(row_name(look.i18n, place)))],
    );
    let head = row![
        text(UserText::new(title))
            .size(TS.section)
            .color(resolve(look.tokens).ink3),
        Space::new().width(Length::Fill),
        copy,
    ]
    .align_y(Alignment::Center);
    let mut body: Column<Element<'a, GerberViewerMsg>> = column![head].spacing(SP.xs);
    for fact in facts(look.i18n, unit, open, item) {
        body = body.push(fact_row(look, fact));
    }
    container(body.padding(SP.s))
        .width(Length::Fill)
        .style(crate::styles::card(look.tokens))
        .boxed()
}

/// A fact's name and value; an end's snapped name sits on the line under.
fn fact_row<'a>(look: Look<'a>, fact: Fact) -> Element<'a, GerberViewerMsg> {
    let mut value: Column<Element<'a, GerberViewerMsg>> = column![
        text(UserText::new(fact.value))
            .size(TS.dense)
            .color(ti(look.tokens.text))
    ];
    if let Some(note) = fact.note {
        value = value.push(
            text(UserText::new(note))
                .size(TS.caption)
                .color(resolve(look.tokens).ink3)
                .boxed(),
        );
    }
    row![
        text(look.t(fact.name))
            .size(TS.dense)
            .color(resolve(look.tokens).ink3)
            .width(Length::FillPortion(2))
            .boxed(),
        value.width(Length::FillPortion(3)).boxed(),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Start)
    .boxed()
}

//! The By Component list: one row per part (designator, value and
//! footprint, pin count); an expanded part lists every pin with its net, pin
//! name and sheet under a muted Pin · Net · Pin name · Sheet heading. One
//! kit table; an open part's whole block sits on the `selection` wash.

use iced::alignment::Horizontal;
use iced::widget::{Space, column, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_widgets::text;

use super::by_net::{PINS_W, inset_y, more_row, no_rows, spec};
use super::{ComponentPinRow, ComponentRow, NetInspectorMsg, NetInspectorView, SP, TS, msg};
use crate::kit::{self, TableCell, TableColumn, TableRow};
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::{ti, tokens::resolve};

/// Width of an expanded part's Pin column.
const PIN_W: f32 = TS.body * 3.0;
/// Width of an expanded part's Pin name column.
const PIN_NAME_W: f32 = TS.body * 6.0;
/// The Net and Sheet columns share what is left, three parts to two.
const NET_W: Length = Length::FillPortion(3);
const SHEET_W: Length = Length::FillPortion(2);

/// The heading row and the parts, or the no-match card.
pub(super) fn list<'a>(ctx: &'a PanelContext, view: &'a NetInspectorView) -> Element<'a, PanelMsg> {
    if view.components.is_empty() {
        return column![
            super::no_match(
                ctx,
                ids::PANELS_NET_INSPECTOR_EMPTY_PARTS,
                ids::PANELS_NET_INSPECTOR_EMPTY_PARTS_BODY,
                view.component_total,
            ),
            Space::new().width(Length::Fill).height(Length::Fill),
        ]
        .boxed();
    }
    let i18n = &*ctx.i18n;
    let columns = [
        TableColumn::new(
            t!(i18n, ids::PANELS_NET_INSPECTOR_COLUMN_PART),
            Length::FillPortion(1),
        ),
        TableColumn::new(
            t!(i18n, ids::PANELS_NET_INSPECTOR_COLUMN_VALUE_FOOTPRINT),
            Length::FillPortion(3),
        ),
        TableColumn::new(
            t!(i18n, ids::PANELS_NET_INSPECTOR_COLUMN_PINS),
            Length::Fixed(PINS_W),
        )
        .align(Horizontal::Right)
        .mono(true),
    ];
    let rows = view
        .components
        .iter()
        .map(|part| part_block(ctx, part))
        .collect();
    let table = kit::table_with(&ctx.tokens, &spec(ctx), &columns, rows, no_rows());
    super::scrolled(ctx, table)
}

/// A part row and, when expanded, its pin heading and pins; they all sit on
/// the open part's wash.
fn part_block<'a>(ctx: &'a PanelContext, part: &'a ComponentRow) -> TableRow<'a, PanelMsg> {
    let block = part_row(ctx, part);
    if !part.expanded {
        return block;
    }
    let wash = ti(ctx.tokens.selection);
    let mut children = vec![pin_heading(ctx).fill(wash)];
    for pin in &part.pin_rows {
        children.push(pin_row(ctx, pin).fill(wash));
    }
    if part.more > 0 {
        children.push(
            more_row(
                ctx,
                t!(ctx.i18n, ids::PANELS_NET_INSPECTOR_MORE_PINS, "count" => part.more),
                part.key.clone(),
            )
            .fill(wash),
        );
    }
    block.children(children).fill(wash)
}

/// A cell that fills its column and clips what does not fit.
fn clipped<'a>(content: Element<'a, PanelMsg>) -> TableCell<'a, PanelMsg> {
    TableCell::Element(container(content).width(Length::Fill).clip(true).boxed())
}

/// A part: chevron and designator, value and footprint, pin count.
/// Clicking folds or unfolds it.
fn part_row<'a>(ctx: &'a PanelContext, part: &'a ComponentRow) -> TableRow<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let (ink, muted) = (ti(tokens.text), resolve(tokens).ink3);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    // Text that does not fit ends in an ellipsis, never in a hard edge.
    let cut = || iced::widget::text::Ellipsis::End;
    let mut described = row![
        text(UserText::new(part.value.as_str()))
            .size(TS.body)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(cut()),
    ]
    .spacing(SP.xs)
    .width(Length::Fill)
    .align_y(Alignment::Center);
    if !part.footprint.is_empty() {
        described = described.push(
            text(t!(
                i18n,
                ids::PANELS_NET_INSPECTOR_FOOTPRINT_SUFFIX,
                "footprint" => part.footprint.as_str()
            ))
            .size(TS.body)
            .color(muted)
            .width(Length::Fill)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(cut())
            .boxed(),
        );
    }
    let designator = text(UserText::new(part.designator.as_str()))
        .size(TS.body)
        .font(mono)
        .color(ink)
        .wrapping(iced::widget::text::Wrapping::None);
    let pins = t!(i18n, ids::PANELS_NET_INSPECTOR_PINS, "count" => part.pins);
    TableRow::new(vec![
        clipped(designator.boxed()),
        clipped(described.boxed()),
        TableCell::Text(pins.into()),
    ])
    .chevron(part.expanded)
    .expanded(part.expanded)
    .on_press(msg(NetInspectorMsg::ComponentToggled(part.key.clone())))
}

/// The muted Pin · Net · Pin name · Sheet heading of an expanded part.
fn pin_heading<'a>(ctx: &'a PanelContext) -> TableRow<'a, PanelMsg> {
    let muted = resolve(&ctx.tokens).ink3;
    let cell = |id: signex_i18n::MessageId, width: Length| -> Element<'a, PanelMsg> {
        container(text(t!(ctx.i18n, id)).size(TS.caption).color(muted))
            .width(width)
            .boxed()
    };
    let line = row![
        Space::new().width(SP.xl).height(Length::Shrink),
        cell(ids::PANELS_NET_INSPECTOR_COLUMN_PIN, Length::Fixed(PIN_W)),
        cell(ids::PANELS_NET_INSPECTOR_COLUMN_PIN_NET, NET_W),
        cell(
            ids::PANELS_NET_INSPECTOR_COLUMN_PIN_NAME,
            Length::Fixed(PIN_NAME_W)
        ),
        cell(ids::PANELS_NET_INSPECTOR_COLUMN_PIN_SHEET, SHEET_W),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    TableRow::full(inset_y(line.boxed())).content_height()
}

/// A pin: its number, its net (or "— unconnected"), its name and the sheet
/// its unit is on. A wired pin goes to the pin on its sheet when clicked.
fn pin_row<'a>(ctx: &'a PanelContext, pin: &'a ComponentPinRow) -> TableRow<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let (ink, muted) = (ti(tokens.text), resolve(tokens).ink3);
    let mono = crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT);
    let net: Element<'a, PanelMsg> = match &pin.net {
        Some(net) => text(UserText::new(net.as_str()))
            .size(TS.body)
            .font(mono)
            .color(ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .boxed(),
        None => text(t!(ctx.i18n, ids::PANELS_NET_INSPECTOR_UNCONNECTED))
            .size(TS.body)
            .color(muted)
            .wrapping(iced::widget::text::Wrapping::None)
            .boxed(),
    };
    let line = row![
        Space::new().width(SP.xl).height(Length::Shrink),
        container(
            text(UserText::new(pin.pin.as_str()))
                .size(TS.caption)
                .font(mono)
                .color(muted),
        )
        .width(PIN_W)
        .clip(true),
        container(net).width(NET_W).clip(true),
        container(
            text(UserText::new(pin.name.as_str()))
                .size(TS.caption)
                .font(mono)
                .color(muted)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(PIN_NAME_W)
        .clip(true),
        container(
            text(UserText::new(pin.sheet.as_str()))
                .size(TS.caption)
                .color(muted)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(SHEET_W)
        .clip(true),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    let row = TableRow::full(inset_y(line.boxed())).content_height();
    match &pin.net {
        Some(net) => row.on_press(msg(NetInspectorMsg::MemberClicked {
            net: net.clone(),
            anchor: pin.anchor.clone(),
        })),
        None => row,
    }
}

#[cfg(test)]
#[path = "by_component_tests.rs"]
mod tests;

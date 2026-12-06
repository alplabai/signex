//! Compare suppliers (#2793, mockup row 113): each supplier's group of
//! columns, "Stock", "€ @ qty" and "Supplier PN", for the cell the line
//! shows there. The cheapest in-stock price is green, a price short of
//! stock has an amber stock figure and is never the cheapest, the line's
//! pick has the accent ring, and a press on a price fixes the line on it.

use iced::font::Weight;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, container};
use iced::{Alignment, Element, Font, Length, Padding, Theme, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_output::bom::studio::{CellKey, StudioLine, compare_cells};
use signex_widgets::{button, text};

use super::pick_rule::sourcing;
use super::{SP, Studio, TS, text as words};
use crate::app::Message;
use crate::app::bom_tab::sourcing::SourcingEvent;
use crate::kit::button as kit_button;
use crate::kit::metrics::{TABLE_HEADER_HEIGHT, TABLE_HEADER_TEXT};
use crate::kit::{TableCell, surface};
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// Widths of a group's three columns; they add up to the group's width.
const STOCK_WIDTH: f32 = 72.0;
const PRICE_WIDTH: f32 = 108.0;
const PN_WIDTH: f32 = 84.0;
/// The corner of a price's frame.
const FRAME_RADIUS: f32 = 4.0;

/// How a price is framed: green when it is the cheapest in stock, ringed in
/// the accent when it is the line's pick.
pub(super) fn frame(
    s: &Studio<'_>,
    is_cheapest: bool,
    is_pick: bool,
) -> impl Fn(&Theme) -> container::Style + 'static {
    let fill = is_cheapest.then(|| resolve(s.tokens).ok_soft);
    frame_of(fill, is_pick.then(|| ti(s.tokens.accent)))
}

/// A frame of `fill`, ringed in `ring` when it has one.
pub(super) fn frame_of(
    fill: Option<iced::Color>,
    ring: Option<iced::Color>,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| match ring {
        Some(edge) => surface::framed(fill, edge, FRAME_RADIUS)(theme),
        None => surface::rounded_fill(fill, FRAME_RADIUS)(theme),
    }
}

fn mono() -> Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

/// A supplier's heading: its name over the three columns' names.
pub(super) fn head<'a>(s: &Studio<'a>, supplier: &str) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let semibold = Font {
        weight: Weight::Semibold,
        ..signex_widgets::ui_font::regular()
    };
    let sign = s.currency().map(words::currency_symbol).unwrap_or_default();
    let sub = |label: signex_widgets::Label<'a>, width: f32| -> Element<'a, Message> {
        container(
            text(label)
                .size(TABLE_HEADER_TEXT - 2.0)
                .color(r.ink4)
                .wrapping(Wrapping::None),
        )
        .width(Length::Fixed(width))
        .boxed()
    };
    let names = Row::<Element<'a, Message>>::new()
        .push(sub(
            s.words(ids::BOM_STUDIO_SRC_CMP_STOCK).into(),
            STOCK_WIDTH,
        ))
        .push(sub(
            t!(s.i18n, ids::BOM_STUDIO_SRC_CMP_PRICE, "currency" => sign).into(),
            PRICE_WIDTH,
        ))
        .push(sub(s.words(ids::BOM_STUDIO_SRC_CMP_PN).into(), PN_WIDTH));
    let title = text(UserText::new(supplier.to_string()))
        .size(TABLE_HEADER_TEXT)
        .color(r.ink3)
        .font(semibold)
        .wrapping(Wrapping::None);
    container(
        Column::<Element<'a, Message>>::new()
            .push(title.boxed())
            .push(names.boxed()),
    )
    .height(Length::Fixed(TABLE_HEADER_HEIGHT))
    .padding(Padding {
        left: crate::kit::metrics::TABLE_HEADER_PAD_LEFT,
        ..Padding::ZERO
    })
    .clip(true)
    .boxed()
}

/// The cell of `line` in `supplier`'s group; a dash where the supplier
/// carries none of the line's MPNs.
pub(super) fn cell<'a>(
    s: &Studio<'a>,
    line: &StudioLine,
    supplier: &str,
) -> TableCell<'a, Message> {
    let nothing = || -> TableCell<'a, Message> {
        TableCell::Element(
            text(s.words(ids::BOM_STUDIO_NONE))
                .size(TS.body)
                .color(resolve(s.tokens).ink4)
                .boxed(),
        )
    };
    let Some(built) = s.tab.built.as_ref() else {
        return nothing();
    };
    let (Some(sourced), Some(pick)) =
        (built.sourcing.line(&line.id), built.sourcing.pick(&line.id))
    else {
        return nothing();
    };
    let currency = s.currency().unwrap_or_default();
    let supplier_name = [supplier.to_string()];
    let shown = compare_cells(
        &sourced.sourcing,
        pick,
        &built.sourcing.resolution.claims,
        &supplier_name,
        currency,
    );
    let Some(Some(group)) = shown.into_iter().next() else {
        return TableCell::Element(
            text(s.words(ids::BOM_STUDIO_SRC_NOT_CARRIED))
                .size(TS.caption)
                .color(resolve(s.tokens).ink4)
                .wrapping(Wrapping::None)
                .boxed(),
        );
    };
    let r = resolve(s.tokens);
    let stock_ink = if group.out_of_stock {
        ti(s.tokens.warning)
    } else {
        ti(s.tokens.text)
    };
    let stock_text = group
        .stock
        .map_or_else(|| String::from("—"), words::grouped);
    let stock = container(
        text(UserText::new(stock_text))
            .size(TS.body)
            .color(stock_ink)
            .font(mono())
            .wrapping(Wrapping::None),
    )
    .width(Length::Fixed(STOCK_WIDTH))
    .padding(Padding {
        right: SP.m,
        ..Padding::ZERO
    })
    .align_x(iced::alignment::Horizontal::Right);
    let price_ink = if group.cheapest {
        ti(s.tokens.success)
    } else {
        ti(s.tokens.text)
    };
    let picked = CellKey {
        mpn: group.mpn.clone(),
        distributor: group.distributor.clone(),
    };
    let press = sourcing(
        s.project_id,
        SourcingEvent::CellPicked {
            line: line.id.clone(),
            cell: picked,
        },
    );
    let price = button(
        text(UserText::new(group.price_text.clone()))
            .size(TS.body)
            .color(price_ink)
            .font(mono())
            .wrapping(Wrapping::None),
    )
    .padding(crate::kit::inset::horizontal(SP.s))
    .style(kit_button::bare)
    .on_press(press);
    let price = container(price)
        .width(Length::Fixed(PRICE_WIDTH))
        .style(frame(s, group.cheapest, group.chosen));
    let is_alternate = sourced
        .part_named(&group.mpn)
        .is_some_and(|at| !sourced.is_own(at));
    let last = match (&group.supplier_pn, is_alternate) {
        (_, true) => Some(group.mpn.clone()),
        (pn, false) => pn.clone(),
    };
    let last_ink = if is_alternate { r.accent_text } else { r.ink3 };
    let last = container(
        text(UserText::new(last.unwrap_or_else(|| String::from("—"))))
            .size(TS.caption)
            .color(last_ink)
            .font(mono())
            .wrapping(Wrapping::None),
    )
    .width(Length::Fixed(PN_WIDTH));
    TableCell::Element(
        Row::<Element<'a, Message>>::new()
            .align_y(Alignment::Center)
            .push(stock.boxed())
            .push(price.boxed())
            .push(last.boxed())
            .boxed(),
    )
}

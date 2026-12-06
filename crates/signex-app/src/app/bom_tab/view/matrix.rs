//! The matrix of one line in the Sourcing pane (#2793, mockup row 113): a
//! row per approved MPN, preferred first, and a column per distributor.
//! A cell shows the stock, the unit price at the applied break, the extended
//! cost, the order text and the supplier PN; green is the cheapest cell with
//! enough stock, the accent ring is the pick, amber is short stock. A press
//! on a cell fixes the line on it.

use iced::alignment::Horizontal;
use iced::font::Weight;
use iced::overlay::Position;
use iced::widget::text::Wrapping;
use iced::widget::{Column, Row, Space, container, mouse_area};
use iced::{Alignment, Element, Font, Length, Padding, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_output::bom::studio::{CellKey, CellQuote, Offer, SourcedLine, StudioLine, tier_prices};
use signex_widgets::{button, text};

use super::compare::frame_of;
use super::pick_rule::sourcing;
use super::{SP, Studio, TS, text as words};
use crate::app::Message;
use crate::app::bom_tab::sourcing::SourcingEvent;
use crate::kit::button as kit_button;
use crate::kit::dot::dot;
use crate::kit::tooltip::tooltip;
use crate::styles::tokens::resolve;
use crate::styles::{PillTone, pill, ti};

/// Width of the first column, the approved MPN.
const MPN_WIDTH: f32 = 300.0;
/// Width of the column the "+ Distributor" button sits in.
const ADD_WIDTH: f32 = 110.0;

fn mono() -> Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

fn offer_of<'b>(
    sourced: &'b SourcedLine,
    part: usize,
    supplier: &str,
) -> Option<(usize, &'b Offer)> {
    sourced.sourcing.parts[part]
        .offers
        .iter()
        .enumerate()
        .find(|(_, offer)| offer.distributor == supplier && !offer.breaks.is_empty())
}

/// The matrix of `line`: its heading row, then a row per approved part.
pub(super) fn view<'a>(
    s: &Studio<'a>,
    line: &StudioLine,
    sourced: &SourcedLine,
) -> Element<'a, Message> {
    let suppliers = s
        .tab
        .built
        .as_ref()
        .map(|built| built.cache.distributors.clone())
        .unwrap_or_default();
    let mut matrix = Column::<Element<'a, Message>>::new().width(Length::Fill);
    matrix = matrix.push(heading(s, &suppliers));
    for part in 0..sourced.sourcing.parts.len() {
        matrix = matrix.push(part_row(s, line, sourced, part, &suppliers));
    }
    matrix.boxed()
}

fn heading<'a>(s: &Studio<'a>, suppliers: &[String]) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let semibold = Font {
        weight: Weight::Semibold,
        ..signex_widgets::ui_font::regular()
    };
    let sign = s.currency().map(words::currency_symbol).unwrap_or_default();
    let mut row = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(
            container(
                text(s.words(ids::BOM_STUDIO_SRC_HEAD_MPN))
                    .size(TS.caption)
                    .color(r.ink3)
                    .font(semibold),
            )
            .width(Length::Fixed(MPN_WIDTH))
            .boxed(),
        );
    for supplier in suppliers {
        row = row.push(
            Column::<Element<'a, Message>>::new()
                .width(Length::FillPortion(1))
                .push(
                    text(UserText::new(supplier.clone()))
                        .size(TS.body)
                        .color(r.ink3)
                        .font(semibold)
                        .boxed(),
                )
                .push(
                    text(t!(s.i18n, ids::BOM_STUDIO_SRC_HEAD_CELL, "currency" => sign.clone()))
                        .size(TS.caption)
                        .color(r.ink4)
                        .boxed(),
                )
                .boxed(),
        );
    }
    row.push(
        container(kit_button::small_labelled(
            s.words(ids::BOM_STUDIO_SRC_ADD_DISTRIBUTOR).into(),
            kit_button::small(s.tokens),
            None::<Message>,
        ))
        .width(Length::Fixed(ADD_WIDTH))
        .boxed(),
    )
    .padding([SP.xs, SP.s])
    .boxed()
}

/// One approved part: its name column, then a cell per distributor.
fn part_row<'a>(
    s: &Studio<'a>,
    line: &StudioLine,
    sourced: &SourcedLine,
    part: usize,
    suppliers: &[String],
) -> Element<'a, Message> {
    let mut row = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Start)
        .push(name_column(s, line, sourced, part));
    for supplier in suppliers {
        row = row.push(
            container(supplier_cell(s, line, sourced, part, supplier))
                .width(Length::FillPortion(1))
                .boxed(),
        );
    }
    let row = row.push(Space::new().width(Length::Fixed(ADD_WIDTH)).boxed());
    let is_held = s
        .tab
        .sourcing
        .part_drag
        .as_ref()
        .is_some_and(|(held, at)| *held == line.id && *at == part);
    let ground = if is_held {
        Some(resolve(s.tokens).selected)
    } else if sourced.is_own(part) {
        Some(resolve(s.tokens).chip_neutral)
    } else {
        None
    };
    mouse_area(
        container(row)
            .padding([SP.xs, SP.s])
            .width(Length::Fill)
            .style(move |_: &iced::Theme| container::Style {
                background: ground.map(iced::Background::Color),
                ..container::Style::default()
            }),
    )
    .on_release(sourcing(
        s.project_id,
        SourcingEvent::PartDropped {
            line: line.id.clone(),
            onto: part,
        },
    ))
    .boxed()
}

/// The first column: the grip, the place, the Preferred radio, the MPN with
/// its manufacturer and lifecycle, and the remove button. The own part is
/// the preferred one and neither moves nor goes; an alternate's grip
/// reorders the list.
fn name_column<'a>(
    s: &Studio<'a>,
    line: &StudioLine,
    sourced: &SourcedLine,
    part: usize,
) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let is_own = sourced.is_own(part);
    let facts = &sourced.facts[part];
    let grip = text(s.words(ids::BOM_STUDIO_GRIP))
        .size(TS.caption)
        .color(if is_own { r.ink4 } else { r.ink3 });
    let grip: Element<'a, Message> = if is_own {
        grip.boxed()
    } else {
        mouse_area(grip)
            .on_press(sourcing(
                s.project_id,
                SourcingEvent::PartGripPressed {
                    line: line.id.clone(),
                    part,
                },
            ))
            .interaction(iced::mouse::Interaction::Grab)
            .boxed()
    };
    let radio = dot(s.tokens, is_own.then(|| ti(s.tokens.accent)), 10.0);
    // An alternate's radio makes it the preferred part.
    let radio: Element<'a, Message> = if is_own {
        radio
    } else {
        tooltip(
            mouse_area(radio)
                .on_press(sourcing(
                    s.project_id,
                    SourcingEvent::PreferredPicked {
                        line: line.id.clone(),
                        part,
                    },
                ))
                .interaction(iced::mouse::Interaction::Pointer)
                .boxed(),
            s.words(ids::BOM_STUDIO_SRC_MAKE_PREFERRED),
            s.tokens,
            Position::Right,
        )
    };
    let mut about = Row::<Element<'a, Message>>::new()
        .spacing(SP.s)
        .align_y(Alignment::Center);
    if let Some(maker) = &facts.manufacturer {
        about = about.push(
            text(UserText::new(maker.clone()))
                .size(TS.caption)
                .color(r.ink3)
                .boxed(),
        );
    }
    if let Some(word) = &facts.lifecycle {
        about = about.push(pill_of(s, word, lifecycle_tone(word)));
    }
    if is_own {
        about = about.push(pill_of(
            s,
            &s.words(ids::BOM_STUDIO_SRC_PREFERRED).into_string(),
            PillTone::Info,
        ));
    }
    let remove: Element<'a, Message> = if is_own {
        Space::new().width(Length::Fixed(24.0)).boxed()
    } else {
        tooltip(
            button(
                text(s.words(ids::BOM_STUDIO_SRC_REMOVE_MARK))
                    .size(TS.label)
                    .color(r.ink3),
            )
            .padding(Padding::ZERO)
            .width(Length::Fixed(24.0))
            .style(kit_button::bare)
            .on_press(sourcing(
                s.project_id,
                SourcingEvent::PartRemoved {
                    line: line.id.clone(),
                    part,
                },
            ))
            .boxed(),
            s.words(ids::BOM_STUDIO_SRC_REMOVE),
            s.tokens,
            Position::Left,
        )
    };
    let mpn = &sourced.sourcing.parts[part].mpn;
    Row::<Element<'a, Message>>::new()
        .width(Length::Fixed(MPN_WIDTH))
        .spacing(SP.s)
        .align_y(Alignment::Center)
        .push(grip)
        .push(
            text(UserText::new((part + 1).to_string()))
                .size(TS.caption)
                .color(r.ink3)
                .font(mono())
                .boxed(),
        )
        .push(radio)
        .push(
            Column::<Element<'a, Message>>::new()
                .width(Length::Fill)
                .push(
                    text(UserText::new(mpn.clone()))
                        .size(TS.body)
                        .font(mono())
                        .color(ti(s.tokens.text))
                        .wrapping(Wrapping::None)
                        .boxed(),
                )
                .push(about.boxed())
                .boxed(),
        )
        .push(remove)
        .boxed()
}

fn lifecycle_tone(word: &str) -> PillTone {
    match word {
        "Active" => PillTone::Ok,
        "NRND" => PillTone::Warn,
        "EOL" => PillTone::Err,
        _ => PillTone::Neutral,
    }
}

fn pill_of<'a>(s: &Studio<'a>, word: &str, tone: PillTone) -> Element<'a, Message> {
    container(
        text(UserText::new(word.to_string()))
            .size(TS.caption)
            .wrapping(Wrapping::None),
    )
    .padding(crate::kit::inset::horizontal(SP.s))
    .style(pill(s.tokens, tone))
    .boxed()
}

/// One cell: the offer of `supplier` for the part, or a dash when it does
/// not carry it.
fn supplier_cell<'a>(
    s: &Studio<'a>,
    line: &StudioLine,
    sourced: &SourcedLine,
    part: usize,
    supplier: &str,
) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let none = || -> Element<'a, Message> {
        Row::<Element<'a, Message>>::new()
            .spacing(SP.xs)
            .push(
                text(s.words(ids::BOM_STUDIO_NONE))
                    .size(TS.body)
                    .color(r.ink4)
                    .boxed(),
            )
            .push(
                text(s.words(ids::BOM_STUDIO_SRC_NOT_CARRIED))
                    .size(TS.caption)
                    .color(r.ink4)
                    .boxed(),
            )
            .boxed()
    };
    let Some((offer, held)) = offer_of(sourced, part, supplier) else {
        return none();
    };
    let need = sourced.sourcing.need;
    let (Some(quote), Some(built)) = (CellQuote::at(held, need), s.tab.built.as_ref()) else {
        return none();
    };
    let state = built.sourcing.cell_state(sourced, part, offer);
    let currency = s.currency().unwrap_or_default();
    let body = cell_body(s, held, &quote, state.short, need, currency);
    let fill = if state.cheapest {
        Some(r.ok_soft)
    } else if state.short {
        Some(r.warn_soft)
    } else {
        None
    };
    let ring = state.chosen.then(|| ti(s.tokens.accent));
    let pick = CellKey {
        mpn: sourced.sourcing.parts[part].mpn.clone(),
        distributor: supplier.to_string(),
    };
    let face = button(
        container(body)
            .width(Length::Fill)
            .padding([SP.xs, SP.s])
            .style(frame_of(fill, ring)),
    )
    .padding(Padding::ZERO)
    .width(Length::Fill)
    .style(kit_button::bare)
    .on_press(sourcing(
        s.project_id,
        SourcingEvent::CellPicked {
            line: line.id.clone(),
            cell: pick,
        },
    ));
    if s.tab.sourcing.breaks_open {
        return face.boxed();
    }
    tooltip(
        face.boxed(),
        tiers_text(s, held, currency),
        s.tokens,
        Position::Top,
    )
}

/// The lines of a cell: stock, price at the break, extended cost, the
/// order, the note about the next break and the supplier PN.
fn cell_body<'a>(
    s: &Studio<'a>,
    held: &Offer,
    quote: &CellQuote,
    short: bool,
    need: u32,
    currency: &str,
) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let stock_ink = if short {
        ti(s.tokens.warning)
    } else {
        ti(s.tokens.text)
    };
    let stock = match (held.stock, short) {
        (Some(stock), true) => t!(
            s.i18n,
            ids::BOM_STUDIO_SRC_STOCK_SHORT,
            "stock" => words::grouped(stock),
            "need" => words::grouped(need)
        )
        .into_string(),
        (Some(stock), false) => t!(
            s.i18n,
            ids::BOM_STUDIO_SRC_STOCK_IN,
            "stock" => words::grouped(stock)
        )
        .into_string(),
        (None, _) => s.words(ids::BOM_STUDIO_NONE).into_string(),
    };
    let line_of = |value: String, ink: iced::Color, size: f32| -> Element<'a, Message> {
        text(UserText::new(value))
            .size(size)
            .color(ink)
            .font(mono())
            .wrapping(Wrapping::None)
            .boxed()
    };
    let mut cell = Column::<Element<'a, Message>>::new()
        .push(line_of(stock, stock_ink, TS.caption))
        .push(line_of(
            quote.price_text(currency),
            ti(s.tokens.text),
            TS.body,
        ));
    if s.tab.sourcing.breaks_open {
        cell = cell.push(tier_table(s, held, quote, currency));
    }
    cell = cell
        .push(line_of(quote.extended_text(currency), r.ink3, TS.caption))
        .push(line_of(quote.order_text(), r.ink3, TS.caption));
    if let Some(note) = quote.next_text(currency) {
        // A saving shows in the green ink; the plain next break is muted.
        let ink = if quote.saves {
            ti(s.tokens.success)
        } else {
            r.ink4
        };
        cell = cell.push(line_of(note, ink, TS.caption));
    }
    let pn = held
        .supplier_pn
        .clone()
        .unwrap_or_else(|| s.words(ids::BOM_STUDIO_NONE).into_string());
    cell.push(line_of(pn, r.ink3, TS.caption)).boxed()
}

/// "1+ 0.210 €" and the three other tiers, one per line, for the hover.
fn tiers_text(s: &Studio<'_>, held: &Offer, currency: &str) -> UserText {
    let lines: Vec<String> = tier_prices(held)
        .into_iter()
        .map(|(qty, price)| {
            // A break reads "1000+" as in the saving note, not grouped.
            let label =
                t!(s.i18n, ids::BOM_STUDIO_SRC_TIER, "qty" => qty.to_string()).into_string();
            let price = price.map_or_else(
                || s.words(ids::BOM_STUDIO_NONE).into_string(),
                |price| words::money(price, 3, Some(currency)),
            );
            format!("{label} {price}")
        })
        .collect();
    UserText::new(lines.join("\n"))
}

/// Every tier of the offer as a small table, the one that fits on.
fn tier_table<'a>(
    s: &Studio<'a>,
    held: &Offer,
    quote: &CellQuote,
    currency: &str,
) -> Element<'a, Message> {
    let r = resolve(s.tokens);
    let fits = tier_prices(held)
        .iter()
        .filter(|(qty, _)| *qty <= quote.order_qty)
        .map(|(qty, _)| *qty)
        .max();
    let mut table = Column::<Element<'a, Message>>::new().width(Length::Fill);
    for (qty, price) in tier_prices(held) {
        let label = t!(s.i18n, ids::BOM_STUDIO_SRC_TIER, "qty" => qty.to_string()).into_string();
        let price = price.map_or_else(
            || s.words(ids::BOM_STUDIO_NONE).into_string(),
            |price| words::money(price, 3, Some(currency)),
        );
        let ink = if fits == Some(qty) {
            ti(s.tokens.text)
        } else {
            r.ink4
        };
        table = table.push(
            Row::<Element<'a, Message>>::new()
                .push(
                    text(UserText::new(label))
                        .size(TS.caption)
                        .color(ink)
                        .width(Length::Fill)
                        .boxed(),
                )
                .push(
                    container(
                        text(UserText::new(price))
                            .size(TS.caption)
                            .color(ink)
                            .font(mono()),
                    )
                    .align_x(Horizontal::Right)
                    .boxed(),
                )
                .boxed(),
        );
    }
    table.boxed()
}

//! #3509 (mockup row 228): the "Remove from schematic" tick a removal row
//! needs before its Update schematic can be chosen, and the tinted line
//! under a row set to Update schematic that names what Apply writes into
//! the schematic for it (`CompareReport::staged`).

use iced::widget::text::{Ellipsis, Wrapping};
use iced::widget::{container, row, tooltip as tip};
use iced::{Alignment, Element, Length, Widget as _};
use signex_engine::pcb::eco::{CompareObject, CompareReport, CompareRow, StagedChange};
use signex_i18n::{I18n, Localized, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{text, tooltip};

use super::super::update_pcb::change_rows::{Tick, tick_box};
use super::table::hint;
use super::{SP, TS, cb};
use crate::app::{CompareBoardMsg, Message};
use crate::styles::{self, PillTone, tokens};

/// The opt-in tick of a row whose Update schematic removes a part; `None`
/// for any other row. Inert unless `live`, as the direction control is.
pub(super) fn opt_in<'a>(
    row: &CompareRow,
    live: bool,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Option<Element<'a, Message>> {
    if !row.removes_from_schematic() {
        return None;
    }
    let ink = tokens::resolve(tokens).ink3;
    let on_press = live.then(|| {
        cb(CompareBoardMsg::RemovalOptInToggled {
            row: row.id(),
            on: !row.removal_opted_in,
        })
    });
    let line = row![
        tick_box(Tick::of(row.removal_opted_in), on_press, tokens),
        text(t!(i18n, ids::COMPARE_BOARD_REMOVE_OPT_IN))
            .size(TS.caption)
            .color(ink)
            .wrapping(Wrapping::None),
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center);
    let part = match &row.object {
        CompareObject::Designator(designator) => designator.clone(),
        CompareObject::Net(name) => name.clone(),
        CompareObject::Pin { reference, .. } => reference.clone(),
    };
    let why = t!(i18n, ids::COMPARE_BOARD_REMOVE_OPT_IN_TIP, "part" => part);
    Some(tooltip(line, hint(why, tokens), tip::Position::Top).boxed())
}

/// The staged change under a row set to Update schematic, indented by
/// `indent` to the Object column; `None` while it stages nothing.
pub(super) fn line<'a>(
    report: &CompareReport,
    row: &CompareRow,
    indent: f32,
    i18n: &I18n,
    tokens: &ThemeTokens,
) -> Option<Element<'a, Message>> {
    let staged = report.staged(row)?;
    let (_, ink) = styles::pill_colors(tokens, PillTone::Info);
    let words = text(staged_text(i18n, &staged))
        .size(TS.caption)
        .color(ink)
        .wrapping(Wrapping::None)
        .ellipsis(Ellipsis::End);
    let line = container(words)
        .padding([SP.xs, indent])
        .width(Length::Fill)
        .clip(true)
        .style(styles::tone_strip(tokens, PillTone::Info));
    Some(line.boxed())
}

/// The staged change in words.
pub(super) fn staged_text(i18n: &I18n, staged: &StagedChange) -> Localized {
    use StagedChange as S;
    match staged {
        S::Designator { from, to } => t!(
            i18n,
            ids::COMPARE_BOARD_STAGED_DESIGNATOR,
            "from" => from.clone(),
            "to" => to.clone()
        ),
        S::Value {
            designator,
            from,
            to,
        } => t!(
            i18n,
            ids::COMPARE_BOARD_STAGED_VALUE,
            "part" => designator.clone(),
            "from" => from.clone(),
            "to" => to.clone()
        ),
        S::AddPart {
            designator,
            value,
            footprint,
        } => t!(
            i18n,
            ids::COMPARE_BOARD_STAGED_ADD_PART,
            "part" => designator.clone(),
            "value" => value.clone(),
            "footprint" => footprint.clone()
        ),
        S::RemovePart { designator } => t!(
            i18n,
            ids::COMPARE_BOARD_STAGED_REMOVE_PART,
            "part" => designator.clone()
        ),
        S::PinNet {
            part,
            pin,
            net: Some(net),
        } => t!(
            i18n,
            ids::COMPARE_BOARD_STAGED_PIN_NET,
            "part" => part.clone(),
            "pin" => pin.clone(),
            "net" => net.clone()
        ),
        S::PinNet {
            part,
            pin,
            net: None,
        } => t!(
            i18n,
            ids::COMPARE_BOARD_STAGED_PIN_DISCONNECTED,
            "part" => part.clone(),
            "pin" => pin.clone()
        ),
    }
}

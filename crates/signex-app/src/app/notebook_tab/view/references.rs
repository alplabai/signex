//! The References panel once the notebook read has resolved the file's
//! references (#3095, mockup row 196, question 17): the summary line, then
//! the groups Stale, Parts, Pins and Nets with their counts, each row the
//! name in mono and what the design says of it (why it is stale, a value,
//! a pin name, a net's pins) with its uses; a long group names the rest on
//! one line. The groups are `signex_notebook::reference_groups`; a row
//! shows its card in the margin lane.

use iced::widget::{Column, column, row};
use iced::{Element, Length, Widget as _};
use signex_i18n::{Localized, ids, t};
use signex_notebook::{
    DesignIndex, ReferenceGroup, ReferenceGroupKind, ReferenceReport, ReferenceRow, RowDetail,
    reference_groups,
};
use signex_widgets::{button, text};

use super::editor::mono;
use super::{Look, SP, TS, user};
use crate::app::notebook_references::views::summary_line;
use crate::app::notebook_tab::NotebookMsg;
use crate::kit::inset;
use crate::styles::ti;
use crate::styles::tokens::resolve;

/// The grouped list of `report`.
pub(super) fn grouped<'a>(look: Look<'a>, report: &'a ReferenceReport) -> Element<'a, NotebookMsg> {
    let r = resolve(look.tokens);
    let empty = DesignIndex::default();
    let design = look.design.unwrap_or(&empty);
    let summary = summary_line(look.i18n, report);
    let mut list: Column<Element<'a, NotebookMsg>> =
        column![text(summary).size(TS.caption).color(r.ink3).boxed()].spacing(SP.xs);
    for group in reference_groups(report, design) {
        list = list.push(heading(look, &group));
        for entry in &group.rows {
            list = list.push(reference_row(look, group.kind, entry));
        }
        if !group.more.is_empty() {
            let names: Vec<String> = group.more.iter().map(|r| r.name()).collect();
            let more = t!(look.i18n, ids::NOTEBOOK_REF_GROUP_MORE, "names" => names.join(", "));
            list = list.push(
                text(more)
                    .size(TS.caption)
                    .color(r.ink3)
                    .width(Length::Fill)
                    .boxed(),
            );
        }
    }
    list.boxed()
}

/// "Stale · 3", in the warning colour; "Parts · 9" and the others muted.
fn heading<'a>(look: Look<'a>, group: &ReferenceGroup) -> Element<'a, NotebookMsg> {
    let count = group.count();
    let (label, ink) = match group.kind {
        ReferenceGroupKind::Stale => (
            t!(look.i18n, ids::NOTEBOOK_REF_GROUP_STALE, "count" => count),
            ti(look.tokens.warning),
        ),
        ReferenceGroupKind::Parts => (
            t!(look.i18n, ids::NOTEBOOK_REF_GROUP_PARTS, "count" => count),
            resolve(look.tokens).ink3,
        ),
        ReferenceGroupKind::Pins => (
            t!(look.i18n, ids::NOTEBOOK_REF_GROUP_PINS, "count" => count),
            resolve(look.tokens).ink3,
        ),
        ReferenceGroupKind::Nets => (
            t!(look.i18n, ids::NOTEBOOK_REF_GROUP_NETS, "count" => count),
            resolve(look.tokens).ink3,
        ),
    };
    text(label).size(TS.section).color(ink).boxed()
}

/// What a row says beside the name, in words.
fn detail_text(look: Look<'_>, detail: &RowDetail) -> String {
    let said: Localized = match detail {
        RowDetail::Renamed { now } => {
            t!(look.i18n, ids::NOTEBOOK_REF_ROW_RENAMED, "name" => now.name())
        }
        RowDetail::Deleted => t!(look.i18n, ids::NOTEBOOK_REF_ROW_DELETED),
        RowDetail::MissingPin { part, pin } => t!(
            look.i18n, ids::NOTEBOOK_REF_ROW_MISSING_PIN,
            "pin" => pin.as_str(), "part" => part.as_str()
        ),
        RowDetail::NetPins(count) => t!(look.i18n, ids::NOTEBOOK_REF_ROW_PINS, "count" => *count),
        RowDetail::Value(text) | RowDetail::PinName(text) => return text.clone(),
    };
    said.into_string()
}

/// One row: the name, stale in the warning colour, and its detail; a
/// resolved reference also its uses ("4.7 µH · 5 uses").
fn reference_row<'a>(
    look: Look<'a>,
    kind: ReferenceGroupKind,
    entry: &ReferenceRow,
) -> Element<'a, NotebookMsg> {
    let r = resolve(look.tokens);
    let stale = kind == ReferenceGroupKind::Stale;
    let ink = if stale {
        ti(look.tokens.warning)
    } else {
        ti(look.tokens.text)
    };
    let mut said: Vec<String> = entry
        .detail
        .iter()
        .map(|detail| detail_text(look, detail))
        .collect();
    if !stale {
        let uses = t!(look.i18n, ids::NOTEBOOK_CARD_USES, "count" => entry.uses);
        said.push(uses.into_string());
    }
    let face = row![
        text(user(entry.reference.name()))
            .size(TS.dense)
            .font(mono())
            .color(ink)
            .boxed(),
        text(user(said.join(" · ")))
            .size(TS.caption)
            .color(r.ink3)
            .width(Length::Fill)
            .boxed(),
    ]
    .spacing(SP.s);
    button(face)
        .padding(inset::horizontal(SP.xs))
        .width(Length::Fill)
        .style(crate::styles::ghost_button(look.tokens))
        .on_press(NotebookMsg::ReferenceShown {
            project_id: look.id,
            reference: Some(entry.reference.clone()),
        })
        .boxed()
}

//! The Variants panel's lists (mockup row 59): the variants, where a click
//! makes one active; the active variant's changes against Base, where a
//! click goes to the part; and the foot with Open Variant Manager.

use iced::widget::{Column, Space, column, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_widgets::{Label, button, text};

use super::active::{mono, name};
use super::{ChangeRow, PartChange, SP, TS, VariantEntry, VariantsFacts, VariantsPanelMsg, msg};
use crate::panels::form_look::section_label;
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::{DialogButtonKind, PillTone, dialog_button, ti, tokens::resolve};

/// The variant list: Base, then each definition; the active one marked.
pub(super) fn variants<'a>(
    ctx: &'a PanelContext,
    facts: &'a VariantsFacts,
) -> Element<'a, PanelMsg> {
    let mut rows: Column<Element<'a, PanelMsg>> = Column::new();
    for (index, entry) in facts.variants.iter().enumerate() {
        rows = rows.push(variant_row(ctx, facts, entry, index == facts.active));
    }
    column![
        counted_label(
            ctx,
            t!(ctx.i18n, ids::PANELS_VARIANTS_LIST),
            facts.variants.len()
        ),
        rows,
    ]
    .width(Length::Fill)
    .boxed()
}

/// A section label with its count pill at the right, "VARIANTS 4" (mockup
/// row 59).
fn counted_label<'a>(
    ctx: &'a PanelContext,
    title: impl Into<Label<'a>>,
    count: usize,
) -> Element<'a, PanelMsg> {
    let figure = UserText::new(ctx.i18n.count(count as i64));
    row![
        section_label(title, &ctx.tokens, &ctx.i18n),
        container(pill(ctx, figure, PillTone::Neutral)).padding(iced::Padding {
            top: SP.m,
            right: SP.l,
            bottom: SP.s,
            left: 0.0,
        }),
    ]
    .align_y(Alignment::End)
    .width(Length::Fill)
    .boxed()
}

/// One variant: its name, its default and active pills, and its fitted
/// count (Base) or its changes against Base.
fn variant_row<'a>(
    ctx: &'a PanelContext,
    facts: &'a VariantsFacts,
    entry: &'a VariantEntry,
    is_active: bool,
) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let tokens = &ctx.tokens;
    let r = resolve(tokens);
    let (name_ink, quiet_ink) = if is_active {
        (r.selected_ink, r.selected_ink_muted)
    } else {
        (ti(tokens.text), r.ink3)
    };
    let mut line = row![
        text(UserText::new(name(i18n, entry)))
            .size(TS.body)
            .color(name_ink)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    if entry.is_default {
        line = line.push(pill(
            ctx,
            t!(i18n, ids::VARIANT_MANAGER_DEFAULT),
            PillTone::Neutral,
        ));
    }
    if is_active {
        line = line.push(pill(
            ctx,
            t!(i18n, ids::PROJECT_VARIANTS_ACTIVE),
            PillTone::Neutral,
        ));
    }
    line = line.push(Space::new().width(Length::Fill).boxed());
    let trailing = match (&entry.name, entry.fitted, facts.total, entry.changes) {
        (None, Some(fitted), Some(total), _) => Some(t!(
            i18n,
            ids::PROJECT_VARIANTS_CARD_FITTED,
            "fitted" => fitted,
            "total" => total,
        )),
        (Some(_), _, _, Some(changes)) => {
            Some(t!(i18n, ids::PROJECT_VARIANTS_CHANGES, "changes" => changes))
        }
        _ => None,
    };
    if let Some(words) = trailing {
        line = line.push(
            text(words)
                .size(TS.caption)
                .font(mono())
                .color(quiet_ink)
                .wrapping(iced::widget::text::Wrapping::None)
                .boxed(),
        );
    }
    button(line.boxed())
        .padding([SP.xs, SP.l])
        .width(Length::Fill)
        .style(crate::styles::hover_row(tokens, is_active))
        .on_press(msg(VariantsPanelMsg::VariantPicked {
            project_id: facts.project_id,
            name: entry.name.clone(),
        }))
        .boxed()
}

/// The active variant's changes against Base, each going to its part on a
/// click; nothing for Base. Before the parts are read, a reading line.
pub(super) fn changes<'a>(
    ctx: &'a PanelContext,
    facts: &'a VariantsFacts,
) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let Some(active) = facts.active_entry().filter(|entry| entry.name.is_some()) else {
        return Space::new().boxed();
    };
    let words = t!(i18n, ids::PANELS_VARIANTS_CHANGES, "variant" => name(i18n, active));
    if facts.total.is_none() {
        let title = section_label(words, &ctx.tokens, i18n);
        let words = if facts.read_failed {
            ids::PANELS_VARIANTS_READ_FAILED
        } else {
            ids::PANELS_VARIANTS_READING
        };
        let note = text(t!(i18n, words))
            .size(TS.caption)
            .color(resolve(&ctx.tokens).ink3);
        return column![title, container(note).padding([0.0, SP.l])]
            .width(Length::Fill)
            .boxed();
    }
    // Once the parts are read the header counts the changes (mockup row 59).
    let title = counted_label(ctx, words, facts.changes.len());
    let mut rows: Column<Element<'a, PanelMsg>> = Column::new();
    for change in &facts.changes {
        rows = rows.push(change_row(ctx, change));
    }
    column![title, rows].width(Length::Fill).boxed()
}

/// One changed part: its designator and how the variant changes it.
fn change_row<'a>(ctx: &'a PanelContext, change: &'a ChangeRow) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let (words, tone): (Label<'a>, PillTone) = match &change.change {
        PartChange::NotFitted => (
            t!(i18n, ids::PROJECT_VARIANTS_NOT_FITTED).into(),
            PillTone::Err,
        ),
        PartChange::Fitted => (t!(i18n, ids::PROJECT_VARIANTS_FITTED).into(), PillTone::Ok),
        PartChange::Alternate(mpn) => (UserText::new(mpn.clone()).into(), PillTone::Info),
        PartChange::Value { from, to } => (
            t!(
                i18n,
                ids::PANELS_VARIANTS_CHANGE_VALUE,
                "from" => from.clone(),
                "to" => to.clone(),
            )
            .into(),
            PillTone::Neutral,
        ),
        PartChange::Values => (
            t!(i18n, ids::PANELS_VARIANTS_CHANGE_VALUES).into(),
            PillTone::Neutral,
        ),
    };
    let line = row![
        text(UserText::new(change.part.designator.clone()))
            .size(TS.body)
            .font(mono())
            .color(ti(ctx.tokens.text))
            .wrapping(iced::widget::text::Wrapping::None),
        Space::new().width(Length::Fill),
        pill(ctx, words, tone),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    button(line.boxed())
        .padding([SP.xs, SP.l])
        .width(Length::Fill)
        .style(crate::styles::hover_row(&ctx.tokens, false))
        .on_press(msg(VariantsPanelMsg::ChangePressed {
            part: change.part.clone(),
            channel: change.channel.clone(),
        }))
        .boxed()
}

/// Open Variant Manager and the hint under it.
pub(super) fn foot<'a>(ctx: &'a PanelContext, facts: &'a VariantsFacts) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    column![
        dialog_button(
            t!(i18n, ids::PANELS_VARIANTS_OPEN_MANAGER),
            DialogButtonKind::Secondary,
            Some(msg(VariantsPanelMsg::ManagerRequested(facts.project_id))),
            &ctx.tokens,
        ),
        text(t!(i18n, ids::PANELS_VARIANTS_HINT))
            .size(TS.caption)
            .color(resolve(&ctx.tokens).ink3),
    ]
    .spacing(SP.s)
    .padding([SP.m, SP.l])
    .width(Length::Fill)
    .boxed()
}

/// A status pill.
fn pill<'a>(
    ctx: &'a PanelContext,
    words: impl Into<Label<'a>>,
    tone: PillTone,
) -> Element<'a, PanelMsg> {
    container(
        text(words)
            .size(TS.caption)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .padding([0.0, SP.s])
    .style(crate::styles::pill(&ctx.tokens, tone))
    .boxed()
}

//! The head of the Variants panel (mockup row 59): the Active select and,
//! for a project with variants, the active variant's fitted parts, its cost
//! per board and its changes against Base.

use iced::widget::{Space, column, container, pick_list, row};
use iced::{Alignment, Color, Element, Length, Widget as _};
use signex_i18n::{I18n, Localized, ids, t};
use signex_output::bom::money;
use signex_widgets::dropdown_style::GraphiteDropdown as _;
use signex_widgets::text;

use super::{CostLine, SP, TS, VariantCost, VariantEntry, VariantsFacts, VariantsPanelMsg, msg};
use crate::choice::Choice;
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::{ti, tokens::resolve};

/// A difference from Base's cost below this is shown as none.
const CENT: f64 = 0.005;

/// The Active select and the active variant's facts, on a card.
pub(super) fn view<'a>(ctx: &'a PanelContext, facts: &'a VariantsFacts) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let ink4 = resolve(&ctx.tokens).ink4;
    let head = row![
        text(t!(i18n, ids::PANELS_VARIANTS_ACTIVE))
            .size(TS.caption)
            .color(ink4),
        picker(ctx, facts),
    ]
    .spacing(SP.s)
    .align_y(Alignment::Center);
    let mut body = column![head].spacing(SP.s);
    if !facts.is_only_base() {
        body = body.push(fact(
            ctx,
            t!(i18n, ids::PROJECT_VARIANTS_FITTED),
            fitted_words(i18n, facts),
        ));
        body = body.push(cost_fact(ctx, facts.cost.as_ref()));
        body = body.push(fact(
            ctx,
            t!(i18n, ids::PROJECT_VARIANTS_CARD_VS_BASE),
            vs_base_words(i18n, facts.active_entry()),
        ));
    }
    container(
        container(body)
            .padding([SP.s, SP.m])
            .width(Length::Fill)
            .style(crate::styles::card(&ctx.tokens)),
    )
    .padding(crate::kit::inset::vertical(SP.m))
    .width(Length::Fill)
    .boxed()
}

/// A variant's name as shown: Base's from the catalog.
pub(super) fn name(i18n: &I18n, entry: &VariantEntry) -> String {
    match &entry.name {
        None => i18n.message_plain(ids::PROJECT_VARIANTS_BASE, &[]),
        Some(name) => name.clone(),
    }
}

/// The Active select: Base, then each definition.
fn picker<'a>(ctx: &'a PanelContext, facts: &'a VariantsFacts) -> Element<'a, PanelMsg> {
    let project_id = facts.project_id;
    let choices: Vec<Choice<Option<String>>> = facts
        .variants
        .iter()
        .map(|entry| Choice {
            value: entry.name.clone(),
            label: name(&ctx.i18n, entry),
        })
        .collect();
    let selected = choices.get(facts.active).cloned();
    pick_list(selected, choices, |choice: &Choice<Option<String>>| {
        choice.label.clone()
    })
    .graphite()
    .on_select(move |choice: Choice<Option<String>>| {
        msg(VariantsPanelMsg::VariantPicked {
            project_id,
            name: choice.value,
        })
    })
    .width(Length::Fill)
    .boxed()
}

/// "42 / 48", or "—" before the parts are read.
fn fitted_words(i18n: &I18n, facts: &VariantsFacts) -> Localized {
    let fitted = facts.active_entry().and_then(|entry| entry.fitted);
    match fitted.zip(facts.total) {
        Some((fitted, total)) => t!(
            i18n,
            ids::PROJECT_VARIANTS_CARD_FITTED,
            "fitted" => fitted,
            "total" => total,
        ),
        None => t!(i18n, ids::PROJECT_VARIANTS_NO_VALUE),
    }
}

/// "8 changes" for a variant, "reference" for Base, "—" before the read.
fn vs_base_words(i18n: &I18n, entry: Option<&VariantEntry>) -> Localized {
    match entry {
        Some(entry) if entry.name.is_none() => t!(i18n, ids::PROJECT_VARIANTS_REFERENCE),
        Some(VariantEntry {
            changes: Some(changes),
            ..
        }) => t!(i18n, ids::PROJECT_VARIANTS_CHANGES, "changes" => *changes),
        _ => t!(i18n, ids::PROJECT_VARIANTS_NO_VALUE),
    }
}

/// The cost line's words: the amount and currency, "mixed" or "no price".
pub(super) fn cost_words(i18n: &I18n, cost: &VariantCost) -> Localized {
    match cost {
        VariantCost::Priced {
            currency,
            per_board,
            unpriced: 0,
        } => t!(
            i18n,
            ids::PANELS_VARIANTS_COST,
            "amount" => money(*per_board),
            "currency" => currency.clone(),
        ),
        VariantCost::Priced {
            currency,
            per_board,
            unpriced,
        } => t!(
            i18n,
            ids::PANELS_VARIANTS_COST_PARTIAL,
            "amount" => money(*per_board),
            "currency" => currency.clone(),
            "count" => *unpriced,
        ),
        VariantCost::Mixed { .. } => t!(i18n, ids::PANELS_VARIANTS_COST_MIXED),
        VariantCost::Unpriced { .. } => t!(i18n, ids::PANELS_VARIANTS_COST_NONE),
    }
}

/// How the cost differs from Base's: "−1.15" or "+0.20"; `None` when it
/// does not, or cannot be told.
pub(super) fn vs_base_cost(i18n: &I18n, line: &CostLine) -> Option<(Localized, bool)> {
    let delta = line.vs_base.filter(|delta| delta.abs() >= CENT)?;
    let amount = money(delta.abs());
    Some(if delta < 0.0 {
        (
            t!(i18n, ids::PANELS_VARIANTS_COST_LESS, "amount" => amount),
            true,
        )
    } else {
        (
            t!(i18n, ids::PANELS_VARIANTS_COST_MORE, "amount" => amount),
            false,
        )
    })
}

/// The Cost line, with its difference from Base after the amount.
fn cost_fact<'a>(ctx: &'a PanelContext, line: Option<&CostLine>) -> Element<'a, PanelMsg> {
    let i18n = &*ctx.i18n;
    let Some(line) = line else {
        return fact(
            ctx,
            t!(i18n, ids::PROJECT_VARIANTS_CARD_COST),
            t!(i18n, ids::PROJECT_VARIANTS_NO_VALUE),
        );
    };
    let mut value = row![value_text(ctx, cost_words(i18n, &line.cost))]
        .spacing(SP.xs)
        .align_y(Alignment::Center);
    if let Some((words, cheaper)) = vs_base_cost(i18n, line) {
        let ink: Color = if cheaper {
            ti(ctx.tokens.success)
        } else {
            ti(ctx.tokens.error)
        };
        value = value.push(text(words).size(TS.caption).color(ink).boxed());
    }
    caption_row(
        ctx,
        t!(i18n, ids::PROJECT_VARIANTS_CARD_COST),
        value.boxed(),
    )
}

/// One caption / value line of the card.
fn fact<'a>(ctx: &'a PanelContext, caption: Localized, value: Localized) -> Element<'a, PanelMsg> {
    caption_row(ctx, caption, value_text(ctx, value))
}

fn value_text<'a>(ctx: &'a PanelContext, value: Localized) -> Element<'a, PanelMsg> {
    text(value)
        .size(TS.caption)
        .font(mono())
        .color(ti(ctx.tokens.text))
        .wrapping(iced::widget::text::Wrapping::None)
        .boxed()
}

fn caption_row<'a>(
    ctx: &'a PanelContext,
    caption: Localized,
    value: Element<'a, PanelMsg>,
) -> Element<'a, PanelMsg> {
    row![
        text(caption)
            .size(TS.caption)
            .color(resolve(&ctx.tokens).ink4),
        Space::new().width(Length::Fill),
        value,
    ]
    .spacing(SP.m)
    .align_y(Alignment::Center)
    .boxed()
}

/// The chrome's mono face, for counts and amounts.
pub(super) fn mono() -> iced::Font {
    crate::fonts::iced_font_for_family(crate::fonts::CHROME_MONO_FONT)
}

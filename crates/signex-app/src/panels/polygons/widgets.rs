//! Small pieces both views of the Polygon Manager draw: the state chip, a
//! small button with its hint, a value cell and a dash.

use iced::widget::container;
use iced::widget::text::Wrapping;
use iced::widget::tooltip::Position;
use iced::{Element, Widget as _};
use signex_i18n::{I18n, MessageId, UserText, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::text;

use super::{PourRow, PourState, SP, TS};
use crate::kit::inset;
use crate::panels::graphite::hint_tooltip;
use crate::panels::{PanelContext, PanelMsg};
use crate::styles::{PillTone, pill, ti, tokens::resolve};

/// The tone a state's chip takes.
fn tone(state: PourState) -> PillTone {
    match state {
        PourState::Poured => PillTone::Ok,
        PourState::Shelved => PillTone::Neutral,
        PourState::NotFilled => PillTone::Warn,
    }
}

/// A pour's state as a small chip.
pub(super) fn state_chip<'a>(
    i18n: &I18n,
    tokens: &ThemeTokens,
    state: PourState,
) -> Element<'a, PanelMsg> {
    container(
        text(t!(i18n, state.message()))
            .size(TS.caption)
            .wrapping(Wrapping::None),
    )
    .padding(inset::horizontal(SP.s))
    .style(pill(tokens, tone(state)))
    .boxed()
}

/// A small bordered button (`.btn.sm`) with a hint under it; inert without
/// a message.
pub(super) fn action<'a>(
    ctx: &'a PanelContext,
    label: MessageId,
    on_press: Option<PanelMsg>,
    tip: MessageId,
) -> Element<'a, PanelMsg> {
    let face = crate::kit::button::small_labelled(
        t!(ctx.i18n, label).into(),
        crate::kit::button::small(&ctx.tokens),
        on_press,
    );
    hint_tooltip(face, t!(ctx.i18n, tip), &ctx.tokens, Position::Bottom)
}

/// [`action`] in the primary look: the toolbar's one main action.
pub(super) fn primary_action<'a>(
    ctx: &'a PanelContext,
    label: MessageId,
    on_press: Option<PanelMsg>,
    tip: MessageId,
) -> Element<'a, PanelMsg> {
    let face = crate::kit::button::small_labelled(
        t!(ctx.i18n, label).into(),
        crate::kit::button::primary(&ctx.tokens),
        on_press,
    );
    hint_tooltip(face, t!(ctx.i18n, tip), &ctx.tokens, Position::Bottom)
}

/// A value read from the board, not typed, in `ink` (see [`row_ink`]).
pub(super) fn value_in<'a>(shown: String, ink: iced::Color) -> Element<'a, PanelMsg> {
    text(UserText::new(shown))
        .size(TS.dense)
        .color(ink)
        .wrapping(Wrapping::None)
        .boxed()
}

/// The ink of a row's text: muted while the pour is shelved; on a lit
/// (ticked or current) row's `selected` fill, the `selected` inks (#3245).
pub(super) fn row_ink(ctx: &PanelContext, state: PourState, lit: bool) -> iced::Color {
    let r = resolve(&ctx.tokens);
    match (lit, state == PourState::Shelved) {
        (true, true) => r.selected_ink_muted,
        (true, false) => r.selected_ink,
        (false, true) => r.ink3,
        (false, false) => ti(ctx.tokens.text),
    }
}

/// A dash where there is nothing to show; muted for a lit row's fill.
pub(super) fn dash<'a>(ctx: &PanelContext, lit: bool) -> Element<'a, PanelMsg> {
    faint(ctx, lit, ids::POLYGON_MANAGER_NONE_VALUE)
}

/// A pour's copper cell while the board job works it out (#3971).
pub(super) fn updating<'a>(ctx: &PanelContext, lit: bool) -> Element<'a, PanelMsg> {
    faint(ctx, lit, ids::POLYGON_MANAGER_UPDATING)
}

fn faint<'a>(ctx: &PanelContext, lit: bool, id: MessageId) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let faint = if lit { r.selected_ink_muted } else { r.ink4 };
    text(t!(ctx.i18n, id)).size(TS.dense).color(faint).boxed()
}

/// A pour's net, or No Net.
pub(super) fn net_label(i18n: &I18n, row: &PourRow) -> String {
    if row.net.is_empty() {
        t!(i18n, ids::PCB_PRIM_NO_NET).into_string()
    } else {
        row.net.clone()
    }
}

/// An area in mm², two places: an engineering value, `.` in every locale.
pub(super) fn area_text(mm2: f64) -> String {
    format!("{mm2:.2}")
}

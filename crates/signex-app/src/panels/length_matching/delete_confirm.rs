//! The Delete group confirm (mockup row 107, "Delete group" state): over
//! a scrim, "Delete group USB_D?", that the nets stay, "Also delete rule
//! MatchedLengths_USB_D" when the project has that rule, Cancel (drawn
//! with the default-focus ring) and a red Delete group. A press on the
//! scrim, or Esc (the Esc ladder's `LengthGroupDeleteConfirm` rung),
//! cancels.

use iced::widget::{Space, column, container, mouse_area, opaque, row, stack};
use iced::{Alignment, Background, Border, Element, Length, Theme, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::{CheckboxLabel as _, button, checkbox, text};

use super::{DeleteAsk, LengthGroupRow, LengthMatchingMsg, msg};
use crate::panels::{PanelContext, PanelMsg, form_look};
use crate::styles::tokens::resolve;
use crate::styles::{Radii, Spacing, TypeScale, danger_button, ti};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;
/// The card's width, in em of the body text.
const CARD_EM: f32 = 34.0;
/// Width of the default-focus ring on Cancel (the mockup's `deffocus`).
const FOCUS_RING: f32 = 2.0;

/// The confirm for `ask`: the scrim and the card, as the top layer the
/// tab stacks over its page.
pub(super) fn layer<'a>(
    ctx: &'a PanelContext,
    ask: DeleteAsk,
    group: &'a LengthGroupRow,
) -> Element<'a, PanelMsg> {
    let r = resolve(&ctx.tokens);
    let title = t!(ctx.i18n, ids::LENGTH_MATCHING_DELETE_TITLE, "group" => group.name.clone());
    let rule: Element<'a, PanelMsg> = if group.has_rule {
        checkbox(ask.also_rule)
            .size(TS.body)
            .labelled(t!(ctx.i18n, ids::LENGTH_MATCHING_DELETE_RULE, "rule" => group.rule.clone()))
            .text_size(TS.dense)
            .style(form_look::checkbox_style)
            .on_toggle(|on| msg(LengthMatchingMsg::DeleteRuleToggled(on)))
            .boxed()
    } else {
        let none = t!(ctx.i18n, ids::LENGTH_MATCHING_DELETE_NO_RULE, "rule" => group.rule.clone());
        text(none).size(TS.dense).color(r.ink3).boxed()
    };
    let ring = ti(ctx.tokens.accent);
    let cancel = button(text(t!(ctx.i18n, ids::LENGTH_MATCHING_CANCEL)).size(TS.dense))
        .padding([SP.xs, SP.m])
        .style(move |theme: &Theme, status| {
            let mut style = form_look::ghost_button(theme, status);
            style.border = Border {
                width: FOCUS_RING,
                color: ring,
                radius: Radii::GRAPHITE.button.into(),
                ..Border::default()
            };
            style
        })
        .on_press(msg(LengthMatchingMsg::GroupDeleteCancelled));
    let delete = button(text(t!(ctx.i18n, ids::LENGTH_MATCHING_DELETE_GROUP)).size(TS.dense))
        .padding([SP.xs, SP.m])
        .style(danger_button(&ctx.tokens))
        .on_press(msg(LengthMatchingMsg::GroupDeleted(group.uuid)));
    let buttons = row![Space::new().width(Length::Fill), cancel, delete]
        .spacing(SP.s)
        .align_y(Alignment::Center);
    let body = column![
        text(title).size(TS.title),
        text(t!(ctx.i18n, ids::LENGTH_MATCHING_DELETE_BODY))
            .size(TS.dense)
            .color(r.ink3),
        rule,
        buttons,
    ]
    .spacing(SP.m);
    let (fill, line) = (ti(ctx.tokens.panel_bg), ti(ctx.tokens.border));
    let card = container(body)
        .padding(SP.l)
        .width(Length::Fixed(TS.body * CARD_EM))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                width: 1.0,
                color: line,
                radius: Radii::GRAPHITE.card.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let scrim = r.scrim;
    let backdrop = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(scrim)),
                ..container::Style::default()
            }),
    )
    .on_press(msg(LengthMatchingMsg::GroupDeleteCancelled));
    let centred = container(opaque(card)).center(Length::Fill).padding(SP.l);
    stack![opaque(backdrop), centred]
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}

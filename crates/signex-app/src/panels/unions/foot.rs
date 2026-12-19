//! The Unions panel's foot for the picked union (mockup row 158): its name as
//! an input (a rename is one undo step), the member count, member pills and
//! the wire count, and Add selection / Remove selection / Break union, which
//! wrap on a narrow dock. A hidden union shows that it is hidden, with Show,
//! instead of member editing.

use iced::widget::{Row, Space, column, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_widgets::focused_escape::FocusedEscape;
use signex_widgets::{text, text_input};

use super::{PanelContext, PanelMsg, icon, um};
use crate::app::unions::{UnionFoot, UnionsMsg, tag_pill};
use crate::styles::{DialogButtonKind, dialog_button, ti, tokens::resolve};

pub(super) fn view(ctx: &PanelContext) -> Option<Element<'_, PanelMsg>> {
    let foot = ctx.unions.foot.as_ref()?;
    let sp = ctx.text_scale.spacing;
    let body = if foot.hidden {
        hidden(ctx, foot)
    } else {
        members(ctx, foot)
    };
    Some(
        container(body)
            .padding([sp.s, sp.m])
            .width(Length::Fill)
            .boxed(),
    )
}

/// A `.btn.sm` that hugs its label: the kit's small height and padding, so
/// "Remove selection" is no wider than its text needs.
pub(super) fn small_button<'a>(
    ctx: &'a PanelContext,
    label: signex_i18n::Localized,
    on_press: Option<PanelMsg>,
) -> Element<'a, PanelMsg> {
    let label = text(label).size(ctx.text_scale.type_scale.body).boxed();
    crate::kit::button::small_face(&ctx.tokens, label, on_press)
}

fn hidden<'a>(ctx: &'a PanelContext, foot: &'a UnionFoot) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let r = resolve(tokens);
    let (ts, sp) = (ctx.text_scale.type_scale, ctx.text_scale.spacing);
    let show = dialog_button(
        t!(ctx.i18n, ids::UNIONS_PANEL_SHOW),
        DialogButtonKind::Secondary,
        Some(um(UnionsMsg::HideToggled {
            sheet: foot.sheet.clone(),
            union: foot.uuid,
        })),
        tokens,
    );
    let line = row![
        icon(
            crate::panels::pcb_layers::eye_handle(true),
            r.ink3,
            ctx.text_scale
        ),
        text(t!(ctx.i18n, ids::UNIONS_FOOT_HIDDEN, "name" => foot.name.as_str()))
            .size(ts.body)
            .color(ti(tokens.text))
            .width(Length::Fill),
        show,
    ]
    .spacing(sp.s)
    .align_y(Alignment::Center);
    column![
        line,
        text(t!(ctx.i18n, ids::UNIONS_FOOT_HIDDEN_NOTE))
            .size(ts.caption)
            .color(r.ink3),
    ]
    .spacing(sp.s)
    .boxed()
}

fn members<'a>(ctx: &'a PanelContext, foot: &'a UnionFoot) -> Element<'a, PanelMsg> {
    let tokens = &ctx.tokens;
    let r = resolve(tokens);
    let (ts, sp) = (ctx.text_scale.type_scale, ctx.text_scale.spacing);
    // Typing renames live, the keys one undo step; Enter or leaving the field
    // closes that step, and Esc (sent ahead of the blur) reverts it (#3482).
    let mut input = text_input(UserText::new(String::new()), &foot.name)
        .style(crate::panels::form_look::text_input_style)
        .size(ts.body)
        .width(Length::Fill);
    if !foot.locked {
        input = input
            .on_input(|s: String| um(UnionsMsg::RenameEdited(s)))
            .on_submit(um(UnionsMsg::RenameCommitted))
            .on_blur(um(UnionsMsg::RenameCommitted));
    }
    let input: Element<'a, PanelMsg> =
        FocusedEscape::new(input.boxed(), um(UnionsMsg::RenameCancelled))
            .ahead_of_blur()
            .into();
    let name = row![
        input,
        text(t!(ctx.i18n, ids::UNIONS_FOOT_MEMBERS, "count" => foot.members as i64))
            .size(ts.caption)
            .color(r.ink3),
    ]
    .spacing(sp.s)
    .align_y(Alignment::Center);
    let mut pills: Row<Element<'a, PanelMsg>> =
        Row::new().spacing(sp.xs).align_y(Alignment::Center);
    for pill in &foot.pills {
        pills = pills.push(tag_pill(pill.clone(), None, &ctx.i18n, tokens));
    }
    if foot.wires > 0 {
        pills = pills.push(
            text(t!(ctx.i18n, ids::UNIONS_FOOT_WIRES, "count" => foot.wires as i64))
                .size(ts.caption)
                .color(r.ink3)
                .boxed(),
        );
    }
    if foot.others > 0 {
        pills = pills.push(
            text(t!(ctx.i18n, ids::UNIONS_FOOT_OTHERS, "count" => foot.others as i64))
                .size(ts.caption)
                .color(r.ink3)
                .boxed(),
        );
    }
    let buttons: Row<Element<'a, PanelMsg>> = Row::new()
        .spacing(sp.s)
        .align_y(Alignment::Center)
        .push(small_button(
            ctx,
            t!(ctx.i18n, ids::UNIONS_FOOT_ADD),
            foot.can_add.then_some(um(UnionsMsg::AddSelectionRequested)),
        ))
        .push(small_button(
            ctx,
            t!(ctx.i18n, ids::UNIONS_FOOT_REMOVE),
            foot.can_remove
                .then_some(um(UnionsMsg::RemoveSelectionRequested)),
        ))
        .push(Space::new().width(Length::Fill).boxed())
        .push(dialog_button(
            t!(ctx.i18n, ids::UNIONS_FOOT_BREAK),
            DialogButtonKind::Ghost,
            (!foot.locked).then_some(um(UnionsMsg::BreakRequested)),
            tokens,
        ));
    column![
        name,
        pills.wrap().vertical_spacing(sp.xs),
        buttons.wrap().vertical_spacing(sp.xs),
    ]
    .spacing(sp.s)
    .boxed()
}

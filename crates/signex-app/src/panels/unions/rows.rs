//! The Unions panel's list (mockup `.urow`, 42 px rows): the union icon,
//! name and member count, the #tag pills, and the Select members, Lock /
//! Unlock and Hide / Show actions. The picked row is `selected` with a
//! 2 px accent bar; a hidden union's row is dimmed. In Project scope the
//! rows are grouped under their sheet's name.

use std::sync::OnceLock;

use iced::widget::{Column, Row, Space, column, container, mouse_area, row, svg};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{UserText, ids, t};
use signex_widgets::text;

use super::{PanelContext, PanelMsg, icon, um};
use crate::app::unions::{UnionRow, UnionsMsg, tag_pill};
use crate::styles::{TextScale, ti, tokens::resolve};

/// Row height (mockup: 42 px at the default text size).
pub(super) fn row_height(scale: TextScale) -> f32 {
    scale.chrome_px(42.0 * 11.0 / 12.0)
}
/// Width of the picked row's accent bar.
const BAR_W: f32 = 2.0;

const UNION: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><rect x="1.5" y="1.5" width="11" height="11" rx="2" fill="none" stroke="currentColor" stroke-width="1.2" stroke-dasharray="2.5 1.5"/><rect x="4" y="4" width="6" height="6" rx="1" fill="currentColor" opacity="0.5"/></svg>"#;
const SELECT: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><path d="M3 2l7.5 5-3.2.8L9 11.5l-1.6.7-1.7-3.7L3 10.5z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/></svg>"#;
pub(super) const LOCK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><rect x="3" y="6.5" width="8" height="6" rx="1" fill="currentColor"/><path d="M4.8 6.5V4.6a2.2 2.2 0 0 1 4.4 0v1.9" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>"#;
pub(super) const UNLOCK: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 14 14"><rect x="3" y="6.5" width="8" height="6" rx="1" fill="currentColor"/><path d="M4.8 6.5V4.1a2.2 2.2 0 0 1 4.4 0" fill="none" stroke="currentColor" stroke-width="1.3"/></svg>"#;

pub(super) fn lock_handle(locked: bool) -> svg::Handle {
    static SHUT: OnceLock<svg::Handle> = OnceLock::new();
    static OPEN: OnceLock<svg::Handle> = OnceLock::new();
    let (cell, bytes) = if locked {
        (&SHUT, LOCK)
    } else {
        (&OPEN, UNLOCK)
    };
    cell.get_or_init(|| svg::Handle::from_memory(bytes)).clone()
}

fn handle(cell: &'static OnceLock<svg::Handle>, bytes: &'static [u8]) -> svg::Handle {
    cell.get_or_init(|| svg::Handle::from_memory(bytes)).clone()
}

/// Every group of rows; an empty list says so.
pub(super) fn list(ctx: &PanelContext) -> Element<'_, PanelMsg> {
    let v = &ctx.unions;
    let r = resolve(&ctx.tokens);
    let (ts, sp) = (ctx.text_scale.type_scale, ctx.text_scale.spacing);
    let mut col: Column<Element<'_, PanelMsg>> = Column::new().width(Length::Fill);
    let mut any = false;
    for group in &v.groups {
        any |= !group.rows.is_empty();
        if let Some(title) = &group.title {
            col = col.push(group_title(ctx, group.sheet.clone(), title, group.folded));
        }
        if group.folded {
            continue;
        }
        for union in &group.rows {
            col = col.push(union_row(ctx, union));
        }
    }
    if !any {
        col = col.push(
            container(
                text(t!(ctx.i18n, ids::UNIONS_PANEL_NONE))
                    .size(ts.body)
                    .color(r.ink3),
            )
            .padding(crate::kit::inset::vertical(sp.m))
            .boxed(),
        );
    }
    col.boxed()
}

/// A sheet's title in Project scope; its chevron folds the sheet's rows.
fn group_title<'a>(
    ctx: &'a PanelContext,
    sheet: std::path::PathBuf,
    title: &str,
    folded: bool,
) -> Element<'a, PanelMsg> {
    let ink = resolve(&ctx.tokens).ink3;
    let (ts, sp) = (ctx.text_scale.type_scale, ctx.text_scale.spacing);
    let line = row![
        signex_widgets::chevron::chevron(!folded, ts.caption, ink),
        text(UserText::new(title.to_owned()))
            .size(ts.caption)
            .color(ink),
    ]
    .spacing(sp.xs)
    .align_y(Alignment::Center);
    signex_widgets::button(line)
        .width(Length::Fill)
        .padding(crate::kit::inset::vertical(sp.s))
        .style(crate::styles::ghost_button(&ctx.tokens))
        .on_press(um(UnionsMsg::GroupToggled(sheet)))
        .boxed()
}

/// One row action: a quiet 14 px icon button with its tooltip.
fn action<'a>(
    ctx: &'a PanelContext,
    handle: svg::Handle,
    ink: iced::Color,
    tip: signex_i18n::Localized,
    msg: PanelMsg,
) -> Element<'a, PanelMsg> {
    let scale = ctx.text_scale;
    let pressed = signex_widgets::button(icon(handle, ink, scale))
        .padding(scale.spacing.xs)
        .style(crate::styles::ghost_button(&ctx.tokens))
        .on_press(msg)
        .boxed();
    crate::panels::graphite::hint_tooltip(
        pressed,
        tip,
        &ctx.tokens,
        iced::widget::tooltip::Position::Bottom,
    )
}

fn union_row<'a>(ctx: &'a PanelContext, u: &'a UnionRow) -> Element<'a, PanelMsg> {
    static UNION_ICON: OnceLock<svg::Handle> = OnceLock::new();
    static SELECT_ICON: OnceLock<svg::Handle> = OnceLock::new();
    let tokens = &ctx.tokens;
    let r = resolve(tokens);
    let scale = ctx.text_scale;
    let (ts, sp) = (scale.type_scale, scale.spacing);
    // A picked row is on the `selected` fill: every ink takes its inks.
    let (strong, quiet, faint, icon_ink) = if u.picked {
        let (on, muted) = (r.selected_ink, r.selected_ink_muted);
        (on, muted, muted, muted)
    } else {
        (ti(tokens.text), ti(tokens.text_secondary), r.ink4, r.ink3)
    };
    let (name_ink, caption_ink) = if u.picked {
        (strong, quiet)
    } else if u.hidden {
        (r.ink4, r.ink4)
    } else {
        (ti(tokens.text), r.ink3)
    };
    let name = row![
        icon(handle(&UNION_ICON, UNION), icon_ink, scale),
        text(UserText::new(u.name.clone()))
            .size(ts.body)
            .color(name_ink)
            .font(iced::Font {
                weight: iced::font::Weight::Medium,
                ..signex_widgets::ui_font::regular()
            }),
        text(UserText::new(ctx.i18n.count(u.members as i64)))
            .size(ts.caption)
            .color(caption_ink),
    ]
    .spacing(sp.xs)
    .align_y(Alignment::Center);
    let mut tags: Row<Element<'a, PanelMsg>> = Row::new().spacing(sp.xs);
    for tag in &u.tags {
        tags = tags.push(tag_pill(format!("#{tag}"), None, &ctx.i18n, tokens));
    }
    let left = column![name, tags.wrap().vertical_spacing(sp.xs)]
        .spacing(sp.xs)
        .width(Length::Fill);
    let sel = || (u.sheet.clone(), u.uuid);
    let (sheet, union) = sel();
    let members = action(
        ctx,
        handle(&SELECT_ICON, SELECT),
        quiet,
        t!(ctx.i18n, ids::UNIONS_PANEL_SELECT_MEMBERS),
        um(UnionsMsg::MembersSelected { sheet, union }),
    );
    let (sheet, union) = sel();
    let lock_tip = if u.locked {
        ids::UNIONS_PANEL_UNLOCK
    } else {
        ids::UNIONS_PANEL_LOCK
    };
    let lock_ink = if u.locked { strong } else { icon_ink };
    let lock = action(
        ctx,
        lock_handle(u.locked),
        lock_ink,
        t!(ctx.i18n, lock_tip),
        um(UnionsMsg::LockToggled { sheet, union }),
    );
    let (sheet, union) = sel();
    let hide_tip = if u.hidden {
        ids::UNIONS_PANEL_SHOW
    } else {
        ids::UNIONS_PANEL_HIDE
    };
    let hide = action(
        ctx,
        crate::panels::pcb_layers::eye_handle(u.hidden),
        if u.hidden { faint } else { quiet },
        t!(ctx.i18n, hide_tip),
        um(UnionsMsg::HideToggled { sheet, union }),
    );
    let actions = row![members, lock, hide]
        .spacing(sp.xs)
        .align_y(Alignment::Center);
    let body = row![left, actions]
        .spacing(sp.s)
        .align_y(Alignment::Center)
        .height(Length::Fixed(row_height(scale)));
    let (fill, bar) = if u.picked {
        (Some(r.selected), Some(ti(tokens.accent)))
    } else {
        (None, None)
    };
    let accent_bar = container(Space::new().width(BAR_W).height(Length::Fill))
        .width(BAR_W)
        .height(Length::Fixed(row_height(scale)))
        .style(crate::kit::surface::fill(bar));
    let line = row![
        accent_bar,
        container(body)
            .padding(crate::kit::inset::horizontal(sp.xs))
            .width(Length::Fill)
    ]
    .width(Length::Fill);
    let (sheet, union) = sel();
    mouse_area(
        container(line)
            .width(Length::Fill)
            .style(crate::kit::surface::fill(fill)),
    )
    .on_press(um(UnionsMsg::RowPicked { sheet, union }))
    .boxed()
}

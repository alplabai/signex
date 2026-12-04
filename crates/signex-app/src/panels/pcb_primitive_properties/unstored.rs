//! The "Not stored yet" group (#2523): the rows of settings the board does
//! not store yet, gathered in one dashed box that starts closed, instead of
//! greyed rows spread through the sections. Each row keeps its tooltip with
//! the reason.

use iced::widget::{Column, column, container, row};
use iced::{Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::{button, text};

use super::rows::Look;
use super::{PcbPrimitiveMsg, PrimitiveCommon, SP, TS};
use crate::kit::panel_faces::{FOLD_HEADER_GAP, FOLD_HEADER_PAD_X};
use crate::panels::PanelMsg;
use crate::styles::tokens::resolve;
use crate::styles::{dashed_frame, later_fold_outline};

/// The dashed box holding `rows` under a header that counts them; closed
/// unless the panel opened it. `None` when there is no row.
pub(super) fn group<'a>(
    look: Look<'a>,
    common: &'a PrimitiveCommon,
    rows: Vec<Element<'a, PanelMsg>>,
) -> Option<Element<'a, PanelMsg>> {
    if rows.is_empty() {
        return None;
    }
    let r = resolve(look.tokens());
    let faint = r.ink4;
    let is_open = common.unstored_open;
    let label = t!(look.ctx.i18n, ids::PCB_PRIM_UNSTORED, "count" => rows.len());
    let header = button(
        container(
            row![
                signex_widgets::chevron::chevron(is_open, TS.caption, faint),
                text(label).size(TS.caption).color(faint),
            ]
            .spacing(FOLD_HEADER_GAP)
            .align_y(iced::Alignment::Center),
        )
        .padding(crate::kit::inset::horizontal(FOLD_HEADER_PAD_X))
        .height(Length::Fixed(26.0))
        .align_y(iced::alignment::Vertical::Center)
        .width(Length::Fill),
    )
    .padding(iced::Padding::ZERO)
    .width(Length::Fill)
    .on_press(PanelMsg::PcbPrimitive(PcbPrimitiveMsg::UnstoredToggled))
    .style(crate::kit::button::bare);
    let mut body: Column<Element<'a, PanelMsg>> = column![header.boxed()].spacing(SP.xs);
    if is_open {
        for r in rows {
            body = body.push(r);
        }
    }
    let inside = container(body)
        .padding(iced::Padding {
            bottom: if is_open { SP.xs } else { 0.0 },
            ..iced::Padding::ZERO
        })
        .width(Length::Fill);
    let boxed = dashed_frame(inside.boxed(), later_fold_outline(look.tokens()));
    Some(
        container(boxed)
            .padding([SP.s, SP.m])
            .width(Length::Fill)
            .boxed(),
    )
}

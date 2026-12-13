//! The banner after a badge click (mockup row 197): "Opened from the
//! schematic at <part>: block 1 of N (<id>)", Next block (when the badge
//! has more than one) and Back to schematic. It closes on Back to
//! schematic, Esc or the first edit (decision Q12).

use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::{button, text};

use super::{Look, SP, TS};
use crate::app::Message;
use crate::app::notebook_tab::{NotebookMsg, NotebookTab};
use crate::kit::tab_faces::tinted_radius;
use crate::styles::Radii;

/// `body` under the banner, when the tab was opened from a badge.
pub(super) fn with_banner<'a>(
    look: Look<'a>,
    tab: &'a NotebookTab,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    match banner(look, tab) {
        Some(banner) => column![banner.map(Message::from).boxed(), body]
            .spacing(SP.xs)
            .height(Length::Fill)
            .boxed(),
        None => body,
    }
}

/// The banner itself; `None` without a badge click to show.
pub(super) fn banner<'a>(look: Look<'a>, tab: &'a NotebookTab) -> Option<Element<'a, NotebookMsg>> {
    let origin = tab.from_schematic.origin.as_ref()?;
    let id = look.id;
    let count = origin.blocks.len();
    let block_id = origin
        .blocks
        .get(origin.at)
        .and_then(|block| block.id.as_ref());
    let line = match block_id {
        Some(block_id) => t!(
            look.i18n, ids::NOTEBOOK_TAB_FROM_SCHEMATIC_ID,
            "part" => origin.part.as_str(),
            "block" => origin.at + 1,
            "count" => count,
            "id" => block_id.to_string()
        ),
        None => t!(
            look.i18n, ids::NOTEBOOK_TAB_FROM_SCHEMATIC,
            "part" => origin.part.as_str(),
            "block" => origin.at + 1,
            "count" => count
        ),
    };
    let (fill, ink) = crate::styles::pill_colors(look.tokens, crate::styles::PillTone::Info);
    let mut content = row![text(line).size(TS.caption).color(ink).boxed()]
        .spacing(SP.s)
        .align_y(Alignment::Center);
    if count > 1 {
        content = content.push(action(
            look,
            ids::NOTEBOOK_TAB_NEXT_BLOCK,
            NotebookMsg::OriginNextPressed { project_id: id },
        ));
    }
    content = content.push(action(
        look,
        ids::NOTEBOOK_TAB_BACK_TO_SCHEMATIC,
        NotebookMsg::OriginBackPressed { project_id: id },
    ));
    Some(
        container(content.wrap().vertical_spacing(SP.xs))
            .padding([SP.xs, SP.m])
            .width(Length::Fill)
            .style(tinted_radius(fill, ink, Radii::GRAPHITE.control))
            .boxed(),
    )
}

/// One of the banner's buttons.
fn action<'a>(
    look: Look<'a>,
    label: signex_i18n::MessageId,
    msg: NotebookMsg,
) -> Element<'a, NotebookMsg> {
    button(text(look.t(label)).size(TS.caption))
        .padding([SP.xs, SP.s])
        .style(crate::styles::outline_button(look.tokens))
        .on_press(msg)
        .boxed()
}

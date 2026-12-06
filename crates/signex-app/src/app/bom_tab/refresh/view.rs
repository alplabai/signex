//! The Refresh prices button, beside the "Prices cached" caption. It shows
//! "Refreshing…" and is inert while a refresh runs.

use iced::Element;
use signex_i18n::ids;

use super::{RefreshMsg, can_start};
use crate::app::Message;
use crate::app::bom_tab::view::Studio;
use crate::kit::button as kit_button;

pub(in crate::app::bom_tab) fn button<'a>(s: &Studio<'a>) -> Element<'a, Message> {
    let label = if s.tab.refreshing {
        ids::BOM_STUDIO_REFRESHING
    } else {
        ids::BOM_STUDIO_REFRESH
    };
    let press = can_start(s.tab).then(|| Message::from(RefreshMsg::Pressed(s.project_id)));
    s.button(
        s.words(label).into(),
        kit_button::secondary(s.tokens),
        press,
    )
}

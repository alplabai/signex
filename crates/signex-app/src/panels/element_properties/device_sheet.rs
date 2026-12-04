//! The Library sheet section of a device sheet symbol's Properties (#3511,
//! mockup row 230): its link, a warning when its library sheet changed,
//! and Update from Library, greyed with the reason while there is nothing
//! to apply.

use super::super::*;
use crate::app::device_sheet::{DeviceSheetFacts, stale_pill};
use crate::panels::SelectionFormMsg;
use crate::panels::multi_selection::inset_caption;
use crate::styles::{DialogIcon, Spacing};
use iced::Widget;
use signex_i18n::{UserText, ids, t};

const SP: Spacing = Spacing::DEFAULT;

/// The section of the device sheet symbol `facts` describes.
pub(in crate::panels) fn device_sheet_section<'a>(
    ctx: &'a PanelContext,
    facts: &'a DeviceSheetFacts,
    muted: Color,
) -> Element<'a, PanelMsg> {
    let i18n: &'a signex_i18n::I18n = &ctx.i18n;
    ctx.collapsible(
        "sel_device_sheet",
        ids::SHEET_SYNC_DEVICE_PROPERTIES_TITLE,
        &ctx.collapsed_sections,
        move || {
            let link = t!(
                i18n,
                ids::SHEET_SYNC_DEVICE_LINK,
                "library" => facts.link.library.as_str(),
                "name" => facts.sheet_name.as_str()
            );
            let mut rows = Column::new()
                .spacing(SP.s)
                .width(Length::Fill)
                .push(inset_caption(link, muted));
            if let Some(changes) = &facts.changes {
                let changed = UserText::new(stale_pill(i18n, changes));
                rows = rows.push(crate::kit::callout(&ctx.tokens, DialogIcon::Warn, changed));
            }
            let press = (facts.update_blocked.is_none()).then_some(PanelMsg::SelectionForm(
                SelectionFormMsg::DeviceSheetUpdateClicked(facts.symbol),
            ));
            rows = rows.push(crate::kit::button::small_labelled(
                t!(i18n, ids::SHEET_SYNC_DEVICE_UPDATE).into(),
                crate::kit::button::small(&ctx.tokens),
                press,
            ));
            match facts.update_blocked {
                Some(why) => rows.push(inset_caption(t!(i18n, why), muted)),
                None => rows,
            }
        },
    )
    .boxed()
}

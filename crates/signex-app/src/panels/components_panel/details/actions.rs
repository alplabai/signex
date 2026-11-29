//! The Details pane's Datasheet and Distributor buttons and the footprint
//! preview's 2D / 3D switch (mockup row 52). View-only; the messages are
//! `ComponentsTableMsg`s, opened by `dispatch/library/components_table.rs`.

use iced::widget::{Space, row};
use iced::{Alignment, Element, Length, Widget};
use signex_i18n::{I18n, ids, t};
use signex_types::theme::ThemeTokens;
use signex_widgets::{button, segmented, text};

use super::super::table::FootprintView;
use super::super::{HINT_TEXT_SIZE, SP};
use crate::library::messages::{ComponentsTableMsg, LibraryMessage};
use crate::library::state::ComponentsPanelState;
use crate::styles::ti;
use crate::styles::tokens::resolve;

fn msg(m: ComponentsTableMsg) -> LibraryMessage {
    LibraryMessage::ComponentsTable(m)
}

/// Datasheet and Distributor under the part's description. A button is
/// drawn without a press when the part has nothing to open: no datasheet
/// set, or no listed distributor page that is a web link.
pub(super) fn buttons<'a>(
    panel: &'a ComponentsPanelState,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    let details = &panel.table.cache.details;
    // The cache follows the selection on the next sync; until then it may
    // still describe the previous part.
    let current = details.key.is_some() && details.key.as_ref() == panel.selected.as_ref();
    let one = |label: signex_i18n::Localized, press: Option<ComponentsTableMsg>| {
        let b = button(text(label).size(HINT_TEXT_SIZE).color(ti(tokens.text)))
            .padding([SP.xs, SP.m])
            .style(crate::styles::outline_button(tokens));
        let b = match press {
            Some(m) => b.on_press(msg(m)),
            None => b,
        };
        b.boxed()
    };
    row![
        one(
            t!(i18n, ids::PANELS_COMPONENTS_DETAILS_DATASHEET),
            (current && details.has_datasheet).then_some(ComponentsTableMsg::DocumentOpened(0)),
        ),
        one(
            t!(i18n, ids::PANELS_COMPONENTS_DETAILS_DISTRIBUTOR),
            (current && details.distributor_page.is_some())
                .then_some(ComponentsTableMsg::DistributorOpened),
        ),
    ]
    .spacing(SP.xs)
    .align_y(Alignment::Center)
    .boxed()
}

/// The Footprint label's right end: the 2D / 3D segmented switch.
pub(super) fn footprint_switch<'a>(
    view: FootprintView,
    tokens: &ThemeTokens,
    i18n: &I18n,
) -> Element<'a, LibraryMessage> {
    row![
        Space::new().width(Length::Fill),
        segmented(
            [
                (FootprintView::Flat, t!(i18n, ids::PCB_3D_FLAT).into()),
                (FootprintView::Isometric, t!(i18n, ids::PCB_3D_SOLID).into()),
            ],
            view,
            resolve(tokens).segmented(HINT_TEXT_SIZE),
            |picked| msg(ComponentsTableMsg::FootprintViewPicked(picked)),
        ),
    ]
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .boxed()
}

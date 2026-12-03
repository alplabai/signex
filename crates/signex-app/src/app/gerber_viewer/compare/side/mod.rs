//! The right-hand side while comparing (mockup row 193d): two tabs,
//! Differences and Properties. Differences holds the filter chips, the
//! list, the detail of the selected row and the layer-matching table;
//! Properties is the viewer's own Properties panel, passed in.

mod detail;
mod list;
mod matching;

pub(super) use list::kind_title;

use iced::widget::{column, container, scrollable};
use iced::{Element, Length, Widget as _};
use signex_i18n::{ids, t};
use signex_widgets::segmented;

use super::CompareMsg;
use super::state::{CompareState, SideTab};
use crate::app::gerber_viewer::state::OpenPackage;
use crate::app::gerber_viewer::view::Look;
use crate::app::gerber_viewer::{GerberViewerMsg, LengthUnit};
use crate::styles::tokens::resolve;
use crate::styles::{Spacing, TypeScale};

const TS: TypeScale = TypeScale::DEFAULT;
const SP: Spacing = Spacing::DEFAULT;

/// The side panel: the tabs, then the list or `properties`.
pub fn view<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    open: &'a OpenPackage,
    compare: &'a CompareState,
    properties: impl FnOnce() -> Element<'a, GerberViewerMsg>,
) -> Element<'a, GerberViewerMsg> {
    let cells: Vec<(SideTab, signex_widgets::Label<'a>)> = vec![
        (
            SideTab::Differences,
            t!(
                look.i18n,
                ids::GERBER_COMPARE_TAB_DIFFERENCES,
                "count" => compare.counts().all
            )
            .into(),
        ),
        (
            SideTab::Properties,
            look.t(ids::GERBER_VIEWER_PROPERTIES).into(),
        ),
    ];
    let tabs = segmented(
        cells,
        compare.tab,
        resolve(look.tokens).segmented(TS.dense),
        |tab| GerberViewerMsg::Compare(CompareMsg::TabPicked(tab)),
    );
    let tabs = container(tabs).padding(SP.s).width(Length::Fill);
    let body = match compare.tab {
        SideTab::Properties => properties(),
        SideTab::Differences => differences(look, unit, open, compare),
    };
    container(column![tabs, body])
        .height(Length::Fill)
        .style(crate::styles::panel_region(look.tokens))
        .boxed()
}

/// The Differences tab, scrolling as one.
fn differences<'a>(
    look: Look<'a>,
    unit: LengthUnit,
    open: &'a OpenPackage,
    compare: &'a CompareState,
) -> Element<'a, GerberViewerMsg> {
    let sections = column![
        list::view(look, unit, open, compare),
        detail::view(look, unit, open, compare),
        matching::view(look, open, compare),
    ]
    .spacing(SP.m)
    .padding(SP.s);
    scrollable(sections).height(Length::Fill).boxed()
}

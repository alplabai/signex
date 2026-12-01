//! Where the reference card goes (#3094, mockup row 196): level with its
//! reference on the page in the margin lane, or, when the window is too
//! narrow for the lane, below the reference over the page (question 16).
//! Pure geometry over the tab state and the body's width. The page's top
//! in the pane is estimated from the rows above it (the navigator, a
//! failed compile's banner), so "level" is to within a few pixels.

use super::preview::{PAGE_INSET, shown_size};
use super::{SP, TS};
use crate::app::notebook_tab::NotebookTab;

/// The side panel's width, in body-text ems.
pub(in crate::app::notebook_tab) const SIDE_EMS: f32 = 17.0;
/// The margin lane's width, in body-text ems.
pub(in crate::app::notebook_tab) const LANE_EMS: f32 = 22.0;
/// Below this preview width, in body-text ems, the lane would leave the
/// page too narrow: a card opened from the page goes over the page.
pub(in crate::app::notebook_tab) const MIN_PREVIEW_EMS: f32 = 20.0;

/// Where the reference card goes: in the lane, `top` pixels down so it is
/// level with its reference on the page (0 when it has no anchor), or over
/// the page when the window is too narrow for the lane (question 16).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::app::notebook_tab) enum CardPlace {
    InLane { top: f32 },
    OverPage,
}

/// How far below the preview pane's top the page starts: the pane's
/// padding, the navigator row, the gap and the page's margin.
const PAGE_TOP: f32 = SP.s * 3.0 + TS.caption * 1.6;
/// What a failed compile's banner adds above the page, at one line.
const BANNER: f32 = SP.s * 3.0 + TS.caption * 1.6;

/// The width of one preview pane when the panes share `body_width`, with
/// the lane beside them or not.
pub(in crate::app::notebook_tab) fn preview_width(
    tab: &NotebookTab,
    body_width: f32,
    with_lane: bool,
) -> f32 {
    let lane = if with_lane { TS.body * LANE_EMS } else { 0.0 };
    let panes = if tab.view.shows_source() { 2.0 } else { 1.0 };
    ((body_width - TS.body * SIDE_EMS - lane) / panes).max(0.0)
}

/// How many pixels below the preview pane's top `y` points down the shown
/// page are, at the zoom the pane `preview_width` wide shows it.
fn pane_y(tab: &NotebookTab, preview_width: f32, y: f64) -> Option<f32> {
    let size = shown_size(tab)?;
    let available = (preview_width - PAGE_INSET).max(1.0);
    let scale = tab.preview.zoom.shown_px_per_pt(available, size.width);
    let banner = if tab.compile.failed() { BANNER } else { 0.0 };
    Some(PAGE_TOP + banner + y as f32 * scale - tab.preview.scroll_y)
}

/// The anchor of the tab's card on the page it shows, if it has one.
fn anchor(tab: &NotebookTab) -> Option<signex_notebook::PageRect> {
    tab.card.as_ref()?;
    let anchor = tab.preview.card_anchor?;
    let shown = tab.compile.shown.as_ref()?;
    (anchor.page == shown.page).then_some(anchor)
}

/// Where the card goes in a body `body_width` wide. A card from a
/// References row has no anchor and sits at the lane's top.
pub(in crate::app::notebook_tab) fn card_place(tab: &NotebookTab, body_width: f32) -> CardPlace {
    let Some(anchor) = anchor(tab) else {
        return CardPlace::InLane { top: 0.0 };
    };
    let beside = preview_width(tab, body_width, true);
    if beside < TS.body * MIN_PREVIEW_EMS {
        return CardPlace::OverPage;
    }
    let top = pane_y(tab, beside, anchor.y).unwrap_or(0.0);
    // The lane's own padding is above the card already.
    CardPlace::InLane {
        top: (top - SP.s).max(0.0),
    }
}

/// How far below the preview pane's top a card over the page starts: just
/// under its reference.
pub(in crate::app::notebook_tab) fn over_page_top(tab: &NotebookTab, preview_width: f32) -> f32 {
    anchor(tab)
        .and_then(|anchor| pane_y(tab, preview_width, anchor.y + anchor.height))
        .unwrap_or(PAGE_TOP)
        .max(0.0)
}

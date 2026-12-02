//! Where the reference card goes (#3094, mockup row 196): level with its
//! reference on the page in the margin lane, or, when the window is too
//! narrow for the lane, below the reference over the page (question 16).
//! Pure geometry over the tab state and the body's width. The page's top
//! in the pane is estimated from the rows above it (the navigator, a
//! failed compile's banner), so "level" is to within a few pixels. A card
//! over the page moves aside from the page's display equations (#3218).

use signex_notebook::{Area, card_spot};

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

/// Where a card over the page goes in the preview pane, in pixels from
/// the pane's top left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::app::notebook_tab) struct OverPage {
    pub left: f32,
    pub top: f32,
}

/// How tall a card over the page is taken to be when it moves aside from
/// an equation, in body-text ems: a part card's usual rows. Its real
/// height is known only once it is laid out.
pub(in crate::app::notebook_tab) const CARD_HEIGHT_EMS: f32 = 14.0;

/// Where the card over the page goes in a preview pane `preview_width` by
/// `pane_height`: under its reference at the pane's left, moved aside
/// when that covers a display equation of the page (#3218,
/// `signex_notebook::card_spot`).
pub(in crate::app::notebook_tab) fn over_page_spot(
    tab: &NotebookTab,
    preview_width: f32,
    pane_height: f32,
) -> OverPage {
    let default = OverPage {
        left: SP.m,
        top: over_page_top(tab, preview_width),
    };
    moved_aside(tab, preview_width, pane_height, default).unwrap_or(default)
}

/// The card moved aside from the shown page's equations, when its anchor
/// and the page are known.
fn moved_aside(
    tab: &NotebookTab,
    preview_width: f32,
    pane_height: f32,
    default: OverPage,
) -> Option<OverPage> {
    let anchor = anchor(tab)?;
    let notebook = tab.compile.last_good.as_ref()?.notebook.as_ref()?;
    let page = PageOnPane::of(tab, preview_width)?;
    let equations: Vec<Area> = notebook
        .equations_on(anchor.page)
        .into_iter()
        .map(|eq| page.area(eq))
        .collect();
    if equations.is_empty() {
        return None;
    }
    let width = (preview_width - SP.m * 2.0).clamp(0.0, TS.body * LANE_EMS);
    let card = Area {
        x: f64::from(default.left),
        y: f64::from(default.top),
        width: f64::from(width),
        height: f64::from(TS.body * CARD_HEIGHT_EMS),
    };
    let visible = page.visible(preview_width, pane_height);
    let spot = card_spot(
        card,
        page.area(anchor),
        visible,
        &equations,
        f64::from(SP.s),
    );
    Some(OverPage {
        left: spot.x as f32,
        top: spot.y as f32,
    })
}

/// The shown page's display equations in pane pixels, for the tests.
#[cfg(test)]
pub(in crate::app::notebook_tab) fn equations_on_pane(
    tab: &NotebookTab,
    preview_width: f32,
) -> Vec<Area> {
    let (Some(page), Some(good)) = (
        PageOnPane::of(tab, preview_width),
        tab.compile.shown.as_ref(),
    ) else {
        return Vec::new();
    };
    tab.compile
        .last_good
        .as_ref()
        .and_then(|last| last.notebook.as_ref())
        .map(|notebook| notebook.equations_on(good.page))
        .unwrap_or_default()
        .into_iter()
        .map(|eq| page.area(eq))
        .collect()
}

/// Where the shown page lies in the preview pane: its top left and size in
/// pixels, its pixels per point, and the top of the scrolled view.
struct PageOnPane {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    scale: f32,
    view_top: f32,
}

impl PageOnPane {
    fn of(tab: &NotebookTab, preview_width: f32) -> Option<Self> {
        let size = shown_size(tab)?;
        let available = (preview_width - PAGE_INSET).max(1.0);
        let scale = tab.preview.zoom.shown_px_per_pt(available, size.width);
        let (width, height) = (size.width * scale, size.height * scale);
        // The pane's padding and the page's, then the page centred when it
        // is narrower than the pane.
        let centring = (width.max(available) - width) / 2.0;
        let banner = if tab.compile.failed() { BANNER } else { 0.0 };
        Some(Self {
            left: SP.s * 2.0 + centring - tab.preview.scroll_x,
            top: PAGE_TOP + banner - tab.preview.scroll_y,
            width,
            height,
            scale,
            // The page's own padding scrolls with it.
            view_top: PAGE_TOP + banner - SP.s,
        })
    }

    /// `rect` on the page, in pane pixels.
    fn area(&self, rect: signex_notebook::PageRect) -> Area {
        let scale = f64::from(self.scale);
        Area {
            x: f64::from(self.left) + rect.x * scale,
            y: f64::from(self.top) + rect.y * scale,
            width: rect.width * scale,
            height: rect.height * scale,
        }
    }

    /// The part of the page in view in a pane `preview_width` by
    /// `pane_height`: below the navigator, inside the pane.
    fn visible(&self, preview_width: f32, pane_height: f32) -> Area {
        let left = self.left.max(0.0);
        let top = self.top.max(self.view_top);
        let right = (self.left + self.width).min(preview_width);
        let bottom = (self.top + self.height).min(pane_height);
        Area {
            x: f64::from(left),
            y: f64::from(top),
            width: f64::from((right - left).max(0.0)),
            height: f64::from((bottom - top).max(0.0)),
        }
    }
}

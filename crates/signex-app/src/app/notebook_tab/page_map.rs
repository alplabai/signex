//! The preview's zoom and pointer (#3099, #3101, #3094), read through the
//! compile's page map (`signex_notebook::CompiledNotebook::hit`,
//! `page_of`, `references_on`). The page shows at Fit width or at a
//! percentage, kept per tab for the session only; the preview follows the
//! cursor's page until it is stepped by hand, and again from the next edit
//! or cursor move; a click on text moves the cursor to its line; a pointer
//! resting on a reference (mockup row 196) or a click on it opens its card
//! level with it; a right-click opens the reference's menu. Behaviour:
//! `docs/DESIGN_NOTEBOOK_TAB.md`, "Preview zoom and the page map".

use std::time::Duration;

use iced::Task;
use signex_notebook::{
    CardAction, CardFacts, PageHit, PagePoint, PageRect, PageReference, Reference, SourceSpot,
};

use super::compile::PREVIEW_PIXELS_PER_PT;
use super::open::MAIN_FILE;
use super::{NotebookMsg, NotebookTab};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// Logical pixels per point at 100 %: the page at its printed size on a
/// 96 dpi screen.
pub const FULL_SIZE_PX_PER_PT: f32 = 96.0 / 72.0;
/// The percentages − and + step through.
pub const ZOOM_STEPS: [u16; 12] = [25, 33, 50, 67, 75, 90, 100, 125, 150, 200, 300, 400];
/// How long the pointer rests on a reference before its card opens
/// (mockup row 196).
pub const HOVER_DELAY: Duration = Duration::from_millis(300);
/// The page is drawn at twice the shown scale, sharp on a 2x screen,
/// within these bounds.
const RENDER_PIXELS_PER_PT: (f64, f64) = (1.0, 8.0);

/// The zoom the preview page shows at (mockup row 195: "72 %").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Zoom {
    /// The page as wide as the pane, the default.
    #[default]
    FitWidth,
    /// A percentage of the printed size.
    Percent(u16),
}

impl Zoom {
    /// Logical pixels per point the page shows at in a pane `available`
    /// pixels wide, for a page `page_width_pt` wide.
    pub fn shown_px_per_pt(self, available: f32, page_width_pt: f32) -> f32 {
        match self {
            Zoom::FitWidth if available > 0.0 && page_width_pt > 0.0 => available / page_width_pt,
            Zoom::FitWidth => FULL_SIZE_PX_PER_PT,
            Zoom::Percent(percent) => FULL_SIZE_PX_PER_PT * f32::from(percent) / 100.0,
        }
    }

    /// The percentage the page shows at, as the readout prints it: `72`.
    pub fn percent_text(self, available: f32, page_width_pt: f32) -> String {
        let shown = self.shown_px_per_pt(available, page_width_pt);
        format!("{:.0}", shown / FULL_SIZE_PX_PER_PT * 100.0)
    }

    /// The next step above (`larger`) or below the shown percentage; the
    /// last step at either end.
    pub fn stepped(self, available: f32, page_width_pt: f32, larger: bool) -> Zoom {
        let shown = self.shown_px_per_pt(available, page_width_pt) / FULL_SIZE_PX_PER_PT * 100.0;
        let step = if larger {
            ZOOM_STEPS
                .into_iter()
                .find(|step| f32::from(*step) > shown + 0.5)
                .unwrap_or(ZOOM_STEPS[ZOOM_STEPS.len() - 1])
        } else {
            ZOOM_STEPS
                .into_iter()
                .rev()
                .find(|step| f32::from(*step) < shown - 0.5)
                .unwrap_or(ZOOM_STEPS[0])
        };
        Zoom::Percent(step)
    }

    /// The pixels per point a page is drawn at for this zoom. Fit width
    /// keeps the preview's default; the image widget scales to the pane.
    pub fn render_pixels_per_pt(self) -> f64 {
        match self {
            Zoom::FitWidth => PREVIEW_PIXELS_PER_PT,
            Zoom::Percent(percent) => {
                let shown = f64::from(FULL_SIZE_PX_PER_PT) * f64::from(percent) / 100.0;
                (shown * 2.0).clamp(RENDER_PIXELS_PER_PT.0, RENDER_PIXELS_PER_PT.1)
            }
        }
    }
}

/// The preview's zoom, its following of the cursor and the pointer on the
/// page. View state, never written.
#[derive(Debug, Default)]
pub struct PreviewState {
    pub zoom: Zoom,
    /// The page was stepped or picked by hand: it stays until the next
    /// edit or cursor move.
    pub held: bool,
    /// Where the pointer is on the page, from its last move over it.
    pub pointer: Option<PagePoint>,
    /// The reference under the pointer and the serial of its wait.
    pub hover: Option<(PageReference, u64)>,
    /// Counts the waits, so only the newest one opens a card.
    pub serial: u64,
    /// The reference whose menu a right-click opened.
    pub menu: Option<PageReference>,
    /// Where on the page the reference of the lane's card is, when the
    /// card was opened from the page: the lane places the card level
    /// with it.
    pub card_anchor: Option<PageRect>,
    /// How far the page is scrolled across, in pixels, for Back to
    /// notebook (decision Q10).
    pub scroll_x: f32,
    /// How far the page is scrolled down, in pixels, for the card's place
    /// and Back to notebook.
    pub scroll_y: f32,
    /// The page has the keyboard: a click on it gave it, a click or an
    /// edit in the editor takes it back (#3212).
    pub has_keys: bool,
    /// The reference Tab moved to, drawn with a focus ring (#3212).
    pub focus: Option<PageReference>,
}

/// The place of `tab`'s cursor in the notebook file, at its line's start.
pub(super) fn cursor_spot(
    doc: &signex_notebook::NotebookDocument,
    tab: &NotebookTab,
) -> Option<SourceSpot> {
    let (line, _) = tab.text.as_ref()?.cursor();
    Some(SourceSpot {
        file: MAIN_FILE.to_string(),
        line: doc.file_line(line),
        column: 1,
    })
}

impl Signex {
    /// The page the cursor is on, when the preview follows it: drawn when
    /// it is not the page shown. The next edit or cursor move follows
    /// again after a page was stepped by hand.
    pub(super) fn notebook_follow_cursor(&mut self, id: ProjectId) -> Task<Message> {
        notebook_follow_cursor(self, id)
    }

    /// The zoom changed: draw the page shown at its scale.
    pub(super) fn notebook_zoom_picked(&mut self, id: ProjectId, zoom: Zoom) -> Task<Message> {
        notebook_zoom_picked(self, id, zoom)
    }

    /// The pointer moved on the page (`None`: it left). Resting on a
    /// reference starts the wait after which its card opens.
    pub(super) fn notebook_page_hovered(
        &mut self,
        id: ProjectId,
        at: Option<PagePoint>,
    ) -> Task<Message> {
        notebook_page_hovered(self, id, at)
    }

    /// A wait ended: when the pointer still rests on the same reference,
    /// its card opens level with it.
    pub(super) fn notebook_page_hover_settled(&mut self, id: ProjectId, serial: u64) {
        notebook_page_hover_settled(self, id, serial)
    }

    /// A click on the page: a reference opens its card, text moves the
    /// cursor to the line it was written on. An open menu closes. The page
    /// takes the keyboard. Ctrl+click on a reference opens the sheet that
    /// holds it in a tab of its own with it selected (#3212); the notebook
    /// tab stays open.
    pub(super) fn notebook_page_clicked(&mut self, id: ProjectId) -> Task<Message> {
        notebook_page_clicked(self, id)
    }

    /// A right-click on the page: the menu of the reference under the
    /// pointer opens, or a timing figure's (#3522); off both an open one
    /// closes.
    pub(super) fn notebook_page_menu_requested(&mut self, id: ProjectId) {
        notebook_page_menu_requested(self, id)
    }

    /// A row of the reference menu: the menu closes and the action runs
    /// as the card's button would.
    pub(super) fn notebook_page_menu_picked(
        &mut self,
        id: ProjectId,
        action: CardAction,
    ) -> Task<Message> {
        notebook_page_menu_picked(self, id, action)
    }

    /// Open the card of the reference `found` on the page, level with it.
    pub(super) fn show_page_reference(&mut self, id: ProjectId, found: &PageReference) {
        show_page_reference(self, id, found)
    }
}

fn notebook_follow_cursor(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return Task::none();
    };
    tab.preview.held = false;
    let Some(spot) = cursor_spot(doc, tab) else {
        return Task::none();
    };
    let shown = tab.page;
    let target = tab
        .compile
        .last_good
        .as_ref()
        .and_then(|good| good.notebook.as_ref())
        .and_then(|notebook| notebook.page_of(&spot))
        .map(|at| at.page)
        .filter(|page| *page != shown);
    match target {
        Some(page) => app.draw_notebook_page(id, page),
        None => Task::none(),
    }
}

fn notebook_zoom_picked(app: &mut Signex, id: ProjectId, zoom: Zoom) -> Task<Message> {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    if tab.preview.zoom == zoom {
        return Task::none();
    }
    tab.preview.zoom = zoom;
    let page = tab.page;
    app.draw_notebook_page(id, page)
}

fn notebook_page_hovered(app: &mut Signex, id: ProjectId, at: Option<PagePoint>) -> Task<Message> {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    tab.preview.pointer = at;
    let under = at.and_then(|at| reference_at(tab, at));
    let Some(under) = under else {
        tab.preview.hover = None;
        return Task::none();
    };
    let same = tab
        .preview
        .hover
        .as_ref()
        .is_some_and(|(hovered, _)| hovered.reference == under.reference);
    if same {
        return Task::none();
    }
    tab.preview.serial += 1;
    let serial = tab.preview.serial;
    tab.preview.hover = Some((under, serial));
    Task::perform(crate::io_ports::sleep(HOVER_DELAY), move |()| {
        Message::from(NotebookMsg::PageHoverSettled {
            project_id: id,
            serial,
        })
    })
}

fn notebook_page_hover_settled(app: &mut Signex, id: ProjectId, serial: u64) {
    let hovered = app
        .ui_state
        .notebook_tabs
        .get(&id)
        .and_then(|tab| tab.preview.hover.clone())
        .filter(|(_, waited)| *waited == serial);
    if let Some((found, _)) = hovered {
        app.show_page_reference(id, &found);
    }
}

fn notebook_page_clicked(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let command = app.ui_state.notebook_tabs.command_held;
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    tab.preview.menu = None;
    tab.timing.figure_menu = None;
    tab.preview.has_keys = true;
    let hit = tab.preview.pointer.and_then(|at| {
        let good = tab.compile.last_good.as_ref()?;
        good.notebook.as_ref()?.hit(at)
    });
    match hit {
        Some(PageHit::Reference(found)) if command => app.jump_to_reference(&found.reference),
        Some(PageHit::Reference(found)) => {
            app.show_page_reference(id, &found);
            Task::none()
        }
        Some(PageHit::Source(spot)) if spot.file == MAIN_FILE => {
            app.notebook_line_picked(id, spot.line);
            Task::none()
        }
        // #3522: a timing figure, Show in source as its menu's row.
        Some(PageHit::Timing { label }) => app.timing_block_shown(id, &label),
        Some(PageHit::Source(_)) | None => Task::none(),
    }
}

fn notebook_page_menu_requested(app: &mut Signex, id: ProjectId) {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return;
    };
    tab.timing.figure_menu = None;
    tab.preview.menu = tab.preview.pointer.and_then(|at| reference_at(tab, at));
    if tab.preview.menu.is_some() {
        return;
    }
    let Some(at) = tab.preview.pointer else {
        return;
    };
    let hit = tab
        .compile
        .last_good
        .as_ref()
        .and_then(|good| good.notebook.as_ref()?.hit(at));
    if let Some(PageHit::Timing { label }) = hit {
        app.open_timing_figure_menu(id, label, at);
    }
}

fn notebook_page_menu_picked(app: &mut Signex, id: ProjectId, action: CardAction) -> Task<Message> {
    let Some(found) = app
        .ui_state
        .notebook_tabs
        .get_mut(&id)
        .and_then(|tab| tab.preview.menu.take())
    else {
        return Task::none();
    };
    // Show in source belongs to this tab (question 19).
    if action == CardAction::ShowInSource {
        return app.notebook_show_in_source(id, &found.reference);
    }
    app.handle_notebook_reference_message(
        crate::app::notebook_references::NotebookReferenceMsg::CardActionPicked {
            reference: found.reference,
            action,
        },
    )
}

fn show_page_reference(app: &mut Signex, id: ProjectId, found: &PageReference) {
    app.notebook_reference_shown(id, Some(&found.reference));
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
        tab.preview.card_anchor = tab.card.is_some().then_some(found.rect);
    }
}

impl NotebookTab {
    /// Count the uses of a stale card's reference on the shown page into
    /// `card_on_page`, once the card, the page or the compile changed: the
    /// lane reads the count, it does not walk the page each redraw.
    pub(super) fn count_card_on_page(&mut self) {
        self.card_on_page = self
            .card
            .as_ref()
            .filter(|(card, _)| matches!(card.facts, CardFacts::Stale { .. }))
            .and_then(|(card, _)| uses_on_shown_page(self, &card.reference));
    }
}

/// How many uses of `reference` the shown page of the last good compile
/// prints (a stale card's "In this page", #3470); `None` with no compile.
fn uses_on_shown_page(tab: &NotebookTab, reference: &Reference) -> Option<usize> {
    let notebook = tab.compile.last_good.as_ref()?.notebook.as_ref()?;
    let on_page = notebook.references_on(tab.page);
    Some(
        on_page
            .iter()
            .filter(|found| &found.reference == reference)
            .count(),
    )
}

/// The reference at `at` on the shown page of the last good compile.
fn reference_at(tab: &NotebookTab, at: PagePoint) -> Option<PageReference> {
    let notebook = tab.compile.last_good.as_ref()?.notebook.as_ref()?;
    notebook
        .references_on(at.page)
        .into_iter()
        .find(|found| found.rect.contains(at))
}

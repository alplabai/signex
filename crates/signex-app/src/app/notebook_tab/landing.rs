//! The notebook tab opened from the schematic (#3090, #3092, mockup row
//! 197). A badge click or Open in notebook names a block: the tab lands on
//! it now when it holds the file's text, else once the read lands, so the
//! read never puts the cursor back on line 1. The block is found again
//! when the file moved it (`signex_notebook::find_block`), rung for two
//! seconds in the editor and on the page, and after a badge click a banner
//! steps through the badge's blocks and goes back to the sheet. A
//! cross-probe from the tab keeps where it was left: Back to notebook puts
//! back the cursor line, the preview page and the preview scroll.
//! Behaviour: `docs/NOTEBOOK_ANNOTATIONS.md`, "From the schematic to the
//! notebook".

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use iced::Task;
use iced::widget::operation::Animation;
use iced::widget::operation::scrollable::{AbsoluteOffset, scroll_to};
use signex_i18n::{ids, t};
use signex_notebook::{BlockLines, BlockMention, BlockSought, Reference, find_block};

use super::open::MAIN_FILE;
use super::{Load, NotebookMsg};
use crate::app::handlers::canvas::SheetOpen;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// How long a block landed on stays rung (mockup row 197).
pub const RING_TIME: Duration = Duration::from_secs(2);
/// How often a held ring is checked for its end.
const RING_TICK: Duration = Duration::from_millis(250);
/// The preview page's scrollable.
pub(super) const PREVIEW_SCROLL_ID: &str = "notebook-preview-page";
/// The code editor's scrollable.
pub(super) const EDITOR_SCROLL_ID: &str = "notebook-editor-code";

/// Where a tab lands once it holds its file's text.
#[derive(Debug, Clone, PartialEq)]
pub struct Landing {
    /// The notebook file, a path inside `notebook/`.
    pub file: String,
    /// The 1-based file line the block was read on.
    pub line: u32,
    /// The block itself, when it is known: found again if it moved.
    pub block: Option<BlockSought>,
}

/// A block rung after a landing, until `until`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    pub lines: BlockLines,
    pub until: Instant,
    /// The preview was moved to the block's page.
    pub paged: bool,
}

/// A badge click's banner: the part, the badge's blocks, the one shown
/// and the sheet the click was on.
#[derive(Debug, Clone, PartialEq)]
pub struct SchematicOrigin {
    pub part: String,
    pub blocks: Vec<BlockMention>,
    /// The block shown, 0-based.
    pub at: usize,
    pub sheet: Option<PathBuf>,
}

/// Where the tab was when a cross-probe left it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeftAt {
    /// The cursor's 1-based file line.
    pub line: u32,
    pub page: usize,
    /// The preview's scroll offset, px.
    pub scroll: (f32, f32),
}

/// What the schematic set on a tab. View state, never written.
#[derive(Debug, Default)]
pub struct FromSchematic {
    pub landing: Option<Landing>,
    pub ring: Option<Ring>,
    pub origin: Option<SchematicOrigin>,
    pub left_at: Option<LeftAt>,
}

impl Signex {
    /// Land `id`'s tab at `landing`: now when it holds the file's text,
    /// else once the read lands.
    pub(crate) fn land_notebook_tab(&mut self, id: ProjectId, landing: Landing) -> Task<Message> {
        land_notebook_tab(self, id, landing)
    }

    /// The read landed: the landing it was waiting for.
    pub(super) fn land_pending_block(&mut self, id: ProjectId) -> Task<Message> {
        land_pending_block(self, id)
    }

    /// Put the cursor on the block of `landing` and ring it. A block that
    /// is no longer in the file leaves the cursor on the first body line
    /// and says so in Messages (decision Q5).
    fn apply_landing(&mut self, id: ProjectId, landing: &Landing) -> Task<Message> {
        apply_landing(self, id, landing)
    }

    /// A compile landed: a ring waiting for the first compile's pages
    /// moves the preview to its block's page.
    pub(super) fn page_to_ring(&mut self, id: ProjectId) -> Task<Message> {
        page_to_ring(self, id)
    }

    /// A ring tick at `at`: a ring whose time is up ends.
    pub(super) fn notebook_ring_ticked(&mut self, id: ProjectId, at: Instant) {
        notebook_ring_ticked(self, id, at)
    }

    /// The ticks that end the rings; none while no tab holds one.
    pub(crate) fn notebook_ring_subscription(&self) -> iced::Subscription<Message> {
        notebook_ring_subscription(self)
    }

    /// Scroll the code editor so the cursor's line is in view, a few lines
    /// below the top (the editor does not scroll its frame by itself).
    pub(super) fn reveal_notebook_cursor(&self, id: ProjectId) -> Task<Message> {
        reveal_notebook_cursor(self, id)
    }

    /// The block `mention` names, as the notebook read last saw it: its id
    /// comes from that read when the read has the block.
    pub(crate) fn block_sought(&self, mention: &BlockMention) -> BlockSought {
        block_sought(self, mention)
    }

    /// A badge click (mockup row 197): `project`'s notebook opens at block
    /// `at` of the badge (the first for a plain click, a row of the
    /// Alt+click menu, #3211), under the banner naming `part`, which steps
    /// through `blocks` and goes back to `sheet`.
    pub(crate) fn open_notebook_from_badge(
        &mut self,
        project: ProjectId,
        part: String,
        blocks: Vec<BlockMention>,
        at: usize,
        sheet: Option<PathBuf>,
    ) -> Task<Message> {
        open_notebook_from_badge(self, project, part, blocks, at, sheet)
    }

    /// The landing of the block `mention` names.
    pub(crate) fn landing_of(&self, mention: &BlockMention) -> Landing {
        landing_of(self, mention)
    }

    /// The banner's Next block: the badge's next block, the first after
    /// the last.
    pub(super) fn notebook_origin_next(&mut self, id: ProjectId) -> Task<Message> {
        notebook_origin_next(self, id)
    }

    /// The banner's Back to schematic: the banner closes and the sheet the
    /// badge was clicked on comes forward.
    pub(super) fn notebook_origin_back(&mut self, id: ProjectId) -> Task<Message> {
        notebook_origin_back(self, id)
    }

    /// A cross-probe of `reference` leaves `id`'s tab: keep the cursor
    /// line, the page and the preview scroll for Back to notebook. The
    /// title of the section that holds the reference, for the strip over
    /// the sheet (#3470).
    pub(crate) fn note_notebook_left(
        &mut self,
        id: ProjectId,
        reference: &Reference,
    ) -> Option<String> {
        note_notebook_left(self, id, reference)
    }

    /// Back to notebook: `id`'s tab comes forward where the cross-probe
    /// left it (decision Q10): the cursor line, the preview page held
    /// there and the preview scroll; the editor scrolls to the cursor.
    pub(crate) fn return_to_notebook_tab(&mut self, id: ProjectId) -> Task<Message> {
        return_to_notebook_tab(self, id)
    }
}

fn land_notebook_tab(app: &mut Signex, id: ProjectId, landing: Landing) -> Task<Message> {
    let ready = app
        .notebook_parts(id)
        .is_some_and(|(doc, tab)| doc.load != Load::Reading && tab.text.is_some());
    if ready {
        return app.apply_landing(id, &landing);
    }
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
        tab.from_schematic.landing = Some(landing);
    }
    Task::none()
}

fn land_pending_block(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let landing = app
        .ui_state
        .notebook_tabs
        .get_mut(&id)
        .and_then(|tab| tab.from_schematic.landing.take());
    match landing {
        Some(landing) => app.apply_landing(id, &landing),
        None => Task::none(),
    }
}

fn apply_landing(app: &mut Signex, id: ProjectId, landing: &Landing) -> Task<Message> {
    if landing.file != MAIN_FILE {
        return Task::none();
    }
    let found = match &landing.block {
        None => Some(BlockLines {
            first: landing.line,
            last: landing.line,
        }),
        Some(sought) => app
            .notebook_tab_file_text(id)
            .and_then(|text| find_block(&text, sought)),
    };
    let Some(lines) = found else {
        let title = landing
            .block
            .as_ref()
            .map_or("", |block| block.title.as_str());
        let line = t!(
            app.ui_state.i18n, ids::NOTEBOOK_REF_BLOCK_GONE,
            "block" => title, "line" => landing.line
        );
        crate::diagnostics::log_info(line.into_string());
        let first = app.notebook_parts(id).map(|(doc, _)| doc.file_line(0));
        if let Some(first) = first {
            app.notebook_line_picked(id, first);
        }
        return app.reveal_notebook_cursor(id);
    };
    app.notebook_line_picked(id, lines.first);
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id)
        && landing.block.is_some()
    {
        tab.from_schematic.ring = Some(Ring {
            lines,
            until: Instant::now() + RING_TIME,
            paged: tab.compile.last_good.is_some(),
        });
    }
    let follow = app.notebook_follow_cursor(id);
    Task::batch([follow, app.reveal_notebook_cursor(id)])
}

fn page_to_ring(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    let waiting = tab.compile.last_good.is_some()
        && tab.from_schematic.ring.as_mut().is_some_and(|ring| {
            let waiting = !ring.paged;
            ring.paged = true;
            waiting
        });
    if waiting {
        return app.notebook_follow_cursor(id);
    }
    Task::none()
}

fn notebook_ring_ticked(app: &mut Signex, id: ProjectId, at: Instant) {
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id)
        && tab.from_schematic.ring.is_some_and(|ring| at >= ring.until)
    {
        tab.from_schematic.ring = None;
    }
}

fn notebook_ring_subscription(app: &Signex) -> iced::Subscription<Message> {
    let ringing: Vec<ProjectId> = app
        .ui_state
        .notebook_tabs
        .iter()
        .filter(|(_, tab)| tab.from_schematic.ring.is_some())
        .map(|(id, _)| *id)
        .collect();
    iced::Subscription::batch(ringing.into_iter().map(|id| {
        iced::time::every(RING_TICK)
            .with(id)
            .map(|(project_id, at)| Message::from(NotebookMsg::RingTicked { project_id, at }))
    }))
}

fn reveal_notebook_cursor(app: &Signex, id: ProjectId) -> Task<Message> {
    let Some((doc, tab)) = app.notebook_parts(id) else {
        return Task::none();
    };
    let Some(text) = tab.text.as_ref() else {
        return Task::none();
    };
    let shown = text.folds.shown_line(text.cursor().0);
    let y = super::view::line_offset(shown, doc.header_lines > 0);
    scroll_to(
        EDITOR_SCROLL_ID,
        AbsoluteOffset {
            x: None,
            y: Some(y),
        },
        Animation::Instant,
    )
}

fn block_sought(app: &Signex, mention: &BlockMention) -> BlockSought {
    let scan = app.ui_state.annotations.scan.as_deref();
    let read = scan.into_iter().flat_map(|scan| &scan.files).find(|file| {
        Path::new(&file.label).ends_with(&mention.file) || file.path.ends_with(&mention.file)
    });
    let annotation = read.and_then(|file| {
        file.annotations
            .iter()
            .find(|a| a.line == mention.line && a.kind == mention.kind)
    });
    match annotation {
        Some(annotation) => BlockSought::of(annotation),
        None => BlockSought {
            kind: mention.kind,
            id: None,
            title: mention.title.clone(),
            line: mention.line,
        },
    }
}

fn open_notebook_from_badge(
    app: &mut Signex,
    project: ProjectId,
    part: String,
    blocks: Vec<BlockMention>,
    at: usize,
    sheet: Option<PathBuf>,
) -> Task<Message> {
    let Some(first) = blocks.get(at).cloned() else {
        return Task::none();
    };
    let open = app.dispatch_notebook_message(NotebookMsg::OpenRequested {
        project: Some(project),
    });
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&project) {
        tab.from_schematic.origin = Some(SchematicOrigin {
            part,
            blocks,
            at,
            sheet,
        });
    }
    let landing = app.landing_of(&first);
    let landed = app.land_notebook_tab(project, landing);
    Task::batch([open, landed])
}

fn landing_of(app: &Signex, mention: &BlockMention) -> Landing {
    Landing {
        file: mention.file.clone(),
        line: mention.line,
        block: Some(app.block_sought(mention)),
    }
}

fn notebook_origin_next(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(origin) = app
        .ui_state
        .notebook_tabs
        .get_mut(&id)
        .and_then(|tab| tab.from_schematic.origin.as_mut())
    else {
        return Task::none();
    };
    if origin.blocks.is_empty() {
        return Task::none();
    }
    origin.at = (origin.at + 1) % origin.blocks.len();
    let mention = origin.blocks[origin.at].clone();
    let landing = app.landing_of(&mention);
    app.land_notebook_tab(id, landing)
}

fn notebook_origin_back(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let origin = app
        .ui_state
        .notebook_tabs
        .get_mut(&id)
        .and_then(|tab| tab.from_schematic.origin.take());
    let Some(sheet) = origin.as_ref().and_then(|origin| origin.sheet.clone()) else {
        return Task::none();
    };
    let (task, refused) = app.open_sheet_outcome(sheet, SheetOpen::plain());
    if refused && let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
        // The notebook stays in front, so the way back stays too.
        tab.from_schematic.origin = origin;
    }
    task
}

fn note_notebook_left(app: &mut Signex, id: ProjectId, reference: &Reference) -> Option<String> {
    let (doc, tab) = app.notebook_parts_mut(id)?;
    let text = tab.text.as_ref()?;
    let line = doc.file_line(text.cursor().0);
    let uses = super::card_actions::use_lines(doc, reference);
    let section = text
        .outline
        .section_of_uses(MAIN_FILE, line, &uses)
        .map(|section| section.title.clone());
    tab.from_schematic.left_at = Some(LeftAt {
        line,
        page: tab.page,
        scroll: (tab.preview.scroll_x, tab.preview.scroll_y),
    });
    section
}

fn return_to_notebook_tab(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let open = app.open_notebook_tab(id);
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return open;
    };
    let Some(left) = tab.from_schematic.left_at.take() else {
        return open;
    };
    if let (Some(body_line), Some(text)) = (doc.body_line(left.line), tab.text.as_mut()) {
        super::edit::move_to_line(text, body_line);
    }
    tab.preview.held = true;
    let drawn = if tab.compile.shown.as_ref().map(|shown| shown.page) == Some(left.page) {
        Task::none()
    } else {
        app.draw_notebook_page(id, left.page)
    };
    let (x, y) = left.scroll;
    let scrolled = scroll_to(
        PREVIEW_SCROLL_ID,
        AbsoluteOffset {
            x: Some(x),
            y: Some(y),
        },
        Animation::Instant,
    );
    Task::batch([open, drawn, scrolled, app.reveal_notebook_cursor(id)])
}

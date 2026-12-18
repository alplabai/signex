//! The notebook tab's view state, kept per project for as long as the
//! project is loaded, beside the notebook document it shows. The document
//! (the file, the body as typed, the chapters, where the file stands) is a
//! `signex_notebook::NotebookDocument` in `DocumentState::notebooks`; this
//! is the editor, the preview, the panels and the margin lane in
//! `UiState::notebook_tabs`. Closing the tab keeps unsaved text, which Save
//! All and the close and quit prompts see (the path is in the dirty set
//! while the body differs from the file).

use std::collections::HashMap;
use std::sync::Arc;

use iced::widget::text_editor;
use signex_notebook::{
    Highlights, NotebookDocument, Outline, Reference, ReferenceCard, Template, outline,
};

pub use signex_notebook::NotebookLoad as Load;

use super::compile::CompileState;
use super::picker::Picker;
use crate::app::state::ProjectId;

/// Source, Split or Preview (mockup row 195). Split is the view a tab opens
/// in (decided as drawn).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    Source,
    #[default]
    Split,
    Preview,
}

impl ViewMode {
    pub const ALL: [ViewMode; 3] = [ViewMode::Source, ViewMode::Split, ViewMode::Preview];

    /// The next view, as Ctrl+\ cycles them.
    pub fn next(self) -> Self {
        match self {
            ViewMode::Source => ViewMode::Split,
            ViewMode::Split => ViewMode::Preview,
            ViewMode::Preview => ViewMode::Source,
        }
    }

    /// The token a command names the view by.
    pub fn token(self) -> &'static str {
        match self {
            ViewMode::Source => "source",
            ViewMode::Split => "split",
            ViewMode::Preview => "preview",
        }
    }

    pub fn parse(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|view| view.token() == token)
    }

    pub fn shows_source(self) -> bool {
        self != ViewMode::Preview
    }

    pub fn shows_preview(self) -> bool {
        self != ViewMode::Source
    }
}

/// The side panel: the outline of the document, page thumbnails, or the
/// references it makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidePanel {
    #[default]
    Outline,
    Pages,
    References,
}

impl SidePanel {
    pub const ALL: [SidePanel; 3] = [SidePanel::Outline, SidePanel::Pages, SidePanel::References];

    /// The token a command names the panel by.
    pub fn token(self) -> &'static str {
        match self {
            SidePanel::Outline => "outline",
            SidePanel::Pages => "pages",
            SidePanel::References => "references",
        }
    }

    pub fn parse(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|panel| panel.token() == token)
    }
}

/// The text in the editor (the body after the header) and what is read
/// from it after each edit, in `update`.
pub struct NotebookText {
    /// The whole body, with its undo history: every edit lands here.
    pub content: text_editor::Content,
    /// The Typst colours of every line.
    pub highlights: Arc<Highlights>,
    /// The outline of the text as typed, chapters included.
    pub outline: Outline,
    /// Bumped on every edit; a compile reports the one it read.
    pub generation: u64,
    /// The folded sections (#3213) and the sections of the body.
    pub folds: super::fold::Folding,
}

impl NotebookText {
    pub fn new(body: &str) -> Self {
        let highlights = Highlights::of(body);
        NotebookText {
            content: text_editor::Content::with_text(body),
            folds: super::fold::Folding::of(body, &highlights),
            highlights: Arc::new(highlights),
            outline: Outline::default(),
            generation: 0,
        }
    }

    /// The body as typed.
    pub fn body(&self) -> String {
        self.content.text()
    }

    /// The cursor's 0-based line and column (bytes) in the body.
    pub fn cursor(&self) -> (usize, usize) {
        let position = self.content.cursor().position;
        (position.line, position.index)
    }

    /// Read the outline and the colours again after the body of `doc`
    /// changed.
    pub fn refresh(&mut self, doc: &NotebookDocument) {
        let body = self.body();
        let highlights = Highlights::of(&body);
        self.folds.edited(&mut self.content, &body, &highlights);
        self.highlights = Arc::new(highlights);
        self.outline = outline(&doc.compile_sources());
        self.generation += 1;
    }
}

impl std::fmt::Debug for NotebookText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NotebookText")
            .field("lines", &self.content.line_count())
            .field("generation", &self.generation)
            .finish()
    }
}

/// The margin lane's timeline (mockup row 199): the targets it was opened
/// for (its tabs) and the one shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineTarget {
    pub targets: Vec<Reference>,
    pub shown: Reference,
    /// The quantity picked in the header; `None` until one is (#3390).
    pub quantity: Option<String>,
    /// The measurement block of the card that opened it, whose quantity
    /// shows until one is picked.
    pub from: Option<signex_notebook::BlockId>,
}

impl TimelineTarget {
    /// Whether a compile reading `self` shows the same timeline as one
    /// reading `other`: the same target, picked quantity and opening card
    /// (the tabs beside it do not matter).
    pub fn reads_as(&self, other: &Self) -> bool {
        self.shown == other.shown && self.quantity == other.quantity && self.from == other.from
    }
}

/// One project's notebook tab: what the editor, the preview, the side
/// panel and the margin lane show.
#[derive(Debug, Default)]
pub struct NotebookTab {
    /// The editor's text; `None` while the document has no body.
    pub text: Option<NotebookText>,
    pub view: ViewMode,
    pub panel: SidePanel,
    pub compile: CompileState,
    /// The page the preview shows, 0-based.
    pub page: usize,
    pub block_menu: bool,
    pub picker: Option<Picker>,
    /// The empty state's template card that is picked.
    pub template: Template,
    /// The timeline the margin lane shows, if one is open.
    pub timeline: Option<TimelineTarget>,
    /// The reference card the margin lane shows (mockup row 196), with the
    /// notebook's stale count for its Update all.
    pub card: Option<(ReferenceCard, usize)>,
    /// A stale card's uses on the shown page, its "In this page" (#3470);
    /// counted by `count_card_on_page` when the card, page or compile
    /// changes.
    pub card_on_page: Option<usize>,
    /// The failing Measurements the tab wrote an Issue for (#3097): each
    /// gets one once while the tab is held.
    pub opened_failures: Vec<signex_notebook::BlockId>,
    /// The preview's zoom, its following of the cursor and the pointer on
    /// the page (#3099, #3101, #3094).
    pub preview: super::page_map::PreviewState,
    /// The find bar over the editor, while it is open (#3101).
    pub find: Option<super::find::Find>,
    /// What was opened of the panes the width folds (#3099).
    pub panes: super::panes::PaneFolds,
    /// The page of each Outline row, from the last good compile (#3101).
    pub outline_pages: super::outline_pages::OutlinePages,
    /// Where the schematic sent the tab (mockup row 197): the block it
    /// lands on once the read lands, the ring around it, the banner, and
    /// the place the tab was left at for Back to notebook.
    pub from_schematic: super::landing::FromSchematic,
    /// An Import .typ… asked for while the file was still being read: it is
    /// answered once the read lands, the picker on no notebook file and
    /// otherwise a Messages line saying why it did not run (#3187).
    pub import_pending: bool,
    /// The Python cells' run state (#2977).
    pub cells: crate::app::notebook_cells::CellsTab,
    /// The disk poll of the notebook file (#3082).
    pub disk: super::disk::DiskWatch,
    /// The timing blocks' cascade, completion, figure menu and drawing
    /// cache (#3522).
    pub timing: super::timing::TimingTab,
}

impl NotebookTab {
    /// The editor's text for the body of `doc`, when it has one.
    pub fn show_body(&mut self, doc: &NotebookDocument) {
        self.text = doc.body.as_deref().map(NotebookText::new);
        if let Some(text) = &mut self.text {
            text.refresh(doc);
        }
    }

    /// Whether the editor's cursor is on a line of a Python cell of `doc`'s
    /// main file, its `#python` line and closing fence included, as the
    /// last compile found the cells (#2977, Q69; Caner 2026-11-28 for
    /// Shift+Enter).
    pub fn cursor_in_cell(&self, doc: &NotebookDocument) -> bool {
        let line = self
            .text
            .as_ref()
            .map_or(1, |text| doc.file_line(text.cursor().0));
        self.compile
            .last
            .as_ref()
            .is_some_and(|last| last.cells.spans_line(line))
    }
}

/// Every loaded project's notebook tab, boxed so a project with none costs
/// one pointer in `UiState`, and the cells' app-wide state beside them.
#[derive(Debug, Default)]
pub struct NotebookTabs {
    tabs: HashMap<ProjectId, NotebookTab>,
    /// The Python runtime and Preferences ▸ Notebook (#2977).
    pub cells: crate::app::notebook_cells::CellsShared,
    /// Shift is held, as the last modifiers change said: Enter in the find
    /// field steps back with it, since the field's submit carries no
    /// modifiers (DECISIONS 2026-11-29).
    pub shift_held: bool,
    /// Ctrl (Cmd on macOS) is held: a click on a reference in the page
    /// opens its sheet in a tab of its own, since the click carries no
    /// modifiers (#3212).
    pub command_held: bool,
}

impl NotebookTabs {
    /// No tab yet, with the cells' preferences `prefs`.
    pub fn with_cell_prefs(prefs: crate::app::notebook_cells::CellPrefs) -> Self {
        let mut tabs = Self::default();
        tabs.cells.draft = crate::app::notebook_cells::CellPrefsDraft::of(&prefs);
        tabs.cells.prefs = prefs;
        tabs
    }
}

impl std::ops::Deref for NotebookTabs {
    type Target = HashMap<ProjectId, NotebookTab>;

    fn deref(&self) -> &Self::Target {
        &self.tabs
    }
}

impl std::ops::DerefMut for NotebookTabs {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.tabs
    }
}

impl crate::app::Signex {
    /// `id`'s notebook document and its tab, for an edit that changes both.
    pub(crate) fn notebook_parts_mut(
        &mut self,
        id: ProjectId,
    ) -> Option<(&mut NotebookDocument, &mut NotebookTab)> {
        notebook_parts_mut(self, id)
    }

    /// `id`'s notebook document and its tab.
    pub(crate) fn notebook_parts(
        &self,
        id: ProjectId,
    ) -> Option<(&NotebookDocument, &NotebookTab)> {
        notebook_parts(self, id)
    }
}

fn notebook_parts_mut(
    app: &mut crate::app::Signex,
    id: ProjectId,
) -> Option<(&mut NotebookDocument, &mut NotebookTab)> {
    let doc = app.document_state.notebooks.get_mut(&id)?;
    let tab = app.ui_state.notebook_tabs.get_mut(&id)?;
    Some((doc, tab))
}

fn notebook_parts(
    app: &crate::app::Signex,
    id: ProjectId,
) -> Option<(&NotebookDocument, &NotebookTab)> {
    let doc = app.document_state.notebooks.get(&id)?;
    let tab = app.ui_state.notebook_tabs.get(&id)?;
    Some((doc, tab))
}

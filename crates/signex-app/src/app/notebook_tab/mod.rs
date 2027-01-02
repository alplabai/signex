//! The Design Notebook tab (#2795, mockup row 195): the fourth document
//! mode, beside sheets, boards and libraries. The project's
//! `notebook/design.snxnbk` in a Typst code editor with line numbers,
//! highlighting and gutter marks, its compiled pages beside it (recompiled
//! as you type, the last good compile kept under an error), an Outline,
//! Pages and References side panel, the insert toolbar, the Problems strip
//! and the compile status in the footer. With no notebook yet the tab shows
//! the empty state: two templates and Import .typ; nothing is written to
//! disk before Save. Behaviour: `docs/DESIGN_NOTEBOOK_TAB.md`.
//!
//! The file, the outline, the highlighting, the insert text and the compile
//! are `signex-notebook`'s; this module holds the tab's state, runs the
//! reads, compiles and saves in tasks, and draws.

mod card_actions;
mod commands;
mod compile;
mod disk;
mod edit;
mod failing;
mod find;
mod fold;
pub(crate) mod highlighter;
mod keys;
mod landing;
mod lane;
mod open;
mod outline_pages;
mod page_focus;
mod page_map;
mod panes;
mod picker;
mod save;
mod state;
mod timing;
mod update;
mod view;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cards;
#[cfg(test)]
mod tests_chrome;
#[cfg(test)]
mod tests_data_loss;
#[cfg(test)]
mod tests_disk;
#[cfg(test)]
mod tests_edit;
#[cfg(test)]
mod tests_failing;
#[cfg(test)]
mod tests_fold;
#[cfg(test)]
mod tests_landing;
#[cfg(test)]
mod tests_lane;
#[cfg(test)]
mod tests_overdue;
#[cfg(test)]
mod tests_page_focus;
#[cfg(test)]
mod tests_preview;
#[cfg(test)]
mod tests_recovery;
#[cfg(test)]
mod tests_replace;
#[cfg(test)]
mod tests_revision;
#[cfg(test)]
mod tests_save;
#[cfg(test)]
mod tests_timing;
#[cfg(test)]
mod tests_view;

use std::path::PathBuf;
use std::sync::Arc;

use iced::widget::text_editor;
use signex_notebook::{Insertion, Reference, Template};

pub(crate) use commands::{notebook_compile, notebook_insert, notebook_view};
pub use compile::{CompileOutcome, CompileState, Lane, ShownPage};
// The design report tab draws its pages as the preview does (#2978).
pub(crate) use compile::{PREVIEW_PIXELS_PER_PT, handle as page_handle, page_colours};
pub use landing::Landing;
pub use open::NotebookRead;
pub use outline_pages::OutlinePages;
pub use page_map::{PreviewState, Zoom};
pub use picker::Picker;
pub use state::{
    Load, NotebookTab, NotebookTabs, NotebookText, SidePanel, TimelineTarget, ViewMode,
};
pub use timing::TimingMsg;
pub(crate) use timing::{timing_svg_answer, timing_svg_refused};

use crate::app::state::ProjectId;

/// What happened on a project's Design Notebook. Namespaced under
/// `ProjectMsg::Notebook`; each names its project, so an edit never lands
/// on a project that replaced it. The project-level requests (open,
/// generate, export, badges) are resolved by `notebook_project`.
#[derive(Debug, Clone)]
pub enum NotebookMsg {
    /// Project ▸ Design Notebook, Add New ▸ Design Notebook, a Projects
    /// row or a command: open or focus the notebook tab of `project`, or of
    /// the active document's project.
    OpenRequested {
        project: Option<ProjectId>,
    },
    /// Project ▸ Design Notebook ▸ Generate from Project… or the tab's
    /// Generate button (mockup row 201).
    GenerateRequested {
        project: Option<ProjectId>,
    },
    /// File ▸ Export ▸ Design Notebook PDF… or the tab's Export PDF…
    /// button (mockup row 202).
    ExportPdfRequested {
        project: Option<ProjectId>,
    },
    /// View ▸ Notebook Badges (mockup row 197).
    BadgesToggled,
    /// Generate design notebook (#2945, mockup row 201): its options dialog
    /// and its runs, routed to the `notebook_generate` slice.
    Generate(crate::app::NotebookGenerateMsg),
    /// The read of the notebook file and its chapters finished.
    Read {
        project_id: ProjectId,
        result: Result<Arc<NotebookRead>, String>,
    },
    /// Something happened in the code editor: a key, a click, a paste.
    TextActed {
        project_id: ProjectId,
        action: text_editor::Action,
    },
    /// Copy was pressed in the code editor while a section is folded: the
    /// selection goes on the clipboard from the body, hidden lines
    /// included (#3428).
    SelectionCopied {
        project_id: ProjectId,
    },
    /// Cut was pressed in the code editor while a section is folded: what
    /// goes on the clipboard is what is deleted (#3428).
    SelectionCut {
        project_id: ProjectId,
    },
    /// Source, Split or Preview was picked.
    ViewPicked {
        project_id: ProjectId,
        view: ViewMode,
    },
    /// Ctrl+\ on the tab: the next of Source, Split and Preview.
    ViewCycled {
        project_id: ProjectId,
    },
    /// Outline, Pages or References was picked.
    PanelPicked {
        project_id: ProjectId,
        panel: SidePanel,
    },
    /// An outline row, a reference row or a Problems row was pressed: the
    /// cursor moves to its line in the notebook file.
    LinePicked {
        project_id: ProjectId,
        line: u32,
    },
    /// A heading's fold control in the gutter: its section folds or
    /// unfolds (#3213). `heading` is its 0-based body line.
    SectionFoldToggled {
        project_id: ProjectId,
        heading: usize,
    },
    /// A toolbar button or a Block menu row: insert at the cursor.
    InsertPressed {
        project_id: ProjectId,
        insertion: Insertion,
    },
    /// The Block button: its dropdown (Note, Issue, Decision, Python cell)
    /// opens or closes, or a press off the open dropdown closes it.
    BlockMenuToggled {
        project_id: ProjectId,
    },
    /// Insert reference, or `@` typed in the editor: the picker opens.
    PickerOpened {
        project_id: ProjectId,
    },
    PickerQueryChanged {
        project_id: ProjectId,
        query: String,
    },
    /// Up or Down in the picker.
    PickerMoved {
        project_id: ProjectId,
        down: bool,
    },
    /// Enter in the picker, or a row pressed: insert the row's call.
    PickerChosen {
        project_id: ProjectId,
        row: Option<usize>,
    },
    PickerClosed {
        project_id: ProjectId,
    },
    /// A row of the picker's list was pressed: insert its call.
    PickerEntryPicked {
        project_id: ProjectId,
        reference: Reference,
    },
    /// A References row was pressed: its card shows in the margin lane
    /// (`None` closes it, mockup row 196).
    ReferenceShown {
        project_id: ProjectId,
        reference: Option<Reference>,
    },
    /// A reference card, a notebook badge or a timeline tab opens the
    /// timeline of `reference` in the margin lane (mockup row 199).
    TimelineOpened {
        project_id: ProjectId,
        reference: Reference,
    },
    TimelineClosed {
        project_id: ProjectId,
    },
    /// A quantity was picked in the timeline's header (#3390).
    TimelineQuantityPicked {
        project_id: ProjectId,
        quantity: String,
    },
    /// A timeline reading was pressed: the cursor moves to its block.
    TimelineReadingClicked {
        project_id: ProjectId,
        file: String,
        line: u32,
    },
    /// The timeline's export CSV: the save dialog opens.
    TimelineExportPressed {
        project_id: ProjectId,
    },
    /// The save dialog closed (`None`: cancelled).
    TimelineExportChosen {
        project_id: ProjectId,
        path: Option<crate::io_ports::SavePick>,
    },
    /// Mark still valid on the stale card of the attachment `file` (its
    /// path inside `notebook/attachments/`) written in the notebook file
    /// `source_file`; found again where it is now when it is applied.
    AttachmentMarkedValid {
        project_id: ProjectId,
        file: String,
        source_file: String,
    },
    /// Re-measure… on a stale card: a new Measurement block at the cursor.
    RemeasurePressed {
        project_id: ProjectId,
    },
    /// Show change on a stale card: the part whose value changed.
    ChangeShown {
        project_id: ProjectId,
        part: String,
    },
    /// A compile finished.
    Compiled {
        project_id: ProjectId,
        outcome: Arc<CompileOutcome>,
    },
    /// The thread of a compile stopped at its limit ended (#3080).
    OverdueCompileEnded {
        project_id: ProjectId,
    },
    /// The page navigator: the previous or the next page.
    PageStepped {
        project_id: ProjectId,
        forward: bool,
    },
    /// A page thumbnail was pressed, 0-based.
    PagePicked {
        project_id: ProjectId,
        page: usize,
    },
    /// A page drawn for the preview after a page change landed.
    PageDrawn {
        project_id: ProjectId,
        generation: u64,
        page: usize,
        image: Arc<signex_notebook::PageImage>,
    },
    /// F8, or Go to error: the cursor moves to the next problem.
    NextProblemRequested {
        project_id: ProjectId,
    },
    /// Save, or Ctrl+S on the tab.
    SavePressed {
        project_id: ProjectId,
    },
    /// A save finished; `written` is the file text it wrote.
    /// `changed_on_disk`: it was refused because the file changed on disk
    /// or appeared since it was read (#3082).
    Saved {
        project_id: ProjectId,
        written: String,
        result: Result<(), String>,
        changed_on_disk: bool,
    },
    /// The disk poll read the notebook file (#3082): `expected` is the
    /// fingerprint of the text the document knew when the read began,
    /// `changed` the file's when it holds something else.
    DiskPolled {
        project_id: ProjectId,
        expected: crate::persist::ContentHash,
        changed: Option<crate::persist::ContentHash>,
    },
    /// The read for Reload from disk finished (#3082); `body` is the text
    /// as typed when it began, so an edit made meanwhile is not dropped.
    Reloaded {
        project_id: ProjectId,
        body: Option<String>,
        result: Result<Arc<NotebookRead>, String>,
    },
    /// The empty state: a template card was picked.
    TemplateSelected {
        project_id: ProjectId,
        template: Template,
    },
    /// The empty state's Create from template: a new notebook from
    /// `template`, unsaved.
    TemplatePicked {
        project_id: ProjectId,
        template: Template,
    },
    /// The empty state's Import .typ files…: the picker opens.
    ImportPressed {
        project_id: ProjectId,
    },
    /// The picker closed (`None`: cancelled).
    ImportPicked {
        project_id: ProjectId,
        paths: Option<Vec<PathBuf>>,
    },
    /// The picked `.typ` files were read, in order.
    ImportRead {
        project_id: ProjectId,
        result: Result<String, String>,
    },
    /// `notebook_compile`'s compile finished: answer the caller waiting on
    /// it.
    CommandCompiled {
        project_id: ProjectId,
        waiting: Box<crate::app::agent::WaitingCommand>,
        path: PathBuf,
        answer: Arc<Result<serde_json::Value, signex_i18n::Translatable>>,
    },
    /// Esc on the tab: the picker, else the page's reference menu, else the
    /// find bar, else the side panel open over the editor, else the Block
    /// menu, closes.
    EscapePressed {
        project_id: ProjectId,
    },
    /// The preview's zoom readout: −, +, Fit width or Ctrl+wheel over the
    /// page (mockup row 195).
    ZoomPicked {
        project_id: ProjectId,
        zoom: Zoom,
    },
    /// The pointer moved on the preview page (`None`: it left the page).
    PageHovered {
        project_id: ProjectId,
        at: Option<signex_notebook::PagePoint>,
    },
    /// The pointer rested on a reference for the hover delay; `serial`
    /// names the wait.
    PageHoverSettled {
        project_id: ProjectId,
        serial: u64,
    },
    /// A click on the preview page, where the pointer last moved.
    PageClicked {
        project_id: ProjectId,
    },
    /// A right-click on the preview page: the reference menu.
    PageMenuRequested {
        project_id: ProjectId,
    },
    /// A row of the page's reference menu was pressed.
    PageMenuPicked {
        project_id: ProjectId,
        action: signex_notebook::CardAction,
    },
    /// Tab (`forward`) or Shift+Tab with the page holding the keyboard:
    /// the next or the previous reference takes the focus (#3212).
    ReferenceFocusStepped {
        project_id: ProjectId,
        forward: bool,
    },
    /// Enter on the focused reference (#3212).
    FocusedReferenceActivated {
        project_id: ProjectId,
    },
    /// The context-menu key on the focused reference (#3212).
    FocusedReferenceMenuRequested {
        project_id: ProjectId,
    },
    /// Ctrl+F on the tab: the find bar opens over the editor (#3101).
    FindOpened {
        project_id: ProjectId,
    },
    FindQueryChanged {
        project_id: ProjectId,
        query: String,
    },
    /// F3 or Next (`forward`), Shift+F3 or Previous: the next or the
    /// previous match is selected.
    FindStepped {
        project_id: ProjectId,
        forward: bool,
    },
    /// Enter in the find field: the next match, or with Shift held the
    /// previous one (DECISIONS 2026-11-29).
    FindSubmitted {
        project_id: ProjectId,
    },
    /// The find bar's close button, or Esc.
    FindClosed {
        project_id: ProjectId,
    },
    /// The toggle of the margin lane folded over the page (#3099).
    LaneFoldToggled {
        project_id: ProjectId,
    },
    /// A button of the folded side panel's strip (#3099).
    SideStripPicked {
        project_id: ProjectId,
        panel: SidePanel,
    },
    /// Show in source on a card in the lane, or in the page's reference
    /// menu: the cursor moves to the reference's first use (question 19).
    ShowInSourcePressed {
        project_id: ProjectId,
        reference: Reference,
    },
    /// Update all on a stale card in the lane: every renamed reference is
    /// updated in the tab's text.
    UpdateAllStalePressed {
        project_id: ProjectId,
    },
    /// The preview page was scrolled to `(x, y)` px: the lane's card stays
    /// level with its reference, and Back to notebook restores it.
    PreviewScrolled {
        project_id: ProjectId,
        x: f32,
        y: f32,
    },
    /// The ring around a block landed on is checked at `at` (mockup row
    /// 197: rung for two seconds).
    RingTicked {
        project_id: ProjectId,
        at: std::time::Instant,
    },
    /// The badge banner's Next block.
    OriginNextPressed {
        project_id: ProjectId,
    },
    /// The badge banner's Back to schematic.
    OriginBackPressed {
        project_id: ProjectId,
    },
    /// The Python cells (#2977, mockup row 200), routed to the
    /// `notebook_cells` slice.
    Cells(crate::app::notebook_cells::NotebookCellsMsg),
    /// The timing blocks (#3522, mockup row 230): the Block menu's cascade,
    /// the `#wav…` completion and a timing figure's menu.
    Timing(TimingMsg),
}

impl From<NotebookMsg> for crate::app::Message {
    fn from(msg: NotebookMsg) -> Self {
        crate::app::Message::Project(crate::app::ProjectMsg::Notebook(msg))
    }
}

impl NotebookMsg {
    /// The project the message is for; `None` for a project-level request
    /// that names none, and for the badges toggle.
    pub fn project_id(&self) -> Option<ProjectId> {
        use NotebookMsg as M;
        match self {
            M::OpenRequested { project }
            | M::GenerateRequested { project }
            | M::ExportPdfRequested { project } => *project,
            M::BadgesToggled | M::Generate(_) => None,
            M::Cells(msg) => msg.project_id(),
            M::Timing(msg) => Some(msg.project_id()),
            M::Read { project_id, .. }
            | M::TextActed { project_id, .. }
            | M::SelectionCopied { project_id }
            | M::SelectionCut { project_id }
            | M::ViewPicked { project_id, .. }
            | M::ViewCycled { project_id }
            | M::PanelPicked { project_id, .. }
            | M::LinePicked { project_id, .. }
            | M::SectionFoldToggled { project_id, .. }
            | M::InsertPressed { project_id, .. }
            | M::BlockMenuToggled { project_id }
            | M::PickerOpened { project_id }
            | M::PickerQueryChanged { project_id, .. }
            | M::PickerMoved { project_id, .. }
            | M::PickerChosen { project_id, .. }
            | M::PickerClosed { project_id }
            | M::PickerEntryPicked { project_id, .. }
            | M::ReferenceShown { project_id, .. }
            | M::TimelineOpened { project_id, .. }
            | M::TimelineClosed { project_id }
            | M::TimelineQuantityPicked { project_id, .. }
            | M::TimelineReadingClicked { project_id, .. }
            | M::TimelineExportPressed { project_id }
            | M::TimelineExportChosen { project_id, .. }
            | M::AttachmentMarkedValid { project_id, .. }
            | M::RemeasurePressed { project_id }
            | M::ChangeShown { project_id, .. }
            | M::Compiled { project_id, .. }
            | M::OverdueCompileEnded { project_id }
            | M::PageStepped { project_id, .. }
            | M::PagePicked { project_id, .. }
            | M::PageDrawn { project_id, .. }
            | M::NextProblemRequested { project_id }
            | M::SavePressed { project_id }
            | M::Saved { project_id, .. }
            | M::DiskPolled { project_id, .. }
            | M::Reloaded { project_id, .. }
            | M::TemplateSelected { project_id, .. }
            | M::TemplatePicked { project_id, .. }
            | M::ImportPressed { project_id }
            | M::ImportPicked { project_id, .. }
            | M::ImportRead { project_id, .. }
            | M::CommandCompiled { project_id, .. }
            | M::EscapePressed { project_id }
            | M::ZoomPicked { project_id, .. }
            | M::PageHovered { project_id, .. }
            | M::PageHoverSettled { project_id, .. }
            | M::PageClicked { project_id }
            | M::PageMenuRequested { project_id }
            | M::PageMenuPicked { project_id, .. }
            | M::ReferenceFocusStepped { project_id, .. }
            | M::FocusedReferenceActivated { project_id }
            | M::FocusedReferenceMenuRequested { project_id }
            | M::FindOpened { project_id }
            | M::FindQueryChanged { project_id, .. }
            | M::FindStepped { project_id, .. }
            | M::FindSubmitted { project_id }
            | M::FindClosed { project_id }
            | M::LaneFoldToggled { project_id }
            | M::SideStripPicked { project_id, .. }
            | M::ShowInSourcePressed { project_id, .. }
            | M::UpdateAllStalePressed { project_id }
            | M::PreviewScrolled { project_id, .. }
            | M::RingTicked { project_id, .. }
            | M::OriginNextPressed { project_id }
            | M::OriginBackPressed { project_id } => Some(*project_id),
        }
    }
}

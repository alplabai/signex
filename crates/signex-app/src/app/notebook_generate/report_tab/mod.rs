//! The design report's tab (#2978, mockup row 201): the report Generate
//! made, opened in its own page tab `<project> — Design Report` as soon as
//! the run lands, unsaved until Save writes
//! `notebook/generated/design-report.snxnbk`. It is read only: Regenerate,
//! Save, the generated sections and their sources, and the pages. The held
//! report stays `DocumentState::generated_reports` (`pending`); the tab
//! keeps its own copy of what it shows, so it still shows the report once
//! Save has written it. Behaviour: `docs/DESIGN_NOTEBOOK_GENERATE.md`.

mod export;
mod update;
mod view;

use std::collections::HashMap;
use std::sync::Arc;

use signex_notebook::generate::GeneratedNotebook;
use signex_notebook::{CompiledNotebook, Outline, PageImage};

use super::{GenerateRequest, NotebookGenerateMsg};
use crate::app::notebook_tab::{OutlinePages, ShownPage};
use crate::app::state::ProjectId;

impl From<ReportTabMsg> for crate::app::Message {
    fn from(msg: ReportTabMsg) -> Self {
        NotebookGenerateMsg::ReportTab(msg).into()
    }
}

/// The answer to closing the tab of a report that is not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAnswer {
    Save,
    Discard,
    Cancel,
}

/// What happened on a project's design report tab, namespaced under
/// `NotebookGenerateMsg::ReportTab`; each names its project.
#[derive(Debug, Clone)]
pub enum ReportTabMsg {
    RegeneratePressed {
        project_id: ProjectId,
    },
    /// Save on the toolbar, or Ctrl+S on the tab.
    SavePressed {
        project_id: ProjectId,
    },
    /// The page step, or a section row: the page to show, 0-based.
    PagePicked {
        project_id: ProjectId,
        page: usize,
    },
    /// The report was compiled and its first page drawn off the UI thread.
    Compiled {
        project_id: ProjectId,
        generation: u64,
        result: Arc<Result<ReportPreview, String>>,
    },
    /// A page of the compiled report was drawn.
    PageDrawn {
        project_id: ProjectId,
        generation: u64,
        page: usize,
        image: Option<Arc<PageImage>>,
    },
    /// The answer to the close prompt.
    CloseAnswered {
        project_id: ProjectId,
        answer: CloseAnswer,
    },
    /// Export PDF… on the toolbar: the save dialog opens.
    ExportPdfPressed {
        project_id: ProjectId,
    },
    /// The save dialog named `path`; a cancel sends nothing. `notebook` is
    /// the compiled report as it was when Export PDF… was pressed, so a
    /// Regenerate during the dialog does not change what is exported.
    ExportPdfPathChosen {
        project_id: ProjectId,
        path: crate::io_ports::SavePick,
        notebook: Arc<CompiledNotebook>,
    },
    /// The PDF of the compiled report was made off the UI thread, or why
    /// not.
    ExportPdfBuilt {
        path: crate::io_ports::SavePick,
        result: Arc<Result<Vec<u8>, String>>,
    },
}

/// What a compile of the report gave.
#[derive(Debug)]
pub struct ReportPreview {
    pub notebook: Arc<CompiledNotebook>,
    /// The page each section starts on.
    pub outline_pages: OutlinePages,
    /// The page drawn, 0-based, and its image.
    pub page: Option<(usize, Arc<PageImage>)>,
}

/// One project's design report tab.
#[derive(Debug, Clone)]
pub struct ReportTab {
    /// The report the tab shows: the held one, or the one Save wrote.
    pub report: GeneratedNotebook,
    /// The run that made it, which Regenerate runs again.
    pub request: GenerateRequest,
    /// The wall clock when the run landed, `14:20`.
    pub generated_at: String,
    /// The report's sections, read from its text.
    pub outline: Outline,
    /// Bumped on every new report; a compile or a page names the one it
    /// drew.
    pub generation: u64,
    pub compiled: Option<Arc<CompiledNotebook>>,
    pub outline_pages: OutlinePages,
    /// The page the preview shows, 0-based.
    pub page: usize,
    pub shown: Option<ShownPage>,
    /// A compile is under way.
    pub drawing: bool,
    /// Why the newest report did not compile, or why Regenerate or Save
    /// made nothing.
    pub problem: Option<String>,
    pub regenerating: bool,
    /// The close prompt is up.
    pub close_asked: bool,
    /// Save was picked in the close prompt: the tab closes once written.
    pub close_after_save: bool,
}

impl ReportTab {
    /// The page count of the newest good compile.
    pub fn page_count(&self) -> usize {
        self.compiled
            .as_ref()
            .map_or(self.report.summary.pages, |notebook| notebook.page_count())
    }
}

/// Every project's design report tab.
pub type ReportTabs = HashMap<ProjectId, ReportTab>;

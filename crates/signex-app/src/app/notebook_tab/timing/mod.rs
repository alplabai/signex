//! Timing blocks in the notebook tab (#3522, mockup row 230): the Block ▾ ▸
//! Timing diagram ▸ cascade, the `#wav…` completion, the blocks' problems
//! in the editor and the status footer, the right-click menu of a timing
//! figure on the page, and `notebook_timing_svg`. What a block is, how it
//! is drawn and the drawing cache are `signex_notebook::timing`'s; this
//! holds the tab's state and routes its messages. Behaviour:
//! `docs/DESIGN_NOTEBOOK_TAB.md`, "Timing blocks".

mod command;
mod completion;
mod figure;
mod notes;

use std::sync::Arc;

use iced::Task;
use signex_i18n::Translatable;
use signex_notebook::PagePoint;
use signex_notebook::timing::TimingCache;

pub(crate) use command::{timing_svg_answer, timing_svg_refused};
pub use completion::Completion;
pub(crate) use completion::completion_at;
pub use notes::{TimingNote, TimingOutcome};
pub(crate) use notes::{draw, status};

use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The right-click menu of a timing figure, open at `at` on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct FigureMenu {
    pub label: String,
    pub at: PagePoint,
}

/// The tab's timing state. View state and the drawing cache; nothing here
/// is written to disk.
#[derive(Debug, Default)]
pub struct TimingTab {
    /// The Block menu's Timing diagram ▸ cascade is open.
    pub cascade: bool,
    pub completion: Option<Completion>,
    pub figure_menu: Option<FigureMenu>,
    /// The drawings of the newest compile, which the next compile, the PDF
    /// export and a broken block's greyed drawing read (Q-N7).
    pub cache: TimingCache,
}

/// What happened to a timing block in the tab. Namespaced under
/// `NotebookMsg::Timing`.
#[derive(Debug, Clone)]
pub enum TimingMsg {
    /// Block ▾ ▸ Timing diagram was pressed: the cascade opens or closes.
    CascadeToggled { project_id: ProjectId },
    /// Up or Down while the completion is open.
    CompletionMoved { project_id: ProjectId, down: bool },
    /// Enter, or a row pressed (`Some`), while the completion is open.
    CompletionAccepted {
        project_id: ProjectId,
        row: Option<usize>,
    },
    /// Copy as SVG in a figure's menu.
    CopySvgPicked { project_id: ProjectId },
    /// The SVG Copy as SVG asked for was drawn, or why there is none.
    SvgDrawn {
        project_id: ProjectId,
        label: String,
        svg: Arc<Result<String, Translatable>>,
    },
    /// Save SVG… in a figure's menu: the save dialog opens.
    SaveSvgPicked { project_id: ProjectId },
    /// The save dialog closed (`None`: cancelled).
    SvgPathPicked {
        project_id: ProjectId,
        label: String,
        path: Option<crate::io_ports::SavePick>,
    },
    /// Show in source in a figure's menu.
    ShowInSourcePicked { project_id: ProjectId },
}

impl TimingMsg {
    pub fn project_id(&self) -> ProjectId {
        match self {
            Self::CascadeToggled { project_id }
            | Self::CompletionMoved { project_id, .. }
            | Self::CompletionAccepted { project_id, .. }
            | Self::CopySvgPicked { project_id }
            | Self::SvgDrawn { project_id, .. }
            | Self::SaveSvgPicked { project_id }
            | Self::SvgPathPicked { project_id, .. }
            | Self::ShowInSourcePicked { project_id } => *project_id,
        }
    }
}

impl Signex {
    /// The timing drawings of `id`'s notebook tab, for the PDF export
    /// (Q-N7); `None` when no tab is held.
    pub(crate) fn notebook_timing_cache(&self, id: ProjectId) -> Option<TimingCache> {
        notebook_timing_cache(self, id)
    }

    /// The timing messages' router: one arm per message, no wildcard.
    pub(in crate::app::notebook_tab) fn dispatch_notebook_timing_message(
        &mut self,
        msg: TimingMsg,
    ) -> Task<Message> {
        dispatch_notebook_timing_message(self, msg)
    }

    /// Enter or a row of the completion: the block is written over what
    /// was typed, as one edit, and the completion closes.
    fn timing_completion_accepted(&mut self, id: ProjectId, row: Option<usize>) -> Task<Message> {
        timing_completion_accepted(self, id, row)
    }

    /// After an editor action: the completion follows what is typed, and
    /// closes on anything but an edit.
    pub(in crate::app::notebook_tab) fn refresh_timing_completion(
        &mut self,
        id: ProjectId,
        edited: bool,
    ) {
        refresh_timing_completion(self, id, edited)
    }
}

fn notebook_timing_cache(app: &Signex, id: ProjectId) -> Option<TimingCache> {
    let tab = app.ui_state.notebook_tabs.get(&id)?;
    Some(tab.timing.cache.clone())
}

fn dispatch_notebook_timing_message(app: &mut Signex, msg: TimingMsg) -> Task<Message> {
    match msg {
        TimingMsg::CascadeToggled { project_id } => {
            if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&project_id) {
                tab.timing.cascade = !tab.timing.cascade;
            }
            Task::none()
        }
        TimingMsg::CompletionMoved { project_id, down } => {
            let tab = app.ui_state.notebook_tabs.get_mut(&project_id);
            if let Some(completion) = tab.and_then(|tab| tab.timing.completion.as_mut()) {
                completion.step(down);
            }
            Task::none()
        }
        TimingMsg::CompletionAccepted { project_id, row } => {
            app.timing_completion_accepted(project_id, row)
        }
        TimingMsg::CopySvgPicked { project_id } => app.timing_svg_copied(project_id),
        TimingMsg::SvgDrawn { label, svg, .. } => app.timing_svg_drawn(&label, &svg),
        TimingMsg::SaveSvgPicked { project_id } => app.timing_svg_save_picked(project_id),
        TimingMsg::SvgPathPicked {
            project_id,
            label,
            path,
        } => app.timing_svg_path_picked(project_id, label, path),
        TimingMsg::ShowInSourcePicked { project_id } => {
            let label = app
                .ui_state
                .notebook_tabs
                .get(&project_id)
                .and_then(|tab| tab.timing.figure_menu.as_ref())
                .map(|menu| menu.label.clone());
            match label {
                Some(label) => app.timing_block_shown(project_id, &label),
                None => Task::none(),
            }
        }
    }
}

fn timing_completion_accepted(
    app: &mut Signex,
    id: ProjectId,
    row: Option<usize>,
) -> Task<Message> {
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return Task::none();
    };
    let Some(open) = tab.timing.completion.take() else {
        return Task::none();
    };
    if doc.is_read_only() {
        return Task::none();
    }
    let (Some(chosen), Some(text)) = (open.chosen(row).cloned(), tab.text.as_mut()) else {
        return Task::none();
    };
    completion::accept(text, &open, &chosen);
    app.notebook_edited(id)
}

fn refresh_timing_completion(app: &mut Signex, id: ProjectId, edited: bool) {
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return;
    };
    tab.timing.completion = match (&tab.text, edited && !doc.is_read_only()) {
        (Some(text), true) => completion_at(doc, text),
        _ => None,
    };
}

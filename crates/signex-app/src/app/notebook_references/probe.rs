//! A cross-probe from the Design Notebook tab (#3092, mockup row 197): the
//! part's sheet comes forward with every other part, wire and label dimmed
//! until the next canvas click or Esc, under a strip naming the notebook
//! section it came from with Back to notebook. The notebook goes on the
//! sheet back history, so Back (Alt+Left) returns to it where it was left.
//! Leaving the sheet ends the probe. See `docs/NOTEBOOK_ANNOTATIONS.md`,
//! "Cross-probe from the notebook".

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_notebook::Reference;

use crate::app::handlers::annotations::open_part_place;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, TabKind};

/// The cross-probe the notebook started, kept in the Annotations state.
#[derive(Debug, Clone, PartialEq)]
pub struct NotebookProbe {
    pub project: ProjectId,
    /// The notebook file, as the back history holds it.
    pub notebook: PathBuf,
    /// The sheet the probe shows; the tab's own path once it is in front.
    pub sheet: PathBuf,
    /// What stays bright while the rest is dimmed; `None` once a canvas
    /// click or Esc ended the dim (decision Q8).
    pub bright: Option<Arc<HashSet<uuid::Uuid>>>,
    /// The section of the notebook that holds the probed reference.
    pub section: Option<String>,
    /// The sheet has come forward since the probe started.
    pub arrived: bool,
}

impl Signex {
    /// A card's Cross-probe or Open sheet while the notebook tab of the
    /// references' project is in front: kept as a probe from the notebook,
    /// then the part's sheet opens as from any card. `None` when the tab in
    /// front is not that notebook or the part has no place in the design.
    pub(super) fn cross_probe_from_notebook(
        &mut self,
        reference: &Reference,
    ) -> Option<Task<Message>> {
        let project = self.ui_state.annotations.target.as_ref()?.0;
        let docs = &self.document_state;
        let front = docs.tabs.get(docs.active_tab)?;
        if front.kind.as_notebook() != Some(project) {
            return None;
        }
        let notebook = front.path.clone();
        let part = reference.component()?;
        let scan = self.ui_state.annotations.scan.clone()?;
        let place = scan.parts.as_ref()?.get(part)?.clone();
        let tab = self.ui_state.notebook_tabs.get(&project);
        let left_before = tab.and_then(|tab| tab.from_schematic.left_at);
        let section = self.note_notebook_left(project, reference);
        // Decision Q9: the notebook goes on the sheet back history.
        let history_before = self.document_view.net_nav.history.clone();
        self.document_view.net_nav.history.visit(&notebook);
        let probe_before = self.ui_state.annotations.probe.replace(NotebookProbe {
            project,
            notebook,
            sheet: place.sheet.clone(),
            bright: Some(Arc::new(HashSet::from([place.symbol]))),
            section,
            arrived: false,
        });
        let (task, refused) = open_part_place(self, &place);
        if refused {
            // The notebook stays in front: it was not left, nothing was
            // visited, and a later open of the sheet must not dim it.
            self.document_view.net_nav.history = history_before;
            self.ui_state.annotations.probe = probe_before;
            if let Some(tab) = self.ui_state.notebook_tabs.get_mut(&project) {
                tab.from_schematic.left_at = left_before;
            }
        }
        Some(task)
    }

    /// The tab in front changed: the badge card goes (#3091), the probe
    /// arrives on its sheet or ends when that sheet is left (decision
    /// Q8), and the canvas dims what the probe keeps dimmed.
    pub(crate) fn notebook_front_tab_changed(&mut self) {
        self.ui_state.annotations.hovered_badge = None;
        self.ui_state.annotations.badge_menu = None;
        let docs = &self.document_state;
        let front = docs
            .tabs
            .get(docs.active_tab)
            .filter(|tab| matches!(tab.kind, TabKind::Schematic))
            .map(|tab| tab.path.clone());
        let mut left = false;
        if let Some(probe) = self.ui_state.annotations.probe.as_mut() {
            match front {
                // The sheet comes forward under the spelling its tab
                // holds, which may differ from the design read's.
                Some(sheet) if !probe.arrived && sheet.file_name() == probe.sheet.file_name() => {
                    probe.sheet = sheet;
                    probe.arrived = true;
                }
                Some(sheet) => left = !probe.arrived || sheet != probe.sheet,
                None => left = probe.arrived,
            }
        }
        if left {
            self.ui_state.annotations.probe = None;
        }
        self.sync_probe_focus();
    }

    /// A click on the canvas or Esc: the dim of a probe ends; its strip
    /// stays while the sheet is in front.
    pub(crate) fn end_notebook_probe_dim(&mut self) {
        let ended = self
            .ui_state
            .annotations
            .probe
            .as_mut()
            .and_then(|probe| probe.bright.take())
            .is_some();
        if ended {
            self.sync_probe_focus();
        }
    }

    /// The probe on the sheet in view, once it has arrived there.
    pub(crate) fn probe_in_view(&self) -> Option<&NotebookProbe> {
        let probe = self.ui_state.annotations.probe.as_ref()?;
        let docs = &self.document_state;
        let front = docs.tabs.get(docs.active_tab)?;
        (probe.arrived && matches!(front.kind, TabKind::Schematic) && front.path == probe.sheet)
            .then_some(probe)
    }

    /// Give the main canvas what the probe keeps bright, on its sheet, and
    /// the PCB "dim others" amount the rest dims by (decision Q7, #3217).
    pub(crate) fn sync_probe_focus(&mut self) {
        let bright = self.probe_in_view().and_then(|probe| probe.bright.clone());
        let dim = self.ui_state.pcb_dim_others_percent;
        self.interaction_state.canvas.set_probe_focus(bright, dim);
    }

    /// The strip's Back to notebook: through the back history when the
    /// notebook is the step back, else straight to its tab.
    pub(super) fn back_to_notebook(&mut self) -> Task<Message> {
        let Some(probe) = self.ui_state.annotations.probe.clone() else {
            return Task::none();
        };
        let history = &self.document_view.net_nav.history;
        if history.peek(false) == Some(probe.notebook.as_path()) {
            return self.step_sheet_history(false);
        }
        self.return_to_notebook_tab(probe.project)
    }

    /// A back or forward step whose entry is the notebook file `path`: its
    /// tab comes forward where it was left, and the history moves as for
    /// a sheet. `None` when `path` is no notebook file.
    pub(crate) fn step_history_to_notebook(
        &mut self,
        forward: bool,
        path: &Path,
    ) -> Option<Task<Message>> {
        let name = path.file_name()?.to_string_lossy();
        if !signex_notebook::is_notebook_file(&name) {
            return None;
        }
        let Some(id) = self.notebook_at_path(path) else {
            // Its project closed: the entry goes, as an unreadable sheet's.
            let _dropped = self.drop_unreadable_history_entry(forward, path);
            return Some(Task::none());
        };
        let task = self.return_to_notebook_tab(id);
        self.document_view.net_nav.history.arrive(forward, path);
        Some(task)
    }
}

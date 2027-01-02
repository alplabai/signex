//! The Annotations panel (mockup row 165): reading the project's notebook files off
//! the UI thread, reporting what could not be read in Messages, the filters,
//! and a reference click going to its part or net. With them it lists the
//! notes placed on the design's sheets and boards and goes to each (#2679).
//! The rows the panel draws are built here, in `update`, into
//! `PanelContext::annotations`; see `docs/NOTEBOOK_ANNOTATIONS.md`, "What
//! the panel reads" and "Notes on sheets and boards".

mod jump;
mod notebook;
#[cfg(test)]
mod notebook_tests;
mod placed;
mod read;
mod report;
mod view;

pub(crate) use jump::open_part_place;
pub(crate) use read::{read_notebook_files, scan_notebooks};
pub(crate) use view::build_view;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_i18n::{ids, t};
use signex_notebook::NOTEBOOK_DIR;

use crate::app::project_sheets::{self, OpenSheets};
use crate::app::sheet_in_view::project_of_sheet_in_view;
use crate::app::{CaseFold, Message, ProjectId, Signex};
use crate::dock::DockMessage;
use crate::panels::annotations::{
    AnnotationsState, IsoDate, ListStatus, NotebookScan, PlacedRead, RowKey, notebook_badges,
};
use crate::panels::{AnnotationsMsg, PanelKind, PanelMsg};
use crate::schematic_runtime::notebook_badges::{
    NotebookBadgeInk, NotebookBadgeView, NotebookBadges,
};

/// The log target of the panel's Messages lines (Source `SIGNEX-NOTEBOOK`).
const TARGET: &str = "signex::notebook";
const SECONDS_PER_DAY: u64 = 86_400;

/// What a scan reads, captured in `update`.
pub(crate) struct ScanInputs {
    project_dir: PathBuf,
    /// For a headless or agent run, the project folder every notebook file
    /// read must stay inside (#3080).
    confine: Option<PathBuf>,
    /// The design to find the referenced parts in; `None` without a sheet.
    design: Option<DesignInputs>,
    /// The project's board, for its notes.
    boards: Vec<placed::BoardInput>,
}

struct DesignInputs {
    open: OpenSheets,
    pages: Vec<PathBuf>,
    root: PathBuf,
    fold: CaseFold,
    /// The project's channel designator format, which tells the channel of
    /// a renamed part (#3082).
    channel_format: Option<String>,
}

impl Signex {
    /// Keep the scan current: a scan starts when the panel is shown and when
    /// the project in view changes (a project opened, a switch to another),
    /// panel open or not, since the schematic's Notebook badges come from
    /// it and are drawn by default. Runs after every message.
    pub(crate) fn sync_annotations_panel(&mut self) -> Task<Message> {
        // New annotation and Open in notebook follow the notebook tab.
        self.sync_annotations_notebook_reach();
        let open = self.is_panel_open(PanelKind::Annotations);
        let newly_shown = open && !std::mem::replace(&mut self.ui_state.annotations.shown, true);
        if !open {
            self.ui_state.annotations.shown = false;
        }
        // Compared without building the target: this runs on every message.
        let held = self.ui_state.annotations.target.as_ref();
        let active = project_of_sheet_in_view(self);
        let moved = held.map(|(id, dir)| (*id, dir.as_path())) != active.map(|p| (p.id, p.dir()));
        // A project being closed is not read for the badges it is about to lose.
        let closing = active.is_some_and(|p| self.ui_state.annotations.closing == Some(p.id));
        if newly_shown || (moved && !closing) {
            let target = self.annotations_target();
            return self.start_annotations_scan(target);
        }
        if self.sync_placed_notes() {
            self.refresh_annotations_view();
        }
        Task::none()
    }

    /// The project the panel lists: the active document's.
    pub(crate) fn annotations_target(&self) -> Option<(ProjectId, PathBuf)> {
        project_of_sheet_in_view(self).map(|project| (project.id, project.dir().to_path_buf()))
    }

    /// Read the notebook files of `target` and the notes on its sheets and
    /// board on a worker. The last list stays shown meanwhile unless the
    /// project changed.
    pub(crate) fn start_annotations_scan(
        &mut self,
        target: Option<(ProjectId, PathBuf)>,
    ) -> Task<Message> {
        let inputs = target
            .as_ref()
            .map(|(id, dir)| self.capture_annotation_inputs(*id, dir));
        let state = &mut self.ui_state.annotations;
        let same_project = state.target.as_ref().map(|t| t.0) == target.as_ref().map(|t| t.0);
        state.target = target;
        state.generation += 1;
        let generation = state.generation;
        let Some(inputs) = inputs else {
            state.scan = None;
            state.expanded = None;
            state.status = ListStatus::NoProject;
            clear_badges(state);
            clear_placed(state);
            self.refresh_annotations_view();
            self.repaint_notebook_badges();
            return Task::none();
        };
        if !same_project || state.scan.is_none() {
            state.scan = None;
            state.expanded = None;
            state.status = ListStatus::Reading;
            // Another project's badges never show on this one's sheets.
            clear_badges(state);
            clear_placed(state);
            self.repaint_notebook_badges();
        }
        self.refresh_annotations_view();
        let read = async move {
            match crate::io_ports::worker::run_job(move || read::scan_with_placed(&inputs)).await {
                Ok(read) => read,
                Err(e) => (
                    Err(format!("the notebook read stopped: {e}")),
                    PlacedRead::default(),
                ),
            }
        };
        // One read, two answers: the notebook scan and the placed notes.
        Task::perform(read, std::convert::identity).then(move |(result, placed)| {
            let panel = |msg| Message::Dock(DockMessage::Panel(PanelMsg::Annotations(msg)));
            Task::batch([
                Task::done(panel(AnnotationsMsg::Scanned {
                    generation,
                    result: Arc::new(result),
                })),
                Task::done(panel(AnnotationsMsg::PlacedRead {
                    generation,
                    read: Arc::new(placed),
                })),
            ])
        })
    }

    pub(crate) fn capture_annotation_inputs(&self, id: ProjectId, dir: &Path) -> ScanInputs {
        let ds = &self.document_state;
        let project = ds.projects.iter().find(|p| p.id == id);
        let pages = project_sheets::project_pages(project);
        let root = project
            .and_then(project_sheets::project_root_sheet_path)
            .or_else(|| pages.first().cloned());
        let design = root.map(|root| DesignInputs {
            open: project_sheets::open_sheets_snapshot(ds),
            pages,
            root,
            fold: crate::app::state::project_case::fold_of(project),
            channel_format: project.map(|project| {
                let naming = &project.data.schematic_design.channel_naming;
                naming.designator_format.clone()
            }),
        });
        let board = project
            .and_then(|p| p.data.pcb_file.as_deref())
            .map(str::trim)
            .filter(|file| !file.is_empty())
            .map(|file| dir.join(file));
        ScanInputs {
            project_dir: dir.to_path_buf(),
            confine: self.read_confinement(dir),
            design,
            boards: self.capture_board_input(board),
        }
    }

    /// An Annotations panel event.
    pub(crate) fn handle_annotations_message(&mut self, msg: AnnotationsMsg) -> Task<Message> {
        let state = &mut self.ui_state.annotations;
        match msg {
            AnnotationsMsg::Scanned { generation, result } => {
                if generation != state.generation {
                    return Task::none();
                }
                self.apply_annotation_scan(result);
                self.refresh_annotations_view();
                return Task::none();
            }
            AnnotationsMsg::QueryChanged(query) => state.filter.query = query,
            AnnotationsMsg::KindToggled(kind) => {
                if !state.filter.hidden_kinds.remove(&kind) {
                    state.filter.hidden_kinds.insert(kind);
                }
            }
            AnnotationsMsg::PartPicked(part) => state.filter.part = Some(part),
            AnnotationsMsg::PartCleared => state.filter.part = None,
            AnnotationsMsg::StatusPicked(status) => state.filter.status = Some(status),
            AnnotationsMsg::StatusCleared => state.filter.status = None,
            AnnotationsMsg::DatePicked(window) => state.filter.date = window,
            AnnotationsMsg::RowToggled(key) => {
                state.expanded = (state.expanded.as_ref() != Some(&key)).then_some(key);
            }
            AnnotationsMsg::ReferenceClicked(reference) => {
                return self.jump_to_reference(&reference);
            }
            AnnotationsMsg::RefreshRequested => {
                let target = self.annotations_target();
                return self.start_annotations_scan(target);
            }
            AnnotationsMsg::PlacedRead { generation, read } => {
                if generation != state.generation {
                    return Task::none();
                }
                self.apply_placed_read(read);
            }
            AnnotationsMsg::PlacedNoteClicked(key) => return self.go_to_placed_note(key),
            AnnotationsMsg::NewAnnotationPressed => return self.insert_note_annotation(),
            AnnotationsMsg::NewNotebookPressed => return self.open_notebook_from_panel(false),
            AnnotationsMsg::ImportPressed => return self.open_notebook_from_panel(true),
            AnnotationsMsg::OpenInNotebookPressed(key) => return self.open_row_in_notebook(&key),
        }
        self.refresh_annotations_view();
        Task::none()
    }

    /// Keep a scan's answer and say in Messages what it could not read.
    fn apply_annotation_scan(&mut self, result: Arc<Result<NotebookScan, String>>) {
        let result = Arc::try_unwrap(result).unwrap_or_else(|shared| (*shared).clone());
        let state = &mut self.ui_state.annotations;
        match result {
            Ok(scan) => {
                report::report_scan(&scan, &self.ui_state.i18n);
                state.status = if scan.folder_found && !scan.files.is_empty() {
                    ListStatus::Ready
                } else {
                    ListStatus::NoNotebook
                };
                let still_there = |key: &RowKey| {
                    scan.files.iter().any(|f| {
                        f.path == key.file && f.annotations.iter().any(|a| a.line == key.line)
                    })
                };
                if !state.expanded.as_ref().is_some_and(still_there) {
                    state.expanded = None;
                }
                let badges = notebook_badges(&scan);
                state.badge_marks = Arc::new(NotebookBadges::from_badges(&badges));
                state.badges = Arc::new(badges);
                state.scan = Some(Arc::new(scan));
            }
            Err(why) => {
                let line = t!(
                    self.ui_state.i18n, ids::ANNOTATIONS_READ_FAILED,
                    "file" => NOTEBOOK_DIR, "why" => why.as_str()
                );
                log::warn!(target: TARGET, "{}", line.into_string());
                state.scan = None;
                state.status = ListStatus::Unavailable;
                clear_badges(state);
            }
        }
        self.repaint_notebook_badges();
    }

    /// The Notebook badges the sheet at `path` shows: the last scan's, when
    /// the sheet is of the project that scan read and View ▸ Notebook Badges
    /// is on; none elsewhere.
    pub(crate) fn notebook_badge_view(&self, path: Option<&Path>) -> NotebookBadgeView<'_> {
        let state = &self.ui_state.annotations;
        let shown = !state.badges_hidden && path.is_some_and(|path| self.of_scanned_project(path));
        NotebookBadgeView {
            badges: shown.then_some(&*state.badge_marks),
            ink: NotebookBadgeInk::from_tokens(
                &self.tokens_for(self.ui_state.preferences_draft_theme),
            ),
        }
    }

    /// Whether the sheet at `path` is of the project the last notebook read
    /// was for: its badges, the status bar's notebook segment and
    /// Properties ▸ Design notes are for those sheets only.
    pub(crate) fn of_scanned_project(&self, path: &Path) -> bool {
        of_scanned_project(self, path)
    }

    /// The badges Properties ▸ Design notes reads: the last read's on a
    /// sheet of its project, none on another project's sheet (#3470).
    pub(crate) fn design_notes_badges(&self) -> Arc<Vec<signex_notebook::Badge>> {
        design_notes_badges(self)
    }

    /// The badges changed: Properties ▸ Design notes reads them, and the
    /// selection layer of every sheet, where they are drawn, redraws.
    pub(crate) fn repaint_notebook_badges(&mut self) {
        self.document_view.panel_ctx.notebook_badges = self.design_notes_badges();
        self.interaction_state.canvas.clear_overlay_cache();
        for canvas in self.interaction_state.canvases.values_mut() {
            canvas.clear_overlay_cache();
        }
    }

    /// Rebuild the rows the panel draws from the scan and the filters.
    fn refresh_annotations_view(&mut self) {
        let mut view = build_view(&self.ui_state.annotations, today());
        view.notebook = self.notebook_reach();
        self.document_view.panel_ctx.annotations = Arc::new(view);
    }
}

fn of_scanned_project(app: &Signex, path: &Path) -> bool {
    let scanned = app.ui_state.annotations.target.as_ref().map(|t| t.0);
    let project = app.document_state.document_project(path).map(|p| p.id);
    project.is_some() && project == scanned
}

fn design_notes_badges(app: &Signex) -> Arc<Vec<signex_notebook::Badge>> {
    match app.sheet_in_view() {
        Some(path) if app.of_scanned_project(path) => Arc::clone(&app.ui_state.annotations.badges),
        _ => Arc::default(),
    }
}

/// Drop the badges of the last scan, so no other project's show.
fn clear_badges(state: &mut AnnotationsState) {
    state.badges = Arc::default();
    state.badge_marks = Arc::default();
    state.hovered_badge = None;
}

/// Drop the placed notes of the last read, so no other project's are listed.
fn clear_placed(state: &mut AnnotationsState) {
    state.placed = Arc::default();
    state.placed_revisions.clear();
}

/// Today in UTC, the day the date windows count back from (1970-01-01 on a
/// clock set before it).
pub(crate) fn today() -> IsoDate {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    i64::try_from(seconds / SECONDS_PER_DAY)
        .ok()
        .and_then(IsoDate::from_days_since_epoch)
        .unwrap_or(IsoDate::EPOCH)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_placed;

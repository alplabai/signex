//! The updates of Compare with board (mockup row 193d). The board is read and
//! compared on a worker (`run.rs`) and lands as `Compared`; everything else
//! here changes the state in place. A result of a compare that a later one
//! or Stop comparing replaced is dropped.

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_i18n::{Translatable, ids};

use super::edge_rules::EdgeRules;
use super::resolve::{self, ProjectFacts};
use super::run::{self, BoardSource, CompareFailure, CompareJob, CompareRun};
use super::state::{CompareState, NeedBoard, Phase, SideTab, file_name};
use super::{CompareMsg, tolerance};
use crate::app::core::board_faces::DiskBoardFaces;
use crate::app::gerber_viewer::GerberViewerMsg;
use crate::app::gerber_viewer::state::OpenPackage;
use crate::app::state::DocumentState;
use crate::app::{Message, Signex};

impl Signex {
    pub(in crate::app::gerber_viewer) fn dispatch_gerber_compare(
        &mut self,
        msg: CompareMsg,
    ) -> Task<Message> {
        use CompareMsg as M;
        match msg {
            M::ToggleRequested if self.gerber_compare_is_on() => self.stop_gerber_compare(),
            M::ToggleRequested | M::Requested => self.start_gerber_compare(None),
            M::StopPressed => self.stop_gerber_compare(),
            M::AgainPressed => self.compare_again(true),
            M::BoardPickPressed => self.pick_compare_board(),
            M::BoardPicked(Some(path)) => self.start_gerber_compare(Some(path)),
            M::BoardPicked(None) => Task::none(),
            M::Compared { job, result } => self.gerber_compare_landed(job, result),
            M::ToleranceEdited(text) => self.on_compare(|c| c.tolerance_edit = Some(text)),
            M::ToleranceSubmitted => self.compare_tolerance_submitted(),
            M::OverlayToggled => self.on_compare(|c| c.overlay = !c.overlay),
            M::DifferencesOnlyToggled => {
                self.on_compare(|c| c.differences_only = !c.differences_only)
            }
            M::BannerHidden => self.on_compare(|c| c.banner_hidden = true),
            M::KindPicked(kind) => self.on_compare(|c| c.kind = kind),
            M::MaskPasteToggled => self.on_compare(|c| c.mask_paste = !c.mask_paste),
            M::DifferencePicked(place) => self.compare_select(|c| c.select(place)),
            M::Stepped(by) => self.compare_select(|c| c.step(by)),
            M::ZoomPressed => self.compare_select(|_| {}),
            M::ShowOnBoardPressed => self.show_compare_on_board(),
            M::TabPicked(tab) => self.on_compare(|c| c.tab = tab),
            M::MatchPickerToggled(layer) => self.on_compare(|c| {
                c.picking = (c.picking != Some(layer)).then_some(layer);
            }),
            M::MatchChosen { layer, choice } => {
                let chosen = self.on_compare(|c| c.choose_match(layer, choice));
                iced::Task::batch([chosen, self.compare_again(false)])
            }
        }
    }

    /// Whether the open package is being compared.
    pub(in crate::app::gerber_viewer) fn gerber_compare_is_on(&self) -> bool {
        self.document_view
            .gerber_viewer
            .open
            .as_ref()
            .is_some_and(|open| open.compare.is_some())
    }

    /// Start comparing the open package: `picked` is a board the person
    /// gave, else the board is found from the run, the projects and the
    /// files (`resolve.rs`). A compare already running or landed is left
    /// alone unless a board is given.
    pub(in crate::app::gerber_viewer) fn start_gerber_compare(
        &mut self,
        picked: Option<PathBuf>,
    ) -> Task<Message> {
        let facts = self.compare_project_facts();
        let viewer = &mut self.document_view.gerber_viewer;
        let run_job = viewer.from_run.as_ref().map(|run| run.job.clone());
        viewer.next_job += 1;
        let job = viewer.next_job;
        let Some(open) = viewer.open.as_mut() else {
            return Task::none();
        };
        let busy = matches!(
            open.compare.as_ref().map(|c| &c.phase),
            Some(Phase::Running | Phase::Ready)
        );
        if picked.is_none() && busy {
            return Task::none();
        }
        let candidates = match &picked {
            Some(path) => vec![path.clone()],
            None => resolve::candidates(
                &facts,
                run_job.as_deref(),
                &open.paths,
                resolve::name_in(&open.package).as_deref(),
            ),
        };
        let compare = open
            .compare
            .get_or_insert_with(|| CompareState::started(job));
        compare.job = job;
        compare.banner_hidden = false;
        open.revision += 1;
        if candidates.is_empty() {
            compare.phase = Phase::NeedsBoard(NeedBoard::Unknown);
            return Task::none();
        }
        compare.phase = Phase::Running;
        let faces = candidate_faces(&self.document_state, &candidates);
        let edge_rules = Arc::new(EdgeRules::of(&self.document_state, &candidates));
        let source = match picked {
            Some(path) => BoardSource::picked(path),
            None => BoardSource::search(candidates),
        };
        let mut to_run = job_of(open, source, edge_rules);
        to_run.faces = faces;
        compare_task(job, to_run)
    }

    /// Stop comparing: the overlay, the marks and the list go.
    pub(in crate::app::gerber_viewer) fn stop_gerber_compare(&mut self) -> Task<Message> {
        if let Some(open) = self.document_view.gerber_viewer.open.as_mut() {
            open.compare = None;
            open.revision += 1;
        }
        Task::none()
    }

    /// Compare again: `reread` reads the board's file again (Compare again),
    /// else the board already read is kept (a new tolerance or match). With
    /// no board read yet it starts afresh.
    fn compare_again(&mut self, reread: bool) -> Task<Message> {
        let viewer = &mut self.document_view.gerber_viewer;
        viewer.next_job += 1;
        let job = viewer.next_job;
        let board = viewer
            .open
            .as_ref()
            .and_then(|open| open.compare.as_ref())
            .and_then(|compare| compare.board.clone());
        let Some(board) = board else {
            return self.start_gerber_compare(None);
        };
        let Some(open) = viewer.open.as_mut() else {
            return Task::none();
        };
        if let Some(compare) = open.compare.as_mut() {
            compare.job = job;
        }
        open.revision += 1;
        let paths = std::slice::from_ref(&board.path);
        let edge_rules = Arc::new(EdgeRules::of(&self.document_state, paths));
        let mut faces = Vec::new();
        let source = if reread {
            faces = candidate_faces(&self.document_state, paths);
            // Read before, so its name was asked then, unless it was picked.
            BoardSource::picked(board.path.clone())
        } else {
            BoardSource::Loaded(board)
        };
        let mut to_run = job_of(open, source, edge_rules);
        to_run.faces = faces;
        compare_task(job, to_run)
    }

    /// A compare landed, unless another has been asked for since.
    fn gerber_compare_landed(
        &mut self,
        job: u64,
        result: Result<CompareRun, CompareFailure>,
    ) -> Task<Message> {
        let Some(open) = self.document_view.gerber_viewer.open.as_mut() else {
            return Task::none();
        };
        let Some(compare) = open.compare.as_mut().filter(|c| c.job == job) else {
            return Task::none();
        };
        open.revision += 1;
        let failure = match result {
            Ok(run) => {
                // The board side was filled short of its edge gaps: said,
                // as Fabrication Outputs says it (#4382, #4389).
                if let Some(line) = &run.no_edge_gaps {
                    crate::diagnostics::log_warning(format!(
                        "{}: {line}",
                        super::state::file_name(&run.board.path),
                    ));
                }
                compare.landed(run);
                return Task::none();
            }
            Err(failure) => failure,
        };
        compare.board = None;
        compare.comparison = None;
        compare.selected = None;
        compare.phase = match &failure {
            CompareFailure::NotFound(paths) => {
                Phase::NeedsBoard(NeedBoard::NotFound(paths.first().cloned()))
            }
            _ => Phase::Failed(failure.clone()),
        };
        self.say_compare_failure(&failure);
        Task::none()
    }

    /// A board that is there and cannot be read: a Gerber Viewer error in
    /// Messages, from the catalog. A board that is not there is the bar's
    /// prompt, not an error.
    fn say_compare_failure(&self, failure: &CompareFailure) {
        let (id, path, why) = match failure {
            CompareFailure::Unreadable { path, why } => {
                (ids::GERBER_COMPARE_FAILED_READ, path, why.as_str())
            }
            CompareFailure::NotABoard { path, why } => {
                (ids::GERBER_COMPARE_FAILED_PARSE, path, why.as_str())
            }
            CompareFailure::Worker(why) => {
                log::error!(target: crate::app::gerber_read::TARGET, "{why}");
                return;
            }
            CompareFailure::NotFound(_) => return,
            CompareFailure::FontsNotRead { path } => {
                let text = run::fonts_failure(path).render(&self.ui_state.i18n);
                log::error!(target: crate::app::gerber_read::TARGET, "{text}");
                return;
            }
            CompareFailure::NotInProject { path } => {
                let text = run::no_project_failure(path).render(&self.ui_state.i18n);
                log::error!(target: crate::app::gerber_read::TARGET, "{text}");
                return;
            }
            CompareFailure::PourFillsFailed { path, failed } => {
                let text = run::pours_failure(path, failed).render(&self.ui_state.i18n);
                log::error!(target: crate::app::gerber_read::TARGET, "{text}");
                return;
            }
            CompareFailure::ZoneOutlinesFailed { path, failed } => {
                let text = run::zones_failure(path, failed).render(&self.ui_state.i18n);
                log::error!(target: crate::app::gerber_read::TARGET, "{text}");
                return;
            }
            CompareFailure::PadsUnbuildable { path, pads } => {
                let text = run::pads_failure(path, pads).render(&self.ui_state.i18n);
                log::error!(target: crate::app::gerber_read::TARGET, "{text}");
                return;
            }
            CompareFailure::OpeningsUnbuildable { path, openings } => {
                let text = run::openings_failure(path, openings).render(&self.ui_state.i18n);
                log::error!(target: crate::app::gerber_read::TARGET, "{text}");
                return;
            }
            CompareFailure::UnknownLayers { path, items } => {
                let text = run::unknown_layers_failure(path, items).render(&self.ui_state.i18n);
                log::error!(target: crate::app::gerber_read::TARGET, "{text}");
                return;
            }
        };
        let text = Translatable::new(id)
            .arg("board", file_name(path))
            .arg("why", why)
            .render(&self.ui_state.i18n);
        log::error!(target: crate::app::gerber_read::TARGET, "{text}");
    }

    /// Pick a board: the file picker, off the UI thread.
    fn pick_compare_board(&mut self) -> Task<Message> {
        let i18n = &self.ui_state.i18n;
        let dialog = self
            .ui_state
            .io
            .picker
            .dialog()
            .title_in(i18n, ids::GERBER_COMPARE_PICK_TITLE)
            .filter_in(i18n, ids::GERBER_COMPARE_PICK_TITLE, &["snxpcb"]);
        Task::perform(async move { dialog.pick_file().await }, |picked| {
            Message::from(CompareMsg::BoardPicked(picked))
        })
    }

    /// Enter in the tolerance field: a number is applied and compared
    /// again on the board already read; text that is not one is dropped. A
    /// number typed with a comma stays in the field, refused (#2182).
    fn compare_tolerance_submitted(&mut self) -> Task<Message> {
        let viewer = &mut self.document_view.gerber_viewer;
        let unit = viewer.unit;
        let Some(open) = viewer.open.as_mut() else {
            return Task::none();
        };
        let Some(compare) = open.compare.as_mut() else {
            return Task::none();
        };
        if compare.is_tolerance_refused() {
            return Task::none();
        }
        let typed = compare.tolerance_edit.take();
        let applied = typed
            .and_then(|text| tolerance::parse(&text, unit))
            .filter(|nm| *nm != compare.tolerance_nm);
        open.revision += 1;
        match applied {
            Some(nm) => {
                compare.tolerance_nm = nm;
                self.compare_again(false)
            }
            None => Task::none(),
        }
    }

    /// A change to the compare state; with none running, none.
    fn on_compare(&mut self, change: impl FnOnce(&mut CompareState)) -> Task<Message> {
        if let Some(open) = self.document_view.gerber_viewer.open.as_mut()
            && let Some(compare) = open.compare.as_mut()
        {
            change(compare);
            open.revision += 1;
        }
        Task::none()
    }

    /// A change to which row is selected: the tab shows the list, and the
    /// board view follows to frame the row (mockup row 193d).
    fn compare_select(&mut self, change: impl FnOnce(&mut CompareState)) -> Task<Message> {
        if let Some(open) = self.document_view.gerber_viewer.open.as_mut() {
            follow_selection(open, change);
        }
        Task::none()
    }

    /// What the resolver needs of the open projects.
    fn compare_project_facts(&self) -> Vec<ProjectFacts> {
        self.document_state
            .projects
            .iter()
            .map(|project| ProjectFacts {
                dir: project.dir().to_path_buf(),
                name: project.data.name.clone(),
                pcb_file: project.data.pcb_file.clone(),
            })
            .collect()
    }
}

/// `change` the compare, show its list, and frame the selected row.
fn follow_selection(open: &mut OpenPackage, change: impl FnOnce(&mut CompareState)) {
    let bounds = open.bounds();
    let Some(compare) = open.compare.as_mut() else {
        return;
    };
    change(compare);
    compare.tab = SideTab::Differences;
    let camera = bounds.and_then(|bounds| compare.camera_for_selected(bounds));
    if let Some(camera) = camera {
        open.camera = camera;
    }
    open.revision += 1;
}

/// The compare of `open`'s package, with its tolerance and matches, its
/// pours keeping the board-edge gaps of `edge_rules` (#4299).
pub(super) fn job_of(
    open: &OpenPackage,
    source: BoardSource,
    edge_rules: Arc<EdgeRules>,
) -> CompareJob {
    let compare = open.compare.as_ref();
    CompareJob {
        source,
        package: open.package.clone(),
        paths: open.paths.clone(),
        tolerance_nm: compare.map_or(signex_gerber::DEFAULT_TOLERANCE_NM, |c| c.tolerance_nm),
        by_hand: compare.map(|c| c.by_hand.clone()).unwrap_or_default(),
        faces: Vec::new(),
        edge_rules,
    }
}

/// The project fonts each of the board files `candidates` draws from, as its
/// open board would.
pub(super) fn candidate_faces(
    documents: &DocumentState,
    candidates: &[PathBuf],
) -> Vec<(PathBuf, DiskBoardFaces)> {
    (candidates.iter())
        .map(|path| {
            let project = documents.board_project(path, None);
            (path.clone(), documents.disk_board_faces(project))
        })
        .collect()
}

/// Run `job` on a worker; it lands as `Compared` for `id`.
fn compare_task(id: u64, job: CompareJob) -> Task<Message> {
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || run::run(job)),
        move |result| {
            Message::from(GerberViewerMsg::Compare(CompareMsg::Compared {
                job: id,
                result: result.map_err(CompareFailure::Worker).and_then(|run| run),
            }))
        },
    )
}

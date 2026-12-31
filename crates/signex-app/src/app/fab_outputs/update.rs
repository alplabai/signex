use std::path::PathBuf;

use iced::Task;
use iced::futures::SinkExt as _;
use iced::futures::channel::mpsc;
use signex_engine::ProjectGeneralCommand;
use signex_i18n::{ids, t};
use signex_renderer::board3d::StepSchema;
use signex_types::pcb::PcbBoard;

use super::documents::{DocumentsJob, assembly_pdf_options, step_file_name};
use super::stop::{FabStepWatch, PROGRESS_QUEUE, StopFlag};
use super::write::{GenerateInto, GenerateJob, run_generate};
use super::{FabOutputKinds, FabOutputsMsg, FabOutputsState, FabProblem};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::ignore::IgnoreResult as _;
use crate::io_ports::FolderPick;

/// `job` with Stop: its STEP model reports to `progress` as run
/// `generation` and stops when `stop` is set, and the files are written
/// only when it is not (#2498).
pub(super) fn watched_job(
    mut job: GenerateJob,
    generation: u64,
    stop: StopFlag,
    progress: mpsc::Sender<Message>,
) -> GenerateJob {
    if let Some(context) = job.documents.step.take() {
        let watch = FabStepWatch::new(generation, stop.clone(), progress);
        job.documents.step = Some(context.watched_by(Box::new(watch)));
    }
    job.stop = Some(stop);
    job
}

/// A STEP model Stop ended comes back as refused; it is a stopped run,
/// which wrote nothing.
pub(super) fn stopped_or(stop: &StopFlag, problem: FabProblem) -> FabProblem {
    match problem {
        FabProblem::StepRefused(_) if stop.is_set() => FabProblem::Stopped,
        problem => problem,
    }
}

impl Signex {
    pub(crate) fn dispatch_fab_outputs_message(&mut self, msg: FabOutputsMsg) -> Task<Message> {
        use FabOutputsMsg as M;
        match msg {
            M::Requested => self.open_fab_outputs(),
            M::OutputToggled(kind) => self.edit_fab_kinds(|k| kind.toggle(k)),
            // The folder form is greyed and deaf while ODB++ is unticked;
            // this guard is the backstop.
            M::OdbFolderToggled => {
                let odb = self
                    .ui_state
                    .fab_outputs
                    .as_deref()
                    .is_some_and(|s| self.fab_output_kinds(s).odb);
                if odb {
                    self.edit_fab_kinds(|k| k.odb_folder = !k.odb_folder);
                }
            }
            M::WholePanelToggled => self.with_fab_outputs(|s| {
                s.whole_panel = s.panel.is_some() && !s.whole_panel;
            }),
            // Greyed and deaf while STEP is unticked; this guard is the
            // backstop.
            M::StepViasToggled => {
                let step = self
                    .ui_state
                    .fab_outputs
                    .as_deref()
                    .is_some_and(|s| self.fab_output_kinds(s).step);
                if step {
                    self.with_fab_outputs(|s| s.step_with_vias = !s.step_with_vias);
                }
            }
            M::NameEdited(name) => self.with_fab_outputs(|s| s.name = name),
            M::FolderEdited(folder) => self.with_fab_outputs(|s| s.folder = folder),
            M::FolderPicked(Some(folder)) => {
                self.with_fab_outputs(|s| s.folder = folder.display().to_string());
            }
            M::FolderPicked(None) => {}
            M::BrowseRequested => return self.browse_fab_outputs_folder(),
            M::GenerateRequested => return self.generate_fab_outputs(),
            M::Written { generation, result } => self.fab_outputs_written(generation, result),
            M::Progressed {
                generation,
                percent,
            } => self.fab_outputs_progressed(generation, percent),
            M::StopRequested => self.stop_fab_outputs(),
            M::CommandWritten { run, result } => return self.fab_command_written(*run, result),
            M::FolderOpenRequested => return self.open_fab_outputs_folder(),
            M::FolderOpenFailed { folder, why } => {
                let folder = folder.display().to_string();
                let line = t!(
                    self.ui_state.i18n,
                    ids::FAB_OUTPUTS_FOLDER_NOT_OPENED,
                    "folder" => folder.as_str(),
                    "why" => why.as_str()
                );
                crate::diagnostics::log_warning(line.into_string());
            }
            M::CancelRequested => self.ui_state.fab_outputs = None,
        }
        Task::none()
    }

    /// An edit of the open dialog; it clears the last outcome, which no
    /// longer describes what Generate would write.
    fn with_fab_outputs(&mut self, edit: impl FnOnce(&mut FabOutputsState)) {
        if let Some(state) = self.ui_state.fab_outputs.as_mut()
            && state.writing.is_none()
        {
            edit(state);
            state.outcome = None;
            state.generated_at = None;
        }
    }

    /// The kinds ticked for the open dialog's board: its project's stored
    /// kinds (the defaults when it stores none), else the dialog's own for a
    /// board no project names.
    pub(crate) fn fab_output_kinds(&self, state: &FabOutputsState) -> FabOutputKinds {
        match self.document_state.board_project(&state.board, None) {
            Some(project) => project.data.fab_outputs.unwrap_or_default(),
            None => state.kinds,
        }
    }

    /// A tick changed. A board's project stores it as a project edit (one
    /// undo step, the project dirty, written on Save); nothing is written
    /// here.
    fn edit_fab_kinds(&mut self, edit: impl FnOnce(&mut FabOutputKinds)) {
        let Some(state) = self.ui_state.fab_outputs.as_deref() else {
            return;
        };
        if state.writing.is_some() {
            return;
        }
        let mut kinds = self.fab_output_kinds(state);
        edit(&mut kinds);
        let project = self
            .document_state
            .board_project(&state.board, None)
            .map(|project| project.id);
        self.with_fab_outputs(|s| s.kinds = kinds);
        if let Some(project_id) = project {
            self.store_fab_kinds(project_id, kinds);
        }
    }

    /// Store `kinds` in project `project_id` through its General history,
    /// as the Project tab's edits are.
    fn store_fab_kinds(&mut self, project_id: ProjectId, kinds: FabOutputKinds) {
        let edit = crate::extension::EditKind::Edit;
        if self.refuse_if_project_leased(project_id, edit).is_some() {
            return;
        }
        let document = &mut self.document_state;
        document.note_project_clean_state(project_id);
        let Some(project) = document.projects.iter_mut().find(|p| p.id == project_id) else {
            return;
        };
        let history = document.general_history.entry(project_id).or_default();
        let command = ProjectGeneralCommand::SetFabOutputs(kinds.stored());
        if history.apply(&mut project.data, command) {
            // Not a rule or a sheet: ERC results stay current.
            document.sync_project_history_dirty(project_id, false);
            self.refresh_panel_ctx();
        }
    }

    /// Open the dialog on the board in view with its project's kinds.
    /// Nothing is read or written.
    fn open_fab_outputs(&mut self) {
        if self.ui_state.fab_outputs.is_some() {
            return;
        }
        let Some(path) = self.active_tab_path().filter(|_| self.has_active_pcb()) else {
            let line = t!(self.ui_state.i18n, ids::FAB_OUTPUTS_NO_PCB);
            crate::diagnostics::log_info(line.into_string());
            return;
        };
        let board_name = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)
            .map(|tab| tab.title.clone())
            .unwrap_or_default();
        // A board with a panel writes the whole panel unless unticked (#2410).
        let panel = self
            .document_state
            .pcb_board(&path)
            .and_then(|board| board.options.panel)
            .map(|p| (p.columns, p.rows));
        let mut state = FabOutputsState::new(path, board_name);
        state.kinds = self.fab_output_kinds(&state);
        state.panel = panel;
        state.whole_panel = panel.is_some();
        self.interaction_state.context_menu = None;
        self.ui_state.fab_outputs = Some(Box::new(state));
    }

    fn browse_fab_outputs_folder(&mut self) -> Task<Message> {
        let Some(state) = self.ui_state.fab_outputs.as_ref() else {
            return Task::none();
        };
        let picker = self.ui_state.io.picker.clone();
        let start = PathBuf::from(state.folder.trim());
        let title = t!(self.ui_state.i18n, ids::FAB_OUTPUTS_PICK_FOLDER).into_string();
        Task::perform(
            async move {
                let mut dialog = picker.dialog().set_title(title);
                let existing = start.ancestors().find(|dir| dir.is_dir());
                if let Some(dir) = existing.filter(|dir| !dir.as_os_str().is_empty()) {
                    dialog = dialog.set_directory(dir);
                }
                dialog.pick_folder().await.map(FolderPick::into_path)
            },
            |picked| Message::from(FabOutputsMsg::FolderPicked(picked)),
        )
    }

    /// What Generate makes of `kinds` from `board`, a copy of the dialog's
    /// board as it is in memory: the dialog's choices, the words the
    /// assembly PDF prints and where the parts' STEP models are read from.
    /// `fabrication_outputs` with operands builds its job here too.
    pub(super) fn generate_job(
        &self,
        state: &FabOutputsState,
        kinds: FabOutputKinds,
        board: PcbBoard,
    ) -> GenerateJob {
        let name = state.name.trim().to_string();
        let pdf = kinds.assembly_pdf.then(|| {
            let options = assembly_pdf_options(&self.ui_state.board_output.print_options);
            let text = crate::app::board_output::print_text(&self.ui_state.i18n, &state.board_name);
            (options, text)
        });
        let step = kinds.step.then(|| {
            self.step_context(
                &board,
                step_file_name(&name),
                name.clone(),
                StepSchema::default(),
            )
            .with_vias(state.step_with_vias)
        });
        let edge_gaps = self.output_pour_edge_gaps(&state.board, &board);
        GenerateJob {
            board,
            whole_panel: state.whole_panel,
            name,
            kinds,
            documents: DocumentsJob {
                pdf,
                svg: kinds.assembly_svg,
                step,
                not_fitted: self.printed_not_fitted(&state.board),
            },
            designator_standard: self.document_state.designator_standard_for(&state.board),
            // The dialog writes the writer's own Gerber (#1299).
            gerber: Default::default(),
            edge_gaps,
            // Generate sets it (`watched_job`); `fabrication_outputs` has none.
            stop: None,
            // Generate runs no check: the board's last one, if still its own.
            drc: crate::app::handlers::last_drc_status(self, &state.board),
        }
    }

    /// Generate: copy the board as it is in memory and build and write its
    /// files on a worker. The dialog stays open with the outcome.
    fn generate_fab_outputs(&mut self) -> Task<Message> {
        let Some(state) = self.ui_state.fab_outputs.as_deref() else {
            return Task::none();
        };
        if !state.can_generate(&self.fab_output_kinds(state)) {
            return Task::none();
        }
        // The copy the files are written from: designators as the project's
        // standard shows them (#1416).
        let job = self
            .document_state
            .pcb_board_shown(&state.board)
            .map(std::borrow::Cow::into_owned)
            .map(|board| self.generate_job(state, self.fab_output_kinds(state), board));
        let pick = FolderPick::from_fab_folder_field(PathBuf::from(state.folder.trim()));
        let into = GenerateInto {
            listing: self.admit_picked_folder_listing(&pick),
            target: self.admit_picked_folder(pick),
        };
        self.ui_state.fab_outputs_writes += 1;
        let generation = self.ui_state.fab_outputs_writes;
        let Some(state) = self.ui_state.fab_outputs.as_mut() else {
            return Task::none();
        };
        let Some(job) = job else {
            state.outcome = Some(Err(FabProblem::BoardGone));
            return Task::none();
        };
        let stop = StopFlag::default();
        state.writing = Some(generation);
        state.step_percent = None;
        state.stop = Some(stop.clone());
        state.stopping = false;
        state.outcome = None;
        state.generated_at = None;
        // The STEP model's progress comes back as `Progressed` on the way,
        // the outcome as `Written` (#2498).
        let stream = iced::stream::channel(PROGRESS_QUEUE, async move |mut out| {
            let job = watched_job(job, generation, stop.clone(), out.clone());
            let written = run_generate(job, into).await;
            let result = written.map_err(|problem| stopped_or(&stop, problem));
            out.send(Message::from(FabOutputsMsg::Written { generation, result }))
                .await
                .ignore("the runtime stopped listening; nothing is left to tell");
        });
        Task::run(stream, |message| message)
    }

    /// Write `generation`'s STEP model reached `percent`; an answer for a
    /// closed or newer run is dropped.
    fn fab_outputs_progressed(&mut self, generation: u64, percent: u8) {
        if let Some(state) = self.ui_state.fab_outputs.as_mut()
            && state.writing == Some(generation)
        {
            state.step_percent = Some(percent.min(100));
        }
    }

    /// Stop: the write in flight ends at the kernel's next step and writes
    /// nothing; its `Written` still arrives and ends the run.
    fn stop_fab_outputs(&mut self) {
        if let Some(state) = self.ui_state.fab_outputs.as_deref_mut()
            && state.writing.is_some()
            && let Some(stop) = &state.stop
        {
            stop.set();
            state.stopping = true;
            log::info!("Fabrication Outputs: stopping {}", state.folder);
        }
    }

    /// A write finished: the outcome shows in the dialog and in Messages,
    /// with every note and stale file, as a warning when there is any. An
    /// answer for a closed or newer dialog only reaches Messages.
    fn fab_outputs_written(
        &mut self,
        generation: u64,
        result: Result<super::FabWritten, FabProblem>,
    ) {
        self.log_fab_outcome(result.as_ref());
        if let Some(state) = self.ui_state.fab_outputs.as_mut()
            && state.writing == Some(generation)
        {
            state.writing = None;
            state.step_percent = None;
            state.stop = None;
            state.stopping = false;
            state.outcome = Some(result);
            // The clock is read here, when the outcome arrives, never in view.
            state.generated_at = Some(chrono::Local::now().time());
        }
    }

    /// The Messages line of a finished Generate, the dialog's or the
    /// command's: what was written with every note and stale file, a warning
    /// when there is any, or why nothing was.
    pub(super) fn log_fab_outcome(&self, result: Result<&super::FabWritten, &FabProblem>) {
        let (line, is_warning) = match result {
            Ok(written) => super::written_message(written, &self.ui_state.i18n),
            // A stopped run is no error (#2498).
            Err(problem) => (
                super::problem_text(problem, &self.ui_state.i18n).into_string(),
                *problem != FabProblem::Stopped,
            ),
        };
        if is_warning {
            // Kept whole: a note can carry its advice past the 160-byte cap
            // (#4244). Same code as a plain warning line.
            crate::diagnostics::log_worded_warning(line);
        } else {
            crate::diagnostics::log_info(line);
        }
    }

    /// Open folder in the success banner: show the folder the last Generate
    /// wrote in the file manager, off the update thread. A failed launch is
    /// a Messages warning.
    fn open_fab_outputs_folder(&mut self) -> Task<Message> {
        let Some(Some(Ok(written))) = self.ui_state.fab_outputs.as_ref().map(|s| &s.outcome) else {
            return Task::none();
        };
        let folder = written.folder.clone();
        let opener = self.ui_state.io.opener;
        let target = folder.clone();
        Task::perform(
            crate::app::path_op_jobs::run_blocking(move || {
                opener.view(&target).map_err(|err| err.to_string())
            }),
            move |result| match result.and_then(|opened| opened) {
                Ok(()) => Message::noop(),
                Err(why) => Message::from(FabOutputsMsg::FolderOpenFailed { folder, why }),
            },
        )
    }
}

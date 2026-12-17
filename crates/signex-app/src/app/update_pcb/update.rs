//! Opening the dialog, reading the design off the update thread and the
//! row ticks. Validate, Execute, Report and the fix links: `execute.rs`.

use std::path::Path;
use std::sync::Arc;

use iced::Task;
use signex_engine::pcb::eco::{EcoChangeList, refresh_nets};
use signex_i18n::{MessageId, ids, t};

use super::UpdatePcbMsg;
use super::design::{self, DesignRequest};
use super::headless::{UpdatePcbRead, UpdatePcbSlot};
use super::state::{Phase, UpdatePcbCore, UpdatePcbJob, UpdatePcbRun, UpdatePcbState, file_name};
use crate::app::design_read::LibraryRows;
use crate::app::project_sheets::{plan_project_sheets_for, project_root_sheet_path};
use crate::app::state::{ErrorNotice, ProjectId};
use crate::app::{Message, Signex};

impl Signex {
    pub(crate) fn dispatch_update_pcb_message(&mut self, msg: UpdatePcbMsg) -> Task<Message> {
        use UpdatePcbMsg as M;
        match msg {
            M::Requested { apply } => self
                .open_update_pcb_from_view(apply)
                .unwrap_or_else(|why| self.refuse_update_pcb(why)),
            M::RequestedForProject(project) => self
                .open_update_pcb(project, false)
                .unwrap_or_else(|why| self.refuse_update_pcb(why)),
            M::Computed { job, result } => self.update_pcb_computed(job, result),
            M::NetsRefreshed { job, list } => {
                if let Some(state) = self.ui_state.update_pcb.as_mut()
                    && state.job == job
                {
                    state.core.list = Some(Arc::unwrap_or_clone(list));
                    state.core.phase = Phase::Ready;
                }
                Task::none()
            }
            M::RowToggled { key, on } => {
                self.focus_update_pcb_row(key.clone());
                self.tick_update_pcb(|list| list.set_on(&key, on))
            }
            M::GroupToggled { group, on } => {
                self.tick_update_pcb(|list| super::table::set_group_on(list, group, on))
            }
            M::GroupFolded { group, folded } => {
                self.with_update_pcb_table(|table| {
                    table.folds.insert(group, folded);
                });
                Task::none()
            }
            M::FilterChipClicked(filter) => {
                self.with_update_pcb_table(|table| {
                    table.filter = (table.filter != Some(filter)).then_some(filter);
                });
                Task::none()
            }
            M::ProblemsOnlyToggled(on) => {
                use super::table::RowFilter;
                self.with_update_pcb_table(|table| {
                    table.filter = on.then_some(RowFilter::Problems);
                });
                Task::none()
            }
            M::FilterQueryChanged(query) => {
                self.with_update_pcb_table(|table| table.query = query);
                Task::none()
            }
            M::FilterCleared => {
                self.with_update_pcb_table(|table| {
                    table.filter = None;
                    table.query.clear();
                });
                Task::none()
            }
            M::NotesFolded(folded) => {
                self.with_update_pcb_table(|table| table.notes_open = !folded);
                Task::none()
            }
            M::RowFocused(key) => {
                self.focus_update_pcb_row(key);
                Task::none()
            }
            M::FocusedRowToggled => self.toggle_focused_update_pcb_row(),
            M::ChooseFootprintRequested(key) => self.choose_update_pcb_footprint(&key),
            M::FootprintChosen {
                sheet,
                part,
                footprint,
            } => self.set_update_pcb_footprint(&sheet, part, footprint),
            M::RefreshRequested => self.refresh_update_pcb(),
            M::ValidateRequested => {
                self.validate_update_pcb();
                Task::none()
            }
            M::ExecuteRequested => self.execute_update_pcb(UpdatePcbSlot::Dialog),
            M::ReportRequested => self.pick_update_pcb_report(),
            M::ReportPathPicked(path) => self.write_update_pcb_report(path),
            M::ReportWritten(result) => {
                self.update_pcb_report_written(result);
                Task::none()
            }
            M::AnnotateRequested => self.annotate_from_update_pcb(),
            M::CrossProbeRequested(key) => {
                self.cross_probe_from_update_pcb(&key);
                Task::none()
            }
            M::ReopenRequested => self.reopen_update_pcb_board(),
            // Add PCB's path (#3475): the board from the project setup, or
            // the New PCB dialog when the project has none.
            M::CreatePcbRequested => {
                let project = self.ui_state.update_pcb.as_ref().map(|s| s.project);
                self.add_pcb(project)
            }
            M::CloseRequested => {
                self.ui_state.update_pcb = None;
                Task::none()
            }
            M::NewPcbRequested(project) => self.add_pcb(project),
            M::NewPcbDialogRequested(project) => {
                self.open_document_setup(crate::app::SetupKind::Pcb, project)
            }
            M::NewPcbPathChecked {
                project,
                path,
                exists,
                rules,
                fab,
                setup_summary,
            } => self.new_pcb_path_checked(project, path, exists, rules, fab, setup_summary),
        }
    }

    /// Open Update PCB for the project of the document in view.
    pub(crate) fn open_update_pcb_from_view(
        &mut self,
        apply: bool,
    ) -> Result<Task<Message>, MessageId> {
        let project = self
            .update_pcb_source()
            .and_then(|path| self.owning_project(&path).map(|p| p.id))
            .ok_or(ids::UPDATE_PCB_NOT_IN_PROJECT)?;
        self.open_update_pcb(project, apply)
    }

    /// Open Update PCB for `project`: open its board when it is not, then
    /// read the design. `apply` executes the default ticks without a dialog.
    fn open_update_pcb(
        &mut self,
        project: ProjectId,
        apply: bool,
    ) -> Result<Task<Message>, MessageId> {
        self.open_update_pcb_with(project, apply, None)
    }

    /// Update PCB for `project` run from operands (#2470): no dialog, and
    /// `run`'s caller is answered once the list is ready (`headless.rs`).
    pub(super) fn open_update_pcb_run(
        &mut self,
        project: ProjectId,
        run: UpdatePcbJob,
    ) -> Result<Task<Message>, MessageId> {
        self.open_update_pcb_with(project, true, Some(run))
    }

    fn open_update_pcb_with(
        &mut self,
        project: ProjectId,
        apply: bool,
        run: Option<UpdatePcbJob>,
    ) -> Result<Task<Message>, MessageId> {
        // A run from operands waits on this state: opening the dialog over
        // it would leave its caller unanswered.
        if self.is_update_pcb_run() {
            return Err(ids::UPDATE_PCB_BUSY);
        }
        let loaded = self
            .document_state
            .project_by_id(project)
            .ok_or(ids::UPDATE_PCB_NOT_IN_PROJECT)?;
        let name = file_name(&loaded.path);
        let board = Self::project_board(loaded);
        if apply && board.is_none() {
            return Err(ids::UPDATE_PCB_NO_BOARD);
        }
        // A run keeps its state with the agent's deferred work; only a
        // person's dialog is UI state (#3032).
        let slot = match run {
            Some(call) => {
                let core = UpdatePcbCore::new(project, name, board.clone(), apply);
                self.agent.update_pcb_run = Some(Box::new(UpdatePcbRun { core, call }));
                UpdatePcbSlot::Run
            }
            None => {
                let state = UpdatePcbState::new(project, name, board.clone(), apply);
                self.ui_state.update_pcb = Some(Box::new(state));
                UpdatePcbSlot::Dialog
            }
        };
        match board {
            Some(board) => Ok(self.begin_update_pcb_board(slot, &board)),
            None => Ok(Task::none()),
        }
    }

    /// The board is open: read the design for `slot`. Else open it; the pass
    /// after the update starts the read once it is
    /// ([`Self::sync_update_pcb`]).
    fn begin_update_pcb_board(&mut self, slot: UpdatePcbSlot, board: &Path) -> Task<Message> {
        if self.document_state.board_engine(board).is_some() {
            return self.read_update_pcb_first(slot);
        }
        if self.is_board_opening(board) {
            return Task::none();
        }
        // A run from operands opens it behind the person's tab (#2984).
        let opened = if slot == UpdatePcbSlot::Run {
            self.open_board_behind(board.to_path_buf())
        } else {
            self.open_path_reported(board.to_path_buf())
        };
        match opened {
            Ok(task) => task,
            Err(_) => {
                self.fail_update_pcb_board_missing(slot, board);
                Task::none()
            }
        }
    }

    pub(crate) fn is_board_opening(&self, board: &Path) -> bool {
        self.document_state.pending_opens.contains(board)
            || self.ui_state.pending_sheet_opens.contains_key(board)
    }

    /// The board did not open: Messages says so in en-US, the dialog in the
    /// UI language.
    fn fail_update_pcb_board_missing(&mut self, slot: UpdatePcbSlot, board: &Path) {
        let logged = signex_i18n::I18n::en_us().message_plain(
            ids::UPDATE_PCB_BOARD_MISSING,
            &[("board", file_name(board).into())],
        );
        let shown =
            t!(self.ui_state.i18n, ids::UPDATE_PCB_BOARD_MISSING, "board" => file_name(board))
                .into_string();
        self.fail_update_pcb_as(slot, &logged, shown);
    }

    /// The pass after every update: a board the dialog or a run waits for
    /// has opened (start the read) or its open failed (say so). A run from
    /// operands that failed is answered then (`headless.rs`).
    pub(crate) fn sync_update_pcb(&mut self) -> Task<Message> {
        let run = self.sync_update_pcb_board(UpdatePcbSlot::Run);
        let opened = Task::batch([run, self.sync_update_pcb_board(UpdatePcbSlot::Dialog)]);
        Task::batch([opened, self.answer_failed_update_pcb_run()])
    }

    fn sync_update_pcb_board(&mut self, slot: UpdatePcbSlot) -> Task<Message> {
        let Some(state) = self.update_pcb_core(slot) else {
            return Task::none();
        };
        let (Phase::Opening, Some(board)) = (&state.phase, state.board.clone()) else {
            return Task::none();
        };
        if self.document_state.board_engine(&board).is_some() {
            return self.read_update_pcb_first(slot);
        }
        if !self.is_board_opening(&board) {
            self.fail_update_pcb_board_missing(slot, &board);
        }
        Task::none()
    }

    /// The first read of `slot`, once its board is open: no list to keep
    /// ticks from.
    fn read_update_pcb_first(&mut self, slot: UpdatePcbSlot) -> Task<Message> {
        let previous = UpdatePcbRead { slot, list: None };
        self.start_update_pcb_read(previous)
    }

    /// Read the design and diff the board on the worker for `read.slot`.
    /// `read.list` is the list a Refresh replaces; the new one keeps its
    /// ticks.
    pub(super) fn start_update_pcb_read(&mut self, read: UpdatePcbRead) -> Task<Message> {
        let UpdatePcbRead {
            slot,
            list: previous,
        } = read;
        let Some(state) = self.update_pcb_core(slot) else {
            return Task::none();
        };
        let (Some(board_path), project_id) = (state.board.clone(), state.project) else {
            return Task::none();
        };
        let Some(engine) = self.document_state.board_engine(&board_path) else {
            return Task::none();
        };
        let (board, revision) = (engine.board().clone(), engine.revision());
        let Some(project) = self.document_state.project_by_id(project_id) else {
            return Task::none();
        };
        let Some(root) = project_root_sheet_path(project) else {
            let logged =
                signex_i18n::I18n::en_us().message_plain(ids::UPDATE_PCB_NO_SCHEMATIC, &[]);
            let shown = self.update_pcb_text(ids::UPDATE_PCB_NO_SCHEMATIC);
            self.fail_update_pcb_as(slot, &logged, shown);
            return Task::none();
        };
        let project_dir = project.dir().to_path_buf();
        // A run from operands reads the scope its request fixed: this pass
        // can come after the board opened, outside the request (#3580).
        let scope = match (slot, &self.agent.update_pcb_run) {
            (UpdatePcbSlot::Run, Some(run)) => run.call.libraries.clone(),
            _ => self.project_library_ids(Some(project)),
        };
        let request = DesignRequest {
            naming: crate::app::saved_channel_naming::SavedChannelNaming::of(&project.data),
            plan: plan_project_sheets_for(&self.document_state, &root),
            project_dir,
            board,
            revision,
            libraries: self.library_rows_in(scope.as_ref()),
            open_revisions: self
                .document_state
                .engines
                .iter()
                .map(|(path, engine)| (path.clone(), engine.revision()))
                .collect(),
            previous,
        };
        let job = self.agent.next_update_pcb_job();
        let Some(state) = self.update_pcb_core_mut(slot) else {
            return Task::none();
        };
        state.job = job;
        state.phase = Phase::Computing;
        if slot == UpdatePcbSlot::Dialog
            && let Some(dialog) = self.ui_state.update_pcb.as_mut()
        {
            dialog.validation = None;
        }
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || design::compute(request))
                    .await
                    .unwrap_or_else(|e| Err(format!("the worker stopped: {e}")))
            },
            move |result| Message::from(UpdatePcbMsg::Computed { job, result }),
        )
    }

    fn update_pcb_computed(
        &mut self,
        job: u64,
        result: Result<Arc<super::Computed>, String>,
    ) -> Task<Message> {
        // The run and the dialog can both wait for a read: the job number
        // says whose it is.
        let Some(slot) = self.update_pcb_slot_of(job) else {
            return Task::none();
        };
        let Some(state) = super::headless::slot_core_mut(
            slot,
            &mut self.agent.update_pcb_run,
            &mut self.ui_state.update_pcb,
        ) else {
            return Task::none();
        };
        match result {
            Ok(computed) => {
                for (library, why) in &computed.snapshot.library_errors {
                    if !state.logged_library_errors.insert(library.clone()) {
                        continue;
                    }
                    // Whole: the reason follows the full path (#3491).
                    crate::diagnostics::log_worded_warning(
                        t!(
                            self.ui_state.i18n,
                            ids::UPDATE_PCB_LIBRARY_NOT_OPENED,
                            "library" => library.display().to_string(),
                            "why" => why.clone()
                        )
                        .into_string(),
                    );
                }
                for problem in &computed.snapshot.rule_problems {
                    if state.logged_rule_problems.insert(problem.clone()) {
                        crate::diagnostics::log_warning(
                            super::rules_from_schematic::problem_line(&self.ui_state.i18n, problem)
                                .into_string(),
                        );
                    }
                }
                state.snapshot = Some(Arc::clone(&computed.snapshot));
                state.list = Some(computed.list.clone());
                state.phase = Phase::Ready;
                if state.apply {
                    return self.finish_update_pcb_list(slot);
                }
            }
            Err(why) => self.fail_update_pcb(slot, why),
        }
        Task::none()
    }

    /// Tick through `change`; when a footprint row changed, the net rows
    /// are recomputed on the worker for the board the ticks now make.
    pub(super) fn tick_update_pcb(
        &mut self,
        change: impl FnOnce(&mut EcoChangeList) -> bool,
    ) -> Task<Message> {
        let Some(dialog) = self.ui_state.update_pcb.as_mut() else {
            return Task::none();
        };
        // The core and the dialog's own fields, borrowed apart.
        let UpdatePcbState {
            core: state,
            validation,
            ..
        } = &mut **dialog;
        let Some(list) = state.list.as_mut() else {
            return Task::none();
        };
        *validation = None;
        if !change(list) {
            return Task::none();
        }
        let (Some(snapshot), Some(list)) = (state.snapshot.clone(), state.list.clone()) else {
            return Task::none();
        };
        let job = self.agent.next_update_pcb_job();
        state.job = job;
        state.phase = Phase::Computing;
        Task::perform(
            async move {
                crate::io_ports::worker::run_job(move || {
                    let mut list = list;
                    refresh_nets(&mut list, &snapshot.input());
                    list
                })
                .await
            },
            move |result| {
                Message::from(match result {
                    Ok(list) => UpdatePcbMsg::NetsRefreshed {
                        job,
                        list: Arc::new(list),
                    },
                    Err(e) => UpdatePcbMsg::Computed {
                        job,
                        result: Err(format!("the worker stopped: {e}")),
                    },
                })
            },
        )
    }

    /// The read failed: Messages and the dialog say why; a headless run
    /// ends here, and a run from operands is answered why (in en-US).
    pub(super) fn fail_update_pcb(&mut self, slot: UpdatePcbSlot, why: String) {
        let logged = why.clone();
        self.fail_update_pcb_as(slot, &logged, why);
    }

    /// [`Self::fail_update_pcb`] when Messages (en-US) and the dialog (UI
    /// language) word the reason differently.
    fn fail_update_pcb_as(&mut self, slot: UpdatePcbSlot, logged: &str, why: String) {
        if self.update_pcb_core(slot).is_none() {
            return;
        }
        self.log_update_pcb_refused(logged);
        let Some(state) = self.update_pcb_core_mut(slot) else {
            return;
        };
        if slot == UpdatePcbSlot::Run {
            state.phase = Phase::Failed(logged.to_string());
        } else if state.apply {
            self.ui_state.update_pcb = None;
        } else {
            state.phase = Phase::Failed(why);
        }
    }

    /// Messages stays en-US whatever the UI language.
    pub(super) fn log_update_pcb_refused(&self, why: &str) {
        crate::diagnostics::log_warning(
            signex_i18n::I18n::en_us()
                .message_plain(ids::UPDATE_PCB_REFUSED, &[("why", why.into())]),
        );
    }

    /// Update PCB cannot start: say why in Messages and on the notice card.
    fn refuse_update_pcb(&mut self, why: MessageId) -> Task<Message> {
        self.log_update_pcb_refused(&signex_i18n::I18n::en_us().message_plain(why, &[]));
        self.document_view.error_notice = Some(ErrorNotice::new(ids::UPDATE_PCB_TITLE, why));
        Task::none()
    }

    /// A catalog message with no arguments, as a string.
    pub(super) fn update_pcb_text(&self, id: MessageId) -> String {
        t!(self.ui_state.i18n, id).into_string()
    }

    /// Every open library's rows, snapshotted on the update thread for the
    /// design read of Update PCB and Back Annotate. On the agent channel only
    /// the libraries `project` lists (#3571).
    pub(crate) fn library_rows(
        &self,
        project: &crate::app::state::LoadedProject,
    ) -> Vec<LibraryRows> {
        self.library_rows_in(self.project_library_ids(Some(project)).as_ref())
    }

    /// [`Self::library_rows`] of the libraries in `scope` (`None`: every
    /// open one).
    pub(crate) fn library_rows_in(
        &self,
        scope: Option<&std::collections::HashSet<uuid::Uuid>>,
    ) -> Vec<LibraryRows> {
        self.library
            .open_libraries
            .iter()
            .filter(|lib| scope.is_none_or(|ids| ids.contains(&lib.library_id)))
            .map(|lib| LibraryRows {
                id: lib.library_id,
                root: lib.root.clone(),
                rows: lib.tables.values().flatten().cloned().collect(),
            })
            .collect()
    }
}

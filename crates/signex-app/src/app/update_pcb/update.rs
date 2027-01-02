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
        dispatch_update_pcb_message(self, msg)
    }

    /// Open Update PCB for the project of the document in view.
    pub(crate) fn open_update_pcb_from_view(
        &mut self,
        apply: bool,
    ) -> Result<Task<Message>, MessageId> {
        open_update_pcb_from_view(self, apply)
    }

    /// Open Update PCB for `project`: open its board when it is not, then
    /// read the design. `apply` executes the default ticks without a dialog.
    fn open_update_pcb(
        &mut self,
        project: ProjectId,
        apply: bool,
    ) -> Result<Task<Message>, MessageId> {
        open_update_pcb(self, project, apply)
    }

    /// Update PCB for `project` run from operands (#2470): no dialog, and
    /// `run`'s caller is answered once the list is ready (`headless.rs`).
    pub(super) fn open_update_pcb_run(
        &mut self,
        project: ProjectId,
        run: UpdatePcbJob,
    ) -> Result<Task<Message>, MessageId> {
        open_update_pcb_run(self, project, run)
    }

    fn open_update_pcb_with(
        &mut self,
        project: ProjectId,
        apply: bool,
        run: Option<UpdatePcbJob>,
    ) -> Result<Task<Message>, MessageId> {
        open_update_pcb_with(self, project, apply, run)
    }

    /// The board is open: read the design for `slot`. Else open it; the pass
    /// after the update starts the read once it is
    /// ([`Self::sync_update_pcb`]).
    fn begin_update_pcb_board(&mut self, slot: UpdatePcbSlot, board: &Path) -> Task<Message> {
        begin_update_pcb_board(self, slot, board)
    }

    pub(crate) fn is_board_opening(&self, board: &Path) -> bool {
        is_board_opening(self, board)
    }

    /// The board did not open: Messages says so in en-US, the dialog in the
    /// UI language.
    pub(super) fn fail_update_pcb_board_missing(&mut self, slot: UpdatePcbSlot, board: &Path) {
        fail_update_pcb_board_missing(self, slot, board)
    }

    /// The pass after every update: a board the dialog or a run waits for
    /// has opened (start the read) or its open failed (say so). A run from
    /// operands that failed is answered then (`headless.rs`).
    pub(crate) fn sync_update_pcb(&mut self) -> Task<Message> {
        sync_update_pcb(self)
    }

    fn sync_update_pcb_board(&mut self, slot: UpdatePcbSlot) -> Task<Message> {
        sync_update_pcb_board(self, slot)
    }

    /// The first read of `slot`, once its board is open: no list to keep
    /// ticks from.
    fn read_update_pcb_first(&mut self, slot: UpdatePcbSlot) -> Task<Message> {
        read_update_pcb_first(self, slot)
    }

    /// Read the design and diff the board on the worker for `read.slot`.
    /// `read.list` is the list a Refresh replaces; the new one keeps its
    /// ticks.
    pub(super) fn start_update_pcb_read(&mut self, read: UpdatePcbRead) -> Task<Message> {
        start_update_pcb_read(self, read)
    }

    fn update_pcb_computed(
        &mut self,
        job: u64,
        result: Result<Arc<super::Computed>, String>,
    ) -> Task<Message> {
        update_pcb_computed(self, job, result)
    }

    /// Tick through `change`; when a footprint row changed, the net rows
    /// are recomputed on the worker for the board the ticks now make.
    pub(super) fn tick_update_pcb(
        &mut self,
        change: impl FnOnce(&mut EcoChangeList) -> bool,
    ) -> Task<Message> {
        tick_update_pcb(self, change)
    }

    /// The read failed: Messages and the dialog say why; a headless run
    /// ends here, and a run from operands is answered why (in en-US).
    pub(super) fn fail_update_pcb(&mut self, slot: UpdatePcbSlot, why: String) {
        fail_update_pcb(self, slot, why)
    }

    /// [`Self::fail_update_pcb`] when Messages (en-US) and the dialog (UI
    /// language) word the reason differently.
    pub(super) fn fail_update_pcb_as(&mut self, slot: UpdatePcbSlot, logged: &str, why: String) {
        fail_update_pcb_as(self, slot, logged, why)
    }

    /// Messages stays en-US whatever the UI language.
    pub(super) fn log_update_pcb_refused(&self, why: &str) {
        log_update_pcb_refused(self, why)
    }

    /// Update PCB cannot start: say why in Messages and on the notice card.
    fn refuse_update_pcb(&mut self, why: MessageId) -> Task<Message> {
        refuse_update_pcb(self, why)
    }

    /// A catalog message with no arguments, as a string.
    pub(super) fn update_pcb_text(&self, id: MessageId) -> String {
        update_pcb_text(self, id)
    }

    /// Every open library's rows, snapshotted on the update thread for the
    /// design read of Update PCB and Back Annotate. On the agent channel only
    /// the libraries `project` lists (#3571).
    pub(crate) fn library_rows(
        &self,
        project: &crate::app::state::LoadedProject,
    ) -> Vec<LibraryRows> {
        library_rows(self, project)
    }

    /// [`Self::library_rows`] of the libraries in `scope` (`None`: every
    /// open one).
    pub(crate) fn library_rows_in(
        &self,
        scope: Option<&std::collections::HashSet<uuid::Uuid>>,
    ) -> Vec<LibraryRows> {
        library_rows_in(self, scope)
    }
}

fn dispatch_update_pcb_message(app: &mut Signex, msg: UpdatePcbMsg) -> Task<Message> {
    use UpdatePcbMsg as M;
    match msg {
        M::Requested { apply } => app
            .open_update_pcb_from_view(apply)
            .unwrap_or_else(|why| app.refuse_update_pcb(why)),
        M::RequestedForProject(project) => app
            .open_update_pcb(project, false)
            .unwrap_or_else(|why| app.refuse_update_pcb(why)),
        M::Computed { job, result } => app.update_pcb_computed(job, result),
        M::NetsRefreshed { job, list } => {
            if let Some(state) = app.ui_state.update_pcb.as_mut()
                && state.job == job
            {
                state.core.list = Some(Arc::unwrap_or_clone(list));
                state.core.phase = Phase::Ready;
            }
            Task::none()
        }
        M::RowToggled { key, on } => {
            app.focus_update_pcb_row(key.clone());
            app.tick_update_pcb(|list| list.set_on(&key, on))
        }
        M::GroupToggled { group, on } => {
            app.tick_update_pcb(|list| super::table::set_group_on(list, group, on))
        }
        M::GroupFolded { group, folded } => {
            app.with_update_pcb_table(|table| {
                table.folds.insert(group, folded);
            });
            Task::none()
        }
        M::FilterChipClicked(filter) => {
            app.with_update_pcb_table(|table| {
                table.filter = (table.filter != Some(filter)).then_some(filter);
            });
            Task::none()
        }
        M::ProblemsOnlyToggled(on) => {
            use super::table::RowFilter;
            app.with_update_pcb_table(|table| {
                table.filter = on.then_some(RowFilter::Problems);
            });
            Task::none()
        }
        M::FilterQueryChanged(query) => {
            app.with_update_pcb_table(|table| table.query = query);
            Task::none()
        }
        M::FilterCleared => {
            app.with_update_pcb_table(|table| {
                table.filter = None;
                table.query.clear();
            });
            Task::none()
        }
        M::NotesFolded(folded) => {
            app.with_update_pcb_table(|table| table.notes_open = !folded);
            Task::none()
        }
        M::RowFocused(key) => {
            app.focus_update_pcb_row(key);
            Task::none()
        }
        M::FocusedRowToggled => app.toggle_focused_update_pcb_row(),
        M::ChooseFootprintRequested(key) => app.choose_update_pcb_footprint(&key),
        M::FootprintChosen {
            sheet,
            part,
            footprint,
        } => app.set_update_pcb_footprint(&sheet, part, footprint),
        M::RefreshRequested => app.refresh_update_pcb(),
        M::ValidateRequested => {
            app.validate_update_pcb();
            Task::none()
        }
        M::ExecuteRequested => app.execute_update_pcb(UpdatePcbSlot::Dialog),
        M::ReportRequested => app.pick_update_pcb_report(),
        M::ReportPathPicked(path) => app.write_update_pcb_report(path),
        M::ReportWritten(result) => {
            app.update_pcb_report_written(result);
            Task::none()
        }
        M::AnnotateRequested => app.annotate_from_update_pcb(),
        M::CrossProbeRequested(key) => {
            app.cross_probe_from_update_pcb(&key);
            Task::none()
        }
        M::ReopenRequested => app.reopen_update_pcb_board(),
        // Add PCB's path (#3475): the board from the project setup, or
        // the New PCB dialog when the project has none.
        M::CreatePcbRequested => {
            let project = app.ui_state.update_pcb.as_ref().map(|s| s.project);
            app.add_pcb(project)
        }
        M::CloseRequested => {
            app.ui_state.update_pcb = None;
            Task::none()
        }
        M::NewPcbRequested(project) => app.add_pcb(project),
        M::NewPcbDialogRequested(project) => {
            app.open_document_setup(crate::app::SetupKind::Pcb, project)
        }
        M::NewPcbPathChecked {
            project,
            path,
            exists,
            rules,
            fab,
            setup_summary,
        } => app.new_pcb_path_checked(project, path, exists, rules, fab, setup_summary),
    }
}

fn open_update_pcb_from_view(app: &mut Signex, apply: bool) -> Result<Task<Message>, MessageId> {
    let project = app
        .update_pcb_source()
        .and_then(|path| app.owning_project(&path).map(|p| p.id))
        .ok_or(ids::UPDATE_PCB_NOT_IN_PROJECT)?;
    app.open_update_pcb(project, apply)
}

fn open_update_pcb(
    app: &mut Signex,
    project: ProjectId,
    apply: bool,
) -> Result<Task<Message>, MessageId> {
    app.open_update_pcb_with(project, apply, None)
}

fn open_update_pcb_run(
    app: &mut Signex,
    project: ProjectId,
    run: UpdatePcbJob,
) -> Result<Task<Message>, MessageId> {
    app.open_update_pcb_with(project, true, Some(run))
}

fn open_update_pcb_with(
    app: &mut Signex,
    project: ProjectId,
    apply: bool,
    run: Option<UpdatePcbJob>,
) -> Result<Task<Message>, MessageId> {
    // A run from operands waits on this state: opening the dialog over
    // it would leave its caller unanswered.
    if app.is_update_pcb_run() {
        return Err(ids::UPDATE_PCB_BUSY);
    }
    let loaded = app
        .document_state
        .project_by_id(project)
        .ok_or(ids::UPDATE_PCB_NOT_IN_PROJECT)?;
    let name = file_name(&loaded.path);
    let board = Signex::project_board(loaded);
    if apply && board.is_none() {
        return Err(ids::UPDATE_PCB_NO_BOARD);
    }
    // A run keeps its state with the agent's deferred work; only a
    // person's dialog is UI state (#3032).
    let slot = match run {
        Some(call) => {
            let core = UpdatePcbCore::new(project, name, board.clone(), apply);
            app.agent.update_pcb_run = Some(Box::new(UpdatePcbRun { core, call }));
            UpdatePcbSlot::Run
        }
        None => {
            let state = UpdatePcbState::new(project, name, board.clone(), apply);
            app.ui_state.update_pcb = Some(Box::new(state));
            UpdatePcbSlot::Dialog
        }
    };
    match board {
        Some(board) => Ok(app.begin_update_pcb_board(slot, &board)),
        None => Ok(Task::none()),
    }
}

fn begin_update_pcb_board(app: &mut Signex, slot: UpdatePcbSlot, board: &Path) -> Task<Message> {
    if app.document_state.board_engine(board).is_some() {
        return app.read_update_pcb_first(slot);
    }
    if app.is_board_opening(board) {
        return Task::none();
    }
    // A run from operands opens it behind the person's tab (#2984).
    let opened = if slot == UpdatePcbSlot::Run {
        app.open_document_behind(board.to_path_buf(), false)
    } else {
        app.open_path_reported(board.to_path_buf())
    };
    match opened {
        Ok(task) => task,
        Err(_) => {
            app.fail_update_pcb_board_missing(slot, board);
            Task::none()
        }
    }
}

fn is_board_opening(app: &Signex, board: &Path) -> bool {
    app.document_state.pending_opens.contains(board)
        || app.ui_state.pending_sheet_opens.contains_key(board)
}

fn fail_update_pcb_board_missing(app: &mut Signex, slot: UpdatePcbSlot, board: &Path) {
    let logged = signex_i18n::I18n::en_us().message_plain(
        ids::UPDATE_PCB_BOARD_MISSING,
        &[("board", file_name(board).into())],
    );
    let shown = t!(app.ui_state.i18n, ids::UPDATE_PCB_BOARD_MISSING, "board" => file_name(board))
        .into_string();
    app.fail_update_pcb_as(slot, &logged, shown);
}

/// The project of `slot` was closed. One opened again from the same file is
/// another project.
pub(super) fn fail_project_closed(app: &mut Signex, slot: UpdatePcbSlot) {
    let logged = signex_i18n::I18n::en_us().message_plain(ids::UPDATE_PCB_PROJECT_CLOSED, &[]);
    let shown = app.update_pcb_text(ids::UPDATE_PCB_PROJECT_CLOSED);
    app.fail_update_pcb_as(slot, &logged, shown);
}

fn sync_update_pcb(app: &mut Signex) -> Task<Message> {
    let run = app.sync_update_pcb_board(UpdatePcbSlot::Run);
    let opened = Task::batch([run, app.sync_update_pcb_board(UpdatePcbSlot::Dialog)]);
    Task::batch([opened, app.answer_failed_update_pcb_run()])
}

fn sync_update_pcb_board(app: &mut Signex, slot: UpdatePcbSlot) -> Task<Message> {
    let Some(state) = app.update_pcb_core(slot) else {
        return Task::none();
    };
    let (Phase::Opening, Some(board)) = (&state.phase, state.board.clone()) else {
        return Task::none();
    };
    if app.document_state.board_engine(&board).is_some() {
        return app.read_update_pcb_first(slot);
    }
    if !app.is_board_opening(&board) {
        app.fail_update_pcb_board_missing(slot, &board);
    }
    Task::none()
}

fn read_update_pcb_first(app: &mut Signex, slot: UpdatePcbSlot) -> Task<Message> {
    let previous = UpdatePcbRead { slot, list: None };
    app.start_update_pcb_read(previous)
}

fn start_update_pcb_read(app: &mut Signex, read: UpdatePcbRead) -> Task<Message> {
    match read.slot {
        UpdatePcbSlot::Run => read_design(app, read),
        UpdatePcbSlot::Dialog => super::settled::start_dialog_read(app, read.list),
    }
}

/// Start `read` on the worker, over the project as it is now.
pub(super) fn read_design(app: &mut Signex, read: UpdatePcbRead) -> Task<Message> {
    let UpdatePcbRead {
        slot,
        list: previous,
    } = read;
    let Some(state) = app.update_pcb_core(slot) else {
        return Task::none();
    };
    let (Some(board_path), project_id) = (state.board.clone(), state.project) else {
        return Task::none();
    };
    let Some(engine) = app.document_state.board_engine(&board_path) else {
        return Task::none();
    };
    let (board, revision) = (engine.board().clone(), engine.revision());
    let Some(project) = app.document_state.project_by_id(project_id) else {
        fail_project_closed(app, slot);
        return Task::none();
    };
    let Some(root) = project_root_sheet_path(project) else {
        let logged = signex_i18n::I18n::en_us().message_plain(ids::UPDATE_PCB_NO_SCHEMATIC, &[]);
        let shown = app.update_pcb_text(ids::UPDATE_PCB_NO_SCHEMATIC);
        app.fail_update_pcb_as(slot, &logged, shown);
        return Task::none();
    };
    let project_dir = project.dir().to_path_buf();
    // A run from operands reads the scope its request fixed: this pass
    // can come after the board opened, outside the request (#3580).
    let scope = match (slot, &app.agent.update_pcb_run) {
        (UpdatePcbSlot::Run, Some(run)) => run.call.libraries.clone(),
        _ => app.project_library_ids(Some(project)),
    };
    let request = DesignRequest {
        naming: crate::app::saved_channel_naming::SavedChannelNaming::of(&project.data),
        plan: plan_project_sheets_for(&app.document_state, &root),
        project_dir,
        board,
        revision,
        libraries: app.library_rows_in(scope.as_ref()),
        open_revisions: app
            .document_state
            .engines
            .iter()
            .map(|(path, engine)| (path.clone(), engine.revision()))
            .collect(),
        previous,
    };
    let job = app.agent.next_update_pcb_job();
    let Some(state) = app.update_pcb_core_mut(slot) else {
        return Task::none();
    };
    state.job = job;
    state.phase = Phase::Computing;
    if slot == UpdatePcbSlot::Dialog
        && let Some(dialog) = app.ui_state.update_pcb.as_mut()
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
    app: &mut Signex,
    job: u64,
    result: Result<Arc<super::Computed>, String>,
) -> Task<Message> {
    // The run and the dialog can both wait for a read: the job number
    // says whose it is.
    let Some(slot) = app.update_pcb_slot_of(job) else {
        return Task::none();
    };
    if slot == UpdatePcbSlot::Dialog
        && let Some(goes_on) = super::settled::read_again(app)
    {
        return goes_on;
    }
    let Some(state) = super::headless::slot_core_mut(
        slot,
        &mut app.agent.update_pcb_run,
        &mut app.ui_state.update_pcb,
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
                        app.ui_state.i18n,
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
                        super::rules_from_schematic::problem_line(&app.ui_state.i18n, problem)
                            .into_string(),
                    );
                }
            }
            state.snapshot = Some(Arc::clone(&computed.snapshot));
            state.list = Some(computed.list.clone());
            state.phase = Phase::Ready;
            if state.apply {
                return app.finish_update_pcb_list(slot);
            }
        }
        Err(why) => app.fail_update_pcb(slot, why),
    }
    Task::none()
}

fn tick_update_pcb(
    app: &mut Signex,
    change: impl FnOnce(&mut EcoChangeList) -> bool,
) -> Task<Message> {
    let Some(dialog) = app.ui_state.update_pcb.as_mut() else {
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
    let job = app.agent.next_update_pcb_job();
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

fn fail_update_pcb(app: &mut Signex, slot: UpdatePcbSlot, why: String) {
    let logged = why.clone();
    app.fail_update_pcb_as(slot, &logged, why);
}

fn fail_update_pcb_as(app: &mut Signex, slot: UpdatePcbSlot, logged: &str, why: String) {
    if app.update_pcb_core(slot).is_none() {
        return;
    }
    app.log_update_pcb_refused(logged);
    let Some(state) = app.update_pcb_core_mut(slot) else {
        return;
    };
    if slot == UpdatePcbSlot::Run {
        state.phase = Phase::Failed(logged.to_string());
    } else if state.apply {
        app.ui_state.update_pcb = None;
    } else {
        state.phase = Phase::Failed(why);
    }
}

fn log_update_pcb_refused(_app: &Signex, why: &str) {
    // Whole: the reason can name a document by its full path.
    crate::diagnostics::log_worded_warning(
        signex_i18n::I18n::en_us().message_plain(ids::UPDATE_PCB_REFUSED, &[("why", why.into())]),
    );
}

fn refuse_update_pcb(app: &mut Signex, why: MessageId) -> Task<Message> {
    app.log_update_pcb_refused(&signex_i18n::I18n::en_us().message_plain(why, &[]));
    app.document_view.error_notice = Some(ErrorNotice::new(ids::UPDATE_PCB_TITLE, why));
    Task::none()
}

fn update_pcb_text(app: &Signex, id: MessageId) -> String {
    t!(app.ui_state.i18n, id).into_string()
}

fn library_rows(app: &Signex, project: &crate::app::state::LoadedProject) -> Vec<LibraryRows> {
    app.library_rows_in(app.project_library_ids(Some(project)).as_ref())
}

fn library_rows_in(
    app: &Signex,
    scope: Option<&std::collections::HashSet<uuid::Uuid>>,
) -> Vec<LibraryRows> {
    app.library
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

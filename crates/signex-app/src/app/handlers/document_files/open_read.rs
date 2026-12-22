//! Off-thread document opens (#859): start a read as a `Task`, then install
//! the result in `update` only while it is still the read that was asked for.

use std::path::PathBuf;

use iced::Task;

use super::super::super::*;
use crate::app::document_read::{LoadedDocument, OpenFailure, ReadJob, ReadRequest};

/// What the blocking part of an open answers.
type ReadResult = Result<Box<LoadedDocument>, OpenFailure>;

impl Signex {
    /// Run `job` on a worker for `path`. A read already in flight for the
    /// same path (a double click) spawns nothing: its completion opens the
    /// one tab.
    pub(crate) fn begin_document_read(&mut self, path: PathBuf, job: ReadJob) -> Task<Message> {
        begin_document_read(self, path, job)
    }

    /// [`Self::begin_document_read`] with the blocking part `read`, which
    /// runs on a worker and gets the path.
    pub(crate) fn begin_read_job(
        &mut self,
        path: PathBuf,
        read: impl FnOnce(&std::path::Path) -> ReadResult + Send + 'static,
    ) -> Task<Message> {
        begin_read_job(self, path, read)
    }

    /// Install a finished read, unless it went stale while it ran: the
    /// project or all documents were closed (the claim was cancelled), the
    /// path was requested again, or another route already opened a tab.
    /// `run_inside` is the read worker's verdict on the path in a headless
    /// run; an installed sheet keeps it.
    pub(crate) fn handle_document_read_finished(
        &mut self,
        request: ReadRequest,
        result: Result<Box<LoadedDocument>, OpenFailure>,
        run_inside: Option<bool>,
    ) -> Task<Message> {
        handle_document_read_finished(self, request, result, run_inside)
    }

    fn finish_document_read(
        &mut self,
        request: ReadRequest,
        result: Result<Box<LoadedDocument>, OpenFailure>,
        run_inside: Option<bool>,
    ) -> Task<Message> {
        finish_document_read(self, request, result, run_inside)
    }

    pub(crate) fn has_tab_for(&self, path: &std::path::Path) -> bool {
        has_tab_for(self, path)
    }

    /// A finished open whose tab already exists must not make a second one
    /// aliasing the same engine (#478).
    pub(crate) fn log_duplicate_open(path: &std::path::Path) {
        tracing::debug!(
            path = %path.display(),
            "dropped a finished document read: a tab for it is already open"
        );
    }

    /// Closing every document also abandons the opens and restores still
    /// running, so none of them reopens a tab afterwards.
    pub(crate) fn cancel_in_flight_reads(&mut self) {
        cancel_in_flight_reads(self)
    }

    fn install_loaded_document(
        &mut self,
        path: PathBuf,
        document: LoadedDocument,
    ) -> Task<Message> {
        install_loaded_document(self, path, document)
    }

    /// Log a failed read (and raise its notice when it has one); returns
    /// the reason, for a command request's answer (#4064).
    fn report_read_failure(&mut self, failure: OpenFailure) -> String {
        report_read_failure(self, failure)
    }

    pub(crate) fn open_symbol_editor_tab(
        &mut self,
        path: PathBuf,
        file: signex_library::SymbolFile,
    ) {
        open_symbol_editor_tab(self, path, file)
    }

    pub(crate) fn open_footprint_editor_tab(
        &mut self,
        path: PathBuf,
        file: signex_library::FootprintFile,
    ) {
        open_footprint_editor_tab(self, path, file)
    }

    fn push_primitive_tab(
        &mut self,
        path: PathBuf,
        title: String,
        project_id: Option<crate::app::ProjectId>,
        kind: crate::app::TabKind,
    ) {
        push_primitive_tab(self, path, title, project_id, kind)
    }
}

fn begin_document_read(app: &mut Signex, path: PathBuf, job: ReadJob) -> Task<Message> {
    app.begin_read_job(path, move |path| job.run(path))
}

fn begin_read_job(
    app: &mut Signex,
    path: PathBuf,
    read: impl FnOnce(&std::path::Path) -> ReadResult + Send + 'static,
) -> Task<Message> {
    if app.sheet_switch_refused_in_window("Opening a document") {
        return Task::none();
    }
    let Some(generation) = app.document_state.pending_opens.begin(path.clone()) else {
        return Task::none();
    };
    let request = ReadRequest {
        path: path.clone(),
        generation,
    };
    // A headless run's folders: the worker judges the path, not `update`.
    let run = app.run_folders().cloned();
    let job = move || {
        let run_inside = run.map(|run| run.holds(&path));
        (read(&path), run_inside)
    };
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(job)
                .await
                .unwrap_or_else(|e| (Err(OpenFailure::Card(e)), None))
        },
        move |(result, run_inside)| {
            Message::File(FileMsg::DocumentReadFinished {
                request,
                result,
                run_inside,
            })
        },
    )
}

fn handle_document_read_finished(
    app: &mut Signex,
    request: ReadRequest,
    result: Result<Box<LoadedDocument>, OpenFailure>,
    run_inside: Option<bool>,
) -> Task<Message> {
    let path = request.path.clone();
    let generation = request.generation;
    // A stale completion (closed meanwhile, asked again) is not the read a
    // descent waits for and must not settle it.
    let current = app
        .document_state
        .pending_opens
        .is_current(&path, generation);
    // A back / forward step installs its tab without making a visit.
    let stepping = current && app.is_history_step_read(&path, generation);
    // A read overtaken by a newer request installs its tab but leaves the
    // view, and the history, where the user put them.
    let overtaken = current && app.is_superseded_sheet_open(&path, generation);
    let kept_view = overtaken.then(|| app.active_tab_path()).flatten();
    if stepping || overtaken {
        app.document_view.net_nav.history.hold(true);
    }
    let task = app.finish_document_read(request, result, run_inside);
    if let Some(kept) = kept_view
        && app.active_tab_path().as_deref() != Some(kept.as_path())
    {
        app.activate_tab_for_path(&kept);
    }
    if stepping || overtaken {
        app.document_view.net_nav.history.hold(false);
    }
    // A Create Sheet request from the Projects tree was waiting on it.
    app.resume_create_sheet(&path, true);
    // So was a Show History from the Projects tree (mockup row 20).
    let task = Task::batch([task, app.resume_tree_history(&path)]);
    // So was a sheet open, which records its placement and runs what it
    // asked for now.
    if current {
        return Task::batch([task, app.finish_sheet_open(&path, generation)]);
    }
    task
}

fn finish_document_read(
    app: &mut Signex,
    request: ReadRequest,
    result: Result<Box<LoadedDocument>, OpenFailure>,
    run_inside: Option<bool>,
) -> Task<Message> {
    if !app
        .document_state
        .pending_opens
        .finish(&request.path, request.generation)
    {
        tracing::debug!(
            path = %request.path.display(),
            generation = request.generation,
            "dropped a stale document read"
        );
        return Task::none();
    }
    // A tab, or a dirty engine or board parked without one (a sheet-reference
    // rewrite loaded it while this read ran), already owns the file:
    // installing the read would replace its edits with disk content.
    if app.is_open_result_superseded(&request.path, &result) {
        if let Ok(document) = &result
            && let LoadedDocument::Schematic { title, .. } | LoadedDocument::Pcb { title, .. } =
                document.as_ref()
        {
            app.attach_parked_tab_for_superseded_open(&request.path, title.clone());
            app.activate_tab_for_path(&request.path);
        }
        return Task::none();
    }
    match result {
        Ok(document) => {
            let installed = request.path.clone();
            let task = app.install_loaded_document(request.path, *document);
            // The read worker's verdict on the sheet, in a headless run.
            if app.document_state.engines.contains_key(&installed) {
                app.document_state.record_run_sheet(&installed, run_inside);
            }
            // A copied file that repeats an id is told and repaired as it
            // opens, not when an agent first asks (#2172).
            app.reconcile_document_ids();
            task
        }
        Err(failure) => {
            // No silent no-op: a descent into a missing child offers to
            // create the file (#1275).
            let missing = matches!(failure, OpenFailure::Missing(_));
            let reason = app.report_read_failure(failure);
            app.note_command_refusal(&request.path, &reason);
            app.sheet_read_failed(&request.path, request.generation, missing)
        }
    }
}

fn has_tab_for(app: &Signex, path: &std::path::Path) -> bool {
    app.document_state.tabs.iter().any(|tab| tab.path == path)
}

fn cancel_in_flight_reads(app: &mut Signex) {
    app.document_state.pending_opens.cancel_all();
    app.ui_state.pending_create_sheet = None;
    app.ui_state.pending_tree_history = None;
    app.ui_state.rooms.tree_select = None;
    app.ui_state.pending_sheet_opens.clear();
    app.document_state.pending_restores.cancel_all_retaining();
}

fn install_loaded_document(
    app: &mut Signex,
    path: PathBuf,
    document: LoadedDocument,
) -> Task<Message> {
    match document {
        LoadedDocument::Schematic { title, sheet, disk } => {
            if app.focus_alias_if_open(&path, &disk) {
                return Task::none();
            }
            app.open_schematic_tab(path.clone(), title, *sheet);
            app.record_disk_read(&path, disk);
            // A recovery copy from an earlier run is reconciled with the
            // file before any prompt can offer it.
            return app.autosave_check_recovery(&path);
        }
        LoadedDocument::Pcb { title, board, disk } => {
            if app.focus_alias_if_open(&path, &disk) {
                return Task::none();
            }
            app.open_pcb_tab(path.clone(), title, *board);
            app.record_disk_read(&path, disk);
        }
        LoadedDocument::Symbol { file, repairs } => {
            app.open_symbol_editor_tab(path.clone(), *file);
            app.open_repaired_symbol(&path, &repairs);
            // An earlier run's recovery copy of this symbol (#1185).
            return app.autosave_check_recovery(&path);
        }
        LoadedDocument::Footprint(file) => {
            app.open_footprint_editor_tab(path.clone(), *file);
            // An earlier run's recovery copy of this footprint (#1185).
            return app.autosave_check_recovery(&path);
        }
    }
    Task::none()
}

fn report_read_failure(app: &mut Signex, failure: OpenFailure) -> String {
    match failure {
        OpenFailure::LogOnly(message) => {
            crate::diagnostics::log_error(
                "Failed to open project tree document",
                &anyhow::anyhow!(message.clone()),
            );
            message
        }
        OpenFailure::Missing(message) => {
            crate::diagnostics::log_info(message.clone());
            message
        }
        OpenFailure::Card(message) => {
            crate::diagnostics::log_error(
                "Failed to open primitive",
                &anyhow::anyhow!(message.clone()),
            );
            app.document_view.error_notice = Some(crate::app::state::ErrorNotice::open(
                crate::app::state::untranslated(message.clone()),
            ));
            message
        }
    }
}

fn open_symbol_editor_tab(app: &mut Signex, path: PathBuf, file: signex_library::SymbolFile) {
    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| {
            if !file.display_name.is_empty() {
                file.display_name.clone()
            } else {
                file.symbols[0].name.clone()
            }
        });
    let project_id = app.document_state.project_for_path(&path).map(|p| p.id);
    let mut state = crate::app::SymbolDocument::new(path.clone(), file);
    state.draft.history_generation = app.document_state.next_symbol_history_base();
    let opened = !app.document_state.holds_document(&path);
    app.document_state
        .symbol_editors
        .insert(path.clone(), state);
    if opened {
        app.document_state.note_document_opened(&path);
    }
    app.push_primitive_tab(
        path.clone(),
        title,
        project_id,
        crate::app::TabKind::SymbolEditor(path.clone()),
    );
    app.seed_owed_cascade(&path);
}

fn open_footprint_editor_tab(app: &mut Signex, path: PathBuf, file: signex_library::FootprintFile) {
    // v0.18.6 — the `FootprintFile` envelope stays with the editor so
    // saves keep `file_uuid` and any multi-footprint siblings.
    let display_name = file.footprints[0].name.clone();
    // A library names a footprint file by the footprint's uuid, which says
    // nothing to the user: the tab shows the footprint's name then.
    let title = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|stem| uuid::Uuid::parse_str(stem).is_err())
        .unwrap_or(display_name);
    let project_id = app.document_state.project_for_path(&path).map(|p| p.id);
    // HI-23: seed snap-disabled from the user's persisted global toggle
    // so opening a .snxfpt while snap is off doesn't reset the editor.
    let state = crate::app::FootprintDocument::new(path.clone(), file)
        .with_global_snap_disabled(!app.ui_state.snap_enabled);
    let opened = !app.document_state.holds_document(&path);
    app.document_state
        .footprint_editors
        .insert(path.clone(), state);
    if opened {
        app.document_state.note_document_opened(&path);
    }
    app.push_primitive_tab(
        path.clone(),
        title,
        project_id,
        crate::app::TabKind::FootprintEditor(path.clone()),
    );
    app.seed_owed_cascade(&path);
}

fn push_primitive_tab(
    app: &mut Signex,
    path: PathBuf,
    title: String,
    project_id: Option<crate::app::ProjectId>,
    kind: crate::app::TabKind,
) {
    app.park_active_schematic_session();
    app.document_state.tabs.push(crate::app::TabInfo {
        title,
        path,
        project_id,
        kind,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    // Standalone primitive tabs don't drive `active_path` — clear so the
    // canvas doesn't render a stale schematic.
    app.document_state.active_path = None;
    app.refresh_panel_ctx();
}

//! Document/project open + create handlers. Split from `handlers/document_files.rs`.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result};

use super::super::super::*;
use super::new_project::{
    NewProjectPlan, RuleSeed, new_project_parts, write_new_project,
    write_new_project_files_reporting,
};
use super::spelling::OpenGate;
use super::store_create::{CreatePlace, Creation};

impl Signex {
    /// An async read+parse of a document came back failed: log it and
    /// raise the Open Failed notice (a log line alone is invisible to
    /// someone who double-clicked a file).
    pub(crate) fn report_open_failure(&mut self, message: String) {
        report_open_failure(self, message)
    }

    pub(crate) fn handle_document_file_opened(
        &mut self,
        path: Option<PathBuf>,
    ) -> iced::Task<Message> {
        handle_document_file_opened(self, path)
    }

    /// Open `path` as the Open dialog's answer does. A refusal is logged and
    /// raised as the Open Failed notice, and its reason is returned too.
    pub(crate) fn open_path_reported(
        &mut self,
        path: PathBuf,
    ) -> Result<iced::Task<Message>, String> {
        open_path_reported(self, path)
    }

    /// Log a refused open and raise it as the Open Failed notice; returns
    /// the reason.
    pub(crate) fn report_refused_open(&mut self, error: &anyhow::Error) -> String {
        report_refused_open(self, error)
    }

    pub(crate) fn handle_new_project_file(&mut self, path: Option<PathBuf>) -> iced::Task<Message> {
        handle_new_project_file(self, path)
    }

    /// Create the project at `path` as `plan` says (the plain Save As pick,
    /// or the New Project dialog's choices). A path that is not a project
    /// file is logged, raised as the notice and returned. A second create for
    /// a path still being written is returned only; one the worker refuses
    /// comes back through `handle_new_project_written`.
    pub(crate) fn start_new_project(
        &mut self,
        path: PathBuf,
        plan: NewProjectPlan,
    ) -> Result<iced::Task<Message>, String> {
        start_new_project(self, path, plan)
    }

    fn report_new_project_failure(&mut self, error: &str) {
        report_new_project_failure(self, error)
    }

    /// Completion of the off-thread New Project writes: on success load the
    /// project and open its companion schematic; a failure raises the notice.
    pub(crate) fn handle_new_project_written(
        &mut self,
        project_path: PathBuf,
        result: Result<PathBuf, String>,
    ) -> iced::Task<Message> {
        handle_new_project_written(self, project_path, result)
    }

    /// Load a freshly written project and open its companion schematic as
    /// a tab (`<stem>.snxsch` beside the `.snxprj`).
    fn open_new_project(&mut self, project_path: &std::path::Path) -> Result<iced::Task<Message>> {
        open_new_project(self, project_path)
    }

    /// Help ▸ Open Sample Project: unpack the bundled sample (once) into
    /// the per-user config directory on a blocking worker, so `update`
    /// does no IO. `handle_sample_project_unpacked` opens it.
    pub(crate) fn handle_open_sample_project(&mut self) -> iced::Task<Message> {
        handle_open_sample_project(self)
    }

    /// Open the unpacked sample project and its sheet like any other
    /// project. A failure reaches the log and the Open Failed notice.
    pub(crate) fn handle_sample_project_unpacked(
        &mut self,
        result: Result<PathBuf, String>,
    ) -> iced::Task<Message> {
        handle_sample_project_unpacked(self, result)
    }

    fn report_sample_failure(&mut self, error: &anyhow::Error) {
        report_sample_failure(self, error)
    }

    pub(crate) fn handle_active_document_save_requested(&mut self) -> iced::Task<Message> {
        handle_active_document_save_requested(self)
    }

    pub(crate) fn handle_active_document_save_as_requested(
        &mut self,
        from_path: PathBuf,
        to_path: PathBuf,
    ) -> iced::Task<Message> {
        handle_active_document_save_as_requested(self, from_path, to_path)
    }

    pub(crate) fn open_document_path(&mut self, path: PathBuf) -> Result<iced::Task<Message>> {
        open_document_path(self, path)
    }

    fn open_project_file(&mut self, path: PathBuf) -> Result<iced::Task<Message>> {
        open_project_file(self, path)
    }

    /// Append a `LoadedProject` for `project_path` to the workspace if
    /// it isn't already loaded, then make it active. De-dupes by path
    /// so re-opening the same project just switches activity. Used by
    /// both `open_project_file` (direct .standard_pro open) and the
    /// companion-project path inside `open_schematic_file` /
    /// `open_pcb_file`.
    ///
    /// Returns the resolved `ProjectId` **plus** a `Task` that prepares
    /// the project's cold `.snxlib` mounts off the UI thread (#99 part
    /// 2c). The `ProjectId` still comes back synchronously because every
    /// caller uses it immediately — `.snxprj` parsing itself stays
    /// synchronous on purpose: `parse_project` measures 0.018 ms and does
    /// not scale with library count, so making it async would buy nothing
    /// and would break that immediate use. The library mounts are the
    /// part that actually costs frames.
    fn load_or_activate_project(
        &mut self,
        project_path: &std::path::Path,
    ) -> Result<(crate::app::state::ProjectId, iced::Task<Message>)> {
        load_or_activate_project(self, project_path)
    }

    /// Whether a document already owns `path`: it has a tab, a board parked
    /// when its dirty tab closed, or an engine holding unsaved edits (a
    /// parked tab-less engine). A clean tab-less
    /// engine owns nothing: reopening reads the file, which is the truth.
    /// Exact path equality, pending the `CaseFold` key (#1034).
    pub(crate) fn path_is_owned_by_open_document(&self, path: &std::path::Path) -> bool {
        path_is_owned_by_open_document(self, path)
    }

    /// The owner of a superseded open result may be a dirty board or
    /// engine parked without a tab (a sheet-reference rewrite loaded it
    /// while the open was in flight). The user asked for that tab, so attach
    /// it to the parked document, exactly like a re-open does; nothing is
    /// read from disk and the document is kept as is.
    pub(crate) fn attach_parked_tab_for_superseded_open(
        &mut self,
        path: &std::path::Path,
        title: String,
    ) {
        attach_parked_tab_for_superseded_open(self, path, title)
    }

    /// An open result landed for a path a document now owns (a Save As got
    /// there first, #1089): applying it would push a second tab and replace
    /// the owner's engine with disk content, losing its edits. The caller
    /// drops the result; this logs why, including that an `Err` was dropped.
    pub(crate) fn is_open_result_superseded<T, E>(
        &self,
        path: &std::path::Path,
        result: &Result<T, E>,
    ) -> bool {
        is_open_result_superseded(self, path, result)
    }

    /// #478 review — dedup guard shared by `open_schematic_file` /
    /// `open_pcb_file`. Mirrors the activate-existing convention in
    /// `handle_open_primitive`: if `path` already has a tab, activate
    /// it. If it doesn't, but an async open for it is already in
    /// flight (spawned by a previous call, not yet completed), do
    /// nothing and let that completion create the tab — spawning a
    /// second `Task::perform` for the same path would let both
    /// completions push a tab aliasing one `document_state.engines`
    /// entry, and closing one would orphan the other. Returns `true`
    /// when the caller must stop and not spawn a new open `Task`.
    fn activate_or_skip_duplicate_open(&mut self, path: &std::path::Path) -> bool {
        activate_or_skip_duplicate_open(self, path)
    }

    /// Is the companion `.snxprj` being moved or rewritten? Then this sheet
    /// opens without its project, and the Messages panel says why instead of
    /// blaming a parse failure.
    fn companion_project_is_busy(&self, companion: &std::path::Path) -> bool {
        companion_project_is_busy(self, companion)
    }

    /// Activate the tab that owns `path`, if any. Returns whether one exists.
    pub(crate) fn activate_tab_for_path(&mut self, path: &std::path::Path) -> bool {
        activate_tab_for_path(self, path)
    }

    fn open_schematic_file(&mut self, path: PathBuf) -> Result<iced::Task<Message>> {
        open_schematic_file(self, path)
    }

    fn open_schematic_resolved(&mut self, path: PathBuf) -> Result<iced::Task<Message>> {
        open_schematic_resolved(self, path)
    }

    fn open_pcb_file(&mut self, path: PathBuf) -> Result<iced::Task<Message>> {
        open_pcb_file(self, path)
    }

    fn open_pcb_resolved(&mut self, path: PathBuf) -> Result<iced::Task<Message>> {
        open_pcb_resolved(self, path)
    }
}

fn report_open_failure(app: &mut Signex, message: String) {
    crate::diagnostics::log_error(
        "Failed to open document path",
        &anyhow::anyhow!(message.clone()),
    );
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::open(
        crate::app::state::untranslated(message),
    ));
}

fn handle_document_file_opened(app: &mut Signex, path: Option<PathBuf>) -> iced::Task<Message> {
    match path {
        Some(path) => app
            .open_path_reported(path)
            .unwrap_or_else(|_| iced::Task::none()),
        None => iced::Task::none(),
    }
}

fn open_path_reported(app: &mut Signex, path: PathBuf) -> Result<iced::Task<Message>, String> {
    app.interaction_state.editing_text = None;
    app.interaction_state.context_menu = None;

    app.open_document_path(path.clone()).map_err(|error| {
        let reason = app.report_refused_open(&error);
        app.note_command_refusal(&path, &reason);
        reason
    })
}

fn report_refused_open(app: &mut Signex, error: &anyhow::Error) -> String {
    crate::diagnostics::log_error("Failed to open document path", error);
    let reason = format!("{error:#}");
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::open(
        crate::app::state::verbatim(reason.clone()),
    ));
    reason
}

fn handle_new_project_file(app: &mut Signex, path: Option<PathBuf>) -> iced::Task<Message> {
    match path {
        Some(path) => app
            .start_new_project(path, NewProjectPlan::default())
            .unwrap_or_else(|_| iced::Task::none()),
        None => iced::Task::none(),
    }
}

fn start_new_project(
    app: &mut Signex,
    path: PathBuf,
    plan: NewProjectPlan,
) -> Result<iced::Task<Message>, String> {
    app.interaction_state.editing_text = None;
    app.interaction_state.context_menu = None;
    // A create command names its path here, not in an operand (#4064).
    app.document_state.bind_command_refusal(&path);

    match new_project_parts(&path) {
        // The directory, the refusal check and the file writes run on a
        // blocking worker; `handle_new_project_written` opens the project.
        Ok(_) => {
            // A second New Project for the same path while the first
            // worker is pending would race it; ignore it.
            if !app.document_state.pending_opens.insert(path.clone()) {
                let reason = format!("{} is already being created", path.display());
                app.note_command_refusal(&path, &reason);
                return Err(reason);
            }
            app.document_state.new_project_writes.insert(path.clone());
            let seed = capture_rule_seed(app);
            if app.effect_ports.is_some() {
                return Ok(create_through_store(app, path, seed, plan));
            }
            Ok(iced::Task::perform(
                super::super::dock::project_navigation::add_io::on_blocking_pool({
                    let path = path.clone();
                    move || {
                        write_new_project_files_reporting(&path, &seed, &plan)
                            .map_err(|e| format!("{e:#}"))
                    }
                }),
                move |done| {
                    let (result, profile_writes) = match done {
                        Ok((written, ended)) => (Ok(written), ended),
                        Err(why) => (Err(why), None),
                    };
                    Message::File(FileMsg::NewProjectWritten {
                        path,
                        result,
                        profile_writes,
                    })
                },
            ))
        }
        Err(error) => {
            let reason = format!("{error:#}");
            app.report_new_project_failure(&reason);
            app.note_command_refusal(&path, &reason);
            Err(reason)
        }
    }
}

/// What New Project starts from, taken in one place on the UI thread: the
/// chosen profile name and the profile writes still queued, so the worker
/// reads the library after exactly those writes for exactly that name. A
/// later pick or edit is for the next New Project (#4200).
pub(super) fn capture_rule_seed(app: &Signex) -> RuleSeed {
    RuleSeed {
        dir: crate::rule_profiles::profiles_dir(),
        selected: app.default_rule_profile().map(str::to_owned),
        pending: app.pending_profile_writes(),
        annotate_undo: Some(app.document_state.settings.annotate_undo),
        // #2868: the project keeps its own copy from now on.
        dimension: Some(app.document_state.settings.pcb_dimension_defaults.clone()),
    }
}

/// Create the project chosen as `path` through the document store, below the
/// folder it was chosen in. The queued profile writes run before its files,
/// so how they ended is reported for a creation that failed too (#4197).
fn create_through_store(
    app: &mut Signex,
    path: PathBuf,
    seed: RuleSeed,
    plan: NewProjectPlan,
) -> iced::Task<Message> {
    let place = CreatePlace {
        project: None,
        folder: path.parent().unwrap_or(&path).to_path_buf(),
        file: path.clone(),
        beside: path.clone(),
    };
    let asked_by = app.command_subject();
    let chosen = path.clone();
    let ended = Arc::new(OnceLock::new());
    let ran = Arc::clone(&ended);
    Creation::new(
        place,
        asked_by,
        move |files| {
            write_new_project(&chosen, &seed, &plan, Some(files), &ran)
                .map_err(|e| format!("{e:#}"))
        },
        move |result| {
            Message::File(FileMsg::NewProjectWritten {
                path,
                result: result.map_err(|failed| failed.why),
                profile_writes: ended.get().cloned(),
            })
        },
    )
    .begin(app)
}

fn report_new_project_failure(app: &mut Signex, error: &str) {
    crate::diagnostics::log_error(
        "Failed to create new project",
        &anyhow::anyhow!(error.to_owned()),
    );
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::create(
        signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_NEW_PROJECT_FAILED)
            .arg("error", error),
    ));
}

fn handle_new_project_written(
    app: &mut Signex,
    project_path: PathBuf,
    result: Result<PathBuf, String>,
) -> iced::Task<Message> {
    app.document_state
        .pending_opens
        .remove_untracked(&project_path);
    app.document_state.new_project_writes.remove(&project_path);
    // Before the dialog takes a failure as its own and returns (#4064).
    if let Err(error) = &result {
        app.note_command_refusal(&project_path, error);
    }
    let Some(closed) = app.finish_dialog_create(&project_path, &result) else {
        return iced::Task::none();
    };
    let written = match result {
        Ok(written) => written,
        Err(error) => {
            app.report_new_project_failure(&error);
            return iced::Task::none();
        }
    };
    match app.open_new_project(&written) {
        Ok(task) => iced::Task::batch([closed, task]),
        Err(error) => {
            let reason = format!("{error:#}");
            app.report_new_project_failure(&reason);
            app.note_command_refusal(&project_path, &reason);
            closed
        }
    }
}

fn open_new_project(
    app: &mut Signex,
    project_path: &std::path::Path,
) -> Result<iced::Task<Message>> {
    let (dir, stem) = new_project_parts(project_path)?;
    let sch_path = dir.join(format!("{stem}.snxsch"));

    // The project itself opens synchronously (a directory-driven
    // `.snxprj` parse, no heavy IO) — only the schematic tab's
    // read+parse below is async, via `open_document_path`'s
    // `snxsch` branch.
    let project_task = app.open_document_path(project_path.to_path_buf())?;
    let schematic_task = {
        // Best-effort: surface the schematic tab so the new project
        // lands the user on a drawable canvas. A failure is logged
        // to the Messages panel and leaves them on the Welcome view.
        match app.open_document_path(sch_path) {
            Ok(task) => task,
            Err(error) => {
                crate::diagnostics::log_error("Open new project schematic", &error);
                iced::Task::none()
            }
        }
    };
    app.refresh_panel_ctx();
    // Both Tasks go back to the runtime: the project's library
    // mounts must never be dropped (see `open_document_path`).
    Ok(iced::Task::batch([project_task, schematic_task]))
}

fn handle_open_sample_project(app: &mut Signex) -> iced::Task<Message> {
    let Some(root) = crate::sample_project::sample_root() else {
        app.report_sample_failure(&anyhow::anyhow!(
            "no per-user config directory to unpack the sample into"
        ));
        return iced::Task::none();
    };
    iced::Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                crate::sample_project::ensure_extracted(&root)
                    .map(|_| root)
                    .map_err(|error| format!("{error:#}"))
            })
            .await
            .unwrap_or_else(|error| Err(format!("sample unpack did not complete: {error}")))
        },
        |result| Message::File(FileMsg::SampleProjectUnpacked(result)),
    )
}

fn handle_sample_project_unpacked(
    app: &mut Signex,
    result: Result<PathBuf, String>,
) -> iced::Task<Message> {
    let root = match result {
        Ok(root) => root,
        Err(message) => {
            app.report_sample_failure(&anyhow::anyhow!(message));
            return iced::Task::none();
        }
    };
    let project_task = match app.open_document_path(crate::sample_project::project_path(&root)) {
        Ok(task) => task,
        Err(error) => {
            app.report_sample_failure(&error);
            return iced::Task::none();
        }
    };
    // The project task carries cold library mounts; never drop it.
    let sheet_task = match app.open_document_path(crate::sample_project::sheet_path(&root)) {
        Ok(task) => task,
        Err(error) => {
            crate::diagnostics::log_error("Open sample sheet", &error);
            iced::Task::none()
        }
    };
    app.refresh_panel_ctx();
    iced::Task::batch([project_task, sheet_task])
}

fn report_sample_failure(app: &mut Signex, error: &anyhow::Error) {
    crate::diagnostics::log_error("Open sample project", error);
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::open(
        crate::app::state::verbatim(format!("{error:#}")),
    ));
}

fn handle_active_document_save_requested(app: &mut Signex) -> iced::Task<Message> {
    match app.save_active_document() {
        Ok(task) => task,
        Err(error) => {
            app.report_save_failure("Failed to save active document", &error);
            iced::Task::none()
        }
    }
}

fn handle_active_document_save_as_requested(
    app: &mut Signex,
    from_path: PathBuf,
    to_path: PathBuf,
) -> iced::Task<Message> {
    // An undocked window's Save As finishes while the main window shows
    // another document; write the window's own (#1794).
    let save_as = |app: &mut Signex| match app.save_active_document_as(&from_path, to_path.clone())
    {
        Ok(task) => task,
        Err(error) => {
            app.report_save_failure("Failed to save active document as", &error);
            iced::Task::none()
        }
    };
    match app.undocked_schematic_window(&from_path) {
        Some(window) => app.run_in_window_document(window, save_as),
        None => save_as(app),
    }
}

fn open_document_path(app: &mut Signex, path: PathBuf) -> Result<iced::Task<Message>> {
    app.refuse_while_project_moves(&path, "open")?;
    let ext = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("");
    // `PUSHPULL.SNXSCH` is a sheet: extensions match in any case (#1832).
    let task = match ext.to_ascii_lowercase().as_str() {
        // Returns the project's cold `.snxlib` mount preparations
        // (#99 part 2c) — must be propagated, not dropped. Dropping
        // it leaves every library recorded as pending and never
        // spawned, so the project opens with no libraries mounted and
        // nothing logs a failure.
        "standard_pro" | "snxprj" => app.open_project_file(path)?,
        "standard_sch" | "snxsch" => app.open_schematic_file(path)?,
        "standard_pcb" | "snxpcb" => app.open_pcb_file(path)?,
        "snxsym" | "snxfpt" => match app.gate_open(path) {
            OpenGate::Proceed { path, probe } => {
                iced::Task::batch([probe, app.handle_open_primitive(path)])
            }
            OpenGate::Deferred(probe) => probe,
        },
        // `.snxlib/` is a directory package — open it as a Library
        // Browser tab in the main canvas area. The handler mounts
        // the library if not already mounted and pushes the tab
        // (or activates it if a tab for the same library is
        // already open).
        "snxlib" => app.handle_open_library_browser(path),
        // A block diagram opens in its own tab (mockup row 171).
        "snxblk" => app.open_block_diagram_file(path),
        // A BOM Studio snapshot opens read-only (#2793, mockup row 113).
        "snxbom" => app.open_bom_snapshot_file(path),
        _ => anyhow::bail!("unsupported file type: .{ext}"),
    };

    Ok(task)
}

fn open_project_file(app: &mut Signex, path: PathBuf) -> Result<iced::Task<Message>> {
    app.refuse_start_while_path_op(&path, "opened")?;
    let (_, mount_task) = app.load_or_activate_project(&path)?;
    // Success path only: `?` above returns before a project that
    // failed to load can be recorded.
    let recent_task = app.record_recent_project(&path);
    app.refresh_panel_ctx();
    Ok(iced::Task::batch([mount_task, recent_task]))
}

fn load_or_activate_project(
    app: &mut Signex,
    project_path: &std::path::Path,
) -> Result<(crate::app::state::ProjectId, iced::Task<Message>)> {
    // Reopening a project whose `.snxprj` is being moved or patched would
    // mount the new library path under a rename that may still roll back.
    app.refuse_start_while_path_op(project_path, "opened")?;
    if let Some(existing) = app
        .document_state
        .projects
        .iter()
        .find(|p| p.path == project_path)
    {
        let id = existing.id;
        app.document_state.active_project = Some(id);
        return Ok((id, iced::Task::none()));
    }
    // The same project reached through a symlinked folder or file is one
    // project (#1827). A few `stat`s, beside the synchronous parse below.
    if let Some(id) = app.loaded_project_aliasing(project_path) {
        crate::diagnostics::log_info(format!(
            "[open] {} is the same project as one already open; showing that one",
            super::save::file_label(project_path)
        ));
        app.document_state.active_project = Some(id);
        return Ok((id, iced::Task::none()));
    }
    // A write of this file is still running (its project may have been
    // closed since): parsing now would load the old bytes as clean.
    if app.document_state.document_saves.is_saving(project_path) {
        anyhow::bail!(
            "A save to that project file is still running, so it was not opened; \
                 try again once it finishes: {}",
            super::save::file_label(project_path)
        );
    }
    // A headless `signex-cli` run is editing it with no window: opening
    // it here would be a second editor of one file (#1924). The claim is
    // the shared lock a window holds while the project is open.
    if let Err((pid, entry)) = app.claim_project(project_path) {
        // A run that has the lock and has not written its entry yet has no
        // process to name, and no entry to remove.
        let Some(pid) = pid else {
            anyhow::bail!(
                "{} is being edited by another signex-cli run, so it was not opened. \
                     Open it again when that run has ended.",
                super::save::file_label(project_path)
            );
        };
        anyhow::bail!(
            "{} is being edited by a headless signex-cli run (process {pid}), so it was \
                 not opened. Open it again when that run has ended; if none is running, \
                 remove {entry}",
            super::save::file_label(project_path)
        );
    }
    let mut data = signex_types::project::parse_project(project_path)
        .with_context(|| format!("parse project {}", project_path.display()))?;
    // Later saves and rewrites of the file compare with what was read.
    if let Some(read) = data.source_hash() {
        app.record_disk_baseline(project_path, crate::persist::ContentHash::from_raw(read));
    }
    if let Some(token) = &data.unknown.newer_minor_source {
        crate::diagnostics::log_warning(format!(
            "{} was written by a newer Signex ({token}); it is read-only in this build -- saving is refused",
            project_path.display()
        ));
    }
    // A parameter named `pi` (#2684) and a setting this build cannot read
    // (#4210) keep their values and are said once.
    crate::app::project_open_notes::report(project_path, &data, &app.ui_state.i18n);
    // A project an older build wrote has no id yet: it gets one now and
    // the next save writes it (#2172). Not an edit, so not dirty.
    data.document_id
        .get_or_insert_with(signex_types::document_id::DocumentId::new);
    let id = app.document_state.mint_project_id();
    // Auto-mount every library referenced by `Project::libraries`
    // so the project tree picks them up before the panel rebuild
    // fires. Errors are logged inside `auto_mount_project_libraries`
    // and never bubble: a missing library shouldn't block the
    // project from loading.
    let outcome = crate::library::commands::auto_mount_project_libraries(&mut app.library, &data);
    if outcome.refreshed > 0 || !outcome.pending.is_empty() {
        tracing::info!(
            target: "signex::library",
            project = %project_path.display(),
            refreshed = outcome.refreshed,
            pending = outcome.pending.len(),
            "auto-mounted project libraries"
        );
    }
    // Fan the cold mounts out — one `spawn_blocking` per `.snxlib`,
    // all in flight at once. The work is CPU-parse-bound (~40 MB/s on
    // hardware that does GB/s), so six libraries are embarrassingly
    // parallel. `request_mount` already recorded each path as pending
    // inside `auto_mount_project_libraries`, so no path spawns twice.
    let mount_tasks = crate::library::mount::spawn_pending_mounts(outcome.pending);
    // Probe the project's volume once, off-thread (#694); `update` only
    // stores the answer on the project.
    let case_probe = crate::app::state::project_case::spawn_case_probe(
        id,
        project_path.parent().unwrap_or(project_path).to_path_buf(),
    );
    // Bind its folder as a store root, off-thread, before any scoped access.
    let root_bind = app.bind_project_root(id, project_path.parent().unwrap_or(project_path));
    let mount_task = iced::Task::batch([mount_tasks, case_probe, root_bind]);
    app.document_state
        .projects
        .push(super::super::super::state::LoadedProject {
            id,
            path: project_path.to_path_buf(),
            data,
            pending_libraries: std::collections::HashMap::new(),
            case_fold: crate::app::state::scope::CaseFold::host_default(),
            case_probed: false,
            case_decided: false,
        });
    app.document_state.active_project = Some(id);
    // An earlier run's recovery copy of this project (#2141): hold
    // autosave back and let `update` start the check, as for a sheet.
    app.document_state.autosave.begin_check(project_path);
    app.document_state
        .recovery_check_due
        .push(project_path.to_path_buf());
    // A project that recorded a rule profile learns, off the update loop,
    // whether the local copy of that profile has changed since (#1608).
    let drift = app.check_profile_drift_task_for(id);
    // Every sheet and the board the project names is listed with its id
    // without a tab: the ids are read from the file heads (#2172).
    let headers = app.read_missing_document_headers(id);
    app.reconcile_document_ids();
    // The project's own fonts load off the UI thread so its texts draw
    // in them (#3358).
    let fonts = app.load_project_fonts_task(id);
    Ok((id, iced::Task::batch([mount_task, drift, headers, fonts])))
}

fn path_is_owned_by_open_document(app: &Signex, path: &std::path::Path) -> bool {
    app.document_state.tabs.iter().any(|tab| tab.path == path)
        || app.document_state.holds_pcb(path)
        || (app.document_state.engines.contains_key(path)
            && app.document_state.is_document_dirty(path))
}

fn attach_parked_tab_for_superseded_open(app: &mut Signex, path: &std::path::Path, title: String) {
    if app.document_state.tabs.iter().any(|tab| tab.path == path) {
        return;
    }
    if app.attach_parked_pcb_tab(path.to_path_buf(), title.clone()) {
        return;
    }
    if app.document_state.engines.contains_key(path) {
        app.attach_parked_schematic_tab(path.to_path_buf(), title);
    }
}

fn is_open_result_superseded<T, E>(
    app: &Signex,
    path: &std::path::Path,
    result: &Result<T, E>,
) -> bool {
    if !app.path_is_owned_by_open_document(path) {
        return false;
    }
    let what = match result {
        Ok(_) => "result",
        Err(_) => "failure (its error was dropped too)",
    };
    crate::diagnostics::log_warning(format!(
        "[open] A document already owns that path, so the open {what} was dropped: {}",
        super::save::file_label(path)
    ));
    true
}

fn activate_or_skip_duplicate_open(app: &mut Signex, path: &std::path::Path) -> bool {
    if app.activate_tab_for_path(path) {
        return true;
    }
    // A save is still writing `path`: a read now would return the old
    // bytes as a clean tab. The write lands as the re-keyed tab.
    if app.document_state.document_saves.is_saving(path) {
        crate::diagnostics::log_warning(format!(
            "[open] A save to that file (or a case variant of its name) is still running, \
                 so it was not opened; try again once it finishes: {}",
            super::save::file_label(path)
        ));
        return true;
    }
    if !app.document_state.pending_opens.contains(path) {
        return false;
    }
    // This open meets one started behind the person's tab: they asked
    // for the board, so it comes to the front when the read lands (#3044).
    app.document_state.bring_pending_open_forward(path);
    true
}

fn companion_project_is_busy(app: &Signex, companion: &std::path::Path) -> bool {
    match app.refuse_start_while_path_op(companion, "opened") {
        Ok(()) => false,
        Err(refusal) => {
            crate::diagnostics::log_warning(format!(
                "{refusal} The sheet opens without its project."
            ));
            true
        }
    }
}

fn activate_tab_for_path(app: &mut Signex, path: &std::path::Path) -> bool {
    let Some(idx) = app.document_state.tabs.iter().position(|t| t.path == path) else {
        return false;
    };
    if idx != app.document_state.active_tab {
        app.park_active_schematic_session();
        app.document_state.active_tab = idx;
        app.sync_active_tab();
    }
    true
}

fn open_schematic_file(app: &mut Signex, path: PathBuf) -> Result<iced::Task<Message>> {
    let (path, probe) = match app.gate_open(path) {
        OpenGate::Proceed { path, probe } => (path, probe),
        OpenGate::Deferred(probe) => return Ok(probe),
    };
    let task = app.open_schematic_resolved(path)?;
    Ok(iced::Task::batch([probe, task]))
}

fn open_schematic_resolved(app: &mut Signex, path: PathBuf) -> Result<iced::Task<Message>> {
    app.refuse_start_while_path_op(&path, "opened")?;
    if app.activate_or_skip_duplicate_open(&path) {
        return Ok(iced::Task::none());
    }

    // Try to load the companion project so the schematic tab gets
    // a `project_id` via `project_for_path`. Best-effort: a missing
    // or unparseable `.snxprj` doesn't block opening the loose
    // schematic.
    let mut companion_mounts = iced::Task::none();
    if let Some(dir) = path.parent() {
        let stem = path
            .file_stem()
            .and_then(|segment| segment.to_str())
            .unwrap_or("");
        let companion = dir.join(format!("{stem}.snxprj"));
        if companion.exists() && !app.companion_project_is_busy(&companion) {
            match app.load_or_activate_project(&companion) {
                // The companion project's cold `.snxlib` mounts
                // prepare off-thread (#99 part 2c); its task is
                // batched with this document's own read below so
                // neither waits on the other.
                Ok((_, mount_task)) => companion_mounts = mount_task,
                Err(error) => {
                    crate::diagnostics::log_error("Failed to load companion project", &error);
                }
            }
        }
    }
    let title = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "Schematic".to_string());
    // Parked-engine restore — the same rule as the project-tree
    // open path. Reparsing from disk would discard
    // edits the user made before closing the tab.
    if app.document_state.engines.contains_key(&path) && app.document_state.is_document_dirty(&path)
    {
        app.attach_parked_schematic_tab(path, title);
        return Ok(iced::Task::none());
    }
    // Read + parse off the UI thread — `update()` must never block
    // on disk IO (MVU rule 3). Mirrors `refresh_history_panel`'s
    // `Task::perform` + `spawn_blocking` pattern: the completion
    // message (`FileMsg::SchematicOpenFinished`) carries the
    // original path/title so the dispatch handler opens the tab
    // exactly as this function used to do inline.
    //
    // Mark the path in flight right before spawning — cleared in
    // both arms of `FileMsg::SchematicOpenFinished` (#478 review).
    app.document_state.pending_opens.insert(path.clone());
    let read_path = path.clone();
    // Batched, not sequenced: the companion project's library mounts
    // and this schematic's own read are independent, so neither waits
    // on the other (#99 part 2c).
    Ok(iced::Task::batch([
        companion_mounts,
        iced::Task::perform(
            async move {
                // ast-grep-ignore: no-raw-blocking-spawn (read_and_parse_schematic does file IO itself; census edit rule)
                tokio::task::spawn_blocking(move || read_and_parse_schematic(&read_path))
                    .await
                    .unwrap_or_else(|e| Err(format!("spawn_blocking: {e}")))
            },
            move |read| {
                let (result, disk) = match read {
                    Ok((sheet, disk)) => (Ok(Box::new(sheet)), Some(disk)),
                    Err(error) => (Err(error), None),
                };
                Message::File(FileMsg::SchematicOpenFinished {
                    path,
                    title,
                    result,
                    disk,
                })
            },
        ),
    ]))
}

fn open_pcb_file(app: &mut Signex, path: PathBuf) -> Result<iced::Task<Message>> {
    let (path, probe) = match app.gate_open(path) {
        OpenGate::Proceed { path, probe } => (path, probe),
        OpenGate::Deferred(probe) => return Ok(probe),
    };
    let task = app.open_pcb_resolved(path)?;
    Ok(iced::Task::batch([probe, task]))
}

fn open_pcb_resolved(app: &mut Signex, path: PathBuf) -> Result<iced::Task<Message>> {
    app.refuse_start_while_path_op(&path, "opened")?;
    if app.activate_or_skip_duplicate_open(&path) {
        return Ok(iced::Task::none());
    }

    // Same companion-project resolution as `open_schematic_file` so
    // the PCB tab can resolve `project_id` for project-scoped
    // handlers.
    let mut companion_mounts = iced::Task::none();
    if let Some(dir) = path.parent() {
        let stem = path
            .file_stem()
            .and_then(|segment| segment.to_str())
            .unwrap_or("");
        let companion = dir.join(format!("{stem}.snxprj"));
        if companion.exists() && !app.companion_project_is_busy(&companion) {
            match app.load_or_activate_project(&companion) {
                // The companion project's cold `.snxlib` mounts
                // prepare off-thread (#99 part 2c); its task is
                // batched with this document's own read below so
                // neither waits on the other.
                Ok((_, mount_task)) => companion_mounts = mount_task,
                Err(error) => {
                    crate::diagnostics::log_error("Failed to load companion project", &error);
                }
            }
        }
    }
    let title = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "PCB".to_string());
    // A board parked when its dirty tab closed holds the unsaved edits;
    // reading the file would discard them (#2149).
    if app.attach_parked_pcb_tab(path.clone(), title.clone()) {
        return Ok(iced::Task::none());
    }
    // Read + parse off the UI thread — same reasoning as
    // `open_schematic_file` above. Mark the path in flight right
    // before spawning — cleared in both arms of
    // `FileMsg::PcbOpenFinished` (#478 review).
    app.document_state.pending_opens.insert(path.clone());
    let read_path = path.clone();
    // Batched, not sequenced — same reasoning as
    // `open_schematic_file` above (#99 part 2c).
    Ok(iced::Task::batch([
        companion_mounts,
        iced::Task::perform(
            async move {
                // ast-grep-ignore: no-raw-blocking-spawn (read_and_parse_pcb does file IO itself; census edit rule)
                tokio::task::spawn_blocking(move || read_and_parse_pcb(&read_path))
                    .await
                    .unwrap_or_else(|e| Err(format!("spawn_blocking: {e}")))
            },
            move |result| {
                let (result, disk) = match result {
                    Ok((board, disk)) => (Ok(Box::new(board)), Some(disk)),
                    Err(message) => (Err(message), None),
                };
                Message::File(FileMsg::PcbOpenFinished {
                    path,
                    title,
                    result,
                    disk,
                })
            },
        ),
    ]))
}

/// Read + parse a `.snxsch` off the UI thread (the `spawn_blocking` body
/// for `open_schematic_file`). Stringifies the full `anyhow` context
/// chain so the error survives the `Task::perform` boundary (`Message`
/// is `Clone`; `anyhow::Error` is not) — same shape as `HistoryLoaded`'s
/// `Result<_, String>`.
fn read_and_parse_schematic(
    path: &std::path::Path,
) -> Result<
    (
        signex_types::schematic::SchematicSheet,
        crate::persist::DiskRead,
    ),
    String,
> {
    std::fs::read_to_string(path)
        .with_context(|| format!("read schematic {}", path.display()))
        .and_then(|text| {
            let disk = crate::persist::DiskRead::of(path, &text);
            // A 1.6 sheet's bodies are in its project file (#2212).
            crate::app::project_bodies::parse_sheet(&text, path)
                .with_context(|| format!("parse schematic {}", path.display()))
                .map(|schematic| (schematic.sheet, disk))
        })
        .map_err(|err| format!("{err:#}"))
}

/// Read + parse a `.snxpcb` off the UI thread — see
/// `read_and_parse_schematic`.
fn read_and_parse_pcb(
    path: &std::path::Path,
) -> Result<(signex_types::pcb::PcbBoard, crate::persist::DiskRead), String> {
    std::fs::read_to_string(path)
        .with_context(|| format!("read pcb {}", path.display()))
        .and_then(|text| {
            let disk = crate::persist::DiskRead::of(path, &text);
            signex_types::format::SnxPcb::parse(&text)
                .with_context(|| format!("parse pcb {}", path.display()))
                .map(|pcb| (pcb.board, disk))
        })
        .map_err(|err| format!("{err:#}"))
}

#[cfg(test)]
mod tests {
    use crate::app::Signex;

    #[test]
    fn loading_a_project_starts_its_volume_probe_exactly_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let project = dir.path().join("P.snxprj");
        std::fs::write(&project, b"").expect("write project");
        let (mut app, _task) = Signex::new();

        let (_id, first) = app.load_or_activate_project(&project).expect("load");
        let (_id, again) = app.load_or_activate_project(&project).expect("reactivate");

        assert_eq!(first.units(), 1, "the probe is the only task: no libraries");
        assert_eq!(
            again.units(),
            0,
            "an already loaded project is not probed again"
        );
    }

    /// Write a project whose rules record a profile (or none).
    fn project_recording_profile(
        dir: &std::path::Path,
        profile: Option<&str>,
    ) -> std::path::PathBuf {
        let path = dir.join("P.snxprj");
        std::fs::write(&path, b"").expect("marker");
        let mut data = signex_types::project::parse_project(&path).expect("parse");
        if let Some(name) = profile {
            let rules = signex_types::project::ProjectRules {
                profile: Some(signex_types::project::RuleProfileRef {
                    name: name.into(),
                    source: "user".into(),
                    sha256: "recorded".into(),
                    ..Default::default()
                }),
                ..Default::default()
            };
            data.rules = Some(rules);
        }
        signex_types::project::write_project(&path, &data).expect("write");
        path
    }

    #[test]
    fn opening_a_project_that_recorded_a_profile_starts_the_drift_check_once() {
        let dir = tempfile::tempdir().expect("tempdir");
        let project = project_recording_profile(dir.path(), Some("Company"));
        let (mut app, _task) = Signex::new();

        let (_id, first) = app.load_or_activate_project(&project).expect("load");
        assert_eq!(
            first.units(),
            2,
            "the volume probe plus the off-thread drift check"
        );
        let (_id, again) = app.load_or_activate_project(&project).expect("reactivate");
        assert_eq!(again.units(), 0, "re-activating checks nothing again");
    }

    #[test]
    fn opening_a_project_without_a_recorded_profile_checks_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let project = project_recording_profile(dir.path(), None);
        let (mut app, _task) = Signex::new();
        let (_id, task) = app.load_or_activate_project(&project).expect("load");
        assert_eq!(task.units(), 1, "only the volume probe");
    }

    #[test]
    fn a_project_already_told_about_drift_is_not_checked_again() {
        let dir = tempfile::tempdir().expect("tempdir");
        let project = project_recording_profile(dir.path(), Some("Company"));
        let (mut app, _task) = Signex::new();
        let (id, _) = app.load_or_activate_project(&project).expect("load");
        app.document_state.profile_drift_noted.insert(id);
        assert_eq!(app.check_profile_drift_task().units(), 0);
    }
}

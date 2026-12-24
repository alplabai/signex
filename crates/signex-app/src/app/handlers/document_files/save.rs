//! Document/project save handlers. Split from `handlers/document_files.rs`.

use std::path::PathBuf;

use anyhow::{Context, Result};

use super::super::super::*;
use crate::app::document::DocumentKey;

/// Messages trims an entry to this many bytes.
const MESSAGES_ENTRY_BYTES: usize = 160;

/// The advice leads each per-object line so a long object description is
/// the part that gets cut, never the instruction.
const OFFENDER_LINE_PREFIX: &str = "Save blocked, delete column past limit: ";

/// How a file is named in a Messages line: the bare file name, since the
/// panel keeps ~157 bytes and a full path alone can use them up.
pub(super) use crate::app::state::sheet_refs::file_label;

/// The Save Failed sentence for a write of `path` that failed: "<file> could
/// not be written." (mockup row 11).
pub(super) fn write_failed_sentence(path: &std::path::Path) -> signex_i18n::Translatable {
    signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_SAVE_FAILED_FILE)
        .arg("file", file_label(path))
}

/// The Messages line of a symbol / footprint Save As whose `picked` name is
/// another spelling of the editor's own `file`, which was saved instead
/// (#3320). Names alone when they differ, else the full paths, so a folder
/// spelled another way still shows.
pub(super) fn spelling_merged_line(picked: &std::path::Path, file: &std::path::Path) -> String {
    let (picked, file) = match (file_label(picked), file_label(file)) {
        (picked_name, file_name) if picked_name != file_name => (picked_name, file_name),
        _ => (picked.display().to_string(), file.display().to_string()),
    };
    signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_SAVE_AS_SPELLING_MERGED)
        .arg("picked", picked)
        .arg("file", file)
        .render(&signex_i18n::I18n::en_us())
}

/// Save As appended the extension to a typed name and that file exists: the
/// person was never asked about overwriting it, so nothing is written.
pub(super) fn log_appended_extension_refused(resolved: &std::path::Path) {
    crate::diagnostics::log_warning(format!(
        "[save-as] {} already exists and was not overwritten; \
         pick the full file name including the extension to replace it",
        resolved.display()
    ));
}

/// Save As appended the extension to a typed name and saves under `resolved`.
pub(super) fn log_extension_appended(resolved: &std::path::Path) {
    crate::diagnostics::log_info(format!(
        "[save-as] No file extension given; saving as {}",
        resolved.display()
    ));
}

/// A save refused for too many foreign TSV columns gets one Messages
/// line per object that carries a column past the cap, since a single
/// entry is trimmed to 160 bytes and would lose the names.
pub(crate) fn log_foreign_column_offenders(error: &anyhow::Error) {
    use signex_types::format::FormatError;
    let Some(FormatError::TsvTooManyForeignColumns {
        objects,
        more_objects,
        ..
    }) = error.chain().find_map(|cause| {
        if let Some(format_error) = cause.downcast_ref::<FormatError>() {
            return Some(format_error);
        }
        cause
            .downcast_ref::<std::io::Error>()?
            .get_ref()?
            .downcast_ref::<FormatError>()
    })
    else {
        return;
    };
    let room = MESSAGES_ENTRY_BYTES - OFFENDER_LINE_PREFIX.len();
    for object in objects {
        crate::diagnostics::log_warning(format!(
            "{OFFENDER_LINE_PREFIX}{}",
            crate::text_trunc::prefix_within_bytes(object, room)
        ));
    }
    if *more_objects > 0 {
        crate::diagnostics::log_warning(format!(
            "Save blocked: {more_objects} more objects carry a column past the limit"
        ));
    }
}

impl Signex {
    /// Ctrl+S: the active tab's document is named once as a [`DocumentKey`]
    /// and saved by its kind (ADR-0001 A2). The active project's `.snxprj`
    /// is saved beside every kind but a Project tab.
    pub(crate) fn save_active_document(&mut self) -> Result<iced::Task<Message>> {
        save_active_document(self)
    }

    /// Ctrl+S on a standalone `.snxsym` / `.snxfpt` tab: persist the JSON
    /// through `save_primitive_tab_at`, or, when the file does not exist
    /// yet (the tab was minted in memory by `Add New`), open a dialog for
    /// where the primitive lands, including a global library directory
    /// outside the active project. Its result dispatches
    /// `FileMsg::SavePrimitiveAs`, which re-keys the editor and tab and
    /// writes the file.
    fn save_primitive_document(&mut self, path: PathBuf) -> iced::Task<Message> {
        save_primitive_document(self, path)
    }

    /// Ctrl+S on a sheet, a PCB or any tab with no file of its own: write
    /// the active sheet and the PCB `key` names, then the dirty project.
    fn save_sheet_pcb_and_project(
        &mut self,
        key: Option<DocumentKey>,
    ) -> Result<iced::Task<Message>> {
        save_sheet_pcb_and_project(self, key)
    }

    /// Save the active project's `.snxprj` when it is dirty, off the UI
    /// thread. No-op if no project is active or the file isn't dirty.
    ///
    /// Pending libraries (registered via the New Library flow) are created
    /// by the same worker job, before the file that lists them
    /// (`begin_project_save`). A failure is reported and the project stays
    /// dirty so the user can fix the cause and save again; it never blocks
    /// the document save this runs beside.
    fn save_active_project_if_dirty(&mut self) -> iced::Task<Message> {
        save_active_project_if_dirty(self)
    }

    /// The project whose `pcb_file` is the board at `path`.
    fn project_naming_board(&self, path: &std::path::Path) -> Option<crate::app::state::ProjectId> {
        project_naming_board(self, path)
    }

    /// Save project `project_id`'s `.snxprj` when it is dirty; a failure is
    /// reported, never blocking the document save beside it.
    fn save_project_if_dirty(
        &mut self,
        project_id: crate::app::state::ProjectId,
    ) -> iced::Task<Message> {
        save_project_if_dirty(self, project_id)
    }

    /// A save failed: log it and raise the Save Failed card. A log line
    /// alone is invisible, and the dirty marker stays set, so the user
    /// would believe Ctrl+S worked (#110).
    pub(crate) fn report_save_failure(&mut self, context: &str, error: &anyhow::Error) {
        report_save_failure(self, context, error)
    }

    /// The write of `path` failed: [`Self::report_save_failure`], with the
    /// card's sentence naming the file (mockup row 11). The path and the OS
    /// error stay in its system block; `context` stays the log label.
    pub(crate) fn report_write_failure(
        &mut self,
        path: &std::path::Path,
        context: &str,
        error: &anyhow::Error,
    ) {
        report_write_failure(self, path, context, error)
    }

    /// Start the off-thread save of the loaded project whose `.snxprj` sits
    /// at `path`. Path-keyed for the Save-All-on-close/exit dispatcher, which
    /// iterates dirty paths and cannot assume the dirty `.snxprj` belongs to
    /// the *active* project. Errs when no loaded project owns `path` or the
    /// save cannot start; the write's own failure is reported by its
    /// completion and leaves the file dirty, which the Save All settle step
    /// reads.
    pub(crate) fn save_project_at_path(
        &mut self,
        path: &std::path::Path,
    ) -> Result<iced::Task<Message>> {
        save_project_at_path(self, path)
    }

    /// Start the write of the document at `path`, by the kind that holds it
    /// (a sheet, a symbol or footprint draft, a diagram, a project file), without
    /// asking which tab is active (#2172). Like Save All's per-file write,
    /// but a sheet also keeps the case-variant guard of Ctrl+S, and is saved
    /// as the subject of the command running now (the window's person, or
    /// the agent of the socket or a headless run).
    pub(crate) fn begin_document_path_save(
        &mut self,
        path: &std::path::Path,
    ) -> Result<iced::Task<Message>> {
        begin_document_path_save(self, path)
    }

    /// Schematic Save As. `from_path` is the tab the dialog was opened
    /// for; the dialog is not modal, so refuse when the active tab is no
    /// longer that schematic instead of writing another document to
    /// `path`. Symbol / footprint tabs go through `handle_save_primitive_as`.
    pub(crate) fn save_active_document_as(
        &mut self,
        from_path: &std::path::Path,
        path: PathBuf,
    ) -> Result<iced::Task<Message>> {
        save_active_document_as(self, from_path, path)
    }

    /// [`Self::save_active_document_as`] without taking the person's
    /// title-block drafts into the sheet first: an agent's Save As writes the
    /// document as it is (#2172).
    pub(crate) fn save_sheet_as(
        &mut self,
        from_path: &std::path::Path,
        path: PathBuf,
    ) -> Result<iced::Task<Message>> {
        save_sheet_as(self, from_path, path)
    }

    /// Whether `path` is hosted by another open tab or parked engine, or
    /// its open is still in flight: re-keying onto it would replace that
    /// engine and discard its unsaved edits, or let the late open result
    /// replace the re-keyed engine (#1089).
    pub(super) fn save_as_target_is_other_open_document(&self, path: &std::path::Path) -> bool {
        save_as_target_is_other_open_document(self, path)
    }

    /// Resolve `Message::File(FileMsg::SavePrimitiveAs { from_path, to_path })` —
    /// re-key the editor and tab from the in-memory `from_path` to
    /// the user-chosen `to_path`, then write the file via
    /// `save_primitive_tab_at`. Same machinery the in-memory editor
    /// already uses for atomic writes; just runs it under the new
    /// path the user picked. A target that is the editor's own file runs
    /// Ctrl+S instead.
    pub(crate) fn handle_save_primitive_as(
        &mut self,
        from_path: &std::path::Path,
        picked_path: &std::path::Path,
    ) -> Result<iced::Task<Message>> {
        handle_save_primitive_as(self, from_path, picked_path)
    }

    /// Move the symbol / footprint editor, its tab(s), the dirty marker and
    /// any undocked window showing it from `from` to `to`. `title` overrides the tab title (used
    /// by the rollback); `None` derives it from `to`'s file stem.
    /// Returns the title the first moved tab had before the move.
    ///
    /// Refuses, moving nothing, when `to` already hosts another editor or
    /// tab: overwriting it would drop that editor's edits and leave two
    /// tabs on one file.
    pub(crate) fn retarget_primitive(
        &mut self,
        from: &std::path::Path,
        to: &std::path::Path,
        title: Option<String>,
    ) -> Result<Option<String>> {
        retarget_primitive(self, from, to, title)
    }

    /// Walk `path`'s ancestors looking for a `.snxlib` directory and,
    /// if found, make sure the active project has a `LibraryEntry`
    /// pointing at it. Mounts the library on the `LibrarySet` if it's
    /// not mounted yet. Logs and skips when there's no `.snxlib`
    /// ancestor (loose-file save outside the library system) or when
    /// no project is active to attach to.
    pub(crate) fn attach_library_for_path(&mut self, path: &std::path::Path) {
        let lib_dir = path.ancestors().find(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("snxlib"))
                .unwrap_or(false)
        });
        let Some(lib_dir) = lib_dir else {
            crate::diagnostics::log_warning(format!(
                "[save-as] {} is outside any `.snxlib/` — not attached to a library",
                path.display()
            ));
            return;
        };

        // Mount through `state.open_library` (idempotent — re-opening a
        // mounted library is a no-op). Bail on failure: an invalid
        // library directory shouldn't poison the project's library list.
        if self.library.library_at(lib_dir).is_none()
            && let Err(e) = crate::library::commands::open_library_with_drafts(
                &mut self.library,
                lib_dir.to_path_buf(),
                &mut self.document_state.row_drafts,
            )
        {
            crate::diagnostics::log_warning(format!(
                "[save-as] could not open library {} ({e}) — project left untouched",
                lib_dir.display()
            ));
            return;
        }
        let library_id = self.library.library_at(lib_dir).map(|l| l.library_id);

        // Pick the project to attach to. Prefer the active project (so
        // the user's current focus is what gets the new entry); fall
        // back to the project that already contains `path` (rare —
        // would only happen if the user opened a primitive without an
        // active project, which the rest of the flow doesn't really
        // support). Skip silently when there's no project at all.
        let project_idx = match self.document_state.active_project {
            Some(active_id) => self
                .document_state
                .projects
                .iter()
                .position(|p| p.id == active_id),
            None => None,
        };
        let Some(project_idx) = project_idx else {
            crate::diagnostics::log_warning(format!(
                "[save-as] no active project to attach library {} to",
                lib_dir.display()
            ));
            return;
        };

        let loaded = &self.document_state.projects[project_idx];
        let project_dir = std::path::PathBuf::from(&loaded.data.dir);
        let fold = loaded.case_fold;

        // Already in the project? Match by library_id when we have one
        // (handles renames); otherwise compare resolved paths.
        use crate::app::state::library_entry::library_entry_location;
        use crate::app::state::scope::path_key_with;
        let wanted = path_key_with(lib_dir, fold);
        let already_attached = loaded.data.libraries.iter().any(|entry| {
            if let (Some(eid), Some(lid)) = (entry.library_id, library_id) {
                eid == lid
            } else {
                path_key_with(&loaded.data.resolve_library_path(entry), fold) == wanted
            }
        });
        if already_attached {
            self.refresh_panel_ctx();
            return;
        }
        // A held project file is not given the entry (#3076).
        let project_id = loaded.id;
        if self
            .refuse_if_project_leased(project_id, crate::extension::EditKind::Edit)
            .is_some()
        {
            crate::diagnostics::log_warning(format!(
                "[save-as] library {} not attached: the project file is held",
                lib_dir.display()
            ));
            return;
        }
        let loaded = &mut self.document_state.projects[project_idx];

        // Project-local when the library lives inside the project dir,
        // Shared otherwise. Project-local stores the path relative to
        // the project so a project move doesn't break the binding.
        let (stored_path, kind) = library_entry_location(&project_dir, lib_dir, fold);

        loaded
            .data
            .libraries
            .push(signex_types::project::LibraryEntry {
                path: stored_path,
                kind,
                library_id,
                unknown: Default::default(),
            });

        // Mark the `.snxprj` dirty so the project tree's red dot lights
        // up and the project-close prompt asks the user to persist the
        // new binding.
        let project_path = loaded.path.clone();

        let scope = match kind {
            signex_types::project::LibraryEntryKind::Shared => "Shared",
            _ => "project-local",
        };
        crate::diagnostics::log_info(format!(
            "[save-as] Attached library {} to project {} as {scope}",
            lib_dir.display(),
            loaded.path.display()
        ));
        self.document_state.mark_document_dirty(&project_path);

        self.refresh_panel_ctx();
    }
}

fn save_active_document(app: &mut Signex) -> Result<iced::Task<Message>> {
    if let Some(path) = app.document_state.active_path.clone() {
        app.commit_title_block_drafts_where(|sheet| sheet == path);
        // Part fields that do not evaluate are named in Messages (#1986).
        app.report_part_field_issues(&path);
    }
    // A board in sketch mode takes its sketch before it is written; a
    // refused bake holds the save (#2234).
    if let Some(shown) = app.active_tab_path()
        && !app.settle_board_sketch_of(Some(shown.as_path()))
    {
        return Ok(iced::Task::none());
    }
    // An Export Job writes its draft (`app/output_job/document`).
    if let Some(tab) = app.document_state.tabs.get(app.document_state.active_tab)
        && tab.kind.is_output_job()
    {
        let job = tab.path.clone();
        return Ok(app.write_output_job_draft(&job, None));
    }
    // A design report tab writes the held report (#2978).
    if let Some(project_id) = app.design_report_tab_in_window(true) {
        let save = crate::app::notebook_generate::ReportTabMsg::SavePressed { project_id };
        return Ok(iced::Task::done(save.into()));
    }
    let key = match app.document_state.tabs.get(app.document_state.active_tab) {
        Some(tab) => {
            // Refused before any branch below could ask for a Save As
            // dialog for a path that is only missing because it is being
            // renamed.
            app.refuse_save_while_path_op(&tab.path)?;
            app.refuse_save_while_restoring(&tab.path)?;
            DocumentKey::of(tab)
        }
        None => None,
    };
    if let Some(path) = app.block_diagram_tab_in_window(true) {
        return app
            .begin_block_diagram_save(&path)
            .map_err(|refusal| anyhow::anyhow!(refusal.english()));
    }
    match key {
        // A Project tab writes its `.snxprj` off the UI thread.
        Some(DocumentKey::Project(project_id)) => app.begin_project_save(project_id),
        Some(DocumentKey::Symbol(path) | DocumentKey::Footprint(path)) => {
            Ok(app.save_primitive_document(path))
        }
        Some(DocumentKey::BlockDiagram(path)) => app
            .begin_block_diagram_save(&path)
            .map_err(|refusal| anyhow::anyhow!(refusal.english())),
        key => app.save_sheet_pcb_and_project(key),
    }
}

fn save_primitive_document(app: &mut Signex, path: PathBuf) -> iced::Task<Message> {
    if !path.exists() {
        return super::spawn_save_as_for_primitive(
            app.ui_state.io.picker.clone(),
            &app.ui_state.i18n,
            path,
        );
    }
    // The write runs off the UI thread; the completion logs it, clears
    // the dirty marker and queues the git commit.
    // The person's Save: the one write of a file that opened repaired.
    let task = match app.save_primitive_tab_explicitly(&path) {
        Ok(task) => task,
        Err(e) => {
            app.report_save_failure("Save failed", &e);
            iced::Task::none()
        }
    };
    // Adding a primitive to `Project::libraries` marks the `.snxprj`
    // dirty apart from the primitive; saving it here drops the
    // project-root red dot with the primitive's own.
    let project_save = app.save_active_project_if_dirty();
    app.refresh_panel_ctx();
    iced::Task::batch([task, project_save])
}

fn save_sheet_pcb_and_project(
    app: &mut Signex,
    key: Option<DocumentKey>,
) -> Result<iced::Task<Message>> {
    // The write runs off the UI thread; the git auto-commit and the
    // dirty-marker clear follow its completion (`handle_document_saved`).
    let mut saves = Vec::new();
    if let Some(path) = app.document_state.active_path.clone()
        && app.document_state.engines.contains_key(&path)
    {
        // Another spelling of this file held open must not be overwritten
        // by this write (#1447).
        let person = app.window_subject();
        match app.guard_spelling_save(&path, person.clone())? {
            super::dir_case::SaveGuard::Clear => {
                saves.push(app.begin_schematic_save_asked(path, person)?);
            }
            super::dir_case::SaveGuard::Waiting(probe) => saves.push(probe),
        }
    }
    let mut board_project = None;
    if let Some(DocumentKey::Pcb(path)) = key {
        board_project = app.project_naming_board(&path);
        match app.begin_pcb_save(path) {
            Ok(task) => saves.extend(task),
            Err(e) => app.report_save_failure("Failed to save PCB", &e),
        }
    }
    // Best-effort: a failure saving the project file is logged but does
    // not block the document save.
    saves.push(app.save_active_project_if_dirty());
    // A board of another project (a New PCB names it there) saves that
    // project too.
    if let Some(id) = board_project
        && Some(id) != app.document_state.active_project
    {
        saves.push(app.save_project_if_dirty(id));
    }
    // The project tree's red dirty dot reads the panel context, so it
    // must be refreshed to see the cleared dirty mark.
    app.refresh_panel_ctx();
    Ok(iced::Task::batch(saves))
}

fn save_active_project_if_dirty(app: &mut Signex) -> iced::Task<Message> {
    let Some(project_id) = app.document_state.active_project else {
        return iced::Task::none();
    };
    app.save_project_if_dirty(project_id)
}

fn project_naming_board(
    app: &Signex,
    path: &std::path::Path,
) -> Option<crate::app::state::ProjectId> {
    app.document_state
        .projects
        .iter()
        .find(|p| {
            p.data
                .pcb_file
                .as_deref()
                .map(str::trim)
                .is_some_and(|file| !file.is_empty() && p.dir().join(file) == path)
        })
        .map(|p| p.id)
}

fn save_project_if_dirty(
    app: &mut Signex,
    project_id: crate::app::state::ProjectId,
) -> iced::Task<Message> {
    match app.begin_project_save(project_id) {
        Ok(task) => task,
        Err(error) => {
            app.report_save_failure("Failed to save project file", &error);
            iced::Task::none()
        }
    }
}

fn report_save_failure(app: &mut Signex, context: &str, error: &anyhow::Error) {
    crate::diagnostics::log_error(context, error);
    log_foreign_column_offenders(error);
    // The first failure of a save sequence is the one that explains it;
    // a follow-up write (e.g. the project file) must not replace it.
    // With no card up but a File Changed card waiting for its re-check,
    // the card queues instead (#3749).
    if app.document_view.error_notice.is_none() {
        // `context` is the caller's English log label (#2061); the error
        // chain (path line, OS error line) is the card's system block. A
        // read-only project's refusal says so in its own sentence (#2904)
        // and offers Save Project As… (#2908).
        let notice = crate::app::read_only_project::save_failure_notice(
            &app.document_state.projects,
            context,
            error,
        );
        app.document_view.raise_or_queue_notice(notice);
    }
}

fn report_write_failure(
    app: &mut Signex,
    path: &std::path::Path,
    context: &str,
    error: &anyhow::Error,
) {
    let raised_here = app.document_view.error_notice.is_none();
    app.report_save_failure(context, error);
    if !raised_here || crate::app::read_only_project::ReadOnlyProjectSave::find(error).is_some() {
        return;
    }
    if let Some(notice) = app.document_view.error_notice.as_mut() {
        notice.detail = write_failed_sentence(path);
    }
}

fn save_project_at_path(app: &mut Signex, path: &std::path::Path) -> Result<iced::Task<Message>> {
    // The command's own subject: a save keeps its asking subject.
    let asked_by = app.command_subject();
    app.begin_project_save_at(path, asked_by)
}

fn begin_document_path_save(
    app: &mut Signex,
    path: &std::path::Path,
) -> Result<iced::Task<Message>> {
    app.refuse_save_while_path_op(path)?;
    app.refuse_save_while_restoring(path)?;
    if app.document_state.output_jobs.contains_key(path) {
        return Ok(app.write_output_job_draft(path, None));
    }
    match app.document_state.document_key_for_path(path) {
        Some(DocumentKey::Schematic(_)) => {
            // The command's own subject: a save keeps its asking subject.
            let asked_by = app.command_subject();
            match app.guard_spelling_save(path, asked_by.clone())? {
                super::dir_case::SaveGuard::Clear => {
                    app.begin_schematic_save_asked(path.to_path_buf(), asked_by)
                }
                super::dir_case::SaveGuard::Waiting(probe) => Ok(probe),
            }
        }
        Some(DocumentKey::Symbol(_) | DocumentKey::Footprint(_)) => app.save_primitive_tab_at(path),
        Some(DocumentKey::Project(_)) => app.save_project_at_path(path),
        Some(DocumentKey::BlockDiagram(_)) => app
            .begin_block_diagram_save(path)
            .map_err(|refusal| anyhow::anyhow!(refusal.english())),
        Some(DocumentKey::Pcb(_) | DocumentKey::Row(_)) | None => anyhow::bail!(
            "no open editor, engine or project backs this file, so it cannot be saved"
        ),
    }
}

fn save_active_document_as(
    app: &mut Signex,
    from_path: &std::path::Path,
    path: PathBuf,
) -> Result<iced::Task<Message>> {
    app.commit_title_block_drafts_where(|sheet| sheet == from_path);
    app.save_sheet_as(from_path, path)
}

fn save_sheet_as(
    app: &mut Signex,
    from_path: &std::path::Path,
    path: PathBuf,
) -> Result<iced::Task<Message>> {
    app.refuse_save_while_restoring(from_path)?;
    let from = from_path.to_path_buf();
    // A board comes here from its refused save's card (#4025).
    let (from_key, kind, extension) = if super::is_pcb_path(from_path) {
        (DocumentKey::Pcb(from.clone()), "PCB", "snxpcb")
    } else {
        (DocumentKey::Schematic(from.clone()), "schematic", "snxsch")
    };
    // A name typed without an extension gets its kind's, like the
    // symbol / footprint Save As; if that file exists the user was never
    // asked about overwriting it, so nothing is written.
    let picked = path;
    let path = super::with_primitive_extension(picked.clone(), extension);
    if path != picked {
        if path.exists() {
            log_appended_extension_refused(&path);
            return Ok(iced::Task::none());
        }
        log_extension_appended(&path);
    }
    // The target may be a document whose restore is still running (even
    // one cancelled): the restore would overwrite what this writes.
    app.refuse_save_while_restoring(&path)?;
    app.refuse_save_as_target(&path, extension)?;
    match app.document_state.tabs.get(app.document_state.active_tab) {
        Some(tab) if DocumentKey::of(tab).as_ref() == Some(&from_key) => {}
        _ => anyhow::bail!(
            "save as {}: the active tab is no longer the {kind} {} (it was \
                 switched or closed while the dialog was open) — nothing was written",
            path.display(),
            from_path.display()
        ),
    }
    // A board's tab holds its own path, which `active_path` names only for
    // a sheet.
    let is_own_board = kind == "PCB" && app.is_save_as_onto_own_file(from_path, &path);
    if !is_own_board && app.save_as_target_is_other_open_document(&path) {
        // Reason first and the bare file name: the Messages panel keeps
        // ~157 bytes, which a full path alone can use up.
        anyhow::bail!(
            "that file is open, still opening, or holds unsaved edits; nothing was \
                 written: {}",
            file_label(&path)
        );
    }
    if app.document_state.document_saves.is_saving(&path) {
        anyhow::bail!(
            "a write to that file (or a case variant of its name) is still running; try \
                 again once it finishes: {}",
            file_label(&path)
        );
    }
    // Onto its own file, in any spelling (#2677; Caner, 2026-11-29), it
    // is a plain save: no new document, so the id stays (#2172). It is
    // compared with disk like Ctrl+S, so a file another program changed
    // raises the card instead of being replaced; a file deleted or moved
    // away is written, as before; a gone folder raises Folder Missing on
    // Disk.
    let asked_by = app.command_subject();
    if app.is_save_as_onto_own_file(from_path, &path) {
        return app.begin_sheet_save_as(from, path, asked_by);
    }
    // A copy embeds its bodies (DECISIONS 2026-11-27, #2212); a sheet
    // still waiting for its project's has none to embed (#3301). The
    // bare file name keeps the reason inside the Messages line.
    let waiting = app
        .document_state
        .engines
        .get(from_path)
        .is_some_and(|engine| engine.document().unknown.bodies_pending);
    if waiting {
        return Err(
            anyhow::Error::new(signex_types::format::FormatError::BodiesNotLoaded)
                .context(file_label(from_path)),
        );
    }
    // The tab keeps its old path and title until the write succeeds.
    app.begin_sheet_save_as(from, path, asked_by)
}

fn save_as_target_is_other_open_document(app: &Signex, path: &std::path::Path) -> bool {
    let active = app.document_state.active_path.as_deref();
    // Another spelling of the same file counts (`lib.snxsch` vs the open
    // `Lib.snxsch` on a case-insensitive volume): re-keying onto it would
    // leave two documents on one file.
    if app
        .held_spelling(path)
        .is_some_and(|held| Some(held.as_path()) != active)
    {
        return true;
    }
    active != Some(path)
        && (app.document_state.engines.contains_key(path)
            || app.document_state.tabs.iter().any(|tab| tab.path == path)
            || app.document_state.pending_opens.contains(path))
}

fn handle_save_primitive_as(
    app: &mut Signex,
    from_path: &std::path::Path,
    picked_path: &std::path::Path,
) -> Result<iced::Task<Message>> {
    app.refuse_while_path_op(from_path, "saved")?;
    app.refuse_while_path_op(picked_path, "saved")?;
    // The OS dialog only confirmed overwriting the name the user
    // typed. When we append the extension the target is a different
    // file the user was never asked about, so refuse if it exists.
    let resolved = super::with_primitive_extension(
        picked_path.to_path_buf(),
        super::primitive_extension(from_path),
    );
    let to_path = resolved.as_path();
    // Re-keying onto a file whose restore is still running (even a
    // cancelled one) would let the restore overwrite this save; say so
    // before the generic "already open" refusal can.
    app.refuse_save_while_restoring(to_path)?;
    app.refuse_save_as_target(to_path, super::primitive_extension(from_path))?;
    if to_path != picked_path {
        if to_path.exists() {
            log_appended_extension_refused(to_path);
            return Ok(iced::Task::none());
        }
        log_extension_appended(to_path);
    }
    // Onto its own file, in any spelling (#2676; Caner, 2026-11-29), it
    // is the person's Ctrl+S, with no re-key: merged into what is on disk,
    // so another writer's change to a sibling primitive survives, and a
    // change to the same primitive raises the disk-conflict card instead
    // of being replaced (#3197).
    // A name spelled another way is not written, so Messages says which
    // file was saved instead (#3320).
    if app.is_save_as_onto_own_file(from_path, to_path) {
        let task = app.save_primitive_tab_explicitly(from_path)?;
        if from_path != to_path {
            crate::diagnostics::log_info(spelling_merged_line(to_path, from_path));
        }
        return Ok(task);
    }

    // Re-key first so the save (keyed by the editor's path) writes the
    // new file. The write runs off the UI thread; if it fails the
    // completion undoes the re-key, so a tab never points at a file
    // that does not exist. On success the completion runs the
    // library-tracking step (`attach_library_for_path`): mount a
    // `.snxlib` the file landed in and bind it to the active project.
    let previous_title = app.retarget_primitive(from_path, to_path, None)?;
    let origin = crate::persist::SaveAsOrigin {
        from: from_path.to_path_buf(),
        title: previous_title,
    };
    match app.save_primitive_tab_replacing(to_path, origin.clone()) {
        Ok(task) => Ok(task),
        Err(error) => {
            app.retarget_primitive(to_path, from_path, origin.title)
                .context("roll back Save As re-key")?;
            Err(error.context(format!(
                "save as {}: write failed, document left at {}",
                to_path.display(),
                from_path.display()
            )))
        }
    }
}

fn retarget_primitive(
    app: &mut Signex,
    from: &std::path::Path,
    to: &std::path::Path,
    title: Option<String>,
) -> Result<Option<String>> {
    if from != to
        && (app
            .held_spelling(to)
            .is_some_and(|held| held.as_path() != from)
            || app.document_state.symbol_editors.contains_key(to)
            || app.document_state.footprint_editors.contains_key(to)
            || app.document_state.tabs.iter().any(|tab| tab.path == to))
    {
        anyhow::bail!("{} is already open in another tab", to.display());
    }
    if let Some(mut editor) = app.document_state.symbol_editors.remove(from) {
        editor.path = to.to_path_buf();
        app.document_state
            .symbol_editors
            .insert(to.to_path_buf(), editor);
    } else if let Some(mut editor) = app.document_state.footprint_editors.remove(from) {
        editor.path = to.to_path_buf();
        app.document_state
            .footprint_editors
            .insert(to.to_path_buf(), editor);
    } else {
        anyhow::bail!("no editor at {} — was the tab closed?", from.display());
    }

    let new_title = title.unwrap_or_else(|| {
        to.file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| to.display().to_string())
    });
    let mut previous_title = None;
    for tab in app.document_state.tabs.iter_mut() {
        if tab.path == from {
            previous_title.get_or_insert_with(|| tab.title.clone());
            tab.path = to.to_path_buf();
            tab.title = new_title.clone();
            tab.kind = match tab.kind {
                TabKind::SymbolEditor(_) => TabKind::SymbolEditor(to.to_path_buf()),
                TabKind::FootprintEditor(_) => TabKind::FootprintEditor(to.to_path_buf()),
                _ => tab.kind.clone(),
            };
        }
    }
    app.document_state.rekey_document_dirty(from, to);
    // An undocked window showing the editor follows it, so its
    // per-window commands still find the document (#1801). The rollback
    // of a failed Save As runs through here too.
    if from != to {
        app.rekey_undocked_windows(from, to);
        // The person moved the draft: no extension owns what opens at
        // either path now (#4043).
        app.extensions.written.forget(from);
    }
    // So does a footprint's open Import DXF card (#2818).
    app.rekey_footprint_dxf(from, to);
    Ok(previous_title)
}

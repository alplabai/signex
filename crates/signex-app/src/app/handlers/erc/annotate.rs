//! Annotate + duplicate-designator reset handlers. Split from `handlers/erc.rs`.

use iced::Task;
use signex_i18n::RenderTranslatable;

use super::super::super::*;
use super::annotate_job::PassKind;
use super::annotate_outcome::HeldSheets;
use super::annotated_project::dialog_project;
use crate::app::agent::Origin;
use crate::app::unread_sheets::UnreadReason;

/// Annotate a sheet that exists only on disk, in memory, WITHOUT writing it.
/// Returns the engine (path set) when the pass changed it, so the caller can
/// park it dirty like any other unsaved sheet (#669, #2760): nothing reaches
/// disk until the user saves, and the engine's history makes the change
/// undoable. `Err` means the sheet failed and was logged.
pub(super) fn annotate_unopened_in_memory(
    mut sheet: signex_types::schematic::SchematicSheet,
    path: &std::path::Path,
    mode: signex_engine::AnnotateMode,
    next_by_prefix: &mut std::collections::HashMap<String, u32>,
    scope: signex_engine::AnnotateScope<'_>,
    assigned: &mut std::collections::HashMap<usize, String>,
) -> Result<Option<signex_engine::Engine>, PassFailed> {
    let context = format!("Annotate failed on unopened sheet '{}'", path.display());
    let repairs = sheet.take_load_repairs();
    let mut engine = match signex_engine::Engine::new(sheet) {
        Ok(engine) => crate::app::engine_ids::with_app_ids(engine),
        Err(error) => {
            let failed = PassFailed(error.to_string());
            crate::diagnostics::log_error(&context, &anyhow::Error::new(error));
            return Err(failed);
        }
    };
    engine.set_path(Some(path.to_path_buf()));
    match engine.annotate_in_project(mode, next_by_prefix, scope, assigned) {
        Ok(true) => {
            crate::app::sheet_repairs::log_sheet_repairs(path, &repairs);
            Ok(Some(engine))
        }
        Ok(false) => Ok(None),
        Err(error) => {
            let failed = PassFailed(error.to_string());
            crate::diagnostics::log_error(&context, &anyhow::Error::new(error));
            Err(failed)
        }
    }
}

pub(super) fn sheet_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// Why the sheet at `path` could not be read, for the `asker` of the run: the
/// reader's text for a person, for a command client or a headless run the word
/// `unread_sheets` gives it.
pub(super) fn not_read_because(
    asker: &Origin,
    set: &crate::app::project_sheets::ProjectSheetSet,
    path: &std::path::Path,
) -> String {
    let word = || UnreadReason::of_cause(set.unreadable_causes.get(path).copied()).as_str();
    let text = (set.unreadable.iter()).find(|(unread, _)| unread == path);
    let why = match text {
        Some((_, text)) if !asker.is_agent() => text.as_str(),
        Some(_) | None => word(),
    };
    format!("it could not be read: {why}")
}

/// A sheet of the pass failed, with why (already logged with its path).
pub(super) struct PassFailed(pub String);

/// Sheets in the project written by a newer minor format version. This build
/// holds them read-only (every save is refused), so the bulk passes leave them
/// untouched: editing one would only strand a dirty sheet that can never be
/// saved. Their designators still count as taken in the annotate seed pass.
pub(super) fn read_only_sheets(
    documents: &DocumentState,
    project_set: &crate::app::project_sheets::ProjectSheetSet,
) -> std::collections::BTreeSet<std::path::PathBuf> {
    project_set
        .sheets
        .iter()
        .filter(|(path, sheet)| {
            documents
                .engines
                .get(*path)
                .map_or(sheet.is_read_only(), |engine| {
                    engine.document().is_read_only()
                })
        })
        .map(|(path, _)| path.clone())
        .collect()
}

/// The sentences appended to a bulk pass's result when sheets were skipped,
/// one for each reason.
fn skipped_summary(held: &HeldSheets) -> String {
    let names = |sheets: &std::collections::BTreeSet<std::path::PathBuf>| {
        let names: Vec<String> = sheets.iter().map(|path| sheet_name(path)).collect();
        names.join(", ")
    };
    let mut sentences = Vec::new();
    if !held.read_only.is_empty() {
        sentences.push(format!(
            "{} sheet(s) were written by a newer Signex and are read-only in this build, so \
             they were left unchanged: {}. Open the project in the newer version to number them.",
            held.read_only.len(),
            names(&held.read_only)
        ));
    }
    if !held.leased.is_empty() {
        sentences.push(format!(
            "{} sheet(s) are held by an extension, so they were left unchanged: {}. Run it \
             again once they are free.",
            held.leased.len(),
            names(&held.leased)
        ));
    }
    sentences.join(" ")
}

impl Signex {
    /// Why a bulk pass must leave the tab-less sheet at `path` alone: a
    /// History restore of it is still running (even a cancelled one), a read
    /// of it is in flight or a save holds it, and an engine parked now would
    /// race that worker's result. Messages names the sheet and the reason.
    pub(super) fn unopened_write_blocked(
        &self,
        pass: &str,
        path: &std::path::Path,
    ) -> Option<&'static str> {
        unopened_write_blocked(self, pass, path)
    }

    /// Why a bulk pass cannot change the tab-less sheet at `path` now.
    fn unopened_block_reason(&self, path: &std::path::Path) -> Option<&'static str> {
        unopened_block_reason(self, path)
    }

    /// Refuse a Reset & Renumber that would leave a sheet out (#1753): the
    /// sheet keeps its designators, and the numbers handed out around it can
    /// repeat them. Says which sheets and why; nothing has been changed yet.
    /// True when refused.
    pub(super) fn refuse_reset_that_skips(
        &mut self,
        run: (&str, &Origin),
        project_set: &crate::app::project_sheets::ProjectSheetSet,
        ordered_paths: &[std::path::PathBuf],
        held: &HeldSheets,
    ) -> bool {
        refuse_reset_that_skips(self, run, project_set, ordered_paths, held)
    }

    /// Refuse a Reset All that could not reach a sheet (#2760): one undo
    /// could not restore a project only partly reset. True when refused.
    pub(super) fn refuse_reset_all_that_skips(
        &mut self,
        run: (&str, &Origin),
        project_set: &crate::app::project_sheets::ProjectSheetSet,
        ordered_paths: &[std::path::PathBuf],
    ) -> bool {
        refuse_reset_all_that_skips(self, run, project_set, ordered_paths)
    }

    /// The sheets a reset would leave out, each with why. A sheet that could
    /// not be read has the reader's text for a person, and for a command
    /// client or a headless run the word `unread_sheets` gives it.
    fn sheets_a_reset_would_skip(
        &self,
        asker: &Origin,
        project_set: &crate::app::project_sheets::ProjectSheetSet,
        ordered_paths: &[std::path::PathBuf],
        held: &HeldSheets,
    ) -> Vec<String> {
        sheets_a_reset_would_skip(self, asker, project_set, ordered_paths, held)
    }

    /// Tell the user which sheets a bulk pass skipped: Messages panel plus a
    /// dialog, because a quiet log line would read as "everything was done".
    pub(super) fn report_held_skipped(&mut self, pass: &str, held: &HeldSheets) {
        report_held_skipped(self, pass, held)
    }

    /// Refuse a project-wide rewrite up front, with a notice, when any of
    /// `sheets` lies in a project whose folder is being renamed: the unopened
    /// sheets would be written into the old folder. True when refused.
    pub(super) fn refuse_annotate_while_project_moves<'a>(
        &mut self,
        sheets: impl IntoIterator<Item = &'a std::path::Path>,
        what: &str,
    ) -> bool {
        refuse_annotate_while_project_moves(self, sheets, what)
    }

    /// Refuse a project-wide rewrite up front when a rename or delete holds
    /// any of `sheets`, a declared page or the project folder: writing the
    /// rest would leave the designators on disk inconsistent (#859). True when
    /// refused.
    pub(super) fn refuse_annotate_while_path_op<'a>(
        &mut self,
        sheets: impl IntoIterator<Item = &'a std::path::Path>,
        what: &str,
    ) -> bool {
        refuse_annotate_while_path_op(self, sheets, what)
    }

    /// Annotate the whole project. The sheets are read and numbered by
    /// [`Self::begin_run_at`]'s two steps; nothing blocks `update`, and
    /// no file changes until the user saves (#2760).
    pub(crate) fn handle_annotate(&mut self, mode: signex_engine::AnnotateMode) -> Task<Message> {
        handle_annotate(self, mode)
    }

    pub(crate) fn handle_open_annotate_dialog(&mut self) -> Task<Message> {
        handle_open_annotate_dialog(self)
    }

    pub(crate) fn handle_close_annotate_dialog(&mut self) -> Task<Message> {
        handle_close_annotate_dialog(self)
    }

    /// Reset Duplicate Designators: find references that
    /// appear on more than one part across the WHOLE project and reset just
    /// those to `{prefix}?`. The project is the one assembler's answer; see
    /// `reset_duplicates.rs` for the numbering half.
    pub(crate) fn handle_reset_duplicate_designators(&mut self) -> Task<Message> {
        handle_reset_duplicate_designators(self)
    }

    pub(crate) fn handle_annotate_order_changed(
        &mut self,
        order: super::super::super::state::AnnotateOrder,
    ) -> Task<Message> {
        handle_annotate_order_changed(self, order)
    }

    /// A Page Numbering choice in the dialog (#3159): the same project edit
    /// `project_set_annotate_numbering` makes, one General undo step. Ignored
    /// for a sheet in no project and while a run holds the sheets.
    pub(crate) fn handle_annotate_numbering_picked(
        &mut self,
        scheme: signex_types::designator::NumberingScheme,
    ) {
        handle_annotate_numbering_picked(self, scheme)
    }

    /// Forget the dialog session's view, filter and ticks; the reset the
    /// confirm runs stays, as a confirm may be open over the dialog.
    fn reset_annotate_session(&mut self) {
        reset_annotate_session(self)
    }

    /// A sheet row's tick was clicked: the file joins or leaves the run.
    pub(crate) fn handle_annotate_sheet_tick_toggled(&mut self, path: std::path::PathBuf) {
        handle_annotate_sheet_tick_toggled(self, path)
    }

    /// The sheets table's header tick: every loaded sheet joins (`true`) or
    /// leaves the run.
    pub(crate) fn handle_annotate_all_sheets_ticked(&mut self, on: bool) {
        handle_annotate_all_sheets_ticked(self, on)
    }

    /// Reset All or Reset & Renumber was asked for: open the confirm for that
    /// reset, with the preview loaded so it can name its scope (#76).
    pub(crate) fn handle_annotate_reset_pressed(
        &mut self,
        mode: signex_engine::AnnotateMode,
    ) -> Task<Message> {
        handle_annotate_reset_pressed(self, mode)
    }

    /// The sheets the dialog's ticks leave out of an Annotate run. Empty
    /// unless the dialog is open: a run from a menu covers every sheet.
    pub(super) fn annotate_unticked_sheets(
        &self,
    ) -> std::collections::BTreeSet<std::path::PathBuf> {
        annotate_unticked_sheets(self)
    }
}

fn unopened_write_blocked(
    app: &Signex,
    pass: &str,
    path: &std::path::Path,
) -> Option<&'static str> {
    let reason = app.unopened_block_reason(path)?;
    let name = sheet_name(path);
    crate::diagnostics::log_warning(format!("{pass}: {name} was left unchanged, {reason}"));
    Some(reason)
}

fn unopened_block_reason(app: &Signex, path: &std::path::Path) -> Option<&'static str> {
    if app.document_state.pending_restores.contains(path) {
        Some("a History restore of it is still running")
    } else if app.document_state.pending_opens.contains(path) {
        Some("a read of it is still in flight")
    } else if app.document_state.document_saves.is_saving(path) {
        Some("a save of it is still running")
    } else {
        None
    }
}

fn refuse_reset_that_skips(
    app: &mut Signex,
    (label, asker): (&str, &Origin),
    project_set: &crate::app::project_sheets::ProjectSheetSet,
    ordered_paths: &[std::path::PathBuf],
    held: &HeldSheets,
) -> bool {
    let skipped = app.sheets_a_reset_would_skip(asker, project_set, ordered_paths, held);
    if skipped.is_empty() {
        return false;
    }
    let detail = signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_RUN_WOULD_SKIP)
        .arg("label", label)
        .arg("sheets", skipped.join(", "));
    crate::diagnostics::log_warning(detail.render_en_us());
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::annotate(detail));
    true
}

fn refuse_reset_all_that_skips(
    app: &mut Signex,
    (label, asker): (&str, &Origin),
    project_set: &crate::app::project_sheets::ProjectSheetSet,
    ordered_paths: &[std::path::PathBuf],
) -> bool {
    let skipped =
        app.sheets_a_reset_would_skip(asker, project_set, ordered_paths, &Default::default());
    if skipped.is_empty() {
        return false;
    }
    app.refuse_run(
        label,
        &format!(
            "it could not reach {}, so the project would be only partly reset. Nothing was \
                 changed; try again once the sheet is free.",
            skipped.join(", ")
        ),
    );
    true
}

fn sheets_a_reset_would_skip(
    app: &Signex,
    asker: &Origin,
    project_set: &crate::app::project_sheets::ProjectSheetSet,
    ordered_paths: &[std::path::PathBuf],
    held: &HeldSheets,
) -> Vec<String> {
    let mut skipped: Vec<String> = (held.read_only.iter())
        .map(|path| {
            format!(
                "{} (written by a newer Signex, read-only here)",
                sheet_name(path)
            )
        })
        .collect();
    skipped.extend(
        (held.leased.iter()).map(|path| format!("{} (an extension holds it)", sheet_name(path))),
    );
    // A sheet that could not be read is skipped too, and its designators
    // are missing from the counter's view of the project.
    skipped.extend((project_set.unreadable.iter()).map(|(path, _)| {
        let why = not_read_because(asker, project_set, path);
        format!("{} ({why})", sheet_name(path))
    }));
    for path in ordered_paths {
        if app.document_state.engines.contains_key(path)
            || !project_set.sheets.contains_key(path)
            || held.contains(path)
        {
            continue;
        }
        if let Some(reason) = app.unopened_block_reason(path) {
            skipped.push(format!("{} ({reason})", sheet_name(path)));
        }
    }
    skipped
}

fn report_held_skipped(app: &mut Signex, pass: &str, held: &HeldSheets) {
    if held.is_empty() {
        return;
    }
    let summary = skipped_summary(held);
    crate::diagnostics::log_warning(format!("{pass}: {summary}"));
    let id = if held.leased.is_empty() {
        signex_i18n::ids::NOTICE_RUN_SKIPPED_READ_ONLY
    } else {
        signex_i18n::ids::NOTICE_RUN_SKIPPED_HELD
    };
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::sheet_edit(
        signex_i18n::Translatable::new(id)
            .arg("label", pass)
            .arg("summary", summary),
    ));
}

fn refuse_annotate_while_project_moves<'a>(
    app: &mut Signex,
    sheets: impl IntoIterator<Item = &'a std::path::Path>,
    what: &str,
) -> bool {
    let Some(path) = sheets
        .into_iter()
        .find(|p| app.path_is_in_moving_project(p))
    else {
        return false;
    };
    let detail = signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_RUN_PROJECT_MOVING)
        .arg("label", what)
        .arg("path", path.display().to_string());
    crate::diagnostics::log_worded_warning(detail.render_en_us());
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::annotate(detail));
    true
}

fn refuse_annotate_while_path_op<'a>(
    app: &mut Signex,
    sheets: impl IntoIterator<Item = &'a std::path::Path>,
    what: &str,
) -> bool {
    // Also for a run that names a sheet of another project.
    let project = crate::app::sheet_in_view::project_of_sheet_in_view(app);
    let refused =
        (app.document_state).refuse_project_wide_while_path_op(project, sheets, "rewritten");
    let Err(refusal) = refused else {
        return false;
    };
    let detail = signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_RUN_REFUSED)
        .arg("label", what)
        .arg("reason", refusal.to_string());
    crate::diagnostics::log_warning(detail.render_en_us());
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::annotate(detail));
    true
}

fn handle_annotate(app: &mut Signex, mode: signex_engine::AnnotateMode) -> Task<Message> {
    // A sheet prefix typed and not applied (#3458) would be ignored by
    // the run: Accept, both resets and any other route refuse here.
    if app.annotate_prefix_drafts_pending() {
        crate::diagnostics::log_warning(
            "Annotate: press Enter in the prefix field to apply the typed sheet prefix \
                 first; nothing was changed.",
        );
        return Task::none();
    }
    super::annotate_settled::start_annotate(app, mode)
}

fn handle_open_annotate_dialog(app: &mut Signex) -> Task<Message> {
    app.ui_state.annotate_dialog_open = true;
    app.interaction_state.context_menu = None;
    app.reset_annotate_session();
    // These big modals live in their own OS window from the moment they
    // open. `handle_detach_modal` is idempotent, so re-opening while a
    // window already exists just no-ops.
    app.handle_detach_modal(super::super::super::state::ModalId::AnnotateDialog)
}

fn handle_close_annotate_dialog(app: &mut Signex) -> Task<Message> {
    app.ui_state.annotate_dialog_open = false;
    // The ticks belong to this dialog session: a later run from a menu
    // covers every sheet.
    app.reset_annotate_session();
    // A Re-prefix request belongs to this dialog session: leaving it
    // makes any lookup in flight and any open confirm stale.
    app.invalidate_reprefix();
    let close_confirm = app.drain_reprefix_window_close();
    // So is an open Reset confirm: without the ticks its Run would
    // cover every sheet.
    let close_reset = if app.ui_state.annotate_reset_confirm {
        app.handle_close_annotate_reset_confirm()
    } else {
        Task::none()
    };
    let close = app.close_detached_modal(super::super::super::state::ModalId::AnnotateDialog);
    Task::batch([close, close_confirm, close_reset])
}

fn handle_reset_duplicate_designators(app: &mut Signex) -> Task<Message> {
    super::annotate_settled::start_project_run(app, PassKind::ResetDuplicates)
}

fn handle_annotate_order_changed(
    app: &mut Signex,
    order: super::super::super::state::AnnotateOrder,
) -> Task<Message> {
    app.ui_state.annotate_order = order;
    // The cached preview rows were ordered under the old setting.
    app.recompute_annotate_entries();
    Task::none()
}

fn handle_annotate_numbering_picked(
    app: &mut Signex,
    scheme: signex_types::designator::NumberingScheme,
) {
    if app.ui_state.annotate_runs.is_running() {
        return;
    }
    let Some(project_id) = dialog_project(app).map(|project| project.id) else {
        return;
    };
    let command = signex_engine::ProjectSectionCommand::SetAnnotateNumbering { scheme };
    if let Err(problem) = app.apply_project_section(project_id, &command) {
        crate::diagnostics::log_warning(format!("Annotate: {problem}"));
    }
}

fn reset_annotate_session(app: &mut Signex) {
    let session = &mut app.ui_state.annotate_session;
    let reset_mode = session.reset_mode;
    **session = crate::app::handlers::erc::AnnotateSession {
        reset_mode,
        ..Default::default()
    };
    app.recompute_annotate_entries();
}

fn handle_annotate_sheet_tick_toggled(app: &mut Signex, path: std::path::PathBuf) {
    let unticked = &mut app.ui_state.annotate_session.unticked;
    if !unticked.remove(&path) {
        unticked.insert(path);
    }
    app.recompute_annotate_entries();
}

fn handle_annotate_all_sheets_ticked(app: &mut Signex, on: bool) {
    let paths = app.ui_state.annotate_preview.sheet_paths();
    let unticked = &mut app.ui_state.annotate_session.unticked;
    if on {
        unticked.clear();
    } else {
        unticked.extend(paths);
    }
    app.recompute_annotate_entries();
}

fn handle_annotate_reset_pressed(
    app: &mut Signex,
    mode: signex_engine::AnnotateMode,
) -> Task<Message> {
    if app.annotate_prefix_drafts_pending() {
        crate::diagnostics::log_warning(
            "Annotate: press Enter in the prefix field to apply the typed sheet prefix \
                 first; nothing was reset.",
        );
        return Task::none();
    }
    app.ui_state.annotate_session.reset_mode = mode;
    let open = app.handle_open_annotate_reset_confirm();
    Task::batch([open, app.refresh_annotate_preview()])
}

fn annotate_unticked_sheets(app: &Signex) -> std::collections::BTreeSet<std::path::PathBuf> {
    if app.ui_state.annotate_dialog_open {
        app.ui_state.annotate_session.unticked.clone()
    } else {
        Default::default()
    }
}

//! Close-Project + app-quit lifecycle for the project-navigation dock.

use super::*;
use crate::app::agreed_discards;
use crate::app::document::library_answers;
#[cfg(test)]
use crate::app::handlers::document_files::FoldAnswer;
use crate::app::state::ProjectId;
use crate::app::state::document_kinds::{SettleScope, settle_open_modes, settle_typed_drafts};
#[cfg(test)]
use crate::app::state::scope::path_key_with;
use crate::app::state::scope::{CaseFold, ReachSets};
use crate::app::state::sheet_refs::{SheetRefs, StaleRefs};
use crate::app::state::volume_case::directory_ignores_case;
use crate::extension::close_check::{self, CloseTarget};
use signex_i18n::RenderTranslatable;

mod confirm;
#[cfg(test)]
mod deferred_tests;
#[cfg(test)]
mod edited_behind_tests;
mod quit;
mod save;
mod unreviewed;
#[cfg(test)]
mod unreviewed_tests;

impl Signex {
    /// Commit the pending drafts (title-block fields, sheet variables, typed
    /// note text, a drawing value being typed) of the sheets that belong to
    /// `project_id`, before a gate reads which of them are unsaved (#2027,
    /// #3194).
    pub(crate) fn commit_drafts_of_project(&mut self, project_id: ProjectId) {
        commit_drafts_of_project(self, project_id)
    }

    /// Project ▸ Close Project: close the active project through the same gate
    /// as the project tree's Close Project; nothing when none is open.
    pub(crate) fn close_active_project(&mut self) -> Task<Message> {
        close_active_project(self)
    }

    /// Close Project of `project`, as its row in the project tree does;
    /// `run_auto`: false when its before-close Export Jobs already ran.
    pub(crate) fn close_project_by_id(
        &mut self,
        project: ProjectId,
        run_auto: bool,
    ) -> Task<Message> {
        close_project_by_id(self, project, run_auto)
    }

    /// Close every tab backed by the project whose root is at
    /// `tree_path[0]`, then drop the project from the workspace and
    /// promote a sibling (or `None`) to active. This is the Projects
    /// panel's right-click → Close Project.
    ///
    /// If any file in the project's directory has unsaved edits
    /// (a dirty document lies in the project dir), opens the
    /// `ProjectCloseConfirm` modal first instead of closing
    /// immediately. The modal's choice handler
    /// (`handle_project_close_confirm`) calls back into this method
    /// once the user picks Save All or Discard All.
    ///
    /// Attributing a sibling project's child sheets reads sheet files, so
    /// this only starts that read on a worker thread; the gate itself runs
    /// in [`handle_close_refs_resolved`](Self::handle_close_refs_resolved)
    /// when the result comes back.
    pub(super) fn close_project_at_tree_path(&mut self, tree_path: &[usize]) -> Task<Message> {
        close_project_at_tree_path(self, tree_path)
    }

    /// [`Self::close_project_at_tree_path`]; `run_auto` runs the
    /// before-close Export Jobs.
    fn close_project_at(&mut self, tree_path: &[usize], run_auto: bool) -> Task<Message> {
        close_project_at(self, tree_path, run_auto)
    }

    /// Start the off-thread child-sheet read for closing `project_id`. Used by
    /// the click and again when the open-project set changed under a result
    /// already in hand (a project opened meanwhile has unresolved children).
    /// The project's notebook is not read while the close resolves.
    fn spawn_close_refs_resolve(&mut self, project_id: ProjectId) -> Task<Message> {
        spawn_close_refs_resolve(self, project_id)
    }

    /// Everything the Close Project task reads, resolved on the calling
    /// thread. The body the task runs off-thread, exposed so a regression
    /// test can complete the task without an async runtime.
    #[doc(hidden)]
    pub fn resolve_sheet_refs_blocking(&self) -> Result<Box<SheetRefs>, String> {
        Ok(Box::new(
            self.document_state
                .sheet_ref_inputs()
                .resolve(directory_ignores_case),
        ))
    }

    /// The Close Project gate, run once the sheet references are resolved:
    /// open the confirm modal when the project owns unsaved work, otherwise
    /// close it.
    ///
    /// Every dirty document of the project ends up in exactly one place: the
    /// modal's save / discard list, or the kept list (another open project
    /// claims it) which the modal and the Messages panel name and which stays
    /// open when the project closes. A board sketch that cannot be applied
    /// keeps the project open, with no modal.
    pub(crate) fn handle_close_refs_resolved(
        &mut self,
        project_id: ProjectId,
        result: Result<Box<SheetRefs>, String>,
    ) -> Task<Message> {
        handle_close_refs_resolved(self, project_id, result)
    }

    /// The closing project's dirty documents split by the strict rule, from
    /// the engines and library editors as they are now.
    pub(crate) fn current_close_scan(
        &self,
        project_idx: usize,
        sheet_refs: &SheetRefs,
    ) -> crate::app::state::sheet_refs::CloseScan {
        current_close_scan(self, project_idx, sheet_refs)
    }

    /// [`Self::current_close_scan`] over `reach`, the reach walk of
    /// `sheet_refs` the caller already made for its staleness check.
    pub(crate) fn current_close_scan_with(
        &self,
        project_idx: usize,
        sheet_refs: &SheetRefs,
        reach: &ReachSets,
    ) -> crate::app::state::sheet_refs::CloseScan {
        current_close_scan_with(self, project_idx, sheet_refs, reach)
    }

    /// Inner close-project flow that actually drops tabs + the
    /// project entry. Called either directly (clean project) or via
    /// the project-close confirm modal once the user picks Save All
    /// or Discard All. Trusts that the dirty marks for this project are
    /// already empty apart from `kept` and the discards agreed on for this
    /// close (`agreed_discards`), which it makes itself (callers ensure this).
    ///
    /// `kept` are dirty documents another open project claims: their tabs
    /// stay open (re-homed to no project) and their engines are never swept.
    pub(crate) fn execute_close_project(
        &mut self,
        project_id: ProjectId,
        sheet_refs: &SheetRefs,
        kept: &[std::path::PathBuf],
    ) -> Task<Message> {
        execute_close_project(self, project_id, sheet_refs, kept)
    }
}

fn commit_drafts_of_project(app: &mut Signex, project_id: ProjectId) {
    let typed = app.sheets_with_pending_drafts();
    let owned = (app.document_state).typed_sheets_of_project(typed, project_id);
    app.commit_title_block_drafts_where(|sheet| owned.iter().any(|p| p == sheet));
}

fn close_active_project(app: &mut Signex) -> Task<Message> {
    let active = app.document_state.active_project;
    if let Some(id) = active {
        settle_typed_drafts(app, SettleScope::Project(id));
    }
    let index = app
        .document_state
        .projects
        .iter()
        .position(|project| Some(project.id) == active);
    match index {
        Some(index) => app.close_project_at_tree_path(&[index]),
        None => Task::none(),
    }
}

fn close_project_by_id(app: &mut Signex, project: ProjectId, run_auto: bool) -> Task<Message> {
    let projects = &app.document_state.projects;
    match projects.iter().position(|p| p.id == project) {
        Some(index) => app.close_project_at(&[index], run_auto),
        None => Task::none(),
    }
}

fn close_project_at_tree_path(app: &mut Signex, tree_path: &[usize]) -> Task<Message> {
    app.close_project_at(tree_path, true)
}

fn close_project_at(app: &mut Signex, tree_path: &[usize], run_auto: bool) -> Task<Message> {
    let Some(&project_idx) = tree_path.first() else {
        return Task::none();
    };
    let Some(project_id) = app.document_state.projects.get(project_idx).map(|p| p.id) else {
        return Task::none();
    };
    // A close waiting for its extensions' answers goes on by itself: a
    // second request neither runs the before-close jobs again nor asks
    // again (#4149).
    if close_check::is_waiting(app, CloseTarget::Project(project_id)) {
        return Task::none();
    }
    // A new close asks the extensions afresh (#3897).
    if run_auto {
        close_check::forget(app, CloseTarget::Project(project_id));
        agreed_discards::forget(app, CloseTarget::Project(project_id));
    }
    if let Err(refusal) = app.refuse_project_while_delete_pending(project_id, "closed") {
        crate::diagnostics::log_warning(refusal.to_string());
        app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(
            crate::app::state::untranslated(refusal.to_string()),
        ));
        return Task::none();
    }
    // A timing source one of its sheets refused asks first (#3579).
    if app.ask_before_closing_project(project_id, !run_auto) {
        return Task::none();
    }
    // A board of this project in sketch mode takes its sketch before the
    // close reads what is unsaved; a refused bake holds the close.
    if !settle_open_modes(app, SettleScope::Project(project_id)) {
        return Task::none();
    }
    // Export Job profiles that run before close (mockup row 114), once.
    let before = if run_auto {
        app.auto_runs_before_close(project_id)
    } else {
        Task::none()
    };
    Task::batch([before, app.spawn_close_refs_resolve(project_id)])
}

fn spawn_close_refs_resolve(app: &mut Signex, project_id: ProjectId) -> Task<Message> {
    app.ui_state.annotations.closing = Some(project_id);
    let inputs = app.document_state.sheet_ref_inputs();
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                Box::new(inputs.resolve(directory_ignores_case))
            })
            .await
            .map_err(|e| format!("sheet-reference worker failed: {e}"))
        },
        move |result| Message::Project(ProjectMsg::CloseRefsResolved { project_id, result }),
    )
}

fn handle_close_refs_resolved(
    app: &mut Signex,
    project_id: ProjectId,
    result: Result<Box<SheetRefs>, String>,
) -> Task<Message> {
    if app.ui_state.annotations.closing == Some(project_id) {
        app.ui_state.annotations.closing = None;
    }
    // The gate below reads the dirty marks: a draft typed while the read
    // ran is an edit of its sheet like any other.
    settle_typed_drafts(app, SettleScope::Project(project_id));
    // So is a board sketch drawn since the close began (#4563); a refused
    // bake ends the close.
    if !settle_open_modes(app, SettleScope::Project(project_id)) {
        crate::extension::close_anyway::forget_notices(app, CloseTarget::Project(project_id));
        return Task::none();
    }
    // A timing source refused while the read ran asks again (#3579);
    // its Export Jobs already ran.
    if app.ask_before_closing_project(project_id, true) {
        return Task::none();
    }
    let sheet_refs = match result {
        Ok(refs) => *refs,
        Err(reason) => {
            crate::diagnostics::log_error(
                "Close Project cancelled: child-sheet ownership could not be resolved",
                &anyhow::anyhow!(reason),
            );
            app.refresh_panel_ctx();
            return Task::none();
        }
    };
    let Some(project_idx) = app
        .document_state
        .projects
        .iter()
        .position(|p| p.id == project_id)
    else {
        return Task::none();
    };
    // Engines are re-read here (no IO), so an edit made while the Task ran
    // is seen. Evidence that no longer describes the workspace is read
    // again instead of acted on. One walk serves the check and the scan.
    let reach = app.document_state.reach_sets(&sheet_refs);
    if !app
        .document_state
        .stale_causes_with(&sheet_refs, &reach)
        .is_empty()
    {
        return app.spawn_close_refs_resolve(project_id);
    }
    // The extensions' answers still owed are waited for first (#4149); the
    // close reads its references again when they arrive.
    if let Some(wait) = close_check::wait_for_answers(app, CloseTarget::Project(project_id)) {
        return wait;
    }
    let Some(project) = app.document_state.projects.get(project_idx) else {
        return Task::none();
    };
    let project_name = project.data.name.clone();
    // The project's dirty paths, split into the ones it saves / discards
    // and the ones it leaves open (another open project claims them, or
    // they belong to a shared / global library that stays mounted).
    // Symbol and footprint drafts are placed by their owning library and
    // sheets by the reference walk; the project's own `.snxprj` is picked
    // up too. Component Preview rows are keyed by row, not file, so they
    // are not among the dirty paths; the scan places them too (#666): a
    // row is the project's only when its library is the project's own.
    // What was discarded at an earlier prompt of this close is not asked again.
    let scan = app.document_state.project_close_asks(
        project_idx,
        &sheet_refs,
        &reach,
        &library_answers(app),
        &agreed_discards::agreed_for(app, CloseTarget::Project(project_id)),
    );
    if let Some(line) = scan.warning(&project_name) {
        crate::diagnostics::log_warning(line);
        app.refresh_panel_ctx();
    }
    // An extension holding unreviewed work asks first, in this prompt (#3897).
    if close_check::hold_for_unreviewed_work(app, CloseTarget::Project(project_id)) {
        return unreviewed::open_close_prompt(app, project_id, project_name, scan, sheet_refs);
    }

    if scan.asks() {
        let rows = scan.mine_rows.len();
        if let Some(reason) = app.discard_all_blocked_note(&sheet_refs, &scan.mine, rows) {
            crate::diagnostics::log_warning(format!("Close Project '{project_name}': {reason}"));
            app.refresh_panel_ctx();
        }
        let shown_work = app.listed_work(&scan.mine, &scan.mine_rows);
        app.ui_state.project_close_confirm = Some(Box::new(crate::app::ProjectCloseConfirmState {
            project_id,
            project_name,
            dirty_paths: scan.mine,
            dirty_rows: scan.mine_rows,
            shown_work,
            kept_paths: scan.kept,
            sheet_refs,
        }));
        return Task::none();
    }

    app.execute_close_project(project_id, &sheet_refs, &scan.kept)
}

fn current_close_scan(
    app: &Signex,
    project_idx: usize,
    sheet_refs: &SheetRefs,
) -> crate::app::state::sheet_refs::CloseScan {
    let reach = app.document_state.reach_sets(sheet_refs);
    app.current_close_scan_with(project_idx, sheet_refs, &reach)
}

fn current_close_scan_with(
    app: &Signex,
    project_idx: usize,
    sheet_refs: &SheetRefs,
    reach: &ReachSets,
) -> crate::app::state::sheet_refs::CloseScan {
    (app.document_state).project_close_scan(project_idx, sheet_refs, reach, &library_answers(app))
}

/// The last check that can refuse the close of `project_id`: a delete of one
/// of its files still runs. The reason is logged and shown. A discard asks
/// this before it drops anything (#4516).
fn is_close_refused(app: &mut Signex, project_id: ProjectId) -> bool {
    let Err(refusal) = app.refuse_project_while_delete_pending(project_id, "closed") else {
        return false;
    };
    crate::diagnostics::log_warning(refusal.to_string());
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::delete(
        crate::app::state::untranslated(refusal.to_string()),
    ));
    app.refresh_panel_ctx();
    true
}

fn execute_close_project(
    app: &mut Signex,
    project_id: ProjectId,
    sheet_refs: &SheetRefs,
    kept: &[std::path::PathBuf],
) -> Task<Message> {
    let Some(project_idx) = app
        .document_state
        .projects
        .iter()
        .position(|p| p.id == project_id)
    else {
        crate::diagnostics::log_warning("Close Project cancelled: the project is no longer open");
        app.refresh_panel_ctx();
        return Task::none();
    };
    let target_id = project_id;
    if is_close_refused(app, project_id) {
        return Task::none();
    }
    // Nothing holds the close any more: the discards agreed on happen now.
    let discarded = agreed_discards::discard_with_project(app, project_id);

    // Reads and restores still running for this project's files must not
    // open or rewrite anything once it is gone (#859).
    if let Some(project) = app.document_state.projects.get(project_idx) {
        let dir = project.dir().to_path_buf();
        app.document_state.pending_opens.cancel_under(&dir);
        // Closed, it is read again from its file next time (#3076).
        app.document_state.forget_project_behind_disk(project_id);
        app.ui_state
            .pending_sheet_opens
            .retain(|path, _| !path.starts_with(&dir));
        if app
            .ui_state
            .pending_create_sheet
            .as_ref()
            .is_some_and(|(parent, _)| parent.starts_with(&dir))
        {
            app.ui_state.pending_create_sheet = None;
        }
        app.document_state
            .pending_restores
            .cancel_under_retaining(&dir);
    }

    // A kept document's tab outlives the project it was opened under.
    for tab in &mut app.document_state.tabs {
        if tab.project_id == Some(target_id) && kept.contains(&tab.path) {
            tab.project_id = None;
        }
    }

    // Its sheets' ERC findings go with it, decided as the engine sweep below
    // decides, while its tabs are still open.
    let erc_gone = erc_sheets_closing(app, project_idx, sheet_refs, kept);
    app.forget_erc_of_closing_project(target_id, &erc_gone);

    // Collect tab indices owned by this project, highest first —
    // `close_tab_now` removes by index, so descending order keeps
    // untouched indices valid as we iterate.
    let mut indices: Vec<usize> = app
        .document_state
        .tabs
        .iter()
        .enumerate()
        .filter_map(|(i, t)| (t.project_id == Some(target_id)).then_some(i))
        .collect();
    indices.sort_unstable_by(|a, b| b.cmp(a));
    let mut tasks: Vec<Task<Message>> = Vec::with_capacity(indices.len() + 1);
    tasks.push(discarded);
    for idx in indices {
        tasks.push(app.close_tab_now(idx));
    }

    // Drop what the project's files still hold with no tab too: a sheet
    // kept alive by its dirty mark would leak through project close. Save
    // All / Discard All have already pruned the dirty marks for the
    // project, so each kind just sweeps the paths directly in this
    // project's directory or reached through its sheet hierarchy.
    if let Some(project) = app.document_state.projects.get(project_idx) {
        let dir = project.dir().to_path_buf();
        let reach = app.document_state.reach_sets(sheet_refs);
        let closes =
            |path: &std::path::Path| closes_with_project(&reach, project_idx, &dir, kept, path);
        app.document_state.sweep_with_project(&closes);
        app.cancel_placement_session_if_sheet_gone();
    }
    // A parked engine swept above takes its typed drafts and waiting rail
    // renames (#3320).
    app.drop_drafts_of_closed_sheets();

    // Forget that this project was noted, so reopening it says it again.
    if let Some(closed) = app
        .document_state
        .projects
        .iter()
        .find(|p| p.id == target_id)
    {
        let closed_path = closed.path.clone();
        let paused = std::path::PathBuf::from(&closed.data.dir);
        app.document_state.instance_note_scopes.remove(&closed_path);
        // Only this project's own files: another open project may list a
        // file in the same folder.
        let own: Vec<_> = crate::app::document_ids::referenced_files(closed)
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        let closed_dir = closed.dir().to_path_buf();
        app.document_state.forget_version_pause(&paused);
        app.document_state.forget_project_saved_state(&closed_path);
        app.document_state
            .document_ids
            .forget_headers_of(own.iter().map(|p| p.as_path()));
        // The design report's last check results (#2945) go with it.
        app.document_state
            .check_runs
            .forget_reports_of(&closed_path, &closed_dir);
        // Its project fonts stop resolving (#3358); the canvases redraw
        // below once the project is out of the list.
        crate::fonts::project_fonts::forget(&closed_dir);
        app.document_state.forget_board_faces(&closed_dir);
    }

    crate::app::commit_waits::say_commits_lost_to_move(
        app,
        target_id,
        "the project was closed while its folder was still moving",
    );

    // A pricing walk keeps running: closing a project does not unmount its
    // libraries, and another open project may use the same one.
    // Drop the project from the workspace, then pick a new active
    // project — the one that now sits in the same slot (was
    // immediately after the closed one), else the previous slot,
    // else None when the workspace is empty.
    app.document_state.note_documents_changed();
    app.cancel_replace_job("the project was closed");
    app.forget_switch_requests_of(target_id);
    let folder =
        (app.document_state.project_by_id(target_id)).map(|project| project.dir().to_path_buf());
    app.document_state.projects.retain(|p| p.id != target_id);
    // The extensions a Close anyway passed over are told it went (#4206).
    tasks.push(crate::extension::close_anyway::tell_project_closed(
        app, target_id,
    ));
    // Its store root goes with it: no later job reaches the folder.
    tasks.push(app.release_closed_project(target_id, folder));
    app.handle_installed_fonts_scanned();
    let projects = &app.document_state.projects;
    app.library.forget_missing_libraries_of(target_id, |path| {
        projects
            .iter()
            .find(|p| {
                p.data
                    .libraries
                    .iter()
                    .any(|e| p.data.resolve_library_path(e) == path)
            })
            .map(|p| p.id)
    });
    app.document_state.net_class_history.remove(&target_id);
    app.document_state.forget_checklist_runs(target_id);
    app.document_view.project_tabs.remove(&target_id);
    let studio = app.document_view.bom_studio_tabs.remove(&target_id);
    crate::app::bom_tab::refuse_owed_of_closed(app, studio);
    app.forget_notebook(target_id);
    app.document_state.rules_history.remove(&target_id);
    app.document_state.general_history.remove(&target_id);
    app.document_state.profile_drift_noted.remove(&target_id);
    app.document_state.active_project = app
        .document_state
        .projects
        .get(project_idx)
        .or_else(|| {
            project_idx
                .checked_sub(1)
                .and_then(|i| app.document_state.projects.get(i))
        })
        .map(|p| p.id);

    app.refresh_panel_ctx();
    tasks.push(app.reads_after_close());
    Task::batch(tasks)
}

/// Whether `path` closes with the project at `project_idx`, whose folder is
/// `dir`: in that folder or reached through its hierarchy, reached by no
/// other open project, and not a document `kept` open without it.
fn closes_with_project(
    reach: &ReachSets,
    project_idx: usize,
    dir: &std::path::Path,
    kept: &[std::path::PathBuf],
    path: &std::path::Path,
) -> bool {
    (path.parent() == Some(dir) || reach.reached_by(project_idx, path))
        && !reach.reached_by_other(project_idx, path)
        && !kept.iter().any(|k| k == path)
}

/// The filed and open sheets whose ERC findings close with the project at
/// `project_idx` ([`closes_with_project`]).
fn erc_sheets_closing(
    app: &Signex,
    project_idx: usize,
    sheet_refs: &SheetRefs,
    kept: &[std::path::PathBuf],
) -> Vec<std::path::PathBuf> {
    let ds = &app.document_state;
    let Some(project) = ds.projects.get(project_idx) else {
        return Vec::new();
    };
    let dir = project.dir().to_path_buf();
    let reach = ds.reach_sets(sheet_refs);
    let candidates: std::collections::BTreeSet<&std::path::PathBuf> =
        (ds.erc.violations_by_path.keys())
            .chain(ds.engines.keys())
            .collect();
    (candidates.into_iter())
        .filter(|p| closes_with_project(&reach, project_idx, &dir, kept, p))
        .cloned()
        .collect()
}

/// A save wrote one spelling of a file whose other spellings, still dirty,
/// may be separate files under an assumed fold.
#[cfg(test)]
#[derive(Debug)]
pub(crate) struct SpellingsKept(String);

#[cfg(test)]
impl std::fmt::Display for SpellingsKept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
impl std::error::Error for SpellingsKept {}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::app::{Signex, SymbolDocument};

    /// Build a minimal app carrying one dirty, open symbol-library
    /// editor keyed at `path` — mirrors the state right after
    /// `Add New ▸ Symbol Library` followed by an edit (the exact repro
    /// for the "Export Failed — SymbolLibrary5.snxsym" close bug).
    fn app_with_dirty_symbol(path: &std::path::Path) -> Signex {
        let (mut app, _task) = Signex::new();
        let symbol = signex_library::Symbol::empty("Sym1");
        let file = signex_library::SymbolFile::from_symbol(symbol);
        app.document_state.symbol_editors.insert(
            path.to_path_buf(),
            SymbolDocument::new(path.to_path_buf(), file),
        );
        app.document_state.mark_document_dirty(path);
        app
    }

    #[test]
    fn save_all_writes_a_dirty_symbol_library_instead_of_failing() {
        // Regression (#104): the Save-All loops routed only through
        // `engines`, so a dirty `.snxsym` editor draft — which has no
        // engine — always fell into the failure list and tripped a
        // bogus "Could not save … SymbolLibrary5.snxsym" instead of
        // ever being written.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("SymbolLibrary5.snxsym");
        let mut app = app_with_dirty_symbol(&path);

        let result = app.try_save_dirty_path(&path);

        assert!(result.is_ok(), "symbol draft should save, got {result:?}");
        assert!(path.exists(), "the .snxsym must be written to disk");
        assert!(
            !app.document_state.is_document_dirty(&path),
            "dirty marker must clear once the symbol is saved",
        );
    }

    #[test]
    fn save_finds_a_document_held_under_a_case_variant_spelling() {
        let dir = tempfile::tempdir().unwrap();
        let held = dir.path().join("SymbolLibrary5.snxsym");
        let mut app = app_with_dirty_symbol(&held);
        let variant = dir.path().join("symbollibrary5.SNXSYM");

        let result = app.try_save_dirty_path_with(&variant);

        assert!(result.is_ok(), "case-variant save failed: {result:?}");
        assert!(held.exists(), "the held spelling must be the one written");
        assert!(!app.document_state.has_dirty_documents());
    }

    /// Two engines for one file, held as `Lib`/`lib`; the second carries a
    /// different edit (paper size) when `edit_second` is set.
    fn app_with_two_engine_variants(
        dir: &std::path::Path,
        edit_second: bool,
    ) -> (Signex, PathBuf, PathBuf) {
        let upper = dir.join("Lib.snxsch");
        let lower = dir.join("lib.snxsch");
        let (mut app, _task) = Signex::new();
        let second_paper = if edit_second { "A3" } else { "A4" };
        for (path, paper) in [(&upper, "A4"), (&lower, second_paper)] {
            let sheet = signex_types::schematic::SchematicSheet {
                paper_size: paper.to_string(),
                ..Default::default()
            };
            let mut engine = signex_engine::Engine::new(sheet).expect("engine");
            engine.set_path(Some(path.clone()));
            app.document_state.engines.insert(path.clone(), engine);
            app.document_state.mark_document_dirty(path);
        }
        (app, upper, lower)
    }

    #[test]
    fn differing_case_variants_are_refused_and_nothing_is_written() {
        // On a folding host the two spellings are ONE file; writing both
        // would let the second silently replace the first's edits.
        let dir = tempfile::tempdir().unwrap();
        let (mut app, upper, lower) = app_with_two_engine_variants(dir.path(), true);
        std::fs::write(&upper, b"on-disk").unwrap();

        let err = app.try_save_dirty_path_with(&upper).unwrap_err();

        let text = format!("{err:#}");
        assert!(
            text.contains("Lib.snxsch") && text.contains("lib.snxsch"),
            "{text}"
        );
        assert_eq!(std::fs::read(&upper).unwrap(), b"on-disk");
        assert!(app.document_state.is_document_dirty(&upper));
        assert!(app.document_state.is_document_dirty(&lower));
    }

    fn decide_dir_folds(app: &mut Signex, dir: &std::path::Path) {
        use crate::app::state::project_case::CaseProbeOutcome;
        app.document_state
            .dir_case
            .record(dir, CaseProbeOutcome::Decided(true));
    }

    #[test]
    fn identical_variants_in_an_undecided_folder_save_one_and_keep_the_other_dirty() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, upper, lower) = app_with_two_engine_variants(dir.path(), false);

        let err = app.try_save_dirty_path_with(&upper).unwrap_err();

        assert!(format!("{err:#}").starts_with("Save each spelling separately"));
        assert!(!app.document_state.is_document_dirty(&upper));
        assert!(app.document_state.is_document_dirty(&lower));
        // The retry writes the spelling that is still dirty and succeeds.
        assert!(app.try_save_dirty_path_with(&lower).is_ok());
        assert!(!app.document_state.has_dirty_documents());
    }

    #[test]
    fn identical_case_variants_save_once_and_clear_every_marker() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, upper, _lower) = app_with_two_engine_variants(dir.path(), false);

        decide_dir_folds(&mut app, dir.path());

        let result = app.try_save_dirty_path_with(&upper);

        assert!(result.is_ok(), "identical variants must save: {result:?}");
        assert!(!app.document_state.has_dirty_documents());
    }

    #[test]
    fn save_all_reports_a_reason_for_an_unbacked_path() {
        // A dirty path backing no engine / editor / project must
        // surface a descriptive error (not a silent failure) so the
        // Save-All dialog can tell the user WHY it couldn't save.
        let (mut app, _task) = Signex::new();
        let path = PathBuf::from("/nonexistent/Ghost.snxsym");

        let err = app.try_save_dirty_path(&path).unwrap_err();

        assert!(
            format!("{err:#}").contains("can't be saved automatically"),
            "unexpected error: {err:#}",
        );
    }

    /// An app with one loaded project at `dir` and a footprint editor
    /// flagged dirty WITHOUT any `refresh_panel_ctx` since — the state an
    /// edit site that forgot the refresh leaves behind.
    fn app_with_unsynced_dirty_footprint(dir: &std::path::Path) -> (Signex, PathBuf) {
        let (mut app, _task) = Signex::new();
        let id = app.document_state.mint_project_id();
        app.document_state.projects.push(crate::app::LoadedProject {
            id,
            path: dir.join("p.snxprj"),
            data: signex_types::project::ProjectData {
                document_id: None,
                description: None,
                name: "p".into(),
                dir: dir.to_string_lossy().into_owned(),
                schematic_root: None,
                pcb_file: None,
                sheets: Vec::new(),
                variant_definitions: Vec::new(),
                active_variant: None,
                variant_settings: Default::default(),
                libraries: Vec::new(),
                enable_git: false,
                net_classes: Vec::new(),
                rules: None,
                annotation: None,
                schematic_defaults: Default::default(),
                project_defaults: Default::default(),
                agent_journal: Default::default(),
                schematic_design: Default::default(),
                fab_outputs: None,
                router_tool_diameter: None,
                bom_alternates: Vec::new(),
                layout: None,
                lib_symbols: Default::default(),
                extensions: Default::default(),
                requirements: Default::default(),
                parameters: Default::default(),
                unknown: Default::default(),
            },
            pending_libraries: std::collections::HashMap::new(),
            case_fold: Default::default(),
            case_probed: false,
            case_decided: false,
        });
        let path = dir.join("lib.snxlib").join("footprints").join("g.snxfpt");
        let file =
            signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("fp"));
        let mut editor = crate::app::FootprintDocument::new(path.clone(), file);
        editor.mark_dirty();
        app.document_state
            .footprint_editors
            .insert(path.clone(), editor);
        (app, path)
    }

    #[test]
    fn quit_gate_sees_a_dirty_footprint_without_a_panel_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = app_with_unsynced_dirty_footprint(dir.path());

        let _ = app.handle_app_quit_requested();

        let modal = app
            .ui_state
            .app_quit_confirm
            .as_ref()
            .expect("quit must prompt");
        assert!(modal.dirty_paths.contains(&path));
    }

    #[test]
    fn project_close_gate_keeps_a_dirty_footprint_without_a_panel_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = app_with_unsynced_dirty_footprint(dir.path());

        let project_id = app.document_state.projects[0].id;
        let task = app.close_project_at_tree_path(&[0]);
        assert_eq!(task.units(), 1, "the disk read must run off-thread");
        let result = app.resolve_sheet_refs_blocking();
        let _ = app.handle_close_refs_resolved(project_id, result);

        // The draft's library is not this project's, so it is kept (no
        // prompt, editor stays open) rather than discarded. It only gets that
        // far when the gate saw it despite the missing panel refresh.
        assert!(app.ui_state.project_close_confirm.is_none());
        assert!(app.document_state.is_document_dirty(&path));
        assert!(app.document_state.footprint_editors.contains_key(&path));
    }

    #[test]
    fn closing_a_project_forgets_that_its_designator_note_was_shown() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, _path) = app_with_unsynced_dirty_footprint(dir.path());
        // A clean workspace, so the close goes straight through.
        app.document_state.footprint_editors.clear();
        app.document_state.mark_documents_clean_where(|_| true);
        let project = &app.document_state.projects[0];
        let (project_id, project_path) = (project.id, project.path.clone());
        app.document_state
            .instance_note_scopes
            .insert(project_path.clone());

        let _ = app.close_project_at_tree_path(&[0]);
        let result = app.resolve_sheet_refs_blocking();
        let _ = app.handle_close_refs_resolved(project_id, result);

        assert!(
            app.document_state
                .projects
                .iter()
                .all(|p| p.id != project_id),
            "the project closed"
        );
        assert!(
            !app.document_state
                .instance_note_scopes
                .contains(&project_path)
        );
    }
}

//! Project-scope Replace: every change on every sheet is one undo group.
//!
//! The disk is read in a `Task` (the sheets no engine holds, and a fresh
//! hierarchy); every edit is then applied in ONE `update`, so no other
//! message can land between the first sheet and the last.
//!
//! Data-loss rules:
//! - a closed sheet is loaded into a tabless engine and left dirty in memory,
//!   exactly as a parked dirty sheet is; nothing is written to disk;
//! - the text to replace is re-read from each sheet's live document, and only
//!   hits the user was shown are replaced;
//! - nothing is replaced when a branch switch or a reload of a sheet came
//!   since the hits were found: the search runs again instead (#4445);
//! - a sheet is looked up through `resolve_held_spelling`, so one file never
//!   ends up with two engines;
//! - a read-only or unreadable sheet is skipped and named in the Messages
//!   panel.

use signex_i18n::{RenderTranslatable, Translatable};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_engine::Engine;

use super::super::super::*;
use super::project_scan::{designator_scope_of, shown_path};
use crate::app::command::queries::ReadHold;
use crate::app::project_sheets;
use crate::app::sheet_hierarchy::build_sheet_hierarchy;
use crate::app::sheet_in_view::project_of_sheet_in_view;
use crate::app::state::commands::replace_text::{
    HitKey, Replacement, SheetReplace, replace_found_again,
};
use crate::app::state::sheet_group::{GroupRules, OnRefusal, SheetGroupRun};
use crate::find_replace::{
    ChildSheetSignature, FindMatch, FindReplaceMsg, ReplaceJob, ReplacePrep,
};

/// The distinct sheets of `matches`, in first-seen order.
fn sheets_of(matches: &[FindMatch]) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    matches
        .iter()
        .filter_map(|m| m.sheet.as_deref())
        .filter(|p| seen.insert(p.to_path_buf()))
        .map(Path::to_path_buf)
        .collect()
}

/// How a replace runs over its sheets. Its batch clears each sheet's redo
/// stack when it is recorded, so a replace put back still costs the user the
/// redo entries they had on those sheets.
pub(super) const REPLACE_RULES: GroupRules = GroupRules {
    on_refusal: OnRefusal::PutAllBack,
    says_notices: true,
    records_clean: false,
};

impl Signex {
    /// Abandon the replace waiting on the disk (if any) and every scan in
    /// flight, saying why in the Messages panel.
    pub(crate) fn cancel_replace_job(&mut self, why: &str) {
        cancel_replace_job(self, why)
    }

    /// The open sheets' child-sheet placements, read live (memory only).
    pub(crate) fn child_sheet_signature(&self) -> ChildSheetSignature {
        child_sheet_signature(self)
    }

    /// Start a project Replace of `matches`: read what the disk holds, off
    /// the UI thread. Applied by [`Self::apply_project_replace`].
    pub(super) fn start_project_replace(&mut self, matches: Vec<FindMatch>) -> Task<Message> {
        start_project_replace(self, matches)
    }

    /// Refuse the Replace up front while a rename, delete or project-folder
    /// move holds a sheet it would read (`wanted`, the root or a declared
    /// page): the read bytes would be installed at a path that no longer
    /// exists (#859). Open sheets of other projects are not read, so they do
    /// not refuse it. True when refused.
    fn refuse_replace_while_path_op(
        &mut self,
        inputs: &super::project_scan::ScanInputs,
        wanted: &[PathBuf],
    ) -> bool {
        refuse_replace_while_path_op(self, inputs, wanted)
    }

    /// Run the disk half on the calling thread - tests only. The job it
    /// leaves in flight is what a test then delivers (or not).
    #[cfg(test)]
    pub(crate) fn prepare_project_replace_blocking(
        &mut self,
        matches: Vec<FindMatch>,
    ) -> Option<(u64, ReplacePrep)> {
        let _ = self.start_project_replace(matches);
        let job = self.ui_state.find_replace.replace_job.clone()?;
        let inputs = self.capture_scan_inputs(job.find.clone())?;
        Some((job.generation, prepare(&inputs, &sheets_of(&job.matches))))
    }

    /// Run the disk half on the calling thread and apply - tests only.
    #[cfg(test)]
    pub(crate) fn run_project_replace_blocking(&mut self, matches: Vec<FindMatch>) {
        if let Some((generation, prep)) = self.prepare_project_replace_blocking(matches) {
            let _ = self.apply_project_replace(generation, &Ok(prep));
        }
    }

    /// The disk half arrived: apply every change, as one undo group.
    pub(super) fn apply_project_replace(
        &mut self,
        generation: u64,
        result: &Result<ReplacePrep, String>,
    ) -> Task<Message> {
        apply_project_replace(self, generation, result)
    }

    /// A sheet with no engine that the replace would install one for is being
    /// written or moved by a job that is already running (Annotate's write):
    /// the bytes the replace read are no longer what the file holds.
    fn replace_sheets_held(&self, job: &ReplaceJob) -> bool {
        replace_sheets_held(self, job)
    }

    /// Apply `job` to every sheet it names, all or nothing: one `update`, one
    /// undo group, and a failure on any sheet puts every earlier one back.
    fn replace_across_sheets(&mut self, job: &ReplaceJob, prep: &ReplacePrep) {
        replace_across_sheets(self, job, prep)
    }

    /// Every sheet applied: land the run, refresh the panels, and say that
    /// `replaced` hits changed on which sheets.
    fn finish_replace(&mut self, run: SheetGroupRun, replaced: usize, project_dir: Option<&Path>) {
        finish_replace(self, run, replaced, project_dir)
    }

    /// A closed sheet's engine: tabless, adopting its net colours, held until
    /// the user saves or discards. `false` (and a Messages line) when the sheet
    /// is not usable; `label` names the run in that line. Shared by project
    /// Replace and Number Schematic Sheets.
    pub(crate) fn install_tabless_engine(
        &mut self,
        label: &str,
        path: &Path,
        loaded: Option<&signex_types::schematic::SchematicSheet>,
    ) -> bool {
        install_tabless_engine(self, label, path, loaded)
    }
}

fn cancel_replace_job(app: &mut Signex, why: &str) {
    if app.ui_state.find_replace.supersede().is_some() {
        crate::diagnostics::log_info(format!("Replace cancelled: {why}."));
    }
}

fn child_sheet_signature(app: &Signex) -> ChildSheetSignature {
    app.document_state
        .engines
        .iter()
        .map(|(path, engine)| {
            let placements = engine
                .document()
                .child_sheets
                .iter()
                .map(|cs| (cs.uuid, cs.name.clone(), cs.filename.clone()))
                .collect();
            (path.clone(), placements)
        })
        .collect()
}

fn start_project_replace(app: &mut Signex, matches: Vec<FindMatch>) -> Task<Message> {
    if matches.is_empty() {
        return Task::none();
    }
    if app.ui_state.find_replace.is_busy() {
        crate::diagnostics::log_info(
            "Replace: a search or replace is still running; wait for it to finish.",
        );
        return Task::none();
    }
    let hold = app.ui_state.find_replace.matches_hold.clone();
    if let Some(why) = change_refusal(app, hold.as_deref()) {
        return refuse_and_search_again(app, why);
    }
    // An invalid regex lists nothing, so there is nothing to replace.
    let Ok(query) = app.ui_state.find_replace.find_query() else {
        return Task::none();
    };
    let Some(inputs) = app.capture_scan_inputs(query.clone()) else {
        crate::diagnostics::log_warning("Replace: there is no project to replace in.");
        return Task::none();
    };
    let wanted = sheets_of(&matches);
    if app.refuse_replace_while_path_op(&inputs, &wanted) {
        return Task::none();
    }
    let epoch = app.document_state.documents_epoch;
    let child_sheets = app.child_sheet_signature();
    let find = &mut app.ui_state.find_replace;
    // Any later search change (a new generation) cancels this replace.
    find.scan_generation += 1;
    let generation = find.scan_generation;
    find.replace_job = Some(ReplaceJob {
        generation,
        epoch,
        child_sheets,
        find: query,
        replacement: find.replacement.clone(),
        matches: matches.clone(),
        hold,
    });
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || prepare(&inputs, &wanted))
                .await
                .map_err(|e| format!("Replace worker failed: {e}"))
        },
        move |result| {
            Message::FindReplaceMsg(FindReplaceMsg::ProjectReplacePrepared {
                generation,
                result: Arc::new(result),
            })
        },
    )
}

/// Why nothing may be replaced by matches found under `hold`: their project
/// went to another state since (#4445).
fn change_refusal(app: &Signex, hold: Option<&ReadHold>) -> Option<Translatable> {
    hold?.change_refusal(&app.document_state)
}

/// Replace nothing, say `why` and search again: the person has not seen the
/// matches there are now.
fn refuse_and_search_again(app: &mut Signex, why: Translatable) -> Task<Message> {
    crate::diagnostics::log_worded_warning(why.render_en_us());
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::replace(why));
    app.refresh_find_matches()
}

fn refuse_replace_while_path_op(
    app: &mut Signex,
    inputs: &super::project_scan::ScanInputs,
    wanted: &[PathBuf],
) -> bool {
    let sheets: Vec<&Path> = wanted
        .iter()
        .chain(&inputs.pages)
        .chain(std::iter::once(&inputs.root))
        .map(PathBuf::as_path)
        .collect();
    use signex_i18n::ids;
    let detail = match sheets.iter().find(|p| app.path_is_in_moving_project(p)) {
        Some(path) => Translatable::new(ids::NOTICE_REPLACE_PROJECT_MOVING)
            .arg("path", path.display().to_string()),
        None => match (app.document_state).refuse_project_wide_while_path_op(
            project_of_sheet_in_view(app),
            sheets,
            "read",
        ) {
            Ok(()) => return false,
            Err(e) => {
                Translatable::new(ids::NOTICE_REPLACE_REFUSED_WHY).arg("reason", e.to_string())
            }
        },
    };
    crate::diagnostics::log_warning(detail.render_en_us());
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::replace(detail));
    true
}

fn apply_project_replace(
    app: &mut Signex,
    generation: u64,
    result: &Result<ReplacePrep, String>,
) -> Task<Message> {
    // Only the live job's own answer counts; a stale one must not take
    // the job a newer Replace is waiting on.
    let find = &mut app.ui_state.find_replace;
    let job = match find.replace_job.take() {
        Some(job) if job.generation == generation => job,
        other => {
            find.replace_job = other;
            return Task::none();
        }
    };
    if generation != find.scan_generation {
        crate::diagnostics::log_info("Replace cancelled: the search changed.");
        return Task::none();
    }
    if let Some(why) = change_refusal(app, job.hold.as_deref()) {
        return refuse_and_search_again(app, why);
    }
    if job.epoch != app.document_state.documents_epoch || app.replace_sheets_held(&job) {
        crate::diagnostics::log_warning(
            "Replace cancelled: a document changed while the sheets were being read. \
                 Nothing was changed; run Replace All again.",
        );
        return app.refresh_find_matches();
    }
    if job.child_sheets != app.child_sheet_signature() {
        crate::diagnostics::log_worded_warning(
            "Replace cancelled: a sheet symbol was placed, removed or changed while the \
                 sheets were being read, so the designators' instances may differ. \
                 Nothing was changed; run Replace All again.",
        );
        return app.refresh_find_matches();
    }
    let prep = match result {
        Ok(prep) => prep,
        Err(why) => {
            crate::diagnostics::log_warning(why);
            return Task::none();
        }
    };
    app.replace_across_sheets(&job, prep);
    app.refresh_find_matches()
}

fn replace_sheets_held(app: &Signex, job: &ReplaceJob) -> bool {
    sheets_of(&job.matches).iter().any(|listed| {
        let path = app.resolve_held_spelling(listed.clone());
        !app.document_state.engines.contains_key(&path)
            && (app.document_state.document_saves.is_saving(&path)
                || app.refuse_while_path_op(&path, "replaced").is_err())
    })
}

fn replace_across_sheets(app: &mut Signex, job: &ReplaceJob, prep: &ReplacePrep) {
    // All or nothing: a sheet an extension's lease hook refuses (#3076)
    // refuses the whole replace, and its reason is in Messages.
    let sheets: Vec<PathBuf> = sheets_of(&job.matches)
        .into_iter()
        .map(|listed| app.resolve_held_spelling(listed))
        .collect();
    if app
        .refuse_if_any_leased(&sheets, crate::extension::EditKind::Edit)
        .is_some()
    {
        return;
    }
    let group = app.mint_undo_group();
    let project_dir = project_of_sheet_in_view(app).map(|p| p.dir().to_path_buf());
    let mut run = SheetGroupRun::new(group, REPLACE_RULES);
    let (mut replaced, mut left_alone) = (0usize, 0usize);

    for listed in sheets_of(&job.matches) {
        let path = app.resolve_held_spelling(listed.clone());
        if run.paths().any(|changed| changed == path) {
            continue;
        }
        if let Some((_, why)) = prep.unreadable.iter().find(|(p, _)| *p == listed) {
            crate::diagnostics::log_warning(format!(
                "Replace: skipped, {why}: {}",
                listed.display()
            ));
            continue;
        }
        let tabless = !app.document_state.engines.contains_key(&path);
        if tabless && !app.install_tabless_engine("Replace", &path, prep.loaded.get(&listed)) {
            continue;
        }
        let Some(engine) = app.document_state.engines.get(&path) else {
            continue;
        };
        if engine.document().unknown.newer_minor_source.is_some() {
            crate::diagnostics::log_warning(format!(
                "Replace: left unchanged, read-only (written by a newer Signex): {}",
                path.display()
            ));
            // Left tabless, it would own the path and shadow a later open.
            if tabless {
                app.abandon_parked_sheet(&path);
            }
            continue;
        }

        // A locked label or note is skipped and named, as the active
        // sheet's Replace does, instead of failing the whole run.
        let plan = live_replacement(engine, job, prep, &path, &listed);
        left_alone += plan.left_alone;
        crate::diagnostics::log_locked_skips(&plan.locked);
        match app.run_group_sheet(&mut run, "Replace", &path, tabless, plan.commands) {
            Ok(true) => replaced += plan.replaced,
            Ok(false) => {}
            Err(refused) => {
                crate::diagnostics::log_warning(format!(
                    "Replace stopped at {}; the {} sheet(s) already changed were put back. \
                         Nothing was replaced.",
                    shown_path(project_dir.as_deref(), &listed),
                    refused.put_back
                ));
                return;
            }
        }
    }

    app.finish_replace(run, replaced, project_dir.as_deref());
    if left_alone > 0 {
        crate::diagnostics::log_warning(format!(
            "Replace: {left_alone} result{} changed since the search and {} left alone.",
            if left_alone == 1 { "" } else { "s" },
            if left_alone == 1 { "was" } else { "were" },
        ));
    }
}

fn finish_replace(
    app: &mut Signex,
    run: SheetGroupRun,
    replaced: usize,
    project_dir: Option<&Path>,
) {
    let names: Vec<String> = run
        .paths()
        .map(|path| shown_path(project_dir, path))
        .collect();
    let recorded = UndoGroupSheets {
        kind: UndoGroupKind::Replace,
        ..Default::default()
    };
    app.land_group(run, recorded, false);
    app.refresh_panel_ctx();
    crate::diagnostics::log_info(if names.is_empty() {
        "Replaced 0 on 0 sheets".to_string()
    } else {
        format!(
            "Replaced {replaced} on {} sheet{}: {}",
            names.len(),
            if names.len() == 1 { "" } else { "s" },
            names.join(", ")
        )
    });
}

fn install_tabless_engine(
    app: &mut Signex,
    label: &str,
    path: &Path,
    loaded: Option<&signex_types::schematic::SchematicSheet>,
) -> bool {
    let Some(sheet) = loaded else {
        crate::diagnostics::log_warning(format!(
            "{label}: skipped, could not be read: {}",
            path.display()
        ));
        return false;
    };
    let mut sheet = sheet.clone();
    let read_hash = sheet.take_source_hash();
    crate::app::sheet_repairs::take_and_log(path, &mut sheet);
    match Engine::new_with_path(sheet, Some(path.to_path_buf()))
        .map(crate::app::engine_ids::with_app_ids)
    {
        Ok(engine) => {
            app.document_state.insert_engine(path.to_path_buf(), engine);
            app.settle_parked_sheet(path, read_hash);
            true
        }
        Err(error) => {
            crate::diagnostics::log_error(
                &format!("{label}: sheet {} could not be loaded", path.display()),
                &anyhow::Error::new(error),
            );
            false
        }
    }
}

/// The disk half: sheets no engine holds, plus a hierarchy built now.
fn prepare(inputs: &super::project_scan::ScanInputs, wanted: &[PathBuf]) -> ReplacePrep {
    let set = project_sheets::assemble_project_sheets_from(
        &inputs.open,
        &inputs.pages,
        &inputs.root,
        inputs.fold,
    );
    let hierarchy = build_sheet_hierarchy(
        &set.sheets,
        &set.unreadable,
        &inputs.root,
        &set.pages_outside_the_hierarchy,
        inputs.fold,
    );
    let loaded = wanted
        .iter()
        .filter(|p| !inputs.open.contains_key(*p))
        .filter_map(|p| set.sheets.get(p).map(|s| (p.clone(), s.clone())))
        .collect();
    ReplacePrep {
        hierarchy: Some(hierarchy),
        loaded,
        unreadable: set.unreadable,
    }
}

/// What `job` replaces on the sheet listed as `listed` and held at `path`:
/// the hits the user was shown there, found again in its live document with
/// the placements the prepared hierarchy gives it.
pub(super) fn live_replacement(
    engine: &Engine,
    job: &ReplaceJob,
    prep: &ReplacePrep,
    path: &Path,
    listed: &Path,
) -> SheetReplace {
    let shown: HashSet<HitKey> = job
        .matches
        .iter()
        .filter(|m| m.sheet.as_deref() == Some(listed))
        .map(|m| HitKey::of(&m.hit))
        .collect();
    let scope = designator_scope_of(prep.hierarchy.as_ref(), true, path);
    let with = Replacement {
        query: &job.find,
        text: &job.replacement,
    };
    replace_found_again(engine, &shown, with, &scope)
}

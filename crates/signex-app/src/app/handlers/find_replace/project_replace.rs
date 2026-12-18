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
//! - a sheet is looked up through `resolve_held_spelling`, so one file never
//!   ends up with two engines;
//! - a read-only or unreadable sheet is skipped and named in the Messages
//!   panel.

use signex_i18n::RenderTranslatable;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_engine::{Command, Engine};

use super::super::super::*;
use super::project_scan::{designator_scope_of, shown_path};
use crate::app::project_sheets;
use crate::app::sheet_hierarchy::build_sheet_hierarchy;
use crate::find_replace::{
    ChildSheetSignature, FindMatch, FindReplaceMsg, ReplaceJob, ReplacePrep,
};

/// Identity of a hit across a rescan: the item and the placement it was read at.
type HitKey = (signex_types::schematic::SelectedItem, Option<String>);

fn hit_key(hit: &signex_engine::FindHit) -> HitKey {
    (hit.item, hit.placement.as_ref().map(ToString::to_string))
}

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

/// One sheet a replace changed, before the whole run is committed.
pub(super) struct Applied {
    pub(super) path: PathBuf,
    /// The sheet had no engine and this run loaded one for it.
    pub(super) tabless: bool,
    pub(super) hits: usize,
    pub(super) patch: Option<signex_engine::DocumentPatch>,
}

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

    /// Put back every sheet in `applied`: pop the group's entry (it never
    /// reaches the redo stack) and drop the engines this run created. The
    /// replace's own batch already cleared each sheet's redo stack when it
    /// was recorded, so a rolled-back replace still costs the user the redo
    /// entries they had on those sheets.
    pub(super) fn roll_back_replace(
        &mut self,
        group: signex_engine::UndoGroupId,
        applied: &[Applied],
    ) {
        roll_back_replace(self, group, applied)
    }

    /// Every sheet applied: mark them unsaved, register the group, refresh
    /// the canvas and the cached netlist, and say what happened.
    fn commit_replace(
        &mut self,
        group: signex_engine::UndoGroupId,
        applied: Vec<Applied>,
        project_dir: Option<&Path>,
    ) {
        commit_replace(self, group, applied, project_dir)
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

    /// An engine loaded only to be edited, left clean and tabless, would own
    /// the path for the rest of the session and shadow a later open.
    pub(crate) fn drop_unchanged_tabless(&mut self, path: &Path, tabless: bool) {
        drop_unchanged_tabless(self, path, tabless)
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
    use signex_i18n::{Translatable, ids};
    let detail = match sheets.iter().find(|p| app.path_is_in_moving_project(p)) {
        Some(path) => Translatable::new(ids::NOTICE_REPLACE_PROJECT_MOVING)
            .arg("path", path.display().to_string()),
        None => match app.refuse_project_wide_while_path_op(sheets, "read") {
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
    let project_dir = app
        .document_state
        .active_document_project()
        .map(|p| p.dir().to_path_buf());
    let mut applied: Vec<Applied> = Vec::new();
    let mut left_alone = 0usize;

    for listed in sheets_of(&job.matches) {
        let path = app.resolve_held_spelling(listed.clone());
        if applied.iter().any(|a| a.path == path) {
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
        let Some(engine) = app.document_state.engines.get_mut(&path) else {
            continue;
        };
        if engine.document().unknown.newer_minor_source.is_some() {
            crate::diagnostics::log_warning(format!(
                "Replace: left unchanged, read-only (written by a newer Signex): {}",
                path.display()
            ));
            app.drop_unchanged_tabless(&path, tabless);
            continue;
        }

        // A locked label or note is skipped and named, as the active
        // sheet's Replace does, instead of failing the whole run.
        let (commands, hits, dropped, skipped) =
            live_replacement(engine, job, prep, &path, &listed);
        left_alone += dropped;
        crate::diagnostics::log_locked_skips(&skipped);
        let outcome = engine.execute_batch_grouped(commands, Some(group));
        crate::app::Signex::report_engine_warnings(engine, &app.ui_state.i18n);
        match outcome {
            Ok(result) if result.changed => applied.push(Applied {
                path,
                tabless,
                hits,
                patch: result.patch_pair.map(|pair| pair.document),
            }),
            Ok(_) => app.drop_unchanged_tabless(&path, tabless),
            Err(error) => {
                crate::diagnostics::log_error(
                    &format!("Replace failed on '{}'", path.display()),
                    &anyhow::Error::new(error),
                );
                app.drop_unchanged_tabless(&path, tabless);
                app.roll_back_replace(group, &applied);
                crate::diagnostics::log_warning(format!(
                    "Replace stopped at {}; the {} sheet(s) already changed were put back. \
                         Nothing was replaced.",
                    shown_path(project_dir.as_deref(), &listed),
                    applied.len()
                ));
                return;
            }
        }
    }

    app.commit_replace(group, applied, project_dir.as_deref());
    if left_alone > 0 {
        crate::diagnostics::log_warning(format!(
            "Replace: {left_alone} result{} changed since the search and {} left alone.",
            if left_alone == 1 { "" } else { "s" },
            if left_alone == 1 { "was" } else { "were" },
        ));
    }
}

fn roll_back_replace(app: &mut Signex, group: signex_engine::UndoGroupId, applied: &[Applied]) {
    for done in applied {
        if let Some(engine) = app.document_state.engines.get_mut(&done.path) {
            let discarded = engine.discard_undo_group_top(group);
            // A discard can leave a notice (typed drawing edit dropped).
            crate::app::Signex::report_engine_warnings(engine, &app.ui_state.i18n);
            if let Err(error) = discarded {
                crate::diagnostics::log_error(
                    &format!("Replace: could not put back '{}'", done.path.display()),
                    &anyhow::Error::new(error),
                );
            }
        }
        app.drop_unchanged_tabless(&done.path, done.tabless);
    }
}

fn commit_replace(
    app: &mut Signex,
    group: signex_engine::UndoGroupId,
    applied: Vec<Applied>,
    project_dir: Option<&Path>,
) {
    let active = app.document_state.active_path.clone();
    let mut recorded = crate::app::UndoGroupSheets {
        kind: crate::app::UndoGroupKind::Replace,
        ..Default::default()
    };
    let (mut active_patch, mut members) = (None, Vec::new());
    let mut replaced = 0usize;
    for done in &applied {
        replaced += done.hits;
        recorded.live.push(done.path.clone());
        if done.tabless {
            recorded.parked.push(done.path.clone());
        }
        if active.as_deref() == Some(done.path.as_path()) {
            active_patch = done.patch;
        } else {
            let patch = done.patch.unwrap_or(signex_engine::DocumentPatch::FULL);
            members.push((done.path.clone(), patch));
        }
    }
    let names: Vec<String> = applied
        .iter()
        .map(|a| shown_path(project_dir, &a.path))
        .collect();
    let run = crate::app::state::sheet_change::SheetRun {
        group,
        recorded,
        members,
        notes_edit: false,
    };
    app.finish_schematic_mutation(active_patch, Some(run), true, true);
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

fn drop_unchanged_tabless(app: &mut Signex, path: &Path, tabless: bool) {
    if tabless {
        app.abandon_parked_sheet(path);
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

/// The commands for the hits the user was shown on `listed`, found again in
/// the sheet's live document, and how many hits they replace and how many shown hits
/// are no longer there (or no longer match) and were left alone.
pub(super) fn live_replacement(
    engine: &Engine,
    job: &ReplaceJob,
    prep: &ReplacePrep,
    path: &Path,
    listed: &Path,
) -> (Vec<Command>, usize, usize, Vec<String>) {
    let shown: HashSet<HitKey> = job
        .matches
        .iter()
        .filter(|m| m.sheet.as_deref() == Some(listed))
        .map(|m| hit_key(&m.hit))
        .collect();
    let scope = designator_scope_of(prep.hierarchy.as_ref(), true, path);
    let document = engine.document();
    let mut commands = Vec::new();
    let mut hits = 0;
    let mut locked = Vec::new();
    let mut still_there: HashSet<HitKey> = HashSet::new();
    for hit in signex_engine::scan_sheet(document, &job.find, &scope) {
        let key = hit_key(&hit);
        if !shown.contains(&key) {
            continue;
        }
        // A hit whose rewrite is a no-op (already the replacement's
        // spelling) is done, not stale.
        still_there.insert(key);
        let mine = signex_engine::replace_commands(document, &hit, &job.find, &job.replacement);
        // A hit on a locked label or note is skipped and named, and not
        // counted as replaced.
        let (mine, skipped) = crate::app::core::locked_items::locked_items_pruned(engine, mine);
        locked.extend(skipped);
        if !mine.is_empty() {
            hits += 1;
            commands.extend(mine);
        }
    }
    locked.sort();
    locked.dedup();
    (
        commands,
        hits,
        shown.len().saturating_sub(still_there.len()),
        locked,
    )
}

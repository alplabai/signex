//! The project-wide annotate walk, shared by Annotate and (#1315) Re-prefix.
//! The sheets always come from a read worker (#859, #1756); nothing here reads
//! or writes disk. Unopened sheets are parked, unsaved (#2760).

use iced::Task;

use super::super::super::*;
use super::annotate::{PassFailed, annotate_unopened_in_memory};
use super::annotate_outcome::{HeldSheets, RunOutcome, SkipReason, SkippedSheet};
use super::annotated_project::NumberedSheets;
use crate::app::agent::Origin;

/// What one project-wide pass does: the engine mode, and (#1315) an optional
/// re-prefix map that makes the pass one Re-prefix to standard run.
pub(super) struct AnnotatePass<'a> {
    pub mode: signex_engine::AnnotateMode,
    /// Symbol uuid -> the prefix its part is re-issued under. Present means
    /// the pass always records ONE undo group, whatever the Annotate undo
    /// preference says: a re-prefix that undid sheet by sheet would leave the
    /// project half-converted.
    pub reprefix: Option<&'a std::collections::HashMap<uuid::Uuid, String>>,
    /// The pass's name in the Messages panel.
    pub label: &'static str,
    /// The sheet a `document` operand named (#2470), which takes the active
    /// sheet's place: it ends the walk order when the set does not hold it;
    /// `None`: the active sheet.
    pub anchor: Option<&'a std::path::Path>,
    /// Who asked for the run, for the words of a refusal.
    pub asker: &'a Origin,
}

impl Signex {
    /// Annotate the project `sheets` (read by a worker): one shared counter
    /// across every sheet, in the order `ordered_project_sheet_paths`
    /// defines. Open sheets are annotated in place; each unopened sheet loads
    /// into a parked engine, unsaved until the user saves (#2760).
    pub(super) fn apply_annotate(
        &mut self,
        mode: signex_engine::AnnotateMode,
        sheets: NumberedSheets,
        (anchor, asker): (Option<&std::path::Path>, &Origin),
    ) -> (RunOutcome, Task<Message>) {
        apply_annotate(self, mode, sheets, (anchor, asker))
    }

    /// Number `sheets` under `pass`, by the project they were read of, and
    /// say how it ended. Shared by Annotate and Re-prefix: each reaches it
    /// with sheets a worker read.
    pub(super) fn number_project(
        &mut self,
        pass: AnnotatePass<'_>,
        sheets: NumberedSheets,
    ) -> (RunOutcome, Task<Message>) {
        number_project(self, pass, sheets)
    }
}

/// The run was refused before any sheet changed; its notice says why.
fn refused(app: &Signex, label: &str) -> (RunOutcome, Task<Message>) {
    (RunOutcome::Refused(app.notice_line(label)), Task::none())
}

fn apply_annotate(
    app: &mut Signex,
    mode: signex_engine::AnnotateMode,
    sheets: NumberedSheets,
    (anchor, asker): (Option<&std::path::Path>, &Origin),
) -> (RunOutcome, Task<Message>) {
    app.number_project(
        AnnotatePass {
            mode,
            reprefix: None,
            label: "Annotate",
            anchor,
            asker,
        },
        sheets,
    )
}

fn number_project(
    app: &mut Signex,
    pass: AnnotatePass<'_>,
    sheets: NumberedSheets,
) -> (RunOutcome, Task<Message>) {
    let AnnotatePass {
        mode,
        reprefix,
        label,
        anchor,
        asker,
    } = pass;
    let NumberedSheets {
        project,
        set: project_set,
        ..
    } = sheets;
    // Designators before the pass, to tell afterwards which symbols it
    // renumbered.
    let before: std::collections::HashMap<_, std::collections::HashMap<uuid::Uuid, String>> = app
        .document_state
        .engines
        .iter()
        .map(|(path, engine)| {
            let refs = (engine.document().symbols.iter())
                .map(|s| (s.uuid, s.reference.clone()))
                .collect();
            (path.clone(), refs)
        })
        .collect();
    // Every sheet the counter must cover - cached tabs, unopened sheets
    // and the active engine alike - in the ONE order
    // `ordered_project_sheet_paths` defines. The preview walks the same
    // order over the same set, and numbers a sheet file placed more than
    // once per placement as this pass does, so the number it promises for
    // a sheet is the number this pass assigns it (#435, #1919).
    let active_path = app.sheet_in_view().map(std::path::Path::to_path_buf);
    let ordered_paths = crate::app::project_sheets::ordered_project_sheet_paths(
        &project_set,
        anchor.or(active_path.as_deref()),
    );
    // Sheets the Annotate dialog unticked (#75) stay as they are: their
    // symbols act as locked, so their designators keep their numbers in
    // the counter. Re-prefix always covers the whole project.
    let unticked = if reprefix.is_none() {
        app.annotate_unticked_sheets()
    } else {
        Default::default()
    };
    let locked = super::annotate_preview::rows::with_unticked_locked(
        &app.ui_state.annotate_locked,
        &unticked,
        ordered_paths.iter().map(|path| {
            let symbols = (app.document_state.engines.get(path))
                .map(|engine| engine.document().symbols.as_slice())
                .or_else(|| project_set.sheets.get(path).map(|s| s.symbols.as_slice()))
                .unwrap_or(&[]);
            (path.as_path(), symbols)
        }),
    );
    let in_run: Vec<std::path::PathBuf> = (ordered_paths.iter())
        .filter(|path| !unticked.contains(*path))
        .cloned()
        .collect();
    let held = HeldSheets::of(app, &project_set);
    let resets = reprefix.is_none()
        && matches!(
            mode,
            signex_engine::AnnotateMode::ResetOnly | signex_engine::AnnotateMode::ResetAndRenumber
        );
    // A Reset & Renumber that skipped a sheet would number around the
    // designators that sheet keeps and could collide with them (#1753).
    if reprefix.is_none()
        && matches!(mode, signex_engine::AnnotateMode::ResetAndRenumber)
        && app.refuse_reset_that_skips((label, asker), &project_set, &in_run, &held)
    {
        return refused(app, label);
    }
    // Reset All numbers nothing, but one undo must still cover the whole
    // project, so a sheet it cannot reach refuses it too (#2760). A
    // read-only sheet stays skipped and named, as it cannot change.
    if reprefix.is_none()
        && matches!(mode, signex_engine::AnnotateMode::ResetOnly)
        && app.refuse_reset_all_that_skips((label, asker), &project_set, &in_run)
    {
        return refused(app, label);
    }
    // A re-prefix or reset that left one sheet out would split a prefix
    // or a part; Incremental still skips a sheet it cannot change.
    let all_or_nothing = reprefix.is_some() || resets;
    let numbered: Vec<std::path::PathBuf> = (in_run.iter())
        .filter(|path| !held.contains(path))
        .cloned()
        .collect();
    let super::annotate_placements::Walked {
        parts,
        seed: mut next_by_prefix,
        first_unit,
        placements,
        blocks,
        sheet_prefixes,
    } = app.walk_project(
        project.and_then(|id| app.document_state.project_by_id(id)),
        &project_set,
        &ordered_paths,
        &locked,
        resets,
        &numbered,
    );
    // A page scheme that cannot give every page a block of its own
    // refuses the run before any sheet changes (#1292).
    let blocks = match blocks {
        Ok(blocks) => blocks,
        Err(why) => {
            app.refuse_run(label, &format!("{why}. Nothing was changed"));
            return refused(app, label);
        }
    };
    let mut assigned: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    let mut any_active_changed = false;
    let mut any_cached_changed = false;
    // One project-wide undo step per run, unless the project (or, when
    // it has no choice of its own, the preference) asks for one per
    // sheet (#1692). Which sheets it touched is filled in below.
    let undo_group = (reprefix.is_some()
        || app.annotate_undo_of(project.and_then(|id| app.document_state.project_by_id(id)))
            == crate::annotate_undo::AnnotateUndo::Project)
        .then(|| app.mint_undo_group());
    let mut touched_sheets = crate::app::UndoGroupSheets {
        kind: if reprefix.is_some() {
            crate::app::UndoGroupKind::Reprefix
        } else {
            crate::app::UndoGroupKind::Annotate
        },
        ..Default::default()
    };
    for (path, why) in &project_set.unreadable {
        crate::diagnostics::log_info(format!("Annotate: sheet '{}' {why}", path.display()));
    }
    // Re-prefix and Reset are all or nothing: a sheet that fails undoes
    // the rest, so no project is left half done. That sheet with why, the
    // sheets any other run leaves as they are, and what a failure puts back:
    let mut failed: Option<String> = None;
    let mut skipped: Vec<SkippedSheet> = Vec::new();
    let mut parked_here: std::collections::HashSet<std::path::PathBuf> = Default::default();
    let mut newly_dirty: Vec<std::path::PathBuf> = Vec::new();
    let active_was_clean =
        (active_path.as_deref()).is_some_and(|path| !app.document_state.is_document_dirty(path));
    for (sheet, path) in ordered_paths.iter().enumerate() {
        let scope = signex_engine::AnnotateScope {
            parts: &parts,
            sheet: first_unit[sheet],
            locked: &locked,
            undo_group,
            reprefix,
            placements: &placements[sheet],
            blocks: blocks.as_ref(),
            sheet_prefixes: sheet_prefixes.as_ref(),
        };
        // Left out by the person, so not a sheet the run skipped.
        if unticked.contains(path) {
            continue;
        }
        if let Some(reason) = held.reason(path) {
            skipped.push(SkippedSheet::new(path, reason));
            continue;
        }
        if active_path.as_deref() == Some(path.as_path()) {
            // The active engine — run through the raw engine method (not
            // Command) so it shares the same counter. That also means it
            // cannot go through the mutation gateway, so the dirty flag
            // is set by hand once the whole pass is done (#585).
            let outcome = app.document_state.active_engine_mut().map(|engine| {
                engine.annotate_in_project(mode, &mut next_by_prefix, scope, &mut assigned)
            });
            match outcome {
                Some(Ok(true)) => {
                    any_active_changed = true;
                    touched_sheets.live.push(path.clone());
                }
                Some(Err(error)) => {
                    let error = anyhow::Error::new(error);
                    crate::diagnostics::log_error("Annotate failed on the active sheet", &error);
                    if all_or_nothing {
                        failed = Some(format!("{}: {error}", path.display()));
                        break;
                    }
                    skipped.push(SkippedSheet::new(path, SkipReason::Failed));
                }
                Some(Ok(false)) | None => {}
            }
            continue;
        }
        if app.document_state.engines.contains_key(path) {
            // A live engine that is not the active one: a cached tab, or
            // a dirty sheet whose tab was closed and whose engine is
            // parked (#669). Either way the engine is the document, so
            // annotate it in memory and leave it dirty for the user to
            // save — never write it behind their back.
            let result = app.document_state.engines.get_mut(path).map(|engine| {
                engine.annotate_in_project(mode, &mut next_by_prefix, scope, &mut assigned)
            });
            match result {
                Some(Ok(true)) => {
                    if !app.document_state.is_document_dirty(path) {
                        newly_dirty.push(path.clone());
                    }
                    app.document_state.mark_document_dirty(path);
                    any_cached_changed = true;
                    touched_sheets.live.push(path.clone());
                }
                Some(Err(error)) => {
                    let error = anyhow::Error::new(error);
                    crate::diagnostics::log_error(
                        &format!("Annotate failed on '{}'", path.display()),
                        &error,
                    );
                    if all_or_nothing {
                        failed = Some(format!("{}: {error}", path.display()));
                        break;
                    }
                    skipped.push(SkippedSheet::new(path, SkipReason::Failed));
                }
                Some(Ok(false)) | None => {}
            }
            continue;
        }
        // A project sheet with no engine: numbered with the shared counter
        // so designators stay unique project-wide, and loaded into a parked
        // engine, dirty and unsaved, in the same undo group as every other
        // sheet. Nothing is written behind the user's back (#669, #2760).
        let Some(mut document) = project_set.sheets.get(path).cloned() else {
            continue;
        };
        if let Some(why) = app.unopened_write_blocked("Annotate", path) {
            if all_or_nothing {
                failed = Some(format!("{}: {why}", path.display()));
                break;
            }
            skipped.push(SkippedSheet::new(path, SkipReason::Busy));
            continue;
        }
        let read_hash = document.take_source_hash();
        match annotate_unopened_in_memory(
            document,
            path,
            mode,
            &mut next_by_prefix,
            scope,
            &mut assigned,
        ) {
            Ok(Some(engine)) => {
                app.document_state.insert_engine(path.clone(), engine);
                app.settle_parked_sheet(path, read_hash);
                parked_here.insert(path.clone());
                newly_dirty.push(path.clone());
                app.document_state.mark_document_dirty(path);
                any_cached_changed = true;
                touched_sheets.live.push(path.clone());
            }
            Ok(None) => {}
            Err(PassFailed(why)) => {
                if all_or_nothing {
                    failed = Some(format!("{}: {why}", path.display()));
                    break;
                }
                skipped.push(SkippedSheet::new(path, SkipReason::Failed));
            }
        }
    }
    if let Some(why) = failed {
        let taken_back = app.roll_back_run(
            undo_group,
            &touched_sheets.live,
            &parked_here,
            &newly_dirty,
            label,
        );
        let line = format!("{taken_back} The sheet that failed is {why}");
        return (RunOutcome::RolledBack(line), Task::none());
    }
    app.warn_mixed_after_renumbering(&before);
    // Windows and tile panes on the other annotated sheets follow; the
    // engine method reports no patch, so they are redrawn whole.
    for path in &touched_sheets.live {
        if active_path.as_deref() != Some(path.as_path()) {
            app.repaint_member_sheet(path, signex_engine::DocumentPatch::FULL);
        }
    }
    let changed_sheets = touched_sheets.live.len();
    touched_sheets.parked = parked_here.iter().cloned().collect();
    touched_sheets.clean_before = newly_dirty;
    if any_active_changed && active_was_clean {
        touched_sheets.clean_before.extend(active_path.clone());
    }
    if let Some(group) = undo_group {
        app.set_undo_group_sheets(group, touched_sheets);
    }
    // The active engine was annotated through a non-`Command` method, so
    // nothing has marked it dirty. Without this the quit guard sees a
    // clean workspace and the annotation goes out with the process
    // (#585). Cached tabs already did their own bookkeeping above.
    if any_active_changed {
        app.mark_active_document_dirty();
    }
    // Force a render + panel refresh as if a command had fired. An
    // unchanged active sheet kept its revision, so SYMBOLS would describe
    // whatever edit last moved it, not this run: redraw it whole.
    app.interaction_state
        .active_canvas_mut()
        .clear_content_cache();
    app.sync_canvas_from_visible_schematic(if any_active_changed {
        crate::schematic_runtime::RenderInvalidation::SYMBOLS
    } else {
        crate::schematic_runtime::RenderInvalidation::FULL
    });
    app.update_selection_info();
    if any_cached_changed || app.document_state.has_active_engine() {
        app.refresh_panel_ctx();
    }

    app.ui_state.annotate_reset_confirm = false;
    if reprefix.is_some() {
        crate::diagnostics::log_info(format!(
            "{label}: re-issued designators on {changed_sheets} sheet(s)",
        ));
    } else {
        crate::diagnostics::log_info(format!(
            "{label}: changed {changed_sheets} sheet(s) in memory ({mode:?}); nothing is \
                 written until you save",
        ));
    }
    let left = held.without(&unticked);
    app.report_held_skipped(label, &left);
    let notice = (!left.is_empty()).then(|| app.notice_line(label));
    (RunOutcome::Ran { skipped, notice }, Task::none())
}

impl Signex {
    /// A sheet of an all-or-nothing run failed: undo every sheet already
    /// changed (the pass's own entry is on top of each history) and forget the
    /// sheets it parked, so the project is exactly as it was. `group` is `None`
    /// for a run under the per-sheet Annotate undo setting. The line for
    /// Messages comes back too.
    pub(super) fn roll_back_run(
        &mut self,
        group: Option<signex_engine::UndoGroupId>,
        touched: &[std::path::PathBuf],
        parked: &std::collections::HashSet<std::path::PathBuf>,
        newly_dirty: &[std::path::PathBuf],
        label: &str,
    ) -> String {
        roll_back_run(self, group, touched, parked, newly_dirty, label)
    }
}

fn roll_back_run(
    app: &mut Signex,
    group: Option<signex_engine::UndoGroupId>,
    touched: &[std::path::PathBuf],
    parked: &std::collections::HashSet<std::path::PathBuf>,
    newly_dirty: &[std::path::PathBuf],
    label: &str,
) -> String {
    let mut not_rolled_back = std::collections::HashSet::new();
    for path in touched {
        if parked.contains(path) {
            app.abandon_parked_sheet(path);
        } else if let Some(engine) = app.document_state.engines.get_mut(path) {
            // Discarded, not undone: an undo would leave the half run on
            // the redo stack for Ctrl+Y to bring back. No library drift
            // check: a take-back of the same call is not a Step.
            let discarded = match group {
                Some(group) => engine.discard_undo_group_top(group),
                None => engine.discard_undo_top(),
            };
            // A discard can leave a notice (typed drawing edit dropped).
            Signex::report_engine_warnings(engine, &app.ui_state.i18n);
            match discarded {
                Ok(Some(_)) => {}
                // The run is still in the sheet: it must stay dirty.
                Ok(None) => {
                    not_rolled_back.insert(path.clone());
                }
                Err(error) => {
                    not_rolled_back.insert(path.clone());
                    crate::diagnostics::log_error(
                        &format!("{label}: could not undo '{}'", path.display()),
                        &anyhow::Error::new(error),
                    );
                }
            }
        }
    }
    for path in newly_dirty {
        if !not_rolled_back.contains(path) {
            app.document_state.clear_document_dirty(path);
        }
    }
    // The message below says these sheets stay unsaved: make that true.
    // The active sheet is in no `newly_dirty` (the pass marks it only
    // after it succeeds), so without this it would read clean.
    for path in &not_rolled_back {
        if app.sheet_in_view() == Some(path.as_path()) {
            app.mark_active_document_dirty();
        } else {
            app.document_state.mark_document_dirty(path);
        }
    }
    let line = if not_rolled_back.is_empty() {
        format!(
            "{label}: a sheet could not be changed, so the whole run was undone and \
                 nothing was changed. Any redo history the touched sheets had before the run \
                 is gone."
        )
    } else {
        let mut names: Vec<String> = not_rolled_back
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        names.sort();
        format!(
            "{label}: a sheet could not be changed and the run could not be undone on: \
                 {}. Those sheets keep the run's changes and stay unsaved; undo them by hand.",
            names.join(", ")
        )
    };
    crate::diagnostics::log_warning(line.clone());
    // The active sheet may have been rolled back or never touched; only
    // a whole redraw is right for both.
    app.interaction_state
        .active_canvas_mut()
        .clear_content_cache();
    app.sync_canvas_from_visible_schematic(crate::schematic_runtime::RenderInvalidation::FULL);
    app.update_selection_info();
    app.refresh_panel_ctx();
    line
}

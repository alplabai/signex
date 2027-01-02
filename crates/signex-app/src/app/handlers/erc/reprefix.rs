//! Re-prefix to standard (#1315): the `update` half.
//!
//! The Annotate dialog's button asks the libraries off-thread (a `Task`) for
//! the class and prefix override of every row of every mounted library. The
//! answer carries a generation token and the project it was asked for; when
//! it lands, the plan is made against the state of THAT moment and shown in a
//! confirm. Confirm re-plans against the state of ITS moment and runs the plan
//! as one Incremental annotate pass with a re-prefix map: one undo group
//! across every sheet, with unopened sheets parked dirty and unsaved.
//!
//! Neither step reads a sheet in `update` (#1756): both ask a worker for the
//! project's sheets first, see `reprefix_job`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_types::designator::DesignatorStandard;

use super::super::super::*;
use super::annotate::read_only_sheets;
use super::annotate_job::PassKind;
use super::annotate_settled;
use super::annotated_project::project_in_view;
use super::reprefix_plan::{
    PartChange, PlanInput, PlanSheet, ReprefixPlan, SkipReason, plan_reprefix,
};
use crate::library::reprefix_lookup::{ReprefixLookup, ReprefixLookupJob};

pub(super) const LABEL: &str = "Re-prefix to standard";
/// Parts named per Messages line; the rest are counted, not dropped silently.
const NAMED_PER_LINE: usize = 40;

impl Signex {
    /// The `.snxprj` path of the active project: the identity a lookup
    /// result is checked against.
    pub(super) fn active_project_path(&self) -> Option<PathBuf> {
        active_project_path(self)
    }

    /// The project's standard, or `None` after saying why there is none.
    pub(super) fn reprefix_standard(&self) -> Option<DesignatorStandard> {
        reprefix_standard(self)
    }

    /// The Annotate dialog's "Re-prefix to standard" button.
    pub(crate) fn handle_reprefix_pressed(&mut self) -> Task<Message> {
        handle_reprefix_pressed(self)
    }

    /// Make every in-flight lookup and any open confirm stale. A confirm that
    /// was showing in its own window has that window closed by
    /// [`Self::drain_reprefix_window_close`].
    pub(crate) fn invalidate_reprefix(&mut self) {
        invalidate_reprefix(self)
    }

    /// Close the confirm's detached window when its confirm was dropped.
    pub(crate) fn drain_reprefix_window_close(&mut self) -> Task<Message> {
        drain_reprefix_window_close(self)
    }

    /// The libraries answered. Plan against the current state and show it.
    pub(crate) fn handle_reprefix_rows_resolved(
        &mut self,
        generation: u64,
        result: &Result<ReprefixLookup, String>,
    ) -> Task<Message> {
        handle_reprefix_rows_resolved(self, generation, result)
    }

    /// Cancel or Esc on the confirm: nothing changes.
    pub(crate) fn handle_reprefix_cancelled(&mut self) -> Task<Message> {
        handle_reprefix_cancelled(self)
    }

    /// Confirm: re-plan against the state of now, and apply it unless it no
    /// longer matches what the user was shown.
    pub(crate) fn handle_reprefix_confirmed(&mut self) -> Task<Message> {
        handle_reprefix_confirmed(self)
    }

    /// The sheets of the newest undo group, when its run recorded any.
    pub(super) fn last_undo_group_record(&self) -> Option<&crate::app::UndoGroupSheets> {
        last_undo_group_record(self)
    }

    /// Say where Ctrl+Z undoes the run: only on the sheets it changed. When the
    /// active sheet is not one of them (it had nothing to re-prefix), Ctrl+Z
    /// there would undo an unrelated edit, so the user is told to switch first.
    pub(super) fn report_undo_sheets(&self) {
        report_undo_sheets(self)
    }

    /// Name every part whose units ended up under different prefixes (a sheet
    /// that failed mid-pass is rolled back whole, and its parts are then only
    /// half converted).
    pub(super) fn report_split_parts(&self, changes: &[PartChange]) {
        report_split_parts(self, changes)
    }

    /// The plan over the project as it is now.
    pub(super) fn plan_for(
        &self,
        standard: DesignatorStandard,
        lookup: &ReprefixLookup,
        set: &crate::app::project_sheets::ProjectSheetSet,
    ) -> ReprefixPlan {
        plan_for(self, standard, lookup, set)
    }
}

fn active_project_path(app: &Signex) -> Option<PathBuf> {
    project_in_view(app).map(|p| p.path.clone())
}

fn reprefix_standard(app: &Signex) -> Option<DesignatorStandard> {
    let project = project_in_view(app);
    if project.is_some_and(|p| p.data.has_unreadable_annotation()) {
        crate::diagnostics::log_warning(format!(
            "{LABEL}: the designator standard of this project cannot be read by this \
                 version of Signex, so nothing was re-prefixed."
        ));
        return None;
    }
    let standard = project.and_then(|p| p.data.designator_standard());
    if standard.is_none() {
        crate::diagnostics::log_warning(format!(
            "{LABEL}: the project follows no designator standard. Pick one in Project \
                 Options first."
        ));
    }
    standard
}

fn handle_reprefix_pressed(app: &mut Signex) -> Task<Message> {
    if app.reprefix_standard().is_none() {
        return Task::none();
    }
    // A newer request replaces whatever is open or in flight.
    app.invalidate_reprefix();
    let close_old = app.drain_reprefix_window_close();
    let job = ReprefixLookupJob {
        generation: app.ui_state.reprefix_generation,
        project: app.active_project_path(),
        libs: app.mounted_libraries(),
    };
    let generation = job.generation;
    let lookup = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || job.run())
                .await
                .map_err(|e| format!("{LABEL}: the library lookup failed: {e}"))
        },
        move |result| {
            Message::Annotate(AnnotateMsg::ReprefixRowsResolved {
                generation,
                result: Arc::new(result),
            })
        },
    );
    Task::batch([close_old, lookup])
}

fn invalidate_reprefix(app: &mut Signex) {
    app.ui_state.reprefix_generation += 1;
    if app.ui_state.reprefix_confirm.take().is_some() {
        app.ui_state.reprefix_window_close_pending = true;
    }
}

fn drain_reprefix_window_close(app: &mut Signex) -> Task<Message> {
    if std::mem::take(&mut app.ui_state.reprefix_window_close_pending) {
        app.close_detached_modal(super::super::super::state::ModalId::ReprefixConfirm)
    } else {
        Task::none()
    }
}

fn handle_reprefix_rows_resolved(
    app: &mut Signex,
    generation: u64,
    result: &Result<ReprefixLookup, String>,
) -> Task<Message> {
    if generation != app.ui_state.reprefix_generation {
        crate::diagnostics::log_info(format!(
            "{LABEL}: a library lookup was dropped because a newer request replaced it."
        ));
        return Task::none();
    }
    let lookup = match result {
        Ok(lookup) => lookup,
        Err(problem) => {
            crate::diagnostics::log_warning(problem);
            return Task::none();
        }
    };
    if lookup.project != app.active_project_path() {
        crate::diagnostics::log_warning(format!(
            "{LABEL}: a library lookup for another project was dropped; press the button \
                 again in this project."
        ));
        return Task::none();
    }
    for problem in &lookup.problems {
        crate::diagnostics::log_warning(problem);
    }
    if app.reprefix_standard().is_none() {
        return Task::none();
    }
    // The plan needs the project's sheets: a worker reads them.
    app.start_reprefix_plan_read(generation, Arc::new(lookup.clone()))
}

fn handle_reprefix_cancelled(app: &mut Signex) -> Task<Message> {
    if app.ui_state.reprefix_confirm.take().is_some() {
        crate::diagnostics::log_info(format!("{LABEL}: cancelled, nothing was changed."));
    }
    app.close_detached_modal(super::super::super::state::ModalId::ReprefixConfirm)
}

fn handle_reprefix_confirmed(app: &mut Signex) -> Task<Message> {
    // A run already going would refuse this one: keep the list open so
    // Confirm can be pressed again, rather than discarding it.
    if app.ui_state.reprefix_confirm.is_some() && app.ui_state.annotate_runs.is_running() {
        app.refuse_run(
            LABEL,
            "another Annotate or Reset Duplicate Designators run is still going. \
                 Press Confirm again once it has finished.",
        );
        return Task::none();
    }
    let Some(confirm) = app.ui_state.reprefix_confirm.take() else {
        return Task::none();
    };
    let close = app.close_detached_modal(super::super::super::state::ModalId::ReprefixConfirm);
    if confirm.generation != app.ui_state.reprefix_generation
        || confirm.project != app.active_project_path()
    {
        crate::diagnostics::log_warning(format!(
            "{LABEL}: the request is out of date (the project or the dialog changed); \
                 nothing was re-prefixed. Press the button again."
        ));
        return close;
    }
    if app.reprefix_standard().is_none() {
        return close;
    }
    // The sheets are read, re-planned and applied by `apply_reprefix` once
    // the worker answers.
    let hold = confirm.hold.clone();
    let run = annotate_settled::start_shown_run(app, PassKind::Reprefix, Some(confirm), hold);
    Task::batch([close, run])
}

fn last_undo_group_record(app: &Signex) -> Option<&crate::app::UndoGroupSheets> {
    let last = app.document_state.next_undo_group.checked_sub(1)?;
    app.document_state
        .undo_groups
        .get(&signex_engine::UndoGroupId::new(last))
}

fn report_undo_sheets(app: &Signex) {
    let Some(record) = app.last_undo_group_record() else {
        return;
    };
    let names: Vec<String> = record
        .live
        .iter()
        .map(|p| crate::app::state::sheet_refs::file_label(p))
        .collect();
    crate::diagnostics::log_info(format!(
        "{LABEL}: {} on any of these sheets undoes the whole run: {}.",
        crate::keymap::shown("Mod+Z"),
        crate::app::state::sheet_refs::bounded_names(&names)
    ));
    let active = app.sheet_in_view();
    if active.is_some_and(|a| !record.live.iter().any(|p| p == a)) {
        crate::diagnostics::log_warning(format!(
            "{LABEL}: the active sheet had nothing to re-prefix, so {} here undoes \
                 your previous edit, not the run. Open or switch to one of the sheets above to undo it.",
            crate::keymap::shown("Mod+Z")
        ));
    }
}

fn report_split_parts(app: &Signex, changes: &[PartChange]) {
    let by_uuid: std::collections::HashMap<uuid::Uuid, &str> = app
        .document_state
        .engines
        .values()
        .flat_map(|engine| engine.document().symbols.iter())
        .map(|s| (s.uuid, s.reference.as_str()))
        .collect();
    for change in changes {
        let prefixes: std::collections::BTreeSet<&str> = change
            .units
            .iter()
            .filter_map(|u| by_uuid.get(u))
            .map(|r| signex_types::designator::alphabetic_prefix(r))
            .collect();
        if prefixes.len() > 1 {
            crate::diagnostics::log_warning(format!(
                "{LABEL}: part {} was left with units under different prefixes ({}). \
                     Undo the re-prefix, or fix its units by hand.",
                change.reference,
                prefixes.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
    }
}

fn plan_for(
    app: &Signex,
    standard: DesignatorStandard,
    lookup: &ReprefixLookup,
    set: &crate::app::project_sheets::ProjectSheetSet,
) -> ReprefixPlan {
    let mut read_only = read_only_sheets(&app.document_state, set);
    read_only.extend(app.leased_sheets(set.sheets.keys()));
    let ordered: Vec<PathBuf> =
        crate::app::project_sheets::ordered_project_sheet_paths(set, app.sheet_in_view());
    let no_lib_symbols = std::collections::HashMap::new();
    let sheets: Vec<PlanSheet<'_>> = ordered
        .iter()
        .map(|path| {
            let document = app
                .document_state
                .engines
                .get(path)
                .map(|engine| engine.document())
                .or_else(|| set.sheets.get(path));
            PlanSheet {
                symbols: document.map_or(&[][..], |d| d.symbols.as_slice()),
                lib_symbols: document.map_or(&no_lib_symbols, |d| &d.lib_symbols),
                read_only: read_only.contains(path),
            }
        })
        .collect();
    // Under the sheet prefix scheme only (#3458): its stored prefixes.
    let project = project_in_view(app);
    let prefixes =
        super::annotate_sheet_prefix::StoredSheetPrefixes::of(project).map(|stored| stored.known());
    plan_reprefix(&PlanInput {
        standard,
        sheets: &sheets,
        lookup,
        locked: &app.ui_state.annotate_locked,
        order: app.ui_state.annotate_order,
        sheet_prefixes: prefixes.as_ref(),
    })
}

/// Everything a plan found that the user must hear about: refused overrides,
/// one line per skip reason, and the counts.
pub(super) fn report_plan(plan: &ReprefixPlan) {
    for invalid in plan.invalid_overrides.values() {
        crate::diagnostics::log_warning(format!(
            "{LABEL}: the designator prefix override {:?} of library row {} is ignored: {}.",
            invalid.raw, invalid.internal_pn, invalid.why
        ));
    }
    let mut by_reason: BTreeMap<SkipReason, Vec<&str>> = BTreeMap::new();
    for skipped in &plan.skipped {
        by_reason
            .entry(skipped.reason)
            .or_default()
            .push(&skipped.reference);
    }
    for (reason, mut names) in by_reason {
        names.sort_unstable();
        let total = names.len();
        let shown = names
            .iter()
            .take(NAMED_PER_LINE)
            .copied()
            .collect::<Vec<_>>();
        let more = if total > shown.len() {
            format!(" and {} more", total - shown.len())
        } else {
            String::new()
        };
        crate::diagnostics::log_warning(format!(
            "{LABEL}: {total} part(s) {}, left unchanged: {}{more}.",
            reason.heading(),
            shown.join(", ")
        ));
    }
    crate::diagnostics::log_info(format!(
        "{LABEL}: {} part(s) to re-issue, {} already on the standard's prefix.",
        plan.changes.len(),
        plan.parts_conforming
    ));
}

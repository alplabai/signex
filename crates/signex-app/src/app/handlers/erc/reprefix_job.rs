//! Re-prefix to standard without sheet reads in `update` (#1756).
//!
//! Policy: see docs/architecture/path-ops.md, "Re-prefix to standard".

use std::sync::Arc;

use iced::Task;

use super::super::super::*;
use super::annotate_job::{PassKind, ReadStage, Refused, SheetsRead};
use super::annotate_pass::AnnotatePass;
use super::reprefix::{LABEL, report_plan};
use super::reprefix_confirm::ReprefixConfirm;
use crate::app::project_sheets::ProjectSheetSet;
use crate::library::reprefix_lookup::ReprefixLookup;

/// What the plan-stage worker found, with the state it was asked under.
#[derive(Debug)]
pub struct ReprefixSheets {
    lookup: Arc<ReprefixLookup>,
    stage: ReadStage,
    sheets: Result<SheetsRead, String>,
}

impl Signex {
    /// Read the project's sheets on a worker; the plan is made when they arrive.
    pub(super) fn start_reprefix_plan_read(
        &mut self,
        generation: u64,
        lookup: Arc<ReprefixLookup>,
    ) -> Task<Message> {
        start_reprefix_plan_read(self, generation, lookup)
    }

    /// The plan-stage read arrived: plan over it and show the confirm, or say
    /// why nothing is shown.
    pub(crate) fn handle_reprefix_sheets_read(
        &mut self,
        generation: u64,
        landed: &ReprefixSheets,
    ) -> Task<Message> {
        handle_reprefix_sheets_read(self, generation, landed)
    }

    /// The apply-stage read arrived (through the Annotate run): re-plan over
    /// the sheets and apply the plan unless it no longer matches what the user
    /// was shown.
    pub(super) fn apply_reprefix(
        &mut self,
        confirm: ReprefixConfirm,
        set: ProjectSheetSet,
    ) -> Task<Message> {
        apply_reprefix(self, confirm, set)
    }

    /// Accept a read for planning: still current, every sheet readable.
    /// `None` after saying why not.
    fn reprefix_set(
        &mut self,
        stage: &ReadStage,
        sheets: &Result<SheetsRead, String>,
    ) -> Option<ProjectSheetSet> {
        reprefix_set(self, stage, sheets)
    }

    /// A sheet that exists but cannot be read would be left out of the plan
    /// and split its parts across two prefixes: refuse the whole run, naming
    /// it. True when refused.
    fn refuse_unreadable(&mut self, set: &ProjectSheetSet) -> bool {
        refuse_unreadable(self, set)
    }
}

fn start_reprefix_plan_read(
    app: &mut Signex,
    generation: u64,
    lookup: Arc<ReprefixLookup>,
) -> Task<Message> {
    let Some((stage, plan)) = app.capture_sheet_read() else {
        crate::diagnostics::log_info(format!("{LABEL}: no sheet is open, nothing to do"));
        return Task::none();
    };
    let run = app.run_folders().cloned();
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || SheetsRead::assemble(&plan, run.as_ref())),
        move |sheets| {
            Message::Annotate(AnnotateMsg::ReprefixSheetsRead {
                generation,
                result: Arc::new(ReprefixSheets {
                    lookup,
                    stage,
                    sheets,
                }),
            })
        },
    )
}

fn handle_reprefix_sheets_read(
    app: &mut Signex,
    generation: u64,
    landed: &ReprefixSheets,
) -> Task<Message> {
    if generation != app.ui_state.reprefix_generation {
        crate::diagnostics::log_info(format!(
            "{LABEL}: a sheet read was dropped because a newer request replaced it."
        ));
        return Task::none();
    }
    if landed.lookup.project != app.active_project_path() {
        crate::diagnostics::log_warning(format!(
            "{LABEL}: a sheet read for another project was dropped; press the button again \
                 in this project."
        ));
        return Task::none();
    }
    let Some(standard) = app.reprefix_standard() else {
        return Task::none();
    };
    let Some(set) = app.reprefix_set(&landed.stage, &landed.sheets) else {
        return Task::none();
    };
    let plan = app.plan_for(standard, &landed.lookup, &set);
    report_plan(&plan);
    if plan.changes.is_empty() {
        return Task::none();
    }
    app.ui_state.reprefix_confirm = Some(ReprefixConfirm::from_plan(
        generation,
        landed.lookup.project.clone(),
        landed.lookup.clone(),
        standard,
        &plan,
    ));
    app.handle_detach_modal(super::super::super::state::ModalId::ReprefixConfirm)
}

fn apply_reprefix(
    app: &mut Signex,
    confirm: ReprefixConfirm,
    set: ProjectSheetSet,
) -> Task<Message> {
    if confirm.generation != app.ui_state.reprefix_generation
        || confirm.project != app.active_project_path()
    {
        crate::diagnostics::log_warning(format!(
            "{LABEL}: the request is out of date (the project or the dialog changed); \
                 nothing was re-prefixed. Press the button again."
        ));
        return Task::none();
    }
    let Some(standard) = app.reprefix_standard() else {
        return Task::none();
    };
    if app.refuse_unreadable(&set) {
        return Task::none();
    }
    let plan = app.plan_for(standard, &confirm.lookup, &set);
    let targets = plan.targets();
    if targets.is_empty() {
        crate::diagnostics::log_info(format!(
            "{LABEL}: nothing is left to re-prefix; the project changed since the list \
                 was shown."
        ));
        return Task::none();
    }
    if targets != confirm.shown {
        // Changed under the user's eyes: show the new list, apply nothing.
        crate::diagnostics::log_warning(format!(
            "{LABEL}: the project changed while the list was open, so nothing was applied. \
                 Review the updated list."
        ));
        app.ui_state.reprefix_confirm = Some(ReprefixConfirm::from_plan(
            confirm.generation,
            confirm.project,
            confirm.lookup,
            standard,
            &plan,
        ));
        return app.handle_detach_modal(super::super::super::state::ModalId::ReprefixConfirm);
    }
    let groups_before = app.document_state.next_undo_group;
    let task = app.number_project(
        AnnotatePass {
            mode: signex_engine::AnnotateMode::Incremental,
            reprefix: Some(&targets),
            label: LABEL,
            anchor: None,
        },
        set,
    );
    // A run that was rolled back or changed nothing records no group; its
    // own message already said so, so the follow-up lines would mislead.
    if app.document_state.next_undo_group > groups_before && app.last_undo_group_record().is_some()
    {
        crate::diagnostics::log_info(format!(
            "{LABEL}: PCB references are not updated; the board keeps the old designators \
                 until it is synchronised, the same as Annotate."
        ));
        app.report_split_parts(&plan.changes);
        app.report_undo_sheets();
    }
    task
}

fn reprefix_set(
    app: &mut Signex,
    stage: &ReadStage,
    sheets: &Result<SheetsRead, String>,
) -> Option<ProjectSheetSet> {
    let set = match app.accept_read(PassKind::Reprefix, stage, sheets) {
        Ok(set) => set,
        Err(Refused::Reported) => return None,
        Err(Refused::Because(why)) => {
            app.refuse_run(
                LABEL,
                &format!("{why}. Nothing was changed; press the button again."),
            );
            return None;
        }
    };
    (!app.refuse_unreadable(&set)).then_some(set)
}

fn refuse_unreadable(app: &mut Signex, set: &ProjectSheetSet) -> bool {
    if set.unreadable.is_empty() {
        return false;
    }
    let mut named: Vec<String> = set
        .unreadable
        .iter()
        .map(|(path, why)| format!("{} ({why})", path.display()))
        .collect();
    named.sort();
    app.refuse_run(
        LABEL,
        &format!(
            "{} sheet(s) could not be read: {}. Nothing was changed; fix them and press \
                 the button again.",
            named.len(),
            named.join(", ")
        ),
    );
    true
}

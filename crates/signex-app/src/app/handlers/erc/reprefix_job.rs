//! Re-prefix to standard without sheet reads in `update` (#1756).
//!
//! Policy: see docs/architecture/path-ops.md, "Re-prefix to standard".

use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable};

use super::super::super::*;
use super::annotate_job::{PassKind, ReadStage, Refused, SheetsRead};
use super::annotate_pass::AnnotatePass;
use super::annotate_settled::{anchor_after_wait, sheets_read};
use super::annotated_project::NumberedSheets;
use super::reprefix::{LABEL, report_plan};
use super::reprefix_confirm::ReprefixConfirm;
use crate::app::agent::Origin;
use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::project_sheets::ProjectSheetSet;
use crate::library::reprefix_lookup::ReprefixLookup;

/// What the plan-stage worker found, with the state it was asked under.
#[derive(Debug)]
pub struct ReprefixSheets {
    lookup: Arc<ReprefixLookup>,
    stage: ReadStage,
    sheets: Result<SheetsRead, String>,
    /// The state of the project the sheets were read in (#4445).
    hold: ReadHold,
}

/// The read for the list of the confirm, on the project of `sheet`, the one
/// in view when it was asked for.
struct PlanRead {
    generation: u64,
    lookup: Arc<ReprefixLookup>,
    sheet: PathBuf,
}

impl SettledWork for PlanRead {
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        // A newer request replaced this one while it waited.
        if self.generation != app.ui_state.reprefix_generation {
            return Task::none();
        }
        read_plan_sheets(app, *self, hold)
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        if self.generation == app.ui_state.reprefix_generation {
            app.refuse_run(LABEL, &why.render_en_us());
        }
        Task::none()
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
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
        sheets: NumberedSheets,
    ) -> Task<Message> {
        apply_reprefix(self, confirm, sheets)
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
    let Some(sheet) = app.sheet_in_view().map(std::path::Path::to_path_buf) else {
        crate::diagnostics::log_info(format!("{LABEL}: no sheet is open, nothing to do"));
        return Task::none();
    };
    let read = sheets_read(&app.document_state, &sheet);
    let work = PlanRead {
        generation,
        lookup,
        sheet,
    };
    app.start_settled(read, Box::new(work))
}

fn read_plan_sheets(app: &Signex, read: PlanRead, hold: ReadHold) -> Task<Message> {
    let PlanRead {
        generation,
        lookup,
        sheet,
    } = read;
    let anchor = anchor_after_wait(app, sheet);
    let Some((stage, plan)) = app.capture_sheet_read_at(anchor) else {
        crate::diagnostics::log_info(format!("{LABEL}: no sheet is open, nothing to do"));
        return Task::none();
    };
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || SheetsRead::assemble(&plan)),
        move |sheets| {
            Message::Annotate(AnnotateMsg::ReprefixSheetsRead {
                generation,
                result: Arc::new(ReprefixSheets {
                    lookup,
                    stage,
                    sheets,
                    hold,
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
    if !landed.hold.holds(&app.document_state) {
        let again = PlanRead {
            generation,
            lookup: Arc::clone(&landed.lookup),
            sheet: landed.stage.sheet.clone(),
        };
        return app.start_again_settled(landed.hold.clone(), Box::new(again));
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
        landed.lookup.clone(),
        landed.hold.clone(),
        standard,
        &plan,
    ));
    app.handle_detach_modal(super::super::super::state::ModalId::ReprefixConfirm)
}

fn apply_reprefix(
    app: &mut Signex,
    confirm: ReprefixConfirm,
    sheets: NumberedSheets,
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
    if app.refuse_unreadable(&sheets.set) {
        return Task::none();
    }
    let plan = app.plan_for(standard, &confirm.lookup, &sheets.set);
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
            confirm.lookup,
            confirm.hold,
            standard,
            &plan,
        ));
        return app.handle_detach_modal(super::super::super::state::ModalId::ReprefixConfirm);
    }
    let groups_before = app.document_state.next_undo_group;
    // No caller waits for it: Messages and the notice say how it ended.
    let (_outcome, task) = app.number_project(
        AnnotatePass {
            mode: signex_engine::AnnotateMode::Incremental,
            reprefix: Some(&targets),
            label: LABEL,
            anchor: None,
            asker: &Origin::Person,
        },
        sheets,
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
        Ok(sheets) => sheets.set,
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

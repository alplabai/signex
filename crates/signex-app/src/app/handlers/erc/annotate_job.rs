//! Annotate and Reset Duplicate Designators without file IO in `update` (#859).
//!
//! One run is two steps: a worker reads the project's sheets, then ONE `update`
//! numbers them in memory. Open sheets change through their engines; unopened
//! sheets load into parked, unsaved engines, so no run writes a file (#2760).
//! The policy for a result that went stale in between, and the guards held
//! meanwhile, are in `docs/architecture/path-ops.md`, "Annotate and Reset
//! Duplicate Designators".

use signex_i18n::RenderTranslatable;
use std::path::PathBuf;
use std::sync::Arc;

use iced::Task;

use super::super::super::*;
use super::annotate_command::annotate_refused;
use super::annotate_outcome::{RunOutcome, SkippedSheet};
use super::annotate_settled::{self, RunBasis};
use super::annotate_unread;
use super::annotated_project::{NumberedSheets, NumberingPlan};
use super::reprefix_confirm::ReprefixConfirm;
use crate::app::agent::{Origin, WaitingCommand};
use crate::app::path_ops::{PathOpId, PathOpKind};
use crate::app::project_sheets::{self, ProjectSheetSet};
use crate::app::state::scope::CaseFold;
use crate::app::unread_sheets::{UnreadSheet, unread_sheets_with_reasons};
use crate::find_replace::ChildSheetSignature;

/// What a project-wide run does.
#[derive(Debug, Clone, Copy)]
pub(crate) enum PassKind {
    Annotate(signex_engine::AnnotateMode),
    ResetDuplicates,
    /// Re-prefix to standard (#1756): read here, planned and applied by
    /// `reprefix_job`. Its confirm rides in the job, not in this `Copy` tag.
    Reprefix,
}

impl PassKind {
    /// The run's name in the Messages panel and in notices.
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Annotate(_) => "Annotate",
            Self::ResetDuplicates => "Reset Duplicate Designators",
            Self::Reprefix => "Re-prefix to standard",
        }
    }
}

/// What the read worker found, or why it cannot tell whose sheet the run is
/// on. Only `Debug`: the completion clones what it uses.
pub struct SheetsRead(Result<NumberedSheets, String>);

impl SheetsRead {
    /// Read `plan`'s sheets. Runs on a worker.
    pub(super) fn assemble(plan: &NumberingPlan) -> Self {
        Self(plan.read())
    }
}

impl std::fmt::Debug for SheetsRead {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sheets = self.0.as_ref().map(|read| read.set.sheets.len());
        f.debug_struct("SheetsRead")
            .field("sheets", &sheets)
            .finish()
    }
}

/// What the run captured before its read began; the result is applied only if
/// all of it still holds.
#[derive(Debug)]
pub(super) struct ReadStage {
    epoch: u64,
    child_sheets: ChildSheetSignature,
    /// The project known to hold the sheet; the read may find another
    /// ([`NumberedSheets::project`]).
    project: Option<ProjectId>,
    root: PathBuf,
    /// The sheet whose project is read.
    pub(super) sheet: PathBuf,
    /// The sheet a `document` operand named (#2470): its project is numbered
    /// whatever tab is active. `None`: the active sheet's.
    pub(super) anchor: Option<PathBuf>,
}

#[derive(Debug)]
struct AnnotateJob {
    generation: u64,
    /// The registration in `pending_path_ops` that refuses renames, deletes
    /// and opens of the run's sheets until it ends.
    guard: PathOpId,
    /// The state of the project it goes by, or the caller it answers.
    basis: RunBasis,
    pass: PassJob,
}

/// What a run numbers once its sheets are read.
#[derive(Debug)]
struct PassJob {
    kind: PassKind,
    read: ReadStage,
    /// The confirm a Re-prefix run applies.
    reprefix: Option<ReprefixConfirm>,
}

/// The run in flight (Annotate, Reset Duplicate Designators or Re-prefix). One
/// at a time: a second request is refused with a notice rather than queued,
/// because a queued run would number the project as it was when the first one
/// started.
#[derive(Debug, Default)]
pub struct AnnotateRuns {
    generation: u64,
    /// Boxed: with no run going it costs `UiState` one pointer (#2412).
    job: Option<Box<AnnotateJob>>,
}

/// Why a read result was not applied.
pub(super) enum Refused {
    /// The refusal already put its own notice and Messages line out.
    Reported,
    Because(String),
}

impl AnnotateRuns {
    /// Is a run reading its sheets right now?
    pub(crate) fn is_running(&self) -> bool {
        self.job.is_some()
    }

    /// The generation of the run in flight, so a test can address its completion.
    #[cfg(test)]
    pub(super) fn live_generation(&self) -> Option<u64> {
        self.job.as_ref().map(|job| job.generation)
    }
}

impl Signex {
    /// Start a project-wide run on the project of `anchor` (a sheet a
    /// `document` operand named, #2470), else of the active sheet: refuse what
    /// cannot run, register the guard and return the task that reads the
    /// sheets. Nothing is read in `update`. A Re-prefix run carries its
    /// confirm. `Err` is why it did not start, already logged.
    pub(super) fn begin_run_at(
        &mut self,
        kind: PassKind,
        reprefix: Option<ReprefixConfirm>,
        anchor: Option<PathBuf>,
        basis: RunBasis,
    ) -> Result<Task<Message>, String> {
        begin_run_at(self, kind, reprefix, anchor, basis)
    }

    /// The error notice a refusal just raised, as one en-US line.
    pub(super) fn notice_line(&self, label: &str) -> String {
        notice_line(self, label)
    }

    /// What a read of the project of `anchor`, else of the active sheet, must
    /// capture so its result can be checked afterwards, and the plan the
    /// worker reads from. `None` with no sheet open. Nothing is read here.
    pub(super) fn capture_sheet_read_at(
        &self,
        anchor: Option<PathBuf>,
    ) -> Option<(ReadStage, NumberingPlan)> {
        capture_sheet_read_at(self, anchor)
    }

    /// Register `sheets` (the last one is the root) so a rename, delete or
    /// open of any of them is refused while the run reads them. A save is
    /// allowed and cancels the run instead.
    fn guard_run_paths(&mut self, sheets: &[PathBuf], fold: CaseFold) -> PathOpId {
        guard_run_paths(self, sheets, fold)
    }

    pub(super) fn refuse_run(&mut self, label: &str, why: &str) {
        refuse_run(self, label, why)
    }

    /// Take the run's own job when `generation` is the live one.
    fn take_run(&mut self, generation: u64) -> Option<Box<AnnotateJob>> {
        take_run(self, generation)
    }

    /// The read worker reported. Number the project in this one `update`, or
    /// change nothing and say why.
    pub(crate) fn handle_annotate_sheets_read(
        &mut self,
        generation: u64,
        result: &Result<SheetsRead, String>,
    ) -> Task<Message> {
        handle_annotate_sheets_read(self, generation, result)
    }

    /// Number the sheets of `result` as `job` asks, or change nothing and
    /// say why.
    fn number_read_sheets(
        &mut self,
        job: PassJob,
        result: &Result<SheetsRead, String>,
    ) -> Task<Message> {
        number_read_sheets(self, job, result)
    }

    /// [`Self::number_read_sheets`] for the operand form (#2470): what its
    /// caller is answered with, each designator the run changed and each
    /// sheet it did not read or left as it was. Refused only when the run
    /// was refused or taken back.
    fn annotate_and_answer(
        &mut self,
        job: PassJob,
        result: &Result<SheetsRead, String>,
        asker: &Origin,
    ) -> (crate::app::command::CommandOutcome, Task<Message>) {
        annotate_and_answer(self, job, result, asker)
    }

    /// Everything the numbering relies on must still hold when the sheets
    /// arrive; otherwise the whole run is dropped (all or nothing: a partial
    /// run could hand two sheets the same designator). The returned set has
    /// every open sheet read from its live engine, so an edit made while the
    /// worker read is numbered, not overwritten.
    pub(super) fn accept_read(
        &mut self,
        kind: PassKind,
        read: &ReadStage,
        result: &Result<SheetsRead, String>,
    ) -> Result<NumberedSheets, Refused> {
        accept_read(self, kind, read, result)
    }

    fn check_unchanged(&self, read: &ReadStage) -> Result<(), Refused> {
        check_unchanged(self, read)
    }

    /// The run is over: the preview rows are stale, so reload them.
    pub(super) fn finish_run_view(&mut self) -> Task<Message> {
        finish_run_view(self)
    }
}

fn begin_run_at(
    app: &mut Signex,
    kind: PassKind,
    reprefix: Option<ReprefixConfirm>,
    anchor: Option<PathBuf>,
    basis: RunBasis,
) -> Result<Task<Message>, String> {
    let label = kind.label();
    if app.ui_state.annotate_runs.job.is_some() {
        let why = "another Annotate or Reset Duplicate Designators run is still going. \
                       Try again once it has finished.";
        app.refuse_run(label, why);
        return Err(format!("{label}: {why}"));
    }
    let Some((read, plan)) = app.capture_sheet_read_at(anchor) else {
        let line = format!("{label}: no sheet is open, nothing to do");
        crate::diagnostics::log_info(line.clone());
        return Err(line);
    };
    let known = plan.known_sheets();
    if app.refuse_annotate_while_project_moves(known.iter().map(PathBuf::as_path), label)
        || app.refuse_annotate_while_path_op(known.iter().map(PathBuf::as_path), label)
    {
        return Err(app.notice_line(label));
    }
    let guard = app.guard_run_paths(&known, plan.fold());
    let runs = &mut app.ui_state.annotate_runs;
    runs.generation += 1;
    let generation = runs.generation;
    runs.job = Some(Box::new(AnnotateJob {
        generation,
        guard,
        basis,
        pass: PassJob {
            kind,
            read,
            reprefix,
        },
    }));
    Ok(Task::perform(
        crate::app::path_op_jobs::run_blocking(move || SheetsRead::assemble(&plan)),
        move |read| {
            Message::Annotate(AnnotateMsg::PassSheetsRead {
                generation,
                result: Arc::new(read),
            })
        },
    ))
}

fn notice_line(app: &Signex, label: &str) -> String {
    app.document_view.error_notice.as_ref().map_or_else(
        || format!("{label}: nothing was changed"),
        crate::app::state::ErrorNotice::detail_line_en_us,
    )
}

fn capture_sheet_read_at(
    app: &Signex,
    anchor: Option<PathBuf>,
) -> Option<(ReadStage, NumberingPlan)> {
    let sheet = anchor.as_deref().or(app.sheet_in_view())?;
    let plan = NumberingPlan::of(&app.document_state, sheet);
    let stage = ReadStage {
        epoch: app.document_state.documents_epoch,
        child_sheets: app.child_sheet_signature(),
        project: plan.known(),
        root: plan.root().to_path_buf(),
        sheet: sheet.to_path_buf(),
        anchor,
    };
    Some((stage, plan))
}

fn guard_run_paths(app: &mut Signex, sheets: &[PathBuf], fold: CaseFold) -> PathOpId {
    let (primary, rest) = sheets.split_last().expect("a run always has a root sheet");
    app.document_state.pending_path_ops.begin_with_dependents(
        PathOpKind::ProjectRead,
        vec![primary.clone()],
        rest.to_vec(),
        fold,
    )
}

fn refuse_run(app: &mut Signex, label: &str, why: &str) {
    let detail = signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_RUN_REFUSED)
        .arg("label", label)
        .arg("reason", why);
    crate::diagnostics::log_worded_warning(detail.render_en_us());
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::annotate(detail));
}

fn take_run(app: &mut Signex, generation: u64) -> Option<Box<AnnotateJob>> {
    let job = app.ui_state.annotate_runs.job.take()?;
    if job.generation == generation {
        return Some(job);
    }
    app.ui_state.annotate_runs.job = Some(job);
    None
}

fn handle_annotate_sheets_read(
    app: &mut Signex,
    generation: u64,
    result: &Result<SheetsRead, String>,
) -> Task<Message> {
    let Some(job) = app.take_run(generation).map(|job| *job) else {
        return Task::none();
    };
    let AnnotateJob {
        guard, basis, pass, ..
    } = job;
    // Released first: the checks below ask whether ANOTHER operation holds
    // the sheets, and the run's own registration would answer yes.
    app.document_state.pending_path_ops.finish(guard);
    match basis {
        RunBasis::Caller(waiting) => number_for_caller(app, waiting, pass, result),
        RunBasis::Read(hold) if !hold.holds(&app.document_state) => {
            annotate_settled::start_again(app, hold, pass.kind, pass.read.sheet)
        }
        RunBasis::Shown(hold) => match hold.change_refusal(&app.document_state) {
            Some(why) => annotate_settled::refuse_shown(app, pass.kind, &why),
            None => app.number_read_sheets(pass, result),
        },
        RunBasis::Read(_) => app.number_read_sheets(pass, result),
    }
}

/// The operand form (#2470): its caller is answered with each change.
fn number_for_caller(
    app: &mut Signex,
    waiting: WaitingCommand,
    pass: PassJob,
    result: &Result<SheetsRead, String>,
) -> Task<Message> {
    let target = pass.read.anchor.clone().unwrap_or_default();
    let asker = waiting.origin.clone();
    let mut follow = Task::none();
    let answered = app.finish_waiting_command(waiting, &target, |app| {
        let (outcome, task) = app.annotate_and_answer(pass, result, &asker);
        follow = task;
        outcome
    });
    Task::batch([answered, follow])
}

/// The sheets the run may number, or `None` with its notice raised.
fn sheets_to_number(
    app: &mut Signex,
    kind: PassKind,
    read: &ReadStage,
    result: &Result<SheetsRead, String>,
) -> Option<NumberedSheets> {
    match app.accept_read(kind, read, result) {
        Ok(sheets) => Some(sheets),
        Err(Refused::Reported) => None,
        Err(Refused::Because(why)) => {
            let why = format!("{why}. Nothing was changed; run it again.");
            app.refuse_run(kind.label(), &why);
            None
        }
    }
}

fn number_read_sheets(
    app: &mut Signex,
    job: PassJob,
    result: &Result<SheetsRead, String>,
) -> Task<Message> {
    let PassJob {
        kind,
        read,
        reprefix,
    } = job;
    let task = match kind {
        // A caller's run goes through `number_for_caller`.
        PassKind::Annotate(mode) => {
            return annotate_read_sheets(app, mode, (&read, &Origin::Person), result).1;
        }
        PassKind::ResetDuplicates => {
            let Some(sheets) = sheets_to_number(app, kind, &read, result) else {
                return Task::none();
            };
            app.apply_reset_duplicates(sheets)
        }
        PassKind::Reprefix => {
            let sheets = sheets_to_number(app, kind, &read, result);
            let (Some(sheets), Some(confirm)) = (sheets, reprefix) else {
                return Task::none();
            };
            app.apply_reprefix(confirm, sheets)
        }
    };
    let refresh = app.finish_run_view();
    Task::batch([task, refresh])
}

/// An Annotate run that went through.
struct Annotated {
    /// The designators the sheets had before it.
    before: super::annotate_command::SheetDesignators,
    unread: Vec<UnreadSheet>,
    skipped: Vec<SkippedSheet>,
    /// What the notice says apart from the unread sheets: the sheets it
    /// cannot edit, or another notice the run raised.
    notice: Option<String>,
}

/// Annotate the sheets of `result` for `asker`; `Err` is why nothing was
/// numbered.
fn annotate_read_sheets(
    app: &mut Signex,
    mode: signex_engine::AnnotateMode,
    (read, asker): (&ReadStage, &Origin),
    result: &Result<SheetsRead, String>,
) -> (Result<Annotated, String>, Task<Message>) {
    let kind = PassKind::Annotate(mode);
    let Some(sheets) = sheets_to_number(app, kind, read, result) else {
        return (Err(app.notice_line(kind.label())), Task::none());
    };
    let anchor = read.anchor.as_deref();
    let before = app.designators_before(&sheets.set, anchor);
    let unread = unread_sheets_with_reasons(&sheets.set, &sheets.declared);
    let without = annotate_unread::named_with_why(asker, &sheets.set, &unread);
    let shown = app.document_view.error_notice.clone();
    let (outcome, task) = app.apply_annotate(mode, sheets, (anchor, asker));
    let refresh = app.finish_run_view();
    let ran = match outcome {
        RunOutcome::Refused(why) | RunOutcome::RolledBack(why) => Err(why),
        RunOutcome::Ran { skipped, notice } => {
            let raised = notice.is_some() || app.document_view.error_notice != shown;
            let notice = notice.or_else(|| raised.then(|| app.notice_line(kind.label())));
            let earlier = (app.document_view.error_notice.clone()).filter(|_| raised);
            let gaps = (signex_i18n::ids::NOTICE_RUN_UNREAD_SHEETS, &without[..]);
            annotate_unread::tell_unread_sheets(app, kind.label(), gaps, earlier);
            Ok(Annotated {
                before,
                unread,
                skipped,
                notice,
            })
        }
    };
    (ran, Task::batch([task, refresh]))
}

fn annotate_and_answer(
    app: &mut Signex,
    job: PassJob,
    result: &Result<SheetsRead, String>,
    asker: &Origin,
) -> (crate::app::command::CommandOutcome, Task<Message>) {
    use crate::app::command::CommandOutcome;
    let label = job.kind.label();
    let mode = match job.kind {
        PassKind::Annotate(mode) => mode,
        // No operand form starts these, so nothing runs for a caller.
        PassKind::ResetDuplicates | PassKind::Reprefix => {
            let why = format!("{label}: it answers no caller. Nothing was changed.");
            return (annotate_refused(why), Task::none());
        }
    };
    let (ran, task) = annotate_read_sheets(app, mode, (&job.read, asker), result);
    let ran = match ran {
        Ok(ran) => ran,
        Err(why) => return (annotate_refused(why), task),
    };
    let after = app.designators_now(&ran.before);
    let changes = super::annotate_command::designator_changes(&ran.before, &after);
    let mut answer = super::annotate_command::answer(mode, &changes, &ran.unread, &ran.skipped);
    if let Some(notice) = ran.notice {
        answer["notice"] = serde_json::json!(notice);
    }
    (CommandOutcome::Answered(answer), task)
}

fn accept_read(
    app: &mut Signex,
    kind: PassKind,
    read: &ReadStage,
    result: &Result<SheetsRead, String>,
) -> Result<NumberedSheets, Refused> {
    let read_sheets = match result {
        Ok(sheets) => &sheets.0,
        Err(why) => {
            return Err(Refused::Because(format!(
                "the sheets could not be read ({why})"
            )));
        }
    };
    app.check_unchanged(read)?;
    let NumberedSheets {
        project,
        set: sheets,
        declared,
    } = match read_sheets {
        Ok(sheets) => sheets,
        Err(why) => return Err(Refused::Because(why.clone())),
    };
    let project = *project;
    if project.is_some_and(|id| app.document_state.project_by_id(id).is_none()) {
        let why = "the project of the sheet was closed while the sheets were being read";
        return Err(Refused::Because(why.to_string()));
    }
    let mut set = ProjectSheetSet {
        sheets: sheets.sheets.clone(),
        pages_outside_the_hierarchy: sheets.pages_outside_the_hierarchy.clone(),
        unreadable: sheets.unreadable.clone(),
        unreadable_causes: sheets.unreadable_causes.clone(),
        absent: sheets.absent.clone(),
        refused: sheets.refused.clone(),
        root: sheets.root.clone(),
        fold: sheets.fold,
    };
    for (path, sheet) in &mut set.sheets {
        if let Some(engine) = app.document_state.engines.get(path) {
            *sheet = engine.document().clone();
        }
    }
    let label = kind.label();
    let paths = || set.sheets.keys().map(PathBuf::as_path);
    if app.refuse_annotate_while_project_moves(paths(), label)
        || app.refuse_annotate_while_path_op(paths(), label)
    {
        return Err(Refused::Reported);
    }
    Ok(NumberedSheets {
        project,
        set,
        declared: declared.clone(),
    })
}

fn check_unchanged(app: &Signex, read: &ReadStage) -> Result<(), Refused> {
    let ds = &app.document_state;
    let stale = |why: &str| Err(Refused::Because(why.to_string()));
    if ds.documents_epoch != read.epoch {
        return stale(
            "a document was opened, saved, closed, renamed or deleted while the sheets were \
                 being read",
        );
    }
    if app.child_sheet_signature() != read.child_sheets {
        return stale(
            "a sheet symbol was placed, removed or changed while the sheets were being read",
        );
    }
    // A run a `document` operand named (#2470) follows that sheet, not
    // the active tab.
    let active = match (read.anchor.as_deref(), app.sheet_in_view()) {
        (Some(anchor), _) if ds.engines.contains_key(anchor) => anchor,
        (Some(_), _) => return stale("the sheet the run was named for is no longer open"),
        (None, Some(active)) => active,
        (None, None) => return stale("no sheet is open any more"),
    };
    let project = ds.open_document_project(active);
    if project.map(|p| p.id) != read.project
        || project_sheets::netlist_root_of(project, active) != read.root
    {
        return stale("the active project changed while the sheets were being read");
    }
    Ok(())
}

fn finish_run_view(app: &mut Signex) -> Task<Message> {
    app.refresh_panel_ctx();
    app.invalidate_annotate_preview();
    app.refresh_annotate_preview()
}

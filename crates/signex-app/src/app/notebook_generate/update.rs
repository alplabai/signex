//! Generate design notebook's events: the options dialog, the start of a
//! run (shared by the dialog and the command's operands) and its answer.

use std::path::Path;

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable, ids, t};
use signex_notebook::generate::{
    GenerateOptions, generated_path, revision_of, variant_of, variants_of,
};
use signex_types::check::CheckReport;
use signex_types::project::BASE_VARIANT;

use super::request::request_from_args;
use super::{
    GenerateDialog, GenerateFinished, GenerateOutcome, GenerateRequest, NotebookGenerateMsg, job,
    settled,
};
use crate::app::agent::WaitingCommand;
use crate::app::command::queries::{ReadHold, Writes, export_settled};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::document_files::{
    PageExpect, PageFile, PageLanded, PageRefused, begin_command_writes,
};
use crate::app::notebook_project::target_exists;
use crate::app::state::reads::ProjectReads;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::persist::DiskDrift;

const ID: &str = "generate_design_notebook";

type Ran = (CommandOutcome, Task<Message>);

/// `generate_design_notebook` run with operands (the command line, an
/// agent, a script): answered with the summary once the run lands
/// ([`CommandOutcome::Deferred`]), or refused at once with the reason.
pub(crate) fn generate_design_notebook(app: &mut Signex, args: &CommandArgs) -> Ran {
    let reads = (ProjectReads::SheetsAndBoards, Writes::Later);
    export_settled(app, ID, args, reads, start_from_args)
}

fn start_from_args(app: &mut Signex, args: &CommandArgs) -> Ran {
    let refused = |reason: String| (refusal(reason), Task::none());
    let command = match AppCommandId::new(ID) {
        Ok(command) => command,
        Err(reason) => return refused(reason),
    };
    let request = match request_from_args(app, args) {
        Ok(request) => request,
        Err(reason) => return refused(reason),
    };
    let waiting = app.wait_for_command(&command, args);
    let ticket = waiting.ticket;
    match app.start_notebook_generate(request, Some(waiting), None) {
        Ok(task) => (CommandOutcome::Deferred { ticket }, task),
        Err(reason) => refused(reason),
    }
}

/// The answer to a run with operands: the summary, or why nothing was made.
pub(super) fn answer(outcome: Result<GenerateOutcome, String>) -> CommandOutcome {
    match outcome {
        Ok(done) => match serde_json::to_value(&done.notebook.summary) {
            Ok(value) => CommandOutcome::Answered(value),
            Err(error) => refusal(format!("the summary could not be written: {error}")),
        },
        Err(why) => refusal(why),
    }
}

/// The command refused: "The design report was not generated: <why>".
pub(super) fn refusal(why: String) -> CommandOutcome {
    CommandOutcome::Disabled {
        reason: Translatable::new(ids::DIALOG_NB_GENERATE_FAILED).arg("why", why),
    }
}

/// Why nothing is generated for the project file `project`.
pub(super) fn not_open(project: &Path) -> String {
    format!("`{ID}`: {} is not open", project.display())
}

/// The run `request` of the window made nothing for `why`.
pub(super) fn not_generated(
    app: &mut Signex,
    request: GenerateRequest,
    why: String,
) -> Task<Message> {
    app.show_generated(request, Err(why), String::new())
}

fn finish_notebook_generate(app: &mut Signex, finished: GenerateFinished) -> Task<Message> {
    if let Some(again) = settled::made_again(app, &finished) {
        return again;
    }
    keep_generate_checks(app, &finished);
    let to_write = (finished.outcome.as_ref().ok())
        .filter(|done| finished.request.save && !done.notebook.summary.written)
        .map(|done| done.notebook.text.clone());
    match to_write {
        Some(text) => begin_generated_write(app, finished, text),
        None => answer_notebook_generate(app, finished),
    }
}

/// Keep the checks a run made, whether or not its report was written
/// (#3021).
fn keep_generate_checks(app: &mut Signex, finished: &GenerateFinished) {
    let GenerateFinished { ran, outcome, .. } = finished;
    let runs = &mut app.document_state.check_runs;
    let made = outcome
        .as_ref()
        .map(|done| done.ran.as_slice())
        .unwrap_or(&[]);
    for (scope, report) in ran.iter().chain(made) {
        // Its gaps too: a later `baseline=` names this run (#4158).
        let run = runs.record(&report.check, scope, report.kept_baseline());
        let numbered = CheckReport {
            run,
            ..report.clone()
        };
        runs.keep_report(scope, numbered);
    }
}

/// Write the report `finished` made for the caller of its run, over one
/// that is there only when `update` was asked for.
fn begin_generated_write(
    app: &mut Signex,
    finished: GenerateFinished,
    text: String,
) -> Task<Message> {
    let request = &finished.request;
    if let Some(waiting) = &finished.waiting
        && let Some(turned_away) = app.turn_away_owed_change(waiting, &request.project)
    {
        return turned_away;
    }
    let asked_by = match &finished.waiting {
        Some(waiting) => app.subject_of(&waiting.origin),
        None => app.window_subject(),
    };
    let file = PageFile {
        path: request.project.with_file_name(generated_path()),
        bytes: text.into_bytes(),
        expect: if request.update {
            PageExpect::Found
        } else {
            PageExpect::New
        },
    };
    let landed = PageLanded::Generated(Box::new(finished.clone()));
    begin_command_writes(app, vec![file], &asked_by, landed).unwrap_or_else(|error| {
        let outcome = Err(format!("{error:#}"));
        answer_notebook_generate(
            app,
            GenerateFinished {
                outcome,
                ..finished
            },
        )
    })
}

/// The document store answered the report `finished` made, or lost it: it
/// counts as written only once it is.
pub(crate) fn generated_report_written(
    app: &mut Signex,
    mut finished: GenerateFinished,
    result: Result<(), PageRefused>,
) -> Task<Message> {
    let is_kept = |refused: &PageRefused| refused.drift == Some(DiskDrift::Changed);
    match result {
        Ok(()) => {
            if let Ok(done) = &mut finished.outcome {
                done.notebook.summary.written = true;
            }
        }
        Err(refused) if !finished.request.update && is_kept(&refused) => {
            finished.outcome = Err(already_there(&finished));
        }
        Err(refused) => finished.outcome = Err(refused.why),
    }
    answer_notebook_generate(app, finished)
}

/// Why the report there stays: `update` was not asked for, or before a branch
/// switch.
fn already_there(finished: &GenerateFinished) -> String {
    let args = finished.waiting.as_ref().map(|waiting| &waiting.args);
    if args.is_some_and(CommandArgs::agreed_before_switch) {
        let report = finished.request.project.with_file_name(generated_path());
        return target_exists(true, &report).render_en_us();
    }
    job::already_there()
}

/// Answer the command call of a run, or show its result in the dialog.
fn answer_notebook_generate(app: &mut Signex, finished: GenerateFinished) -> Task<Message> {
    let GenerateFinished {
        request,
        waiting,
        outcome,
        finished_at,
        ..
    } = finished;
    // A written report is reported also after the agent session ended
    // (#3814); a run that wrote nothing only answers.
    let written = outcome
        .as_ref()
        .is_ok_and(|done| done.notebook.summary.written);
    match waiting {
        Some(waiting) if written => {
            app.finish_written_command(waiting, &request.project, move |_| answer(outcome))
        }
        Some(waiting) => {
            app.finish_completed_command(waiting, &request.project, move |_| answer(outcome))
        }
        None => app.show_generated(request, outcome, finished_at),
    }
}

impl Signex {
    pub(crate) fn dispatch_notebook_generate_message(
        &mut self,
        msg: NotebookGenerateMsg,
    ) -> Task<Message> {
        use NotebookGenerateMsg as M;
        match msg {
            M::DialogOpened => self.open_notebook_generate_dialog(),
            M::VariantPicked(variant) => self.with_generate_dialog(|d| d.variant = variant),
            M::TemplatePicked(template) => {
                self.with_generate_dialog(|d| d.options.template = template)
            }
            M::DocumentNumberEdited(text) => {
                self.with_generate_dialog(|d| d.document_number = text)
            }
            M::RevisionEdited(text) => self.with_generate_dialog(|d| d.document_revision = text),
            M::SectionToggled(section) => self.with_generate_dialog(|d| {
                d.options = std::mem::take(&mut d.options).toggled(section);
            }),
            M::ChecksSourcePicked(source) => {
                self.with_generate_dialog(|d| d.options.checks = source)
            }
            M::GenerateClicked => return self.generate_from_dialog(),
            M::DialogCancelled => self.ui_state.notebook_generate.dialog = None,
            M::Generated(finished) => return self.finish_notebook_generate(*finished),
            M::ReportSaved {
                project_id,
                text,
                result,
            } => {
                let failed = result.as_ref().err().cloned();
                self.generated_report_saved(project_id, &text, result);
                return self.report_tab_saved(project_id, failed);
            }
            M::ReportTab(msg) => return self.dispatch_report_tab_message(msg),
        }
        Task::none()
    }

    /// Change the open dialog; a change clears the last run's problem. A run
    /// under way keeps its options.
    fn with_generate_dialog(&mut self, change: impl FnOnce(&mut GenerateDialog)) {
        if let Some(dialog) = self.ui_state.notebook_generate.dialog.as_mut()
            && !dialog.running
        {
            change(dialog);
            dialog.problem = None;
        }
    }

    /// The options dialog for the project in view, with the drawn defaults.
    fn open_notebook_generate_dialog(&mut self) {
        let Some(project) = self.document_state.active_document_project() else {
            let line = t!(self.ui_state.i18n, ids::DIALOG_NB_GENERATE_NO_PROJECT);
            crate::diagnostics::log_info(line.into_string());
            return;
        };
        let data = &project.data;
        let dialog = GenerateDialog {
            project: project.path.clone(),
            project_file: project
                .path
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
            revision: revision_of(data),
            requirements: data.requirements.len(),
            variants: variants_of(data),
            variant: variant_of(data, None).unwrap_or_else(|_| BASE_VARIANT.to_string()),
            options: GenerateOptions::default(),
            document_number: String::new(),
            document_revision: String::new(),
            running: false,
            problem: None,
        };
        self.interaction_state.context_menu = None;
        self.ui_state.notebook_generate.dialog = Some(dialog);
    }

    fn generate_from_dialog(&mut self) -> Task<Message> {
        let Some(dialog) = self.ui_state.notebook_generate.dialog.as_mut() else {
            return Task::none();
        };
        if !dialog.can_generate() {
            return Task::none();
        }
        let request = dialog.request();
        dialog.running = true;
        dialog.problem = None;
        settled::start(self, request)
    }

    /// Start a run of `request` off the UI thread; refused at once when its
    /// project is not open. `waiting` is the command call it answers, `hold`
    /// what a run of the window may read.
    pub(crate) fn start_notebook_generate(
        &mut self,
        request: GenerateRequest,
        waiting: Option<WaitingCommand>,
        hold: Option<ReadHold>,
    ) -> Result<Task<Message>, String> {
        let project = self
            .document_state
            .projects
            .iter()
            .find(|project| project.path == request.project)
            .ok_or_else(|| not_open(&request.project))?;
        let job = self.notebook_generate_job(request.clone(), project);
        let clock = self.ui_state.io.clock;
        Ok(Task::perform(
            async move {
                match crate::io_ports::worker::run_job(move || job::run(job)).await {
                    Ok((ran, outcome)) => (ran, outcome),
                    Err(error) => (Vec::new(), Err(format!("the run did not finish: {error}"))),
                }
            },
            move |(ran, outcome)| {
                let finished = GenerateFinished {
                    request: request.clone(),
                    waiting: waiting.clone(),
                    hold: hold.clone(),
                    ran,
                    outcome,
                    finished_at: clock.now().format("%H:%M").to_string(),
                };
                Message::from(NotebookGenerateMsg::Generated(Box::new(finished)))
            },
        ))
    }

    /// A run landed: its check runs are kept as the newest of their checks,
    /// a report to save is written through the document store
    /// ([`generated_report_written`] goes on from there), then the command
    /// call is answered, or the dialog shows the result.
    fn finish_notebook_generate(&mut self, finished: GenerateFinished) -> Task<Message> {
        finish_notebook_generate(self, finished)
    }

    /// The run of the dialog or of Regenerate landed: the report is held
    /// unsaved for Save (its path in the dirty set) and opens in its own tab
    /// (#2978), or the dialog or the tab says why there is none.
    fn show_generated(
        &mut self,
        request: GenerateRequest,
        outcome: Result<GenerateOutcome, String>,
        finished_at: String,
    ) -> Task<Message> {
        let project = request.project.clone();
        let i18n = &self.ui_state.i18n;
        match outcome {
            Ok(done) => {
                let path = generated_path();
                let line = t!(
                    i18n,
                    ids::DIALOG_NB_GENERATE_DONE,
                    "pages" => done.notebook.summary.pages as u32,
                    "path" => path.as_str()
                );
                crate::diagnostics::log_info(line.into_string());
                self.ui_state.notebook_generate.dialog = None;
                let shown = done.notebook.clone();
                let docs = &mut self.document_state;
                let Some(id) = docs.hold_generated_report(&project, done.notebook) else {
                    return Task::none();
                };
                self.show_report_tab(id, shown, request, finished_at)
            }
            Err(why) => {
                let line = t!(i18n, ids::DIALOG_NB_GENERATE_FAILED, "why" => why.as_str());
                crate::diagnostics::log_warning(line.into_string());
                self.report_not_regenerated(&project, &why);
                if let Some(dialog) = self.ui_state.notebook_generate.dialog.as_mut() {
                    dialog.running = false;
                    dialog.problem = Some(why);
                }
                Task::none()
            }
        }
    }
}

//! The start of a run: the plan of the profile asked for, its outputs'
//! work built from the project's scope as it is in memory, its checks
//! captured, and the first step started. Everything a later step needs is
//! taken here, so a run goes on after its project closes (before close,
//! mockup row 114).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;
use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_types::output_job::{
    OutputJob, RunRequest, RunTrigger, expand_naming, folder_below, is_plain_name,
    release_folder_name,
};

use super::{FlowNode, JobRun, Layout, NodeState, RunStage};
use crate::app::agent::WaitingCommand;
use crate::app::command::queries::{ReadHold, SettledWork};
use crate::app::output_job::run::{JobAsked, RunAsk, read_job};
use crate::app::output_job::write::JobReport;
use crate::app::state::commands::jobs::check_job_file;
use crate::app::state::reads::{ProjectReads, ProjectTaken};
use crate::app::{Message, Signex};
use crate::io_ports::Stopwatch;

/// A run to start: the job as read (or as its tab holds it) and what is
/// asked of it.
#[derive(Clone)]
pub struct StartRun {
    pub(crate) job_path: PathBuf,
    pub(crate) job: OutputJob,
    pub(crate) from: JobFrom,
    pub(crate) ask: RunAsk,
    /// Who the run is for: its package and its history record are written
    /// as this subject.
    pub(crate) asked_by: Subject,
    pub(crate) trigger: RunTrigger,
    pub(crate) waiting: Option<WaitingCommand>,
}

/// Where the job of a run was taken from, and the state of the project then.
/// The job file is an input of the run like the sheets: once the project was
/// read again since, the job is too (#4445).
#[derive(Debug, Clone)]
pub(crate) enum JobFrom {
    /// Its tab, whose unsaved edits count over the file.
    Tab(ProjectTaken),
    /// Its file; `None` when it is read again before every start.
    File(Option<ProjectTaken>),
}

impl JobFrom {
    /// From its tab, now.
    pub(crate) fn tab_now(app: &Signex, job: &Path) -> Self {
        Self::Tab(project_now(app, job))
    }

    /// From its file, whose read starts now.
    pub(crate) fn file_now(app: &Signex, job: &Path) -> Self {
        Self::File(Some(project_now(app, job)))
    }

    /// The same place, taken now.
    fn again(&self, app: &Signex, job: &Path) -> Self {
        match self {
            Self::Tab(_) => Self::tab_now(app, job),
            Self::File(_) => Self::file_now(app, job),
        }
    }

    fn still_holds(&self, app: &Signex) -> bool {
        let (Self::Tab(taken) | Self::File(Some(taken))) = self else {
            return false;
        };
        taken.still_holds(&app.document_state)
    }
}

fn project_now(app: &Signex, job: &Path) -> ProjectTaken {
    let docs = &app.document_state;
    docs.project_taken(docs.whole_read_of(job, ProjectReads::SheetsAndBoards))
}

impl Signex {
    /// Start the run `start` asks for, once its project is of one state; a
    /// run that cannot start writes nothing and says why.
    pub(crate) fn start_job_run(&mut self, start: StartRun) -> Task<Message> {
        start_job_run(self, start)
    }

    /// Plan the run, build its outputs' work and capture its checks.
    fn prepare_job_run(&mut self, start: &StartRun, hold: ReadHold) -> Result<JobRun, String> {
        prepare_job_run(self, start, hold)
    }
}

fn start_job_run(app: &mut Signex, start: StartRun) -> Task<Message> {
    if let Some(why) = why_busy(app, &start.job_path) {
        let turned_away = (start.waiting.as_ref())
            .and_then(|waiting| app.turn_away_owed_change(waiting, &start.job_path));
        return turned_away.unwrap_or_else(|| {
            let why = why_did_not_run(app, &start.ask, start.trigger, why);
            app.finish_unstarted_run(start.job_path, start.trigger, start.waiting, why)
        });
    }
    app.output_jobs_mut().runs.begin_start(&start.job_path);
    let reads = ProjectReads::SheetsAndBoards;
    let read = app.document_state.whole_read_of(&start.job_path, reads);
    app.start_settled(read, Box::new(start))
}

/// Why no run of `job` may start now: one goes, or is about to.
fn why_busy(app: &Signex, job: &Path) -> Option<String> {
    let runs = &app.output_jobs().runs;
    if runs.running(job).is_some() {
        return Some("a run of this job is going; stop it or wait for it".to_string());
    }
    let waits = Translatable::new(ids::OUTPUT_JOB_RUN_WAITS);
    runs.is_busy(job).then(|| waits.render(&app.ui_state.i18n))
}

/// Go on with `start`, whose job file was read again under `hold`.
pub(in crate::app::output_job) fn go_on_with_job(
    app: &mut Signex,
    start: StartRun,
    hold: ReadHold,
) -> Task<Message> {
    if hold.holds(&app.document_state) {
        return Box::new(start).start(app, hold);
    }
    app.start_again_settled(hold, Box::new(start))
}

/// The job of a run that waited, or starts again, as it is now: the unsaved
/// edits of its tab when the run is the tab's, else its file.
fn read_job_again(app: &mut Signex, mut start: StartRun, hold: ReadHold) -> Task<Message> {
    let job = &start.job_path;
    start.from = start.from.again(app, job);
    if matches!(start.from, JobFrom::Tab(_))
        && app.document_state.is_document_dirty(job)
        && let Some(draft) = app.document_state.output_jobs.get(job)
    {
        start.job = draft.clone();
        return run_now(app, start, hold);
    }
    let ask = RunAsk {
        trigger: Some(start.trigger),
        ..start.ask
    };
    read_job(JobAsked {
        job: start.job_path,
        from: start.from,
        ask,
        asked_by: start.asked_by,
        waiting: start.waiting,
        hold: Some(hold),
    })
}

impl SettledWork for StartRun {
    /// The mode may have changed since the command asked: while its job was
    /// read, while it waited or while the run before this one worked (#3703).
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message> {
        if let Some(waiting) = &self.waiting
            && let Some(turned_away) = app.turn_away_owed_change(waiting, &self.job_path)
        {
            app.output_jobs_mut().runs.end_start(&self.job_path);
            return turned_away;
        }
        match self.from.still_holds(app) {
            true => run_now(app, *self, hold),
            false => read_job_again(app, *self, hold),
        }
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        app.output_jobs_mut().runs.end_start(&self.job_path);
        let why = why_did_not_run(app, &self.ask, self.trigger, why.render_en_us());
        app.finish_unstarted_run(self.job_path, self.trigger, self.waiting, why)
    }
}

/// Start `run` again from nothing when its project changed since it started
/// (#4445): its checks read sheets on a worker, and a package holds outputs
/// of one state only. Asked before the first file is written. `None`: the
/// run goes on.
pub(super) fn started_again(app: &mut Signex, run: u64) -> Option<Task<Message>> {
    let holds = (app.output_jobs().runs.get(run))?
        .hold
        .holds(&app.document_state);
    if holds {
        return None;
    }
    let (mut run, released) = take_unwritten(app, run)?;
    run.start.waiting = run.waiting.take();
    app.output_jobs_mut().runs.begin_start(&run.job);
    let started = app.start_again_settled(run.hold, Box::new(run.start));
    Some(Task::batch([released, started]))
}

/// End `run` before its first file when the command it runs for would be
/// turned away now (#3703). `None`: the run goes on.
pub(super) fn turned_away(app: &mut Signex, run: u64) -> Option<Task<Message>> {
    let going = app.output_jobs().runs.get(run)?;
    let (waiting, job) = (going.waiting.clone()?, going.job.clone());
    let answered = app.turn_away_owed_change(&waiting, &job)?;
    let released = take_unwritten(app, run).map_or_else(Task::none, |(_, released)| released);
    Some(Task::batch([answered, released]))
}

/// Take `run`, which wrote nothing, out of the book, and the task that lets
/// go of its project.
fn take_unwritten(app: &mut Signex, run: u64) -> Option<(JobRun, Task<Message>)> {
    let run = app.output_jobs_mut().runs.take(run)?;
    app.end_project_write(&run.job);
    let released = app.release_when_unused(run.project);
    Some((run, released))
}

fn run_now(app: &mut Signex, mut start: StartRun, hold: ReadHold) -> Task<Message> {
    app.output_jobs_mut().runs.end_start(&start.job_path);
    match app.prepare_job_run(&start, hold) {
        Ok(run) => {
            let id = run.id;
            app.begin_project_write(&start.job_path);
            let first = match run.checks_job.is_some() {
                true => RunStage::Validating,
                false => RunStage::Generating,
            };
            let mut run = run;
            run.stage = first;
            run.waiting = start.waiting.take();
            app.output_jobs_mut().runs.insert(run);
            app.show_run_flow(&start.job_path);
            match first {
                RunStage::Validating => app.start_job_validate(id),
                _ => app.generate_next_output(id),
            }
        }
        Err(why) => {
            let why = why_did_not_run(app, &start.ask, start.trigger, why);
            app.finish_unstarted_run(start.job_path, start.trigger, start.waiting, why)
        }
    }
}

/// `why` a run did not start, with its profile and trigger when nobody asked
/// for the run: Messages is then the only place that says which one it was.
pub(in crate::app::output_job) fn why_did_not_run(
    app: &Signex,
    ask: &RunAsk,
    trigger: RunTrigger,
    why: String,
) -> String {
    let by_itself = match trigger {
        RunTrigger::OnSave | RunTrigger::KeepUpToDate | RunTrigger::BeforeClose => true,
        RunTrigger::Manual | RunTrigger::Selected | RunTrigger::Command => false,
    };
    let Some(profile) = ask.profile.clone().filter(|_| by_itself) else {
        return why;
    };
    Translatable::new(ids::OUTPUT_JOB_PROFILE_DID_NOT_RUN)
        .arg("profile", profile)
        .arg("trigger", trigger.id())
        .arg("why", why)
        .render(&app.ui_state.i18n)
}

/// Why a run nobody asked for does not start: its job file was read again
/// since, and the profile in it no longer has the trigger (#4445). A profile
/// that is gone is refused by the plan.
fn why_not_by_itself(start: &StartRun) -> Option<Translatable> {
    let profile = start.job.profile(start.ask.profile.as_deref()?)?;
    let saved = start.ask.saved.as_deref();
    if profile.triggers.still_start(start.trigger, saved) {
        return None;
    }
    Some(Translatable::new(ids::OUTPUT_JOB_TRIGGER_GONE))
}

fn prepare_job_run(app: &mut Signex, start: &StartRun, hold: ReadHold) -> Result<JobRun, String> {
    let job_path = &start.job_path;
    if let Some(why) = why_busy(app, job_path) {
        return Err(why);
    }
    check_job_file(job_path)?;
    app.refuse_while_project_moves(job_path, "run the Export Job")
        .map_err(|e| e.to_string())?;
    let scope = app.output_job_scope(job_path)?;
    if let Some(why) = why_not_by_itself(start) {
        return Err(why.render(&app.ui_state.i18n));
    }
    let ask = &start.ask;
    let request = RunRequest {
        profile: ask.profile.as_deref(),
        only: ask.only.as_deref(),
        selected: ask.selected,
        among: ask.among.as_deref(),
    };
    let first = start
        .job
        .run_plan(&scope.stem, &request)
        .map_err(|e| e.to_string())?;
    let variant = app.output_job_variant(job_path, first.variant.as_deref())?;
    // A profile's naming pattern renames the default files.
    let stem = first
        .naming
        .as_deref()
        .map(|pattern| expand_naming(pattern, &scope.stem, &scope.rev, &variant))
        .unwrap_or_else(|| scope.stem.clone());
    let run_plan = match stem == scope.stem {
        true => first,
        false => start
            .job
            .run_plan(&stem, &request)
            .map_err(|e| e.to_string())?,
    };
    let job_dir = job_path
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .to_path_buf();
    let relative = folder_below(&run_plan.folder).ok_or_else(|| {
        format!(
            "the folder {:?} must be a folder beside the job file, with no `..` and no drive",
            run_plan.folder
        )
    })?;
    // A `.git` folder or a name Windows would change below the job file
    // (#3247), and a document's or a known library's place, for the folder
    // and the zip beside it (#4315).
    app.refuse_job_folder(&job_dir, &relative, &run_plan.packaging)
        .map_err(|why| why.render(&app.ui_state.i18n))?;
    let folder = job_dir.join(relative);
    // The host clock (`IoPorts::clock`) dates the release folder.
    let now = app.ui_state.io.clock.now();
    let packaging = &run_plan.packaging;
    let release = match packaging.release_folder {
        true => Some(
            checked_release_name(&stem, &scope.rev, &now)
                .map_err(|why| why.render(&app.ui_state.i18n))?,
        ),
        false => None,
    };
    // The pages print the date of this run (`read_clock`).
    app.read_clock();
    let build = app.output_job_work(&scope.source, &run_plan.plan.outputs, &variant)?;
    let checks_job = run_plan.validate.then(|| {
        let board = run_plan
            .plan
            .outputs
            .iter()
            .any(|output| output.kind.is_board())
            .then(|| {
                app.document_state
                    .document_project(&scope.source)
                    .and_then(Signex::project_board)
            })
            .flatten();
        app.validate_job(
            &scope.source,
            board.as_deref(),
            (build.bom_errors, build.bom_warnings),
        )
    });
    let groups = packaging.group_folders.then(|| {
        run_plan
            .plan
            .outputs
            .iter()
            .map(|output| (output.name.clone(), output.kind.group()))
            .collect::<BTreeMap<_, _>>()
    });
    let nodes: Vec<FlowNode> = run_plan
        .plan
        .outputs
        .iter()
        .map(|output| FlowNode {
            name: output.name.clone(),
            kind: output.kind,
            state: NodeState::Pending,
            files: 0,
            log: Vec::new(),
        })
        .collect();
    let validate = checks_job.as_ref().map(|_| FlowNode {
        name: "Validate".to_string(),
        kind: signex_types::output_job::OutputKind::Bom,
        state: NodeState::Pending,
        files: 0,
        log: Vec::new(),
    });
    let id = app.output_jobs_mut().runs.next_id();
    Ok(JobRun {
        id,
        job: job_path.clone(),
        project: scope.project,
        profile: run_plan.profile.clone(),
        variant: variant.clone(),
        trigger: start.trigger,
        stage: RunStage::Generating,
        validate,
        nodes,
        package: NodeState::Pending,
        checks: None,
        on_errors: run_plan.on_errors,
        on_warnings: run_plan.on_warnings,
        started: now.format("%Y-%m-%d %H:%M:%S").to_string(),
        started_at: Stopwatch::start(),
        seconds: 0,
        report: JobReport {
            job: job_path.display().to_string(),
            folder: folder.display().to_string(),
            variant,
            skipped: run_plan.plan.skipped.clone(),
            warnings: build.warnings,
            profile: run_plan.profile,
            ..JobReport::default()
        },
        stopped: None,
        is_package_unknown: false,
        viewable: Vec::new(),
        layout: Layout {
            project_dir: scope.project_dir,
            job_dir,
            folder,
            release,
            groups,
            zip: packaging.zip,
            clear: packaging.clear_folder,
            job: job_path.clone(),
            written_lists: super::written::lists_dir(),
        },
        work: build.work.into_iter().map(Some).collect(),
        built: Vec::new(),
        checks_job,
        asked_by: start.asked_by.clone(),
        waiting: None,
        package_work: None,
        start: StartRun {
            waiting: None,
            ..start.clone()
        },
        hold,
    })
}

/// The release folder's name on the day of `now`, refused unless it is one
/// plain folder name: a revision or a naming pattern from the job file can
/// hold `..` or a separator, and the folder is made from it (#3247).
fn checked_release_name(
    stem: &str,
    rev: &str,
    now: &chrono::DateTime<chrono::Local>,
) -> Result<String, signex_i18n::Translatable> {
    let name = release_folder_name(stem, rev, &now.format("%Y-%m-%d").to_string());
    match is_plain_name(&name) {
        true => Ok(name),
        false => Err(signex_i18n::Translatable::new(
            signex_i18n::ids::OUTPUT_JOB_RELEASE_NAME_NOT_PLAIN,
        )
        .arg("name", format!("{name:?}"))),
    }
}

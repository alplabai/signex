//! The tab's actions (mockup rows 114 and 193b): Run profile and Run
//! Selected (the job is saved first, so a run reads what its file holds),
//! the question a stopped Validate asks, Show in DRC / ERC, and the
//! summary's Open folder, Copy path, the command line for CI and View in
//! Gerber Viewer.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_types::output_job::{OutputJob, RunResult, RunTrigger};

use super::JobTabMsg;
use crate::app::gerber_viewer::RunOrigin;
use crate::app::output_job::pipeline::{JobFrom, StartRun};
use crate::app::output_job::run::RunAsk;
use crate::app::{Message, Signex};
use crate::menu_bar::MenuMessage;

/// What a run wrote that the summary acts on: its folder, the files the
/// Gerber Viewer reads and where it came from.
pub(crate) struct RunPlace {
    pub folder: PathBuf,
    pub viewable: Vec<String>,
    pub origin: RunOrigin,
    pub complete: bool,
}

/// The command line that runs `profile` of the job at `job` with no window
/// (mockup row 114, "Command line, for CI"): the sheets and board the run
/// reads are opened first, all paths relative to the project folder. It runs
/// `--headless`: the agent channel takes no file path.
pub(crate) fn command_line(
    project_file: &str,
    opens: &[String],
    job: &str,
    profile: Option<&str>,
) -> String {
    let mut lines: Vec<String> = opens
        .iter()
        .map(|path| serde_json::json!({"id": "open_document", "args": {"path": path}}).to_string())
        .collect();
    let mut args = serde_json::json!({"path": job});
    if let Some(profile) = profile {
        args["profile"] = serde_json::Value::String(profile.to_string());
    }
    lines.push(serde_json::json!({"id": "run_output_job", "args": args}).to_string());
    let quoted: Vec<String> = lines
        .iter()
        .map(|line| format!("'{}'", line.replace('\'', "'\\''")))
        .collect();
    format!(
        "printf '%s\\n' {} | signex-cli run {project_file} --headless --allow export",
        quoted.join(" ")
    )
}

impl Signex {
    /// Run profile or Run Selected: a job with unsaved edits is saved first
    /// and run when the write lands.
    pub(super) fn run_job_from_tab(&mut self, job: &Path, selected: bool) -> Task<Message> {
        run_job_from_tab(self, job, selected)
    }

    /// Start the run of the tab's shown profile from its saved draft.
    pub(crate) fn start_tab_run(&mut self, job: &Path, selected: bool) -> Task<Message> {
        start_tab_run(self, job, selected)
    }

    /// The person answered the question of the run going now.
    pub(super) fn answer_job_from_tab(&mut self, job: &Path, go_on: bool) -> Task<Message> {
        answer_job_from_tab(self, job, go_on)
    }

    /// Show in DRC (or ERC): the check that stopped the run opens on its
    /// document, as Run DRC / Run ERC show it.
    pub(super) fn show_job_check(&mut self, job: &Path) -> Task<Message> {
        show_job_check(self, job)
    }

    /// Where the run the tab's summary shows wrote: the picked history row,
    /// else this session's newest run, else the newest history row.
    pub(crate) fn job_run_place(&self, job: &Path, row: Option<usize>) -> Option<RunPlace> {
        job_run_place(self, job, row)
    }

    fn shown_run_place(&self, job: &Path) -> Option<RunPlace> {
        shown_run_place(self, job)
    }

    /// Open folder: the folder the run wrote, in the file manager, off the
    /// update thread.
    pub(super) fn open_job_run_folder(&mut self, job: &Path) -> Task<Message> {
        open_job_run_folder(self, job)
    }

    /// Copy path: the run's folder on the clipboard.
    pub(super) fn copy_job_run_path(&mut self, job: &Path) -> Task<Message> {
        copy_job_run_path(self, job)
    }

    /// The command line for CI of the shown profile.
    pub(crate) fn job_command_line(&self, job: &Path) -> Option<String> {
        job_command_line(self, job)
    }

    pub(super) fn copy_job_command(&mut self, job: &Path) -> Task<Message> {
        copy_job_command(self, job)
    }

    /// View in Gerber Viewer (mockup row 193b): the files of the run that
    /// the viewer reads open in its tab, which names the run. A stopped run
    /// wrote nothing, so it has none.
    pub(crate) fn view_job_run_in_gerber(
        &mut self,
        job: &Path,
        row: Option<usize>,
    ) -> Task<Message> {
        view_job_run_in_gerber(self, job, row)
    }
}

fn run_job_from_tab(app: &mut Signex, job: &Path, selected: bool) -> Task<Message> {
    if !app.document_state.output_jobs.contains_key(job) {
        return Task::none();
    }
    if app.document_state.is_document_dirty(job) {
        if let Some(ui) = app.output_jobs_mut().tabs.get_mut(job) {
            ui.run_after_save = Some(selected);
        }
        return app.write_output_job_draft(job, None);
    }
    app.start_tab_run(job, selected)
}

fn start_tab_run(app: &mut Signex, job: &Path, selected: bool) -> Task<Message> {
    let Some(draft) = app.document_state.output_jobs.get(job).cloned() else {
        return Task::none();
    };
    if let Ok(scope) = app.output_job_scope(job) {
        app.commit_drafts_in_scope_of(Some(&scope.source));
    }
    let trigger = match selected {
        true => RunTrigger::Selected,
        false => RunTrigger::Manual,
    };
    let ask = RunAsk {
        profile: app.shown_profile_name(job),
        selected,
        trigger: Some(trigger),
        ..RunAsk::default()
    };
    app.start_job_run(StartRun {
        job_path: job.to_path_buf(),
        job: draft,
        from: JobFrom::tab_now(app, job),
        ask,
        asked_by: app.window_subject(),
        trigger,
        waiting: None,
    })
}

fn answer_job_from_tab(app: &mut Signex, job: &Path, go_on: bool) -> Task<Message> {
    let Some(run) = app.output_jobs().runs.running(job).map(|run| run.id) else {
        return Task::none();
    };
    app.answer_job_run(run, go_on)
}

fn show_job_check(app: &mut Signex, job: &Path) -> Task<Message> {
    let drc = app
        .output_jobs()
        .runs
        .latest(job)
        .and_then(|run| run.checks.as_ref())
        .is_some_and(|checks| checks.failing.contains(&"drc"));
    let target = match drc {
        true => app
            .document_state
            .document_project(job)
            .and_then(Signex::project_board),
        false => app.output_job_scope(job).ok().map(|scope| scope.source),
    };
    if let Some(path) = target {
        app.activate_tab_for_path(&path);
    }
    let command = if drc { "run_drc" } else { "run_erc" };
    match crate::keymap::AppCommandId::new(command) {
        Ok(id) => Task::done(Message::Menu(MenuMessage::Command(id))),
        Err(_) => Task::none(),
    }
}

fn job_run_place(app: &Signex, job: &Path, row: Option<usize>) -> Option<RunPlace> {
    let draft = app.document_state.output_jobs.get(job);
    let job_dir = job.parent().unwrap_or_else(|| Path::new(""));
    let from_record = |draft: &OutputJob, index: usize| {
        let record = draft.history.get(index)?;
        Some(RunPlace {
            folder: job_dir.join(&record.folder),
            viewable: record.viewable.clone(),
            origin: RunOrigin {
                job: job.to_path_buf(),
                profile: record.profile.clone(),
                variant: record.variant.clone(),
                started: record.started.clone(),
                folder: job_dir.join(&record.folder),
            },
            complete: record.result == RunResult::Complete,
        })
    };
    if let Some(index) = row {
        return draft.and_then(|draft| from_record(draft, index));
    }
    if let Some(run) = app
        .output_jobs()
        .runs
        .latest(job)
        .filter(|run| !run.is_running())
    {
        let folder = PathBuf::from(&run.report.folder);
        return Some(RunPlace {
            folder: folder.clone(),
            viewable: run.viewable.clone(),
            origin: RunOrigin {
                job: job.to_path_buf(),
                profile: run.profile.clone(),
                variant: run.variant.clone(),
                started: run.started.clone(),
                folder,
            },
            complete: run.stopped.is_none(),
        });
    }
    draft.and_then(|draft| from_record(draft, 0))
}

fn shown_run_place(app: &Signex, job: &Path) -> Option<RunPlace> {
    let row = app
        .output_jobs()
        .tabs
        .get(job)
        .and_then(|ui| ui.history_pick);
    app.job_run_place(job, row)
}

fn open_job_run_folder(app: &mut Signex, job: &Path) -> Task<Message> {
    let Some(place) = app.shown_run_place(job) else {
        return Task::none();
    };
    let opener = app.ui_state.io.opener;
    let folder = place.folder;
    let target = folder.clone();
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || {
            opener.view(&target).map_err(|err| err.to_string())
        }),
        move |result| match result.and_then(|opened| opened) {
            Ok(()) => Message::noop(),
            Err(why) => Message::from(JobTabMsg::FolderOpenFailed { folder, why }),
        },
    )
}

fn copy_job_run_path(app: &mut Signex, job: &Path) -> Task<Message> {
    match app.shown_run_place(job) {
        Some(place) => crate::io_ports::copy_text(place.folder.display().to_string()),
        None => Task::none(),
    }
}

fn job_command_line(app: &Signex, job: &Path) -> Option<String> {
    let project = app.document_state.document_project(job)?;
    let dir = project.dir();
    let relative = |path: &Path| {
        path.strip_prefix(dir)
            .unwrap_or(path)
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/")
    };
    let mut opens: Vec<String> = Vec::new();
    if let Ok(scope) = app.output_job_scope(job) {
        opens.push(relative(&scope.source));
    }
    let draft = app.document_state.output_jobs.get(job);
    let has_board_output = draft.is_some_and(|draft| {
        draft
            .outputs
            .iter()
            .any(|output| output.known_kind().is_some_and(|kind| kind.is_board()))
    });
    if has_board_output && let Some(board) = Signex::project_board(project) {
        opens.push(relative(&board));
    }
    let file = project
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let profile = app.shown_profile_name(job);
    Some(command_line(
        &file,
        &opens,
        &relative(job),
        profile.as_deref(),
    ))
}

fn copy_job_command(app: &mut Signex, job: &Path) -> Task<Message> {
    match app.job_command_line(job) {
        Some(line) => crate::io_ports::copy_text(line),
        None => Task::none(),
    }
}

fn view_job_run_in_gerber(app: &mut Signex, job: &Path, row: Option<usize>) -> Task<Message> {
    let row = row.or_else(|| {
        app.output_jobs()
            .tabs
            .get(job)
            .and_then(|ui| ui.history_pick)
    });
    let Some(place) = app.job_run_place(job, row).filter(|place| place.complete) else {
        crate::diagnostics::log_info("Export Job: this run wrote no files to view");
        return Task::none();
    };
    if place.viewable.is_empty() {
        crate::diagnostics::log_info("Export Job: this run wrote no Gerber or drill file to view");
        return Task::none();
    }
    let paths: Vec<PathBuf> = place
        .viewable
        .iter()
        .map(|file| place.folder.join(file))
        .collect();
    app.open_gerber_paths_from_run(paths, place.origin)
}

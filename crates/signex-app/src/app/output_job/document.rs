//! An Export Job as a document (#1299, mockup row 114): the tab opens on a
//! draft read off the UI thread, an edit marks the job's path dirty (the
//! tab's dot, Save All and the quit gate read it), and Ctrl+S writes the
//! draft crash-safely. One write of a job is in flight at a time; an edit
//! made meanwhile is written after it. A closed tab with unsaved edits keeps
//! its draft until it is saved or discarded. A save compares the file with
//! what it held when the job was read or last written by the app, and
//! writes nothing over a change made outside it: the File Changed on Disk
//! card then offers Overwrite or Reload (`disk.rs`, #3749).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::ids;
use signex_types::output_job::{OUTPUT_JOB_EXTENSION, OutputJob, encode_output_job};

use super::OutputJobMsg;
use crate::app::agent::WaitingCommand;
use crate::app::command::CommandOutcome;
use crate::app::output_job::file::{RecordWrite, read_output_job_hashed};
use crate::app::output_job::tab::OutputJobUi;
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::persist::{ContentHash, DiskDrift, SaveOutcome};

/// One job's write in flight, and whether the draft changed since.
#[derive(Debug, Default)]
pub(crate) struct SaveSlot {
    pub(crate) in_flight: bool,
    pub(crate) again: bool,
    /// Calls answered once the write in flight lands.
    pub(crate) waiting: Vec<WaitingCommand>,
    /// Calls that asked while it ran: the write after it carries their
    /// changes, so they are answered when that one lands.
    pub(crate) queued: Vec<WaitingCommand>,
    /// The write after it overwrites an outside change: the person chose
    /// Overwrite on the File Changed on Disk card.
    pub(crate) overwrite: bool,
}

pub(crate) type SaveSlots = HashMap<PathBuf, SaveSlot>;

impl OutputJobUi {
    /// A run record's write to `job` starts.
    pub(crate) fn begin_recording(&mut self, job: &Path) {
        *self.recording.entry(job.to_path_buf()).or_default() += 1;
    }

    /// A run record's write to `job` ended.
    fn end_recording(&mut self, job: &Path) {
        if let Some(count) = self.recording.get_mut(job) {
            *count -= 1;
            if *count == 0 {
                self.recording.remove(job);
            }
        }
    }
}

/// Why a job's files are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListPurpose {
    /// View ▸ Panels ▸ Export Jobs: open the project's job.
    Open,
    /// New Export Job: pick a free name.
    New,
}

/// What happened to a job file, namespaced under `OutputJobMsg::Document`.
#[derive(Debug, Clone)]
pub enum JobDocMsg {
    /// A job file was read for its tab, with the fingerprint of its text.
    Loaded {
        path: PathBuf,
        result: Result<(OutputJob, ContentHash), String>,
    },
    /// The File Changed on Disk card's Reload read the job file: `draft` is
    /// the draft when the read began, so edits made meanwhile are kept.
    Reloaded {
        path: PathBuf,
        draft: Box<OutputJob>,
        result: Result<(OutputJob, ContentHash), String>,
    },
    /// A queued File Changed on Disk card's file was compared again with
    /// its last read or save: how it differs now, or why it was not read.
    DiskCardRechecked {
        path: PathBuf,
        result: Result<Option<DiskDrift>, String>,
    },
    /// A draft write finished: what was written and its fingerprint, and
    /// what the write did, or why it failed.
    Written {
        path: PathBuf,
        saved: Box<OutputJob>,
        hash: ContentHash,
        result: Result<SaveOutcome, String>,
        hold: Option<crate::autosave::SaveHold>,
    },
    /// The `.snxout` files of a project folder were listed.
    Listed {
        folder: PathBuf,
        stem: String,
        purpose: ListPurpose,
        result: Result<Vec<PathBuf>, String>,
    },
    /// A command's read or write of a job file finished: its answer.
    CommandDone {
        job: PathBuf,
        waiting: Box<WaitingCommand>,
        result: Result<serde_json::Value, String>,
    },
}

impl From<JobDocMsg> for Message {
    fn from(msg: JobDocMsg) -> Self {
        Message::from(OutputJobMsg::Document(msg))
    }
}

/// The `.snxout` files directly in `folder`, sorted. Blocking.
pub(crate) fn list_jobs(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let mut jobs = Vec::new();
    let entries = std::fs::read_dir(folder)
        .map_err(|e| format!("could not list {}: {e}", folder.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let is_job = path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case(OUTPUT_JOB_EXTENSION));
        if is_job {
            jobs.push(path);
        }
    }
    jobs.sort();
    Ok(jobs)
}

/// The first of `<stem>.snxout`, `<stem>-2.snxout`, ... in `folder` that
/// neither `taken` nor `drafts` names, compared without case.
pub(crate) fn free_job_path(
    folder: &Path,
    stem: &str,
    taken: &[PathBuf],
    drafts: &[PathBuf],
) -> PathBuf {
    let used = |candidate: &Path| {
        taken.iter().chain(drafts).any(|p| {
            p.file_name()
                .zip(candidate.file_name())
                .is_some_and(|(a, b)| {
                    a.to_string_lossy()
                        .eq_ignore_ascii_case(&b.to_string_lossy())
                })
                && p.parent() == candidate.parent()
        })
    };
    let mut n = 1;
    loop {
        let name = match n {
            1 => format!("{stem}.{OUTPUT_JOB_EXTENSION}"),
            n => format!("{stem}-{n}.{OUTPUT_JOB_EXTENSION}"),
        };
        let candidate = folder.join(name);
        if !used(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

impl Signex {
    /// Open `job` in its tab, or focus the tab that shows it. The file is
    /// read off the UI thread unless its draft is held already.
    pub(crate) fn open_output_job_tab(&mut self, job: PathBuf) -> Task<Message> {
        open_output_job_tab(self, job)
    }

    /// Read `job` for its tab off the UI thread. The read holds the file
    /// lock, so it lands wholly before or after a run record's write.
    fn read_job_for_tab(&self, job: PathBuf) -> Task<Message> {
        read_job_for_tab(self, job)
    }

    fn focus_tab_at(&mut self, idx: usize) {
        focus_tab_at(self, idx)
    }

    /// The tab's title: `fab.snxout — Export Job` (mockup row 167).
    pub(crate) fn output_job_tab_title(&self, job: &Path) -> String {
        output_job_tab_title(self, job)
    }

    /// View ▸ Panels ▸ Export Jobs (mockup row 114): focus the Export Job
    /// tab of the project in view, else open the project's job (the first
    /// by name), else a new one.
    pub(crate) fn open_project_output_job(&mut self) -> Task<Message> {
        open_project_output_job(self)
    }

    /// List the `.snxout` files of the project in view off the UI thread:
    /// for View ▸ Panels ▸ Export Jobs (`Open`) or New Export Job (`New`).
    pub(crate) fn list_project_jobs(&mut self, purpose: ListPurpose) -> Task<Message> {
        list_project_jobs(self, purpose)
    }

    /// Route a job document message.
    pub(crate) fn dispatch_job_doc_message(&mut self, msg: JobDocMsg) -> Task<Message> {
        dispatch_job_doc_message(self, msg)
    }

    fn output_job_loaded(
        &mut self,
        path: PathBuf,
        result: Result<(OutputJob, ContentHash), String>,
    ) -> Task<Message> {
        output_job_loaded(self, path, result)
    }

    /// The project's jobs are listed: open the first, or start a new one.
    fn project_jobs_listed(
        &mut self,
        folder: &Path,
        stem: &str,
        purpose: ListPurpose,
        result: Result<Vec<PathBuf>, String>,
    ) -> Task<Message> {
        project_jobs_listed(self, folder, stem, purpose, result)
    }

    /// A new, empty job at `path`, unsaved, in its tab: Save writes it.
    pub(crate) fn new_output_job_draft(&mut self, path: PathBuf) -> Task<Message> {
        new_output_job_draft(self, path)
    }

    /// Ctrl+S or Save All on `job`: write its draft. A draft that cannot be
    /// saved (two outputs of one name, ...) is refused and named.
    pub(crate) fn write_output_job_draft(
        &mut self,
        job: &Path,
        waiting: Option<WaitingCommand>,
    ) -> Task<Message> {
        write_output_job_draft(self, job, waiting)
    }

    /// [`Self::write_output_job_draft`] answering every call in `waiting`
    /// when this write lands. With `overwrite` the file is not compared
    /// with the baseline: the person chose to replace an outside change.
    pub(super) fn write_job_draft_for(
        &mut self,
        job: &Path,
        waiting: Vec<WaitingCommand>,
        overwrite: bool,
    ) -> Task<Message> {
        let Some(draft) = self.document_state.output_jobs.get(job).cloned() else {
            return self.answer_job_write(job, waiting, &Err("no open Export Job".to_string()));
        };
        let text = match encode_output_job(&draft) {
            Ok(text) => text,
            Err(why) => {
                let why = why.to_string();
                self.refuse_output_job(job, &why);
                return self.answer_job_write(job, waiting, &Err(why));
            }
        };
        if let Err(why) = self.refuse_while_project_moves(job, "save") {
            return self.answer_job_write(job, waiting, &Err(why.to_string()));
        }
        // A run record being added to the file is the app's own write: the
        // save waits for it rather than take it for an outside change.
        let recording = self.output_jobs().recording.contains_key(job);
        let slot = self
            .output_jobs_mut()
            .saves
            .entry(job.to_path_buf())
            .or_default();
        if slot.in_flight || recording {
            slot.queued.extend(waiting);
            slot.again = true;
            slot.overwrite |= overwrite;
            return Task::none();
        }
        slot.waiting.extend(waiting);
        slot.in_flight = true;
        let hold = self.document_state.autosave.hold_for_save();
        let hash = ContentHash::of(text.as_bytes());
        let save = self.document_state.begin_document_save(
            job.to_path_buf(),
            text.into_bytes(),
            overwrite,
        );
        let path = job.to_path_buf();
        let lock = self.output_jobs().file_lock.clone();
        Task::perform(
            crate::io_ports::worker::run_job(move || {
                let _held = lock.hold();
                save.run()
            }),
            move |result| {
                Message::from(JobDocMsg::Written {
                    path,
                    saved: Box::new(draft),
                    hash,
                    result: result.and_then(|written| written),
                    hold: Some(hold),
                })
            },
        )
    }

    /// What a save's write did, as the save's result: anything but written
    /// is a refusal, worded for the person.
    fn job_save_result(&self, result: Result<SaveOutcome, String>) -> Result<(), String> {
        job_save_result(self, result)
    }

    /// A write landed: the draft reads clean when it still equals what was
    /// written; a draft that changed meanwhile is written again.
    fn output_job_written(
        &mut self,
        path: PathBuf,
        saved: OutputJob,
        hash: ContentHash,
        result: Result<SaveOutcome, String>,
    ) -> Task<Message> {
        output_job_written(self, path, saved, hash, result)
    }

    /// Answer each call in `waiting` with the save's `result`.
    fn answer_job_write(
        &mut self,
        job: &Path,
        waiting: Vec<WaitingCommand>,
        result: &Result<(), String>,
    ) -> Task<Message> {
        answer_job_write(self, job, waiting, result)
    }

    /// A run record landed in the job file (`pipeline/finish.rs`): see
    /// [`Self::settle_run_record`]. A tab read that landed while the record
    /// was written is taken again now (`output_job_loaded`).
    pub(crate) fn output_job_recorded(
        &mut self,
        job: PathBuf,
        result: Result<RecordWrite, String>,
    ) -> Task<Message> {
        output_job_recorded(self, job, result)
    }

    /// The tab's read of `job` that waits for its run records, once the
    /// last of them landed; read once, after them.
    fn read_after_record(&mut self, job: &Path) -> Task<Message> {
        read_after_record(self, job)
    }

    /// Added to the file a held draft's saves compare with, a run record is
    /// the app's own write and becomes their baseline; added to a file
    /// changed outside the app, the baseline stays and the next save
    /// refuses. A save that waited for the record starts. A read of the
    /// file for its tab that is under way is taken again when it lands
    /// (`output_job_loaded`).
    fn settle_run_record(
        &mut self,
        job: PathBuf,
        result: Result<RecordWrite, String>,
    ) -> Task<Message> {
        settle_run_record(self, job, result)
    }

    /// Close the Export Job tab at `idx`. With `park_dirty`, a draft with
    /// unsaved edits stays held (its dot moves to Save All and the quit
    /// gate); otherwise the draft goes with the tab.
    pub(crate) fn close_output_job_tab(
        &mut self,
        idx: usize,
        park_dirty: bool,
        keep_session: bool,
    ) -> Task<Message> {
        close_output_job_tab(self, idx, park_dirty, keep_session)
    }

    /// A discard of `job`'s edits: a draft parked with no tab goes, so the
    /// next open reads the file.
    pub(crate) fn discard_parked_output_job(&mut self, job: &Path) {
        discard_parked_output_job(self, job)
    }

    /// A job file was renamed or saved under a new name: its draft, view
    /// state and dirty mark follow it.
    pub(crate) fn rekey_output_job(&mut self, from: &Path, to: &Path) {
        rekey_output_job(self, from, to)
    }
}

fn open_output_job_tab(app: &mut Signex, job: PathBuf) -> Task<Message> {
    if let Some(idx) = app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.kind.is_output_job() && tab.path == job)
    {
        app.focus_tab_at(idx);
        return Task::none();
    }
    let title = app.output_job_tab_title(&job);
    let project_id = app.document_state.project_for_path(&job).map(|p| p.id);
    app.document_state.tabs.push(TabInfo {
        title,
        path: job.clone(),
        project_id,
        kind: TabKind::OutputJob,
    });
    let idx = app.document_state.tabs.len() - 1;
    app.focus_tab_at(idx);
    let held = app.document_state.output_jobs.contains_key(&job);
    let ui = app.output_jobs_mut().tabs.entry(job.clone()).or_default();
    if held {
        return Task::none();
    }
    ui.loading = true;
    app.read_job_for_tab(job)
}

fn read_job_for_tab(app: &Signex, job: PathBuf) -> Task<Message> {
    let reading = job.clone();
    let lock = app.output_jobs().file_lock.clone();
    Task::perform(
        crate::io_ports::worker::run_job(move || {
            let _held = lock.hold();
            read_output_job_hashed(&reading).map_err(|e| e.to_string())
        }),
        move |result| {
            Message::from(JobDocMsg::Loaded {
                path: job,
                result: result.and_then(|read| read),
            })
        },
    )
}

fn focus_tab_at(app: &mut Signex, idx: usize) {
    if idx != app.document_state.active_tab {
        app.park_active_schematic_session();
        app.document_state.active_tab = idx;
        app.sync_active_tab();
    }
}

fn output_job_tab_title(app: &Signex, job: &Path) -> String {
    let file = job
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    app.ui_state.i18n.message_plain(
        signex_i18n::ids::OUTPUT_JOB_TAB_TITLE,
        &[("file", signex_i18n::Arg::from(file))],
    )
}

fn open_project_output_job(app: &mut Signex) -> Task<Message> {
    let dir = app
        .document_state
        .active_document_project()
        .map(|project| project.dir().to_path_buf());
    let shown = dir.as_deref().and_then(|dir| {
        app.document_state
            .tabs
            .iter()
            .find(|tab| tab.kind.is_output_job() && tab.path.parent() == Some(dir))
            .map(|tab| tab.path.clone())
    });
    match shown {
        Some(job) => app.open_output_job_tab(job),
        None => app.list_project_jobs(ListPurpose::Open),
    }
}

fn list_project_jobs(app: &mut Signex, purpose: ListPurpose) -> Task<Message> {
    let Some(project) = app.document_state.active_document_project() else {
        crate::diagnostics::log_info("Export Jobs: open a project first");
        return Task::none();
    };
    let folder = project.dir().to_path_buf();
    let stem = project
        .path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "outputs".to_string());
    let listing = folder.clone();
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || list_jobs(&listing)),
        move |result| {
            Message::from(JobDocMsg::Listed {
                folder,
                stem,
                purpose,
                result: result.and_then(|jobs| jobs),
            })
        },
    )
}

fn dispatch_job_doc_message(app: &mut Signex, msg: JobDocMsg) -> Task<Message> {
    match msg {
        JobDocMsg::Loaded { path, result } => app.output_job_loaded(path, result),
        JobDocMsg::Reloaded {
            path,
            draft,
            result,
        } => app.output_job_reloaded(path, *draft, result),
        JobDocMsg::DiskCardRechecked { path, result } => {
            app.output_job_disk_card_rechecked(path, result);
            Task::none()
        }
        JobDocMsg::Written {
            path,
            saved,
            hash,
            result,
            hold: _hold,
        } => app.output_job_written(path, *saved, hash, result),
        JobDocMsg::Listed {
            folder,
            stem,
            purpose,
            result,
        } => app.project_jobs_listed(&folder, &stem, purpose, result),
        JobDocMsg::CommandDone {
            job,
            waiting,
            result,
        } => app.job_command_done(job, *waiting, result),
    }
}

fn output_job_loaded(
    app: &mut Signex,
    path: PathBuf,
    result: Result<(OutputJob, ContentHash), String>,
) -> Task<Message> {
    // A run record written while the read ran may postdate what was
    // read: the file is read again, so its fingerprint is the baseline.
    // While a record is still being written, the read waits for it
    // (`read_after_record`) instead of repeating back to back.
    let held = app.document_state.output_jobs.contains_key(&path);
    let recording = app.output_jobs().recording.contains_key(&path);
    let ui = app.output_jobs_mut().tabs.entry(path.clone()).or_default();
    let raced = std::mem::take(&mut ui.record_landed);
    if recording && result.is_ok() && !held {
        ui.read_after_record = true;
        return Task::none();
    }
    if raced && result.is_ok() && !held {
        return app.read_job_for_tab(path);
    }
    ui.loading = false;
    match result {
        Ok((job, hash)) => {
            ui.read_error = None;
            app.output_jobs_mut().auto.remember(&path, &job);
            // A draft held meanwhile keeps its own baseline.
            if !app.document_state.output_jobs.contains_key(&path) {
                app.document_state.install_read_output_job(path, job, hash);
            }
        }
        Err(why) => {
            crate::diagnostics::log_warning(format!(
                "Export Job {} could not be read: {why}",
                path.display()
            ));
            ui.read_error = Some(why);
        }
    }
    Task::none()
}

fn project_jobs_listed(
    app: &mut Signex,
    folder: &Path,
    stem: &str,
    purpose: ListPurpose,
    result: Result<Vec<PathBuf>, String>,
) -> Task<Message> {
    let jobs = match result {
        Ok(jobs) => jobs,
        Err(why) => {
            crate::diagnostics::log_warning(format!("Export Jobs: {why}"));
            return Task::none();
        }
    };
    if purpose == ListPurpose::Open
        && let Some(first) = jobs.first()
    {
        return app.open_output_job_tab(first.clone());
    }
    let drafts: Vec<PathBuf> = app.document_state.output_jobs.keys().cloned().collect();
    let path = free_job_path(folder, stem, &jobs, &drafts);
    app.new_output_job_draft(path)
}

fn new_output_job_draft(app: &mut Signex, path: PathBuf) -> Task<Message> {
    app.document_state.start_output_job_draft(&path);
    app.open_output_job_tab(path)
}

fn write_output_job_draft(
    app: &mut Signex,
    job: &Path,
    waiting: Option<WaitingCommand>,
) -> Task<Message> {
    app.write_job_draft_for(job, waiting.into_iter().collect(), false)
}

fn job_save_result(app: &Signex, result: Result<SaveOutcome, String>) -> Result<(), String> {
    let id = match result? {
        SaveOutcome::Written => return Ok(()),
        SaveOutcome::DiskChanged(_) => ids::OUTPUT_JOB_SAVE_CHANGED,
        SaveOutcome::Superseded => ids::OUTPUT_JOB_SAVE_SUPERSEDED,
    };
    Err(app.ui_state.i18n.message_plain(id, &[]))
}

fn output_job_written(
    app: &mut Signex,
    path: PathBuf,
    saved: OutputJob,
    hash: ContentHash,
    result: Result<SaveOutcome, String>,
) -> Task<Message> {
    app.document_state.finish_document_save(&path);
    let drift = match &result {
        Ok(SaveOutcome::DiskChanged(drift)) => Some(*drift),
        _ => None,
    };
    let result = app.job_save_result(result);
    let slot = app
        .output_jobs_mut()
        .saves
        .remove(&path)
        .unwrap_or_default();
    if let Err(why) = &result {
        crate::diagnostics::log_warning(format!(
            "Export Job {} was not saved: {why}",
            path.display()
        ));
        match drift {
            Some(drift) => app.raise_output_job_disk_conflict(path.clone(), drift),
            None => app.refuse_output_job(&path, why),
        }
    } else {
        log::info!("Export Job saved: {}", path.display());
        // An earlier refusal's card would offer Overwrite over what
        // this save now knows the file holds.
        app.document_view.drop_disk_cards(&path);
        app.document_state.set_save_baseline(path.clone(), hash);
        app.output_jobs_mut().auto.remember(&path, &saved);
        let unchanged = app.document_state.output_jobs.get(&path) == Some(&saved);
        if unchanged {
            app.document_state.mark_document_clean(&path);
        }
        // A clean draft with no tab was loaded for a command only.
        if unchanged && !app.has_output_job_tab(&path) {
            app.document_state.output_jobs.remove(&path);
        }
    }
    // A draft dropped above was written whole: its queued calls are
    // answered by this write.
    let follows =
        slot.again && result.is_ok() && app.document_state.output_jobs.contains_key(&path);
    let mut tasks = vec![app.answer_job_write(&path, slot.waiting, &result)];
    if follows {
        tasks.push(app.write_job_draft_for(&path, slot.queued, slot.overwrite));
    } else {
        tasks.push(app.answer_job_write(&path, slot.queued, &result));
    }
    // A run asked for before the save starts once the last write lands;
    // a failed write drops it.
    if !follows {
        let pending = app
            .output_jobs_mut()
            .tabs
            .get_mut(&path)
            .and_then(|ui| ui.run_after_save.take());
        if let Some(selected) = pending
            && result.is_ok()
        {
            tasks.push(app.start_tab_run(&path, selected));
        }
    }
    Task::batch(tasks)
}

fn answer_job_write(
    app: &mut Signex,
    job: &Path,
    waiting: Vec<WaitingCommand>,
    result: &Result<(), String>,
) -> Task<Message> {
    let tasks: Vec<Task<Message>> = waiting
        .into_iter()
        .map(|waiting| {
            let outcome = match result {
                Ok(()) => CommandOutcome::Answered(serde_json::json!({
                    "job": job.display().to_string(),
                    "saved": true,
                })),
                Err(why) => super::operands::job_refusal(job, why.clone()),
            };
            app.finish_completed_command(waiting, job, move |_| outcome)
        })
        .collect();
    Task::batch(tasks)
}

fn output_job_recorded(
    app: &mut Signex,
    job: PathBuf,
    result: Result<RecordWrite, String>,
) -> Task<Message> {
    let settled = app.settle_run_record(job.clone(), result);
    Task::batch([settled, app.read_after_record(&job)])
}

fn read_after_record(app: &mut Signex, job: &Path) -> Task<Message> {
    if app.output_jobs().recording.contains_key(job) {
        return Task::none();
    }
    let Some(ui) = app.output_jobs_mut().tabs.get_mut(job) else {
        return Task::none();
    };
    if !std::mem::take(&mut ui.read_after_record) {
        return Task::none();
    }
    ui.record_landed = false;
    app.read_job_for_tab(job.to_path_buf())
}

fn settle_run_record(
    app: &mut Signex,
    job: PathBuf,
    result: Result<RecordWrite, String>,
) -> Task<Message> {
    app.output_jobs_mut().end_recording(&job);
    if let Some(ui) = app.output_jobs_mut().tabs.get_mut(&job)
        && ui.loading
    {
        ui.record_landed = true;
    }
    match result {
        Ok(write) => {
            app.document_state
                .advance_save_baseline(&job, write.before, write.after);
        }
        Err(why) => crate::diagnostics::log_warning(format!(
            "Export Job {}: the run was not kept in its history: {why}",
            job.display()
        )),
    }
    if app.output_jobs().recording.contains_key(&job) {
        return Task::none();
    }
    let waited = app
        .output_jobs()
        .saves
        .get(&job)
        .is_some_and(|slot| slot.again && !slot.in_flight);
    if !waited {
        return Task::none();
    }
    let slot = app.output_jobs_mut().saves.remove(&job).unwrap_or_default();
    app.write_job_draft_for(&job, slot.queued, slot.overwrite)
}

fn close_output_job_tab(
    app: &mut Signex,
    idx: usize,
    park_dirty: bool,
    keep_session: bool,
) -> Task<Message> {
    let path = app.document_state.tabs.remove(idx).path;
    app.output_jobs_mut().tabs.remove(&path);
    // A card still waiting its turn goes with the tab; one that is up
    // stays, and the next save asks again either way.
    app.document_view.drop_queued_disk_cards(&path);
    let dirty = app.document_state.is_document_dirty(&path);
    if !(park_dirty && dirty) {
        app.document_state.output_jobs.remove(&path);
    }
    let len = app.document_state.tabs.len();
    let active = app.document_state.active_tab;
    if active > 0 && (idx < active || active >= len) {
        app.document_state.active_tab = active - 1;
    }
    if keep_session {
        app.settle_document_tiling();
    } else {
        app.sync_active_tab();
    }
    app.refresh_panel_ctx();
    Task::none()
}

fn discard_parked_output_job(app: &mut Signex, job: &Path) {
    if !app.has_output_job_tab(job) {
        app.document_state.set_output_job(job.to_path_buf(), None);
    }
}

fn rekey_output_job(app: &mut Signex, from: &Path, to: &Path) {
    if let Some(draft) = app.document_state.output_jobs.remove(from) {
        app.document_state
            .output_jobs
            .insert(to.to_path_buf(), draft);
    }
    let ui = &mut app.ui_state.output_jobs;
    if let Some(view) = ui.tabs.remove(from) {
        ui.tabs.insert(to.to_path_buf(), view);
    }
    let title = app.output_job_tab_title(to);
    for tab in &mut app.document_state.tabs {
        if tab.kind.is_output_job() && tab.path == to {
            tab.title = title.clone();
        }
    }
}

#[cfg(test)]
#[path = "document_tests.rs"]
mod tests;

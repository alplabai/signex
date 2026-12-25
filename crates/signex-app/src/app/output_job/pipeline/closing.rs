//! Runs that go on after their project closes (before close, mockup row 114,
//! and any run still going then). Each is admitted while the project's
//! folder is still bound, and the folder's release waits for the last of
//! them, so such a run writes under a stamp minted before the close, never
//! a new one. Rules: write-ledger.md, "`ArtifactSink`: scope and timing".

use iced::Task;

use super::package_work::admit_package;
use super::{RunBook, RunMsg, RunStage};
use crate::app::core::ports::admission::OwedRelease;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The release of a closed project's folder, held for its runs.
pub(super) struct HeldRelease {
    project: ProjectId,
    release: OwedRelease,
    /// Whether the close's journal lines were written, which the release
    /// also waits for.
    is_flushed: bool,
}

impl RunBook {
    /// The runs of `project` that may still write. A run that asks the
    /// person writes nothing until it is answered, so it holds nothing.
    fn writing(&self, project: ProjectId) -> impl Iterator<Item = u64> + '_ {
        self.runs
            .values()
            .filter(move |run| run.project == project && run.is_running() && !run.is_asking())
            .map(|run| run.id)
    }
}

impl Signex {
    /// `project` closes and its folder is still bound: admit each of its
    /// runs that has yet to package.
    pub(crate) fn admit_closing_runs(&mut self, project: ProjectId) {
        admit_closing_runs(self, project)
    }

    /// Whether a run of `project` may still write.
    pub(crate) fn has_writing_runs(&self, project: ProjectId) -> bool {
        has_writing_runs(self, project)
    }

    /// Hold `release` until the last writing run of `project` ended and
    /// `flush`, the close's journal lines, was written: the task to run now.
    pub(crate) fn hold_release_for_runs(
        &mut self,
        project: ProjectId,
        release: OwedRelease,
        flush: Option<Task<Message>>,
    ) -> Task<Message> {
        hold_release_for_runs(self, project, release, flush)
    }

    /// Release the folder of the closed `project` once nothing holds it;
    /// nothing for a project still open.
    pub(super) fn release_after_runs(&mut self, project: ProjectId) -> Task<Message> {
        release_after_runs(self, project)
    }

    /// The journal lines of the closed `project` were written.
    pub(super) fn close_flushed(&mut self, project: ProjectId) -> Task<Message> {
        close_flushed(self, project)
    }
}

fn admit_closing_runs(app: &mut Signex, project: ProjectId) {
    let runs: Vec<u64> = app.output_jobs().runs.writing(project).collect();
    for id in runs {
        let Some(run) = app.output_jobs().runs.get(id) else {
            continue;
        };
        if run.stage == RunStage::Packaging {
            continue;
        }
        let admitted = admit_package(app, run);
        if let Some(run) = app.output_jobs_mut().runs.get_mut(id) {
            run.admitted_at_close = Some(admitted);
        }
    }
}

fn has_writing_runs(app: &Signex, project: ProjectId) -> bool {
    app.output_jobs().runs.writing(project).next().is_some()
}

fn hold_release_for_runs(
    app: &mut Signex,
    project: ProjectId,
    release: OwedRelease,
    flush: Option<Task<Message>>,
) -> Task<Message> {
    app.output_jobs_mut().runs.held.push(HeldRelease {
        project,
        release,
        is_flushed: flush.is_none(),
    });
    match flush {
        Some(flush) => flush.chain(Task::done(Message::from(RunMsg::CloseFlushed { project }))),
        None => Task::none(),
    }
}

fn release_after_runs(app: &mut Signex, project: ProjectId) -> Task<Message> {
    if app.has_writing_runs(project) {
        return Task::none();
    }
    let held = &mut app.output_jobs_mut().runs.held;
    let Some(at) = held
        .iter()
        .position(|held| held.project == project && held.is_flushed)
    else {
        return Task::none();
    };
    let release = held.swap_remove(at).release;
    app.run_root_release(release)
}

fn close_flushed(app: &mut Signex, project: ProjectId) -> Task<Message> {
    for held in &mut app.output_jobs_mut().runs.held {
        held.is_flushed |= held.project == project;
    }
    app.release_after_runs(project)
}

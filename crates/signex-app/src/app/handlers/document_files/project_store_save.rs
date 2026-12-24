//! A project file's save through the document store (write-ledger.md,
//! Stage D). One worker job, as `project_save.rs` describes: it creates the
//! pending libraries, then writes the `.snxprj` that lists them under the
//! save's stamp. A file that changed meanwhile is found before any library
//! is created, and again by the store's own expectation at the write.

use std::path::Path;
use std::time::Instant;

use iced::Task;
use iced::futures::SinkExt as _;
use signex_commands::admission::Subject;

use super::save_port::{PortSaveMsg, StoreSave, run_queued, written_by_the_store};
use super::store_write::{SaveExpect, StoreWrite};
use crate::app::core::ports::effect::save_deadline;
use crate::app::images::reencode::ReencodedWrite;
use crate::app::{Message, Signex};
use crate::ignore::IgnoreResult as _;
use crate::persist::{
    ContentHash, DocumentSaveJob, ProjectSaveDone, ProjectWritePlan, SaveOutcome, SeenVersion,
    run_project_write,
};

/// How a project file's store save ended.
#[derive(Debug, Clone)]
pub struct ProjectSaveEnd {
    pub done: ProjectSaveDone,
    /// The hash of the bytes a write carried whose answer was lost.
    pub lost: Option<ContentHash>,
    /// What the store found instead of the expected version.
    pub seen: Option<SeenVersion>,
}

/// Begin the job of `plan` under the admitted `save` and run it.
pub(super) fn begin_project_store_write(
    app: &mut Signex,
    save: StoreSave,
    plan: ProjectWritePlan,
    expect: SaveExpect,
) -> Task<Message> {
    let path = plan.path.clone();
    let saves = &mut app.document_state.document_saves;
    let recorded = saves.baseline(&path);
    saves.store_write_started(&path);
    let job = saves.begin(path.clone(), Vec::new()).expecting(recorded);
    let failed = no_answer(&plan, &job);
    let asked_by = save.asked_by.clone();
    let stream = iced::stream::channel(2, async move |mut out| {
        let work = move |store| write_project(store, plan, job, recorded);
        let ended = written_by_the_store(&mut out, save, &path, expect, work).await;
        let end = ended.unwrap_or_else(|error| ProjectSaveEnd {
            done: ProjectSaveDone {
                result: Err(format!("the save task failed: {error}")),
                ..failed
            },
            lost: None,
            seen: None,
        });
        let ended = PortSaveMsg::ProjectEnded {
            end: Box::new(end),
            asked_by,
        };
        (out.send(ended.into()).await).ignore("the runtime stopped listening");
    });
    Task::run(stream, |message| message)
}

/// The end of a save that wrote nothing and created no library.
fn no_answer(plan: &ProjectWritePlan, job: &DocumentSaveJob) -> ProjectSaveDone {
    ProjectSaveDone {
        project_id: plan.project_id,
        path: plan.path.clone(),
        sequence: job.sequence(),
        bytes: Vec::new(),
        libraries: Vec::new(),
        result: Err(String::new()),
    }
}

/// The blocking half: nothing is created when the file is not the expected
/// one any more.
fn write_project(
    mut store: StoreWrite,
    plan: ProjectWritePlan,
    job: DocumentSaveJob,
    recorded: Option<ContentHash>,
) -> ProjectSaveEnd {
    if !plan.pending.is_empty() {
        let (result, seen) = match store.drift_now(recorded) {
            Ok(None) => (None, None),
            Ok(Some((drift, seen))) => (Some(Ok(SaveOutcome::DiskChanged(drift))), Some(seen)),
            Err(why) => (Some(Err(why)), None),
        };
        if let Some(result) = result {
            let done = ProjectSaveDone {
                result,
                ..no_answer(&plan, &job)
            };
            return ProjectSaveEnd {
                done,
                lost: None,
                seen,
            };
        }
    }
    let (mut lost, mut seen) = (None, None);
    let done = run_project_write(plan, job, |job| {
        // The libraries took their own time: the write gets its full one.
        store.deadline = save_deadline(Instant::now());
        let end = store.run(ReencodedWrite::new(job, None));
        (lost, seen) = (end.lost, end.seen);
        end.result
    });
    ProjectSaveEnd { done, lost, seen }
}

/// The store answered a project file's save, or lost it.
pub(super) fn project_save_ended(
    app: &mut Signex,
    end: ProjectSaveEnd,
    asked_by: Subject,
) -> Task<Message> {
    let ProjectSaveEnd { done, lost, seen } = end;
    let path = done.path.clone();
    let saves = &mut app.document_state.document_saves;
    if let Some(seen) = seen {
        saves.note_seen_version(&path, seen);
    }
    let after = saves.store_write_ended(&path, lost);
    let completed = app.handle_project_file_saved_by(done, Some(asked_by));
    Task::batch([completed, run_queued(app, &path, after)])
}

/// Whether `path` names a project file.
pub(super) fn is_project_path(path: &Path) -> bool {
    crate::app::file_extension::has_extension(path, "snxprj")
}

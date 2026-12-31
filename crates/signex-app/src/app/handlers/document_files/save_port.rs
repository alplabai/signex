//! A save of a sheet of an open project through the document store
//! (write-ledger.md, Stage C): admitted for the subject that asked, issued
//! as `Effect::WriteDocument`, and written by a worker that keeps the save's
//! in-flight token and its file's order slot until the store answers. A timer
//! of its own says when the answer is overdue and releases nothing. The
//! completion is `handle_document_saved`. A folder that is not bound is
//! refused, never written another way (#4025).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use iced::Task;
use iced::futures::SinkExt as _;
use signex_commands::admission::Subject;
use signex_io::{Failure, StoreKey};

use super::file_store_save::{FileStoreEnd, file_write_ended};
use super::page_save::{PageSaveEnd, begin_page_save_asked, is_page_path, page_save_ended};
use super::project_store_save::{ProjectSaveEnd, is_project_path, project_save_ended};
use super::restore_store::{RestoreEnd, store_restore_ended};
use super::save_async::is_pcb_path;
use super::store_create::creations_after_bind;
use super::store_write::{SaveExpect, StoreWrite, StoreWriteEnd};
use crate::app::core::ports::admission::{Admitted, EffectTarget};
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts, SAVE_OVERDUE_AFTER};
use crate::app::images::reencode::{Reencode, ReencodedWrite};
use crate::app::path_ops::PathOpId;
use crate::app::root_binding::run_effect;
use crate::app::state::{AdmittedSave, SavePlan};
pub(crate) use crate::app::state::{SavePlace, UnboundSave};
use crate::app::{FileMsg, Message, Signex};
use crate::ignore::IgnoreResult as _;
use crate::io_ports::TimeLimit;
use crate::persist::{
    AskedSave, ContentHash, DocumentSaveDone, QueuedAfter, SaveOutcome, SeenVersion,
};

/// The messages of a store save.
#[derive(Debug, Clone)]
pub enum PortSaveMsg {
    /// The store has not answered the save of `path` by its deadline.
    Overdue { path: PathBuf },
    /// The store answered, or lost the write (`lost`: the hash of the bytes
    /// it carried), and the worker's write code ended.
    Ended {
        done: DocumentSaveDone,
        asked_by: Subject,
        lost: Option<ContentHash>,
        /// What the store found instead of the expected version.
        seen: Option<SeenVersion>,
    },
    /// The read after a lost write: the file's hash, `None` when it is gone.
    Verified {
        path: PathBuf,
        asked_by: Subject,
        read: Result<Option<ContentHash>, String>,
    },
    /// A project file's save ended: the store answered or lost it.
    ProjectEnded {
        end: Box<ProjectSaveEnd>,
        asked_by: Subject,
    },
    /// Another file's write ended: the store answered or lost it
    /// (`file_store_save.rs`).
    FileEnded(FileStoreEnd),
    /// The files of a Design Notebook save or command ended.
    PageEnded(Box<PageSaveEnd>),
    /// A History restore ended: the store answered or lost it.
    RestoreEnded {
        end: Box<RestoreEnd>,
        asked_by: Subject,
    },
}

impl From<PortSaveMsg> for Message {
    fn from(msg: PortSaveMsg) -> Self {
        Message::File(FileMsg::PortSave(msg))
    }
}

/// How a save asked by a subject goes.
pub(super) enum SaveRoute {
    /// Through the document store, under this stamp.
    Store(Box<StoreSave>),
    /// Not written now: queued behind a write, waiting for a bind, or read
    /// first after a lost write.
    Held(Task<Message>),
}

/// An admitted store save, before its job begins.
pub(super) struct StoreSave {
    pub(super) ports: Arc<InstalledPorts>,
    pub(super) admitted: Admitted,
    pub(super) key: StoreKey,
    pub(super) asked_by: Subject,
}

/// The sheet a store save writes, as it was when the save began.
pub(super) struct SheetSave {
    pub target: PathBuf,
    pub save_as_from: Option<PathBuf>,
    pub bytes: Vec<u8>,
    /// Encodes the sheet again when a picture copy took a free name.
    pub reencode: Option<Reencode>,
    pub revision: u64,
    pub expect: SaveExpect,
    /// What the sheet's file held when it was loaded or last saved.
    pub recorded: Option<ContentHash>,
}

fn dispatch_port_save(app: &mut Signex, msg: PortSaveMsg) -> Task<Message> {
    match msg {
        PortSaveMsg::Overdue { path } => store_save_overdue(app, &path),
        PortSaveMsg::ProjectEnded { end, asked_by } => project_save_ended(app, *end, asked_by),
        PortSaveMsg::PageEnded(end) => page_save_ended(app, *end),
        PortSaveMsg::FileEnded(end) => file_write_ended(app, end),
        PortSaveMsg::RestoreEnded { end, asked_by } => store_restore_ended(app, *end, asked_by),
        PortSaveMsg::Ended {
            done,
            asked_by,
            lost,
            seen,
        } => store_save_ended(app, done, asked_by, (lost, seen)),
        PortSaveMsg::Verified {
            path,
            asked_by,
            read,
        } => store_save_verified(app, path, asked_by, read),
    }
}

fn saves_after_bind(app: &mut Signex) -> Task<Message> {
    let waiting = app.document_state.take_saves_after_bind();
    let saves = Task::batch(waiting.into_iter().map(|(asked, save_as_from)| {
        // Its folder was refused just now: run again it would ask for the
        // same bind once more, without end.
        let docs = &app.document_state;
        let place = docs.save_place(&asked.0, save_as_from.as_deref());
        if docs.is_loose_place_refused(&place) {
            let refusal = docs.unbound_save(&asked.0, &place, &asked.1);
            report_waiting_failed(app, asked.0, &refusal);
            return Task::none();
        }
        run_asked(app, asked, save_as_from)
    }));
    let writes = app.run_waiting_file_writes();
    Task::batch([saves, writes, creations_after_bind(app)])
}

/// The save of `path` that waited did not run: said on its card.
fn report_waiting_failed(app: &mut Signex, path: PathBuf, error: &anyhow::Error) {
    app.document_state
        .store_save_failed(path, format!("{error:#}"));
    app.report_save_failure("Failed to save active document", error);
}

impl Signex {
    pub(crate) fn dispatch_port_save(&mut self, msg: PortSaveMsg) -> Task<Message> {
        dispatch_port_save(self, msg)
    }

    /// A bind answered: the saves, the other writes and the creations that
    /// waited for one run now, checked again; one whose folder's bind still
    /// runs waits again.
    pub(crate) fn saves_after_bind(&mut self) -> Task<Message> {
        saves_after_bind(self)
    }

    /// How the save to `path` asked by `asked_by` goes; `save_as_from` is the
    /// sheet it writes when `path` is a Save As's target.
    pub(super) fn store_route(
        &mut self,
        path: &Path,
        save_as_from: Option<&Path>,
        asked_by: Subject,
    ) -> Result<SaveRoute> {
        store_route(self, path, save_as_from, asked_by)
    }

    /// Begin the job of `sheet` under the admitted `save` and run it: its
    /// token is taken now, and held with its file's order slot until the
    /// store answered.
    pub(super) fn begin_store_write(&mut self, save: StoreSave, sheet: SheetSave) -> Task<Message> {
        begin_store_write(self, save, sheet)
    }
}

/// Why a shell that installed no ports saves nothing.
pub(super) fn no_store() -> anyhow::Error {
    anyhow::anyhow!("nothing was written: no document store is installed")
}

fn store_route(
    app: &mut Signex,
    path: &Path,
    save_as_from: Option<&Path>,
    asked_by: Subject,
) -> Result<SaveRoute> {
    let ports = app.effect_ports.clone().ok_or_else(no_store)?;
    let binds = &app.agent.journal_binds_running;
    let is_binding = |project| binds.contains(&project);
    let plan = (app.document_state).plan_save(path, save_as_from, asked_by, is_binding)?;
    Ok(match plan {
        SavePlan::Write(save) => SaveRoute::Store(Box::new(StoreSave::new(ports, save))),
        SavePlan::ReadFirst(save) => {
            SaveRoute::Held(verify_after_lost(path, StoreSave::new(ports, save))?)
        }
        SavePlan::Queued => {
            crate::diagnostics::log_info(format!(
                "[save] {} is saved again once its save still writing ends",
                path.display()
            ));
            SaveRoute::Held(Task::none())
        }
        SavePlan::WaitsForBind => {
            crate::diagnostics::log_info(format!(
                "[save] {} is saved once its folder is bound",
                path.display()
            ));
            SaveRoute::Held(Task::none())
        }
    })
}

impl StoreSave {
    pub(super) fn new(ports: Arc<InstalledPorts>, save: AdmittedSave) -> Self {
        let AdmittedSave {
            admitted,
            key,
            asked_by,
        } = save;
        Self {
            ports,
            admitted,
            key,
            asked_by,
        }
    }
}

/// The stamp under which `asked_by` replaces the open document's file at
/// `path` with other content. Refused while it is not known what the write
/// would replace or whether it may write.
pub(super) fn admit_replace(app: &Signex, path: &Path, asked_by: Subject) -> Result<StoreSave> {
    let ports = app.effect_ports.clone().ok_or_else(no_store)?;
    let place = app.document_state.save_place(path, None);
    let binds = &app.agent.journal_binds_running;
    anyhow::ensure!(
        !(place.project).is_some_and(|project| binds.contains(&project)),
        "its project folder is still being bound; try again in a moment"
    );
    let lost = (app.document_state.document_saves).lost_store_write(path);
    anyhow::ensure!(
        lost.is_none(),
        "its last write was not answered, so what its file holds is not known; save it first, \
         then restore"
    );
    admit_save(app, ports, path, &place, asked_by, EffectTarget::Exact)
}

/// The stamp of `asked_by`'s write of `path`, a file no open document's save
/// writes; `None` while its project's folder is being bound.
pub(super) fn file_write_stamp(
    app: &Signex,
    path: &Path,
    asked_by: &Subject,
) -> Result<Option<StoreSave>> {
    let ports = app.effect_ports.clone().ok_or_else(no_store)?;
    let place = app.document_state.save_place(path, None);
    let is_binding =
        (place.project).is_some_and(|project| app.agent.journal_binds_running.contains(&project));
    if is_binding {
        return Ok(None);
    }
    let asked_by = asked_by.clone();
    admit_save(app, ports, path, &place, asked_by, EffectTarget::Exact).map(Some)
}

/// [`DocumentState::admit_save`](crate::app::state::DocumentState::admit_save)
/// of a write that runs through `ports`.
pub(super) fn admit_save(
    app: &Signex,
    ports: Arc<InstalledPorts>,
    path: &Path,
    place: &SavePlace,
    asked_by: Subject,
    reach: fn(StoreKey) -> EffectTarget,
) -> Result<StoreSave> {
    let save = (app.document_state).admit_save(path, place, asked_by, reach)?;
    Ok(StoreSave::new(ports, save))
}

fn begin_store_write(app: &mut Signex, save: StoreSave, sheet: SheetSave) -> Task<Message> {
    let SheetSave {
        target,
        save_as_from,
        bytes,
        reencode,
        revision,
        expect,
        recorded,
    } = sheet;

    let mut job = app.document_state.begin_store_job(&target, bytes, recorded);
    if expect == SaveExpect::RecordedOrAbsent
        && let Some(own) = &save_as_from
    {
        // A twin spelling that is a separate file is not the sheet's own
        // file to compare (#3301).
        job = job.onto_a_spelling_of(own.clone());
    }
    let hold = app.document_state.autosave.hold_for_save();
    let sequence = job.sequence();
    let handed = job.bytes();
    let job = ReencodedWrite::new(job, reencode);
    let asked_by = save.asked_by.clone();
    let work = move |store: StoreWrite| store.run(job);
    let stream = iced::stream::channel(2, async move |mut out| {
        let ended = written_by_the_store(&mut out, save, &target, expect, work).await;
        let StoreWriteEnd {
            result,
            bytes,
            lost,
            seen,
        } = ended.unwrap_or_else(|error| StoreWriteEnd {
            result: Err(format!("the save task failed: {error}")),
            bytes: handed,
            lost: None,
            seen: None,
        });
        let done = DocumentSaveDone {
            path: target,
            revision,
            save_as_from,
            bytes,
            sequence,
            result,
            recovery_hold: Some(hold),
        };
        let ended = PortSaveMsg::Ended {
            done,
            asked_by,
            lost,
            seen,
        };
        (out.send(ended.into()).await).ignore("the runtime stopped listening");
    });
    Task::run(stream, |message| message)
}

/// Run `work`, which writes, on a worker, saying in `out` when its deadline
/// passed; the write keeps what it holds until the store answers.
pub(super) async fn written_by_the_store<T: Send + 'static>(
    out: &mut iced::futures::channel::mpsc::Sender<Message>,
    save: StoreSave,
    target: &Path,
    expect: SaveExpect,
    work: impl FnOnce(StoreWrite) -> T + Send + 'static,
) -> Result<T, String> {
    let limit = TimeLimit::starting(SAVE_OVERDUE_AFTER);
    let store = StoreWrite {
        ports: save.ports,
        admitted: save.admitted,
        key: save.key,
        path: target.to_path_buf(),
        expect,
        deadline: limit.ends_at(),
    };
    let (ended, ends) = std::sync::mpsc::channel::<()>();
    let timer = Box::pin(crate::io_ports::worker::run_pure(move || {
        let left = limit.left();
        matches!(
            ends.recv_timeout(left),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        )
    }));
    let write = Box::pin(crate::io_ports::worker::run_job(move || {
        let end = work(store);
        drop(ended);
        end
    }));
    match iced::futures::future::select(timer, write).await {
        iced::futures::future::Either::Left((overdue, write)) => {
            if overdue == Ok(true) {
                let overdue = PortSaveMsg::Overdue {
                    path: target.to_path_buf(),
                };
                (out.send(overdue.into()).await).ignore("the runtime stopped listening");
            }
            write.await
        }
        iced::futures::future::Either::Right((written, _timer)) => written,
    }
}

fn store_save_overdue(app: &mut Signex, path: &Path) -> Task<Message> {
    crate::diagnostics::log_warning(format!(
        "[save] the store has not answered the save of {} in time; it keeps its place, and \
         saves of this file are refused until it answers",
        path.display()
    ));
    if let Some(queued) = app.document_state.store_save_overdue(path) {
        refuse_queued(&queued);
    }
    // The writes that wait for it are refused now, and say so.
    app.run_waiting_file_writes()
}

fn store_save_ended(
    app: &mut Signex,
    done: DocumentSaveDone,
    asked_by: Subject,
    (lost, seen): (Option<ContentHash>, Option<SeenVersion>),
) -> Task<Message> {
    let path = done.path.clone();
    let after = app.document_state.store_save_ended(&path, lost, seen);
    if matches!(done.result, Ok(SaveOutcome::Written)) {
        // A Save As may have replaced a file whose own save was lost.
        app.document_state.store_save_landed(&path);
    }
    let completed = app.handle_document_saved(done, Some(asked_by));
    let next = run_queued(app, &path, after);
    Task::batch([completed, next])
}

/// The save queued behind `path`'s write goes on, or is refused with it.
pub(super) fn run_queued(app: &mut Signex, path: &Path, after: QueuedAfter) -> Task<Message> {
    match after {
        QueuedAfter::None => Task::none(),
        QueuedAfter::Runs((queued, asked_by), mark) => {
            // Its token is released only once its own job holds one; a path
            // operation registered after it was queued waits for it.
            let before = PathOpId::from_mark(mark);
            let begun = begin_again(app, queued, asked_by, Some(before));
            let task = begun.unwrap_or_else(|error| {
                report_waiting_failed(app, path.to_path_buf(), &error);
                Task::none()
            });
            app.document_state.queued_save_handed_over(path);
            task
        }
        QueuedAfter::Refused(queued) => {
            refuse_queued(&queued);
            Task::none()
        }
    }
}

/// Begin the save of `path` that waited, by the kind of file it is.
pub(crate) fn begin_again(
    app: &mut Signex,
    path: PathBuf,
    asked_by: Subject,
    queued_before: Option<PathOpId>,
) -> Result<Task<Message>> {
    if is_project_path(&path) {
        return app.begin_project_save_at(&path, asked_by);
    }
    if is_pcb_path(&path) {
        let begun = match queued_before {
            // Closed, and saved by the write it waited for.
            Some(_) if !app.document_state.holds_pcb(&path) => Ok(None),
            Some(before) => app.begin_pcb_save_queued(path, asked_by, before),
            None => app.begin_pcb_save_asked(path, asked_by),
        };
        // Nothing to write any more: the board is saved.
        return begun.map(|task| task.unwrap_or_else(Task::none));
    }
    if is_page_path(&path) {
        return begin_page_save_asked(app, &path, asked_by);
    }
    if crate::app::block_diagram::is_block_diagram_path(&path) {
        return app
            .begin_block_diagram_save_asked(&path, asked_by, queued_before)
            .map_err(|refusal| refusal.into_save_error());
    }
    if crate::app::output_job::is_output_job_path(&path) {
        return app.begin_output_job_save(&path, asked_by, queued_before);
    }
    match queued_before {
        // Closed, and saved by the write it waited for: nothing to write.
        Some(_) if !app.document_state.engines.contains_key(&path) => Ok(Task::none()),
        Some(before) => app.begin_schematic_save_queued(path, asked_by, before),
        None => app.begin_schematic_save_asked(path, asked_by),
    }
}

/// The save queued behind a lost or overdue write is refused: said in
/// Messages; the sheet stays unsaved.
fn refuse_queued((path, _): &AskedSave) {
    crate::diagnostics::log_warning(format!(
        "[save] {} was not saved: the save before it was not answered, so this one did not \
         run; save again",
        path.display()
    ));
}

/// Run the save `asked`, which waited: every check again, on the sheet as it
/// is now.
fn run_asked(
    app: &mut Signex,
    (path, asked_by): AskedSave,
    save_as_from: Option<PathBuf>,
) -> Task<Message> {
    let failed = path.clone();
    let begun = match save_as_from {
        Some(from) => app.begin_sheet_save_as(from, path, asked_by),
        None => begin_again(app, path, asked_by, None),
    };
    begun.unwrap_or_else(|error| {
        report_waiting_failed(app, failed, &error);
        Task::none()
    })
}

/// After a lost write of `path`'s file, one read says what the file holds
/// before the next write.
fn verify_after_lost(path: &Path, save: StoreSave) -> Result<Task<Message>> {
    let issued = Effect::ReadDocument(save.key)
        .issue(&save.admitted)
        .map_err(|refused| anyhow::anyhow!("{} was not read: {refused:?}", path.display()))?;
    let path = path.to_path_buf();
    let asked_by = save.asked_by;
    Ok(Task::perform(
        run_effect(Some(save.ports), issued),
        move |answer| {
            let read = match answer {
                Ok(EffectResult::ReadDocument(Ok(bytes))) => Ok(Some(ContentHash::of(&bytes))),
                Ok(EffectResult::ReadDocument(Err(Failure::NotFound))) => Ok(None),
                Ok(EffectResult::ReadDocument(Err(failure))) => Err(format!("{failure:?}")),
                Ok(_) => Err("the store answered something else".into()),
                Err(why) => Err(why),
            };
            PortSaveMsg::Verified {
                path,
                asked_by,
                read,
            }
            .into()
        },
    ))
}

fn store_save_verified(
    app: &mut Signex,
    path: PathBuf,
    asked_by: Subject,
    read: Result<Option<ContentHash>, String>,
) -> Task<Message> {
    let found = match read {
        Ok(found) => found,
        Err(why) => {
            let why = format!("after its lost save the file could not be read: {why}");
            crate::diagnostics::log_warning(format!(
                "[save] {} was not saved: {why}",
                path.display()
            ));
            app.document_state.store_save_failed(path, why);
            return Task::none();
        }
    };
    app.document_state.lost_save_read(&path, found);

    run_asked(app, (path, asked_by), None)
}

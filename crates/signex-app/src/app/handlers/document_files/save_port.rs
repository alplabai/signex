//! A save of a sheet of an open project through the document store
//! (write-ledger.md, Stage C): admitted for the subject that asked, issued
//! as `Effect::WriteDocument`, and written by a worker that keeps the save's
//! barrier token and its file's order slot until the store answers. A timer
//! of its own says when the answer is overdue and releases nothing. The
//! completion is the old route's (`handle_document_saved`), so both routes
//! keep one set of `DocumentSaves` records. A folder that is not bound is
//! refused, never written another way (#4025).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use iced::Task;
use iced::futures::SinkExt as _;
use signex_commands::admission::{ScopeRefusal, ScopeTarget, Subject};
use signex_io::{BindRefusal, Failure, OriginClass, StoreKey};

use super::file_store_save::{FileStoreEnd, file_write_ended};
use super::page_save::{PageSaveEnd, begin_page_save_asked, is_page_path, page_save_ended};
use super::project_store_save::{ProjectSaveEnd, is_project_path, project_save_ended};
use super::restore_store::{RestoreEnd, store_restore_ended};
use super::save_async::is_pcb_path;
use super::store_create::creations_after_bind;
use super::store_write::{SaveExpect, StoreWrite, StoreWriteEnd};
use crate::app::core::ports::admission::{Action, Admitted, EffectTarget, NotAdmitted};
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts, save_deadline};
use crate::app::images::reencode::{Reencode, ReencodedWrite};
use crate::app::path_ops::PathOpId;
use crate::app::root_binding::{folder_key, run_effect};
use crate::app::state::ProjectId;
use crate::app::{FileMsg, Message, Signex};
use crate::ignore::IgnoreResult as _;
use crate::persist::{
    AskedSave, ContentHash, DocumentSaveDone, QueuedAfter, SaveOutcome, SeenVersion,
};

/// The catalog row a save is admitted as.
const SAVE_DOCUMENT: &str = "save_document";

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
    /// Today's sink write: a save this stage does not move (a shell without
    /// ports, a sheet outside every open project's folder).
    Sink,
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

/// A save of a project sheet refused because the project's folder is not
/// bound: it is never written another way. The card offers Save Project As.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UnboundSave {
    /// The project whose folder it is; `None` for a sheet of no project.
    pub project: Option<ProjectId>,
    pub sheet: PathBuf,
    pub folder: PathBuf,
    /// Why the store refused the folder; `None` when it gave no answer.
    pub reason: Option<BindRefusal>,
}

impl std::fmt::Display for UnboundSave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let reason = self.reason.as_ref().map_or_else(
            || "Messages says why the folder was not bound".to_string(),
            ToString::to_string,
        );
        let (whose, way_out) = if self.project.is_some() {
            (
                "its project folder",
                "Save Project As copies the project to a folder you pick, on a local drive if \
                 this one cannot be bound, and opens the copy",
            )
        } else {
            (
                "the folder",
                "Save As writes it to a folder you pick, on a local drive if this one cannot \
                 be bound, and goes on there. Or give this folder write access and save again",
            )
        };
        write!(
            f,
            "{} was not saved: {whose} {} is not bound for writing ({reason}), so the save is \
             refused rather than written another way. Your edits are kept. {way_out}",
            self.sheet.display(),
            self.folder.display()
        )
    }
}

impl std::error::Error for UnboundSave {}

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
        let place = SavePlace::of(app, &asked.0, save_as_from.as_deref());
        if is_loose_refused(app, &place) {
            let refusal = unbound_refusal(app, &asked.0, &place, &asked.1);
            report_waiting_failed(app, asked.0, &refusal);
            return Task::none();
        }
        run_asked(app, asked, save_as_from)
    }));
    let writes = app.run_waiting_file_writes();
    Task::batch([saves, writes, creations_after_bind(app)])
}

/// Whether `place` is a folder of no project whose bind was refused.
pub(super) fn is_loose_refused(app: &Signex, place: &SavePlace) -> bool {
    let admission = &app.document_state.admission;
    place.project.is_none()
        && folder_key(&place.folder).is_some_and(|folder| admission.is_loose_refused(&folder))
}

/// The save of `path` that waited did not run: said on its card.
fn report_waiting_failed(app: &mut Signex, path: PathBuf, error: &anyhow::Error) {
    app.document_state
        .store_save_failed(path, format!("{error:#}"));
    app.report_save_failure("Failed to save active document", error);
}

impl UnboundSave {
    /// The refusal inside `error`'s chain, if the save failed on one.
    pub(crate) fn find(error: &anyhow::Error) -> Option<&Self> {
        error.chain().find_map(|cause| cause.downcast_ref::<Self>())
    }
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

fn store_route(
    app: &mut Signex,
    path: &Path,
    save_as_from: Option<&Path>,
    asked_by: Subject,
) -> Result<SaveRoute> {
    let Some(ports) = app.effect_ports.clone() else {
        return Ok(SaveRoute::Sink);
    };
    let place = SavePlace::of(app, path, save_as_from);
    let path_ops_mark = app.document_state.pending_path_ops.next_mark();
    let saves = &app.document_state.document_saves;
    let is_writing = saves.is_store_writing(path);
    if saves.is_store_write_overdue(path) || (is_writing && save_as_from.is_some()) {
        anyhow::bail!(
            "{} was not saved: the last save of that file has not been answered by the store \
             yet; save again once it has (Messages says when)",
            place.sheet.display()
        );
    }
    if is_writing {
        app.document_state
            .queue_store_save((path.to_path_buf(), asked_by), path_ops_mark);
        crate::diagnostics::log_info(format!(
            "[save] {} is saved again once its save still writing ends",
            path.display()
        ));
        return Ok(SaveRoute::Held(Task::none()));
    }
    if waits_for_bind(app, path, &place, &asked_by) {
        let from = save_as_from.map(Path::to_path_buf);
        app.document_state
            .hold_save_for_bind((path.to_path_buf(), asked_by), from);
        crate::diagnostics::log_info(format!(
            "[save] {} is saved once its folder is bound",
            path.display()
        ));
        return Ok(SaveRoute::Held(Task::none()));
    }
    let save = admit_save(app, ports, path, &place, asked_by, EffectTarget::Exact)?;
    let is_lost = (app.document_state.document_saves)
        .lost_store_write(path)
        .is_some();
    // A Save As reads its target itself before it writes.
    if is_lost && save_as_from.is_none() {
        return Ok(SaveRoute::Held(verify_after_lost(path, save)?));
    }
    Ok(SaveRoute::Store(Box::new(save)))
}

/// Where a saved file lies: whose folder must be bound for it.
pub(super) struct SavePlace {
    /// The open project that owns it; `None` for a file of no project.
    pub(super) project: Option<ProjectId>,
    pub(super) folder: PathBuf,
    /// The open sheet the save is of: under a Save As, not the file.
    pub(super) sheet: PathBuf,
    pub(super) is_save_as: bool,
}

impl SavePlace {
    pub(super) fn of(app: &Signex, path: &Path, save_as_from: Option<&Path>) -> Self {
        let docs = &app.document_state;
        // A project file is its own project's, whatever shares its folder.
        let owner = (docs.projects.iter().find(|project| project.path == path))
            .or_else(|| docs.project_owning(path));
        Self {
            project: owner.map(|project| project.id),
            folder: owner.map_or_else(
                || path.parent().unwrap_or(path).to_path_buf(),
                |project| project.dir().to_path_buf(),
            ),
            sheet: save_as_from.unwrap_or(path).to_path_buf(),
            is_save_as: save_as_from.is_some(),
        }
    }

    /// Why the store refused the folder, if it said why.
    fn refusal(&self, app: &Signex) -> Option<BindRefusal> {
        let admission = &app.document_state.admission;
        match self.project {
            Some(project) => admission.project_refusal(project),
            None => admission.loose_refusal(&folder_key(&self.folder)?),
        }
        .cloned()
    }
}

/// Whether the save of `path` waits for its folder's bind. A person's save
/// of a loose sheet whose folder is not bound asks for the bind (it starts
/// at the end of this update), also after a refusal: the person may have
/// given access since. An agent's never does.
pub(super) fn waits_for_bind(
    app: &mut Signex,
    path: &Path,
    place: &SavePlace,
    asked_by: &Subject,
) -> bool {
    if let Some(project) = place.project {
        return app.agent.journal_binds_running.contains(&project);
    }
    let admission = &app.document_state.admission;
    if admission.confines_a_person() || asked_by.origin() != OriginClass::Person {
        return false;
    }
    let Some(folder) = folder_key(&place.folder) else {
        return false;
    };
    if admission.is_loose_bind_running(&folder) {
        return true;
    }
    let is_unbound =
        admission.is_loose_refused(&folder) || !admission.loose_folders().any(|f| *f == folder);
    if is_unbound {
        app.document_state.forget_loose_refusal(&folder);
        app.want_loose_folder_of(path);
    }
    is_unbound
}

/// The stamp under which `asked_by` replaces the open document's file at
/// `path` with other content; `None` in a shell without ports. Refused while
/// it is not known what the write would replace or whether it may write.
pub(super) fn admit_replace(
    app: &Signex,
    path: &Path,
    asked_by: Subject,
) -> Result<Option<StoreSave>> {
    let Some(ports) = app.effect_ports.clone() else {
        return Ok(None);
    };
    let place = SavePlace::of(app, path, None);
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
    admit_save(app, ports, path, &place, asked_by, EffectTarget::Exact).map(Some)
}

/// The stamp of `asked_by`'s write of `path`, a file no open document's save
/// writes; `None` while its project's folder is being bound.
pub(super) fn file_write_stamp(
    app: &Signex,
    path: &Path,
    asked_by: &Subject,
) -> Result<Option<StoreSave>> {
    let ports = app.effect_ports.clone().ok_or_else(|| {
        anyhow::anyhow!(
            "{} was not written: no document store is installed",
            path.display()
        )
    })?;
    let place = SavePlace::of(app, path, None);
    let is_binding =
        (place.project).is_some_and(|project| app.agent.journal_binds_running.contains(&project));
    if is_binding {
        return Ok(None);
    }
    let asked_by = asked_by.clone();
    admit_save(app, ports, path, &place, asked_by, EffectTarget::Exact).map(Some)
}

/// The stamp of `asked_by`'s save of `path`, a sheet of `project` in `folder`;
/// `reach` is the file alone, or everything under it for a creation.
pub(super) fn admit_save(
    app: &Signex,
    ports: Arc<InstalledPorts>,
    path: &Path,
    place: &SavePlace,
    asked_by: Subject,
    reach: fn(StoreKey) -> EffectTarget,
) -> Result<StoreSave> {
    let key = folder_key(path)
        .ok_or_else(|| anyhow::anyhow!("{} cannot be named as a store key", path.display()))?;
    let action = Action::of(crate::command::catalog::metadata_for_str(SAVE_DOCUMENT));
    let target = match place.project {
        Some(_) => ScopeTarget::ProjectReference,
        None => ScopeTarget::ProjectlessDocument,
    };
    let admitted = app.document_state.admit_document_save(
        &asked_by,
        &action,
        place.project,
        target,
        reach(key.clone()),
    );
    match admitted {
        // A whole-store scope is made of every bound root, another
        // project's included: one of them must hold this sheet.
        Ok(admitted) if is_within_write_roots(&admitted, &key) => Ok(StoreSave {
            ports,
            admitted,
            key,
            asked_by,
        }),
        Ok(_) | Err(NotAdmitted::Scope(ScopeRefusal::RootNotBound(_))) => {
            Err(unbound_refusal(app, path, place, &asked_by))
        }
        Err(refused) => Err(anyhow::anyhow!(
            "{} was not saved: it was not admitted: {refused}",
            path.display()
        )),
    }
}

/// The refusal of a save into a folder no root of its stamp holds. An
/// agent's save of a loose sheet has no root a bind could give it, so it
/// names the rule instead of a failed bind.
fn unbound_refusal(
    app: &Signex,
    path: &Path,
    place: &SavePlace,
    asked_by: &Subject,
) -> anyhow::Error {
    if place.project.is_none() && asked_by.origin() != OriginClass::Person {
        return anyhow::anyhow!(
            "{} was not saved: it lies in no open project and in no folder this run was \
             given, and an agent saves only inside those. The person at the window can save it",
            path.display()
        );
    }
    UnboundSave {
        // A Save As into a project's folder is no save of that project:
        // its way out is another pick.
        project: place.project.filter(|_| !place.is_save_as),
        sheet: place.sheet.clone(),
        folder: place.folder.clone(),
        reason: place.refusal(app),
    }
    .into()
}

/// Whether a root the stamp may write holds `key`.
fn is_within_write_roots(admitted: &Admitted, key: &StoreKey) -> bool {
    let roots = admitted.scope().confine().write();
    roots.iter().any(|root| key.starts_with(root))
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
    let deadline = save_deadline(Instant::now());
    let store = StoreWrite {
        ports: save.ports,
        admitted: save.admitted,
        key: save.key,
        path: target.to_path_buf(),
        expect,
        deadline,
    };
    let (ended, ends) = std::sync::mpsc::channel::<()>();
    let timer = Box::pin(crate::io_ports::worker::run_pure(move || {
        let left = deadline.saturating_duration_since(Instant::now());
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
    let completed = app.handle_document_saved_by(done, Some(asked_by));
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
fn begin_again(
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

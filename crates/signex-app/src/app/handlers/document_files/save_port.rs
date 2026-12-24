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
use signex_io::{
    BindRefusal, DocumentWrite, Expect, Failure, OriginClass, StoreKey, VersionToken, WriteOutcome,
};

use crate::app::core::ports::admission::{Action, Admitted, EffectTarget, NotAdmitted};
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts, save_deadline};
use crate::app::path_ops::PathOpId;
use crate::app::root_binding::{NoEffectAnswer, folder_key, perform_here, run_effect};
use crate::app::state::ProjectId;
use crate::app::{FileMsg, Message, Signex};
use crate::ignore::IgnoreResult as _;
use crate::persist::{AskedSave, ContentHash, DiskDrift, DocumentSaveDone, Landing, QueuedAfter};

/// The catalog row a save is admitted as.
const SAVE_DOCUMENT: &str = "save_document";

/// The store refused a reference outside the folder it bound at open: the
/// project folder was replaced at its path, or a link leads out of it.
const OUT_OF_OPENED_FOLDER: &str = " was not saved: it no longer lies inside the project folder \
     that was opened (the folder was replaced at its path, or a link leads out of it). Nothing \
     was written and your edits are kept. If the folder was replaced, open the project again, \
     then save; if the sheet is a link out of the folder, use Save As to a file inside it";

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
    },
    /// The read after a lost write: the file's hash, `None` when it is gone.
    Verified {
        path: PathBuf,
        asked_by: Subject,
        read: Result<Option<ContentHash>, String>,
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
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    key: StoreKey,
    asked_by: Subject,
}

/// A save of a project sheet refused because the project's folder is not
/// bound: it is never written another way. The card offers Save Project As.
#[derive(Debug)]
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
                "its folder",
                "Save As writes it to a folder you pick, on a local drive if this one cannot \
                 be bound",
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

impl UnboundSave {
    /// The refusal inside `error`'s chain, if the save failed on one.
    pub(crate) fn find(error: &anyhow::Error) -> Option<&Self> {
        error.chain().find_map(|cause| cause.downcast_ref::<Self>())
    }
}

impl Signex {
    pub(crate) fn dispatch_port_save(&mut self, msg: PortSaveMsg) -> Task<Message> {
        match msg {
            PortSaveMsg::Overdue { path } => store_save_overdue(self, &path),
            PortSaveMsg::Ended {
                done,
                asked_by,
                lost,
            } => store_save_ended(self, done, asked_by, lost),
            PortSaveMsg::Verified {
                path,
                asked_by,
                read,
            } => store_save_verified(self, path, asked_by, read),
        }
    }

    /// `project`'s bind answered: the saves that waited for a bind run now,
    /// checked again; one whose project's bind still runs waits again.
    pub(crate) fn saves_after_bind(&mut self) -> Task<Message> {
        let waiting = self.document_state.document_saves.take_after_bind();
        Task::batch(waiting.into_iter().map(|asked| run_asked(self, asked)))
    }

    /// How the save of `path` asked by `asked_by` goes.
    pub(super) fn store_route(&mut self, path: &Path, asked_by: Subject) -> Result<SaveRoute> {
        store_route(self, path, asked_by)
    }

    /// Issue the write of `bytes` to `target` under `save`, begin its job,
    /// and run it; `expected` is what the file held when the sheet was loaded
    /// or last saved.
    pub(super) fn begin_store_write(
        &mut self,
        save: StoreSave,
        target: PathBuf,
        bytes: Vec<u8>,
        expected: ContentHash,
        revision: u64,
    ) -> Result<Task<Message>> {
        begin_store_write(self, save, target, bytes, expected, revision)
    }
}

fn store_route(app: &mut Signex, path: &Path, asked_by: Subject) -> Result<SaveRoute> {
    let Some(ports) = app.effect_ports.clone() else {
        return Ok(SaveRoute::Sink);
    };
    let place = SavePlace::of(app, path);
    let path_ops_mark = app.document_state.pending_path_ops.next_mark();
    let saves = &mut app.document_state.document_saves;
    if saves.is_store_write_overdue(path) {
        anyhow::bail!(
            "{} was not saved: its last save has not been answered by the store yet; save \
             again once it has (Messages says when)",
            path.display()
        );
    }
    if saves.is_store_writing(path) {
        saves.queue_behind_store_write((path.to_path_buf(), asked_by), path_ops_mark);
        crate::diagnostics::log_info(format!(
            "[save] {} is saved again once its save still writing ends",
            path.display()
        ));
        return Ok(SaveRoute::Held(Task::none()));
    }
    if waits_for_bind(app, path, &place, &asked_by) {
        let saves = &mut app.document_state.document_saves;
        saves.wait_for_bind((path.to_path_buf(), asked_by));
        crate::diagnostics::log_info(format!(
            "[save] {} is saved once its folder is bound",
            path.display()
        ));
        return Ok(SaveRoute::Held(Task::none()));
    }
    let save = admit_save(app, ports, path, &place, asked_by)?;
    if app
        .document_state
        .document_saves
        .lost_store_write(path)
        .is_some()
    {
        return Ok(SaveRoute::Held(verify_after_lost(path, save)?));
    }
    Ok(SaveRoute::Store(Box::new(save)))
}

/// Where a saved file lies: whose folder must be bound for it.
struct SavePlace {
    /// The open project that owns it; `None` for a loose sheet.
    project: Option<ProjectId>,
    folder: PathBuf,
}

impl SavePlace {
    fn of(app: &Signex, path: &Path) -> Self {
        app.document_state.project_owning(path).map_or_else(
            || Self {
                project: None,
                folder: path.parent().unwrap_or(path).to_path_buf(),
            },
            |project| Self {
                project: Some(project.id),
                folder: project.dir().to_path_buf(),
            },
        )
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
/// of a loose sheet nothing bound yet asks for the bind (it starts at the
/// end of this update); an agent's never does.
fn waits_for_bind(app: &mut Signex, path: &Path, place: &SavePlace, asked_by: &Subject) -> bool {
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
    let is_new = !admission.loose_folders().any(|held| *held == folder);
    if is_new {
        app.want_loose_folder_of(path);
    }
    is_new
}

/// The stamp of `asked_by`'s save of `path`, a sheet of `project` in `folder`.
fn admit_save(
    app: &Signex,
    ports: Arc<InstalledPorts>,
    path: &Path,
    place: &SavePlace,
    asked_by: Subject,
) -> Result<StoreSave> {
    let key = folder_key(path)
        .ok_or_else(|| anyhow::anyhow!("{} cannot be named as a store key", path.display()))?;
    let action = Action::of(crate::command::catalog::metadata_for_str(SAVE_DOCUMENT));
    let target = match place.project {
        Some(_) => ScopeTarget::ProjectReference,
        None => ScopeTarget::ProjectlessDocument,
    };
    let admitted = app.document_state.admission.admit(
        &asked_by,
        &action,
        None,
        place.project,
        target,
        EffectTarget::Exact(key.clone()),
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
        project: place.project,
        sheet: path.to_path_buf(),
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

/// The store's token for a file that holds `hash`: the native store's token
/// is the content hash of the file's bytes (write-ledger.md, B4).
fn version_of(hash: ContentHash) -> VersionToken {
    VersionToken::new(hash.to_raw())
}

fn begin_store_write(
    app: &mut Signex,
    save: StoreSave,
    target: PathBuf,
    bytes: Vec<u8>,
    expected: ContentHash,
    revision: u64,
) -> Result<Task<Message>> {
    let deadline = save_deadline(Instant::now());
    let (key, admitted, body) = (save.key, save.admitted, bytes.clone());
    // Issued under the file's slot, for the version the job finds there.
    let issue = move |version| {
        let write = DocumentWrite {
            key,
            bytes: body,
            expect: Expect::Version(version_of(version)),
            deadline,
        };
        Effect::WriteDocument(write).issue(&admitted)
    };
    let saves = &mut app.document_state.document_saves;
    saves.store_write_started(&target);
    let job = saves.begin(target.clone(), bytes).expecting(Some(expected));
    let hold = app.document_state.autosave.hold_for_save();
    let sequence = job.sequence();
    let handed = job.bytes();
    let carried = ContentHash::of(&handed);
    let ports = save.ports;
    let asked_by = save.asked_by;
    let path = target.clone();
    let stream = iced::stream::channel(2, async move |mut out| {
        let (ended, ends) = std::sync::mpsc::channel::<()>();
        let timer = Box::pin(crate::io_ports::worker::run_pure(move || {
            let left = deadline.saturating_duration_since(Instant::now());
            matches!(
                ends.recv_timeout(left),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            )
        }));
        let write = Box::pin(crate::io_ports::worker::run_job(move || {
            let mut lost = None;
            let result = job.run_through(|version| match issue(version) {
                Ok(issued) => landing(&path, perform_here(&ports, issued), carried, &mut lost),
                Err(refused) => Landing::Failed(format!(
                    "write {}: it was not issued: {refused:?}",
                    path.display()
                )),
            });
            drop(ended);
            (result, lost)
        }));
        let written = match iced::futures::future::select(timer, write).await {
            iced::futures::future::Either::Left((overdue, write)) => {
                if overdue == Ok(true) {
                    let overdue = PortSaveMsg::Overdue {
                        path: target.clone(),
                    };
                    (out.send(overdue.into()).await).ignore("the runtime stopped listening");
                }
                write.await
            }
            iced::futures::future::Either::Right((written, _timer)) => written,
        };
        let (result, lost) =
            written.unwrap_or_else(|error| (Err(format!("the save task failed: {error}")), None));
        let done = DocumentSaveDone {
            path: target,
            revision,
            save_as_from: None,
            bytes: handed,
            sequence,
            result,
            recovery_hold: Some(hold),
        };
        let ended = PortSaveMsg::Ended {
            done,
            asked_by,
            lost,
        };
        (out.send(ended.into()).await).ignore("the runtime stopped listening");
    });
    Ok(Task::run(stream, |message| message))
}

/// What the store's `answer` to the write of `path` comes to; a lost answer
/// records `carried`, the hash of the bytes it carried, in `lost`.
fn landing(
    path: &Path,
    answer: Result<EffectResult, NoEffectAnswer>,
    carried: ContentHash,
    lost: &mut Option<ContentHash>,
) -> Landing {
    let failed = |why: &str| Landing::Failed(format!("write {}: {why}", path.display()));
    match answer {
        Ok(EffectResult::WriteDocument(WriteOutcome::Written { .. })) => Landing::Written,
        Ok(EffectResult::WriteDocument(WriteOutcome::ExpectationFailed { observed: None })) => {
            Landing::Changed(DiskDrift::Missing)
        }
        // A save cannot re-create the folder (#1828): the card offers no
        // Re-create.
        Ok(EffectResult::WriteDocument(WriteOutcome::Failed(Failure::MissingParentDir))) => {
            Landing::Changed(DiskDrift::FolderMissing)
        }
        Ok(EffectResult::WriteDocument(WriteOutcome::Failed(Failure::RefusedReference))) => {
            Landing::Failed(format!("{}{OUT_OF_OPENED_FOLDER}", path.display()))
        }
        Ok(EffectResult::WriteDocument(WriteOutcome::ExpectationFailed { .. })) => {
            Landing::Changed(DiskDrift::Changed)
        }
        Ok(EffectResult::WriteDocument(WriteOutcome::Failed(failure))) => {
            failed(&crate::app::store_failure::failure_text(
                &failure,
                "the project folder",
                "the store could not write it",
            ))
        }
        Ok(EffectResult::Unsupported(_)) => failed("no document store is installed"),
        Ok(_) => failed("the store answered something else"),
        Err(no_answer) => {
            *lost = Some(carried);
            failed(&format!(
                "{no_answer}, so it is not known whether the save landed; the next save of \
                 this file reads it first"
            ))
        }
    }
}

fn store_save_overdue(app: &mut Signex, path: &Path) -> Task<Message> {
    crate::diagnostics::log_warning(format!(
        "[save] the store has not answered the save of {} in time; it keeps its place, and \
         saves of this file are refused until it answers",
        path.display()
    ));
    if let Some(queued) = app.document_state.document_saves.store_write_overdue(path) {
        refuse_queued(&queued);
    }
    Task::none()
}

fn store_save_ended(
    app: &mut Signex,
    done: DocumentSaveDone,
    asked_by: Subject,
    lost: Option<ContentHash>,
) -> Task<Message> {
    let path = done.path.clone();
    let after = (app.document_state.document_saves).store_write_ended(&path, lost);
    let completed = app.handle_document_saved_by(done, Some(asked_by));
    let next = match after {
        QueuedAfter::None => Task::none(),
        QueuedAfter::Runs((queued, asked_by), mark) => {
            // Its token is released only once its own job holds one; a path
            // operation registered after it was queued waits for it.
            let before = PathOpId::from_mark(mark);
            let task = (app.begin_schematic_save_queued(queued, asked_by, before)).unwrap_or_else(
                |error| {
                    app.report_save_failure("Failed to save active document", &error);
                    Task::none()
                },
            );
            (app.document_state.document_saves).queued_handed_over(&path);
            task
        }
        QueuedAfter::Refused(queued) => {
            refuse_queued(&queued);
            Task::none()
        }
    };
    Task::batch([completed, next])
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
fn run_asked(app: &mut Signex, (path, asked_by): AskedSave) -> Task<Message> {
    match app.begin_schematic_save_asked(path, asked_by) {
        Ok(task) => task,
        Err(error) => {
            app.report_save_failure("Failed to save active document", &error);
            Task::none()
        }
    }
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
            crate::diagnostics::log_warning(format!(
                "[save] {} was not saved: after its lost save the file could not be read: {why}",
                path.display()
            ));
            return Task::none();
        }
    };
    let saves = &mut app.document_state.document_saves;
    let carried = saves.lost_store_write(&path);
    saves.store_write_verified(&path);
    if let Some(hash) = found.filter(|hash| Some(*hash) == carried) {
        // The lost write landed: the file holds its bytes, read back now.
        saves.set_baseline_from_read(path.clone(), hash);
    }
    run_asked(app, (path, asked_by))
}

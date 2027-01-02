//! The other files a project's folder holds, written through the document
//! store (write-ledger.md, Stage D): a block diagram's or an Export Job's
//! save ([`begin_file_save`], routed as a sheet's save is), and a write a
//! command or a run makes with no document open for it
//! ([`begin_file_write`]). Each is admitted for the subject that asked. One
//! store write of a file runs at a time; a write that must wait is kept in
//! [`WaitingFileWrites`] and begun again when a write or a bind ended. An
//! edit reads the file, changes it and writes it over exactly the version it
//! read, so it never replaces another writer's change.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use iced::Task;
use iced::futures::SinkExt as _;
use signex_commands::admission::Subject;
use signex_io::Failure;

use super::save_port::{
    PortSaveMsg, SaveRoute, StoreSave, UnboundSave, admit_save, land_and_run_queued, no_store,
    written_by_the_store,
};
use super::save_step::carry_out;
use super::store_write::{SaveExpect, StoreWrite};
use crate::app::core::ports::admission::EffectTarget;
use crate::app::core::ports::effect::{Effect, EffectResult, NotPerformed, Performer};
use crate::app::images::reencode::ReencodedWrite;
use crate::app::state::{AdmittedSave, CaseFold, FileWriteLanding, FileWritePlan, SaveStep};
use crate::app::store_failure::{OVERDUE, failure_text};
use crate::app::{Message, Signex};
use crate::ignore::IgnoreResult as _;
use crate::persist::{ContentHash, DocumentSaveJob, FileWriteTicket, SaveOutcome};

/// Makes a file's new bytes from the ones it holds; `Err` writes nothing.
pub(crate) type FileEdit = Box<dyn FnOnce(Vec<u8>) -> Result<Vec<u8>, String> + Send>;

/// The message a write's end is told by.
pub(crate) type FileWriteDone = Box<dyn FnOnce(FileWriteEnd) -> Message + Send>;

/// What a write puts in its file.
pub(crate) enum FileContent {
    /// These bytes, over what `expect` says.
    Bytes { bytes: Vec<u8>, expect: SaveExpect },
    /// [`Self::Bytes`] of a block diagram made from the sheets: never written
    /// under a diagram open there, which is looked for each time the write
    /// would begin (#4508). `fold` is the case rule of its path.
    Derived {
        bytes: Vec<u8>,
        expect: SaveExpect,
        fold: CaseFold,
    },
    /// The file as it is at the write, changed.
    Edit(FileEdit),
}

/// One write of a file, and who asked for it.
pub(crate) struct FileWrite {
    pub(crate) path: PathBuf,
    pub(crate) asked_by: Subject,
    pub(crate) content: FileContent,
    pub(crate) done: FileWriteDone,
}

/// A read of a file a run will write, under the stamp its write would get:
/// which version of it the run may replace.
pub(crate) struct FileRead(StoreSave);

impl FileRead {
    /// The version the file holds, `None` when nothing is there; `Err` when
    /// that is not known. Blocking: on the run's worker.
    pub(crate) fn version(self) -> Result<Option<ContentHash>, String> {
        let Self(StoreSave {
            ports,
            admitted,
            key,
            ..
        }) = self;
        let unread = |why: &str| format!("the file there could not be read first: {why}");
        let read = Performer::within(&ports, admitted, |performer| {
            performer.perform(Effect::ReadDocument(key))
        });
        match read {
            Ok(EffectResult::ReadDocument(Ok(bytes))) => Ok(Some(ContentHash::of(&bytes))),
            Ok(EffectResult::ReadDocument(Err(Failure::NotFound))) => Ok(None),
            Ok(EffectResult::ReadDocument(Err(failure))) => Err(unread(&failure_text(
                &failure,
                "the project folder",
                "the store could not read it",
            ))),
            Ok(_) => Err(unread("the store answered something else")),
            Err(NotPerformed::Refused(refused)) => Err(unread(&refused.to_string())),
            Err(NotPerformed::Lost) => Err(unread("the store lost the read")),
            Err(NotPerformed::Overdue) => Err(unread(OVERDUE)),
        }
    }
}

/// Writes that wait for another write of their file, or for their project's
/// folder to be bound, under the tickets the core keeps in order.
pub(crate) type WaitingFileWrites = HashMap<FileWriteTicket, FileWrite>;

/// How a write ended.
#[derive(Debug, Clone)]
pub(crate) struct FileWriteEnd {
    pub(crate) result: Result<SaveOutcome, String>,
    /// What an edit read and what it wrote.
    pub(crate) versions: Option<(ContentHash, ContentHash)>,
    /// Not begun: the diagram is open in a tab ([`FileContent::Derived`]).
    pub(crate) is_open_in_tab: bool,
}

impl FileWriteEnd {
    fn refused(why: String) -> Self {
        Self {
            result: Err(why),
            versions: None,
            is_open_in_tab: false,
        }
    }

    fn open_in_tab() -> Self {
        Self {
            is_open_in_tab: true,
            ..Self::refused("it is open in a tab".into())
        }
    }

    /// Whether the write landed, or why not.
    pub(crate) fn landed(&self) -> Result<(), String> {
        match &self.result {
            Ok(SaveOutcome::Written) => Ok(()),
            Ok(SaveOutcome::Superseded) => Err("a newer write of the file landed first".into()),
            Ok(SaveOutcome::DiskChanged(drift)) => Err(format!(
                "the file {}; nothing was written",
                drift.describe()
            )),
            Err(why) => Err(why.clone()),
        }
    }

    /// What a landed edit read and what it wrote.
    pub(crate) fn edited(self) -> Result<(ContentHash, ContentHash), String> {
        self.landed()?;
        self.versions
            .ok_or_else(|| "the write was no edit of the file".to_string())
    }
}

/// How a document's save began.
pub(crate) enum FileSave {
    /// Its write runs; its end is told.
    Begun(Task<Message>),
    /// It waits, and is asked again by itself: nothing is told of this ask.
    Held(Task<Message>),
}

/// The store answered a file's write, or lost it.
#[derive(Debug, Clone)]
pub struct FileStoreEnd {
    pub(crate) path: PathBuf,
    pub(crate) landing: FileWriteLanding,
    /// The message that tells its caller, handled in the same update so a
    /// quit or Save All never sees the file between the two.
    pub(crate) then: Box<Message>,
}

impl Signex {
    /// Begin the save of an open document at `write.path`, routed as a
    /// sheet's save is. `Err` when it is refused: nothing is told then.
    pub(crate) fn begin_file_save(&mut self, write: FileWrite) -> anyhow::Result<FileSave> {
        begin_file_save(self, write)
    }

    /// Begin a write no open document's save makes; `write.done` tells its
    /// end, a refusal included.
    pub(crate) fn begin_file_write(&mut self, write: FileWrite) -> Task<Message> {
        begin_file_write(self, write)
    }

    /// Admit the read of `path` at the start of a run that will write it as
    /// `asked_by`. `Err` when that write would be refused, and while the
    /// opening of its project has not finished.
    pub(crate) fn admit_file_read(
        &self,
        path: &Path,
        asked_by: &Subject,
    ) -> anyhow::Result<FileRead> {
        admit_file_read(self, path, asked_by)
    }

    /// Begin the writes that waited; one that still must wait is kept.
    pub(super) fn run_waiting_file_writes(&mut self) -> Task<Message> {
        run_waiting_file_writes(self)
    }
}

fn begin_file_save(app: &mut Signex, write: FileWrite) -> anyhow::Result<FileSave> {
    match app.store_route(&write.path, None, write.asked_by.clone())? {
        SaveRoute::Held(task) => Ok(FileSave::Held(task)),
        SaveRoute::Store(save) => Ok(FileSave::Begun(run_file_write(app, *save, write, true))),
    }
}

/// Carry out `step` of the save of the open document at `path`; `write_of`
/// makes the write from what the core planned.
pub(crate) fn run_file_save<W>(
    app: &mut Signex,
    path: &Path,
    step: SaveStep<W>,
    write_of: impl FnOnce(W) -> (AdmittedSave, FileWrite),
) -> anyhow::Result<Task<Message>> {
    carry_out(app, path, step, |app, planned| {
        let ports = app.effect_ports.clone().ok_or_else(no_store)?;
        let (save, write) = write_of(planned);
        Ok(run_file_write(
            app,
            StoreSave::new(ports, save),
            write,
            true,
        ))
    })
}

fn begin_file_write(app: &mut Signex, write: FileWrite) -> Task<Message> {
    if let FileContent::Derived { fold, .. } = &write.content
        && (app.document_state.open_diagram_at(&write.path, *fold)).is_some()
    {
        return Task::done((write.done)(FileWriteEnd::open_in_tab()));
    }
    match file_write_route(app, &write.path, &write.asked_by) {
        Ok(FileWriteRoute::Store(save)) => run_file_write(app, *save, write, false),
        Ok(FileWriteRoute::Waits(ticket)) => {
            app.ui_state.waiting_file_writes.insert(ticket, write);
            Task::none()
        }
        Err(why) => Task::done((write.done)(FileWriteEnd::refused(format!("{why:#}")))),
    }
}

fn admit_file_read(app: &Signex, path: &Path, asked_by: &Subject) -> anyhow::Result<FileRead> {
    let ports = app.effect_ports.clone().ok_or_else(no_store)?;
    let place = app.document_state.save_place(path, None);
    let is_binding =
        (place.project).is_some_and(|project| app.agent.journal_binds_running.contains(&project));
    // The admission answers first: its own refusal stands, bind or no bind.
    let admitted = admit_save(
        app,
        ports,
        path,
        &place,
        asked_by.clone(),
        EffectTarget::Exact,
    );
    match admitted {
        Err(refused) if !is_binding || UnboundSave::find(&refused).is_none() => Err(refused),
        _ if is_binding => Err(anyhow::anyhow!(
            "the opening of its project has not finished; run the command again"
        )),
        admitted => admitted.map(FileRead),
    }
}

/// How a write goes, as the core plans it ([`FileWritePlan`]).
enum FileWriteRoute {
    Store(Box<StoreSave>),
    Waits(FileWriteTicket),
}

fn file_write_route(
    app: &mut Signex,
    path: &Path,
    asked_by: &Subject,
) -> anyhow::Result<FileWriteRoute> {
    app.refuse_while_project_moves(path, "write")?;
    let ports = app.effect_ports.clone();
    let binds = &app.agent.journal_binds_running;
    let is_binding = |project| binds.contains(&project);
    let plan = (app.document_state).plan_file_write(path, asked_by, ports.is_some(), is_binding)?;
    Ok(match plan {
        FileWritePlan::Waits(ticket) => FileWriteRoute::Waits(ticket),
        FileWritePlan::Write(save) => {
            let ports = ports.ok_or_else(no_store)?;
            FileWriteRoute::Store(Box::new(StoreSave::new(ports, *save)))
        }
    })
}

fn run_waiting_file_writes(app: &mut Signex) -> Task<Message> {
    let waiting = app.document_state.take_waiting_file_writes();
    Task::batch(waiting.into_iter().filter_map(|ticket| {
        let write = app.ui_state.waiting_file_writes.remove(&ticket)?;
        Some(begin_file_write(app, write))
    }))
}

/// Run the admitted `write` on a worker: its job holds its token and its
/// file's order slot until the store answers.
fn run_file_write(
    app: &mut Signex,
    save: StoreSave,
    write: FileWrite,
    is_document_save: bool,
) -> Task<Message> {
    let FileWrite {
        path,
        content,
        done,
        ..
    } = write;
    let is_edit = matches!(content, FileContent::Edit(_));
    let expect = match &content {
        FileContent::Bytes { expect, .. } | FileContent::Derived { expect, .. } => *expect,
        // Chosen by the edit itself, from what it reads.
        FileContent::Edit(_) => SaveExpect::Found,
    };
    let job = app.document_state.begin_file_write_job(&path);
    let stream = iced::stream::channel(2, async move |mut out| {
        let work = move |store: StoreWrite| write_content(store, job, content);
        let ended = written_by_the_store(&mut out, save, &path, expect, work).await;
        let (end, lost, seen) = ended.unwrap_or_else(|error| {
            let why = format!("the save task failed: {error}");
            (FileWriteEnd::refused(why), None, None)
        });
        let landing = FileWriteLanding {
            is_written: matches!(end.result, Ok(SaveOutcome::Written)),
            is_edit,
            is_document_save,
            lost,
            seen,
        };
        let ended = PortSaveMsg::FileEnded(FileStoreEnd {
            path,
            landing,
            then: Box::new(done(end)),
        });
        (out.send(ended.into()).await).ignore("the runtime stopped listening");
    });
    Task::run(stream, |message| message)
}

/// The end of a write, the hash of the bytes a lost one carried, and what a
/// refused one found.
type ContentEnd = (
    FileWriteEnd,
    Option<ContentHash>,
    Option<Option<ContentHash>>,
);

/// The blocking half.
fn write_content(store: StoreWrite, job: DocumentSaveJob, content: FileContent) -> ContentEnd {
    match content {
        FileContent::Bytes { bytes, .. } | FileContent::Derived { bytes, .. } => {
            let end = store.run(ReencodedWrite::new(job.with_bytes(bytes), None));
            let told = FileWriteEnd {
                result: end.result,
                versions: None,
                is_open_in_tab: false,
            };
            (told, end.lost, end.seen)
        }
        // A lost edit leaves the baseline as it was, so the next save of the
        // document compares and asks; what it found was shown to nobody.
        FileContent::Edit(edit) => {
            let end = edit_file(store, job, edit);
            (end.unwrap_or_else(FileWriteEnd::refused), None, None)
        }
    }
}

/// Write the file changed by `edit` over exactly the version read here.
fn edit_file(
    store: StoreWrite,
    job: DocumentSaveJob,
    edit: FileEdit,
) -> Result<FileWriteEnd, String> {
    let found = store
        .read_now()?
        .ok_or_else(|| format!("{} is not there", store.path.display()))?;
    let before = ContentHash::of(&found);
    let edited = edit(found)?;
    let after = ContentHash::of(&edited);
    let store = StoreWrite {
        expect: SaveExpect::Seen(Some(before)),
        ..store
    };
    let end = store.run(ReencodedWrite::new(job.with_bytes(edited), None));
    Ok(FileWriteEnd {
        result: end.result,
        versions: Some((before, after)),
        is_open_in_tab: false,
    })
}

/// The store answered a file's write: the records take it, its caller is
/// told, and what waited for it goes on.
pub(super) fn file_write_ended(app: &mut Signex, end: FileStoreEnd) -> Task<Message> {
    let FileStoreEnd {
        path,
        landing,
        then,
    } = end;
    let after = app.document_state.file_write_ended(&path, landing);
    let told = land_and_run_queued(app, vec![(path, after)], |app| app.dispatch_update(*then));
    Task::batch([told, app.run_waiting_file_writes()])
}

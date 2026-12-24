//! The Design Notebook's files through the document store (write-ledger.md,
//! Stage D): the notebook, the design report, and what the notebook
//! commands write (a marked chapter, an attached file's copy, a generated
//! report). Each is written whole under the save's stamp, in the order
//! given; the first one not written stops the rest. The folders between the
//! project folder and the file are made first, each under a stamp of its
//! own, and the project folder itself is never made again. What landed goes
//! back to the asker in the same update ([`PageLanded`]).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use iced::Task;
use iced::futures::SinkExt as _;
use iced::futures::channel::mpsc::Sender;
use signex_commands::admission::Subject;
use signex_io::Failure;

use super::save_port::{
    PortSaveMsg, SavePlace, SaveRoute, StoreSave, admit_save, run_queued, written_by_the_store,
};
use super::store_write::{SaveExpect, StoreWrite};
use crate::app::core::ports::admission::EffectTarget;
use crate::app::core::ports::effect::{Effect, EffectResult};
use crate::app::images::reencode::ReencodedWrite;
use crate::app::notebook_generate::{
    GenerateFinished, generated_report_landed, generated_report_written,
};
use crate::app::notebook_measurements::{NotebookRead, notebook_files_written};
use crate::app::root_binding::perform_here;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::ignore::IgnoreResult as _;
use crate::persist::{ContentHash, DiskDrift, DocumentSaveJob, SaveOutcome, SeenVersion};

/// What a page's write expects to find at its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageExpect {
    /// Nothing: a file found there is kept.
    New,
    /// These bytes, last read or saved, or a file that is gone: it is
    /// written again.
    AsRead(ContentHash),
    /// These bytes and nothing else: a file that is gone is a change too.
    Exactly(ContentHash),
    /// What the File Changed on Disk card showed and the person chose to
    /// replace.
    Shown(SeenVersion),
    /// Whatever a read right before the write finds.
    Found,
}

impl PageExpect {
    /// The version recorded for the write's job, and how the store takes it.
    fn parts(self) -> (Option<ContentHash>, SaveExpect) {
        match self {
            Self::New => (None, SaveExpect::Recorded),
            Self::AsRead(hash) => (Some(hash), SaveExpect::RecordedOrAbsent),
            Self::Exactly(hash) => (Some(hash), SaveExpect::Recorded),
            Self::Shown(seen) => (None, SaveExpect::Seen(seen)),
            Self::Found => (None, SaveExpect::Found),
        }
    }
}

/// One file to write whole.
#[derive(Debug, Clone, PartialEq)]
pub struct PageFile {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    pub expect: PageExpect,
}

/// Who hears how the write ended.
#[derive(Debug, Clone)]
pub enum PageLanded {
    /// The notebook of an open project; `text` is what was written.
    Notebook { project_id: ProjectId, text: String },
    /// The design report held for an open project.
    Report { project_id: ProjectId, text: String },
    /// A measurement command: its caller is answered now.
    Command(Box<NotebookRead>),
    /// `generate_design_notebook save=true`: its caller is answered now.
    Generated(Box<GenerateFinished>),
}

/// Why a page was not written.
#[derive(Debug, Clone)]
pub struct PageRefused {
    /// The file is not what the write expected.
    pub drift: Option<DiskDrift>,
    pub why: String,
    /// The store lost the write: whether it landed is not known.
    pub is_lost: bool,
    /// The files of the same save written before it: they stay.
    pub written: Vec<PathBuf>,
}

/// How the write of one file ended.
#[derive(Debug, Clone)]
struct PageEnd {
    path: PathBuf,
    /// `None`: not begun, since a file before it was not written.
    result: Option<Result<SaveOutcome, String>>,
    lost: Option<ContentHash>,
    seen: Option<SeenVersion>,
}

/// The files of one page save, all ended.
#[derive(Debug, Clone)]
pub struct PageSaveEnd {
    files: Vec<PageEnd>,
    landed: PageLanded,
}

/// How a page save asked for goes on.
pub(crate) enum PageRoute {
    /// Its write runs.
    Begun(Task<Message>),
    /// It waits (for a bind, a write before it or a read of the file) and
    /// is asked again by [`Signex::begin_page_save_asked`].
    Held(Task<Message>),
}

/// An admitted write, its job begun.
struct PageWrite {
    path: PathBuf,
    save: StoreSave,
    /// The folders to make first, the outermost first.
    folders: Vec<StoreSave>,
    job: DocumentSaveJob,
    expect: SaveExpect,
}

/// Save `file` through the document store for `asked_by`. Refused, with
/// nothing begun, while its project folder moves or switches branch, in a
/// folder that is not bound, and behind an overdue write.
pub(crate) fn begin_page_save(
    app: &mut Signex,
    file: PageFile,
    asked_by: Subject,
    landed: PageLanded,
) -> Result<PageRoute> {
    refuse_page_write(app, &file.path)?;
    match app.store_route(&file.path, None, asked_by)? {
        SaveRoute::Store(save) => {
            write_pages(app, vec![(file, *save)], landed).map(PageRoute::Begun)
        }
        SaveRoute::Held(task) => Ok(PageRoute::Held(task)),
        SaveRoute::Sink => anyhow::bail!("no document store is installed"),
    }
}

/// Write a notebook command's `files` through the document store for
/// `asked_by`, all admitted before the first is begun. Never waits: the
/// caller is refused and runs the command again.
pub(crate) fn begin_command_writes(
    app: &mut Signex,
    files: Vec<PageFile>,
    asked_by: &Subject,
    landed: PageLanded,
) -> Result<Task<Message>> {
    let mut admitted = Vec::with_capacity(files.len());
    for file in files {
        let save = admit_command_write(app, &file.path, asked_by)?;
        admitted.push((file, save));
    }
    write_pages(app, admitted, landed)
}

/// The page save of `path` that waited, asked again: by what is held there
/// now, nothing when it was closed meanwhile.
pub(super) fn begin_page_save_asked(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
) -> Result<Task<Message>> {
    if app.document_state.document_saves.is_store_writing(path) {
        // Asked twice while it waited: the other one runs.
        return Ok(Task::none());
    }
    if app.notebook_at_path(path).is_some() {
        return app.begin_notebook_save_at(path, asked_by);
    }
    if app.generated_report_at(path).is_some() {
        return app.begin_generated_report_save_at(path, asked_by);
    }
    Ok(Task::none())
}

/// Whether `path` names a notebook file, the design report included.
pub(super) fn is_page_path(path: &Path) -> bool {
    crate::app::file_extension::has_extension(path, "snxnbk")
}

/// Refuse a write of `path` while its folder is renamed, a file operation
/// holds it, or a branch switch replaces the files.
fn refuse_page_write(app: &Signex, path: &Path) -> Result<()> {
    app.refuse_while_project_moves(path, "save")?;
    app.refuse_save_while_path_op(path)?;
    app.refuse_during_branch_switch(path)
}

fn admit_command_write(app: &Signex, path: &Path, asked_by: &Subject) -> Result<StoreSave> {
    refuse_page_write(app, path)?;
    let ports = (app.effect_ports.clone())
        .ok_or_else(|| anyhow::anyhow!("no document store is installed"))?;
    let saves = &app.document_state.document_saves;
    let place = SavePlace::of(app, path, None);
    let is_binding =
        (place.project).is_some_and(|id| app.agent.journal_binds_running.contains(&id));
    if saves.is_store_writing(path) || is_binding {
        anyhow::bail!(
            "{} was not written: a save of it, or the opening of its project, has not finished; \
             run the command again",
            path.display()
        );
    }
    admit_save(
        app,
        ports,
        path,
        &place,
        asked_by.clone(),
        EffectTarget::Exact,
    )
}

/// The stamps of the folders between the project folder and `path`, the
/// outermost first; the project folder itself is not one of them.
fn admit_folders(app: &Signex, path: &Path, save: &StoreSave) -> Result<Vec<StoreSave>> {
    let place = SavePlace::of(app, path, None);
    let mut folders: Vec<&Path> = (path.ancestors().skip(1))
        .take_while(|at| *at != place.folder && at.starts_with(&place.folder))
        .collect();
    folders.reverse();
    folders
        .into_iter()
        .map(|folder| {
            let ports = Arc::clone(&save.ports);
            let asked_by = save.asked_by.clone();
            admit_save(app, ports, folder, &place, asked_by, EffectTarget::Exact)
        })
        .collect()
}

/// Begin the job of each file under its stamp and run them in order.
fn write_pages(
    app: &mut Signex,
    files: Vec<(PageFile, StoreSave)>,
    landed: PageLanded,
) -> Result<Task<Message>> {
    let mut admitted = Vec::with_capacity(files.len());
    for (file, save) in files {
        let folders = match file.expect {
            // Its folder held the file when it was read.
            PageExpect::Exactly(_) => Vec::new(),
            _ => admit_folders(app, &file.path, &save)?,
        };
        admitted.push((file, save, folders));
    }
    let mut writes = Vec::with_capacity(admitted.len());
    for (file, save, folders) in admitted {
        let PageFile {
            path,
            bytes,
            expect,
        } = file;
        let (recorded, expect) = expect.parts();
        writes.push(PageWrite {
            job: (app.document_state).begin_page_write(&path, bytes, recorded),
            path,
            save,
            folders,
            expect,
        });
    }
    let stream = iced::stream::channel(2, async move |mut out| {
        let mut files: Vec<PageEnd> = Vec::with_capacity(writes.len());
        for write in writes {
            let is_stopped = (files.last()).is_some_and(|end| !end.is_written());
            files.push(if is_stopped {
                PageEnd::not_begun(write.path)
            } else {
                write_page(&mut out, write).await
            });
        }
        let ended = PortSaveMsg::PageEnded(Box::new(PageSaveEnd { files, landed }));
        (out.send(ended.into()).await).ignore("the runtime stopped listening");
    });
    Ok(Task::run(stream, |message| message))
}

impl PageEnd {
    fn not_begun(path: PathBuf) -> Self {
        Self {
            path,
            result: None,
            lost: None,
            seen: None,
        }
    }

    fn is_written(&self) -> bool {
        matches!(self.result, Some(Ok(SaveOutcome::Written)))
    }
}

/// Write one file on a worker, its folders first.
async fn write_page(out: &mut Sender<Message>, write: PageWrite) -> PageEnd {
    let PageWrite {
        path,
        save,
        folders,
        job,
        expect,
    } = write;
    let work = move |store: StoreWrite| match make_folders(&store, &folders) {
        Err(result) => (result, None, None),
        Ok(()) => {
            let end = store.run(ReencodedWrite::new(job, None));
            (end.result, end.lost, end.seen)
        }
    };
    let ended = written_by_the_store(out, save, &path, expect, work).await;
    let (result, lost, seen) =
        ended.unwrap_or_else(|error| (Err(format!("the save task failed: {error}")), None, None));
    PageEnd {
        path,
        result: Some(result),
        lost,
        seen,
    }
}

/// Make each of `folders` that is missing; `Err` holds how the save ended
/// when one could not be made.
fn make_folders(
    store: &StoreWrite,
    folders: &[StoreSave],
) -> Result<(), Result<SaveOutcome, String>> {
    for folder in folders {
        let issued = Effect::MakeDocumentFolder(folder.key.clone())
            .issue(&folder.admitted)
            .map_err(|refused| Err(store.failed(&format!("it was not issued: {refused:?}"))))?;
        match perform_here(&store.ports, issued) {
            Ok(EffectResult::DocumentsChanged(Ok(_))) => {}
            Ok(EffectResult::DocumentsChanged(Err(Failure::MissingParentDir))) => {
                return Err(Ok(SaveOutcome::DiskChanged(DiskDrift::FolderMissing)));
            }
            Ok(EffectResult::DocumentsChanged(Err(failure))) => {
                return Err(Err(store.failure(&failure)));
            }
            Ok(_) => return Err(Err(store.failed("the store answered something else"))),
            Err(no_answer) => {
                return Err(Err(
                    store.failed(&format!("its folder was not made: {no_answer}"))
                ));
            }
        }
    }
    Ok(())
}

/// Why the write of `path` that ended with `result` did not land, after
/// those of `written`.
fn refusal_of(
    path: &Path,
    result: Result<SaveOutcome, String>,
    is_lost: bool,
    written: &[PathBuf],
) -> Option<PageRefused> {
    let (drift, why) = match result {
        Ok(SaveOutcome::Written) => return None,
        Ok(SaveOutcome::Superseded) => (
            None,
            format!("{}: a newer save of it landed first", path.display()),
        ),
        Ok(SaveOutcome::DiskChanged(drift)) => (
            Some(drift),
            format!("{} {}", path.display(), drift.describe()),
        ),
        Err(why) => (None, why),
    };
    Some(PageRefused {
        drift,
        why,
        is_lost,
        written: written.to_vec(),
    })
}

/// The store answered or lost every file of a page save.
pub(super) fn page_save_ended(app: &mut Signex, end: PageSaveEnd) -> Task<Message> {
    let PageSaveEnd { files, landed } = end;
    let mut refused = None;
    let mut written = Vec::new();
    let mut queued = Vec::with_capacity(files.len());
    for file in files {
        let is_written = file.is_written();
        let PageEnd {
            path,
            result,
            lost,
            seen,
        } = file;
        let after = (app.document_state).end_page_write(&path, is_written, lost, seen);
        let refusal = result.and_then(|result| refusal_of(&path, result, lost.is_some(), &written));
        refused = refused.or(refusal);
        if is_written {
            written.push(path.clone());
        }
        queued.push((path, after));
    }
    let landed = page_landed(app, landed, refused.map_or(Ok(()), Err));
    let next: Vec<_> = (queued.into_iter())
        .map(|(path, after)| run_queued(app, &path, after))
        .collect();
    Task::batch(std::iter::once(landed).chain(next))
}

fn page_landed(
    app: &mut Signex,
    landed: PageLanded,
    result: Result<(), PageRefused>,
) -> Task<Message> {
    match landed {
        PageLanded::Notebook { project_id, text } => {
            app.notebook_page_landed(project_id, text, result);
            Task::none()
        }
        PageLanded::Report { project_id, text } => {
            let result = result.map_err(|refused| refused.why);
            generated_report_landed(app, project_id, &text, result)
        }
        PageLanded::Command(read) => notebook_files_written(app, *read, result),
        PageLanded::Generated(finished) => generated_report_written(app, *finished, result),
    }
}

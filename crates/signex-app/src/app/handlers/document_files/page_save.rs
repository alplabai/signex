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
    PortSaveMsg, StoreSave, land_and_run_queued, no_store, written_by_the_store,
};
use super::save_step::carry_out;
use super::store_write::{SaveExpect, StoreWrite};
use crate::app::core::ports::effect::{Effect, EffectResult};
use crate::app::handlers::dock::project_navigation::folder_moved_away;
use crate::app::images::reencode::ReencodedWrite;
use crate::app::notebook_generate::{
    GenerateFinished, generated_report_landed, generated_report_written,
};
use crate::app::notebook_measurements::{NotebookRead, notebook_files_written};
use crate::app::root_binding::perform_here;
use crate::app::state::{
    FileSaveAnswers, HeldPage, HeldPageWrite, NotebookNotSaved, NotebookSave, NotebookSaveAnswers,
    PageWrite, ProjectId, SaveStep, StoreAnswers,
};
pub(crate) use crate::app::state::{PageExpect, PageFile};
use crate::app::{Message, Signex};
use crate::ignore::IgnoreResult as _;
use crate::persist::{ContentHash, DiskDrift, DocumentSaveJob, SaveOutcome, SeenVersion};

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

/// An admitted write, its job begun.
struct PageJob {
    path: PathBuf,
    save: StoreSave,
    /// The folders to make first, the outermost first.
    folders: Vec<StoreSave>,
    job: DocumentSaveJob,
    expect: SaveExpect,
}

/// Save the notebook `id` at `path` for `asked_by` through the document
/// store, as the core plans it (`state/page_save.rs`).
pub(crate) fn begin_notebook_page(
    app: &mut Signex,
    request: NotebookSave,
) -> Result<Task<Message>, NotebookNotSaved> {
    let (id, path) = (request.project_id, request.path.clone());
    let design = app.notebook_design(id);
    let binds = &app.agent.journal_binds_running;
    let answers = NotebookSaveAnswers {
        file: FileSaveAnswers {
            store: StoreAnswers {
                has_store: app.effect_ports.is_some(),
                is_binding: &|project| binds.contains(&project),
            },
            moved_away: folder_moved_away(app, &path).cloned(),
        },
        design: &design,
        now: app.ui_state.io.clock.now().into(),
        unreadable: &|error| {
            crate::diagnostics::log_warning(format!(
                "[notebook] the saved file reads back with an error: {error}"
            ));
        },
    };
    let step = (app.document_state).plan_notebook_page(request, answers)?;
    let landed = |project_id, text| PageLanded::Notebook { project_id, text };
    carry_out_page(app, &path, step, landed).map_err(|error| {
        (app.document_state).note_notebook_not_saved(id, format!("{error:#}"));
        NotebookNotSaved::Refused(error)
    })
}

/// Save the design report held at `path` for `asked_by`, as the core plans
/// it.
pub(crate) fn begin_report_page(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
) -> Result<Task<Message>> {
    let binds = &app.agent.journal_binds_running;
    let answers = FileSaveAnswers {
        store: StoreAnswers {
            has_store: app.effect_ports.is_some(),
            is_binding: &|project| binds.contains(&project),
        },
        moved_away: folder_moved_away(app, path).cloned(),
    };
    let step = (app.document_state).plan_report_page(path, asked_by, answers)?;
    let landed = |project_id, text| PageLanded::Report { project_id, text };
    carry_out_page(app, path, step, landed)
}

/// Carry out `step` of the save of the page at `path`; `landed` is who hears
/// how its write ended.
fn carry_out_page(
    app: &mut Signex,
    path: &Path,
    step: SaveStep<HeldPageWrite>,
    landed: fn(ProjectId, String) -> PageLanded,
) -> Result<Task<Message>> {
    carry_out(app, path, step, |app, held| {
        let HeldPageWrite {
            project_id,
            text,
            write,
        } = held;
        write_pages(app, vec![write], landed(project_id, text))
    })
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
    let binds = &app.agent.journal_binds_running;
    let store = StoreAnswers {
        has_store: app.effect_ports.is_some(),
        is_binding: &|project| binds.contains(&project),
    };
    let moved_away = |path: &Path| folder_moved_away(app, path).cloned();
    let writes = (app.document_state).plan_command_pages(files, asked_by, store, &moved_away)?;
    write_pages(app, writes, landed)
}

/// The page save of `path` that waited, asked again, if the core finds it
/// still due.
pub(crate) fn begin_page_save_asked(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
) -> Result<Task<Message>> {
    match app.document_state.page_to_save_again(path) {
        Some(HeldPage::Notebook) => app.begin_notebook_save_at(path, asked_by),
        Some(HeldPage::Report) => app.begin_generated_report_save_at(path, asked_by),
        None => Ok(Task::none()),
    }
}

/// Whether `path` names a notebook file, the design report included.
pub(super) fn is_page_path(path: &Path) -> bool {
    crate::app::file_extension::has_extension(path, "snxnbk")
}

/// Begin the job of each planned write and run them in order.
fn write_pages(
    app: &mut Signex,
    planned: Vec<PageWrite>,
    landed: PageLanded,
) -> Result<Task<Message>> {
    let ports = app.effect_ports.clone().ok_or_else(no_store)?;
    let stamp = |save| StoreSave::new(Arc::clone(&ports), save);
    let mut writes = Vec::with_capacity(planned.len());
    for write in planned {
        let PageWrite {
            path,
            bytes,
            recorded,
            expect,
            save,
            folders,
        } = write;
        writes.push(PageJob {
            job: (app.document_state).begin_page_write(&path, bytes, recorded),
            path,
            save: stamp(save),
            folders: folders.into_iter().map(&stamp).collect(),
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
async fn write_page(out: &mut Sender<Message>, write: PageJob) -> PageEnd {
    let PageJob {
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
    let result = refused.map_or(Ok(()), Err);
    land_and_run_queued(app, queued, |app| page_landed(app, landed, result))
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

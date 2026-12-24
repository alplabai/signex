//! Reading and writing `.snxblk` files, always off the update thread: an
//! open reads in a task and the tab opens when the read lands; a save
//! writes a copy of the diagram in a task and marks it clean only with the
//! diagram it wrote. A diagram never saved refuses to replace a file that
//! is already at its path.
//!
//! A save goes through the document save tracker (`DocumentSaves`), as a
//! sheet's does: writes to one file are ordered, quit waits for a running
//! one, and a file changed on disk since it was read or saved is not
//! overwritten (the disk baseline, `docs/architecture/external-change.md`).
//! The write itself goes through the document store, for the subject that
//! asked (`handlers/document_files/file_store_save.rs`).

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;
use signex_i18n::{I18n, Translatable, ids, t};
use signex_types::block_diagram::{
    BlockDiagram, ReadBlockDiagram, encode_block_diagram, parse_block_diagram,
};

use super::refusal::Refusal;
use super::state::BlockDiagramEditor;
use super::{BlockDiagramMsg, file_name};
use crate::app::handlers::dock::project_navigation::add_io::on_blocking_pool;
use crate::app::handlers::document_files::{FileContent, FileSave, FileWrite, SaveExpect};
use crate::app::path_ops::PathOpId;
use crate::app::state::{DocumentState, ErrorNotice};
use crate::app::{Message, Signex};
use crate::persist::{ContentHash, DiskDrift, SaveOutcome};

/// Why a read or a write failed.
#[derive(Debug, Clone, PartialEq)]
pub enum FileFailure {
    /// A new diagram's path already holds a file.
    Exists,
    /// The file changed on disk since it was read or last saved; nothing
    /// was written.
    Changed,
    /// A newer save of the same file landed first; this one was skipped.
    Superseded,
    /// The file system or the format said no, in its own words.
    Failed(String),
}

/// A diagram file as read: the diagram, and the fingerprint of its bytes
/// for the save tracker's disk baseline.
#[derive(Debug, Clone, PartialEq)]
pub struct DiagramFile {
    pub(crate) read: ReadBlockDiagram,
    pub(crate) hash: ContentHash,
}

/// Read the diagram at `path`. Blocking: run it on the blocking pool.
pub(crate) fn read_diagram_file(path: &Path) -> Result<Box<DiagramFile>, FileFailure> {
    let text = std::fs::read_to_string(path).map_err(|e| FileFailure::Failed(e.to_string()))?;
    let read = parse_block_diagram(&text).map_err(|e| FileFailure::Failed(e.to_string()))?;
    Ok(Box::new(DiagramFile {
        read,
        hash: ContentHash::of(text.as_bytes()),
    }))
}

impl Signex {
    /// Open the diagram at `path`: focus its tab when it is open, else read
    /// it in a task.
    pub(crate) fn open_block_diagram_file(&mut self, path: PathBuf) -> Task<Message> {
        open_block_diagram_file(self, path)
    }

    /// Hold the diagram read from `path` unless one is held there already
    /// (a New of the same name, an earlier read), whose edits are kept. A
    /// diagram taken from the file starts the file's disk baseline. A copied
    /// file that repeats an open diagram's id is given a new one at once
    /// (#3053); the diagram that was open first keeps it.
    pub(super) fn hold_read_diagram(&mut self, path: &Path, file: DiagramFile) {
        hold_read_diagram(self, path, file)
    }

    /// A read landed: open the tab, or say why the file did not open.
    pub(super) fn block_diagram_read(
        &mut self,
        path: PathBuf,
        result: Result<Box<DiagramFile>, FileFailure>,
    ) -> Task<Message> {
        block_diagram_read(self, path, result)
    }

    /// Start writing the diagram at `path` through the save tracker.
    /// Refused while it is read-only, already being written, or in a
    /// repository whose branch switch is still running.
    pub(crate) fn begin_block_diagram_save(
        &mut self,
        path: &Path,
    ) -> Result<Task<Message>, Refusal> {
        let asked_by = self.command_subject();
        self.begin_block_diagram_save_asked(path, asked_by, None)
    }

    /// [`Self::begin_block_diagram_save`] for `asked_by`. `queued_before`:
    /// the save waited for another write, and only a path operation asked
    /// before it holds it.
    pub(crate) fn begin_block_diagram_save_asked(
        &mut self,
        path: &Path,
        asked_by: Subject,
        queued_before: Option<PathOpId>,
    ) -> Result<Task<Message>, Refusal> {
        begin_block_diagram_save_asked(self, path, asked_by, queued_before)
    }

    /// A save landed: the diagram it wrote is the file's now; a failure
    /// keeps the edits and says why.
    pub(super) fn block_diagram_saved(
        &mut self,
        path: PathBuf,
        written: BlockDiagram,
        hash: ContentHash,
        result: Result<(), FileFailure>,
    ) -> Task<Message> {
        block_diagram_saved(self, path, written, hash, result)
    }

    fn say_save_failed(&mut self, path: &Path, failure: FileFailure) {
        say_save_failed(self, path, failure)
    }
}

fn begin_block_diagram_save_asked(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
    queued_before: Option<PathOpId>,
) -> Result<Task<Message>, Refusal> {
    app.refuse_save_while_files_move(path, queued_before)
        .map_err(|why| Refusal::Unwritable {
            file: file_name(path),
            reason: why.to_string(),
        })?;
    let editor = savable_editor(&app.document_state, path)?;
    let is_new = editor.is_new();
    let (written, bytes) = encoded_diagram(editor, path)?;
    let hash = ContentHash::of(&bytes);
    let saved = {
        let path = path.to_path_buf();
        move |result: Result<(), FileFailure>| {
            Message::BlockDiagram(BlockDiagramMsg::Saved {
                path,
                written: Box::new(written),
                hash,
                result,
            })
        }
    };
    // A shell without ports; every app that opens projects installs them.
    if app.effect_ports.is_none() {
        let write = save_to_sink(app, path, bytes, is_new);
        return Ok(Task::perform(on_blocking_pool(write), move |ran| {
            saved(ran.unwrap_or_else(|died| Err(FileFailure::Failed(died))))
        }));
    }
    let write = FileWrite {
        path: path.to_path_buf(),
        asked_by,
        content: FileContent::Bytes {
            bytes,
            expect: SaveExpect::Recorded,
        },
        done: Box::new(move |end| saved(outcome(end.result, is_new))),
    };
    match app.begin_file_save(write).map_err(Refusal::of_save)? {
        FileSave::Held(task) => Ok(task),
        FileSave::Begun(task) => {
            app.document_state.note_diagram_saving(path);
            Ok(task)
        }
    }
}

/// The open diagram at `path`, when nothing keeps it from being saved.
fn savable_editor<'a>(
    docs: &'a DocumentState,
    path: &Path,
) -> Result<&'a BlockDiagramEditor, Refusal> {
    let file = file_name(path);
    let Some(editor) = docs.block_diagrams.editors.get(path) else {
        return Err(Refusal::NotOpen { file });
    };
    if editor.is_read_only() {
        let token = editor.token.clone();
        return Err(Refusal::ReadOnly { file, token });
    }
    if docs.block_diagrams.saving.contains(path) {
        return Err(Refusal::Saving { file });
    }
    // The restore's rewrite and re-read would race this write, as on a
    // sheet (`refuse_save_while_restoring`).
    if docs.pending_restores.contains(path) {
        return Err(Refusal::Restoring { file });
    }
    Ok(editor)
}

/// The diagram a save writes, and its file's bytes.
fn encoded_diagram(
    editor: &BlockDiagramEditor,
    path: &Path,
) -> Result<(BlockDiagram, Vec<u8>), Refusal> {
    let written = editor.diagram.clone();
    let text = encode_block_diagram(&written).map_err(|e| Refusal::Unwritable {
        file: file_name(path),
        reason: e.to_string(),
    })?;
    Ok((written, text.into_bytes()))
}

/// Begin a save with no document store installed: its blocking half.
fn save_to_sink(
    app: &mut Signex,
    path: &Path,
    bytes: Vec<u8>,
    is_new: bool,
) -> impl FnOnce() -> Result<Result<(), FileFailure>, String> + Send + use<> {
    let docs = &mut app.document_state;
    // A diagram read from its file is compared with what the file held
    // then; a new one has no baseline and refuses any file there.
    let expected = (!is_new)
        .then(|| docs.document_saves.baseline(path))
        .flatten();
    let job = docs
        .document_saves
        .begin(path.to_path_buf(), bytes)
        .expecting(expected);
    docs.note_diagram_saving(path);
    move || {
        // A new diagram lands only where nothing is, in one step (#3750): a
        // file or link there is never replaced.
        if is_new {
            return Ok(match job.run_as_new_file() {
                Ok(Some(done)) => outcome(Ok(done), true),
                Ok(None) => Err(FileFailure::Exists),
                Err(why) => Err(FileFailure::Failed(why)),
            });
        }
        Ok(outcome(job.run(), false))
    }
}

fn open_block_diagram_file(app: &mut Signex, path: PathBuf) -> Task<Message> {
    if app
        .document_state
        .block_diagrams
        .editors
        .contains_key(&path)
    {
        // Focusing the tab checks it against the sheets (#3179).
        app.show_block_diagram_tab(&path);
        return app.check_block_diagram_sync(&path);
    }
    if !app
        .document_state
        .block_diagrams
        .opening
        .insert(path.clone())
    {
        return Task::none();
    }
    let read_path = path.clone();
    Task::perform(
        on_blocking_pool(move || Ok(read_diagram_file(&read_path))),
        move |result| {
            Message::BlockDiagram(BlockDiagramMsg::Read {
                path: path.clone(),
                result: result.unwrap_or_else(|died| Err(FileFailure::Failed(died))),
            })
        },
    )
}

fn hold_read_diagram(app: &mut Signex, path: &Path, file: DiagramFile) {
    let editors = &mut app.document_state.block_diagrams.editors;
    if editors.contains_key(path) {
        return;
    }
    editors.insert(path.to_path_buf(), BlockDiagramEditor::opened(file.read));
    // Seen now, tab or not: a copy opened later yields to it.
    app.document_state.note_block_diagram_seen(path);
    super::view_of(&mut app.document_view.block_diagrams, path);
    app.document_state
        .document_saves
        .set_baseline_from_read(path.to_path_buf(), file.hash);
    app.reconcile_document_ids();
}

fn block_diagram_read(
    app: &mut Signex,
    path: PathBuf,
    result: Result<Box<DiagramFile>, FileFailure>,
) -> Task<Message> {
    app.document_state.block_diagrams.opening.remove(&path);
    match result {
        Ok(file) => {
            app.hold_read_diagram(&path, *file);
            app.show_block_diagram_tab(&path);
            // An opened diagram is checked against its sheets (#3179).
            return app.check_block_diagram_sync(&path);
        }
        Err(failure) => {
            let reason = failure_text(&failure, &app.ui_state.i18n);
            let line = t!(
                app.ui_state.i18n,
                ids::BLOCK_DIAGRAM_LOG_OPEN_FAILED,
                "path" => path.display().to_string(),
                "reason" => reason.as_str()
            );
            // Whole: the reason follows the full path (#3491).
            crate::diagnostics::log_worded_warning(line.into_string());
            let detail =
                Translatable::new(ids::BLOCK_DIAGRAM_OPEN_FAILED).arg("file", file_name(&path));
            app.document_view.error_notice = Some(ErrorNotice::open(detail).with_system(reason));
        }
    }
    Task::none()
}

fn block_diagram_saved(
    app: &mut Signex,
    path: PathBuf,
    written: BlockDiagram,
    hash: ContentHash,
    result: Result<(), FileFailure>,
) -> Task<Message> {
    let docs = &mut app.document_state;
    docs.block_diagrams.saving.remove(&path);
    docs.document_saves.finish(&path);
    match result {
        Ok(()) => {
            if let Some(editor) = docs.block_diagrams.editors.get_mut(&path) {
                editor.saved = Some(written);
            }
            docs.document_saves.set_baseline(path.clone(), hash);
            docs.document_saves.clear_failure(&path);
            docs.sync_block_diagram_dirty_flag(&path);
            let line = t!(
                app.ui_state.i18n,
                ids::BLOCK_DIAGRAM_LOG_SAVED,
                "path" => path.display().to_string()
            );
            crate::diagnostics::log_worded_info(line.into_string());
        }
        Err(FileFailure::Superseded) => {
            crate::diagnostics::log_info(format!(
                "Save of {} skipped: a newer save of the file was written",
                path.display()
            ));
        }
        Err(failure) => app.say_save_failed(&path, failure),
    }
    app.refresh_panel_ctx();
    Task::none()
}

fn say_save_failed(app: &mut Signex, path: &Path, failure: FileFailure) {
    let reason = failure_text(&failure, &app.ui_state.i18n);
    let line = t!(
        app.ui_state.i18n,
        ids::BLOCK_DIAGRAM_LOG_SAVE_FAILED,
        "path" => path.display().to_string(),
        "reason" => reason.as_str()
    );
    // Whole: the reason follows the full path (#3491).
    crate::diagnostics::log_worded_warning(line.into_string());
    app.document_state
        .document_saves
        .record_failure(path.to_path_buf(), reason);
    let id = match failure {
        FileFailure::Exists => ids::BLOCK_DIAGRAM_SAVE_EXISTS,
        FileFailure::Changed => ids::BLOCK_DIAGRAM_SAVE_CHANGED,
        FileFailure::Superseded | FileFailure::Failed(_) => ids::BLOCK_DIAGRAM_SAVE_FAILED,
    };
    let detail = Translatable::new(id).arg("file", file_name(path));
    let mut notice = ErrorNotice::save(detail);
    if let FileFailure::Failed(text) = &failure {
        notice = notice.with_system(text.clone());
    }
    app.document_view.error_notice = Some(notice);
}

/// What a write came to, as a save result. A new diagram expected no file:
/// one found there is not its own changed on disk.
fn outcome(done: Result<SaveOutcome, String>, is_new: bool) -> Result<(), FileFailure> {
    match done.map_err(FileFailure::Failed)? {
        SaveOutcome::Written => Ok(()),
        SaveOutcome::Superseded => Err(FileFailure::Superseded),
        SaveOutcome::DiskChanged(DiskDrift::Changed) if is_new => Err(FileFailure::Exists),
        SaveOutcome::DiskChanged(drift) if is_new => {
            Err(FileFailure::Failed(format!("it {}", drift.describe())))
        }
        SaveOutcome::DiskChanged(_) => Err(FileFailure::Changed),
    }
}

/// Why a diagram file was not read or written: from the catalog, or the
/// file system's or the format's own words for `Failed`. The one wording
/// of the save, open and on-demand read paths.
pub(super) fn failure_text(failure: &FileFailure, i18n: &I18n) -> String {
    let id = match failure {
        FileFailure::Exists => ids::BLOCK_DIAGRAM_FAILURE_EXISTS,
        FileFailure::Changed => ids::BLOCK_DIAGRAM_FAILURE_CHANGED,
        FileFailure::Superseded => ids::BLOCK_DIAGRAM_FAILURE_SUPERSEDED,
        FileFailure::Failed(text) => return text.clone(),
    };
    t!(i18n, id).into_string()
}

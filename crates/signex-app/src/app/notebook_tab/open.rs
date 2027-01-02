//! Open, focus and close a project's notebook tab. One tab per project; its
//! path is the notebook file, `<project>/notebook/design.snxnbk`. The file
//! and the chapters it includes are read off the UI thread; with no file
//! the tab shows the empty state, and nothing is written until Save.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_notebook::{
    DEFAULT_NOTEBOOK_FILE, LoadProblem, NotebookDocument, NotebookFileError, NotebookSources,
};

use super::{Load, NotebookMsg};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex, TabInfo, TabKind};

/// The notebook file's path inside the notebook folder.
pub(super) const MAIN_FILE: &str = DEFAULT_NOTEBOOK_FILE;

/// What the read of a notebook found.
#[derive(Debug)]
pub struct NotebookRead {
    /// The notebook file's text; `None` when there is no file yet.
    pub text: Option<String>,
    /// The notebook file and every chapter it includes.
    pub sources: NotebookSources,
    /// The chapters that could not be read.
    pub problems: Vec<LoadProblem>,
}

#[cfg(test)]
thread_local! {
    /// Test probe: how many read notebook texts this thread opened.
    pub(super) static TEXTS_OPENED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Open the read `text` into `doc`: where the app parses a notebook file.
pub(super) fn open_notebook_text(
    doc: &mut NotebookDocument,
    text: &str,
) -> Result<(), NotebookFileError> {
    #[cfg(test)]
    TEXTS_OPENED.with(|opened| opened.set(opened.get() + 1));
    doc.open_text(text)
}

/// Blocking: read the notebook in `folder` (the project's `notebook/`) and
/// its chapters. Run from `spawn_blocking`. With `confine` (the project
/// folder, for a headless or agent run) each file read must be a regular
/// file inside it, reached through no link out of it (#3080).
pub(super) fn read_notebook(folder: &Path, confine: Option<&Path>) -> Result<NotebookRead, String> {
    use crate::app::notebook_project::read_notebook_file;
    let main = folder.join(MAIN_FILE);
    match read_notebook_file(confine, &main) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(NotebookRead {
            text: None,
            sources: NotebookSources::new(MAIN_FILE, Vec::new()),
            problems: Vec::new(),
        }),
        Err(error) => Err(format!("{}: {error}", main.display())),
        Ok(_) => {
            let (sources, problems) = NotebookSources::load(MAIN_FILE, |path| {
                read_notebook_file(confine, &folder.join(path))
            });
            let bytes = sources.get(MAIN_FILE).unwrap_or_default().to_vec();
            // A file that is not UTF-8 is not edited: a save would change
            // bytes the person never touched.
            let text = String::from_utf8(bytes)
                .map_err(|_| format!("{} is not UTF-8 text", main.display()))?;
            Ok(NotebookRead {
                text: Some(text),
                sources,
                problems,
            })
        }
    }
}

impl Signex {
    /// The notebook file of project `id`.
    pub(crate) fn notebook_path_of(&self, id: ProjectId) -> Option<PathBuf> {
        notebook_path_of(self, id)
    }

    /// The index of `id`'s notebook tab, if it is open.
    pub(crate) fn notebook_tab_index(&self, id: ProjectId) -> Option<usize> {
        notebook_tab_index(self, id)
    }

    /// Focus `id`'s notebook tab, or open it at the end of the strip; read
    /// the file when the tab holds no text yet.
    pub(crate) fn open_notebook_tab(&mut self, id: ProjectId) -> Task<Message> {
        open_notebook_tab(self, id)
    }

    /// The file of a held notebook changed on disk (a branch switch, a
    /// write from outside): a clean one is read again, so Save never writes
    /// the old text over the new file (#3019). `None` when `path` is no
    /// held notebook, or it has unsaved text or a save running.
    pub(crate) fn reread_clean_notebook(&mut self, path: &Path) -> Option<Task<Message>> {
        reread_clean_notebook(self, path)
    }

    /// Read `id`'s notebook at `path` afresh, the document marked as
    /// reading and the tab's text dropped until it lands.
    fn start_notebook_read(&mut self, id: ProjectId, path: PathBuf) -> Task<Message> {
        start_notebook_read(self, id, path)
    }

    /// `id`'s notebook at `path` is being read: a fresh document marked as
    /// reading, the tab's text dropped until the read lands. Text it held is
    /// dropped now and replaced by the file's when the read lands (a reload,
    /// or a read again after another program or a branch switch wrote the
    /// file): two changes (ADR-0008 D7); a first read is an open, and moves
    /// nothing.
    pub(super) fn mark_notebook_reading(&mut self, id: ProjectId, path: PathBuf) {
        mark_notebook_reading(self, id, path)
    }

    /// The read of `id`'s notebook landed. An Import .typ… asked for during
    /// the read is answered now, as if asked after it: the picker on an
    /// empty state, otherwise the Messages line saying why it did not run.
    pub(super) fn notebook_read(
        &mut self,
        id: ProjectId,
        result: Result<Arc<NotebookRead>, String>,
    ) -> Task<Message> {
        notebook_read(self, id, result)
    }

    /// Apply the landed read of `id`'s notebook to its document and tab.
    pub(super) fn land_notebook_read(
        &mut self,
        id: ProjectId,
        result: Result<Arc<NotebookRead>, String>,
    ) -> Task<Message> {
        land_notebook_read(self, id, result)
    }

    /// [`Self::land_notebook_read`] of a read whose text the caller already
    /// opened into `opened` (a document of the same path), so it is not
    /// parsed again.
    pub(super) fn land_opened_notebook_read(
        &mut self,
        id: ProjectId,
        read: Arc<NotebookRead>,
        opened: NotebookDocument,
    ) -> Task<Message> {
        land_opened_notebook_read(self, id, read, opened)
    }

    fn land_read(
        &mut self,
        id: ProjectId,
        result: Result<Arc<NotebookRead>, String>,
        opened: Option<NotebookDocument>,
    ) -> Task<Message> {
        land_read(self, id, result, opened)
    }

    /// A recovery copy replaced the text of `id`'s notebook: show it. Its
    /// cells start as in a notebook just opened: a run going on is stopped,
    /// none is started, and a waiting question and the answers given this
    /// session go with the text they were about (#2326). The kept answers
    /// are neither changed nor read here; the next run asks them.
    pub(in crate::app) fn show_restored_notebook(&mut self, id: ProjectId) -> Task<Message> {
        show_restored_notebook(self, id)
    }

    /// Read `id`'s notebook files and design for its references, badges and
    /// `@` picker, unless that read is already the one held.
    fn read_notebook_references_of(&mut self, id: ProjectId) -> Task<Message> {
        read_notebook_references_of(self, id)
    }

    /// Close the notebook tab at `idx`. Its state stays with the project,
    /// so unsaved text is still there when the tab opens again, and still
    /// counts as unsaved for Save All and the close and quit prompts.
    pub(crate) fn close_notebook_tab(&mut self, idx: usize, keep_session: bool) -> Task<Message> {
        close_notebook_tab(self, idx, keep_session)
    }

    /// The project closed: its notebook and its held design report go with
    /// it.
    pub(crate) fn forget_notebook(&mut self, id: ProjectId) {
        forget_notebook(self, id)
    }

    /// The project whose notebook file is `path`, if its notebook is held:
    /// the path it was opened at, or where its project puts it now.
    pub(crate) fn notebook_at_path(&self, path: &Path) -> Option<ProjectId> {
        notebook_at_path(self, path)
    }

    /// Follow a project folder that moved: the notebook's state, its dirty
    /// mark and its tab take the path the project puts it at now, so a save
    /// never writes into the old folder. Returns that path.
    pub(super) fn sync_notebook_path(&mut self, id: ProjectId) -> Option<PathBuf> {
        sync_notebook_path(self, id)
    }
}

fn notebook_path_of(app: &Signex, id: ProjectId) -> Option<PathBuf> {
    app.document_state.notebook_path_of(id)
}

fn notebook_tab_index(app: &Signex, id: ProjectId) -> Option<usize> {
    app.document_state
        .tabs
        .iter()
        .position(|tab| matches!(tab.kind, TabKind::Notebook(held) if held == id))
}

fn open_notebook_tab(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(path) = app.notebook_path_of(id) else {
        return Task::none();
    };
    let existing = app.notebook_tab_index(id);
    let idx = match existing {
        Some(idx) => idx,
        None => {
            let kind = TabKind::Notebook(id);
            // A page tab: "<project> — Design Notebook".
            let title = app.page_tab_title(&kind).unwrap_or_default();
            app.document_state.tabs.push(TabInfo {
                title,
                path: path.clone(),
                project_id: Some(id),
                kind,
            });
            app.document_state.tabs.len() - 1
        }
    };
    if existing.is_none() || idx != app.document_state.active_tab {
        app.park_active_schematic_session();
        app.document_state.active_tab = idx;
        app.sync_active_tab();
    }
    if existing.is_none() {
        app.document_state.notebook_tab_opened(id, &path);
    }
    // The references, badges and design index the tab shows come from
    // the project's notebook read (mockup rows 196 and 197).
    let scan = app.read_notebook_references_of(id);
    let needs_read = app
        .document_state
        .notebooks
        .get(&id)
        .is_none_or(|doc| doc.body.is_none() && doc.load != Load::Reading);
    if !needs_read {
        return scan;
    }
    let read = app.start_notebook_read(id, path);
    Task::batch([read, scan])
}

fn reread_clean_notebook(app: &mut Signex, path: &Path) -> Option<Task<Message>> {
    let (id, at) = app.document_state.notebook_to_read_again(path)?;
    Some(app.start_notebook_read(id, at))
}

fn start_notebook_read(app: &mut Signex, id: ProjectId, path: PathBuf) -> Task<Message> {
    app.mark_notebook_reading(id, path.clone());
    let folder = path.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    Task::perform(
        async move {
            // The tab's read is a person's: it opens the notebook they asked for.
            crate::io_ports::worker::run_job(move || read_notebook(&folder, None))
                .await
                .map_err(|error| format!("the notebook read did not finish: {error}"))
                .and_then(|read| read)
        },
        move |result| {
            Message::from(NotebookMsg::Read {
                project_id: id,
                result: result.map(Arc::new),
            })
        },
    )
}

fn mark_notebook_reading(app: &mut Signex, id: ProjectId, path: PathBuf) {
    let held = (app.document_state.notebooks.get(&id)).and_then(|doc| doc.body.as_ref());
    let over_held = held.is_some();
    app.document_state.note_read_started(&path, over_held);
    app.document_state
        .notebooks
        .insert(id, NotebookDocument::reading(path));
    app.ui_state.notebook_tabs.entry(id).or_default().text = None;
}

fn notebook_read(
    app: &mut Signex,
    id: ProjectId,
    result: Result<Arc<NotebookRead>, String>,
) -> Task<Message> {
    let import = app
        .ui_state
        .notebook_tabs
        .get_mut(&id)
        .is_some_and(|tab| std::mem::take(&mut tab.import_pending));
    let landed = app.land_notebook_read(id, result);
    if !import {
        return landed;
    }
    Task::batch([landed, app.import_into_notebook(id)])
}

fn land_notebook_read(
    app: &mut Signex,
    id: ProjectId,
    result: Result<Arc<NotebookRead>, String>,
) -> Task<Message> {
    app.land_read(id, result, None)
}

fn land_opened_notebook_read(
    app: &mut Signex,
    id: ProjectId,
    read: Arc<NotebookRead>,
    opened: NotebookDocument,
) -> Task<Message> {
    app.land_read(id, Ok(read), Some(opened))
}

fn land_read(
    app: &mut Signex,
    id: ProjectId,
    result: Result<Arc<NotebookRead>, String>,
    opened: Option<NotebookDocument>,
) -> Task<Message> {
    let reading = (app.document_state.notebooks.get(&id)).filter(|doc| doc.load == Load::Reading);
    if let Some(path) = reading.map(|doc| doc.path.clone()) {
        app.document_state.note_read_landed(&path);
    }
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return Task::none();
    };
    // An edit or a template since the read started wins over it.
    if doc.load != Load::Reading {
        return Task::none();
    }
    let read = match result {
        Ok(read) => read,
        Err(why) => {
            crate::diagnostics::log_warning(format!("[notebook] {why}"));
            doc.load = Load::Failed(why);
            return Task::none();
        }
    };
    for problem in &read.problems {
        crate::diagnostics::log_warning(format!(
            "[notebook] {} line {}: {} could not be read",
            problem.file, problem.line, problem.path
        ));
    }
    let Some(text) = read.text.as_deref() else {
        doc.sources = read.sources.clone();
        doc.load = Load::Missing;
        app.document_state.owe_notebook_check(id);
        return Task::none();
    };
    let landed = match opened {
        Some(opened) => {
            *doc = opened;
            Ok(())
        }
        None => open_notebook_text(doc, text),
    };
    doc.sources = read.sources.clone();
    match landed {
        Ok(()) => {
            tab.show_body(doc);
            app.document_state.owe_notebook_check(id);
            let compile = app.request_notebook_compile(id);
            // A badge click or Open in notebook waiting for this read
            // lands now (#3090), not on line 1.
            Task::batch([compile, app.land_pending_block(id)])
        }
        Err(error) => {
            let why = format!("{}: {error}", doc.path.display());
            crate::diagnostics::log_warning(format!("[notebook] {why}"));
            doc.load = Load::Failed(why);
            Task::none()
        }
    }
}

fn show_restored_notebook(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some((doc, tab)) = app.notebook_parts_mut(id) else {
        return Task::none();
    };
    tab.cells.start_over();
    tab.show_body(doc);
    app.request_notebook_compile(id)
}

fn read_notebook_references_of(app: &mut Signex, id: ProjectId) -> Task<Message> {
    let Some(project) = app.document_state.project_by_id(id) else {
        return Task::none();
    };
    let target = (id, project.dir().to_path_buf());
    if app.ui_state.annotations.target.as_ref() == Some(&target)
        && app.ui_state.annotations.scan.is_some()
    {
        return Task::none();
    }
    app.start_annotations_scan(Some(target))
}

fn close_notebook_tab(app: &mut Signex, idx: usize, keep_session: bool) -> Task<Message> {
    if app.document_state.take_tab(idx).is_none() {
        return Task::none();
    }
    if keep_session {
        app.settle_document_tiling();
    } else {
        app.sync_active_tab();
    }
    app.refresh_panel_ctx();
    Task::none()
}

fn forget_notebook(app: &mut Signex, id: ProjectId) {
    app.document_state.forget_project_pages(id);
    app.ui_state.notebook_tabs.remove(&id);
    app.ui_state.notebook_generate.reports.remove(&id);
}

fn notebook_at_path(app: &Signex, path: &Path) -> Option<ProjectId> {
    app.document_state.notebook_at_path(path)
}

fn sync_notebook_path(app: &mut Signex, id: ProjectId) -> Option<PathBuf> {
    let now = app.document_state.follow_notebook_folder(id)?;
    if now.has_moved
        && let Some(idx) = app.notebook_tab_index(id)
    {
        app.document_state.tabs[idx].path = now.path.clone();
    }
    Some(now.path)
}

//! The notebook file against the disk (#3082). Each poll tick reads the
//! file of every open notebook off the UI thread: a clean notebook whose
//! file changed is read again; one with unsaved text raises the File
//! Changed on Disk card, once per change. The same card comes up when a
//! save is refused because the file changed. Its Overwrite writes the text
//! as typed without the check; its Reload from disk reads the file and
//! drops the unsaved text, only once that read succeeded and only if
//! nothing was typed meanwhile. Behaviour: `docs/DESIGN_NOTEBOOK_TAB.md`,
//! "Save".

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_notebook::NotebookDocument;

use super::{Load, NotebookMsg, NotebookRead};
use crate::app::state::{DiskCheck, ErrorNotice, ProjectId};
use crate::app::{Message, Signex};
use crate::persist::{ContentHash, DiskDrift};

/// The poll of one notebook's file, kept with its tab.
#[derive(Debug, Default)]
pub struct DiskWatch {
    /// A read of the file is running.
    polling: bool,
    /// The change of the file the card was raised for: a later tick that
    /// finds the file the same stays quiet.
    reported: Option<ContentHash>,
}

/// Blocking: the fingerprint of the file at `path` when it holds something
/// other than `expected`. A file that is gone, is no regular file or cannot
/// be read says nothing: a FIFO is never opened.
fn read_changed(path: &Path, expected: ContentHash) -> Option<ContentHash> {
    if !std::fs::metadata(path).is_ok_and(|meta| meta.is_file()) {
        return None;
    }
    let now = ContentHash::of(&std::fs::read(path).ok()?);
    (now != expected).then_some(now)
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

impl Signex {
    /// Poll tick: read the file of each open notebook not saving, not
    /// being read and not already polled. A running branch switch is not an
    /// outside change: it reads the notebooks again itself.
    pub(crate) fn start_notebook_disk_poll(&mut self) -> Task<Message> {
        start_notebook_disk_poll(self)
    }

    /// The poll's read of `id`'s file landed. A save, a read or a switch
    /// since it began owns the file's state, so the read is dropped then.
    pub(super) fn notebook_disk_polled(
        &mut self,
        id: ProjectId,
        expected: ContentHash,
        changed: Option<ContentHash>,
    ) -> Task<Message> {
        notebook_disk_polled(self, id, expected, changed)
    }

    /// Raise the File Changed on Disk card for the notebook at `path`,
    /// unless a card is up already: one card at a time.
    pub(super) fn raise_notebook_disk_conflict(&mut self, path: PathBuf, drift: DiskDrift) {
        raise_notebook_disk_conflict(self, path, drift)
    }

    /// The card's Overwrite for the notebook at `path`: write the text as
    /// typed over the version the card showed; a file changed again since
    /// asks again. `None` when `path` is no held notebook.
    pub(crate) fn overwrite_notebook_at(&mut self, path: &Path) -> Option<Task<Message>> {
        overwrite_notebook_at(self, path)
    }

    /// The card's Reload from disk for the notebook at `path`: read the
    /// file on a worker; the unsaved text goes only once the read lands.
    /// `None` when `path` is no held notebook.
    pub(crate) fn reload_notebook_at(&mut self, path: &Path) -> Option<Task<Message>> {
        reload_notebook_at(self, path)
    }

    /// The Reload from disk read landed. The unsaved text is replaced only
    /// when the file was read and opens as a notebook, and nothing was typed
    /// or saved since the reload began; otherwise the text stays, unsaved.
    pub(super) fn notebook_reloaded(
        &mut self,
        id: ProjectId,
        body: Option<&str>,
        result: Result<Arc<NotebookRead>, String>,
    ) -> Task<Message> {
        notebook_reloaded(self, id, body, result)
    }
}

fn start_notebook_disk_poll(app: &mut Signex) -> Task<Message> {
    if app.document_state.branch_switch.is_some() {
        return Task::none();
    }
    let mut reads = Vec::new();
    for (id, doc) in &app.document_state.notebooks {
        if doc.load != Load::Open || doc.saving {
            continue;
        }
        let Some(known) = doc.disk_text.as_deref() else {
            continue;
        };
        let Some(tab) = app.ui_state.notebook_tabs.get_mut(id) else {
            continue;
        };
        if tab.disk.polling {
            continue;
        }
        tab.disk.polling = true;
        let expected = ContentHash::of(known.as_bytes());
        let (id, path) = (*id, doc.path.clone());
        reads.push(Task::perform(
            async move {
                // ast-grep-ignore: no-raw-blocking-spawn (read_changed does file IO itself; census edit rule)
                tokio::task::spawn_blocking(move || read_changed(&path, expected))
                    .await
                    .unwrap_or(None)
            },
            move |changed| {
                Message::from(NotebookMsg::DiskPolled {
                    project_id: id,
                    expected,
                    changed,
                })
            },
        ));
    }
    Task::batch(reads)
}

fn notebook_disk_polled(
    app: &mut Signex,
    id: ProjectId,
    expected: ContentHash,
    changed: Option<ContentHash>,
) -> Task<Message> {
    let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) else {
        return Task::none();
    };
    tab.disk.polling = false;
    let Some(doc) = app.document_state.notebooks.get(&id) else {
        return Task::none();
    };
    let current = doc.load == Load::Open
        && !doc.saving
        && (doc.disk_text.as_deref()).is_some_and(|t| ContentHash::of(t.as_bytes()) == expected);
    if !current || app.document_state.branch_switch.is_some() {
        return Task::none();
    }
    let Some(found) = changed else {
        tab.disk.reported = None;
        return Task::none();
    };
    let path = doc.path.clone();
    let saves = &app.document_state.document_saves;
    if saves.lost_store_write(&path) == Some(found) {
        // This process's own save, its answer lost: the next save settles it.
        return Task::none();
    }
    if !doc.is_unsaved() {
        crate::diagnostics::log_info(format!(
            "[notebook] {} changed on disk; the notebook is read again",
            file_name(&path)
        ));
        return app.reread_clean_notebook(&path).unwrap_or_else(Task::none);
    }
    // A card already up keeps the slot; a later tick asks once it is free.
    if tab.disk.reported == Some(found) || app.document_view.error_notice.is_some() {
        return Task::none();
    }
    tab.disk.reported = Some(found);
    // What the card shows is what its Overwrite may replace.
    app.document_state.note_page_seen(&path, Some(found));
    crate::diagnostics::log_warning(format!(
        "[notebook] {} changed on disk; the unsaved notebook was not changed",
        file_name(&path)
    ));
    app.document_view.error_notice = Some(ErrorNotice::disk_changed(path, DiskDrift::Changed));
    Task::none()
}

fn raise_notebook_disk_conflict(app: &mut Signex, path: PathBuf, drift: DiskDrift) {
    if app.document_view.card_slot_free() {
        app.document_view.error_notice = Some(ErrorNotice::disk_changed(path, drift));
    }
}

fn overwrite_notebook_at(app: &mut Signex, path: &Path) -> Option<Task<Message>> {
    let id = app.notebook_at_path(path)?;
    crate::diagnostics::log_info(format!(
        "[notebook] Overwriting {} as the user chose",
        file_name(path)
    ));
    Some(app.start_notebook_save(id, DiskCheck::Overwrite))
}

fn reload_notebook_at(app: &mut Signex, path: &Path) -> Option<Task<Message>> {
    let id = app.notebook_at_path(path)?;
    let at = app.sync_notebook_path(id)?;
    let doc = app.document_state.notebooks.get(&id)?;
    if doc.saving {
        crate::diagnostics::log_warning(format!(
            "[notebook] {} is still saving; reload it once the write finishes",
            file_name(&at)
        ));
        return Some(Task::none());
    }
    let body = doc.body.clone();
    let folder = at.parent().map_or_else(PathBuf::new, Path::to_path_buf);
    Some(Task::perform(
        async move {
            // The person's own read of their notebook, as the tab's.
            crate::io_ports::worker::run_job(move || super::open::read_notebook(&folder, None))
                .await
                .map_err(|error| format!("the notebook read did not finish: {error}"))
                .and_then(|read| read)
        },
        move |result| {
            Message::from(NotebookMsg::Reloaded {
                project_id: id,
                body,
                result: result.map(Arc::new),
            })
        },
    ))
}

fn notebook_reloaded(
    app: &mut Signex,
    id: ProjectId,
    body: Option<&str>,
    result: Result<Arc<NotebookRead>, String>,
) -> Task<Message> {
    let Some(doc) = app.document_state.notebooks.get(&id) else {
        return Task::none();
    };
    let path = doc.path.clone();
    let name = file_name(&path);
    let kept = |why: String| {
        crate::diagnostics::log_warning(format!(
            "[notebook] {name} was not reloaded: {why}; the unsaved text is kept"
        ));
        Task::none()
    };
    if doc.saving || doc.body.as_deref() != body {
        return kept("it was edited or saved while the file was read".to_string());
    }
    let read = match result {
        Ok(read) => read,
        Err(why) => return kept(why),
    };
    let Some(text) = read.text.as_deref() else {
        return kept("the file is no longer on disk".to_string());
    };
    // The document the check opens is the one that lands: parsed once.
    let mut opened = NotebookDocument::reading(path.clone());
    if let Err(error) = super::open::open_notebook_text(&mut opened, text) {
        return kept(format!("the file does not open as a notebook ({error})"));
    }
    crate::diagnostics::log_info(format!(
        "[notebook] Reloaded {name} from disk as the user chose; the unsaved text was dropped"
    ));
    app.mark_notebook_reading(id, path.clone());
    if let Some(tab) = app.ui_state.notebook_tabs.get_mut(&id) {
        tab.disk.reported = None;
    }
    app.document_state.clear_document_dirty(&path);
    let landed = app.land_opened_notebook_read(id, read, opened);
    // The dropped text's recovery copy goes with it.
    Task::batch([landed, app.drop_copy_of_saved(&path)])
}

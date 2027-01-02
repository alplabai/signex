//! Save writes the notebook file through the document store
//! (`document_files/page_save.rs`), off the UI thread: from the tab and
//! Ctrl+S, and from Save All and the close and quit prompts, which run it
//! inside their settle like every other document's write. One save runs at a
//! time; another is refused while one runs. An unchanged header is written
//! back byte for byte; a file a newer Signex wrote is refused, so nothing it
//! holds is dropped; the first Save of a new notebook never replaces a file
//! written at its path meanwhile. A save refused because the file changed on
//! disk raises the File Changed on Disk card, whose Overwrite and Reload
//! from disk run in `disk` (#3082).
//!
//! Before the text is written the header stores the id of every reference
//! the project's last notebook read found, so a part renamed later, outside
//! Annotate, is still found under its new name (mockup row 196).

use std::path::Path;
use std::time::SystemTime;

use iced::Task;
use signex_commands::admission::Subject;
use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_notebook::NotebookDocument;

use crate::app::handlers::document_files::{PageRefused, begin_notebook_page};
use crate::app::state::{DiskCheck, NotebookNotSaved, NotebookSave, ProjectId};
use crate::app::{Message, Signex};
use crate::persist::DiskDrift;

/// The file text Save writes for `doc`: its file (or a new one) with the
/// body as typed. `None` when there is nothing to write.
pub(super) fn written_text(doc: &NotebookDocument) -> Option<Result<String, String>> {
    doc.written_text()
        .map(|written| written.map_err(|error| error.to_string()))
}

impl Signex {
    /// The reason the first Save of `id`'s new notebook refuses a file at
    /// `path`; `None` when the notebook was read from or saved to it.
    fn notebook_appeared_reason(&self, id: ProjectId, path: &Path) -> Option<String> {
        notebook_appeared_reason(self, id, path)
    }

    /// Start the write of `id`'s notebook for the person at the window. A
    /// refusal is logged; one of the store's route (a folder that is not
    /// bound, a rename running) raises the save card too.
    pub(super) fn start_notebook_save(&mut self, id: ProjectId, check: DiskCheck) -> Task<Message> {
        start_notebook_save(self, id, check)
    }

    /// Save `id`'s notebook from the tab: the write runs in a task.
    pub(super) fn save_notebook(&mut self, id: ProjectId) -> Task<Message> {
        save_notebook(self, id)
    }

    /// Save All and the close and quit prompts: start the write of the
    /// notebook at `path` for `asked_by`; the Save All settle reads the
    /// dirty mark it leaves.
    pub(crate) fn begin_notebook_save_at(
        &mut self,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        begin_notebook_save_at(self, path, asked_by)
    }

    /// A save landed. The text is clean when it is still what was written;
    /// an edit made while the write ran stays unsaved, and its path dirty.
    /// A write refused for a file that is not what was read (`drift`)
    /// raises the File Changed on Disk card (#3082). The recovery copy of
    /// text that is saved goes; a refused save keeps it (#2326).
    pub(super) fn notebook_saved(
        &mut self,
        id: ProjectId,
        written: &str,
        result: Result<(), String>,
        drift: Option<DiskDrift>,
    ) -> Task<Message> {
        notebook_saved(self, id, written, result, drift)
    }

    /// The document store answered the save of `id`'s notebook, or lost it:
    /// `text` is what it was handed.
    pub(crate) fn notebook_page_landed(
        &mut self,
        id: ProjectId,
        text: String,
        result: Result<(), PageRefused>,
    ) -> Task<Message> {
        notebook_page_landed(self, id, text, result)
    }

    /// Discard All: the notebook's unsaved text goes, and its tab with it.
    pub(crate) fn discard_notebook_at(&mut self, path: &Path) -> Task<Message> {
        discard_notebook_at(self, path)
    }
}

/// Begin the save of `id`'s notebook as it is now, for `asked_by`.
fn begin_save(
    app: &mut Signex,
    id: ProjectId,
    check: DiskCheck,
    asked_by: Subject,
) -> Result<Task<Message>, NotebookNotSaved> {
    let path = app.sync_notebook_path(id).ok_or_else(|| {
        NotebookNotSaved::NothingBegun("the project is no longer open".to_string())
    })?;
    let request = NotebookSave {
        project_id: id,
        path,
        check,
        asked_by,
    };
    begin_notebook_page(app, request)
}

/// Why a save does not replace a file that changed since it was read.
fn notebook_changed_reason(app: &Signex, path: &Path) -> String {
    Translatable::new(ids::NOTEBOOK_TAB_CMD_CHANGED_ON_DISK)
        .arg("path", path.display().to_string())
        .localized(&app.ui_state.i18n)
        .into_string()
}

fn notebook_appeared_reason(app: &Signex, id: ProjectId, path: &Path) -> Option<String> {
    let doc = app.document_state.notebooks.get(&id)?;
    doc.is_new().then(|| {
        Translatable::new(ids::NOTEBOOK_TAB_CMD_FILE_APPEARED)
            .arg("path", path.display().to_string())
            .localized(&app.ui_state.i18n)
            .into_string()
    })
}

fn start_notebook_save(app: &mut Signex, id: ProjectId, check: DiskCheck) -> Task<Message> {
    let asked_by = app.window_subject();
    match begin_save(app, id, check, asked_by) {
        Ok(task) => return task,
        Err(NotebookNotSaved::NothingBegun(why)) => {
            crate::diagnostics::log_warning(format!("[notebook] Save refused: {why}"));
        }
        Err(NotebookNotSaved::Refused(error)) => {
            app.report_save_failure("Failed to save the Design Notebook", &error);
        }
    }
    Task::none()
}

fn save_notebook(app: &mut Signex, id: ProjectId) -> Task<Message> {
    app.start_notebook_save(id, DiskCheck::Compare)
}

fn begin_notebook_save_at(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
) -> anyhow::Result<Task<Message>> {
    let id = app
        .notebook_at_path(path)
        .ok_or_else(|| anyhow::anyhow!("no notebook is open at {}", path.display()))?;
    begin_save(app, id, DiskCheck::Compare, asked_by).map_err(|refused| match refused {
        NotebookNotSaved::NothingBegun(why) => anyhow::anyhow!("{}: {why}", path.display()),
        NotebookNotSaved::Refused(error) => error,
    })
}

fn notebook_page_landed(
    app: &mut Signex,
    id: ProjectId,
    text: String,
    result: Result<(), PageRefused>,
) -> Task<Message> {
    let Err(refused) = result else {
        return app.notebook_saved(id, &text, Ok(()), None);
    };
    let Some(path) = (app.document_state.notebooks.get(&id)).map(|doc| doc.path.clone()) else {
        return Task::none();
    };
    let why = match refused.drift {
        Some(DiskDrift::Changed | DiskDrift::Missing) => app
            .notebook_appeared_reason(id, &path)
            .unwrap_or_else(|| notebook_changed_reason(app, &path)),
        _ => refused.why,
    };
    let landed = app.notebook_saved(id, &text, Err(why), refused.drift);
    if refused.is_lost {
        app.document_state.note_notebook_save_lost(id, text);
    }
    landed
}

fn notebook_saved(
    app: &mut Signex,
    id: ProjectId,
    written: &str,
    result: Result<(), String>,
    drift: Option<DiskDrift>,
) -> Task<Message> {
    let Some(doc) = app.document_state.notebooks.get_mut(&id) else {
        return Task::none();
    };
    doc.saving = false;
    if let Err(why) = result {
        crate::diagnostics::log_warning(format!("[notebook] Save failed: {why}"));
        doc.save_error = Some(why);
        let path = doc.path.clone();
        if let Some(drift) = drift {
            app.raise_notebook_disk_conflict(path, drift);
        }
        return Task::none();
    }
    let path = doc.path.clone();
    mark_written(doc, written);
    if doc.is_unsaved() {
        // Typed while it was written: still dirty, and no change now.
        app.document_state.hold_document_dirty(&path);
    } else {
        app.document_state.clear_saved_document_dirty(&path);
    }
    app.drop_copy_of_saved(&path)
}

fn discard_notebook_at(app: &mut Signex, path: &Path) -> Task<Message> {
    let Some(id) = app.document_state.discard_notebook(path) else {
        return Task::none();
    };
    app.ui_state.notebook_tabs.remove(&id);
    match app.notebook_tab_index(id) {
        Some(idx) => app.close_notebook_tab(idx, false),
        None => Task::none(),
    }
}

/// The file now holds `written`: keep it as the file read, so the next
/// save of an unchanged header writes it back byte for byte.
fn mark_written(doc: &mut NotebookDocument, written: &str) {
    if let Err(error) = doc.mark_written(written, SystemTime::now()) {
        crate::diagnostics::log_warning(format!(
            "[notebook] the saved file reads back with an error: {error}"
        ));
    }
}

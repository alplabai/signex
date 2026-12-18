//! Save writes the notebook file atomically (temp file, sync, rename), off
//! the UI thread: from the tab and Ctrl+S, and from Save All and the close
//! and quit prompts, which run it inside their settle like every other
//! document's write. One save runs at a time; a blocking save (the tests'
//! and the prompts' fallback) is refused while one runs. An unchanged
//! header is written back byte for byte; a file a newer Signex wrote is
//! refused, so nothing it holds is dropped; the first Save of a new
//! notebook never replaces a file written at its path meanwhile. A save
//! refused because the file changed on disk raises the File Changed on
//! Disk card, whose Overwrite and Reload from disk run in `disk` (#3082).
//!
//! Before the text is written the header stores the id of every reference
//! the project's last notebook read found, so a part renamed later, outside
//! Annotate, is still found under its new name (mockup row 196).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_notebook::{NotebookDocument, references, resolve_references};

use super::NotebookMsg;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// The file text Save writes for `doc`: its file (or a new one) with the
/// body as typed. `None` when there is nothing to write.
pub(super) fn written_text(doc: &NotebookDocument) -> Option<Result<String, String>> {
    doc.written_text()
        .map(|written| written.map_err(|error| error.to_string()))
}

/// Why a notebook write did not happen. `changed_on_disk`: the file changed
/// on disk or appeared since it was read, so the File Changed on Disk card
/// offers Overwrite and Reload from disk (#3082).
#[derive(Debug, Clone)]
pub(super) struct Refused {
    pub(super) why: String,
    pub(super) changed_on_disk: bool,
}

impl Refused {
    fn other(why: String) -> Self {
        Self {
            why,
            changed_on_disk: false,
        }
    }

    fn changed(why: String) -> Self {
        Self {
            why,
            changed_on_disk: true,
        }
    }
}

/// Blocking: write `text` to `path`, making the notebook folder first. A
/// new notebook's write refuses a file at `path` (`appeared`, the reason).
fn write_file(
    path: &Path,
    text: &str,
    appeared: Option<&str>,
    changed: Option<&(String, String)>,
) -> Result<(), Refused> {
    if let Some(why) = appeared
        && path.exists()
    {
        return Err(Refused::changed(why.to_string()));
    }
    // Something else wrote the file since it was read or saved (#3019).
    if let Some((was, why)) = changed
        && !still_as_read(path, was)?
    {
        return Err(Refused::changed(why.clone()));
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|error| Refused::other(format!("{}: {error}", folder.display())))?;
    }
    signex_types::atomic_io::atomic_write(path, text.as_bytes())
        .map_err(|error| Refused::other(format!("{}: {error}", path.display())))
}

/// Blocking: whether the file at `path` still holds `was`, byte for byte,
/// so text that is not UTF-8 is a change too. Only a missing file passes
/// unread (the save makes it again); a FIFO, a folder or a file that cannot
/// be read is refused, never written over (#3748). At most one byte more
/// than `was` is read.
fn still_as_read(path: &Path, was: &str) -> Result<bool, Refused> {
    use crate::app::state::untrusted_file::UntrustedRead;
    let limit = u64::try_from(was.len())
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let why = match crate::io_ports::read_capped(path, limit) {
        Ok(now) => return Ok(now == was.as_bytes()),
        Err(UntrustedRead::TooLarge { .. }) => return Ok(false),
        Err(UntrustedRead::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(true);
        }
        Err(UntrustedRead::NotARegularFile) => "it is not a regular file".to_string(),
        Err(UntrustedRead::Io(error)) => error.to_string(),
    };
    Err(Refused::other(format!(
        "{}: the file on disk could not be checked: {why}",
        path.display()
    )))
}

/// A write to start: the text, where it goes, and the reason a new
/// notebook's write gives when a file appeared at its path.
struct Write {
    path: PathBuf,
    text: String,
    appeared: Option<String>,
    /// The file's text as last read or saved, and the reason a write gives
    /// when the file is no longer so.
    changed: Option<(String, String)>,
}

/// Whether a write first checks the file is still as it was read: every
/// save does, but the Overwrite the person chose on the File Changed on
/// Disk card (#3082).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DiskCheck {
    Checked,
    Overwrite,
}

impl Signex {
    /// The write of `id`'s notebook as it is now, marked as running; why
    /// there is none.
    fn notebook_write(&mut self, id: ProjectId, check: DiskCheck) -> Result<Write, Refused> {
        notebook_write(self, id, check)
    }

    /// The reason the first Save of `id`'s new notebook refuses a file at
    /// `path`; `None` when the notebook was read from or saved to it.
    fn notebook_appeared_reason(&self, id: ProjectId, path: &Path) -> Option<String> {
        notebook_appeared_reason(self, id, path)
    }

    /// The header keeps the id of every reference the project's last
    /// notebook read resolved (mockup row 196): with no design read,
    /// nothing changes.
    fn store_reference_ids(&mut self, id: ProjectId) {
        store_reference_ids(self, id)
    }

    /// The task of `write`, landing as [`NotebookMsg::Saved`].
    fn notebook_write_task(id: ProjectId, write: Write) -> Task<Message> {
        let Write {
            path,
            text,
            appeared,
            changed,
        } = write;
        Task::perform(
            async move {
                let written = text.clone();
                let result = crate::io_ports::worker::run_job(move || {
                    write_file(&path, &text, appeared.as_deref(), changed.as_ref())
                })
                .await
                .map_err(|error| Refused::other(format!("the save did not finish: {error}")))
                .and_then(|done| done);
                (written, result)
            },
            move |(written, result)| {
                let changed_on_disk = result.as_ref().is_err_and(|r| r.changed_on_disk);
                Message::from(NotebookMsg::Saved {
                    project_id: id,
                    written,
                    result: result.map_err(|refused| refused.why),
                    changed_on_disk,
                })
            },
        )
    }

    /// Start the write of `id`'s notebook; a refusal is logged, and one for
    /// a file changed on disk raises the File Changed on Disk card.
    pub(super) fn start_notebook_save(&mut self, id: ProjectId, check: DiskCheck) -> Task<Message> {
        start_notebook_save(self, id, check)
    }

    /// Save `id`'s notebook from the tab: the write runs in a task.
    pub(super) fn save_notebook(&mut self, id: ProjectId) -> Task<Message> {
        save_notebook(self, id)
    }

    /// A refusal for a file changed on disk asks what to do (#3082).
    fn notebook_save_refused(&mut self, id: ProjectId, refused: &Refused) {
        notebook_save_refused(self, id, refused)
    }

    /// Save All and the close and quit prompts: start the write of the
    /// notebook at `path` in a task that lands as [`NotebookMsg::Saved`]; the
    /// Save All settle reads the dirty mark it leaves.
    pub(crate) fn begin_notebook_save_at(&mut self, path: &Path) -> anyhow::Result<Task<Message>> {
        begin_notebook_save_at(self, path)
    }

    /// A save landed. The text is clean when it is still what was written;
    /// an edit made while the write ran stays unsaved, and its path dirty.
    /// A write refused for a file changed on disk raises the File Changed
    /// on Disk card (#3082).
    pub(super) fn notebook_saved(
        &mut self,
        id: ProjectId,
        written: &str,
        result: Result<(), String>,
        changed_on_disk: bool,
    ) {
        notebook_saved(self, id, written, result, changed_on_disk)
    }

    /// Why the last save of the notebook at `path` failed, while it has not
    /// saved since: Save All names it (#3082).
    pub(crate) fn notebook_save_error_at(&self, path: &Path) -> Option<String> {
        notebook_save_error_at(self, path)
    }

    /// Write `path`'s notebook now, on this thread. Refused while a save of
    /// it runs, so two writes never race. For the blocking save
    /// (`try_save_dirty_path`, tests only).
    #[cfg(test)]
    pub(crate) fn save_notebook_blocking(&mut self, path: &Path) -> anyhow::Result<()> {
        let id = self
            .notebook_at_path(path)
            .ok_or_else(|| anyhow::anyhow!("no notebook is open at {}", path.display()))?;
        let write = match self.notebook_write(id, DiskCheck::Checked) {
            Ok(write) => write,
            Err(refused) => {
                self.notebook_save_refused(id, &refused);
                return Err(anyhow::anyhow!("{}: {}", path.display(), refused.why));
            }
        };
        let result = write_file(
            &write.path,
            &write.text,
            write.appeared.as_deref(),
            write.changed.as_ref(),
        );
        let changed_on_disk = result.as_ref().is_err_and(|r| r.changed_on_disk);
        let result = result.map_err(|refused| refused.why);
        self.notebook_saved(id, &write.text, result.clone(), changed_on_disk);
        result.map_err(anyhow::Error::msg)
    }

    /// Discard All: the notebook's unsaved text goes, and its tab with it.
    pub(crate) fn discard_notebook_at(&mut self, path: &Path) -> Task<Message> {
        discard_notebook_at(self, path)
    }
}

fn notebook_write(app: &mut Signex, id: ProjectId, check: DiskCheck) -> Result<Write, Refused> {
    let path = app
        .sync_notebook_path(id)
        .ok_or_else(|| Refused::other("the project is no longer open".to_string()))?;
    app.refuse_during_branch_switch(&path)
        .map_err(|why| Refused::other(why.to_string()))?;
    app.store_reference_ids(id);
    let appeared = app
        .notebook_appeared_reason(id, &path)
        .filter(|_| check == DiskCheck::Checked);
    let changed_why = Translatable::new(ids::NOTEBOOK_TAB_CMD_CHANGED_ON_DISK)
        .arg("path", path.display().to_string())
        .localized(&app.ui_state.i18n)
        .into_string();
    let doc = app
        .document_state
        .notebooks
        .get_mut(&id)
        .ok_or_else(|| Refused::other("the notebook is no longer open".to_string()))?;
    if doc.saving {
        return Err(Refused::other(
            "a save of the notebook is already running".to_string(),
        ));
    }
    let text = match written_text(doc) {
        Some(Ok(text)) => text,
        Some(Err(why)) => {
            doc.save_error = Some(why.clone());
            return Err(Refused::other(why));
        }
        None => {
            return Err(Refused::other(format!(
                "{} has no text to save",
                path.display()
            )));
        }
    };
    if let Some(why) = appeared.as_ref().filter(|_| path.exists()) {
        doc.save_error = Some(why.clone());
        return Err(Refused::changed(why.clone()));
    }
    // Checked on the write's worker, where the file is read.
    let changed = (check == DiskCheck::Checked)
        .then(|| doc.disk_text.clone().map(|was| (was, changed_why)))
        .flatten();
    doc.saving = true;
    doc.save_error = None;
    Ok(Write {
        path,
        text,
        appeared,
        changed,
    })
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

fn store_reference_ids(app: &mut Signex, id: ProjectId) {
    let design = app.notebook_design(id);
    if design.parts().is_empty() && design.nets().is_empty() {
        return;
    }
    let Some(doc) = app.document_state.notebooks.get_mut(&id) else {
        return;
    };
    let Some(body) = doc.body.clone() else {
        return;
    };
    let Some(file) = doc.file.as_mut() else {
        return;
    };
    let found = references(&body);
    let report = resolve_references(&found, &file.header, &design);
    let _changed = report.store_ids(&mut file.header);
}

fn start_notebook_save(app: &mut Signex, id: ProjectId, check: DiskCheck) -> Task<Message> {
    match app.notebook_write(id, check) {
        Ok(write) => Signex::notebook_write_task(id, write),
        Err(refused) => {
            crate::diagnostics::log_warning(format!("[notebook] Save refused: {}", refused.why));
            app.notebook_save_refused(id, &refused);
            Task::none()
        }
    }
}

fn save_notebook(app: &mut Signex, id: ProjectId) -> Task<Message> {
    app.start_notebook_save(id, DiskCheck::Checked)
}

fn notebook_save_refused(app: &mut Signex, id: ProjectId, refused: &Refused) {
    if !refused.changed_on_disk {
        return;
    }
    if let Some(path) = app
        .document_state
        .notebooks
        .get(&id)
        .map(|d| d.path.clone())
    {
        app.raise_notebook_disk_conflict(path);
    }
}

fn begin_notebook_save_at(app: &mut Signex, path: &Path) -> anyhow::Result<Task<Message>> {
    let id = app
        .notebook_at_path(path)
        .ok_or_else(|| anyhow::anyhow!("no notebook is open at {}", path.display()))?;
    match app.notebook_write(id, DiskCheck::Checked) {
        Ok(write) => Ok(Signex::notebook_write_task(id, write)),
        Err(refused) => {
            app.notebook_save_refused(id, &refused);
            Err(anyhow::anyhow!("{}: {}", path.display(), refused.why))
        }
    }
}

fn notebook_saved(
    app: &mut Signex,
    id: ProjectId,
    written: &str,
    result: Result<(), String>,
    changed_on_disk: bool,
) {
    let Some(doc) = app.document_state.notebooks.get_mut(&id) else {
        return;
    };
    doc.saving = false;
    if let Err(why) = result {
        crate::diagnostics::log_warning(format!("[notebook] Save failed: {why}"));
        doc.save_error = Some(why);
        let path = doc.path.clone();
        if changed_on_disk {
            app.raise_notebook_disk_conflict(path);
        }
        return;
    }
    let path = doc.path.clone();
    mark_written(doc, written);
    if doc.is_unsaved() {
        // Typed while it was written: still dirty, and no change now.
        app.document_state.hold_document_dirty(&path);
    } else {
        app.document_state.clear_saved_document_dirty(&path);
    }
}

fn notebook_save_error_at(app: &Signex, path: &Path) -> Option<String> {
    let id = app.notebook_at_path(path)?;
    app.document_state.notebooks.get(&id)?.save_error.clone()
}

fn discard_notebook_at(app: &mut Signex, path: &Path) -> Task<Message> {
    let Some(id) = app.notebook_at_path(path) else {
        return Task::none();
    };
    app.document_state.notebooks.remove(&id);
    app.ui_state.notebook_tabs.remove(&id);
    app.document_state.clear_document_dirty(path);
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

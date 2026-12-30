//! Pinned datasheet PDFs: picking one and saving the row that pins it
//! (#1332).
//!
//! A pick reads, validates and hashes the file on a worker and only stages
//! the bytes on the editor: nothing is written before the user saves. The
//! Save button then writes the staged PDFs to the library on a worker
//! (`assets/datasheets/<sha256>.pdf`, atomic), and only once they are on
//! disk saves the row, whose commit takes the PDFs along in a git-backed
//! library. The folder-rename gate covers that write like any document
//! save: it is refused while the project moves and is counted as in flight
//! until it finishes.

use std::path::Path;

use signex_commands::admission::Subject;
use signex_library::PdfAsset;

use super::component_preview::RowStamp;
use super::*;
use crate::library::messages::{DatasheetMsg, PickedFile, PickedPdf};

/// Validate and hash a picked file's bytes. CPU work: call from a worker.
pub(super) fn picked_file(bytes: Vec<u8>, filename: String) -> Result<PickedFile, String> {
    refuse_oversize(bytes.len() as u64, &filename)?;
    let asset = PdfAsset::from_bytes(bytes).map_err(|e| format!("{filename}: {e}"))?;
    Ok(PickedFile { asset, filename })
}

/// A file over [`signex_library::MAX_DATASHEET_BYTES`] is refused: the bytes
/// are held in memory until the row is saved.
fn refuse_oversize(len: u64, filename: &str) -> Result<(), String> {
    if len > signex_library::MAX_DATASHEET_BYTES {
        return Err(format!(
            "{filename}: this file is larger than {} MB",
            signex_library::MAX_DATASHEET_BYTES / (1024 * 1024)
        ));
    }
    Ok(())
}

/// Paths, relative to the library root, of `assets` as git names them.
pub(super) fn asset_rel_paths(assets: &[PdfAsset]) -> Vec<String> {
    assets
        .iter()
        .filter_map(|a| signex_library::datasheet_asset_rel_path(&a.hash))
        .collect()
}

/// Write `assets` beside `library_file` (atomic, content-addressed) and
/// return their root-relative paths. Blocking IO: call from a worker.
pub(super) fn store_assets(
    library_file: &Path,
    assets: &[PdfAsset],
) -> Result<Vec<String>, String> {
    for asset in assets {
        let stored = signex_library::store_datasheet(library_file, &asset.bytes)
            .map_err(|e| format!("The datasheet PDF could not be stored: {e}"))?;
        if stored != asset.hash {
            return Err("The datasheet PDF changed while it was being stored".into());
        }
    }
    Ok(asset_rel_paths(assets))
}

/// The row's name in advice lines: its MPN, else its internal part number.
pub(super) fn part_name(row: &signex_library::ComponentRow) -> String {
    let mpn = row.primary_mpn.mpn.trim();
    if !mpn.is_empty() {
        return mpn.to_string();
    }
    let pn = row.internal_pn.to_string();
    if pn.trim().is_empty() {
        "this component".to_string()
    } else {
        pn
    }
}

impl Signex {
    /// Open the file dialog for document `index`; the result carries the
    /// document as it is now, so it finds it again if the list changes
    /// while the dialog is open.
    pub(super) fn begin_datasheet_pick(
        &mut self,
        address: &EditorAddress,
        index: usize,
    ) -> Task<Message> {
        begin_datasheet_pick(self, address, index)
    }

    /// Open document `index` of the row in the browser or the PDF viewer.
    /// The launch runs on a worker; a refusal comes back as advice.
    pub(super) fn open_datasheet_document(
        &mut self,
        address: &EditorAddress,
        index: usize,
    ) -> Task<Message> {
        open_datasheet_document(self, address, index)
    }

    /// Refuse before anything is written when the library cannot hold the
    /// staged PDFs: read-only, or an adapter that keeps no files beside
    /// its library file (a server library).
    fn refuse_unstorable(&self, library_path: &Path) -> anyhow::Result<()> {
        refuse_unstorable(self, library_path)
    }

    /// Start saving the row: at once when it pins no staged PDF, else
    /// after the PDFs are written on a worker. A second Save while that
    /// write runs does nothing.
    pub(super) fn begin_save_row(
        &mut self,
        address: &EditorAddress,
    ) -> anyhow::Result<Task<Message>> {
        begin_save_row(self, address)
    }

    /// The row's part of a Save All (quit, project close, close library).
    /// `Ok(None)` means it is settled already (gone); `Ok(Some(task))`
    /// writes it on a worker, after its staged PDFs when it pins any, and
    /// records a failure for the Save All's settle step. Refused while
    /// another save or a primitive bind of the row runs.
    pub(crate) fn begin_save_row_in_batch(
        &mut self,
        address: &EditorAddress,
        asked_by: &Subject,
        batch: u64,
    ) -> anyhow::Result<Option<Task<Message>>> {
        begin_save_row_in_batch(self, address, asked_by, batch)
    }

    /// Save a row that pins no staged PDF: mark it saving and write it on a
    /// worker. `preview_row_saved` settles it.
    fn start_plain_row_save(
        &mut self,
        address: &EditorAddress,
        asked_by: Subject,
        batch: Option<u64>,
    ) -> anyhow::Result<Task<Message>> {
        start_plain_row_save(self, address, asked_by, batch)
    }

    /// Check the library can take the staged PDFs, mark the row as saving
    /// and write them on a worker; `AssetsStored` then saves the row.
    fn start_staged_store(
        &mut self,
        address: &EditorAddress,
        asked_by: Subject,
        batch: Option<u64>,
    ) -> anyhow::Result<Task<Message>> {
        start_staged_store(self, address, asked_by, batch)
    }

    /// The worker finished writing the staged PDFs: release the in-flight
    /// mark, then save the row, or report why a PDF was not stored (the
    /// row stays dirty and unsaved).
    pub(super) fn finish_staged_asset_store(
        &mut self,
        address: &EditorAddress,
        generation: u64,
        result: Result<Vec<String>, String>,
    ) -> Task<Message> {
        finish_staged_asset_store(self, address, generation, result)
    }

    /// A row write failed or never started: report it to the Save All waiting on it
    /// (its settle step lists it), or raise the Save Failed card.
    pub(super) fn record_row_failure(
        &mut self,
        address: &EditorAddress,
        batch: Option<u64>,
        e: &anyhow::Error,
    ) {
        record_row_failure(self, address, batch, e)
    }

    /// Run the Save All settle parked for `batch` once none of its rows has
    /// a write in flight (#1728). A report arriving after the batch settled
    /// finds no parked settle and runs nothing.
    pub(super) fn resume_parked_settle(&mut self, batch: Option<u64>) -> Task<Message> {
        resume_parked_settle(self, batch)
    }
}

fn begin_datasheet_pick(app: &mut Signex, address: &EditorAddress, index: usize) -> Task<Message> {
    let Some(picked_for) = app
        .row_editor(address)
        .and_then(|state| state.draft.row.documents().into_iter().nth(index))
    else {
        return Task::none();
    };
    let address = address.clone();
    let i18n = &app.ui_state.i18n;
    let dialog = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, signex_i18n::ids::FILE_DIALOG_PIN_DATASHEET)
        .filter_in(i18n, signex_i18n::ids::FILE_FILTER_PDF, &["pdf"]);
    Task::perform(pick_pdf(dialog), move |file| {
        Message::Library(LibraryMessage::EditorEvent {
            library_path: address.library_path.clone(),
            table: address.table.clone(),
            row_id: address.row_id,
            msg: EditorMsg::Datasheet(DatasheetMsg::UploadResult(Box::new(PickedPdf {
                index,
                picked_for: picked_for.clone(),
                file,
            }))),
        })
    })
}

fn open_datasheet_document(
    app: &mut Signex,
    address: &EditorAddress,
    index: usize,
) -> Task<Message> {
    let Some(state) = app.row_editor(address) else {
        return Task::none();
    };
    let Some(doc) = state.draft.row.documents().into_iter().nth(index) else {
        return Task::none();
    };
    let part = part_name(&state.draft.row);
    if crate::library::editor::datasheet_picker::is_staged_only(state, &doc.source) {
        crate::diagnostics::log_warning(format!(
            "Save {part} first: its datasheet PDF is not stored in the library yet."
        ));
        app.sync_diagnostics_panel_ctx();
        return Task::none();
    }
    let Some(location) =
        crate::library::placed_part::location_of(&doc.source, &address.library_path)
    else {
        crate::diagnostics::log_warning(format!(
            "Fix the datasheet of {part}: it needs an https:// or http:// link or a pinned PDF."
        ));
        app.sync_diagnostics_panel_ctx();
        return Task::none();
    };
    crate::library::placed_part::opener::open_task(
        location,
        part,
        app.library.datasheet_opener,
        app.ui_state.io.opener,
    )
}

fn refuse_unstorable(app: &Signex, library_path: &Path) -> anyhow::Result<()> {
    if let Some(error) = app.read_only_write_error(library_path) {
        return Err(error);
    }
    let library = app
        .library
        .library_at(library_path)
        .and_then(|lib| app.library.mounts.get(lib.library_id));
    if library.is_some_and(|library| library.folder().is_none()) {
        anyhow::bail!(
            "this library cannot store pinned datasheet PDFs: it keeps no files beside \
                 its library file. Use a URL datasheet instead"
        );
    }
    Ok(())
}

fn begin_save_row(app: &mut Signex, address: &EditorAddress) -> anyhow::Result<Task<Message>> {
    let asked_by = app.command_subject();
    let Some(state) = app.row_editor(address) else {
        return Ok(Task::none());
    };
    if state.draft.binding_primitive {
        crate::diagnostics::log_info(
            "Save was ignored: a primitive bind of this row is still being saved. Save again once it has finished.",
        );
        app.sync_diagnostics_panel_ctx();
        return Ok(Task::none());
    }
    if state.draft.saving_row.is_some() {
        return Ok(Task::none());
    }
    if state.draft.staged_assets_in_use().is_empty() {
        return app.start_plain_row_save(address, asked_by, None);
    }
    app.start_staged_store(address, asked_by, None)
}

fn begin_save_row_in_batch(
    app: &mut Signex,
    address: &EditorAddress,
    asked_by: &Subject,
    batch: u64,
) -> anyhow::Result<Option<Task<Message>>> {
    let Some(state) = app.row_editor(address) else {
        return Ok(None);
    };
    if state.draft.saving_row.is_some() || state.draft.binding_primitive {
        anyhow::bail!("this row is still being saved; try again in a moment");
    }
    let has_staged = !state.draft.staged_assets_in_use().is_empty();
    let (asked_by, batch) = (asked_by.clone(), Some(batch));
    if has_staged {
        app.start_staged_store(address, asked_by, batch).map(Some)
    } else {
        app.start_plain_row_save(address, asked_by, batch).map(Some)
    }
}

fn start_plain_row_save(
    app: &mut Signex,
    address: &EditorAddress,
    asked_by: Subject,
    batch: Option<u64>,
) -> anyhow::Result<Task<Message>> {
    let generation = app.document_state.document_saves.mint_generation();
    let Some(mut state) = app.row_editor_mut(address) else {
        return Ok(Task::none());
    };
    // A typed number still in its edit buffer is part of this save;
    // the copy saved is the row as it is now.
    crate::library::component_preview::updates::flush_edit_buffers(&mut state)
        .map_err(anyhow::Error::msg)?;
    state.draft.begin_save();
    state.draft.saving_generation = generation;
    state.draft.saving_batch = None;
    app.begin_row_write(address, &[], RowStamp::For(asked_by), batch)
}

fn start_staged_store(
    app: &mut Signex,
    address: &EditorAddress,
    asked_by: Subject,
    batch: Option<u64>,
) -> anyhow::Result<Task<Message>> {
    if !app.document_state.row_drafts.contains_key(address) {
        return Ok(Task::none());
    }
    let library_path = address.library_path.clone();
    app.refuse_unstorable(&library_path)?;
    // A rename or delete of the library would be raced by the PDF write
    // (#859).
    app.refuse_while_path_op(&library_path, "saved")?;
    // So would a rename of the row's table (#3260).
    app.refuse_while_table_renames(address)?;
    let permit = app.admit_library_write(&library_path, asked_by)?;
    // A typed number still in its edit buffer is part of this save;
    // the copy saved is the row as it is now.
    let Some(mut state) = row_editor_mut(
        &mut app.document_state.row_drafts,
        &mut app.library.editors,
        address,
    ) else {
        return Ok(Task::none());
    };
    crate::library::component_preview::updates::flush_edit_buffers(&mut state)
        .map_err(anyhow::Error::msg)?;
    state.draft.begin_save();
    state.draft.saving_batch = batch;
    let generation = app.document_state.document_saves.mint_generation();
    state.draft.saving_generation = generation;
    if let Some(batch) = batch {
        // Settled by `preview_row_saved` or an early exit below.
        app.library
            .batch_rows_in_flight
            .insert(generation, (batch, address.clone()));
    }
    let staged = state.draft.staged_assets_in_use();
    // The PDFs go in under the library's order slot, as its row writes do.
    let claim = permit.claim.clone();
    app.library.staged_row_permits.insert(generation, permit);
    let in_flight = app
        .document_state
        .document_saves
        .begin_work(library_path.clone());
    let address = address.clone();
    let file = library_path.clone();
    Ok(Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let _in_flight = in_flight;
                crate::persist::hold_claimed(claim.as_ref(), || store_assets(&file, &staged))
            })
            .await
            .map_err(|join_error| format!("the datasheet store task failed: {join_error}"))
            .and_then(|result| result)
        },
        move |result| {
            Message::Library(LibraryMessage::EditorEvent {
                library_path: address.library_path.clone(),
                table: address.table.clone(),
                row_id: address.row_id,
                msg: EditorMsg::Datasheet(DatasheetMsg::AssetsStored { generation, result }),
            })
        },
    ))
}

fn finish_staged_asset_store(
    app: &mut Signex,
    address: &EditorAddress,
    generation: u64,
    result: Result<Vec<String>, String>,
) -> Task<Message> {
    app.document_state
        .document_saves
        .finish(&address.library_path);
    let permit = app.library.staged_row_permits.remove(&generation);
    // The save this store belonged to is gone when its editor was
    // closed (and maybe reopened, even saved again) meanwhile: the
    // editor now holds a different live row, or a newer save, so this
    // completion must not act on it. The written PDFs stay beside the
    // library, unreferenced.
    let still_saving = app.row_editor(address).is_some_and(|state| {
        state.draft.saving_row.is_some() && state.draft.saving_generation == generation
    });
    if !still_saving {
        match result {
            Err(e) => app.report_save_row_failure(&anyhow::Error::msg(e)),
            Ok(_) => crate::diagnostics::log_info(
                "Save abandoned: the editor was closed before its datasheet PDFs were stored",
            ),
        }
        // The library is free before what waits on this save resumes.
        drop(permit);
        let batch = app.library.batch_rows_in_flight.remove(&generation);
        return app.resume_parked_settle(batch.map(|(batch, _)| batch));
    }
    let batch = app
        .row_editor_mut(address)
        .and_then(|state| state.draft.saving_batch.take());
    // The permit goes only with the save itself (`stop_row_write`).
    let stored = result
        .and_then(|written| Ok((written, permit.ok_or("the save lost its admission")?)))
        .inspect_err(|_| {
            if let Some(state) = app.row_editor_mut(address) {
                state.draft.abort_save();
            }
        })
        .map_err(anyhow::Error::msg);
    let started = stored.and_then(|(written, permit)| {
        app.begin_row_write(address, &written, RowStamp::Admitted(permit), batch)
    });
    match started {
        // `preview_row_saved` ends this row's part of the batch.
        Ok(task) => task,
        Err(e) => {
            app.library.batch_rows_in_flight.remove(&generation);
            app.record_row_failure(address, batch, &e);
            app.resume_parked_settle(batch)
        }
    }
}

fn record_row_failure(
    app: &mut Signex,
    address: &EditorAddress,
    batch: Option<u64>,
    e: &anyhow::Error,
) {
    match batch {
        // A Save All is waiting on this row: its settle step
        // reports the failure and keeps the window / library open.
        Some(batch) => {
            let label =
                crate::library::state::editor_label(&app.document_state.row_drafts, address);
            crate::diagnostics::log_error(&format!("Save All: could not save {label}"), e);
            app.library
                .batch_row_failures
                .insert((batch, address.clone()), (label, format!("{e:#}")));
        }
        None => app.report_save_row_failure(e),
    }
}

fn resume_parked_settle(app: &mut Signex, batch: Option<u64>) -> Task<Message> {
    let Some(batch) = batch else {
        return Task::none();
    };
    if app.library.batch_has_rows_in_flight(batch) {
        return Task::none();
    }
    match app.document_state.parked_save_all_settles.remove(&batch) {
        Some(settle) => {
            crate::diagnostics::log_info("Save All: its rows finished saving, continuing");
            app.handle_save_all_settled(settle)
        }
        None => Task::none(),
    }
}

/// The file dialog, then the read and the validation of the chosen file.
/// `None` when the dialog is cancelled.
async fn pick_pdf(dialog: crate::io_ports::FileDialog) -> Option<Result<PickedFile, String>> {
    let path = dialog.pick_file().await?;
    let filename = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    // Refused from the file's size, before it is read into memory.
    if let Ok(meta) = tokio::fs::metadata(&path).await
        && let Err(reason) = refuse_oversize(meta.len(), &filename)
    {
        return Some(Err(reason));
    }
    let bytes = match tokio::fs::read(&path).await {
        Ok(bytes) => bytes,
        Err(error) => return Some(Err(format!("{filename} could not be read: {error}"))),
    };
    let checked = crate::io_ports::worker::run_job(move || picked_file(bytes, filename))
        .await
        .unwrap_or_else(|join_error| Err(format!("the PDF check failed: {join_error}")));
    Some(checked)
}

#[cfg(test)]
mod tests;

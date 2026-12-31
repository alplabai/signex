//! A document an open just read goes into its first tab, by its kind. Each
//! gives back a document of another kind, untouched.

use std::path::Path;

use iced::Task;

use crate::app::document_read::LoadedDocument;
use crate::app::{Message, Signex};

pub(crate) fn install_loaded_sheet(
    app: &mut Signex,
    path: &Path,
    document: Box<LoadedDocument>,
) -> Result<Task<Message>, Box<LoadedDocument>> {
    let LoadedDocument::Schematic { title, sheet, disk } = *document else {
        return Err(document);
    };
    if app.focus_alias_if_open(path, &disk) {
        return Ok(Task::none());
    }
    app.open_schematic_tab(path.to_path_buf(), title, *sheet);
    app.record_disk_read(path, disk);
    // A recovery copy from an earlier run is reconciled with the file before
    // any prompt can offer it.
    Ok(app.autosave_check_recovery(path))
}

pub(crate) fn install_loaded_board(
    app: &mut Signex,
    path: &Path,
    document: Box<LoadedDocument>,
) -> Result<Task<Message>, Box<LoadedDocument>> {
    let LoadedDocument::Pcb { title, board, disk } = *document else {
        return Err(document);
    };
    if app.focus_alias_if_open(path, &disk) {
        return Ok(Task::none());
    }
    app.open_pcb_tab(path.to_path_buf(), title, *board);
    app.record_disk_read(path, disk);
    Ok(Task::none())
}

pub(crate) fn install_loaded_symbol(
    app: &mut Signex,
    path: &Path,
    document: Box<LoadedDocument>,
) -> Result<Task<Message>, Box<LoadedDocument>> {
    let LoadedDocument::Symbol { file, repairs } = *document else {
        return Err(document);
    };
    app.open_symbol_editor_tab(path.to_path_buf(), *file);
    app.open_repaired_symbol(path, &repairs);
    // An earlier run's recovery copy of this symbol (#1185).
    Ok(app.autosave_check_recovery(path))
}

pub(crate) fn install_loaded_footprint(
    app: &mut Signex,
    path: &Path,
    document: Box<LoadedDocument>,
) -> Result<Task<Message>, Box<LoadedDocument>> {
    let LoadedDocument::Footprint(file) = *document else {
        return Err(document);
    };
    app.open_footprint_editor_tab(path.to_path_buf(), *file);
    // An earlier run's recovery copy of this footprint (#1185).
    Ok(app.autosave_check_recovery(path))
}

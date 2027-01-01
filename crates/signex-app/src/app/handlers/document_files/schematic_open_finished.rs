//! Install a File > Open schematic read (#478, #1756).

use std::path::PathBuf;

use iced::Task;

use super::super::super::*;
use crate::app::state::document_kinds::show_parked_document;

impl Signex {
    /// A File > Open schematic read ended: install the tab, or report why not.
    pub(crate) fn schematic_open_finished(
        &mut self,
        path: PathBuf,
        title: String,
        result: Result<Box<signex_types::schematic::SchematicSheet>, String>,
        disk: Option<crate::persist::DiskRead>,
    ) -> Task<Message> {
        schematic_open_finished(self, path, title, result, disk)
    }
}

fn schematic_open_finished(
    app: &mut Signex,
    path: PathBuf,
    title: String,
    result: Result<Box<signex_types::schematic::SchematicSheet>, String>,
    disk: Option<crate::persist::DiskRead>,
) -> Task<Message> {
    // #478 review — clear the in-flight guard before acting
    // on the result so a duplicate open fired while this one
    // was in flight is free to spawn again from here on. An open behind the
    // person's tab (#4147) adds the tab there and leaves theirs in front.
    let behind = app.document_state.pending_opens.is_behind(&path);
    let quiet = app.document_state.pending_opens.is_quiet(&path);
    app.document_state.pending_opens.remove_untracked(&path);
    if app.is_open_result_superseded(&path, &result) {
        // The parked document is the one asked for, whatever the read
        // found, as on the front path.
        if !behind {
            app.attach_parked_tab_for_superseded_open(&path, title);
            app.activate_tab_for_path(&path);
        } else if !app.has_tab_for(&path) {
            show_parked_document(app, &path, &title, false);
        }
        return app.finish_update();
    }
    match result {
        Ok(_) if app.has_tab_for(&path) => Signex::log_duplicate_open(&path),
        Ok(sheet) => {
            if let Some(disk) = &disk
                && app.alias_if_open(&path, disk, !behind)
            {
                return app.finish_update();
            }
            // `update` starts the recovery check of every tab opened.
            if behind {
                app.open_schematic_tab_behind(path.clone(), title, *sheet);
            } else {
                app.open_schematic_tab(path.clone(), title, *sheet);
            }
            if let Some(disk) = disk {
                app.record_disk_read(&path, disk);
            }
        }
        Err(message) => {
            app.note_command_refusal(&path, &message);
            app.report_open_failure_of(message, quiet);
        }
    }
    app.finish_update()
}

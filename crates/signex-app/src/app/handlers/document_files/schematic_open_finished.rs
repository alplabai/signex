//! Install a File > Open schematic read (#478, #1756).

use std::path::PathBuf;

use iced::Task;

use super::super::super::*;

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
    // was in flight is free to spawn again from here on.
    app.document_state.pending_opens.remove_untracked(&path);
    if app.is_open_result_superseded(&path, &result) {
        app.attach_parked_tab_for_superseded_open(&path, title);
        app.activate_tab_for_path(&path);
        return app.finish_update();
    }
    match result {
        Ok(_) if app.has_tab_for(&path) => Signex::log_duplicate_open(&path),
        Ok(sheet) => {
            if let Some(disk) = &disk
                && app.focus_alias_if_open(&path, disk)
            {
                return app.finish_update();
            }
            // `update` starts the recovery check of every tab opened.
            app.open_schematic_tab(path.clone(), title, *sheet);
            if let Some(disk) = disk {
                app.record_disk_read(&path, disk);
            }
        }
        Err(message) => app.report_open_failure(message),
    }
    app.finish_update()
}

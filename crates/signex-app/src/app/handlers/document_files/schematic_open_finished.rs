//! Install a File > Open schematic read (#478, #1756).

use std::path::PathBuf;

use iced::Task;

use super::super::super::*;
use super::first_open::{EndedRead, FirstTab, land_first_open};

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
    let first = FirstTab {
        add: |app, path, title, sheet, behind| {
            if behind {
                app.open_schematic_tab_behind(path, title, sheet);
            } else {
                app.open_schematic_tab(path, title, sheet);
            }
        },
        // The parked document is the one asked for, whatever the read found.
        shows_parked_after_failure: true,
    };
    let ended = EndedRead {
        path,
        title,
        result,
        disk,
    };
    land_first_open(app, ended, &first);
    app.finish_update()
}

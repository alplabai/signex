//! A File > Open read ended (#478, #1756): install its tab, show the document
//! parked there meanwhile, or report why not. The sheet's and the board's
//! read land the same way ([`land_first_open`]); each adds its own tab.

use std::path::PathBuf;

use iced::Task;
use signex_types::pcb::PcbBoard;

use super::super::super::*;
use crate::app::state::document_kinds::show_parked_document;
use crate::persist::DiskRead;

/// A read that ended.
pub(super) struct EndedRead<T> {
    pub(super) path: PathBuf,
    pub(super) title: String,
    pub(super) result: Result<Box<T>, String>,
    /// What the read learned about the file (#1826, #1827, #1863).
    pub(super) disk: Option<DiskRead>,
}

/// How one kind takes a document read for its first tab.
pub(super) struct FirstTab<T> {
    /// Add the tab of the document read, behind the person's when `true`.
    pub(super) add: fn(&mut Signex, PathBuf, String, T, bool),
    /// A read that failed still shows the document parked at the path.
    pub(super) shows_parked_after_failure: bool,
}

/// Land `ended`. Whether it opened a tab from what it read.
pub(super) fn land_first_open<T>(
    app: &mut Signex,
    ended: EndedRead<T>,
    first: &FirstTab<T>,
) -> bool {
    let EndedRead {
        path,
        title,
        result,
        disk,
    } = ended;
    // #478 review: clear the in-flight guard before acting on the result, so
    // a duplicate open fired while this one was in flight is free to spawn
    // again from here on. An open behind the person's tab (#4147) adds the
    // tab there and leaves theirs in front.
    let behind = app.document_state.pending_opens.is_behind(&path);
    let quiet = app.document_state.pending_opens.is_quiet(&path);
    app.document_state.pending_opens.remove_untracked(&path);
    if app.is_open_result_superseded(&path, &result) {
        let shows = result.is_ok() || first.shows_parked_after_failure;
        if shows && !behind {
            app.attach_parked_tab_for_superseded_open(&path, title);
        } else if shows && !app.has_tab_for(&path) {
            show_parked_document(app, &path, &title, false);
        }
        if !behind {
            app.activate_tab_for_path(&path);
        }
        return false;
    }
    let document = match result {
        Ok(_) if app.has_tab_for(&path) => {
            Signex::log_duplicate_open(&path);
            return false;
        }
        Ok(document) => document,
        Err(message) => {
            app.note_command_refusal(&path, &message);
            app.report_open_failure_of(message, quiet);
            return false;
        }
    };
    if let Some(disk) = &disk
        && app.alias_if_open(&path, disk, !behind)
    {
        return false;
    }
    // `update` starts the recovery check of every tab opened.
    (first.add)(app, path.clone(), title, *document, behind);
    if let Some(disk) = disk {
        app.record_disk_read(&path, disk);
    }
    true
}

/// A File > Open board read ended.
pub(crate) fn pcb_open_finished(
    app: &mut Signex,
    path: PathBuf,
    title: String,
    result: Result<Box<PcbBoard>, String>,
    disk: Option<DiskRead>,
) -> Task<Message> {
    let first = FirstTab {
        add: |app, path, title, board, behind| {
            if behind {
                app.open_pcb_tab_behind(path, title, board);
            } else {
                app.open_pcb_tab(path, title, board);
            }
        },
        shows_parked_after_failure: false,
    };
    let reopened_stack = app.ui_state.project_git.take_reopened_stack(&path);
    let ended = EndedRead {
        path: path.clone(),
        title,
        result,
        disk,
    };
    if land_first_open(app, ended, &first)
        && let Some(takes_focus) = reopened_stack
    {
        app.restore_layer_stack_tab(path.clone(), takes_focus);
    }
    // A room row clicked while the board was closed (#3381).
    app.resume_tree_room(&path);
    app.finish_update()
}

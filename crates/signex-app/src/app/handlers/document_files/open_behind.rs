//! Opening a sheet or a board behind the person's tab (#2984, #3044,
//! #4147): the document loads with its tab, and the active tab, the view,
//! the selection and the text being typed stay as they are. See
//! `docs/AGENT_SOCKET.md`, "Opening a document".

use std::path::PathBuf;

use signex_commands::admission::Subject;

use super::super::super::*;
use super::open::open_document_as;

impl Signex {
    /// Open the sheet or board at `path` behind the person's tab: a run from
    /// operands that needs a closed board (#2984) and a command client's
    /// `open_document` (#4147) leave the tab in front and the text being
    /// typed alone. The document's project loads without taking the
    /// person's active project (#3044). A document with a tab already is
    /// left where it is. A refusal is reported as
    /// [`Self::open_path_reported`] does, but for a `quiet` open (a command
    /// client's), whose refusal is a Messages line and the client's answer
    /// only, never a notice card over the person's work.
    pub(crate) fn open_document_behind(
        &mut self,
        path: PathBuf,
        quiet: bool,
    ) -> Result<iced::Task<Message>, String> {
        open_document_behind(self, path, quiet)
    }

    /// A read that an open started failed with `message`: the Open Failed
    /// notice, as [`Self::report_open_failure`] raises it, or for a `quiet`
    /// open (a command client's open behind, #4147) the Messages line
    /// alone, so no card covers the person's work.
    pub(crate) fn report_open_failure_of(&mut self, message: String, quiet: bool) {
        report_open_failure_of(self, message, quiet)
    }
}

fn report_open_failure_of(app: &mut Signex, message: String, quiet: bool) {
    if quiet {
        crate::diagnostics::log_error("Failed to open document path", &anyhow::anyhow!(message));
    } else {
        app.report_open_failure(message);
    }
}

fn open_document_behind(
    app: &mut Signex,
    path: PathBuf,
    quiet: bool,
) -> Result<iced::Task<Message>, String> {
    let asked_by = app.command_subject();
    open_behind_as(app, path, quiet, &asked_by)
}

/// [`Signex::open_document_behind`] for `asked_by`.
pub(super) fn open_behind_as(
    app: &mut Signex,
    path: PathBuf,
    quiet: bool,
    asked_by: &Subject,
) -> Result<iced::Task<Message>, String> {
    // The spelling the app holds the file by, as every open route starts
    // (`gate_open`): another spelling of a held document is that document.
    let path = app.resolve_held_spelling(path);
    if app.has_tab_for(&path) {
        return Ok(iced::Task::none());
    }
    // A document parked when its dirty tab closed holds the unsaved edits:
    // its tab comes back behind, nothing is read.
    let title = path
        .file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
    if app.attach_parked_pcb_tab_behind(path.clone(), title.clone()) {
        return Ok(iced::Task::none());
    }
    if app.document_state.engines.contains_key(&path) && app.document_state.is_document_dirty(&path)
    {
        app.attach_parked_schematic_tab_behind(path, title);
        return Ok(iced::Task::none());
    }
    let active_project = app.document_state.active_project;
    // A claim the person already holds on the path stays theirs and
    // comes to the front; a new claim, or an earlier behind one, is
    // behind.
    let pending = &app.document_state.pending_opens;
    let behind = !pending.contains(&path) || pending.is_behind(&path);
    let task = match open_document_as(app, path.clone(), asked_by) {
        Ok(task) => task,
        Err(error) if quiet => {
            crate::diagnostics::log_error("Failed to open document path", &error);
            return Err(format!("{error:#}"));
        }
        Err(error) => return Err(app.report_refused_open(&error)),
    };
    if app.document_state.restore_active_project(active_project) {
        app.refresh_panel_ctx();
    }
    if behind {
        app.document_state.pending_opens.mark_behind(&path, quiet);
    }
    Ok(task)
}

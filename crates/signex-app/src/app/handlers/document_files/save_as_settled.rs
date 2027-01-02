//! Save As of a sheet beside itself in its project re-points the sheets that
//! place it, so it starts once the project is of one state (#4445). Nothing is
//! written until then: every check runs after the wait. The parents are looked
//! for after the write (`save_as_project`), and no branch switch starts while
//! a write runs. A copy that re-points nothing does not wait.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable, ids};

use super::save::file_label;
use super::save_as_project::project_that_follows;
use crate::app::agent::Origin;
use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::state::reads::{ProjectReads, ReadRevision, WholeRead};
use crate::app::{Message, Signex};

/// What a Save As of `from` to `to` reads to re-point its project; `None`
/// when it re-points nothing.
pub(crate) fn sheets_followed(app: &Signex, from: &Path, to: &Path) -> Option<WholeRead> {
    if super::is_pcb_path(from) {
        return None;
    }
    let to = super::with_primitive_extension(to.to_path_buf(), "snxsch");
    if app.is_save_as_onto_own_file(from, &to) {
        return None;
    }
    let project = project_that_follows(app, from, &to)?;
    Some(WholeRead::of_project(project, ProjectReads::Sheets))
}

/// The person picked `to` in the Save As dialog of the document `from`.
pub(super) fn save_as_picked(app: &mut Signex, from: PathBuf, to: PathBuf) -> Task<Message> {
    let Some(read) = sheets_followed(app, &from, &to) else {
        return write_picked(app, &from, &to);
    };
    let picked = PickedCopy {
        from,
        to,
        picked_at: app.document_state.read_revision(),
        origin: app.agent.origin.clone(),
        serving: app.agent.serving,
    };
    app.start_settled(read, Box::new(picked))
}

/// The copy to write, and who picked its file.
struct PickedCopy {
    from: PathBuf,
    to: PathBuf,
    picked_at: ReadRevision,
    origin: Origin,
    serving: bool,
}

impl SettledWork for PickedCopy {
    fn start(self: Box<Self>, app: &mut Signex, _hold: ReadHold) -> Task<Message> {
        // The dialog asked about the file there was then: another branch may
        // have one of that name, which nobody agreed to replace.
        if app.document_state.branch_changed_since(self.picked_at) {
            let why = Translatable::new(ids::COMMAND_NEEDS_SAVE_AS_PICKED_BEFORE);
            let why = why.arg("file", file_label(&self.to));
            return self.refused(app, why);
        }
        let Self {
            from,
            to,
            origin,
            serving,
            ..
        } = *self;
        let task = app.as_asked(origin, serving, |app| write_picked(app, &from, &to));
        Task::batch([task, app.finish_update()])
    }

    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message> {
        report_refused(app, &anyhow::anyhow!(why.render_en_us()));
        app.finish_update()
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}

fn write_picked(app: &mut Signex, from: &Path, to: &Path) -> Task<Message> {
    // An undocked window's Save As finishes while the main window shows
    // another document; write the window's own (#1794).
    let save_as = |app: &mut Signex| match app.save_active_document_as(from, to.to_path_buf()) {
        Ok(task) => task,
        Err(error) => {
            report_refused(app, &error);
            Task::none()
        }
    };
    match app.undocked_schematic_window(from) {
        Some(window) => app.run_in_window_document(window, save_as),
        None => save_as(app),
    }
}

fn report_refused(app: &mut Signex, error: &anyhow::Error) {
    app.report_save_failure("Failed to save active document as", error);
}

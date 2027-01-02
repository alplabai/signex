//! Add New Schematic from a template numbers the template's parts on from the
//! project, so it starts once the project is of one state (#4445). While it
//! runs, the path operation it registers keeps a branch switch from starting.

use std::path::PathBuf;

use iced::Task;
use signex_i18n::{RenderTranslatable as _, Translatable};

use crate::app::agent::Origin;
use crate::app::command::queries::{Purpose, ReadHold, SettledWork};
use crate::app::state::ProjectId;
use crate::app::state::reads::{ProjectReads, WholeRead};
use crate::app::{Message, SheetChoice, Signex};

/// Make the schematic at `path` in `project` as `choice` says; one from a
/// template waits first while the project changes.
pub(crate) fn add_schematic(
    app: &mut Signex,
    project: ProjectId,
    path: Option<PathBuf>,
    choice: Option<SheetChoice>,
) -> Task<Message> {
    let from_template = (choice.as_ref()).is_some_and(|choice| choice.template.is_some());
    let loaded = app.document_state.project_by_id(project);
    let (Some(loaded), true, true) = (loaded, from_template, path.is_some()) else {
        return app.handle_add_new_schematic_picked(project, path, choice);
    };
    let read = WholeRead::of_project(loaded, ProjectReads::Sheets);
    let sheet = TemplateSheet {
        project,
        path,
        choice,
        origin: app.agent.origin.clone(),
        serving: app.agent.serving,
    };
    app.start_settled(read, Box::new(sheet))
}

/// The sheet to make, and who asked for it.
struct TemplateSheet {
    project: ProjectId,
    path: Option<PathBuf>,
    choice: Option<SheetChoice>,
    origin: Origin,
    serving: bool,
}

impl SettledWork for TemplateSheet {
    fn start(self: Box<Self>, app: &mut Signex, _hold: ReadHold) -> Task<Message> {
        let Self {
            project,
            path,
            choice,
            origin,
            serving,
        } = *self;
        app.as_asked(origin, serving, |app| {
            app.handle_add_new_schematic_picked(project, path, choice)
        })
    }

    fn refused(self: Box<Self>, _app: &mut Signex, why: Translatable) -> Task<Message> {
        crate::diagnostics::log_worded_warning(format!(
            "Add New Schematic refused: {}",
            why.render_en_us()
        ));
        Task::none()
    }

    fn purpose(&self) -> Purpose {
        Purpose::Change
    }
}

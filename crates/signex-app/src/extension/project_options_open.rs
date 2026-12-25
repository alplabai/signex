//! An extension opening Project Options at a section it added (#3902). The
//! request is a `Message::Extension`, so the host knows which extension sent
//! it and opens only that extension's sections. See `docs/EXTENSION_API.md`,
//! "Opening its own section".

use iced::Task;

use super::{ExtensionId, ExtensionMsg};
use crate::app::{LoadedProject, Message, ProjectMsg, ProjectSection, ProjectTabMsg, Signex};

/// What a [`project_options_request`] message carries. Only the host reads
/// it; the extension's `update` never receives it.
#[derive(Debug, Clone)]
pub(crate) struct ProjectOptionsAsk {
    section: String,
}

/// The message that opens Project Options at the section `section` of
/// `owner`. Returned from `update` (also from a notice's action), it opens
/// or focuses the Project tab of the project in front (the active project
/// when the document in front belongs to none) and selects the section.
/// Nothing in the project changes and nothing is saved. A key `owner` did
/// not add with `ProjectOptionsSections::add`, another extension's among
/// them, opens nothing.
pub fn project_options_request(owner: &ExtensionId, section: &str) -> Message {
    let ask = ProjectOptionsAsk {
        section: section.to_owned(),
    };
    Message::Extension(ExtensionMsg::new(owner.clone(), ask))
}

impl Signex {
    /// Open the Project Options section `message` asks for, if it is such
    /// a request: `Some` with the task of the open, else `None` and the
    /// message goes to its extension as any other.
    pub(crate) fn run_project_options_request(
        &mut self,
        message: &ExtensionMsg,
    ) -> Option<Task<Message>> {
        run_project_options_request(self, message)
    }
}

fn run_project_options_request(app: &mut Signex, message: &ExtensionMsg) -> Option<Task<Message>> {
    let ask = message.payload::<ProjectOptionsAsk>()?;
    let owner = message.extension();
    let Some(section) = owned_section(app, owner, &ask.section) else {
        tracing::warn!(
            extension = owner.name(),
            section = ask.section.as_str(),
            "dropped a request to open a Project Options section the extension did not add"
        );
        return Some(Task::none());
    };
    let Some(project_idx) = project_in_front(app) else {
        tracing::warn!(
            extension = owner.name(),
            "dropped a request to open Project Options: no project is open"
        );
        return Some(Task::none());
    };
    let project_id = app.document_state.projects[project_idx].id;
    app.open_project_tab(project_idx);
    Some(app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::SectionSelected {
            project_id,
            section,
        },
    ))))
}

/// The section `key`, if `owner` added it.
fn owned_section(app: &Signex, owner: &ExtensionId, key: &str) -> Option<ProjectSection> {
    let section = app.extensions.project_options_section(key)?;
    (section.extension == owner.name()).then_some(ProjectSection::Extension {
        key: section.key,
        title: section.title,
    })
}

/// The index of the project whose Project Options open: the one the
/// document in front belongs to (the project file itself included), else
/// the active project.
fn project_in_front(app: &Signex) -> Option<usize> {
    let docs = &app.document_state;
    let front: Option<&LoadedProject> = docs
        .active_path
        .as_deref()
        .and_then(|path| docs.project_of(path));
    let id = front.or_else(|| docs.active_loaded_project())?.id;
    docs.projects.iter().position(|project| project.id == id)
}

#[cfg(test)]
#[path = "project_options_open_tests.rs"]
mod tests;

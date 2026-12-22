//! Project Options sections an installed extension added (#3073): listed
//! under Extensions after the built-in groups, each drawn by its extension
//! for the value it keeps in the project (`extensions.<name>`, #3074). A new
//! value it sends is stored on the tab's history (values in a row join one
//! step, like typing) and dirties the project. With no extension the tab
//! lists and draws nothing of this.

use iced::Element;
use iced::widget::{Space, container};
use iced::{Length, Widget as _};
use signex_engine::ProjectExtensionCommand;

use super::table::SP;
use super::{ProjectSection, ProjectTabMsg};
use crate::app::state::{LoadedProject, ProjectId};
use crate::app::{Message, ProjectMsg, Signex};
use crate::extension::{DocumentReader, ViewContext};

impl Signex {
    /// The extensions' sections, in order, as list entries.
    pub(super) fn extension_sections(&self) -> Vec<ProjectSection> {
        extension_sections(self)
    }

    /// The section `key` drawn for `project`'s value. A key no installed
    /// extension added draws as empty space.
    pub(super) fn view_extension_section<'a>(
        &'a self,
        project: &'a LoadedProject,
        key: &str,
    ) -> Element<'a, Message> {
        view_extension_section(self, project, key)
    }

    /// Store `value` as `extension`'s data in the project: on the tab's
    /// history (joining the run of values it sent just before), and the
    /// `.snxprj` dirty. The same value again is no step; an unreadable
    /// `extensions` entry refuses it and Messages says why. The project
    /// file's lease hook is asked first (#3076).
    pub(super) fn store_extension_data(
        &mut self,
        project_id: ProjectId,
        extension: String,
        value: serde_json::Value,
    ) {
        let edit = crate::extension::EditKind::Edit;
        if self.refuse_if_project_leased(project_id, edit).is_some() {
            return;
        }
        // A save that writes the value tells the extension (#3901).
        self.note_extension_data_edit(project_id, &extension);
        let command = ProjectExtensionCommand {
            extension,
            value: Some(value),
        };
        let Some(applied) = self
            .document_state
            .apply_project_extension_data(project_id, &command)
        else {
            crate::diagnostics::log_warning(
                "Project tab: the project was closed; the edit was dropped",
            );
            return;
        };
        match applied {
            Ok(true) => self.after_project_general_change(false),
            Ok(false) => {}
            Err(_) => {
                let line = signex_i18n::t!(
                    self.ui_state.i18n,
                    signex_i18n::ids::PROJECT_EXTENSION_DATA_UNREADABLE
                );
                crate::diagnostics::log_warning(line.into_string());
                self.sync_diagnostics_panel_ctx();
            }
        }
    }
}

fn extension_sections(app: &Signex) -> Vec<ProjectSection> {
    app.extensions
        .project_options_sections()
        .into_iter()
        .map(|section| ProjectSection::Extension {
            key: section.key,
            title: section.title,
        })
        .collect()
}

fn view_extension_section<'a>(
    app: &'a Signex,
    project: &'a LoadedProject,
    key: &str,
) -> Element<'a, Message> {
    let Some(section) = app.extensions.project_options_section(key) else {
        return Space::new().boxed();
    };
    let tokens = &app.document_view.panel_ctx.tokens;
    let now = app.extensions.agent_connections();
    let cx = ViewContext::new(tokens, app.ui_state.i18n.as_ref(), now)
        .with_documents(DocumentReader::of(app))
        .with_text_scale(app.ui_state.text_scale);
    let value = project.data.extensions.value(section.extension);
    let project_id = project.id;
    let extension = section.extension;
    let body = section.view(cx, value.as_ref()).map(move |value| {
        Message::Project(ProjectMsg::Tab(ProjectTabMsg::ExtensionDataEdited {
            project_id,
            extension: extension.to_owned(),
            value,
        }))
    });
    container(body)
        .padding([SP.l, SP.xl])
        .width(Length::Fill)
        .boxed()
}

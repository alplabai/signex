//! The Fonts section reached from outside the Project tab (#3401, mockup row
//! 205): a missing-font notice's Locate font files..., and the Font list's
//! Add <family> to project, Add font file... and Manage project fonts... in
//! Properties. Each acts on the project of the sheet it came from.

use std::path::Path;

use iced::Task;
use signex_i18n::{ids, t};

use super::super::{ProjectSection, ProjectTabMsg};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// The project of the sheet at `document`; a sheet in no open project
    /// (or no sheet) is said so in Messages.
    fn font_project_of(&self, document: Option<&Path>) -> Option<ProjectId> {
        font_project_of(self, document)
    }

    /// Locate font files... and the Font list's Add font file...: the Add
    /// font file... picker of the project of `document`. The file picked is
    /// read, copied into `assets/fonts/` and listed as Add font file... does,
    /// and the texts that asked for its family draw with it once it is loaded.
    pub(crate) fn pick_project_font_for(&mut self, document: Option<&Path>) -> Task<Message> {
        pick_project_font_for(self, document)
    }

    /// Add <family> to project: the installed `family`'s own files copied
    /// into the font folder of the project of `document` and listed
    /// (Caner, 2026-12-02, #3401 Q3).
    pub(crate) fn add_installed_font_for(
        &mut self,
        document: Option<&Path>,
        family: &str,
    ) -> Task<Message> {
        add_installed_font_for(self, document, family)
    }

    /// Add installed font...: the picker of this machine's font families
    /// for the project of `document` (Caner, 2026-12-02, #3401 Q13).
    pub(crate) fn pick_installed_font_for(&mut self, document: Option<&Path>) -> Task<Message> {
        pick_installed_font_for(self, document)
    }

    /// Manage project fonts...: the Project tab of the project of
    /// `document`, opened or brought to the front, on its Fonts section.
    pub(crate) fn open_project_fonts_for(&mut self, document: Option<&Path>) -> Task<Message> {
        open_project_fonts_for(self, document)
    }
}

fn font_project_of(app: &Signex, document: Option<&Path>) -> Option<ProjectId> {
    let project = document.and_then(|path| app.document_state.document_project(path));
    if let Some(project) = project {
        return Some(project.id);
    }
    let name = document
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let line = t!(
        &app.ui_state.i18n,
        ids::PROJECT_FONTS_NO_PROJECT,
        "document" => name
    );
    crate::diagnostics::log_warning(line.into_string());
    None
}

fn pick_project_font_for(app: &mut Signex, document: Option<&Path>) -> Task<Message> {
    match app.font_project_of(document) {
        Some(project_id) => app.pick_project_font(project_id),
        None => Task::none(),
    }
}

fn add_installed_font_for(
    app: &mut Signex,
    document: Option<&Path>,
    family: &str,
) -> Task<Message> {
    match app.font_project_of(document) {
        Some(project_id) => app.store_installed_family(project_id, family.to_string()),
        None => Task::none(),
    }
}

fn pick_installed_font_for(app: &mut Signex, document: Option<&Path>) -> Task<Message> {
    match app.font_project_of(document) {
        Some(project_id) => app.open_installed_font_picker(project_id),
        None => Task::none(),
    }
}

fn open_project_fonts_for(app: &mut Signex, document: Option<&Path>) -> Task<Message> {
    let Some(project_id) = app.font_project_of(document) else {
        return Task::none();
    };
    let Some(index) = (app.document_state.projects.iter()).position(|p| p.id == project_id) else {
        return Task::none();
    };
    app.open_project_tab(index);
    app.dispatch_project_tab_message(ProjectTabMsg::SectionSelected {
        project_id,
        section: ProjectSection::Fonts,
    })
}

#[cfg(test)]
#[path = "reach_tests.rs"]
mod tests;

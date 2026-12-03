//! Add installed font... (Caner, 2026-12-02, #3401 Q13): the Font list's
//! entry that opens a small picker of the families this machine has as
//! font files, read by a system font scan off the UI thread. Picking one
//! copies that family's files into the project through the same path as
//! Add <family> to project (`store_installed_family`); no text changes.
//! Esc, Cancel or a click outside closes it and nothing changes. The card
//! is `view/overlays/installed_font_picker.rs`.

use iced::Task;
use signex_i18n::{ids, t};

use crate::app::path_op_jobs::run_blocking;
use crate::app::state::ProjectId;
use crate::app::{Message, ProjectMsg, Signex};
use crate::fonts::project_fonts::ProjectFamilies;

/// The open picker: the project it adds to, the filter as typed, and the
/// families it offers (`None` while the scan runs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledFontPicker {
    pub(crate) project: ProjectId,
    pub(crate) filter: String,
    pub(crate) families: Option<Vec<String>>,
}

impl InstalledFontPicker {
    /// The offered families the filter keeps, whatever their case.
    pub(crate) fn shown(&self) -> Vec<&str> {
        let filter = self.filter.trim().to_lowercase();
        (self.families.iter().flatten())
            .filter(|name| filter.is_empty() || name.to_lowercase().contains(&filter))
            .map(String::as_str)
            .collect()
    }
}

/// What the picker heard.
#[derive(Debug, Clone)]
pub enum InstalledFontPickerMsg {
    /// The system font scan finished: the families with font files, or why
    /// it failed.
    Scanned(Result<Vec<String>, String>),
    FilterChanged(String),
    /// A family was picked: its files are copied into the project.
    Picked(String),
    /// Esc, Cancel or a click outside: nothing changes.
    Cancelled,
}

impl From<InstalledFontPickerMsg> for Message {
    fn from(msg: InstalledFontPickerMsg) -> Self {
        Self::Project(ProjectMsg::InstalledFontPicker(msg))
    }
}

/// The families the picker offers from `scanned`: not a bundled face (it has
/// no files to copy) and not already a project font, as Add <family> to
/// project; sorted by name, each once whatever its case.
pub(crate) fn pickable_families(scanned: Vec<String>, project: &ProjectFamilies) -> Vec<String> {
    let bundled = |name: &str| {
        (crate::fonts::catalog::BUNDLED_FAMILIES.iter()).any(|b| b.eq_ignore_ascii_case(name))
    };
    let mut names: Vec<String> = (scanned.into_iter())
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty() && !bundled(name) && !project.has(name))
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    names
}

impl Signex {
    /// Open the picker for project `project` and start the scan.
    pub(crate) fn open_installed_font_picker(&mut self, project: ProjectId) -> Task<Message> {
        self.document_view.installed_font_picker = Some(InstalledFontPicker {
            project,
            filter: String::new(),
            families: None,
        });
        Task::perform(
            run_blocking(crate::fonts::catalog::installed_file_families),
            |result| Message::from(InstalledFontPickerMsg::Scanned(result)),
        )
    }

    pub(crate) fn dispatch_installed_font_picker(
        &mut self,
        msg: InstalledFontPickerMsg,
    ) -> Task<Message> {
        match msg {
            InstalledFontPickerMsg::Scanned(result) => self.installed_fonts_scanned(result),
            InstalledFontPickerMsg::FilterChanged(filter) => {
                if let Some(picker) = self.document_view.installed_font_picker.as_mut() {
                    picker.filter = filter;
                }
            }
            InstalledFontPickerMsg::Picked(family) => {
                if let Some(picker) = self.document_view.installed_font_picker.take() {
                    return self.store_installed_family(picker.project, family);
                }
            }
            InstalledFontPickerMsg::Cancelled => {
                self.document_view.installed_font_picker = None;
            }
        }
        Task::none()
    }

    /// The scan landed: offer what it found; a failed scan offers nothing
    /// and says why. A picker closed meanwhile takes nothing.
    fn installed_fonts_scanned(&mut self, result: Result<Vec<String>, String>) {
        if self.document_view.installed_font_picker.is_none() {
            return;
        }
        let families = match result {
            Ok(scanned) => pickable_families(scanned, &crate::fonts::project_fonts::current()),
            Err(why) => {
                let line = t!(&self.ui_state.i18n, ids::PROJECT_FONTS_SCAN_FAILED, "why" => why);
                crate::diagnostics::log_warning(line.into_string());
                Vec::new()
            }
        };
        if let Some(picker) = self.document_view.installed_font_picker.as_mut() {
            picker.families = Some(families);
        }
    }
}

#[cfg(test)]
#[path = "installed_fonts_tests.rs"]
mod tests;

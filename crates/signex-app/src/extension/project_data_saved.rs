//! Telling an extension that a save wrote its project data (#3901). A value
//! a Project Options section stores is tracked from then on; each save of
//! the project that lands tells the owner once, with the value written, when
//! that value differs from the one the file held before. Other extensions'
//! data never reaches it. See `docs/EXTENSION_API.md`, "Project data".

use std::path::{Path, PathBuf};

use iced::Task;
use serde_json::Value;
use signex_types::project::EXTENSIONS_KEY;

use super::ExtensionMsg;
use crate::app::{Message, ProjectId, Signex};

/// The payload of the `Message::Extension` an extension receives when a
/// save of a project wrote a new value of its project data (its
/// `extensions.<name>` entry). Only the application makes one.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ProjectDataSaved {
    /// The `.snxprj` the value was written to.
    pub project: PathBuf,
    /// The value the file holds now; `None` when it holds none.
    pub value: Option<Value>,
}

/// One extension's data in one project, with the value the file held at
/// the last save that wrote it.
#[derive(Debug)]
struct Tracked {
    project: ProjectId,
    extension: String,
    on_disk: Option<Value>,
}

/// The extension data a Project Options section stored, by project, and
/// what each file holds of it.
#[derive(Debug, Default)]
pub(crate) struct SavedDataNotices(Vec<Tracked>);

impl SavedDataNotices {
    /// `extension`'s data in `project` is about to change from `before`.
    /// The first change tracks it, with `before` as what the file holds;
    /// a tracked entry keeps what the last save wrote.
    pub(crate) fn note_edit(&mut self, project: ProjectId, extension: &str, before: Option<Value>) {
        if self.tracks(project, extension) {
            return;
        }
        self.0.push(Tracked {
            project,
            extension: extension.to_owned(),
            on_disk: before,
        });
    }

    fn tracks(&self, project: ProjectId, extension: &str) -> bool {
        self.0
            .iter()
            .any(|entry| entry.project == project && entry.extension == extension)
    }

    fn tracks_project(&self, project: ProjectId) -> bool {
        self.0.iter().any(|entry| entry.project == project)
    }

    /// A save of `project` wrote `written` (the whole file, parsed): each
    /// tracked extension whose value in it differs from what the file held
    /// before, with that value, which the file holds from now on.
    fn take_saved(&mut self, project: ProjectId, written: &Value) -> Vec<(String, Option<Value>)> {
        let mut changed = Vec::new();
        for entry in self.0.iter_mut().filter(|entry| entry.project == project) {
            let saved = written_value(written, &entry.extension);
            if saved != entry.on_disk {
                changed.push((entry.extension.clone(), saved.clone()));
                entry.on_disk = saved;
            }
        }
        changed
    }
}

/// Extension `extension`'s value in the written file.
fn written_value(written: &Value, extension: &str) -> Option<Value> {
    written.get(EXTENSIONS_KEY)?.get(extension).cloned()
}

impl Signex {
    /// A Project Options section of `extension` is about to store a value
    /// in `project_id`: track its data so a save that writes it tells the
    /// extension.
    pub(crate) fn note_extension_data_edit(&mut self, project_id: ProjectId, extension: &str) {
        note_extension_data_edit(self, project_id, extension)
    }

    /// A write of `bytes` to the `.snxprj` of `project_id` at `path`
    /// finished; `landed` when it reached the file. Each extension whose
    /// tracked data it changed receives a [`ProjectDataSaved`], once.
    pub(crate) fn notify_extension_data_saved(
        &mut self,
        project_id: ProjectId,
        path: &Path,
        bytes: &[u8],
        landed: bool,
    ) -> Task<Message> {
        notify_extension_data_saved(self, project_id, path, bytes, landed)
    }
}

fn note_extension_data_edit(app: &mut Signex, project_id: ProjectId, extension: &str) {
    let before = app
        .document_state
        .project_by_id(project_id)
        .and_then(|project| project.data.extensions.value(extension));
    app.extensions
        .data_saves
        .note_edit(project_id, extension, before);
}

fn notify_extension_data_saved(
    app: &mut Signex,
    project_id: ProjectId,
    path: &Path,
    bytes: &[u8],
    landed: bool,
) -> Task<Message> {
    let still_there = app
        .document_state
        .project_by_id(project_id)
        .is_some_and(|project| project.path == path);
    if !landed || !still_there || !app.extensions.data_saves.tracks_project(project_id) {
        return Task::none();
    }
    let Ok(written) = serde_json::from_slice::<Value>(bytes) else {
        return Task::none();
    };
    let changed = app.extensions.data_saves.take_saved(project_id, &written);
    let messages: Vec<ExtensionMsg> = changed
        .into_iter()
        .filter_map(|(extension, value)| {
            let owner = app.extensions.ids().find(|id| id.name() == extension)?;
            let saved = ProjectDataSaved {
                project: path.to_path_buf(),
                value,
            };
            Some(ExtensionMsg::new(owner.clone(), saved))
        })
        .collect();
    let told: Vec<Task<Message>> = messages
        .into_iter()
        .map(|message| app.route_extension_message(message))
        .collect();
    Task::batch(told)
}

#[cfg(test)]
#[path = "project_data_saved_tests.rs"]
mod tests;

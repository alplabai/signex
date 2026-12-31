//! The open sheets of a project, as the classes dialog lists their pairs.
//! The command `list_diff_pairs` is the core's (`app::state::reads`).

use std::path::Path;

use signex_types::schematic::SchematicSheet;

use crate::app::Signex;
use crate::app::state::ProjectId;

impl Signex {
    /// The open sheets of project `id`, by file name, in file-name order.
    pub(super) fn project_open_sheets(&self, id: ProjectId) -> Vec<(String, &SchematicSheet)> {
        let mut sheets: Vec<(String, &SchematicSheet)> = self
            .document_state
            .engines
            .iter()
            .filter(|(path, _)| {
                self.document_state
                    .document_project(path)
                    .is_some_and(|p| p.id == id)
            })
            .map(|(path, engine)| (file_name(path), engine.document()))
            .collect();
        sheets.sort_by(|a, b| a.0.cmp(&b.0));
        sheets
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "list_tests.rs"]
pub(in crate::app) mod tests;

//! The sheet a whole-project answer starts from, and what the answer says of
//! it: the declared root, or the first page of a project that declares none
//! (2027-01-01). Never the sheet that happens to be open, so the same project
//! gives the same answer in every window and run.

use std::path::PathBuf;

use serde_json::{Value, json};

use crate::app::core::project::paths::{project_pages, project_root_sheet_path};
use crate::app::state::LoadedProject;

/// The sheet the walk of a project starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StartPage {
    pub(crate) path: PathBuf,
    /// Whether the project declares it as its root sheet.
    pub(crate) is_declared: bool,
}

impl StartPage {
    /// `None` when `project` has neither a root sheet nor a page.
    pub(crate) fn of(project: &LoadedProject) -> Option<Self> {
        let declared = project_root_sheet_path(project);
        let is_declared = declared.is_some();
        let first = || project_pages(Some(project)).into_iter().next();
        let path = declared.or_else(first)?;
        Some(Self { path, is_declared })
    }

    /// Add `start_page` and `root_declared` to the object `answer`.
    pub(crate) fn note_in(&self, answer: &mut Value) {
        if let Value::Object(fields) = answer {
            let path = self.path.display().to_string();
            fields.insert("start_page".into(), json!(path));
            fields.insert("root_declared".into(), json!(self.is_declared));
        }
    }
}

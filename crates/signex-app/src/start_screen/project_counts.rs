//! The Projects page's "6 sheets · 1 board" (mockup row 1, #2696): each
//! listed project's file is read off the UI thread when the page opens, in
//! the words the Projects panel's card uses.

use std::path::PathBuf;

use signex_i18n::{I18n, ids, t};
use signex_types::project::ProjectData;

/// How many sheets and boards a project names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectCounts {
    pub sheets: usize,
    pub boards: usize,
}

impl ProjectCounts {
    /// The counts of a parsed project: its listed sheets (the root sheet
    /// alone when none are listed) and its board. A project names at most
    /// one board (`pcb_file`).
    pub fn of(data: &ProjectData) -> Self {
        let sheets = if data.sheets.is_empty() {
            usize::from(data.schematic_root.is_some())
        } else {
            data.sheets.len()
        };
        Self {
            sheets,
            boards: usize::from(data.pcb_file.is_some()),
        }
    }
}

/// "6 sheets · 1 board", "4 sheets", or nothing for a project with neither.
pub fn counts_label(i18n: &I18n, counts: ProjectCounts) -> String {
    let mut parts = Vec::new();
    if counts.sheets > 0 {
        parts.push(t!(i18n, ids::PANELS_PROJECTS_SHEETS, "count" => counts.sheets).into_string());
    }
    if counts.boards > 0 {
        parts.push(t!(i18n, ids::PANELS_PROJECTS_BOARDS, "count" => counts.boards).into_string());
    }
    parts.join(" · ")
}

/// The counts of each project file in `projects`; `None` for one that
/// cannot be read or parsed (missing on disk too). Blocking: run it on a
/// worker.
pub fn read_project_counts(projects: Vec<PathBuf>) -> Vec<(PathBuf, Option<ProjectCounts>)> {
    projects
        .into_iter()
        .map(|path| {
            let counts = signex_types::project::parse_project(&path)
                .ok()
                .map(|data| ProjectCounts::of(&data));
            (path, counts)
        })
        .collect()
}

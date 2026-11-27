//! Asking before cells run (mockup row 200; DECISIONS 2026-11-27, Q67): a
//! notebook from outside the project runs only after the person allows it,
//! and every project folder asks once, on its first run, since a project
//! someone sent is "inside its project" too. The answers are kept per
//! notebook and per project folder; a project folder's answer holds for
//! the cells it was given for ([`cells_hash`]), so cells that changed or
//! were added since (a pull, an unzip into the same folder) ask once more
//! (Caner, 2026-11-27, refining Q67).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::model::PythonCell;
use super::sandbox::is_inside;

/// The hash a project folder's answer is kept with: every cell's file and
/// Python source, in the order the notebook holds them. A label is not in
/// it, so the label Run writes (Q71) asks nothing new; any change to what
/// a cell runs does.
pub fn cells_hash(cells: &[PythonCell]) -> String {
    let mut digest = Sha256::new();
    for cell in cells {
        for part in [cell.file.as_str(), cell.source.as_str()] {
            digest.update((part.len() as u64).to_le_bytes());
            digest.update(part.as_bytes());
        }
    }
    digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A project folder's answer and the cells it was given for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ProjectAnswer {
    cells: String,
    allowed: bool,
}

/// Whether a notebook's cells may run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Trust {
    /// A notebook of the project, or one the person allowed.
    Trusted,
    /// A notebook from outside the project the person has not answered for.
    Unasked,
    /// The person said no for this notebook.
    Refused,
}

/// Which question a run waits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustQuestion {
    /// "This notebook is outside the project. Run its cells?" (Allow
    /// once, Always for this notebook, Don't run).
    Notebook,
    /// The project folder's first run: run the cells that came with it?
    Project,
}

/// The answers given for one session and not kept: Allow once and Don't
/// run, for the notebook's question and the project's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrustSession {
    pub notebook: Option<bool>,
    pub project: Option<bool>,
}

/// The answers given, by the notebook's and the project folder's absolute
/// path. The app keeps them with the person's preferences, never in a
/// project.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TrustAnswers {
    #[serde(default)]
    notebooks: BTreeMap<String, bool>,
    /// By folder; kept under its own key, so an answer kept before the
    /// cells' hash was (under `projects`) is not read and the folder asks.
    #[serde(default, rename = "project_cells")]
    projects: BTreeMap<String, ProjectAnswer>,
}

impl TrustAnswers {
    /// Whether the cells of the notebook at `notebook` (absolute) may run
    /// in the project at `project_root`, by the notebook alone: always for
    /// a notebook inside it, else the answer kept for it.
    pub fn trust(&self, notebook: &str, project_root: &str) -> Trust {
        if is_inside(notebook, project_root) {
            return Trust::Trusted;
        }
        answer(self.notebooks.get(notebook))
    }

    /// The project folder's answer to its first-run question, for the
    /// cells whose [`cells_hash`] is `cells`: unasked when the answer was
    /// given for other cells.
    pub fn project_trust(&self, project_root: &str, cells: &str) -> Trust {
        let kept = self
            .projects
            .get(project_root)
            .filter(|kept| kept.cells == cells)
            .map(|kept| &kept.allowed);
        answer(kept)
    }

    /// Whether a run may start, and the question to ask when it may not
    /// yet: the notebook's first, then the project folder's. A refusal of
    /// either is a refusal. An answer given for this session only
    /// (`session`: Allow once, Don't run) stands before a kept one.
    /// `cells` is the [`cells_hash`] of the cells the run would run.
    pub fn to_run(
        &self,
        notebook: &str,
        project_root: &str,
        cells: &str,
        session: TrustSession,
    ) -> (Trust, Option<TrustQuestion>) {
        let notebook_trust = session.notebook.map_or_else(
            || self.trust(notebook, project_root),
            |allowed| answer(Some(&allowed)),
        );
        match notebook_trust {
            Trust::Refused => return (Trust::Refused, None),
            Trust::Unasked => return (Trust::Unasked, Some(TrustQuestion::Notebook)),
            Trust::Trusted => {}
        }
        let project_trust = session.project.map_or_else(
            || self.project_trust(project_root, cells),
            |allowed| answer(Some(&allowed)),
        );
        match project_trust {
            Trust::Unasked => (Trust::Unasked, Some(TrustQuestion::Project)),
            other => (other, None),
        }
    }

    /// Keep the person's answer for the notebook at `notebook`.
    pub fn record(&mut self, notebook: &str, allowed: bool) {
        self.notebooks.insert(notebook.to_string(), allowed);
    }

    /// Keep the person's answer for the project folder `project_root` and
    /// the cells whose [`cells_hash`] is `cells`; it replaces the folder's
    /// answer for any other cells.
    pub fn record_project(&mut self, project_root: &str, cells: &str, allowed: bool) {
        let kept = ProjectAnswer {
            cells: cells.to_string(),
            allowed,
        };
        self.projects.insert(project_root.to_string(), kept);
    }

    /// Forget the answer for `notebook`, so the next run asks again.
    pub fn forget(&mut self, notebook: &str) {
        self.notebooks.remove(notebook);
    }

    /// Forget the answer for the project folder, so its next run asks.
    pub fn forget_project(&mut self, project_root: &str) {
        self.projects.remove(project_root);
    }
}

fn answer(kept: Option<&bool>) -> Trust {
    match kept {
        Some(true) => Trust::Trusted,
        Some(false) => Trust::Refused,
        None => Trust::Unasked,
    }
}

//! The project hint's recent documents (mockup row 2, #2696): the project's
//! [`MAX_RECENT_DOCUMENTS`] most recently edited sheets and board, newest
//! first. "Edited" is the file's modification time, read off the UI thread
//! each time the hint shows; nothing is stored.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use signex_types::project::ProjectData;

/// How many documents the hint lists.
pub const MAX_RECENT_DOCUMENTS: usize = 3;

/// Which kind code a recent document row shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecentDocumentKind {
    Schematic,
    Pcb,
}

impl RecentDocumentKind {
    /// The kind of the document file `path`, by its extension.
    pub fn of(path: &Path) -> Self {
        let is_pcb = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("snxpcb"));
        if is_pcb { Self::Pcb } else { Self::Schematic }
    }
}

/// One document of the hint's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentDocument {
    pub kind: RecentDocumentKind,
    pub path: PathBuf,
    /// When the file was last modified, in Unix seconds.
    pub modified: i64,
}

/// The recent documents of one project, as the hint holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentDocuments {
    /// The project file they belong to.
    pub project: PathBuf,
    /// `None` while the read runs.
    pub documents: Option<Vec<RecentDocument>>,
    /// The time the edited column is read against, stamped by `update`.
    pub read_at: DateTime<Utc>,
}

/// The document files `data` names (root sheet, sheets, board), resolved
/// against the folder of `project_file`, each once, in project order.
pub fn project_documents(project_file: &Path, data: &ProjectData) -> Vec<PathBuf> {
    let dir = project_file.parent().unwrap_or(Path::new("."));
    let names = data
        .schematic_root
        .iter()
        .map(String::as_str)
        .chain(data.sheets.iter().map(|sheet| sheet.filename.as_str()))
        .chain(data.pcb_file.iter().map(String::as_str));
    let mut out: Vec<PathBuf> = Vec::new();
    for name in names {
        let path = dir.join(name);
        if !out.contains(&path) {
            out.push(path);
        }
    }
    out
}

/// The newest [`MAX_RECENT_DOCUMENTS`] of `documents`; equal times keep
/// project order.
pub fn newest_documents(mut documents: Vec<RecentDocument>) -> Vec<RecentDocument> {
    documents.sort_by_key(|document| std::cmp::Reverse(document.modified));
    documents.truncate(MAX_RECENT_DOCUMENTS);
    documents
}

/// Each file of `paths` that is on disk, with its modification time.
/// Blocking: run it on a worker.
pub fn read_modified(paths: Vec<PathBuf>) -> Vec<RecentDocument> {
    paths
        .into_iter()
        .filter_map(|path| {
            let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
            let modified = DateTime::<Utc>::from(modified).timestamp();
            Some(RecentDocument {
                kind: RecentDocumentKind::of(&path),
                path,
                modified,
            })
        })
        .collect()
}

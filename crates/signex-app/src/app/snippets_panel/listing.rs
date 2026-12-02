//! The panel's read of the snippet folders: the entries `list_snippets`
//! lists, each with its summary read from its file. Blocking: run it off
//! the update thread.

use std::path::PathBuf;
use std::sync::Arc;

use signex_types::reuse::summary::{SnippetSummary, summarize};

use crate::project_thumbnail::Thumbnail;
use signex_types::reuse::{ReuseEntry, ReuseKind, ReuseScope};

/// One listed snippet and what its file holds.
#[derive(Debug, Clone, PartialEq)]
pub struct ListedSnippet {
    pub entry: ReuseEntry,
    /// The folder of its scope, for the file path the card shows.
    pub root: PathBuf,
    /// Its counts and thumbnail, or why its file could not be read. A file
    /// that cannot be read is still listed, as `list_snippets` lists it.
    pub summary: Arc<Result<SnippetSummary, String>>,
    /// The line art of its symbols and wires, drawn by the project tile's
    /// lowering; `None` when the file could not be read.
    pub art: Option<Arc<Thumbnail>>,
}

/// What a read of the snippet folders found.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SnippetListing {
    /// Sorted by scope, then name, as `list_snippets` answers.
    pub snippets: Vec<ListedSnippet>,
    /// Folders that could not be read, each with why.
    pub unreadable: Vec<String>,
}

/// The snippets of each `(scope, folder)`, read with their summaries.
pub(crate) fn read_listing(roots: &[(ReuseScope, PathBuf)]) -> SnippetListing {
    let listing = signex_types::reuse::list(roots, &[ReuseKind::Snippet]);
    let snippets = listing
        .of_kind(ReuseKind::Snippet)
        .map(|entry| {
            let root = roots
                .iter()
                .find(|(scope, _)| *scope == entry.scope)
                .map(|(_, root)| root.clone())
                .unwrap_or_default();
            let (summary, art) = match crate::app::project_sheets::load_sheet_file(&entry.file) {
                Ok(Some(sheet)) => (
                    Ok(summarize(&sheet)),
                    Some(Arc::new(crate::project_thumbnail::snapshot::sheet(&sheet))),
                ),
                Ok(None) => (Err("the file is gone".to_string()), None),
                Err(why) => (Err(why), None),
            };
            ListedSnippet {
                entry: entry.clone(),
                root,
                summary: Arc::new(summary),
                art,
            }
        })
        .collect();
    SnippetListing {
        snippets,
        unreadable: listing.unreadable,
    }
}

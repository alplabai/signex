//! The panel's read of the snippet folders: the entries `list_snippets`
//! lists, each with its summary read from its file. Blocking: run it off
//! the update thread.

use std::path::PathBuf;
use std::sync::Arc;

use signex_types::reuse::summary::{SnippetSummary, summarize};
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
            let summary = match crate::app::project_sheets::load_sheet_file(&entry.file) {
                Ok(Some(sheet)) => Ok(summarize(&sheet)),
                Ok(None) => Err("the file is gone".to_string()),
                Err(why) => Err(why),
            };
            ListedSnippet {
                entry: entry.clone(),
                root,
                summary: Arc::new(summary),
            }
        })
        .collect();
    SnippetListing {
        snippets,
        unreadable: listing.unreadable,
    }
}

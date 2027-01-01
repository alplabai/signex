//! One file held open under two spellings, on a volume that ignores case.

use std::path::{Path, PathBuf};

use super::document_kinds;
use crate::app::state::DocumentState;

/// How a kind compares two spellings of one of its files, so that one write
/// can stand for both.
pub(crate) trait SpellingTwins: Sync {
    /// The revision of the document held at `path`.
    fn revision(&self, docs: &DocumentState, path: &Path) -> Option<u64>;

    /// The text a save of the document held at `path` would write.
    fn text(&self, docs: &DocumentState, path: &Path) -> Option<String>;
}

/// The revision a spelling is pinned at; 0 for a document whose kind compares
/// no spellings.
pub(crate) fn spelling_revision(docs: &DocumentState, path: &Path) -> u64 {
    (comparing_kinds())
        .find_map(|twins| twins.revision(docs, path))
        .unwrap_or(0)
}

/// Is every one of the `held` spellings known to hold the same text?
pub(crate) fn spellings_agree(docs: &DocumentState, held: &[PathBuf]) -> bool {
    let text = |path: &PathBuf| comparing_kinds().find_map(|twins| twins.text(docs, path));
    let Some((first, others)) = held.split_first() else {
        return false;
    };
    let first = text(first);
    first.is_some() && others.iter().all(|path| text(path) == first)
}

fn comparing_kinds() -> impl Iterator<Item = &'static dyn SpellingTwins> {
    (document_kinds().into_iter()).filter_map(|kind| kind.spelling_twins())
}

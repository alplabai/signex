//! What was unsaved when a quit started waiting for the keyboard shortcuts
//! write (#3991). The main window stays usable during the wait, so when the
//! write saved the quit asks again only for an edit made after this mark: a
//! file that became unsaved, or one whose revision moved, a new unsaved
//! Component row, or a newly kept shortcuts draft. What was already unsaved
//! and unchanged was answered (Discard All) or there was nothing to answer,
//! so the quit does not ask about it again.

use std::collections::HashMap;
use std::path::PathBuf;

use crate::library::state::EditorAddress;

/// The unsaved work at one moment, with each file's revision.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuitWaitUnsaved {
    /// Each unsaved file and its revision (`None`: never changed since boot).
    pub(crate) files: HashMap<PathBuf, Option<u64>>,
    /// The Component rows with unsaved work.
    pub(crate) rows: Vec<EditorAddress>,
    /// A keyboard shortcuts draft kept from a failed write.
    pub(crate) keymap_draft: bool,
}

impl QuitWaitUnsaved {
    /// Whether `now` holds unsaved work this mark did not: a file not in it
    /// or at another revision, a row not in it, or a kept shortcuts draft it
    /// did not have. Work that went (saved, or discarded) is no change.
    pub(crate) fn changed_by(&self, now: &QuitWaitUnsaved) -> bool {
        let file_changed = (now.files.iter()).any(|(path, rev)| self.files.get(path) != Some(rev));
        let row_added = now.rows.iter().any(|row| !self.rows.contains(row));
        file_changed || row_added || (now.keymap_draft && !self.keymap_draft)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(entries: &[(&str, Option<u64>)]) -> QuitWaitUnsaved {
        QuitWaitUnsaved {
            files: (entries.iter())
                .map(|(path, rev)| (PathBuf::from(path), *rev))
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn the_same_unsaved_work_is_no_change() {
        let mark = files(&[("a.snxsch", Some(3)), ("b.snxsch", None)]);
        assert!(!mark.changed_by(&mark.clone()));
    }

    #[test]
    fn work_that_went_is_no_change() {
        let mark = files(&[("a.snxsch", Some(3)), ("b.snxsch", Some(4))]);
        assert!(!mark.changed_by(&files(&[("a.snxsch", Some(3))])));
    }

    #[test]
    fn a_newly_unsaved_file_is_a_change() {
        let mark = files(&[]);
        assert!(mark.changed_by(&files(&[("a.snxsch", Some(3))])));
    }

    #[test]
    fn a_moved_revision_is_a_change() {
        let mark = files(&[("a.snxsch", Some(3))]);
        assert!(mark.changed_by(&files(&[("a.snxsch", Some(9))])));
    }

    #[test]
    fn a_newly_kept_shortcuts_draft_is_a_change() {
        let mark = files(&[]);
        let now = QuitWaitUnsaved {
            keymap_draft: true,
            ..Default::default()
        };
        assert!(mark.changed_by(&now));
        assert!(!now.changed_by(&mark));
    }
}

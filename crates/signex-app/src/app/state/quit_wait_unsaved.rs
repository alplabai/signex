//! What was unsaved when a quit started waiting for the keyboard shortcuts
//! write (#3991). The main window stays usable during the wait, so when the
//! write saved the quit asks again only for an edit made after this mark: a
//! file that became unsaved, or one whose revision moved, a Component row
//! that became unsaved or whose work changed, a board sketch the board owes
//! that changed, or a newly kept shortcuts draft. What was already unsaved
//! and unchanged was answered (Discard All) or there was nothing to answer,
//! so the quit does not ask about it again. The Exit confirm keeps the same
//! mark of what it shows, for its Discard All (#3996), and the Close Project
//! and Close Library prompts one of what they list (#4561).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_library::{ComponentRow, SimModel};
use signex_sketch::SketchData;

use super::{DocumentState, UnsavedDocuments};
use crate::library::state::{EditorAddress, RowDraft};

/// The unsaved work at one moment, with each file's revision.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QuitWaitUnsaved {
    /// Each unsaved file and its revision (`None`: never changed since boot).
    pub(crate) files: HashMap<PathBuf, Option<u64>>,
    /// The Component rows with unsaved work, each with that work.
    pub(crate) rows: HashMap<EditorAddress, RowWork>,
    /// The sketch copy a board has not taken yet, when it owes one.
    pub(crate) owed_sketch: Option<SketchData>,
    /// A keyboard shortcuts draft kept from a failed write.
    pub(crate) keymap_draft: bool,
}

/// One Component row's unsaved work: its edit count, its working copy and
/// the text typed that has not parsed yet.
#[derive(Debug, Clone, PartialEq)]
pub struct RowWork {
    pub(crate) edit_epoch: u64,
    pub(crate) row: ComponentRow,
    pub(crate) sim: Option<SimModel>,
    pub(crate) typed: HashMap<String, String>,
}

impl RowWork {
    /// The work of `draft`, with the text `typed` into its view.
    pub(crate) fn of(draft: &RowDraft, typed: HashMap<String, String>) -> Self {
        Self {
            edit_epoch: draft.edit_epoch,
            row: draft.row.clone(),
            sim: draft.sim.clone(),
            typed,
        }
    }
}

impl QuitWaitUnsaved {
    /// Whether `now` holds unsaved work this mark did not: a file not in it
    /// or at another revision, a row not in it or with other work, an owed
    /// sketch other than its own, or a kept shortcuts draft it did not have.
    /// Work that went (saved, or discarded) is no change.
    pub(crate) fn changed_by(&self, now: &QuitWaitUnsaved) -> bool {
        let file_changed = (now.files.keys()).any(|path| self.file_changed_by(now, path));
        let row_changed = (now.rows.iter()).any(|(at, work)| self.rows.get(at) != Some(work));
        let sketch_changed = now.owed_sketch.is_some() && now.owed_sketch != self.owed_sketch;
        file_changed || row_changed || sketch_changed || (now.keymap_draft && !self.keymap_draft)
    }

    /// [`Self::changed_by`] for the file at `path` alone. A file this mark
    /// does not have counts as changed.
    pub(crate) fn file_changed_by(&self, now: &QuitWaitUnsaved, path: &Path) -> bool {
        (now.files.get(path)).is_some_and(|revision| self.files.get(path) != Some(revision))
    }

    /// Whether a prompt's Discard '<project>' asks again: one of the `files`
    /// it drops was edited since the prompt was marked (#4561). With no mark
    /// nothing says they are as shown, so it asks.
    pub(crate) fn is_any_edited_behind(mark: Option<Self>, now: &Self, files: &[PathBuf]) -> bool {
        let mark = mark.unwrap_or_default();
        files.iter().any(|path| mark.file_changed_by(now, path))
    }

    /// Whether anything is unsaved.
    pub(crate) fn is_empty(&self) -> bool {
        self.files.is_empty()
            && self.rows.is_empty()
            && self.owed_sketch.is_none()
            && !self.keymap_draft
    }

    /// Whether a quit asks again after its wait, which `mark` started. With
    /// no mark any unsaved work counts: the quit asks rather than lose it.
    pub(crate) fn is_edited_in_wait(mark: Option<Self>, now: &Self) -> bool {
        mark.map_or_else(|| !now.is_empty(), |mark| mark.changed_by(now))
    }

    /// Whether work the Exit prompt showed was edited behind it. With no mark
    /// (a prompt no quit request opened) none is known to be, and the check
    /// of the lists it showed stands alone; `now` is not asked for then.
    pub(crate) fn is_edited_behind_prompt(mark: Option<Self>, now: impl FnOnce() -> Self) -> bool {
        mark.is_some_and(|mark| mark.changed_by(&now()))
    }
}

impl DocumentState {
    /// The files of `unsaved`, each at its revision now. The rows' work and
    /// the sketch a board owes are the kinds' to add
    /// (`DocumentKind::mark_unsaved`).
    pub(crate) fn unsaved_mark(
        &self,
        unsaved: &UnsavedDocuments,
        keymap_draft: bool,
    ) -> QuitWaitUnsaved {
        QuitWaitUnsaved {
            files: (unsaved.files.iter())
                .map(|path| (path.clone(), self.document_revision(path)))
                .collect(),
            keymap_draft,
            ..Default::default()
        }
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

    /// Discard '<project>' looks only at the files it drops, and asks with no
    /// mark (#4561).
    #[test]
    fn a_discard_of_some_files_asks_only_for_an_edit_of_those() {
        let mark = files(&[("p.snxprj", Some(3)), ("a.snxsch", Some(4))]);
        let now = files(&[("p.snxprj", Some(3)), ("a.snxsch", Some(9))]);
        let asks = |mark: Option<&QuitWaitUnsaved>, path: &str| {
            QuitWaitUnsaved::is_any_edited_behind(mark.cloned(), &now, &[PathBuf::from(path)])
        };
        assert!(!asks(Some(&mark), "p.snxprj"));
        assert!(asks(Some(&mark), "a.snxsch"));
        assert!(asks(None, "p.snxprj"));
        assert!(!asks(Some(&mark), "saved.snxprj"));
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

    fn one_row(at: &EditorAddress, work: RowWork) -> QuitWaitUnsaved {
        QuitWaitUnsaved {
            rows: HashMap::from([(at.clone(), work)]),
            ..Default::default()
        }
    }

    fn row_work() -> RowWork {
        RowWork {
            edit_epoch: 4,
            row: crate::library::component_preview::test_row(),
            sim: None,
            typed: HashMap::new(),
        }
    }

    fn address() -> EditorAddress {
        let row = signex_library::RowId::new();
        EditorAddress::new(PathBuf::from("lib"), "parts".to_string(), row)
    }

    #[test]
    fn an_unchanged_unsaved_row_is_no_change() {
        let at = address();
        let mark = one_row(&at, row_work());
        assert!(!mark.changed_by(&mark.clone()));
        assert!(!mark.changed_by(&QuitWaitUnsaved::default()));
    }

    #[test]
    fn a_further_edit_to_an_unsaved_row_is_a_change() {
        let at = address();
        let mark = one_row(&at, row_work());
        let mut edited = row_work();
        edited.row = mark.rows[&at].row.clone();
        edited.row.description = "100 nF".to_string();
        assert!(mark.changed_by(&one_row(&at, edited)));
        let mut typed = mark.rows[&at].clone();
        typed.typed.insert("value".to_string(), "4.7".to_string());
        assert!(mark.changed_by(&one_row(&at, typed)));
        let mut counted = mark.rows[&at].clone();
        counted.edit_epoch += 1;
        assert!(mark.changed_by(&one_row(&at, counted)));
    }

    fn owing(sketch: SketchData) -> QuitWaitUnsaved {
        QuitWaitUnsaved {
            owed_sketch: Some(sketch),
            ..Default::default()
        }
    }

    #[test]
    fn a_further_edit_to_an_owed_sketch_is_a_change() {
        let mark = owing(SketchData::default());
        assert!(!mark.changed_by(&mark.clone()));
        assert!(!mark.changed_by(&QuitWaitUnsaved::default()));
        let edited = SketchData {
            baked_kinds: vec!["pads".to_string()],
            ..Default::default()
        };
        assert!(mark.changed_by(&owing(edited)));
    }
}

//! The document lease hook (#3076): an installed extension is asked before a
//! document is edited, undone or redone, and can refuse with a reason (the
//! document being held elsewhere, say). A refused edit changes nothing; the
//! editor shows the reason. Saving is never asked about. The edit paths that
//! ask are listed in `docs/EXTENSION_API.md`, "Document lease hook".

use std::collections::HashMap;
use std::path::Path;

use signex_i18n_ids::Translatable;

use super::{ExtensionHost, ExtensionId};

/// What is about to happen to a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditKind {
    /// An edit: a command, a drag, a typed value, a run over several
    /// documents, an agent's or the command line's edit.
    Edit,
    /// An undo step.
    Undo,
    /// A redo step.
    Redo,
}

/// Who makes the edit (#3688): the class the request's provenance records
/// for it, so a hook can treat the person, the command line and an agent
/// differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditSubject {
    /// The person at the window: a click, a key, a menu or the palette.
    Person,
    /// A headless `signex-cli` run. `pid` is its process, when known.
    CommandLine { pid: Option<u32> },
    /// Any client of the agent socket, `signex-cli --attach` included.
    /// `pid` is the process that asked, when known.
    Agent { pid: Option<u32> },
}

/// The edit an extension's lease hook is asked about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct EditRequest<'a> {
    /// The document's path: a schematic sheet, a board, a symbol or
    /// footprint file, a library (`.snxlib`) or a project file (`.snxprj`).
    pub document: &'a Path,
    /// What is about to happen to it.
    pub kind: EditKind,
    /// Who is making the edit.
    pub subject: EditSubject,
}

impl<'a> EditRequest<'a> {
    /// `kind` of `document`, recorded as made by [`EditSubject::Person`]:
    /// the constructor of API version 1 before the subject existed. Use
    /// [`Self::by`] to name who makes the edit.
    pub fn new(document: &'a Path, kind: EditKind) -> Self {
        Self::by(document, kind, EditSubject::Person)
    }

    /// `kind` of `document` by `subject`.
    pub fn by(document: &'a Path, kind: EditKind, subject: EditSubject) -> Self {
        Self {
            document,
            kind,
            subject,
        }
    }
}

/// A lease hook's refusal: why the document cannot be edited now. The reason
/// is a message of the extension's own `.ftl` files, or verbatim text.
#[derive(Debug, Clone, PartialEq)]
pub struct LeaseRefused {
    /// The sentence the editor shows after the file name.
    pub reason: Translatable,
}

impl LeaseRefused {
    /// A refusal for `reason`.
    pub fn new(reason: Translatable) -> Self {
        Self { reason }
    }
}

/// The refusals already shown in Messages, by document key (the key every
/// spelling of one file shares, `DocumentState::document_path_key`), so a
/// drag refused on every step logs one line. A granted edit of the document
/// re-arms it, and so does clearing Messages: a refusal is never silent while
/// no line of it is shown.
#[derive(Debug, Default)]
pub(crate) struct LeaseNotes {
    shown: HashMap<String, Shown>,
}

/// The refusal line last logged for a document and its Messages entry id.
#[derive(Debug)]
struct Shown {
    line: String,
    entry: Option<u64>,
}

impl LeaseNotes {
    /// Whether `line` for the document `key` must be logged: it is not the
    /// line last shown for that document, or Messages was cleared past it
    /// (`cleared_through`, the Clear button's entry id).
    pub(crate) fn should_show(&self, key: &str, line: &str, cleared_through: Option<u64>) -> bool {
        let Some(shown) = self.shown.get(key) else {
            return true;
        };
        let hidden = match (shown.entry, cleared_through) {
            (Some(entry), Some(cleared)) => entry <= cleared,
            _ => false,
        };
        shown.line != line || hidden
    }

    /// `line` for the document `key` was logged as the Messages entry
    /// `entry`.
    pub(crate) fn shown(&mut self, key: &str, line: &str, entry: Option<u64>) {
        let shown = Shown {
            line: line.to_owned(),
            entry,
        };
        self.shown.insert(key.to_owned(), shown);
    }

    /// An edit of the document `key` was granted: its next refusal is shown
    /// again.
    pub(crate) fn granted(&mut self, key: &str) {
        if !self.shown.is_empty() {
            self.shown.remove(key);
        }
    }
}

impl ExtensionHost {
    /// Ask each installed extension's lease hook, in install order, about
    /// `request`: the first refusal and the extension that made it. `None`
    /// when every hook grants it, and always when none is installed.
    pub(crate) fn lease_refusal(
        &self,
        request: &EditRequest<'_>,
    ) -> Option<(&ExtensionId, LeaseRefused)> {
        self.installed.iter().find_map(|entry| {
            entry
                .extension
                .document_lease(request)
                .err()
                .map(|refused| (&entry.id, refused))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::LeaseNotes;

    /// `should_show`, and `shown` (as entry `entry`) when it says so.
    fn note(notes: &mut LeaseNotes, line: &str, entry: u64, cleared: Option<u64>) -> bool {
        let key = "/w/lease/top.snxsch";
        let show = notes.should_show(key, line, cleared);
        if show {
            notes.shown(key, line, Some(entry));
        }
        show
    }

    #[test]
    fn a_refusal_is_logged_once_until_an_edit_is_granted_again() {
        let mut notes = LeaseNotes::default();
        let key = "/w/lease/top.snxsch";
        assert!(note(&mut notes, "a", 1, None));
        assert!(!note(&mut notes, "a", 2, None), "the same line once");
        assert!(note(&mut notes, "b", 3, None), "a new reason is shown");
        notes.granted(key);
        assert!(note(&mut notes, "b", 4, None), "re-armed by a granted edit");
    }

    #[test]
    fn clearing_messages_past_the_shown_line_shows_the_refusal_again() {
        let mut notes = LeaseNotes::default();
        assert!(note(&mut notes, "a", 5, None));
        assert!(!note(&mut notes, "a", 6, Some(4)), "still shown");
        assert!(note(&mut notes, "a", 7, Some(5)), "cleared: shown again");
        assert!(!note(&mut notes, "a", 8, Some(5)), "and once more only");
    }
}

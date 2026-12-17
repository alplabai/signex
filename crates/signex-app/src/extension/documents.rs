//! Read-only access to the open documents for an extension view (#3891). A
//! GUI adapter: it stays out of `app/core/` (ADR-0006).
//!
//! A view reads an open document by its id and gets the data
//! `read_document` answers with, borrowed, and the document's revision.
//! Nothing is run as a command: no Command Log row, no agent connection,
//! no file or network IO. The reader holds a shared borrow of the model and
//! has no method that changes anything. Rules: `docs/EXTENSION_API.md`,
//! "Reading open documents".

use signex_types::document_id::DocumentId;

use super::DocumentKind;
use crate::app::Signex;
pub use crate::app::document_ids::DocumentContent;
use crate::app::document_ids::DocumentTarget;

/// What a view reads the open documents through: `ViewContext::documents`.
/// `Copy`, and it borrows the model shared, so it cannot change a document.
/// A view drawn where the host hands no model in reads nothing.
#[derive(Clone, Copy, Default)]
pub struct DocumentReader<'a> {
    app: Option<&'a Signex>,
}

/// One open document as a view reads it: its id, kind, revision and data.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct DocumentSnapshot<'a> {
    /// The id it was read by.
    pub id: DocumentId,
    /// What it is.
    pub kind: DocumentKind,
    /// The change counter `read_document` reports: a sheet's or a board's
    /// revision, which moves with every committed edit, undo and redo.
    /// `None` for the other kinds, whose data a view reads again each draw.
    pub revision: Option<u64>,
    /// The data, borrowed for as long as the view is drawn.
    pub content: DocumentContent<'a>,
}

impl<'a> DocumentReader<'a> {
    /// A reader over `app`'s open documents.
    pub(crate) fn of(app: &'a Signex) -> Self {
        Self { app: Some(app) }
    }

    /// The open document `id`, as it is now. `None` when no open document
    /// has that id, or it holds no data to read (a component row, a block
    /// diagram, a board a project names that is not open). Each call lists
    /// the open documents again, so read the ids a view shows, not all.
    pub fn read(&self, id: DocumentId) -> Option<DocumentSnapshot<'a>> {
        let app = self.app?;
        let entry = app.entry_named(app.all_document_entries(), &DocumentTarget::Id(id))?;
        let key = entry.key.as_ref().filter(|_| entry.loaded)?;
        let content = app.held_document_content(key).ok()?;
        Some(DocumentSnapshot {
            id,
            kind: entry.kind,
            revision: app.document_revision(&entry),
            content,
        })
    }

    /// The revision of the open document `id`, without its data: a view
    /// compares it with the one it last read to know whether to read again.
    pub fn revision(&self, id: DocumentId) -> Option<u64> {
        self.read(id)?.revision
    }
}

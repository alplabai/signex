//! What the router tells a core command or query besides its operands (ADR-0006,
//! "Call context and origin").

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use signex_commands::catalog::InstalledCatalog;
use signex_types::object_id::IdSource;
use uuid::Uuid;

use crate::app::core::document_key::DocumentKey;
use crate::app::core::save_refusal::LibraryRefusal;

/// The call a core command plans for, or a core query answers.
///
/// A command's call names the document it acts on. A query's has no such
/// document and is a `CallContext<()>`: a handler of one never takes the
/// other's.
#[derive(Debug)]
pub(crate) struct CallContext<Target = PathBuf> {
    /// The document the edit acts on.
    pub(crate) target: Target,
    /// The sheet a schematic edit acts on when the call names no `document`:
    /// the sheet in view, or the one an edit list runs on. The router fills it
    /// in for every command without a `document`, whatever the command edits;
    /// only the schematic edits read it. `None` for a command that names a
    /// document, with no schematic in view, and for a query.
    pub(crate) implied_sheet: Option<PathBuf>,
    /// Only the documents of an open project are listed (an agent's request,
    /// #1924).
    pub(crate) project_documents_only: bool,
    /// The documents shown in a window of their own.
    pub(crate) in_own_window: Vec<PathBuf>,
    /// What a person is in the middle of on the sheet a command acts on, in
    /// the words that refuse it. `None` when that person runs the command.
    pub(crate) person_busy: Option<String>,
    /// Where a command that creates objects takes their ids from.
    pub(crate) ids: CallIds,
    /// The catalog rows the app was built with, for a query that answers
    /// about a command (`describe`).
    pub(crate) catalog: Arc<InstalledCatalog>,
    /// The held symbols, footprints and rows whose library takes no save of
    /// them. The router fills it in for a query that asks
    /// (`CoreQuery::asks_libraries`) and leaves it empty for every other
    /// call. It goes away once the core holds the open libraries.
    pub(crate) library_refusals: HashMap<DocumentKey, LibraryRefusal>,
}

impl<Target> CallContext<Target> {
    /// Does a client of the agent socket ask? Its answer names no installed
    /// extension's command. A window and a headless run are not such clients.
    pub(crate) const fn is_from_a_client(&self) -> bool {
        self.project_documents_only
    }
}

/// The id source the shell hands over with a call. A handler holds the call
/// by reference, so it draws through `&CallIds`.
pub(crate) struct CallIds(RefCell<Box<dyn IdSource>>);

impl CallIds {
    pub(crate) fn new(source: impl IdSource + 'static) -> Self {
        Self(RefCell::new(Box::new(source)))
    }
}

impl IdSource for &CallIds {
    fn next_id(&mut self) -> Uuid {
        self.0.borrow_mut().next_id()
    }
}

impl fmt::Debug for CallIds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CallIds")
    }
}

#[cfg(test)]
mod tests {
    use signex_types::object_id::SequentialIds;

    use super::*;

    #[test]
    fn a_call_draws_the_next_ids_of_the_source_it_was_given() {
        let ids = CallIds::new(SequentialIds::default());
        let mut expected = SequentialIds::default();
        assert_eq!((&ids).next_id(), expected.next_id());
        assert_eq!((&ids).next_id(), expected.next_id());
    }
}

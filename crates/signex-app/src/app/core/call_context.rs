//! What the router tells a core command or query besides its operands (ADR-0006,
//! "Call context and origin").

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use super::paste_numbering::PasteFacts;
use crate::app::core::document_key::DocumentKey;
use crate::app::core::save_refusal::LibraryRefusal;
use signex_commands::catalog::InstalledCatalog;
use signex_engine::AppliedStep;
use signex_types::object_id::IdSource;
use signex_types::project::{EditStamp, RuleProfile};
use signex_types::schematic::InstancePath;
use uuid::Uuid;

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
    /// The steps of the board sketch being drawn, for a query that lists them
    /// (`CoreQuery::told_sketch_steps`); `None` for every other call.
    pub(crate) sketch_steps: Option<SketchSteps>,
    /// What the sheet in view says of its designators, for a command that
    /// sets one there. `None` when the command acts on another sheet.
    pub(crate) shown_designators: Option<ShownDesignators>,
    /// Where a command that creates objects takes their ids from.
    pub(crate) ids: CallIds,
    /// The held symbols, footprints and rows whose library takes no save of
    /// them. The router fills it in for a query that asks
    /// (`CoreQuery::asks_libraries`) and leaves it empty for every other
    /// call. It goes away once the core holds the open libraries.
    pub(crate) library_refusals: HashMap<DocumentKey, LibraryRefusal>,
    /// The rule profiles of this machine that hold DRC rules, for the command
    /// and the query that take one as a preset. `None` while the library was
    /// never read, and for every other call. It goes away once the core holds
    /// the library.
    pub(crate) rule_profiles: Option<Vec<RuleProfile>>,
    /// The day and the person an edit is stamped with, where a document
    /// keeps them (an item of the design checklist).
    pub(crate) stamp: EditStamp,
    /// The catalog rows the app was built with, for a query that answers
    /// about a command (`describe`).
    pub(crate) catalog: Arc<InstalledCatalog>,
    /// The names of the last net index built for the project the command
    /// names. The router fills it in only for the commands that note a name
    /// they do not find (`not_found_in_open_sheets`); empty for the others,
    /// without an index, and for a query.
    pub(crate) indexed_names: IndexedNames,
    /// The keys of the sheets above the one a command acts on, in the
    /// hierarchy a window already holds for it. The router fills it in only
    /// for the commands that place a sheet symbol, which refuse a loop also on
    /// a sheet no project owns yet; empty for the others.
    pub(crate) sheets_above: HashSet<String>,
    /// The pitch of the grid in view, which the centre of a file's content
    /// snaps to. The router fills it in only for the commands that place a
    /// file's content; 0 for the others.
    pub(crate) view_grid_mm: f64,
    /// How the window numbers the parts of a paste. The router fills it in
    /// only for the commands that place a file with parts; the saved
    /// preference and no numbers read for the others.
    pub(crate) paste: PasteFacts,
    /// Where the snippets of a scope are kept when the edited sheet's project
    /// does not say it. The router fills it in only for `place_snippet`.
    pub(crate) reuse_folders: ReuseFolders,
    /// The board in view. The router fills it in only for the DXF imports
    /// that name no `document`; `None` for the others.
    pub(crate) implied_board: Option<PathBuf>,
    /// The open sheet with the schematic part of the component a pin or gate
    /// swap names. The router fills it in only for those two commands.
    pub(crate) linked_sheet: Option<LinkedSheet>,
    /// A view of the person's runs the command, which says a refusal itself.
    pub(crate) from_view: bool,
}

/// The open sheet that holds a board component's schematic part. Of several
/// sheets with the part, the hierarchy a window shows says which one.
#[derive(Debug)]
pub(crate) struct LinkedSheet {
    pub(crate) path: PathBuf,
    /// The unit of the part found there.
    pub(crate) unit: Uuid,
    /// Why an extension's lease refuses an edit of the sheet, if it does.
    pub(crate) held: Option<String>,
}

/// The folders snippets and templates are kept under, as the shell knows
/// them.
#[derive(Debug, Default)]
pub(crate) struct ReuseFolders {
    /// The user's library folder; `None` when this machine has none.
    pub(crate) library: Option<PathBuf>,
    /// The folder of the project in view.
    pub(crate) project_in_view: Option<PathBuf>,
}

/// The net names and part designators of a project net index, which the shell
/// builds. The index may be old: the names feed a note, never a refusal.
#[derive(Debug, Default)]
pub(crate) struct IndexedNames {
    pub(crate) nets: BTreeSet<String>,
    pub(crate) parts: BTreeSet<String>,
}

/// The applied undo steps of the working copy of a board's sketch, which the
/// window holds and not the document.
#[derive(Debug)]
pub(crate) struct SketchSteps {
    pub(crate) board: PathBuf,
    pub(crate) steps: Vec<AppliedStep>,
}

impl<Target> CallContext<Target> {
    /// Does a client of the agent socket ask? Its answer names no installed
    /// extension's command. A window and a headless run are not such clients.
    pub(crate) const fn is_from_a_client(&self) -> bool {
        self.project_documents_only
    }
}

/// Whose designators the sheet in view shows. The window picks the placement
/// of a sheet placed more than once, and reads the project's hierarchy.
#[derive(Debug, Clone)]
pub(crate) struct ShownDesignators {
    /// The placement shown; `None` when the shared reference is.
    pub(crate) placement: Option<InstancePath>,
    /// The sheet is known to be placed once at most, in every open project.
    pub(crate) known_single: bool,
    /// Why no designator may be written, when it is not known which
    /// placement is shown.
    pub(crate) write_refusal: Option<&'static str>,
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

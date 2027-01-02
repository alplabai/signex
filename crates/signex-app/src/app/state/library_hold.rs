//! What a library's rename, delete or writes hold back (ADR-0006), as core operations of
//! [`DocumentState`]: a save or an edit inside a library being deleted, and
//! the rename or delete of a library still written to. What the library
//! state and the lease hook say comes in as an answer. The shell's side is
//! `dispatch/library/rename_guard.rs`, which words the refusals.

use std::path::{Path, PathBuf};

use super::scope::path_is_under;
use super::{CaseFold, DocumentState, StepLease};
use crate::app::path_ops::PathOpKind;

/// Why an edit, an undo or a redo inside a library may not apply now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LibraryHold {
    /// The delete would discard it.
    BeingDeleted,
    /// The lease hook refused it; the caller has the line to show.
    Leased,
}

/// What the library state knows to write into libraries off the update loop.
pub(crate) struct LibraryWrites<'a> {
    /// Roots with a library edit that has not finished.
    pub queued: Vec<PathBuf>,
    /// Roots a "Commit now" runs in.
    pub committing: Vec<&'a Path>,
    /// A stock copy runs. Its target is not tracked, so it may be any library.
    pub is_stock_copied: bool,
}

impl DocumentState {
    /// Whether the library over `path` is being deleted. A rename does not
    /// count: a dirty draft moves to the new path with its library. Only a
    /// delete discards it. A save asks this alone, never a lease (#3076).
    pub(crate) fn is_library_being_deleted(&self, path: &Path) -> bool {
        let ops = &self.pending_path_ops;
        let over = ops.blocking_write(path);
        ops.library_rename_running() && over.is_some_and(|op| op.kind == PathOpKind::Delete)
    }

    /// What holds back an edit, an undo or a redo of the document at `path`.
    /// `ask_lease` is called only when its library is not being deleted.
    pub(crate) fn library_edit_hold(
        &self,
        path: &Path,
        ask_lease: impl FnOnce() -> StepLease,
    ) -> Option<LibraryHold> {
        if self.is_library_being_deleted(path) {
            return Some(LibraryHold::BeingDeleted);
        }
        ask_lease().is_held().then_some(LibraryHold::Leased)
    }

    /// Whether the library at `root` is still written to, so a rename or a
    /// delete of it waits. Any stock copy counts for every library; a `root`
    /// that is no library is never held. Roots are compared under `fold`.
    pub(crate) fn is_library_written(
        &self,
        root: &Path,
        fold: CaseFold,
        writes: &LibraryWrites<'_>,
    ) -> bool {
        let is_library = root
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("snxlib"));
        let is_under_root = |written: &Path| path_is_under(written, root, fold);
        is_library
            && (writes.queued.iter().any(|written| is_under_root(written))
                || self.document_saves.is_saving(root)
                || writes.committing.iter().any(|root| is_under_root(root))
                || writes.is_stock_copied)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Signex;

    const LIBRARY: &str = "/w/a.snxlib";
    const SYMBOL: &str = "/w/a.snxlib/symbols/r.snxsym";

    fn during(kind: PathOpKind, root: &str) -> DocumentState {
        let mut docs = Signex::new().0.document_state;
        let ops = &mut docs.pending_path_ops;
        ops.begin(kind, vec![root.into()], CaseFold::PRESERVE);
        docs
    }

    fn held(docs: &DocumentState, lease: StepLease) -> Option<LibraryHold> {
        docs.library_edit_hold(Path::new(SYMBOL), || lease)
    }

    #[test]
    fn a_delete_of_the_library_is_named_and_its_lease_is_not_asked() {
        let docs = during(PathOpKind::Delete, LIBRARY);
        assert!(docs.is_library_being_deleted(Path::new(SYMBOL)));
        let hold = docs.library_edit_hold(Path::new(SYMBOL), || {
            panic!("the lease hook is asked about an edit already refused")
        });
        assert_eq!(hold, Some(LibraryHold::BeingDeleted));
    }

    #[test]
    fn a_rename_of_the_library_and_a_delete_of_another_leave_only_the_lease() {
        let renamed = during(PathOpKind::RenameLibrary, LIBRARY);
        let other = during(PathOpKind::Delete, "/w/b.snxlib");
        for docs in [renamed, other] {
            assert!(!docs.is_library_being_deleted(Path::new(SYMBOL)));
            assert_eq!(held(&docs, StepLease::Granted), None);
            let leased = held(&docs, StepLease::Held);
            assert_eq!(leased, Some(LibraryHold::Leased));
        }
    }

    fn nothing_written() -> LibraryWrites<'static> {
        LibraryWrites {
            queued: Vec::new(),
            committing: Vec::new(),
            is_stock_copied: false,
        }
    }

    #[test]
    fn a_commit_at_a_case_variant_of_the_root_counts_only_when_folding() {
        let docs = Signex::new().0.document_state;
        let writes = LibraryWrites {
            committing: vec![Path::new("/w/alpha.snxlib")],
            ..nothing_written()
        };
        let written = |root: &str, fold| docs.is_library_written(Path::new(root), fold, &writes);
        assert!(written("/w/ALPHA.snxlib", CaseFold::FOLD));
        assert!(!written("/w/ALPHA.snxlib", CaseFold::PRESERVE));
        assert!(!written("/w/beta.snxlib", CaseFold::FOLD));
    }

    #[test]
    fn a_queued_edit_holds_its_library_and_a_stock_copy_every_library() {
        let docs = Signex::new().0.document_state;
        let written = |root: &str, writes: &LibraryWrites<'_>| {
            docs.is_library_written(Path::new(root), CaseFold::PRESERVE, writes)
        };
        let queued = LibraryWrites {
            queued: vec![LIBRARY.into()],
            ..nothing_written()
        };
        assert!(written(LIBRARY, &queued));
        assert!(!written("/w/b.snxlib", &queued));
        let copied = LibraryWrites {
            is_stock_copied: true,
            ..nothing_written()
        };
        assert!(written(LIBRARY, &copied) && written("/w/b.snxlib", &copied));
        assert!(!written("/w/a.snxsch", &copied), "not a library");
        assert!(!written(LIBRARY, &nothing_written()));
    }
}

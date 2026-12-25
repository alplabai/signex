//! What each kind of document does at the boundaries of the app (ADR-0006,
//! "Stage C", slice 6). Boundary code asks [`document_kinds`] and names no
//! kind; a new kind is one line in [`KINDS`] and one [`OpenDocumentKind`].
//!
//! The trait has no default methods: a kind that skips a boundary says so in
//! its own file. The hooks that start IO still take the whole app and answer
//! iced tasks, as the handlers they call do; they lift into the core with
//! `DocumentState`, once those handlers answer effects.
//!
//! Not to be confused with `document_ids::DocumentKind`, the extension API's
//! list of file kinds.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::DocumentState;
use crate::app::{Message, Signex, TabKind};

mod block_diagram;
mod board;
mod output_job;
mod primitives;
mod project;
mod project_pages;
mod row;
mod sheet;

/// One kind of document, at each boundary.
pub(crate) trait OpenDocumentKind: Sync {
    /// Is the document at `path` held, open or parked, as this kind? At most
    /// one kind answers yes, so the order of the kinds does not matter.
    fn holds(&self, app: &Signex, path: &Path) -> bool;

    /// Does a tab of `tab`'s kind show a document of this kind, itself or as
    /// one of its pages?
    fn shows(&self, tab: &TabKind) -> bool;

    /// Save All, and every save before a close or quit: start the write of
    /// the document held at `path`. `None` when there is nothing to start.
    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>>;

    /// `save_document` on a path, as the subject of the running command.
    fn begin_path_save(&self, app: &mut Signex, path: &Path) -> anyhow::Result<Task<Message>>;

    /// Ctrl+S on a tab this kind shows, whose path is `path`. The kind
    /// refuses it while a rename or a restore of the file runs.
    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
    ) -> anyhow::Result<Task<Message>>;

    /// The save error the document at `path` keeps itself, which Save All
    /// names when the save records hold none.
    fn save_error(&self, app: &Signex, path: &Path) -> Option<String>;

    /// The held paths another spelling of which is the same file on a volume
    /// that ignores case, so that one save never overwrites the other's edits.
    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf>;
}

/// The registry: one line per kind.
static KINDS: [&dyn OpenDocumentKind; 10] = [
    &output_job::OutputJobKind,
    &project_pages::NotebookKind,
    &project_pages::DesignReportKind,
    &sheet::SheetKind,
    &board::BoardKind,
    &primitives::SymbolKind,
    &primitives::FootprintKind,
    &block_diagram::BlockDiagramKind,
    &project::ProjectKind,
    &row::RowKind,
];

/// Every kind of document.
#[cfg(not(test))]
pub(crate) fn document_kinds() -> [&'static dyn OpenDocumentKind; 10] {
    KINDS
}

/// Every kind of document, in the order [`in_reverse_order`] asked for.
#[cfg(test)]
pub(crate) fn document_kinds() -> [&'static dyn OpenDocumentKind; 10] {
    let mut kinds = KINDS;
    if REVERSED.get() {
        kinds.reverse();
    }
    kinds
}

#[cfg(test)]
thread_local! {
    static REVERSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `check` with the kinds registered the other way round.
#[cfg(test)]
pub(crate) fn in_reverse_order(check: impl FnOnce()) {
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            REVERSED.set(false);
        }
    }
    let _restore = Restore;
    REVERSED.set(true);
    check();
}

/// The kind that holds the document at `path`.
pub(crate) fn document_kind_at(app: &Signex, path: &Path) -> Option<&'static dyn OpenDocumentKind> {
    document_kinds()
        .into_iter()
        .find(|kind| kind.holds(app, path))
}

/// The kind a tab of `tab`'s kind shows; `None` for a Library Browser and a
/// Gerber Viewer, which show no document.
pub(crate) fn document_kind_shown(tab: &TabKind) -> Option<&'static dyn OpenDocumentKind> {
    document_kinds().into_iter().find(|kind| kind.shows(tab))
}

/// Save All's refusal of a file it cannot write.
pub(crate) fn not_saved_automatically() -> anyhow::Error {
    anyhow::anyhow!(
        "no open editor, engine, or project backs this file — it can't be saved automatically"
    )
}

/// The refusal of a save by path.
pub(crate) fn not_saved_by_path() -> anyhow::Error {
    anyhow::anyhow!("no open editor, engine or project backs this file, so it cannot be saved")
}

//! The edit paths' side of the document lease hook (#3076): each asks
//! [`Signex::refuse_if_leased`] before it changes a document. The
//! list of paths is in `docs/EXTENSION_API.md`, "Document lease hook".

use std::path::{Path, PathBuf};

use signex_i18n::{I18n, Translatable, ids};

use crate::app::{DocumentState, Signex};
use crate::extension::{EditKind, EditRequest, ExtensionHost};
use crate::library::LibraryState;

/// The lease hook apart from the open documents, so a core operation can have
/// it asked while it changes them.
pub(crate) struct LeaseHook<'app> {
    extensions: &'app ExtensionHost,
    library: &'app LibraryState,
    i18n: &'app I18n,
}

impl<'app> LeaseHook<'app> {
    pub(crate) fn new(
        extensions: &'app ExtensionHost,
        library: &'app LibraryState,
        i18n: &'app I18n,
    ) -> Self {
        Self {
            extensions,
            library,
            i18n,
        }
    }

    /// The refusal line of `kind` of `path`, one of `docs`, and the refusing
    /// extension's name.
    pub(crate) fn lease_refusal_line(
        &self,
        docs: &DocumentState,
        path: &Path,
        kind: EditKind,
    ) -> Option<(String, String)> {
        if self.extensions.is_empty() {
            return None;
        }
        let spelling = self.spelling(docs, path);
        let path = spelling.as_path();
        let request = EditRequest::new(path, kind);
        let (owner, refused) = self.extensions.lease_refusal(&request)?;
        let file = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let line = Translatable::new(ids::NOTICE_EDIT_LEASE_REFUSED)
            .arg("file", file)
            .arg("reason", refused.reason)
            .render(self.i18n);
        Some((owner.name().to_owned(), line))
    }

    /// The one spelling of the file `path` names that the hook is asked
    /// about: the spelling the app holds the document under (a project, a
    /// sheet, a board, a library, an editor, a block diagram, a tab), so two
    /// spellings of one file are one request. `path` itself when the app
    /// holds none.
    fn spelling(&self, d: &DocumentState, path: &Path) -> PathBuf {
        let key = d.document_path_key(path);
        let projects = d.projects.iter().map(|project| project.path.clone());
        let libraries = (self.library.open_libraries.iter()).map(|library| library.root.clone());
        let editors = (d.symbol_editors.keys())
            .chain(d.footprint_editors.keys())
            .chain(d.block_diagrams.editors.keys());
        let tabs = d.tabs.iter().map(|tab| tab.path.clone());
        projects
            .chain(d.engines.keys().cloned())
            .chain(d.held_pcb_paths())
            .chain(libraries)
            .chain(editors.cloned())
            .chain(tabs)
            .find(|held| d.document_path_key(held) == key)
            .unwrap_or_else(|| path.to_path_buf())
    }
}

impl Signex {
    /// `Some(reason)` when an installed extension's lease hook refuses
    /// `kind` of the document at `path`: the caller must change nothing.
    /// The reason goes to Messages once per document while that line is
    /// still shown there (until an edit is granted again or Messages is
    /// cleared), so a drag refused on every step logs one line. With no
    /// extension installed nothing is asked.
    pub(crate) fn refuse_if_leased(&mut self, path: &Path, kind: EditKind) -> Option<String> {
        if self.extensions.is_empty() {
            return None;
        }
        let key = self.document_state.document_path_key(path);
        let Some((owner, line)) = self.lease_refusal_line(path, kind) else {
            self.extensions.lease_notes.granted(&key);
            return None;
        };
        let cleared = self.ui_state.validation_panels.messages.cleared_through;
        if self
            .extensions
            .lease_notes
            .should_show(&key, &line, cleared)
        {
            crate::diagnostics::log_warning(format!("{line} (extension '{owner}')"));
            let entry = crate::diagnostics::newest_entry_id();
            self.extensions.lease_notes.shown(&key, &line, entry);
        }
        Some(line)
    }

    /// [`Self::refuse_if_project_leased`] for an edit of the active
    /// document's project.
    pub(crate) fn refuse_if_active_project_leased(&mut self) -> Option<String> {
        if self.extensions.is_empty() {
            return None;
        }
        let id = self.document_state.active_document_project()?.id;
        self.refuse_if_project_leased(id, EditKind::Edit)
    }

    /// [`Self::refuse_if_project_leased`] for an edit of the project at
    /// `project_idx` in the project list.
    pub(crate) fn refuse_if_project_at_leased(
        &mut self,
        project_idx: Option<usize>,
    ) -> Option<String> {
        let id = self.document_state.projects.get(project_idx?)?.id;
        self.refuse_if_project_leased(id, EditKind::Edit)
    }

    /// [`Self::refuse_if_leased`] for the project file of `project`: its
    /// settings (General, rules, net classes, requirements and the rest of
    /// the Project tab) and its structure (the files it lists, its board,
    /// its libraries). `None` when the project is not loaded.
    pub(crate) fn refuse_if_project_leased(
        &mut self,
        project: crate::app::state::ProjectId,
        kind: EditKind,
    ) -> Option<String> {
        if self.extensions.is_empty() {
            return None;
        }
        let path = self.document_state.project_by_id(project)?.path.clone();
        self.refuse_if_leased(&path, kind)
    }

    /// The refusal line of `kind` of `path` and the refusing extension's
    /// name, without logging it: for a plan that reports its own lines.
    pub(crate) fn lease_refusal_line(
        &self,
        path: &Path,
        kind: EditKind,
    ) -> Option<(String, String)> {
        let hook = LeaseHook::new(&self.extensions, &self.library, &self.ui_state.i18n);
        hook.lease_refusal_line(&self.document_state, path, kind)
    }

    /// The sheets of `paths` a project-wide pass (annotate, re-prefix, reset
    /// duplicates) must leave as they are, because a lease hook refuses
    /// their edit; each refusal line goes to Messages. The pass keeps them
    /// as it keeps read-only sheets.
    pub(crate) fn leased_sheets<'a>(
        &self,
        paths: impl IntoIterator<Item = &'a PathBuf>,
    ) -> std::collections::BTreeSet<PathBuf> {
        if self.extensions.is_empty() {
            return Default::default();
        }
        paths
            .into_iter()
            .filter(|path| {
                let Some((owner, line)) = self.lease_refusal_line(path, EditKind::Edit) else {
                    return false;
                };
                crate::diagnostics::log_warning(format!("{line} (extension '{owner}')"));
                true
            })
            .cloned()
            .collect()
    }

    /// [`Self::refuse_if_leased`] for an edit of several documents at once:
    /// the first refusal, and nothing is changed on any of them.
    pub(crate) fn refuse_if_any_leased(
        &mut self,
        paths: &[PathBuf],
        kind: EditKind,
    ) -> Option<String> {
        if self.extensions.is_empty() {
            return None;
        }
        paths
            .iter()
            .find_map(|path| self.refuse_if_leased(path, kind))
    }

    /// The ask of a grouped undo or redo (`undo`) of `group`: the active
    /// sheet and every member the group moves.
    pub(crate) fn refuse_if_group_leased(
        &mut self,
        group: signex_engine::UndoGroupId,
        undo: bool,
    ) -> Option<String> {
        if self.extensions.is_empty() {
            return None;
        }
        let in_view = self.document_state.active_path.as_deref();
        let paths = (self.document_state).documents_of_group_step(in_view, group);
        self.refuse_if_any_leased(&paths, step_kind(undo))
    }
}

/// The lease request kind of an undo (`undo`) or a redo.
pub(crate) fn step_kind(undo: bool) -> EditKind {
    if undo { EditKind::Undo } else { EditKind::Redo }
}

#[cfg(test)]
#[path = "document_lease_tests.rs"]
pub(in crate::app) mod tests;

#[cfg(test)]
#[path = "document_lease_paths_tests.rs"]
mod paths_tests;

#[cfg(test)]
#[path = "project_file_writers_tests.rs"]
mod writers_tests;

#[cfg(test)]
#[path = "block_diagram_writers_tests.rs"]
mod block_diagram_writers_tests;

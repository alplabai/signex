//! A block diagram: held by its slice (`app/block_diagram`), which keeps the
//! editor of a tab closed dirty.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::{OpenDocumentKind, RecoveryCopies};
use crate::app::document::{DocumentKey, UnsavedDocuments};
use crate::app::handlers::document_files::refuse_tab_save;
use crate::app::state::DocumentState;
use crate::app::{Message, Signex, TabKind};

pub(super) struct BlockDiagramKind;

impl OpenDocumentKind for BlockDiagramKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::BlockDiagram(_)))
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::BlockDiagram(_))
    }

    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        app.begin_block_diagram_save_asked(path, asked_by, None)
            .map(Some)
            .map_err(|refusal| refusal.into_save_error())
    }

    fn begin_path_save(&self, app: &mut Signex, path: &Path) -> anyhow::Result<Task<Message>> {
        app.begin_block_diagram_save(path)
            .map_err(|refusal| refusal.into_save_error())
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
    ) -> anyhow::Result<Task<Message>> {
        refuse_tab_save(app, path)?;
        // The tab's own path keys the diagram, not the path of its file.
        let diagram = match tab {
            TabKind::BlockDiagram(held) => held.as_path(),
            _ => path,
        };
        self.begin_path_save(app, diagram)
    }

    fn save_error(&self, _app: &Signex, _path: &Path) -> Option<String> {
        None
    }

    /// Not guarded: two spellings of one diagram are two documents today.
    fn case_variant_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn unsaved_drafts(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn unsaved_elsewhere(&self, _app: &Signex) -> UnsavedDocuments {
        UnsavedDocuments::default()
    }

    /// Keeps a dirty diagram however the tab is closed.
    fn close_tab(
        &self,
        app: &mut Signex,
        idx: usize,
        _park_dirty: bool,
        keep_session: bool,
    ) -> Option<Task<Message>> {
        Some(app.close_block_diagram_tab(idx, keep_session))
    }

    fn release_closing_tab(
        &self,
        _app: &mut Signex,
        _idx: usize,
        _tab: &TabKind,
        _park_dirty: bool,
    ) {
    }

    /// Nothing today: only the dirty mark goes, the editor stays held.
    fn discard(&self, _app: &mut Signex, _path: &Path) -> Task<Message> {
        Task::none()
    }

    /// None: nothing writes or reads a copy of a diagram.
    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        None
    }

    /// A diagram already held at `new`, made while the files moved: nothing
    /// moves, so each diagram keeps its edits and its tab (#4307).
    fn rekey_refusal(&self, docs: &DocumentState, old: &Path, new: &Path) -> Option<&'static str> {
        (docs.block_diagram_path_clash(old, new))
            .then_some("a block diagram is already open there or has unsaved changes")
    }

    fn rekey(&self, app: &mut Signex, old: &Path, new: &Path) {
        app.document_state.rekey_block_diagram(old, new);
        let views = &mut app.document_view.block_diagrams;
        if let Some(view) = views.remove(old) {
            views.insert(new.to_path_buf(), view);
        }
        for tab in app.document_state.tabs.iter_mut() {
            if let TabKind::BlockDiagram(path) = &mut tab.kind
                && path == old
            {
                *path = new.to_path_buf();
            }
        }
    }
}

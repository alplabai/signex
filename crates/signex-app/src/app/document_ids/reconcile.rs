//! The one place a document is given an id it does not have (#2172).
//!
//! Every loaded document reads its id from its own file. A file can hold none
//! (a hand-made or old one: the nil uuid) or the id of another document (a
//! file copied outside Signex). Both are repaired here and nowhere else: the
//! first document seen keeps its id, a later one gets a new id and Messages
//! says so. The new id lives in the document, so its next save writes it;
//! the repair itself is not an edit and does not mark the document dirty.

use std::collections::HashMap;
use std::path::PathBuf;

use signex_types::document_id::DocumentId;

use super::entries::{DocumentEntry, DocumentKind};
use crate::app::document::DocumentKey;
use crate::app::state::scope::path_key_with;
use crate::app::{Signex, TabKind};

/// Where a repaired id is stored: the document a key names, or an open
/// block diagram, which its own slice holds by path and has no key.
enum Held {
    Keyed(DocumentKey),
    BlockDiagram(PathBuf),
}

impl Held {
    /// What `entry` is held as; `None` for a document only referenced.
    fn of(entry: &DocumentEntry) -> Option<Self> {
        match (&entry.key, &entry.path) {
            (Some(key), _) => Some(Self::Keyed(key.clone())),
            (None, Some(path)) if entry.kind == DocumentKind::BlockDiagram => {
                Some(Self::BlockDiagram(path.clone()))
            }
            (None, _) => None,
        }
    }
}

impl Signex {
    /// Make every loaded document's id present and unique. Returns the
    /// keyed documents that were given a new id; a repaired block diagram
    /// (#3053) is not listed, since it has no key.
    pub(crate) fn reconcile_document_ids(&mut self) -> Vec<DocumentKey> {
        let mut held: Vec<DocumentEntry> = self
            .all_document_entries()
            .into_iter()
            .filter(|entry| entry.loaded && Held::of(entry).is_some())
            .collect();
        // Documents are first seen in tab order, then whatever is held with
        // no tab (a parked draft, a project), so the order a copy was opened
        // in decides who keeps the id.
        let tab_keys: Vec<DocumentKey> = self
            .document_state
            .tabs
            .iter()
            .filter_map(DocumentKey::of)
            .collect();
        // A block diagram has no key (#3053): diagrams come after every
        // keyed document, in the order they were first seen, which a
        // diagram held with no tab (opened for a command) also has.
        // Diagrams first seen together go in tab order, then by path.
        let diagram_tabs: HashMap<PathBuf, usize> = (self.document_state.tabs.iter())
            .filter(|tab| matches!(tab.kind, TabKind::BlockDiagram(_)))
            .enumerate()
            .map(|(order, tab)| (tab.path.clone(), order))
            .collect();
        let mut diagram_paths: Vec<&PathBuf> = (held.iter())
            .filter(|entry| entry.key.is_none())
            .filter_map(|entry| entry.path.as_ref())
            .collect();
        diagram_paths.sort_by_key(|path| diagram_tabs.get(*path).copied().unwrap_or(usize::MAX));
        let ids = &mut self.document_state.document_ids;
        ids.forget_unheld_orders(
            tab_keys
                .iter()
                .chain(held.iter().filter_map(|e| e.key.as_ref())),
        );
        ids.forget_unheld_diagram_orders(diagram_paths.iter().map(|path| path.as_path()));
        for key in tab_keys
            .iter()
            .chain(held.iter().filter_map(|e| e.key.as_ref()))
        {
            ids.seen_order(key);
        }
        for path in diagram_paths {
            ids.diagram_seen_order(path);
        }
        held.sort_by_key(|entry| match (&entry.key, &entry.path) {
            (Some(key), _) => (0, ids.seen_order(key)),
            (None, Some(path)) => (1, ids.diagram_seen_order(path)),
            (None, None) => (1, u64::MAX),
        });
        let mut first: HashMap<DocumentId, (String, Option<std::path::PathBuf>)> = HashMap::new();
        let mut repaired = Vec::new();
        let mut minted: Vec<(std::path::PathBuf, DocumentId)> = Vec::new();
        for entry in held {
            let Some(target) = Held::of(&entry) else {
                continue;
            };
            let label = entry
                .path
                .as_deref()
                .and_then(|path| path.file_name())
                .map_or_else(|| entry.name.clone(), |n| n.to_string_lossy().into_owned());
            match entry.id {
                Some(id) if !first.contains_key(&id) => {
                    first.insert(id, (label, entry.path.clone()));
                }
                Some(id) => {
                    let (owner, owner_path) = first.get(&id).cloned().unwrap_or_default();
                    // The same file held under another spelling of its path
                    // (a case variant) is one document, not a copy.
                    let same_file = entry
                        .path
                        .as_deref()
                        .zip(owner_path.as_deref())
                        .is_some_and(|(a, b)| {
                            let fold = self.identity_fold_for(a);
                            path_key_with(a, fold) == path_key_with(b, fold)
                        });
                    if same_file {
                        continue;
                    }
                    crate::diagnostics::log_warning(format!(
                        "{label} has the same document id as {owner}; it was given a new id, \
                         which its next save writes"
                    ));
                    self.give_held_new_id(target, DocumentId::new(), &mut repaired);
                }
                None => {
                    // Two spellings of one file are one document: they get
                    // the one id, so both encode alike.
                    let same_file = |path: &std::path::Path, other: &std::path::Path| {
                        let fold = self.identity_fold_for(path);
                        path_key_with(path, fold) == path_key_with(other, fold)
                    };
                    let shared = entry.path.as_deref().and_then(|path| {
                        let held = first.iter().filter_map(|(id, (_, other))| {
                            other.as_deref().map(|other| (other, *id))
                        });
                        held.chain(minted.iter().map(|(other, id)| (other.as_path(), *id)))
                            .find(|(other, _)| same_file(path, other))
                            .map(|(_, id)| id)
                    });
                    let id = shared.unwrap_or_else(DocumentId::new);
                    if let Some(path) = &entry.path {
                        minted.push((path.clone(), id));
                    }
                    self.give_held_new_id(target, id, &mut repaired);
                }
            }
        }
        repaired
    }

    /// Store `id` in `target`; a keyed document joins `repaired`.
    fn give_held_new_id(&mut self, target: Held, id: DocumentId, repaired: &mut Vec<DocumentKey>) {
        match target {
            Held::Keyed(key) => {
                self.give_new_id(&key, id);
                repaired.push(key);
            }
            Held::BlockDiagram(path) => {
                if let Some(editor) = self.document_state.block_diagrams.editors.get_mut(&path) {
                    editor.reassign_id(id);
                }
            }
        }
    }

    /// Store `id` in the document `key` holds.
    fn give_new_id(&mut self, key: &DocumentKey, id: DocumentId) {
        let docs = &mut self.document_state;
        match key {
            DocumentKey::Schematic(path) => {
                let old = docs.engines.get_mut(path).map(|engine| {
                    let old = engine.document().uuid;
                    engine.reassign_document_id(id.as_uuid());
                    old
                });
                // Net waivers name their sheet by id: they move with it.
                if let Some(old) = old.filter(|old| !old.is_nil()) {
                    let owner = self.waiver_owner_of(path);
                    self.follow_waivers(owner, old, id.as_uuid(), super::waivers::Follow::Copy);
                }
            }
            DocumentKey::Pcb(path) => {
                let at_path: Vec<usize> = (docs.tabs.iter().enumerate())
                    .filter(|(_, tab)| &tab.path == path)
                    .map(|(idx, _)| idx)
                    .collect();
                for idx in at_path {
                    if let Some(engine) = docs.tab_board_engine_mut(idx) {
                        engine.reassign_document_id(id.as_uuid());
                    }
                }
                if let Some(engine) = docs.parked_pcb_boards.get_mut(path) {
                    engine.reassign_document_id(id.as_uuid());
                }
            }
            DocumentKey::Symbol(path) => {
                if let Some(editor) = docs.symbol_editors.get_mut(path) {
                    editor.draft.file.file_uuid = id.as_uuid();
                    editor.draft.baseline.file_uuid = id.as_uuid();
                }
            }
            DocumentKey::Footprint(path) => {
                if let Some(editor) = docs.footprint_editors.get_mut(path) {
                    editor.draft.file.file_uuid = id.as_uuid();
                    editor.draft.baseline.file_uuid = id.as_uuid();
                }
            }
            DocumentKey::Project(project) => {
                if let Some(project) = docs.project_by_id_mut(*project) {
                    project.data.document_id = Some(id);
                }
            }
            // A row's id is its library identity; the library never repeats one.
            DocumentKey::Row(_) => {}
        }
    }
}

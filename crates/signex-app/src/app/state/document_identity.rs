//! Which of two documents keeps an id both claim, and what follows a new id
//! (#2172), as core operations of [`DocumentState`]. Every loaded document
//! reads its id from its own file. A file can hold none (a hand-made or old
//! one: the nil uuid) or the id of another document (a file copied outside
//! Signex). The first document seen keeps its id, a later one gets a new id.
//! The new id lives in the document, so its next save writes it; the repair
//! itself is not an edit and does not mark the document dirty.
//!
//! A net-level ERC waiver names its sheet by id, so the project's waivers
//! follow a sheet whose id changes. The app side, which asks the document
//! lease and words the lines for Messages, is `app/document_ids/`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_types::document_id::DocumentId;
use signex_types::format::document_id_in_header;
use signex_types::object_id::IdSource;
use signex_types::project::{ErcWaiver, ProjectData};
use uuid::Uuid;

use super::scope::path_key_with;
use super::{DocumentState, ProjectId};
use crate::app::core::document_key::DocumentKey;
use crate::app::document_ids::DocumentEntry;

/// A document that was given a new id.
pub(crate) struct IdRepair {
    pub(crate) key: DocumentKey,
    pub(crate) id: DocumentId,
    /// It repeated another document's id; `None` when it had none.
    pub(crate) repeated: Option<RepeatedId>,
    /// A sheet's id before, when it had one: waivers may name it.
    pub(crate) sheet_was: Option<Uuid>,
}

/// The names of two documents that claimed one id.
pub(crate) struct RepeatedId {
    pub(crate) document: String,
    /// The one that keeps the id.
    pub(crate) owner: String,
}

/// How the waivers of the old id reach the new one.
#[derive(Clone, Copy)]
pub(crate) enum WaiverFollow {
    /// Save As: the copy replaces the sheet in the project, so they move.
    Move,
    /// A repaired duplicate: another sheet still holds the old id, so both keep them.
    Copy,
}

/// A project's waivers with a sheet's new id in them, not stored yet.
pub(crate) struct WaiverRekey {
    pub(crate) project: ProjectId,
    /// How many of them changed.
    pub(crate) changed: usize,
    waivers: Vec<ErcWaiver>,
}

/// Give the project just read an id when its file holds none (an older build
/// wrote it), drawn from `ids`; the next save writes it. Not an edit, so not
/// dirty.
pub(crate) fn give_read_project_an_id(data: &mut ProjectData, ids: &mut dyn IdSource) {
    data.document_id
        .get_or_insert_with(|| DocumentId::from_source(ids));
}

/// The documents whose ids stand, while a repair goes through the rest.
#[derive(Default)]
struct Claims {
    /// Each id with its first document's name and file.
    first: HashMap<DocumentId, (String, Option<PathBuf>)>,
    /// The files that held no id, with the one each was given.
    minted: Vec<(PathBuf, DocumentId)>,
}

impl Claims {
    /// The id of the document whose file `is_same` finds.
    fn id_of_file(&self, is_same: impl Fn(&Path) -> bool) -> Option<DocumentId> {
        let held = (self.first.iter())
            .filter_map(|(id, (_, path))| path.as_deref().map(|path| (path, *id)));
        let minted = (self.minted.iter()).map(|(path, id)| (path.as_path(), *id));
        held.chain(minted)
            .find(|(path, _)| is_same(path))
            .map(|(_, id)| id)
    }
}

impl DocumentState {
    /// Make every loaded document's id present and unique. `opened`: the
    /// documents with a tab, in tab order; a copy seen later than its
    /// original gives way. The documents given a new id from `ids`, in that
    /// order.
    pub(crate) fn repair_document_ids(
        &mut self,
        opened: &[DocumentKey],
        ids: &mut dyn IdSource,
    ) -> Vec<IdRepair> {
        let held = self.held_as_first_seen(opened);
        let mut claims = Claims::default();
        let mut repairs = Vec::new();
        for entry in held {
            let Some(key) = entry.key.clone() else {
                continue;
            };
            let label = (entry.path.as_deref().and_then(Path::file_name))
                .map_or_else(|| entry.name.clone(), |n| n.to_string_lossy().into_owned());
            let (id, repeated) = match entry.id {
                Some(id) if !claims.first.contains_key(&id) => {
                    claims.first.insert(id, (label, entry.path));
                    continue;
                }
                Some(id) => {
                    let (owner, owner_path) = claims.first.get(&id).cloned().unwrap_or_default();
                    // The same file held under another spelling of its path
                    // (a case variant) is one document, not a copy.
                    let same_file = (entry.path.as_deref().zip(owner_path.as_deref()))
                        .is_some_and(|(a, b)| self.is_one_file(a, b));
                    if same_file {
                        continue;
                    }
                    let document = label;
                    (
                        DocumentId::from_source(ids),
                        Some(RepeatedId { document, owner }),
                    )
                }
                None => {
                    // Two spellings of one file are one document: they get
                    // the one id, so both encode alike.
                    let shared = (entry.path.as_deref())
                        .and_then(|path| claims.id_of_file(|other| self.is_one_file(path, other)));
                    let id = shared.unwrap_or_else(|| DocumentId::from_source(ids));
                    if let Some(path) = entry.path {
                        claims.minted.push((path, id));
                    }
                    (id, None)
                }
            };
            let sheet_was = self.give_new_id(&key, id);
            repairs.push(IdRepair {
                key,
                id,
                repeated,
                sheet_was,
            });
        }
        repairs
    }

    /// The loaded documents in the order they were first seen: those with a
    /// tab in tab order, then whatever is held with no tab (a parked draft, a
    /// project, a diagram opened for a command).
    fn held_as_first_seen(&mut self, opened: &[DocumentKey]) -> Vec<DocumentEntry> {
        // Which of them have a window of their own plays no part here.
        let mut held: Vec<DocumentEntry> = (self.all_document_entries(&[]).into_iter())
            .filter(|entry| entry.loaded && entry.key.is_some())
            .collect();
        let ids = &mut self.document_ids;
        let seen = || {
            opened
                .iter()
                .chain(held.iter().filter_map(|e| e.key.as_ref()))
        };
        ids.forget_unheld_orders(seen());
        for key in seen() {
            ids.seen_order(key);
        }
        held.sort_by_key(|entry| (entry.key.as_ref()).map_or(u64::MAX, |key| ids.seen_order(key)));
        held
    }

    /// The open sheet at `path` is the copy a Save As wrote as `bytes`: it
    /// takes the id in them (#2172). The id it had and the new one, when
    /// waivers may name the old one. Its recovery copy needs no outdated
    /// mark: the landed save drops it in the same update
    /// (`autosave_after_landed_save`).
    pub(crate) fn take_saved_copy_id(&mut self, path: &Path, bytes: &[u8]) -> Option<(Uuid, Uuid)> {
        let id = document_id_in_header("snxsch", bytes)?.as_uuid();
        let engine = self.engines.get_mut(path)?;
        let old = engine.document().uuid;
        engine.reassign_document_id(id);
        (!old.is_nil() && old != id).then_some((old, id))
    }

    /// Whether `path` and `other` spell one file, under `path`'s case rule
    /// (case, NFC / NFD, `.` and `..`). It folds while the directory's rule is
    /// undecided, as open does.
    pub(crate) fn is_one_file(&self, path: &Path, other: &Path) -> bool {
        let fold = self.identity_decision(path).fold;
        path_key_with(path, fold) == path_key_with(other, fold)
    }

    /// Store `id` in the document `key` holds. For a sheet, the id it had.
    fn give_new_id(&mut self, key: &DocumentKey, id: DocumentId) -> Option<Uuid> {
        match key {
            DocumentKey::Schematic(path) => {
                let old = self.engines.get_mut(path).map(|engine| {
                    let old = engine.document().uuid;
                    engine.reassign_document_id(id.as_uuid());
                    old
                });
                // The id moves no revision: the recovery copy is rewritten.
                self.autosave.copy_outdated(path);
                return old.filter(|old| !old.is_nil());
            }
            DocumentKey::Pcb(path) => {
                let at_path: Vec<usize> = (self.tabs.iter().enumerate())
                    .filter(|(_, tab)| &tab.path == path)
                    .map(|(idx, _)| idx)
                    .collect();
                for idx in at_path {
                    if let Some(engine) = self.tab_board_engine_mut(idx) {
                        engine.reassign_document_id(id.as_uuid());
                    }
                }
                if let Some(engine) = self.parked_pcb_boards.get_mut(path) {
                    engine.reassign_document_id(id.as_uuid());
                }
                // The id moves no revision: the recovery copy is rewritten.
                self.autosave.copy_outdated(path);
            }
            DocumentKey::Symbol(path) => {
                if let Some(editor) = self.symbol_editors.get_mut(path) {
                    editor.draft.file.file_uuid = id.as_uuid();
                    editor.draft.baseline.file_uuid = id.as_uuid();
                }
            }
            DocumentKey::Footprint(path) => {
                if let Some(editor) = self.footprint_editors.get_mut(path) {
                    editor.draft.file.file_uuid = id.as_uuid();
                    editor.draft.baseline.file_uuid = id.as_uuid();
                }
            }
            // The saved copy and every undo and redo state take it too, so
            // the diagram stays clean and no step brings the old id back.
            DocumentKey::BlockDiagram(path) => self.reassign_block_diagram_id(path, id),
            DocumentKey::Project(project) => {
                if let Some(loaded) = self.project_by_id_mut(*project) {
                    let held = loaded.data.document_id.replace(id);
                    self.document_ids.project_id_replaced(*project, held);
                }
            }
            // A row's id is its library identity; the library never repeats one.
            DocumentKey::Row(_) => {}
        }
        None
    }

    /// The waivers of `project` with those filed under the sheet id `old`
    /// holding for `new`; `None` when none of them names `old`.
    pub(crate) fn rekey_waivers(
        &self,
        project: ProjectId,
        old: Uuid,
        new: Uuid,
        how: WaiverFollow,
    ) -> Option<WaiverRekey> {
        use signex_erc::waivers::violation::{copy_sheet_waivers, rekey_sheet};
        let rules = self.project_by_id(project)?.data.rules.as_ref()?;
        let mut waivers = rules.erc_waivers.clone();
        let changed = match how {
            WaiverFollow::Move => rekey_sheet(&mut waivers, old, new),
            WaiverFollow::Copy => copy_sheet_waivers(&mut waivers, old, new),
        };
        (changed > 0).then_some(WaiverRekey {
            project,
            changed,
            waivers,
        })
    }

    /// Store `rekeyed`. The project's file now differs from its stored rules,
    /// so it is marked modified.
    pub(crate) fn store_rekeyed_waivers(&mut self, rekeyed: WaiverRekey) {
        let Some(project) = self.project_by_id_mut(rekeyed.project) else {
            return;
        };
        if let Some(rules) = project.data.rules.as_mut() {
            rules.erc_waivers = rekeyed.waivers;
        }
        let path = project.path.clone();
        self.mark_document_dirty(&path);
    }
}

#[cfg(test)]
#[path = "document_identity_tests.rs"]
mod tests;

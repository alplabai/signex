//! Update from library for the whole project (#2212, DECISIONS 2026-11-27):
//! one library read, then the new body goes into the project's table and
//! every placement on every sheet of the project moves to it, open sheets
//! through their engines and closed ones through `app/sheet_write.rs`, as ONE
//! undo group (`UndoGroupKind::LibraryUpdate`), the Back Annotate pattern. A
//! sheet edited after the Update refuses the grouped undo (`app/undo_groups.rs`).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use signex_engine::Command;
use signex_i18n::{ids, t};
use signex_types::schematic::{LibSymbol, LinkStamp, SchematicSheet};

use crate::app::sheet_write::{SheetWrite, SheetWriteRefusal};
use crate::app::{Signex, UndoGroupKind};
use crate::library::drift::{ClosedRead, ProjectScope};
use crate::library::part_sync::PartSync;

/// The other sheets of the project an Update moves along with its own.
pub(super) struct Followers {
    /// Open sheets, by engine path.
    open: Vec<PathBuf>,
    /// Closed sheets, as the worker read them.
    closed: HashMap<PathBuf, SchematicSheet>,
}

/// Whether `doc` places `body`'s library symbol with another body.
fn behind(doc: &SchematicSheet, body: &LibSymbol, body_ref: &str) -> bool {
    doc.symbols
        .iter()
        .any(|s| s.lib_id == body.id && s.body_key() != body_ref)
}

impl Signex {
    /// Where the apply worker reads the closed sheets of `sheet`'s project:
    /// its pages and root and the children of its open sheets. `None` for a
    /// sheet of no project.
    pub(super) fn update_project_scope(&self, sheet: &Path) -> Option<ProjectScope> {
        use crate::app::project_sheets::{project_root_sheet_path, resolve_child_reference_quiet};
        let state = &self.document_state;
        let project = state.document_project(sheet)?;
        let dir = project.dir();
        let mut seeds: Vec<PathBuf> = project
            .data
            .sheets
            .iter()
            .map(|s| dir.join(&s.filename))
            .collect();
        seeds.extend(project_root_sheet_path(project));
        for (path, engine) in &state.engines {
            if state.document_project(path).map(|p| p.id) != Some(project.id) {
                continue;
            }
            let parent = path.parent().unwrap_or_else(|| Path::new(""));
            for child in &engine.document().child_sheets {
                if let Ok(resolved) = resolve_child_reference_quiet(parent, &child.filename) {
                    seeds.push(resolved);
                }
            }
        }
        seeds.retain(|p| !state.engines.contains_key(p));
        seeds.sort();
        seeds.dedup();
        Some(ProjectScope {
            seeds,
            open: state.engines.keys().cloned().collect(),
            fold: project.case_fold,
        })
    }

    /// The other sheets of `sheet`'s project still drawing `fresh`'s library
    /// symbol with another body. `None` when there are none: the Update is
    /// the one sheet's, as before. A closed sheet that could not be read or
    /// is read-only is left as it was, with a Messages line.
    pub(super) fn project_followers(
        &self,
        sheet: &Path,
        fresh: &LibSymbol,
        closed: &ClosedRead,
    ) -> Option<Followers> {
        let state = &self.document_state;
        let owner = state.document_project(sheet)?.id;
        let fresh_ref = fresh.body_ref();
        let open: Vec<PathBuf> = state
            .engines
            .iter()
            .filter(|(path, engine)| {
                path.as_path() != sheet
                    && state.document_project(path).map(|p| p.id) == Some(owner)
                    && !engine.document().is_read_only()
                    && behind(engine.document(), fresh, &fresh_ref)
            })
            .map(|(path, _)| path.clone())
            .collect();
        let mut loaded = HashMap::new();
        for (path, doc) in &closed.sheets {
            if state.engines.contains_key(path) || !behind(doc, fresh, &fresh_ref) {
                continue;
            }
            if doc.is_read_only() {
                self.log_project_update(ids::LIBRARY_UPDATE_PROJECT_READ_ONLY, path);
                continue;
            }
            loaded.insert(path.clone(), doc.clone());
        }
        for (path, why) in &closed.unreadable {
            let text = t!(
                self.ui_state.i18n,
                ids::LIBRARY_UPDATE_PROJECT_UNREADABLE,
                "path" => path.display().to_string(),
                "why" => why.clone()
            )
            .into_string();
            crate::diagnostics::log_warning(text);
        }
        (!open.is_empty() || !loaded.is_empty()).then_some(Followers {
            open,
            closed: loaded,
        })
    }

    /// Adopt `fresh` on `sheet` and on every follower as one undo group:
    /// `stamps` and `part_syncs` are `sheet`'s, as the one-sheet update
    /// takes them; a follower's part on a row `sheet` stamped takes that
    /// row's stamp. A refusal anywhere changes nothing. Returns whether the
    /// update landed.
    pub(super) fn adopt_across_project(
        &mut self,
        sheet: &Path,
        fresh: LibSymbol,
        stamps: Vec<(uuid::Uuid, LinkStamp)>,
        part_syncs: Vec<PartSync>,
        followers: Followers,
    ) -> bool {
        let collision = self
            .document_state
            .document_project(sheet)
            .and_then(|p| p.data.lib_symbols.check(&fresh).err());
        if let Some(collision) = collision {
            let text = t!(
                self.ui_state.i18n,
                ids::LIBRARY_UPDATE_PROJECT_COLLISION,
                "ref" => collision.body_ref
            )
            .into_string();
            crate::diagnostics::log_warning(text);
            return false;
        }
        let edits = self.project_update_edits(sheet, &fresh, stamps, &part_syncs, &followers);
        let write = SheetWrite {
            label: "Update from library",
            outcome: "updated",
            kind: UndoGroupKind::LibraryUpdate,
            loaded: &followers.closed,
        };
        let paths: Vec<PathBuf> = edits.keys().cloned().collect();
        match self.write_sheets_as_group(&write, edits, |_, commands| commands.clone()) {
            Ok(count) => {
                part_syncs
                    .iter()
                    .flat_map(PartSync::lines)
                    .for_each(crate::diagnostics::log_info);
                self.adopt_into_project_table(sheet, &fresh);
                for path in &paths {
                    if let Some(drifted) = self.library.drift.drifted.get_mut(path) {
                        drifted.remove(&fresh.id);
                    }
                }
                self.library.drift.check_pending = true;
                let name = self
                    .library
                    .drift
                    .display_name(&fresh.id, &self.library.open_libraries);
                let text = t!(
                    self.ui_state.i18n,
                    ids::LIBRARY_UPDATE_PROJECT_DONE,
                    "name" => name,
                    "sheets" => count
                )
                .into_string();
                crate::diagnostics::log_info(text);
                true
            }
            Err(refusal) => {
                let (id, path) = match refusal {
                    SheetWriteRefusal::Busy(p) => (ids::LIBRARY_UPDATE_PROJECT_BUSY, p),
                    SheetWriteRefusal::ReadOnly(p) => (ids::LIBRARY_UPDATE_PROJECT_READ_ONLY, p),
                    SheetWriteRefusal::NotLoaded(p) => (ids::LIBRARY_UPDATE_PROJECT_NOT_LOADED, p),
                    SheetWriteRefusal::NotChanged(p) => {
                        (ids::LIBRARY_UPDATE_PROJECT_NOT_CHANGED, p)
                    }
                };
                self.log_project_update(id, &path);
                false
            }
        }
    }

    /// The commands of a project-wide update, by sheet.
    fn project_update_edits(
        &self,
        sheet: &Path,
        fresh: &LibSymbol,
        stamps: Vec<(uuid::Uuid, LinkStamp)>,
        part_syncs: &[PartSync],
        followers: &Followers,
    ) -> BTreeMap<PathBuf, Vec<Command>> {
        let engines = &self.document_state.engines;
        // A row read fresh for this sheet stamps its parts on the others.
        let by_row: HashMap<uuid::Uuid, LinkStamp> = engines
            .get(sheet)
            .map(|engine| {
                let doc = engine.document();
                stamps
                    .iter()
                    .filter_map(|(symbol, link)| {
                        let placed = doc.symbols.iter().find(|s| s.uuid == *symbol)?;
                        Some((placed.row_id?, link.clone()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let replace = |library_versions| Command::ReplaceLibSymbol {
            lib_symbol: fresh.clone(),
            library_versions,
            only: None,
        };
        let mut own = vec![replace(stamps)];
        own.extend(part_syncs.iter().flat_map(PartSync::commands));
        let mut edits = BTreeMap::new();
        edits.insert(sheet.to_path_buf(), own);
        let others = followers
            .open
            .iter()
            .filter_map(|path| engines.get(path).map(|engine| (path, engine.document())));
        for (path, doc) in others.chain(followers.closed.iter()) {
            let versions: Vec<(uuid::Uuid, LinkStamp)> = doc
                .symbols
                .iter()
                .filter(|s| s.lib_id == fresh.id)
                .filter_map(|s| Some((s.uuid, by_row.get(&s.row_id?)?.clone())))
                .collect();
            edits.insert(path.clone(), vec![replace(versions)]);
        }
        edits
    }

    fn log_project_update(&self, id: signex_i18n::MessageId, path: &Path) {
        let text = t!(
            self.ui_state.i18n,
            id,
            "path" => path.display().to_string()
        )
        .into_string();
        crate::diagnostics::log_warning(text);
    }
}

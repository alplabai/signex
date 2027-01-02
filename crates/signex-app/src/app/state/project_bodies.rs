//! What a sheet's save writes (#2172, #2212), as core operations of
//! [`DocumentState`]: whether it leaves its library symbol bodies in its
//! project's table, and whether it makes a copy with an id of its own. Also
//! the writes to that table: holding an open sheet's bodies, noting the
//! bodies a project save wrote, and adopting an updated body. A save goes
//! through `sheet_save.rs`. The app side, which answers for the lease hook
//! and says what happened, is `crate::app::project_bodies` and
//! `handlers/document_files/sheet_save.rs`. Format and rules:
//! `docs/architecture/snxprj-format.md`, "Library symbol bodies".

use std::path::{Component, Path, PathBuf};

use signex_engine::{Engine, EngineError};
use signex_types::format::BodyStorage;
use signex_types::object_id::IdSource;
use signex_types::project::HoistCollision;
use signex_types::schematic::{BodyRefCollision, LibSymbol, SchematicSheet, TextProbe};
use uuid::Uuid;

use super::sheet_refs::file_label;
use super::{AskLease, DocumentState, ProjectId, StepLease};

/// The project whose table may hold the bodies of a sheet being saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BodiesOwner {
    project: ProjectId,
    /// Its file, which the lease hook is asked about.
    pub(crate) project_file: PathBuf,
    /// The sheet's `body_table`.
    pointer: String,
}

/// A save of a project sheet that may leave its bodies out of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RefsOnlySave {
    pub(crate) project: ProjectId,
    /// The sheet's `body_table`.
    pub(crate) pointer: String,
}

/// How a save writes its sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SheetForm {
    /// A new document with this id, its bodies embedded.
    Copy(Uuid),
    /// The same document, its bodies left in its project's table.
    RefsOnly(RefsOnlySave),
    /// The same document, its bodies as it holds them.
    AsHeld,
}

impl SheetForm {
    pub(crate) fn is_copy(&self) -> bool {
        matches!(self, Self::Copy(_))
    }

    pub(crate) fn refs_only(&self) -> Option<&RefsOnlySave> {
        match self {
            Self::RefsOnly(save) => Some(save),
            Self::Copy(_) | Self::AsHeld => None,
        }
    }
}

/// What a sheet at `sheet_path` writes as `body_table` for the project file
/// `project_path`: `..` steps up to the project's folder and its file name.
/// `None` for a sheet outside the project's folder: it keeps its bodies.
fn body_table_pointer(sheet_path: &Path, project_path: &Path) -> Option<String> {
    let below = sheet_path
        .parent()?
        .strip_prefix(project_path.parent()?)
        .ok()?;
    let mut pointer = String::new();
    for component in below.components() {
        if !matches!(component, Component::Normal(_)) {
            return None;
        }
        pointer.push_str("../");
    }
    pointer.push_str(project_path.file_name()?.to_str()?);
    Some(pointer)
}

/// Whether every part of `sheet` draws with a body the sheet holds.
fn every_part_has_a_body(sheet: &SchematicSheet) -> bool {
    sheet
        .symbols
        .iter()
        .all(|s| sheet.lib_symbols.contains_key(s.body_key()))
}

/// What holding a sheet's bodies in its project's table did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hoisted {
    /// How many bodies the table did not hold before: the project changed
    /// only when this is not 0.
    pub(crate) added: usize,
    /// The project file on disk holds every body of the sheet, so the
    /// sheet may leave them out.
    pub(crate) on_disk: bool,
}

impl DocumentState {
    /// The project whose table a save of the open sheet at `path` may leave
    /// its bodies to; `None` when the sheet keeps them in its file. A Save As
    /// (`is_save_as`) embeds them. The caller asks the lease hook for the
    /// project's file and passes the answer to [`Self::hold_sheet_bodies`].
    pub(crate) fn sheet_bodies_owner(&self, path: &Path, is_save_as: bool) -> Option<BodiesOwner> {
        if is_save_as {
            return None;
        }
        let project = self.document_project(path)?;
        if !project.data.gives_bodies() {
            return None;
        }
        let pointer = body_table_pointer(path, &project.path)?;
        let sheet = self.engines.get(path)?.document();
        // A sheet with no body gains nothing from 1.6: it keeps its token.
        // One with a part drawn as a missing body embeds, so a 1.6 sheet
        // never names a body its project's table did not hold.
        if sheet.is_read_only() || sheet.lib_symbols.is_empty() || !every_part_has_a_body(sheet) {
            return None;
        }
        Some(BodiesOwner {
            project: project.id,
            project_file: project.path.clone(),
            pointer,
        })
    }

    /// Before a save of the open sheet at `path`: whether it may write refs
    /// only ([`Self::hold_sheet_bodies`]); `lease` is asked about the project
    /// file, and only when the save would change its table.
    pub(crate) fn bodies_of_sheet_save(
        &mut self,
        path: &Path,
        is_save_as: bool,
        lease: AskLease<'_>,
    ) -> Result<Option<RefsOnlySave>, HoistCollision> {
        let Some(owner) = self.sheet_bodies_owner(path, is_save_as) else {
            return Ok(None);
        };
        let lease = lease(self, &owner.project_file);
        self.hold_sheet_bodies(path, owner, lease)
    }

    /// Before a save of the open sheet at `path`: hold its bodies in the
    /// table of `owner`, and say whether the save may write refs only, which
    /// it may once the project file on disk holds every one of them. Until
    /// then the sheet embeds them and the project stays unsaved, so its next
    /// save writes the table first. A held project file (#3076) keeps its
    /// table as it is: the sheet embeds its bodies, which loses nothing.
    pub(crate) fn hold_sheet_bodies(
        &mut self,
        path: &Path,
        owner: BodiesOwner,
        lease: StepLease,
    ) -> Result<Option<RefsOnlySave>, HoistCollision> {
        if lease.is_held() {
            return Ok(None);
        }
        let BodiesOwner {
            project,
            project_file,
            pointer,
        } = owner;
        let Some(hoisted) = self.hoist_sheet_bodies(project, path, &file_label(path)) else {
            return Ok(None);
        };
        let Hoisted { added, on_disk } = hoisted?;
        if on_disk {
            return Ok(Some(RefsOnlySave { project, pointer }));
        }
        // New bodies are a change of the project (ADR-0008 D7). Bodies the
        // table already held are not: the project only has to stay unsaved
        // until its file holds them.
        if added > 0 {
            self.mark_document_dirty(&project_file);
        } else if !self.is_document_dirty(&project_file) {
            self.hold_document_dirty(&project_file);
        }
        Ok(None)
    }

    /// How a save of the sheet at `source` to `target` writes it, `refs_only`
    /// when its bodies may stay in its project's table. A Save As makes a new
    /// document: the copy is written with an id of its own from `ids`, and
    /// the document takes it when the write lands (#2172). A Save As onto
    /// another spelling of its own file (a case variant) is the same
    /// document: it keeps its id.
    pub(crate) fn sheet_form(
        &self,
        (source, target): (&Path, &Path),
        is_save_as: bool,
        refs_only: Option<RefsOnlySave>,
        ids: &mut dyn IdSource,
    ) -> SheetForm {
        if is_save_as && !self.is_one_file(source, target) {
            return SheetForm::Copy(ids.next_id());
        }
        refs_only.map_or(SheetForm::AsHeld, SheetForm::RefsOnly)
    }

    /// The text of the open sheet `engine` in `form`, its text widths taken
    /// with `measure`.
    pub(crate) fn encode_sheet(
        &self,
        engine: &Engine,
        form: &SheetForm,
        measure: impl FnMut(&TextProbe<'_>) -> Option<f64>,
    ) -> Result<String, EngineError> {
        if let SheetForm::Copy(id) = form {
            return engine.serialize_as_copy_with_extents(*id, measure);
        }
        let storage = form.refs_only().and_then(|save| {
            let project = self.project_by_id(save.project)?;
            Some(BodyStorage::Project {
                table: &project.data.lib_symbols,
                project_file: save.pointer.as_str(),
            })
        });
        engine.serialize_with_extents_as(storage, measure)
    }

    /// An Update of every placement put `body` on its sheets: make it the
    /// current version in project `id`'s table, and the project unsaved when
    /// that changed the table. A held project file (#3076) and a read-only
    /// or unreadable table stay as they are; so does one that holds another
    /// body under the same ref.
    pub(crate) fn take_updated_body(
        &mut self,
        id: ProjectId,
        body: &LibSymbol,
        lease: StepLease,
    ) -> Result<(), BodyRefCollision> {
        if lease.is_held() {
            return Ok(());
        }
        let is_changed = self.adopt_project_body(id, body).transpose()?;
        if is_changed == Some(true)
            && let Some(path) = self.project_by_id(id).map(|p| p.path.clone())
        {
            self.mark_document_dirty(&path);
        }
        Ok(())
    }

    /// Hold the bodies of the open sheet at `path` (saved as `name`) in
    /// project `id`'s table; `None` when the sheet is not open or the
    /// project is not loaded.
    pub(crate) fn hoist_sheet_bodies(
        &mut self,
        id: ProjectId,
        path: &Path,
        name: &str,
    ) -> Option<Result<Hoisted, HoistCollision>> {
        let sheet = self.engines.get(path)?.document();
        let project = self.projects.iter_mut().find(|p| p.id == id)?;
        let table = &mut project.data.lib_symbols;
        Some(table.hoist_sheets([(name, sheet)]).map(|added| Hoisted {
            added,
            on_disk: table.on_disk_holds_every_body_of(sheet),
        }))
    }

    /// A save of project `id`'s file `path` wrote the bodies `written`.
    pub(crate) fn note_project_bodies_on_disk(
        &mut self,
        id: ProjectId,
        path: &Path,
        written: Vec<String>,
    ) {
        if let Some(project) = self.projects.iter_mut().find(|p| p.id == id)
            && project.path == path
        {
            project.data.lib_symbols.note_on_disk(written);
        }
    }

    /// Make `body` the current version of its library symbol in project
    /// `id`'s table. `Ok(true)` when that changed the table; `None` when the
    /// project is not loaded or its table is read-only or unreadable.
    pub(crate) fn adopt_project_body(
        &mut self,
        id: ProjectId,
        body: &LibSymbol,
    ) -> Option<Result<bool, BodyRefCollision>> {
        let project = self.projects.iter_mut().find(|p| p.id == id)?;
        let data = &mut project.data;
        if data.is_from_newer_minor() || data.has_unreadable_lib_symbols() {
            return None;
        }
        let before = data.lib_symbols.current_ref(&body.id).map(str::to_owned);
        Some(
            data.lib_symbols
                .adopt(body.clone())
                .map(|key| before.as_deref() != Some(key.as_str())),
        )
    }
}

#[cfg(test)]
#[path = "project_bodies_tests.rs"]
mod tests;

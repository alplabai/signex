//! The project's library symbol body table in the app (#2212, DECISIONS
//! 2026-11-27). A `snxsch/1.5` sheet read from disk gets its bodies from the
//! `.snxprj` it names; a save of a project sheet first holds the sheet's
//! bodies in the project's table and leaves them out of the sheet file only
//! once the project file on disk holds them. Format and rules:
//! `docs/architecture/snxprj-format.md`, "Library symbol bodies".

use std::path::{Component, Path, PathBuf};

use signex_i18n::{ids, t};
use signex_types::project::ProjectLibSymbols;
use signex_types::schematic::SchematicSheet;

use crate::app::{ProjectId, Signex};

/// Largest `.snxprj` a sheet's `body_table` makes the reader parse; a real
/// project file is far smaller.
const MAX_PROJECT_BYTES: u64 = 64 * 1024 * 1024;

/// The `.snxprj` a 1.5 sheet at `sheet_path` names in `body_table`, when the
/// name is one the reader follows: only `..` steps and then a file name
/// ending `.snxprj`, so a sheet cannot make the reader open anything else.
pub(crate) fn body_table_path(sheet_path: &Path, pointer: &str) -> Option<PathBuf> {
    let mut dir = sheet_path.parent()?.to_path_buf();
    let mut name = None;
    for component in Path::new(pointer).components() {
        match component {
            Component::ParentDir if name.is_none() => {
                if !dir.pop() {
                    return None;
                }
            }
            Component::Normal(file) if name.is_none() => name = Some(file),
            _ => return None,
        }
    }
    let name = name?;
    let is_project = Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("snxprj"));
    is_project.then(|| dir.join(name))
}

/// What a sheet at `sheet_path` writes as `body_table` for the project file
/// `project_path`: `..` steps up to the project's folder and its file name.
/// `None` for a sheet outside the project's folder: it keeps its bodies.
pub(crate) fn body_table_pointer(sheet_path: &Path, project_path: &Path) -> Option<String> {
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

/// Give a `snxsch/1.5` sheet read from `sheet_path` its bodies from the
/// project file it names. Blocking; run off the UI thread. A project file
/// that cannot be found or read leaves the sheet waiting for its bodies, so
/// it stays read-only with its parts drawn as missing bodies.
pub(crate) fn hydrate_from_disk(sheet: &mut SchematicSheet, sheet_path: &Path) {
    if !sheet.unknown.bodies_pending {
        return;
    }
    let project = sheet
        .unknown
        .body_table
        .as_deref()
        .and_then(|pointer| body_table_path(sheet_path, pointer));
    if let Some(table) = project.as_deref().and_then(read_table) {
        table.hydrate(sheet);
    }
}

fn read_table(path: &Path) -> Option<ProjectLibSymbols> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_PROJECT_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let data = signex_types::project::parse_project_bytes(path, &bytes).ok()?;
    (!data.has_unreadable_lib_symbols()).then_some(data.lib_symbols)
}

/// A save of a project sheet that may leave its bodies out of the file.
#[derive(Debug, Clone)]
pub(crate) struct RefsOnlySave {
    pub(crate) project: ProjectId,
    /// The sheet's `body_table`.
    pub(crate) pointer: String,
}

impl Signex {
    /// Before a plain save of the open sheet at `path`: hold its bodies in its
    /// project's table, and say whether the save may write refs only, which
    /// it may once the project file on disk holds every one of them. Until
    /// then the sheet embeds them and the project is marked unsaved, so its
    /// next save writes the table first.
    pub(crate) fn prepare_project_bodies(&mut self, path: &Path) -> Option<RefsOnlySave> {
        let (id, project_path) = {
            let project = self.document_state.document_project(path)?;
            let data = &project.data;
            if data.is_from_newer_minor() || data.has_unreadable_lib_symbols() {
                return None;
            }
            (project.id, project.path.clone())
        };
        let pointer = body_table_pointer(path, &project_path)?;
        let state = &mut self.document_state;
        let sheet = state.engines.get(path)?.document();
        // A sheet with no body gains nothing from 1.5: it keeps its token.
        if sheet.is_read_only() || sheet.lib_symbols.is_empty() {
            return None;
        }
        let project = state.projects.iter_mut().find(|p| p.id == id)?;
        let name = file_name(path);
        let table = &mut project.data.lib_symbols;
        if let Err(collision) = table.hoist_sheets([(name.as_str(), sheet)]) {
            let text = t!(
                self.ui_state.i18n,
                ids::PROJECT_BODIES_COLLISION,
                "sheet" => name,
                "ref" => collision.body_ref
            )
            .into_string();
            crate::diagnostics::log_warning(text);
            return None;
        }
        if table.on_disk_holds_every_body_of(sheet) {
            return Some(RefsOnlySave {
                project: id,
                pointer,
            });
        }
        self.document_state.mark_document_dirty(&project_path);
        None
    }

    /// Give a `snxsch/1.5` sheet about to open at the active path the bodies
    /// of the open project that owns it, when its own `body_table` did not
    /// lead to them (the sheet or the project moved). Without such a project
    /// it stays read-only.
    pub(crate) fn hydrate_from_owning_project(&self, sheet: &mut SchematicSheet) {
        if !sheet.unknown.bodies_pending {
            return;
        }
        let Some(path) = self.document_state.active_path.as_deref() else {
            return;
        };
        let Some(project) = self.document_state.document_project(path) else {
            return;
        };
        if !project.data.has_unreadable_lib_symbols() {
            project.data.lib_symbols.hydrate(sheet);
        }
    }

    /// Encode the open sheet `engine` for a save: refs only into its
    /// project's table when `refs_only` says so, embedded otherwise.
    pub(crate) fn encode_sheet_for_save(
        &self,
        engine: &signex_engine::Engine,
        refs_only: Option<&RefsOnlySave>,
        measure: impl FnMut(&signex_types::schematic::TextProbe<'_>) -> Option<f64>,
    ) -> Result<String, signex_engine::EngineError> {
        let storage = refs_only.and_then(|save| {
            let project = self.document_state.project_by_id(save.project)?;
            Some(signex_types::format::BodyStorage::Project {
                table: &project.data.lib_symbols,
                project_file: save.pointer.as_str(),
            })
        });
        engine.serialize_with_extents_as(storage, measure)
    }

    /// A save of project `id`'s file `path` wrote `bytes`: the bodies in them
    /// are on disk now, so sheets drawing with them may leave them out.
    pub(crate) fn note_project_bodies_written(&mut self, id: ProjectId, path: &Path, bytes: &[u8]) {
        let written = signex_types::project::written_body_refs(bytes);
        if written.is_empty() {
            return;
        }
        if let Some(project) = self.document_state.project_by_id_mut(id)
            && project.path == path
        {
            project.data.lib_symbols.note_on_disk(written);
        }
    }

    /// Make `body` the current version of its library symbol in the table of
    /// the project that owns `sheet` (Update from library). A collision or a
    /// read-only or unreadable table leaves the table as it was.
    pub(crate) fn adopt_into_project_table(
        &mut self,
        sheet: &Path,
        body: &signex_types::schematic::LibSymbol,
    ) {
        let Some(id) = self.document_state.document_project(sheet).map(|p| p.id) else {
            return;
        };
        let Some(project) = self.document_state.project_by_id_mut(id) else {
            return;
        };
        let data = &mut project.data;
        if data.is_from_newer_minor() || data.has_unreadable_lib_symbols() {
            return;
        }
        // A collision was refused before the update ran; nothing to add.
        let _ = data.lib_symbols.adopt(body.clone());
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointer_names_the_project_file_up_from_the_sheet() {
        let project = Path::new("/w/p/Proj.snxprj");
        assert_eq!(
            body_table_pointer(Path::new("/w/p/a.snxsch"), project).as_deref(),
            Some("Proj.snxprj")
        );
        assert_eq!(
            body_table_pointer(Path::new("/w/p/sub/deep/b.snxsch"), project).as_deref(),
            Some("../../Proj.snxprj")
        );
        assert_eq!(
            body_table_pointer(Path::new("/w/x/c.snxsch"), project),
            None
        );
    }

    #[test]
    fn only_up_steps_and_a_project_file_name_are_followed() {
        let sheet = Path::new("/w/p/sub/a.snxsch");
        assert_eq!(
            body_table_path(sheet, "../Proj.snxprj"),
            Some(PathBuf::from("/w/p/Proj.snxprj"))
        );
        assert_eq!(
            body_table_path(sheet, "Proj.snxprj"),
            Some(PathBuf::from("/w/p/sub/Proj.snxprj"))
        );
        for refused in [
            "/etc/Proj.snxprj",
            "other/Proj.snxprj",
            "../Proj.snxsch",
            "Proj.snxprj/..",
            "",
        ] {
            assert_eq!(body_table_path(sheet, refused), None, "{refused:?}");
        }
    }
}

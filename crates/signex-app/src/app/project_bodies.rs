//! The project's library symbol body table in the app (#2212, DECISIONS
//! 2026-11-27). A `snxsch/1.6` sheet read from disk gets its bodies from the
//! `.snxprj` it names; a save of a project sheet first holds the sheet's
//! bodies in the project's table and leaves them out of the sheet file only
//! once the project file on disk holds them. Format and rules:
//! `docs/architecture/snxprj-format.md`, "Library symbol bodies".

use std::path::{Component, Path, PathBuf};

use signex_i18n::{ids, t};
use signex_types::project::ProjectLibSymbols;
use signex_types::schematic::SchematicSheet;

use crate::app::file_extension::has_extension;
use crate::app::state::Hoisted;
use crate::app::unread_sheets::UnreadReason;
use crate::app::untrusted_file::UntrustedRead;
use crate::app::{ProjectId, Signex};
use crate::io_ports::{LocalRegularFiles, RegularFileRead};

/// Largest `.snxprj` a sheet's `body_table` makes the reader parse; a real
/// project file is far smaller.
const MAX_PROJECT_BYTES: u64 = 64 * 1024 * 1024;

/// The `.snxprj` a 1.6 sheet at `sheet_path` names in `body_table`, when the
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
    has_extension(Path::new(name), "snxprj").then(|| dir.join(name))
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

/// Most other `.snxprj` files beside the named one that a reader tries.
const MAX_OTHER_PROJECT_FILES: usize = 8;

/// Give a `snxsch/1.6` sheet read from `sheet_path` its bodies from the
/// project file it names. Blocking; run off the UI thread. When that file is
/// gone or does not hold them (Rename Project or Save Project As gave the
/// project file a new name), the other `.snxprj` files in its folder are
/// tried: a body ref names one body, so any table holding every ref the
/// sheet names gives it the same bodies. Without one the sheet keeps waiting
/// for its bodies: read-only, its parts drawn as missing bodies.
pub(crate) fn hydrate_from_disk(sheet: &mut SchematicSheet, sheet_path: &Path) {
    if !sheet.unknown.bodies_pending {
        return;
    }
    let Some(named) = sheet
        .unknown
        .body_table
        .as_deref()
        .and_then(|pointer| body_table_path(sheet_path, pointer))
    else {
        return;
    };
    if read_table(&named).is_some_and(|table| table.hydrate(sheet)) {
        return;
    }
    for other in other_project_files(&named) {
        if read_table(&other).is_some_and(|table| table.hydrate(sheet)) {
            return;
        }
    }
}

/// Parse the `.snxsch` text read from `path`, a 1.6 sheet given its bodies
/// as [`hydrate_from_disk`] does: the one parse for a reader that looks at
/// symbols or pins. Blocking.
pub(crate) fn parse_sheet(
    text: &str,
    path: &Path,
) -> Result<signex_types::format::SnxSchematic, signex_types::format::FormatError> {
    let mut parsed = signex_types::format::SnxSchematic::parse(text)?;
    hydrate_from_disk(&mut parsed.sheet, path);
    Ok(parsed)
}

/// The `.snxprj` files beside `named` other than it, in name order.
fn other_project_files(named: &Path) -> Vec<PathBuf> {
    let Some(entries) = named.parent().and_then(|dir| std::fs::read_dir(dir).ok()) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.as_path() != named && has_extension(path, "snxprj"))
        .collect();
    found.sort();
    found.truncate(MAX_OTHER_PROJECT_FILES);
    found
}

fn read_table(path: &Path) -> Option<ProjectLibSymbols> {
    read_bodies(path).ok().flatten()
}

/// Blocking: the symbol bodies in the project file at `path`, `None` when it
/// gives none, or why it was not read. The file is read through the port.
pub(crate) fn read_bodies(path: &Path) -> Result<Option<ProjectLibSymbols>, UnreadReason> {
    let disk: &dyn RegularFileRead = &LocalRegularFiles;
    let bytes = (disk.read_capped(path, MAX_PROJECT_BYTES)).map_err(|refused| match refused {
        UntrustedRead::NotARegularFile => UnreadReason::RefusedNotAFile,
        UntrustedRead::TooLarge { bytes } => UnreadReason::OverLimit { bytes },
        UntrustedRead::Io(error) if error.kind() == std::io::ErrorKind::NotFound => {
            UnreadReason::Missing
        }
        UntrustedRead::Io(_) => UnreadReason::ReadFailed,
    })?;
    // A real project file on disk: a legacy marker asks the folder (#2431).
    let on_disk = signex_types::project::files_on_disk(path);
    let data = signex_types::project::parse_project_bytes(path, &bytes, on_disk)
        .map_err(|_| UnreadReason::ReadFailed)?;
    Ok(data.gives_bodies().then_some(data.lib_symbols))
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
            if !data.gives_bodies() {
                return None;
            }
            (project.id, project.path.clone())
        };
        let pointer = body_table_pointer(path, &project_path)?;
        let sheet = self.document_state.engines.get(path)?.document();
        // A sheet with no body gains nothing from 1.6: it keeps its token.
        // One with a part drawn as a missing body embeds, so a 1.6 sheet
        // never names a body its project's table did not hold.
        if sheet.is_read_only() || sheet.lib_symbols.is_empty() || !every_part_has_a_body(sheet) {
            return None;
        }
        // A held project file (#3076) keeps its table as it is: the sheet
        // embeds its bodies, which loses nothing, and the save goes on.
        let edit = crate::extension::EditKind::Edit;
        if self.lease_refusal_line(&project_path, edit).is_some() {
            return None;
        }
        let name = file_name(path);
        match self.document_state.hoist_sheet_bodies(id, path, &name)? {
            Err(collision) => {
                let text = t!(
                    self.ui_state.i18n,
                    ids::PROJECT_BODIES_COLLISION,
                    "sheet" => name,
                    "ref" => collision.body_ref
                )
                .into_string();
                crate::diagnostics::log_warning(text);
                None
            }
            Ok(Hoisted { on_disk: true, .. }) => Some(RefsOnlySave {
                project: id,
                pointer,
            }),
            // New bodies are a change of the project (ADR-0008 D7). Bodies
            // the table already held are not: the project only has to stay
            // unsaved until its file holds them.
            Ok(Hoisted { added, .. }) => {
                if added > 0 {
                    self.document_state.mark_document_dirty(&project_path);
                } else if !self.document_state.is_document_dirty(&project_path) {
                    self.document_state.hold_document_dirty(&project_path);
                }
                None
            }
        }
    }

    /// Give a `snxsch/1.6` sheet about to open at the active path the bodies
    /// of the open project that owns it, when its own `body_table` did not
    /// lead to them (the sheet or the project moved). Without such a project
    /// it stays read-only.
    pub(crate) fn hydrate_from_owning_project(&self, sheet: &mut SchematicSheet) {
        if let Some(path) = self.document_state.active_path.clone() {
            self.hydrate_from_project_of(sheet, &path);
        }
    }

    /// Give a `snxsch/1.6` sheet read from `path` the bodies of the open
    /// project that owns `path`, from memory. `false` when it still waits for
    /// them: no open project owns it, its table lacks one, or the project
    /// was read from a newer minor.
    pub(crate) fn hydrate_from_project_of(&self, sheet: &mut SchematicSheet, path: &Path) -> bool {
        self.document_state.hydrate_sheet_of(sheet, path)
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

    /// Whether the table of the project that owns `sheet` holds a different
    /// body under `body`'s ref; said in Messages. The Update checks this
    /// before it changes anything.
    pub(crate) fn project_table_collides(
        &self,
        sheet: &Path,
        body: &signex_types::schematic::LibSymbol,
    ) -> bool {
        let collision = self
            .document_state
            .document_project(sheet)
            .and_then(|p| p.data.lib_symbols.check(body).err());
        let Some(collision) = collision else {
            return false;
        };
        let text = t!(
            self.ui_state.i18n,
            ids::LIBRARY_UPDATE_PROJECT_COLLISION,
            "ref" => collision.body_ref
        )
        .into_string();
        crate::diagnostics::log_warning(text);
        true
    }

    /// Whether an extension holds the project file of the project that owns
    /// `sheet` (#3076), said in Messages. An Update of every placement asks
    /// this once, before it writes any sheet, since it also changes the
    /// project's table: held, it changes nothing at all.
    pub(crate) fn refuse_whole_update_if_project_leased(&mut self, sheet: &Path) -> bool {
        let Some(id) = self.document_state.document_project(sheet).map(|p| p.id) else {
            return false;
        };
        let edit = crate::extension::EditKind::Edit;
        self.refuse_if_project_leased(id, edit).is_some()
    }

    /// Make `body` the current version of its library symbol in the table of
    /// the project that owns `sheet` (an Update of every placement), and mark
    /// the project unsaved when that changed the table. A read-only or
    /// unreadable table, or a held project file (#3076, said in Messages),
    /// is left as it was. A collision (checked before the
    /// Update with [`Self::project_table_collides`]) changes nothing and is
    /// said in Messages: the sheet then keeps its bodies in its own file.
    pub(crate) fn adopt_into_project_table(
        &mut self,
        sheet: &Path,
        body: &signex_types::schematic::LibSymbol,
    ) {
        let Some((id, project_path)) = self
            .document_state
            .document_project(sheet)
            .map(|p| (p.id, p.path.clone()))
        else {
            return;
        };
        let edit = crate::extension::EditKind::Edit;
        if self.refuse_if_project_leased(id, edit).is_some() {
            return;
        }
        let Some(adopted) = self.document_state.adopt_project_body(id, body) else {
            return;
        };
        match adopted {
            Ok(changed) => {
                if changed {
                    self.document_state.mark_document_dirty(&project_path);
                }
            }
            Err(collision) => {
                let text = t!(
                    self.ui_state.i18n,
                    ids::PROJECT_BODIES_COLLISION,
                    "sheet" => file_name(sheet),
                    "ref" => collision.body_ref
                )
                .into_string();
                crate::diagnostics::log_warning(text);
            }
        }
    }
}

/// Whether every part of `sheet` draws with a body the sheet holds.
fn every_part_has_a_body(sheet: &SchematicSheet) -> bool {
    sheet
        .symbols
        .iter()
        .all(|s| sheet.lib_symbols.contains_key(s.body_key()))
}

fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[cfg(test)]
#[path = "project_bodies_lease_tests.rs"]
mod lease_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::format::{BodyStorage, SnxSchematic};
    use signex_types::project::ProjectData;
    use signex_types::schematic::{LibSymbol, Symbol};

    /// A project folder holding `Proj.snxprj` with one body and a 1.6 sheet
    /// `a.snxsch` drawing with it; the sheet's path and file text.
    fn project_with_a_refs_only_sheet(dir: &Path) -> (PathBuf, String) {
        let body: LibSymbol = serde_json::from_value(serde_json::json!({
            "id": "L:A",
            "pin_name_offset": 0.5,
        }))
        .expect("lib symbol");
        let mut sheet = SchematicSheet::default();
        let key = sheet.embed_body(body).expect("embed");
        sheet.symbols.push(Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: "L:A".into(),
            body_ref: key,
            reference: "U1".into(),
            ..Default::default()
        });
        let mut data: ProjectData = serde_json::from_value(serde_json::json!({
            "name": "Proj", "dir": "", "schematic_root": null, "pcb_file": null,
        }))
        .expect("project");
        data.lib_symbols
            .hoist_sheets([("a.snxsch", &sheet)])
            .expect("hoist");
        signex_types::project::write_project(&dir.join("Proj.snxprj"), &data).expect("write");
        let text = SnxSchematic::new(sheet)
            .write_string_as(BodyStorage::Project {
                table: &data.lib_symbols,
                project_file: "Proj.snxprj",
            })
            .expect("encode");
        let path = dir.join("a.snxsch");
        std::fs::write(&path, &text).expect("write sheet");
        (path, text)
    }

    #[test]
    fn a_sheet_takes_its_bodies_from_the_project_file_it_names() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (path, text) = project_with_a_refs_only_sheet(dir.path());
        let sheet = parse_sheet(&text, &path).expect("parse").sheet;
        assert!(!sheet.is_read_only());
        assert!(sheet.body_of(&sheet.symbols[0]).is_some());
    }

    /// The recovery folder holds no project file: the bodies come from the
    /// one beside the sheet the copy is of.
    #[test]
    fn a_recovery_copy_of_a_sheet_takes_its_bodies_from_the_project_file() {
        use crate::autosave::{RestoredDocument, recovery, sidecar};
        let dir = tempfile::tempdir().expect("tempdir");
        let recovery_dir = dir.path().join("recovery");
        let (path, text) = project_with_a_refs_only_sheet(dir.path());
        sidecar::write(&recovery_dir, &path, text.as_bytes()).expect("a copy");
        let read = recovery::load_document(&recovery_dir, &path).expect("reads");
        let RestoredDocument::Schematic(sheet) = read else {
            panic!("{read:?}");
        };
        assert!(!sheet.is_read_only());
        assert!(sheet.body_of(&sheet.symbols[0]).is_some());
    }

    /// Rename Project and Save Project As give the project file a new name
    /// while closed sheets still name the old one: the project file beside
    /// it holding every body the sheet names gives them.
    #[test]
    fn a_renamed_project_file_still_gives_its_sheets_their_bodies() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (path, text) = project_with_a_refs_only_sheet(dir.path());
        std::fs::rename(
            dir.path().join("Proj.snxprj"),
            dir.path().join("New.snxprj"),
        )
        .expect("rename");
        let sheet = parse_sheet(&text, &path).expect("parse").sheet;
        assert!(!sheet.is_read_only(), "hydrated from New.snxprj");
        assert!(sheet.body_of(&sheet.symbols[0]).is_some());
    }

    /// Another project file beside it that lacks the body gives nothing: the
    /// sheet stays read-only.
    #[test]
    fn a_project_file_without_the_body_leaves_the_sheet_read_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (path, text) = project_with_a_refs_only_sheet(dir.path());
        std::fs::remove_file(dir.path().join("Proj.snxprj")).expect("remove");
        let empty: ProjectData = serde_json::from_value(serde_json::json!({
            "name": "Other", "dir": "", "schematic_root": null, "pcb_file": null,
        }))
        .expect("project");
        signex_types::project::write_project(&dir.path().join("Other.snxprj"), &empty)
            .expect("write");
        let sheet = parse_sheet(&text, &path).expect("parse").sheet;
        assert!(sheet.is_read_only());
        assert!(sheet.body_of(&sheet.symbols[0]).is_none());
    }

    /// A project file from a newer minor whose body has a key this build
    /// does not know (#3301): the body read here is short of the file, so
    /// it gives the sheet nothing and the sheet stays read-only.
    #[test]
    fn a_newer_minor_project_file_leaves_the_sheet_read_only() {
        let dir = tempfile::tempdir().expect("tempdir");
        let (path, text) = project_with_a_refs_only_sheet(dir.path());
        let project = dir.path().join("Proj.snxprj");
        let mut raw: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&project).expect("read")).expect("json");
        raw["format"] = serde_json::json!("snxprj/1.99");
        let bodies = raw["lib_symbols"]["bodies"]
            .as_object_mut()
            .expect("bodies");
        for body in bodies.values_mut() {
            body["future_body_key"] = serde_json::json!(true);
        }
        std::fs::write(&project, raw.to_string()).expect("write");
        let bytes = std::fs::read(&project).expect("read");
        let on_disk = signex_types::project::files_on_disk(&project);
        let data = signex_types::project::parse_project_bytes(&project, &bytes, on_disk)
            .expect("a newer minor opens");
        assert!(data.is_from_newer_minor());
        assert_eq!(data.lib_symbols.refs().count(), 1, "the body reads");

        let sheet = parse_sheet(&text, &path).expect("parse").sheet;
        assert!(sheet.is_read_only());
        assert!(sheet.body_of(&sheet.symbols[0]).is_none());
    }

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

//! Writing a primitive editor's container back to disk (#902).
//!
//! The editor holds a whole `.snxsym` / `.snxfpt` in memory. Writing that
//! copy back would also write stale copies of the primitives it never
//! touched, dropping whatever another Signex window saved to them since. So
//! a save re-reads the file and merges only this editor's changes into it
//! (`signex_library::primitive::container_merge`), under the owning
//! library's cross-process write lock when the file belongs to one.

use super::cascade::SaveLibrary;
use signex_library::LibraryAdapter as _;
use signex_library::{ContainerMerge, FootprintFile, LibraryError, SymbolFile};

/// How a container save treats the file already at the path.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ContainerWrite {
    /// The editor's own file: merge its changes into what is on disk.
    Merge,
    /// A file the user chose to replace (Save As): write the editor's
    /// container whole.
    Replace,
}

/// How a container save writes.
#[derive(Clone, Copy)]
pub(super) struct SaveOptions {
    pub mode: ContainerWrite,
    /// Patch-bump the version of each primitive the save changed, in the
    /// same write (#832).
    pub bump_versions: bool,
    /// Read a `.snxsym` on disk leniently and write the repair: only the
    /// person's Save of a draft that opened repaired (#3129).
    pub write_repair: bool,
    /// Write over another writer's change to a primitive this editor changed
    /// too: the conflict card's Overwrite (#3197). Otherwise such a merge
    /// writes nothing and reports the conflict.
    pub overwrite_their_changes: bool,
}

/// Outcome of a container save.
pub(super) struct ContainerSave {
    pub merge: ContainerMerge,
    /// The new version of each primitive the save bumped (#832), by uuid.
    pub versions: std::collections::HashMap<uuid::Uuid, String>,
    /// The embedded models of the written footprint file (#3107); empty for
    /// a symbol file.
    pub models: signex_library::EmbeddedModels,
    /// The snap grids the footprint file holds after the save, another
    /// window's where this editor left them alone; empty for a symbol file.
    pub grids: Vec<signex_library::FpGrid>,
    /// Another writer changed a primitive this editor changed too
    /// (`merge.overwritten`), and nothing was written (#3197).
    pub conflicted: bool,
}

/// Whether a merge must stop for the conflict card instead of writing: it
/// would replace another writer's change to a primitive this editor changed
/// too (#3197). Siblings changed only on disk merge and are no conflict.
fn stops_for_conflict(options: SaveOptions, merge: &ContainerMerge) -> bool {
    options.mode == ContainerWrite::Merge
        && !options.overwrite_their_changes
        && !merge.overwritten.is_empty()
}

fn rewrite_primitive_file(
    library: &SaveLibrary,
    path: &std::path::Path,
    commit_message: &str,
    rewrite: &mut signex_library::FileRewrite<'_>,
) -> Result<bool, LibraryError> {
    // The adapter commits before it releases the lock. One opened for this
    // save (a nested library that is not mounted) commits like a mounted one.
    if let SaveLibrary::Mounted(adapter) | SaveLibrary::Opened(adapter) = library {
        return adapter.rewrite_file_locked(path, commit_message, rewrite);
    }
    rewrite_unmounted(path, rewrite)
}

/// Rewrite the primitive or library file at `path` through no open library,
/// and commit nothing.
pub(crate) fn rewrite_unmounted(
    path: &std::path::Path,
    rewrite: &mut signex_library::FileRewrite<'_>,
) -> Result<bool, LibraryError> {
    // A file opened on its own may still sit in a library another
    // window has mounted; take that library's lock too.
    match signex_library::enclosing_library_file(path) {
        Some(library) => signex_library::rewrite_file_under_library_lock(&library, path, rewrite),
        None => signex_library::rewrite_file(path, rewrite),
    }
}

pub(super) fn save_symbol_container(
    library: &SaveLibrary,
    path: &std::path::Path,
    editor: &SymbolFile,
    baseline: &SymbolFile,
    now: chrono::DateTime<chrono::Utc>,
    options: SaveOptions,
    commit_message: &str,
) -> Result<ContainerSave, LibraryError> {
    let mut merge = ContainerMerge::default();
    let mut versions = std::collections::HashMap::new();
    let mut conflicted = false;
    rewrite_primitive_file(library, path, commit_message, &mut |current| {
        let whole = || {
            (
                editor.clone(),
                whole_file(editor.symbols.iter().map(|s| s.uuid)),
            )
        };
        let mut repaired = Vec::new();
        let (mut file, m) = match current {
            Some(bytes) if options.mode == ContainerWrite::Merge && !holds_nothing(bytes) => {
                // A file an older build wrote with a control character in a
                // pin table reads repaired only for the person's Save of a
                // draft that opened repaired (#3129); that save writes the
                // repair. Any other save reads strictly and is refused.
                let (disk, repairs) = if options.write_repair {
                    SymbolFile::from_bytes_repairing(bytes)
                } else {
                    SymbolFile::from_bytes(bytes).map(|file| (file, Vec::new()))
                }
                .map_err(|e| unreadable_on_disk(&e))?;
                repaired = repairs;
                editor
                    .merge_into(baseline, disk, now)
                    .or_else(|duplicate| duplicated_uuids(path, duplicate, whole()))?
            }
            _ => whole(),
        };
        if file.symbols.is_empty() {
            return Err(would_be_empty("symbol"));
        }
        merge = m;
        for uuid in repaired.iter().filter_map(|r| r.symbol_uuid) {
            if !merge.changed.contains(&uuid) {
                merge.changed.push(uuid);
            }
        }
        if merge.is_empty() {
            return Ok(None);
        }
        conflicted = stops_for_conflict(options, &merge);
        if conflicted {
            return Ok(None);
        }
        // Bump the primitives this save changed in the same write, so
        // the file never holds an edit at its old version (#832).
        if options.bump_versions {
            versions = super::cascade::bump_symbol_versions(&mut file, &merge.changed);
        }
        file.to_toml_string()
            .map(|text| Some(text.into_bytes()))
            .map_err(|e| LibraryError::Backend(format!("serialize symbol library: {e}")))
    })?;
    Ok(ContainerSave {
        merge,
        versions,
        models: Default::default(),
        grids: Vec::new(),
        conflicted,
    })
}

pub(super) fn save_footprint_container(
    library: &SaveLibrary,
    path: &std::path::Path,
    editor: &FootprintFile,
    baseline: &FootprintFile,
    now: chrono::DateTime<chrono::Utc>,
    options: SaveOptions,
    commit_message: &str,
) -> Result<ContainerSave, LibraryError> {
    let mut merge = ContainerMerge::default();
    let mut versions = std::collections::HashMap::new();
    let mut models = signex_library::EmbeddedModels::default();
    let mut grids = Vec::new();
    let mut conflicted = false;
    rewrite_primitive_file(library, path, commit_message, &mut |current| {
        let whole = || {
            (
                editor.clone(),
                whole_file(editor.footprints.iter().map(|f| f.uuid)),
            )
        };
        let (mut file, m) = match current {
            Some(bytes) if options.mode == ContainerWrite::Merge && !holds_nothing(bytes) => {
                let disk = FootprintFile::from_bytes(bytes).map_err(|e| unreadable_on_disk(&e))?;
                editor
                    .merge_into(baseline, disk, now)
                    .or_else(|duplicate| duplicated_uuids(path, duplicate, whole()))?
            }
            _ => whole(),
        };
        if file.footprints.is_empty() {
            return Err(would_be_empty("footprint"));
        }
        merge = m;
        // Also when there is nothing to write: these are the file's own then.
        grids.clone_from(&file.grids);
        if merge.is_empty() {
            return Ok(None);
        }
        conflicted = stops_for_conflict(options, &merge);
        if conflicted {
            return Ok(None);
        }
        // Bump the primitives this save changed in the same write, so
        // the file never holds an edit at its old version (#832).
        if options.bump_versions {
            versions = super::cascade::bump_footprint_versions(&mut file, &merge.changed);
        }
        // #3107: a model the library keeps only in `step/` is embedded now;
        // the `step/` file is left in place.
        if let Some(step_dir) = legacy_step_dir(library, path) {
            file.embed_models_from_step_dir(&step_dir);
        }
        let text = file
            .to_toml_string()
            .map_err(|e| LibraryError::Backend(format!("serialize footprint library: {e}")))?;
        models = file.models.clone();
        Ok(Some(text.into_bytes()))
    })?;
    Ok(ContainerSave {
        merge,
        versions,
        models,
        grids,
        conflicted,
    })
}

/// The `step/` folder of the library holding `path`, where libraries
/// written before #3107 keep their STEP models.
fn legacy_step_dir(library: &SaveLibrary, path: &std::path::Path) -> Option<std::path::PathBuf> {
    if let SaveLibrary::Mounted(adapter) | SaveLibrary::Opened(adapter) = library {
        return Some(adapter.step_dir());
    }
    step_dir_of_file(path)
}

/// The `step/` folder of the library whose folder holds the file `path`.
pub(super) fn step_dir_of_file(path: &std::path::Path) -> Option<std::path::PathBuf> {
    let library = signex_library::enclosing_library_file(path)?;
    Some(library.parent()?.join("step"))
}

/// An empty file (created before its first save) has nothing to merge
/// with or to lose.
fn holds_nothing(bytes: &[u8]) -> bool {
    bytes.iter().all(u8::is_ascii_whitespace)
}

/// A file that does not exist yet, is empty, or is being replaced, is
/// written whole.
fn whole_file(uuids: impl Iterator<Item = uuid::Uuid>) -> ContainerMerge {
    ContainerMerge {
        changed: uuids.collect(),
        overwritten: Vec::new(),
    }
}

/// A container holding two primitives with one uuid cannot be merged by
/// uuid. When the file had them already (an old or hand-edited file), it is
/// written whole, as before #902, and the user is told. When only the file
/// on disk has them, another writer added them since this editor loaded it,
/// and writing over it would drop that writer's change, so the save is
/// refused.
fn duplicated_uuids<F>(
    path: &std::path::Path,
    duplicate: signex_library::DuplicatedUuid,
    whole: (F, ContainerMerge),
) -> Result<(F, ContainerMerge), LibraryError> {
    match duplicate {
        signex_library::DuplicatedUuid::InEditorCopy => {
            tracing::warn!(
                target: "signex::library",
                path = %path.display(),
                "saved the whole file, not merged: it holds two primitives with one uuid, so a \
                 change another window saved to it since it was opened is lost: {}",
                path.display(),
            );
            Ok(whole)
        }
        signex_library::DuplicatedUuid::OnDisk => Err(LibraryError::Backend(
            "the save was refused so the file is not overwritten: another program gave two \
             of its primitives one uuid since it was opened"
                .into(),
        )),
    }
}

/// The file on disk no longer parses (another program wrote it). Refuse
/// rather than overwrite it with this editor's copy.
fn unreadable_on_disk(error: &dyn std::fmt::Display) -> LibraryError {
    LibraryError::Backend(format!(
        "the save was refused so the file is not overwritten: it no longer parses on disk \
         ({error})"
    ))
}

/// Each window deleted a different primitive, and together they would
/// leave none. A container with no primitive cannot be opened again.
fn would_be_empty(kind: &str) -> LibraryError {
    LibraryError::Backend(format!(
        "the save was refused: it would leave no {kind} in the file, which could then not be \
         opened again (other windows deleted the rest since it was opened here)"
    ))
}

/// Tell the user which primitives this save replaced or deleted after
/// another window had changed them: the save the conflict card's Overwrite
/// ran, where the editor's version wins (#3197).
pub(super) fn report_overwritten(path: &std::path::Path, replaced: &[String], deleted: &[String]) {
    for (names, done) in [(replaced, "replaced"), (deleted, "deleted")] {
        if names.is_empty() {
            continue;
        }
        // The action leads: the Messages panel cuts long lines, and the
        // path is the long part.
        tracing::warn!(
            target: "signex::library",
            path = %path.display(),
            "this save {done} another window's change to {}: {}",
            names.join(", "),
            path.display(),
        );
    }
}

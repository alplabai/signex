//! The blocking half of a sheet or board rename.

use std::path::{Path, PathBuf};

use super::move_file::{move_back, move_file};
use crate::app::parent_reference_disk::{ParentDiskOutcomes, Renamed, patch_parents};
use crate::app::path_ops::{ParentSheets, ReferenceRewrite, RenameIoError};
use crate::app::project_entry_disk::{EntryPatch, retarget_sheet_entry};
use crate::app::state::scope::CaseFold;
use crate::persist::SaveBarrier;

/// Moves one file. Also reads the parent sheets a reference rewrite will
/// need, so the completion never reads a file inside `update`.
pub struct RenameJob {
    pub from: PathBuf,
    pub to: PathBuf,
    pub saves: SaveBarrier,
    pub parents_to_read: Vec<PathBuf>,
    /// The owning project's saved `.snxprj` and case rules, with the new file
    /// name: its entry for `from` is re-pointed in the same job, so the saved
    /// project never names a file that is gone (#1821).
    pub project: Option<ProjectEntryPatch>,
    /// Every parent reference to the file: re-pointed on disk once the move
    /// and the project entry have landed (#1849).
    pub rewrites: Vec<ReferenceRewrite>,
    /// The saved parents to scan for references to the file, which may be
    /// more than `rewrites` names (#1849).
    pub parent_candidates: Vec<PathBuf>,
    pub fold: CaseFold,
}

/// A finished rename job: the move and project patch, the parents read for the
/// in-memory fallback, and what the saved parents took.
pub type RenameJobDone = (
    Result<EntryPatch, RenameIoError>,
    ParentSheets,
    ParentDiskOutcomes,
);

/// The saved project a rename commits its entry change to.
pub struct ProjectEntryPatch {
    pub project_file: PathBuf,
    pub new_name: String,
    pub fold: CaseFold,
}

impl RenameJob {
    pub fn run(self) -> RenameJobDone {
        // A write still running for this file would recreate the old name or
        // land after the move; let it finish first. New writes are refused
        // while the operation is registered, so nothing can start after this.
        self.saves.wait();
        let parents = read_parent_sheets(&self.parents_to_read);
        let result = self.move_and_patch();
        // The file moved and the project follows (or had nothing to patch):
        // the parents' saved references must follow it too, whatever the
        // project said. A failed move or a moved-back file changes none.
        let parent_disk = if result.is_ok() {
            let new_name = self.to.file_name().unwrap_or_default().to_string_lossy();
            let renamed = Renamed {
                old: &self.from,
                new_name: &new_name,
                fold: self.fold,
            };
            patch_parents(&self.parent_candidates, &self.rewrites, &renamed)
        } else {
            ParentDiskOutcomes::new()
        };
        (result, parents, parent_disk)
    }

    /// Move the file, then re-point the saved project's entry. When the
    /// project cannot be written the move is undone, so disk never holds a
    /// renamed file under an unrenamed project (#1821).
    fn move_and_patch(&self) -> Result<EntryPatch, RenameIoError> {
        move_file(&self.from, &self.to)?;
        let Some(project) = &self.project else {
            return Ok(EntryPatch::NotListed);
        };
        retarget_sheet_entry(
            &project.project_file,
            &self.from,
            &project.new_name,
            project.fold,
        )
        .map_err(|e| RenameIoError::ProjectNotPatched {
            reason: format!("the project file could not be written ({e})"),
            moved_back: move_back(&self.to, &self.from),
        })
    }
}

fn read_parent_sheets(paths: &[PathBuf]) -> ParentSheets {
    paths
        .iter()
        .map(|path| (path.clone(), read_sheet(path).map(Box::new)))
        .collect()
}

fn read_sheet(path: &Path) -> Result<signex_types::schematic::SchematicSheet, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("could not be read: {e}"))?;
    let mut sheet = signex_types::format::SnxSchematic::parse(&text)
        .map(|parsed| parsed.sheet)
        .map_err(|e| format!("could not be parsed: {e}"))?;
    // A parent left unsaved compares its save with these bytes (#2760).
    sheet.unknown.source_hash = Some(Box::new(
        crate::persist::ContentHash::of(text.as_bytes()).to_raw(),
    ));
    crate::app::project_bodies::hydrate_from_disk(&mut sheet, path);
    Ok(sheet)
}

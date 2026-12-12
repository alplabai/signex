//! The read of a library device sheet (#3511): the file a device sheet
//! symbol's link names inside its library, for the stale check and Open
//! Device Sheet. The link's path is resolved under the library folder by
//! the child reference rule, so a `..` or an absolute path cannot leave it,
//! and read by `project_sheets::read_confined` with the library folder as
//! the confinement, so a symlink out of the library is refused on the
//! opened file. Nothing here touches the disk itself. Blocking: run it off
//! the update thread.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::schematic::SchematicSheet;

use super::stale::{LibrarySheetJob, LibrarySheetRead};
use crate::app::project_sheets::{read_confined, resolve_child_reference_quiet};

/// The file `path` (a link's path, `/`-separated) names under the library
/// folder `root`; refused when it leads out of the folder.
pub(crate) fn library_sheet_file(root: &Path, path: &str) -> Result<PathBuf, String> {
    resolve_child_reference_quiet(root, path)
        .map_err(|_| format!("{path} leads out of the library folder"))
}

/// Blocking: the library sheet at `path` under `root`, parsed, or why not.
pub(crate) fn read_library_sheet(root: &Path, path: &str) -> Result<SchematicSheet, String> {
    let file = library_sheet_file(root, path)?;
    let roots = crate::app::document_ids::ConfineRoots::folder(root);
    let text = match read_confined(Some(&roots), &file) {
        Ok(Some(text)) => text,
        Ok(None) => return Err(format!("there is no file at {}", file.display())),
        Err(why) => return Err(why.to_string()),
    };
    signex_types::format::SnxSchematic::parse(&text)
        .map(|parsed| parsed.sheet)
        .map_err(|why| format!("it could not be parsed ({why})"))
}

/// Blocking: each job's library sheet, in job order.
pub(crate) fn read_library_sheets(jobs: &[LibrarySheetJob]) -> Vec<LibrarySheetRead> {
    jobs.iter()
        .map(|job| LibrarySheetRead {
            key: job.key.clone(),
            read: read_library_sheet(&job.root, &job.key.path).map(Arc::new),
        })
        .collect()
}

//! Re-pointing a project-local library entry of the saved `.snxprj` (#739),
//! with the disk behind a port (ADR-0006), so the write can keep a linked
//! project file a link (#3829).

use std::ffi::OsStr;
use std::path::Path;

use super::{LibraryEntryKind, LibraryRetarget, ProjectData, ProjectError};

/// The saved project file as a port: the caller hands in the disk.
pub trait SavedProjectFile {
    /// Blocking: the project saved at `path`; `Ok(None)` when there is none.
    fn read(&self, path: &Path) -> Result<Option<ProjectData>, ProjectError>;

    /// Blocking: replace the project saved at `path` with `data` all at once.
    /// A link to a regular file is written through and stays a link.
    fn write(&self, path: &Path, data: &ProjectData) -> Result<(), ProjectError>;

    /// Blocking: put `bytes` back as the project saved at `path`, byte for
    /// byte (a delete's restore, #3960). A link to a regular file is written
    /// through and stays a link; a missing folder is not created.
    fn write_bytes(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()>;
}

/// [`super::retarget_library_entry`] through `files`. The file is read
/// first, so a corrupt project is reported and never overwritten.
pub fn retarget_library_entry_with(
    files: &dyn SavedProjectFile,
    project_file: &Path,
    old_library: &Path,
    new_file_name: &OsStr,
) -> Result<LibraryRetarget, ProjectError> {
    let Some(mut data) = files.read(project_file)? else {
        return Ok(LibraryRetarget::NoProjectFile);
    };
    let outcome = retarget_entries(&mut data, old_library, new_file_name);
    if outcome == LibraryRetarget::Patched {
        files.write(project_file, &data)?;
    }
    Ok(outcome)
}

/// Point every project-local entry of `data` for `old_library` at a file
/// named `new_file_name` in the same folder; a relative entry stays
/// relative. [`LibraryRetarget::Patched`] when one moved.
pub(super) fn retarget_entries(
    data: &mut ProjectData,
    old_library: &Path,
    new_file_name: &OsStr,
) -> LibraryRetarget {
    let mut patched = false;
    let mut other_kind = false;
    for i in 0..data.libraries.len() {
        if data.resolve_library_path(&data.libraries[i]) != old_library {
            continue;
        }
        if data.libraries[i].kind == LibraryEntryKind::ProjectLocal {
            let entry = &mut data.libraries[i];
            entry.path = entry.path.with_file_name(new_file_name);
            patched = true;
        } else {
            other_kind = true;
        }
    }
    if patched {
        LibraryRetarget::Patched
    } else if other_kind {
        LibraryRetarget::ListedAsDifferentKind
    } else {
        LibraryRetarget::NotListed
    }
}

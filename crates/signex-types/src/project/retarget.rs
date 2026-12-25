//! Re-pointing a project-local library entry of a project (#739): pure, so
//! whoever holds the file writes it (ADR-0006).

use std::ffi::OsStr;
use std::path::Path;

use super::{LibraryEntryKind, LibraryRetarget, ProjectData};

/// Point every project-local entry of `data` for `old_library` at a file
/// named `new_file_name` in the same folder; a relative entry stays
/// relative. [`LibraryRetarget::Patched`] when one moved.
pub fn retarget_entries(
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

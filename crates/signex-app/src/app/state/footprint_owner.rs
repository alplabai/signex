//! The open project a footprint file belongs to (#3803), read from the open
//! projects' library lists and folders, with no IO. A footprint in a library
//! belongs to the one open project that lists that library as its own
//! (project-local); a footprint in no listed library belongs to the deepest
//! open project folder that holds it. See `docs/AGENT_SOCKET.md`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_types::project::LibraryEntryKind;

use super::scope::{owning_libraries, path_key_with};
use super::{DocumentState, LoadedProject};

/// Why no open project owns a footprint in a library an open project lists.
/// Each names the library's `.snxlib` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FootprintRefusal {
    /// An open project lists the library as shared or global.
    SharedLibrary(PathBuf),
    /// More than one open project lists the library.
    ListedByMany(PathBuf),
}

/// Whether `path` names a footprint file (`.snxfpt`, any case).
pub(crate) fn is_footprint_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("snxfpt"))
}

impl DocumentState {
    /// The open project the footprint at `path` belongs to, `Ok(None)` when
    /// none holds it. Its library is the deepest library an open project
    /// lists whose folder holds it; listed shared or global by any open
    /// project, or listed by more than one, it is refused.
    pub(crate) fn footprint_owner(
        &self,
        path: &Path,
    ) -> Result<Option<&LoadedProject>, FootprintRefusal> {
        let listings: Vec<(&LoadedProject, LibraryEntryKind, PathBuf)> = (self.projects.iter())
            .flat_map(|p| {
                let file = |e| p.data.resolve_library_path(e);
                (p.data.libraries.iter()).map(move |e| (p, e.kind, file(e)))
            })
            .collect();
        let files: Vec<PathBuf> = listings.iter().map(|(_, _, file)| file.clone()).collect();
        let fold = self.identity_decision(path).fold;
        let libraries = owning_libraries(path, &files, fold);
        let Some(library) = libraries.first().map(|lib| (*lib).clone()) else {
            return Ok(self.ownership_index().holding_folder(&self.projects, path));
        };
        let keys: HashSet<String> = (libraries.iter())
            .map(|lib| path_key_with(lib, fold))
            .collect();
        let listed: Vec<_> = (listings.iter())
            .filter(|(_, _, file)| keys.contains(&path_key_with(file, fold)))
            .collect();
        if (listed.iter()).any(|(_, kind, _)| *kind != LibraryEntryKind::ProjectLocal) {
            return Err(FootprintRefusal::SharedLibrary(library));
        }
        let owner = listed[0].0;
        if (listed.iter()).any(|(p, _, _)| p.id != owner.id) {
            return Err(FootprintRefusal::ListedByMany(library));
        }
        Ok(Some(owner))
    }
}

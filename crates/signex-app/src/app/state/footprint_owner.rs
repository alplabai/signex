//! The open project a footprint file belongs to (#3803), read from the open
//! projects' library lists and folders and the open libraries, with no IO.
//! A footprint in a library belongs to the one open project that lists that
//! library as its own (project-local); a footprint in no library belongs to
//! the one open project whose folder is the deepest holding it. Anything
//! else belongs to no project (Hakan, 2026-12-11, on #3831). See
//! `docs/AGENT_SOCKET.md`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_types::lexical_path::windows_rooted_on_another_host;
use signex_types::project::LibraryEntryKind;

use super::scope::{owning_libraries, path_key_with};
use super::{DocumentState, LoadedProject};

/// Why a footprint belongs to no project. Each names the `.snxlib` file or
/// the folder that decided it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FootprintRefusal {
    /// An open project lists the footprint's library as shared or global.
    SharedLibrary(PathBuf),
    /// The footprint's library is open in the app, and no open project
    /// lists it.
    UnlistedLibrary(PathBuf),
    /// More than one open project lists the footprint's library.
    ListedByMany(PathBuf),
    /// No library holds the footprint, and the deepest folder holding it is
    /// the folder of more than one open project.
    FolderOfMany(PathBuf),
}

/// Whether `path` names a footprint file (`.snxfpt`, any case).
pub(crate) fn is_footprint_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("snxfpt"))
}

impl DocumentState {
    /// The `.snxlib` files of the libraries now open in the app, which the
    /// shell hands over (`Signex::sync_open_library_files`).
    pub(crate) fn replace_open_library_files(&mut self, files: Vec<PathBuf>) {
        self.open_library_files = files;
    }

    /// The open project the footprint at `path` belongs to, `Ok(None)` when
    /// no library and no open project folder holds it. Its library is the
    /// deepest one whose folder holds it, among the libraries open projects
    /// list and those open in the app ([`Self::open_library_files`]). The
    /// refusals are checked in [`FootprintRefusal`]'s order.
    pub(crate) fn footprint_owner(
        &self,
        path: &Path,
    ) -> Result<Option<&LoadedProject>, FootprintRefusal> {
        let listings: Vec<(&LoadedProject, LibraryEntryKind, PathBuf)> = (self.projects.iter())
            .flat_map(|p| {
                let file = |e| p.data.resolve_library_path(e);
                // A `C:\…` entry read on macOS or Linux joins the project
                // folder as one file name, so its folder, the project's,
                // would hold every footprint in it: it holds none (#3831).
                (p.data.libraries.iter())
                    .filter(|e| !windows_rooted_on_another_host(&e.path))
                    .map(move |e| (p, e.kind, file(e)))
            })
            // A path still not absolute (a project with no folder) names no
            // folder, as in `unopened_block_diagram`: its parent `""` would
            // hold all.
            .filter(|(_, _, file)| file.is_absolute())
            .collect();
        let files: Vec<PathBuf> = (listings.iter().map(|(_, _, file)| file.clone()))
            .chain(self.open_library_files.iter().cloned())
            .collect();
        let fold = self.identity_decision(path).fold;
        let libraries = owning_libraries(path, &files, fold);
        let Some(library) = libraries.first().map(|lib| (*lib).clone()) else {
            return self.folder_owner(path);
        };
        let keys: HashSet<String> = (libraries.iter())
            .map(|lib| path_key_with(lib, fold))
            .collect();
        let listed: Vec<_> = (listings.iter())
            .filter(|(_, _, file)| keys.contains(&path_key_with(file, fold)))
            .collect();
        if let Some((_, _, shared)) =
            (listed.iter()).find(|(_, kind, _)| *kind != LibraryEntryKind::ProjectLocal)
        {
            return Err(FootprintRefusal::SharedLibrary(shared.clone()));
        }
        let listed_keys: HashSet<String> = (listed.iter())
            .map(|(_, _, file)| path_key_with(file, fold))
            .collect();
        let unlisted = |lib: &&&PathBuf| !listed_keys.contains(&path_key_with(lib, fold));
        if let Some(open) = libraries.iter().find(unlisted) {
            return Err(FootprintRefusal::UnlistedLibrary((*open).clone()));
        }
        let Some(&&(owner, _, _)) = listed.first() else {
            return Err(FootprintRefusal::UnlistedLibrary(library));
        };
        if (listed.iter()).any(|(p, _, _)| p.id != owner.id) {
            return Err(FootprintRefusal::ListedByMany(library));
        }
        Ok(Some(owner))
    }

    /// The owner of a footprint no library holds: the one open project whose
    /// folder is the deepest holding it.
    fn folder_owner(&self, path: &Path) -> Result<Option<&LoadedProject>, FootprintRefusal> {
        let holders = (self.ownership_index()).deepest_holding_folders(&self.projects, path);
        match holders.as_slice() {
            [] => Ok(None),
            [owner] => Ok(Some(*owner)),
            [first, ..] => Err(FootprintRefusal::FolderOfMany(first.dir().to_path_buf())),
        }
    }
}

//! #3571: the libraries a request on the agent channel may name. A run reaches
//! the libraries its `document`'s project lists in `project.data.libraries`,
//! and no other open project's. The window and a headless run keep every open
//! library (`agent.serving` is false for them). Rules: `docs/AGENT_SOCKET.md`,
//! "Library scope".

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use super::{CommandArgs, OperandValue};
use crate::app::Signex;
use crate::app::project_sheets::lexically_normalize;
use crate::app::state::LoadedProject;
use crate::app::state::project_case::fold_of;
use crate::app::state::scope::path_key_with;
use crate::library::state::OpenLibrary;

/// The refusal for a library outside the document's project. One text for a
/// library that is open elsewhere and one that is not open at all, so the
/// answer does not tell which exists.
pub(crate) fn outside_project(named: &str) -> String {
    format!(
        "library `{}` is not a library of the document's project; a run on the agent channel \
         reaches only the libraries its project lists",
        named.trim()
    )
}

/// Whether `project` lists `library`: by its id, or by the path of its
/// `.snxlib` file or folder (a relative one read from the project folder).
fn project_lists(project: &LoadedProject, library: &OpenLibrary) -> bool {
    let fold = fold_of(Some(project));
    let key = |path: &Path| path_key_with(&lexically_normalize(path), fold);
    let root = key(&library.root);
    let folder = library.root.parent().map(key);
    project.data.libraries.iter().any(|entry| {
        if entry.library_id == Some(library.library_id) {
            return true;
        }
        let listed = key(&project.dir().join(&entry.path));
        listed == root || Some(&listed) == folder.as_ref()
    })
}

impl Signex {
    /// The project that scopes a request: the one the `document` operand
    /// names, else, while an agent's edit list runs, the one that owns its
    /// target sheet. Never the person's active tab.
    fn library_scope_project(&self, args: &CommandArgs) -> Option<&LoadedProject> {
        let docs = &self.document_state;
        match args.operand("document") {
            Some(OperandValue::Document(target)) => self.project_named(target).ok(),
            _ if docs.agent_edit_running() => docs
                .edit_path()
                .and_then(|path| docs.document_project(path)),
            _ => None,
        }
    }

    /// Whether the request `args` may use `library`: always off the agent
    /// channel; on it, only when the scoping project lists the library.
    pub(crate) fn library_in_scope(&self, library: &OpenLibrary, args: &CommandArgs) -> bool {
        if !self.agent.serving {
            return true;
        }
        self.library_scope_project(args)
            .is_some_and(|project| project_lists(project, library))
    }

    /// [`Self::open_library_named`], narrowed to the request's scope on the
    /// agent channel. A library outside it and one that is not open get the
    /// same refusal ([`outside_project`]).
    pub(crate) fn open_library_scoped(
        &self,
        named: &str,
        args: &CommandArgs,
    ) -> Result<&OpenLibrary, String> {
        let found = self.open_library_named(named);
        if !self.agent.serving {
            return found;
        }
        match found {
            Ok(library) if self.library_in_scope(library, args) => Ok(library),
            _ => Err(outside_project(named)),
        }
    }

    /// Whether the open library `id` is in the request's scope.
    pub(crate) fn library_id_in_scope(&self, id: Uuid, args: &CommandArgs) -> bool {
        self.library
            .open_libraries
            .iter()
            .find(|library| library.library_id == id)
            .is_some_and(|library| self.library_in_scope(library, args))
    }

    /// The ids of the open libraries `project` lists, on the agent channel;
    /// `None` off it, meaning every open library. A `None` project on the
    /// channel lists none.
    pub(crate) fn project_library_ids(
        &self,
        project: Option<&LoadedProject>,
    ) -> Option<HashSet<Uuid>> {
        self.agent.serving.then(|| {
            self.library
                .open_libraries
                .iter()
                .filter(|library| project.is_some_and(|p| project_lists(p, library)))
                .map(|library| library.library_id)
                .collect()
        })
    }

    /// [`Self::project_library_ids`] of the project the request `args` names.
    pub(crate) fn library_scope_ids(&self, args: &CommandArgs) -> Option<HashSet<Uuid>> {
        self.project_library_ids(self.library_scope_project(args))
    }

    /// The drift report's `lib_id` -> library/part names, kept to the libraries
    /// in `allowed` (`None` keeps all), so a BOM's LibRef column names no
    /// library outside the scope.
    pub(crate) fn names_in_scope(
        &self,
        allowed: Option<&HashSet<Uuid>>,
    ) -> std::collections::HashMap<String, String> {
        self.library
            .drift
            .names
            .iter()
            .filter(|(lib_id, _)| {
                allowed.is_none_or(|ids| {
                    crate::library::drift::library_of(lib_id).is_some_and(|id| ids.contains(&id))
                })
            })
            .map(|(lib_id, name)| (lib_id.clone(), name.clone()))
            .collect()
    }

    /// The open libraries' ids and files that the request may read: all of
    /// them off the agent channel, the scoping project's on it.
    pub(crate) fn scoped_open_library_roots(&self, args: &CommandArgs) -> Vec<(Uuid, PathBuf)> {
        self.library
            .open_libraries
            .iter()
            .filter(|library| self.library_in_scope(library, args))
            .map(|library| (library.library_id, library.root.clone()))
            .collect()
    }
}

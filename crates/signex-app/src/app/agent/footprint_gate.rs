//! The document gate on a footprint (#3803): an agent acts on a footprint
//! open in a tab only when it belongs to an open project
//! (`DocumentState::footprint_owner`). A shared or global library, one more
//! than one open project lists, and an open library its project does not
//! list as its own are refused with that reason. See `docs/AGENT_SOCKET.md`.

use std::path::{Path, PathBuf};

use signex_commands::DocumentTarget;
use signex_types::project::LibraryEntryKind;

use crate::app::state::scope::path_key_with;
use crate::app::state::{FootprintRefusal, LoadedProject};
use crate::app::{DocumentKey, Signex};

/// What every footprint refusal ends with: the rule it broke.
const OWN_LIBRARY_ONLY: &str = "an agent edits footprints only in a library that one open project lists as its own (project-local)";

impl Signex {
    /// Why an agent may not act on the open footprint `target` names; `None`
    /// when it may, or when `target` names no open footprint. The request's
    /// own Messages line carries the reason (`answer_agent`).
    pub(super) fn footprint_refusal(&self, target: &DocumentTarget) -> Option<String> {
        let footprints = (self.all_document_entries().into_iter())
            .filter(|entry| matches!(entry.key, Some(DocumentKey::Footprint(_))))
            .collect();
        let entry = self.entry_named(footprints, target)?;
        let (name, path) = (&entry.name, entry.path.as_deref()?);
        // The reason before the path: Messages keeps a line's first 160 bytes.
        let (why, library) = match self.document_state.footprint_owner(path) {
            Err(FootprintRefusal::SharedLibrary(library)) => {
                ("a shared or global library", library)
            }
            Err(FootprintRefusal::ListedByMany(library)) => {
                ("a library more than one open project lists", library)
            }
            Ok(owner) => (
                "an open library no open project lists as its own",
                self.unlisted_library(path, owner)?,
            ),
        };
        let library = library.display();
        Some(format!("{name} is in {why}, {library}: {OWN_LIBRARY_ONLY}"))
    }

    /// The open library a save of the footprint at `path` writes through,
    /// when `owner` does not list it as project-local; `None` when it does or
    /// when no open library holds the footprint.
    fn unlisted_library(&self, path: &Path, owner: Option<&LoadedProject>) -> Option<PathBuf> {
        let fold = self.identity_fold_for(path);
        let library = self.library.write_target_library(path, fold)?;
        let key = path_key_with(&library.root, fold);
        let lists = |p: &LoadedProject| {
            (p.data.libraries.iter()).any(|e| {
                e.kind == LibraryEntryKind::ProjectLocal
                    && path_key_with(&p.data.resolve_library_path(e), fold) == key
            })
        };
        (!owner.is_some_and(lists)).then(|| library.root.clone())
    }
}

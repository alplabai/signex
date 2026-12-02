//! What a library-server library does not have: a git repository, a history
//! and files beside its library file (#3425).
//!
//! A control for such a feature is hidden when the library is a server one
//! (the view asks [`LibraryState::is_server_library_at`], which reads state
//! only), and a path that still reaches the feature (a key, a command, an
//! agent) is refused with a Messages line naming the feature.

use std::path::Path;

use signex_i18n::MessageId;

use super::state::{LibraryState, OpenLibrary};
use crate::app::CaseFold;

/// A feature a library-server library refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerFeature {
    /// "Commit now" of saved changes no git commit holds.
    CommitNow,
    /// The History panel of the library.
    History,
    /// Restoring the library from a History entry.
    HistoryRestore,
    /// Enable Version Control on the library's folder.
    VersionControl,
    /// Writing a symbol or footprint container file.
    PrimitiveFiles,
    /// Re-initialising the library's git repository.
    GitRepair,
}

impl ServerFeature {
    /// The catalog message that refuses the feature; its argument is
    /// `library`, the library's name.
    pub fn refusal_id(self) -> MessageId {
        use signex_i18n::ids;
        match self {
            Self::CommitNow => ids::LIBRARY_SERVER_NO_COMMIT,
            Self::History => ids::LIBRARY_SERVER_NO_HISTORY,
            Self::HistoryRestore => ids::LIBRARY_SERVER_NO_RESTORE,
            Self::VersionControl => ids::LIBRARY_SERVER_NO_VERSION_CONTROL,
            Self::PrimitiveFiles => ids::LIBRARY_SERVER_NO_PRIMITIVE_FILES,
            Self::GitRepair => ids::LIBRARY_SERVER_NO_GIT_REPAIR,
        }
    }
}

impl LibraryState {
    /// Whether the library whose file is `root` is mounted from a library
    /// server. `false` for a library that is not mounted.
    pub fn is_server_library_at(&self, root: &Path) -> bool {
        self.library_at(root)
            .is_some_and(|lib| self.database.is_database(&self.set, lib.library_id))
    }

    /// The server library a write to the file `path` would go through: the
    /// mounted library the save picks for it, when that one is a server
    /// library.
    pub fn server_library_owning(&self, path: &Path, fold: CaseFold) -> Option<&OpenLibrary> {
        self.write_target_library(path, fold)
            .filter(|lib| self.database.is_database(&self.set, lib.library_id))
    }
}

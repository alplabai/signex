//! A footprint save through a library that the project holding the file does
//! not list as project-local (#3835): an agent's save is refused, a person's
//! writes and is warned in Messages. The library is the nearest `.snxlib`
//! above the file, which only the disk can tell, so the worker finds it
//! (`SaveLibrary::resolve`) and asks [`ProjectLocalCheck::verdict`], which
//! compares path keys and does no IO. The socket's document gate and
//! `DocumentState::project_of` stay IO-free.

use std::path::Path;
use std::sync::Arc;

use signex_i18n::{Arg, I18n, ids};
use signex_types::path_key::{CaseFold, fold_key};
use signex_types::project::LibraryEntryKind;

use crate::app::Signex;
use crate::app::state::scope::path_is_under;

/// What the worker needs to judge the library a footprint save goes through.
pub(super) struct ProjectLocalCheck {
    /// The name of the open project whose folder holds the file.
    project: String,
    /// That project's path rules; `listed` was keyed under them.
    fold: CaseFold,
    /// The keys of the libraries the project lists as project-local.
    listed: Vec<String>,
    /// An agent asked for the save. A person's save is only warned.
    by_agent: bool,
    i18n: Arc<I18n>,
}

/// What a footprint save does through the library it goes through.
pub(super) enum Verdict {
    /// The project lists the library as project-local: write.
    Listed,
    /// Write, then say this line in Messages.
    Warned(String),
    /// Write nothing, for this reason.
    Refused(String),
}

impl ProjectLocalCheck {
    /// The verdict for a save through the `.snxlib` at `library`.
    pub(super) fn verdict(&self, library: &Path) -> Verdict {
        if self.listed.contains(&fold_key(library, self.fold)) {
            return Verdict::Listed;
        }
        let name = library.file_name().map_or_else(
            || library.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let args: [(&str, Arg); 2] = [
            ("project", self.project.clone().into()),
            ("library", name.into()),
        ];
        if self.by_agent {
            let id = ids::LIBRARY_SAVE_NOT_PROJECT_LOCAL_REFUSED;
            Verdict::Refused(self.i18n.message_plain(id, &args))
        } else {
            let id = ids::LIBRARY_SAVE_NOT_PROJECT_LOCAL_WARNING;
            Verdict::Warned(self.i18n.message_plain(id, &args))
        }
    }
}

impl Signex {
    /// The check for a save of the footprint editor at `path`, under the
    /// origin running now. `None` for a symbol, and for a file no open
    /// project's folder holds. The deepest such folder wins, the earlier
    /// project on a tie, as for an Export Job.
    pub(super) fn project_local_check(&self, path: &Path) -> Option<ProjectLocalCheck> {
        let docs = &self.document_state;
        if !docs.footprint_editors.contains_key(path) {
            return None;
        }
        let project = (docs.projects.iter())
            .filter(|p| !p.dir().as_os_str().is_empty())
            .filter(|p| path_is_under(path, p.dir(), p.case_fold))
            .min_by_key(|p| std::cmp::Reverse(p.dir().components().count()))?;
        let listed = (project.data.libraries.iter())
            .filter(|entry| entry.kind == LibraryEntryKind::ProjectLocal)
            .map(|entry| fold_key(&project.dir().join(&entry.path), project.case_fold))
            .collect();
        Some(ProjectLocalCheck {
            project: project.data.name.clone(),
            fold: project.case_fold,
            listed,
            by_agent: self.agent.origin.is_agent(),
            i18n: self.ui_state.i18n.clone(),
        })
    }
}

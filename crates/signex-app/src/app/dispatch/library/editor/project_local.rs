//! A footprint or symbol save through a library its owning project does not
//! list as project-local (#3835, symbols #4034). The UI thread notes the
//! owner's project-local libraries and who asks; the worker, which already
//! found the nearest `.snxlib` above the file, decides. An agent's save is
//! refused; a person's goes through with a warning in Messages (Caner,
//! 2026-12-11).

use std::path::Path;

use signex_types::project::LibraryEntryKind;

use crate::app::Signex;
use crate::app::state::scope::{CaseFold, path_key_with};

/// What the worker needs to judge the library a footprint or symbol save
/// goes through.
pub(super) struct ProjectLocalCheck {
    /// The owning project's name, for the message.
    project: String,
    /// The keys of the `.snxlib` files it lists as project-local.
    listed: Vec<String>,
    fold: CaseFold,
    /// Whether an agent asked for the save.
    by_agent: bool,
}

impl ProjectLocalCheck {
    /// `Err` with the reason when the save through `library` must not be
    /// made. `None` (no library holds the file) is the project's own file.
    pub(super) fn admit(&self, library: Option<&Path>, path: &Path) -> Result<(), String> {
        let Some(library) = library else {
            return Ok(());
        };
        if self.listed.contains(&path_key_with(library, self.fold)) {
            return Ok(());
        }
        let name = library.file_name().unwrap_or(library.as_os_str()).display();
        let project = &self.project;
        if self.by_agent {
            // The reason leads: the Messages panel cuts long lines.
            return Err(format!(
                "{name} is not listed as project-local by {project}; an agent may not save into it (writing {})",
                path.display()
            ));
        }
        tracing::warn!(
            target: "signex::library",
            "{name} is not listed as project-local by {project}; saved anyway: {}",
            path.display()
        );
        Ok(())
    }
}

/// The check for a footprint or symbol save at `path` whose owning project
/// is open; `None` for a file no open project owns. A symbol's owner follows
/// the footprint rule (`DocumentState::footprint_owner`), read with no IO
/// (#4034). `agent_asked` comes from the ask, read where the save was asked
/// for.
pub(super) fn project_local_check(
    app: &Signex,
    path: &Path,
    agent_asked: bool,
) -> Option<ProjectLocalCheck> {
    let state = &app.document_state;
    let project = if state.footprint_editors.contains_key(path) {
        state.project_of(path)?
    } else if state.symbol_editors.contains_key(path) {
        state.footprint_owner(path).ok().flatten()?
    } else {
        return None;
    };
    let fold = app.identity_fold_for(path);
    let listed = (project.data.libraries.iter())
        .filter(|entry| entry.kind == LibraryEntryKind::ProjectLocal)
        .map(|entry| path_key_with(&project.data.resolve_library_path(entry), fold))
        .collect();
    Some(ProjectLocalCheck {
        project: project.data.name.clone(),
        listed,
        fold,
        by_agent: agent_asked,
    })
}

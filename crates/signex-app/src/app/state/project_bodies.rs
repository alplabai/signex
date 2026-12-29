//! The writes to a project's library symbol body table (#2212), as core
//! operations of [`DocumentState`]: holding an open sheet's bodies, noting
//! the bodies a project save wrote, and adopting an updated body. The app
//! side, which decides when and says what happened, is
//! `crate::app::project_bodies`.

use std::path::Path;

use signex_types::project::HoistCollision;
use signex_types::schematic::{BodyRefCollision, LibSymbol};

use super::{DocumentState, ProjectId};

/// What holding a sheet's bodies in its project's table did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hoisted {
    /// How many bodies the table did not hold before: the project changed
    /// only when this is not 0.
    pub(crate) added: usize,
    /// The project file on disk holds every body of the sheet, so the
    /// sheet may leave them out.
    pub(crate) on_disk: bool,
}

impl DocumentState {
    /// Hold the bodies of the open sheet at `path` (saved as `name`) in
    /// project `id`'s table; `None` when the sheet is not open or the
    /// project is not loaded.
    pub(crate) fn hoist_sheet_bodies(
        &mut self,
        id: ProjectId,
        path: &Path,
        name: &str,
    ) -> Option<Result<Hoisted, HoistCollision>> {
        let sheet = self.engines.get(path)?.document();
        let project = self.projects.iter_mut().find(|p| p.id == id)?;
        let table = &mut project.data.lib_symbols;
        Some(table.hoist_sheets([(name, sheet)]).map(|added| Hoisted {
            added,
            on_disk: table.on_disk_holds_every_body_of(sheet),
        }))
    }

    /// A save of project `id`'s file `path` wrote the bodies `written`.
    pub(crate) fn note_project_bodies_on_disk(
        &mut self,
        id: ProjectId,
        path: &Path,
        written: Vec<String>,
    ) {
        if let Some(project) = self.projects.iter_mut().find(|p| p.id == id)
            && project.path == path
        {
            project.data.lib_symbols.note_on_disk(written);
        }
    }

    /// Make `body` the current version of its library symbol in project
    /// `id`'s table. `Ok(true)` when that changed the table; `None` when the
    /// project is not loaded or its table is read-only or unreadable.
    pub(crate) fn adopt_project_body(
        &mut self,
        id: ProjectId,
        body: &LibSymbol,
    ) -> Option<Result<bool, BodyRefCollision>> {
        let project = self.projects.iter_mut().find(|p| p.id == id)?;
        let data = &mut project.data;
        if data.is_from_newer_minor() || data.has_unreadable_lib_symbols() {
            return None;
        }
        let before = data.lib_symbols.current_ref(&body.id).map(str::to_owned);
        Some(
            data.lib_symbols
                .adopt(body.clone())
                .map(|key| before.as_deref() != Some(key.as_str())),
        )
    }
}

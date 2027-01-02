//! The project's ERC waivers follow a sheet whose document id changes
//! (#2172): a net-level waiver names its sheet by id, so a Save As or a
//! repaired duplicate would otherwise orphan it. Which waivers change is
//! decided in `state/document_identity.rs`; here the document lease is asked.

use std::path::Path;

use uuid::Uuid;

use crate::app::Signex;
use crate::app::state::{ProjectId, WaiverFollow};

impl Signex {
    /// The project that lists the sheet at `sheet`, to re-key its waivers.
    pub(crate) fn waiver_owner_of(&self, sheet: &Path) -> Option<ProjectId> {
        waiver_owner_of(self, sheet)
    }

    /// Make the waivers of `project` filed under the sheet id `old` hold for
    /// `new`. The project's file now differs from its stored rules, so it is
    /// marked modified when any waiver changed, and Messages says so. A held
    /// project file (#3076) keeps them under `old`, and Messages says so.
    pub(crate) fn follow_waivers(
        &mut self,
        project: Option<ProjectId>,
        old: Uuid,
        new: Uuid,
        how: WaiverFollow,
    ) {
        rekey_unless_held(self, project, old, new, how)
    }
}

fn waiver_owner_of(app: &Signex, sheet: &Path) -> Option<ProjectId> {
    app.document_state.document_project(sheet).map(|p| p.id)
}

fn rekey_unless_held(
    app: &mut Signex,
    project: Option<ProjectId>,
    old: Uuid,
    new: Uuid,
    how: WaiverFollow,
) {
    let Some(rekeyed) = project.and_then(|id| app.document_state.rekey_waivers(id, old, new, how))
    else {
        return;
    };
    let changed = rekeyed.changed;
    // Asked only when a waiver would change: a refusal is said in Messages.
    if app
        .refuse_if_project_leased(rekeyed.project, crate::extension::EditKind::Edit)
        .is_some()
    {
        crate::diagnostics::log_warning(format!(
            "{changed} ERC waiver(s) still name a sheet's old id: the project file is held"
        ));
        return;
    }
    app.document_state.store_rekeyed_waivers(rekeyed);
    crate::diagnostics::log_info(format!(
        "{changed} ERC waiver(s) now hold for a sheet's new id; save the project to keep them"
    ));
}

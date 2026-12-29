//! Which port the read of a document being opened goes through (ADR-0006,
//! slice 5b): a core operation over the roots bound now and the subject that
//! asked. It reads no file.

use std::path::Path;

use signex_commands::admission::{ScopeRefusal, ScopeTarget, Subject};
use signex_io::StoreKey;

use crate::app::core::ports::admission::{Action, EffectTarget, NotAdmitted};
use crate::app::core::ports::effect::{Effect, Issued};
use crate::app::file_extension::has_extension;
use crate::app::root_binding::folder_key;
use crate::app::state::DocumentState;

/// The catalog row an open is admitted as.
const OPEN_DOCUMENT: &str = "open_document";

/// How the file of a document being opened is read.
pub(crate) enum OpenRoute {
    /// Through the document store: a sheet or a board under a bound root.
    Store(Box<Issued>),
    /// Through the reader of picked files, for the person in the window
    /// only. Where that reader cannot hold the file's folder (no permission
    /// on it, no stable identity) the file is read by its path instead.
    Picked(Box<Issued>),
    /// By its path, as before slice 5b: the store does not read it and its asker
    /// may not pick a file (a command client, a headless run), or its path
    /// is no store key (a relative one, or one with `..`).
    ByPath,
    /// Not read: why it was not admitted.
    Refused(String),
}

/// Whether `path` names a symbol or a footprint.
fn is_library_file(path: &Path) -> bool {
    has_extension(path, "snxsym") || has_extension(path, "snxfpt")
}

impl DocumentState {
    /// How `asked_by`'s open of `path` reads the file.
    pub(crate) fn plan_open(&self, path: &Path, asked_by: &Subject) -> OpenRoute {
        let Some(key) = folder_key(path) else {
            return OpenRoute::ByPath;
        };
        // A symbol or footprint belongs to its library, whose folder may be
        // a link out of the project; the document store would refuse it.
        if !is_library_file(path) {
            match self.store_read(path, &key, asked_by) {
                Ok(Some(read)) => return OpenRoute::Store(Box::new(read)),
                Ok(None) => {}
                Err(refused) => return OpenRoute::Refused(refused.to_string()),
            }
        }
        self.admission
            .admit_picked_read(asked_by, key.clone())
            .and_then(|admitted| {
                Effect::ReadPickedFile(key)
                    .issue(&admitted)
                    .map_err(NotAdmitted::Issue)
            })
            .map_or(OpenRoute::ByPath, |read| OpenRoute::Picked(Box::new(read)))
    }

    /// The read of `path` through the document store; `None` when no root
    /// bound now, and in reach of `asked_by`, holds it.
    fn store_read(
        &self,
        path: &Path,
        key: &StoreKey,
        asked_by: &Subject,
    ) -> Result<Option<Issued>, NotAdmitted> {
        let project = self.project_owning(path).map(|project| project.id);
        let target = match project {
            Some(_) => ScopeTarget::ProjectReference,
            None => ScopeTarget::ProjectlessDocument,
        };
        let action = Action::of(crate::command::catalog::metadata_for_str(OPEN_DOCUMENT));
        let on = EffectTarget::Exact(key.clone());
        let admitted = match self.admit_document_command(asked_by, &action, project, target, on) {
            Ok(admitted) => admitted,
            Err(NotAdmitted::Scope(ScopeRefusal::RootNotBound(_))) => return Ok(None),
            Err(refused) => return Err(refused),
        };
        let mut roots = admitted.scope().confine().read().iter();
        if !roots.any(|root| key.starts_with(root)) {
            return Ok(None);
        }
        Effect::ReadDocument(key.clone())
            .issue(&admitted)
            .map(Some)
            .map_err(NotAdmitted::Issue)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::OpenRoute;
    use crate::app::Signex;
    use crate::app::handlers::menu::export::tests::app_workspace;
    use crate::task_driver::TaskDriver;

    fn goes_through_a_port(app: &Signex, path: &Path, by_agent: bool) -> bool {
        let asked_by = if by_agent {
            app.agent_subject()
        } else {
            app.window_subject()
        };
        match app.document_state.plan_open(path, &asked_by) {
            OpenRoute::Store(_) | OpenRoute::Picked(_) => true,
            OpenRoute::ByPath => false,
            OpenRoute::Refused(why) => panic!("refused: {why}"),
        }
    }

    /// The person's open always has a port; an agent's has one only where
    /// its project's folder is bound, and never the person's pick of a file.
    #[test]
    fn an_agents_open_has_a_port_only_in_a_bound_project() {
        let dir = tempfile::tempdir().expect("tempdir");
        let sheet = dir.path().join("a.snxsch");
        let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
        assert!(goes_through_a_port(&app, &sheet, false));
        assert!(!goes_through_a_port(&app, &sheet, true), "not bound yet");

        app.configure_ports(crate::configure::native::native_ports())
            .expect("the native set has every required port");
        let project = app.document_state.projects[0].id;
        let bind = app.bind_project_root(project, dir.path());
        TaskDriver::new()
            .settle(&mut app, bind)
            .expect("the bind settles");

        assert!(goes_through_a_port(&app, &sheet, true));
        let symbol = dir.path().join("g.snxsym");
        assert!(goes_through_a_port(&app, &symbol, false));
        assert!(!goes_through_a_port(&app, &symbol, true), "a library's");
        let elsewhere = tempfile::tempdir().expect("tempdir");
        let loose = elsewhere.path().join("b.snxsch");
        assert!(goes_through_a_port(&app, &loose, false));
        assert!(!goes_through_a_port(&app, &loose, true));
        assert!(!goes_through_a_port(&app, Path::new("b.snxsch"), false));
    }
}

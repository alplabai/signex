//! A symbol opened from the project tree: the first document read a person
//! triggers that runs end to end through admission and a performer (IO grant
//! series S2). The window's person's `open_document` is admitted on the
//! update thread over the bound store roots; the job's [`Performer`] issues
//! `ReadDocument` under that stamp, `perform` hands it to the installed
//! `DocumentStore`, and the bytes are parsed in the same job. Nothing here
//! opens the file itself. The in-job orchestration is ADR-0006's temporary
//! deviation (see "The effect contract (N10)").

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::ScopeTarget;
use signex_io::{Failure, StoreKey};

use crate::app::core::ports::admission::{Action, Admitted, EffectTarget};
use crate::app::core::ports::effect::{
    Effect, EffectResult, InstalledPorts, NotPerformed, Performer,
};
use crate::app::document_read::{LoadedDocument, OpenFailure, parse_symbol, tree_file_missing};
use crate::app::{Message, Signex};

use super::root_binding::folder_key;

/// The catalog row a project tree open is admitted as.
const OPEN_DOCUMENT: &str = "open_document";

/// What a read the store did not answer in time says.
const OVERDUE: &str = "the store did not answer in time";

/// What a tree open needs to run its read: the ports, the stamp and the
/// file's key.
struct AdmittedRead {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    key: StoreKey,
}

impl Signex {
    /// Open the symbol container at `path`, picked in the project tree: its
    /// read is admitted as the window's person's `open_document` and runs on
    /// a worker through the stamp. A refused admission is said in Messages
    /// and opens nothing.
    pub(crate) fn begin_tree_symbol_read(&mut self, path: PathBuf) -> Task<Message> {
        let AdmittedRead {
            ports,
            admitted,
            key,
        } = match self.admit_tree_read(&path) {
            Ok(read) => read,
            Err(why) => {
                crate::diagnostics::log_warning(format!(
                    "{} was not opened: {why}",
                    path.display()
                ));
                return Task::none();
            }
        };
        self.begin_read_job(path, move |path| {
            Performer::within(&ports, admitted, |performer| {
                read_symbol(performer, key, path)
            })
        })
    }

    /// Admit the person's open of `path` over the roots bound now, stamped
    /// for that one file's key.
    fn admit_tree_read(&self, path: &Path) -> Result<AdmittedRead, String> {
        let ports = self
            .effect_ports
            .clone()
            .ok_or_else(|| "no ports are installed".to_string())?;
        let key = folder_key(path)
            .ok_or_else(|| "its path cannot be named as a store key".to_string())?;
        let project = self.document_state.project_for_path(path).map(|p| p.id);
        let action = Action::of(crate::command::catalog::metadata_for_str(OPEN_DOCUMENT));
        let admitted = self
            .document_state
            .admission
            .admit(
                &self.window_subject(),
                &action,
                None,
                project,
                ScopeTarget::ProjectReference,
                EffectTarget::Exact(key.clone()),
            )
            .map_err(|refused| refused.to_string())?;
        Ok(AdmittedRead {
            ports,
            admitted,
            key,
        })
    }
}

/// The job's half: read `key` through `performer`, then parse it as the
/// symbol container at `path`.
pub(super) fn read_symbol(
    performer: &Performer<'_>,
    key: StoreKey,
    path: &Path,
) -> Result<Box<LoadedDocument>, OpenFailure> {
    let unread = |why: &str| OpenFailure::Card(format!("could not read {}: {why}", path.display()));
    let bytes = match performer.perform(Effect::ReadDocument(key)) {
        Ok(EffectResult::ReadDocument(Ok(bytes))) => bytes,
        Ok(EffectResult::ReadDocument(Err(Failure::NotFound))) => {
            return Err(tree_file_missing(path));
        }
        Ok(EffectResult::ReadDocument(Err(failure))) => {
            return Err(unread(&failure_text(&failure)));
        }
        Ok(_) => return Err(unread("the store answered something else")),
        Err(NotPerformed::Refused(refused)) => return Err(unread(&refused.to_string())),
        Err(NotPerformed::Lost) => return Err(unread("the store lost the read")),
        Err(NotPerformed::Overdue) => return Err(unread(OVERDUE)),
    };
    parse_symbol(path, &bytes).map(Box::new)
}

/// Why the store could not read a document, in the words of a Messages line.
fn failure_text(failure: &Failure) -> String {
    match failure {
        Failure::NotFound => "it is not there".into(),
        Failure::MissingParentDir => "its folder is not there".into(),
        Failure::PermissionNeeded(cause) => format!("permission is needed ({cause})"),
        Failure::ReadOnly(cause) => format!("it is read-only ({cause})"),
        Failure::UnsupportedKey => "this platform cannot name it".into(),
        Failure::RefusedReference => {
            "it lies outside the folders this open may reach (refused reference)".into()
        }
        Failure::TimedOut => OVERDUE.into(),
        Failure::Io(cause) => cause.clone(),
        _ => "the store could not read it".into(),
    }
}

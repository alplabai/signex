//! The distributors and the person's credentials through their ports: each
//! request is admitted and issued on the update thread, and performed on a
//! worker (ADR-0006, port table, S-L). Nothing here gets a stored secret back.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use signex_io::StoreKey;
use signex_library::PricingRefreshReport;
use signex_library::ports::{
    CredentialChange, CredentialOutcome, DistributorAnswer, DistributorOutcome, DistributorRequest,
    RowsToRefresh,
};
use signex_types::lexical_path::normalize_clamped;

use super::core::ports::admission::{Admitted, NotAdmitted};
use super::core::ports::effect::{Effect, EffectResult, InstalledPorts, Issued};
use super::root_binding::perform_here;
use super::state::project_case::project_owning;
use super::{LoadedProject, Signex};
use crate::library::held_back::log_held_back;
use crate::library::writes::WritePermit;
use crate::persist::SaveClaim;

/// One request ready for its worker, or why it was not issued.
pub(crate) struct ReadyRequest {
    ports: Option<Arc<InstalledPorts>>,
    issued: Result<Issued, String>,
}

/// The refresh of `rows` of the library at `path`, whose write `permit`
/// admitted: under the command's stamp in an open project, else under a
/// library's own.
pub(crate) fn price_refresh(
    app: &Signex,
    path: &Path,
    permit: &WritePermit,
    rows: RowsToRefresh,
    cancel: &Arc<AtomicBool>,
) -> ReadyRequest {
    let Some(library) = library_key(&app.document_state.projects, path) else {
        let why = format!("{} cannot be named as a store key", path.display());
        return ready(app, Err(why));
    };
    let refresh = Effect::AskDistributor(DistributorRequest::Refresh {
        library: library.clone(),
        rows,
        enabled: app.library.settings.preferred_order.clone(),
        cancel: Arc::clone(cancel),
    });
    let issued = match permit.claim.as_ref().and_then(SaveClaim::stamp) {
        Some(stamp) => refresh.issue(stamp).map_err(|refused| refused.to_string()),
        None => {
            let admission = &app.document_state.admission;
            issue(
                admission.admit_library_save(&permit.asked_by, library),
                refresh,
            )
        }
    };
    ready(app, issued)
}

/// The key the library at `path` goes by while `projects` are open, as
/// admission names it. A relative path is a root of its own: the store reads
/// it from the working directory.
pub(crate) fn library_key(projects: &[LoadedProject], path: &Path) -> Option<StoreKey> {
    if let Some(project) = project_owning(projects, path) {
        // A project opened as `../board/x.snxprj` keeps the `..` in its folder.
        let dir = normalize_clamped(project.dir());
        return super::dispatch::library::key_in_project(&dir, path);
    }
    let path = normalize_clamped(path);
    if path.is_relative() && !path.has_root() {
        return super::folder_export::named_key(&path);
    }
    super::root_binding::folder_key(&path)
}

/// A key test or a sign-in, for the person in the window.
pub(crate) fn account_request(app: &Signex, request: DistributorRequest) -> ReadyRequest {
    let admission = &app.document_state.admission;
    let stamp = admission.admit_distributor(&app.window_subject());
    ready(app, issue(stamp, Effect::AskDistributor(request)))
}

/// A change to the stored credentials, for the person in the window.
pub(crate) fn credential_change(app: &Signex, change: CredentialChange) -> ReadyRequest {
    let admission = &app.document_state.admission;
    let stamp = admission.admit_credentials(&app.window_subject());
    ready(app, issue(stamp, Effect::ChangeCredential(change)))
}

fn issue(stamp: Result<Admitted, NotAdmitted>, effect: Effect) -> Result<Issued, String> {
    let stamp = stamp.map_err(|refused| refused.to_string())?;
    effect.issue(&stamp).map_err(|refused| refused.to_string())
}

fn ready(app: &Signex, issued: Result<Issued, String>) -> ReadyRequest {
    ReadyRequest {
        ports: app.effect_ports.clone(),
        issued,
    }
}

/// Each waits for the port's answer: call them on a worker.
impl ReadyRequest {
    /// The answer to a [`price_refresh`]. The files its commit left out are
    /// said in Messages under the library's name `library` (#1729).
    pub(crate) fn refreshed(self, library: &str) -> Result<PricingRefreshReport, String> {
        match self.answered()? {
            DistributorAnswer::Refreshed { report, held_back } => {
                log_held_back(library, held_back);
                Ok(*report)
            }
            _ => Err(unexpected()),
        }
    }

    /// The answer to an [`account_request`].
    pub(crate) fn answered(self) -> DistributorOutcome {
        match self.performed()? {
            EffectResult::DistributorAnswered(answer) => answer,
            EffectResult::Unsupported(_) => Err("no distributor service is installed".into()),
            _ => Err(unexpected()),
        }
    }

    /// The answer to a [`credential_change`].
    pub(crate) fn changed(self) -> CredentialOutcome {
        match self.performed()? {
            EffectResult::CredentialChanged(outcome) => outcome,
            EffectResult::Unsupported(_) => Err("no credential store is installed".into()),
            _ => Err("the credential store answered something else".into()),
        }
    }

    fn performed(self) -> Result<EffectResult, String> {
        let issued = self.issued?;
        let ports = self.ports.ok_or("no ports are installed")?;
        perform_here(&ports, issued).map_err(|no_answer| no_answer.to_string())
    }
}

/// The port answered another question than the one asked.
pub(crate) fn unexpected() -> String {
    "the distributor service answered something else".into()
}

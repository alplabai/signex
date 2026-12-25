//! One look at a document's version history through the `VersionHistory`
//! port: admitted on the update thread for whoever caused it, asked on a
//! worker. Only the person in the window is admitted, with or without a
//! bound folder (ADR-0006, port table; Hakan 2026-12-25).

use std::path::Path;
use std::sync::Arc;

use signex_commands::admission::RuleId;
use signex_io::StoreKey;
use signex_types::lexical_path::lexically_normalize;
use signex_vcs::VersionFailure;
use signex_vcs::view::{HistoryAnswer, HistoryQuery, HistoryRead};

use super::Signex;
use super::core::ports::admission::{Admitted, NotAdmitted};
use super::core::ports::effect::{Effect, EffectResult, InstalledPorts, NotPerformed, Performer};
use super::picked_file::ports_of;
use super::root_binding::folder_key;
use super::store_failure::{OVERDUE, no_version};

/// An admitted look, handed to its job.
pub(super) struct HistoryLook {
    /// `None` for a path no store key names, a document with no file yet:
    /// it lies in no repository.
    grant: Result<Option<Grant>, String>,
}

struct Grant {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    document: StoreKey,
}

/// Why a look brought back no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum NoLook {
    /// The document's folder is not there, for certain.
    FolderMissing,
    Failed(String),
}

/// Whether a look that waited for the person is worth asking for again now.
/// Admission still decides ([`look_at`]).
pub(super) fn may_look(app: &Signex) -> bool {
    !app.agent.origin.is_agent() && !app.document_state.admission.confines_a_person()
}

/// A look at the history of `document` for whoever caused it. `None` when
/// that is not the person in the window: nothing is read, and nothing is
/// said.
pub(super) fn look_at(app: &Signex, document: &Path) -> Option<HistoryLook> {
    let Some(key) = folder_key(&lexically_normalize(document)) else {
        return Some(HistoryLook { grant: Ok(None) });
    };
    let admission = &app.document_state.admission;
    let admitted = match admission.admit_history_view(&app.command_subject(), key.clone()) {
        Ok(admitted) => admitted,
        Err(NotAdmitted::Decided(decision)) if decision.rule == RuleId::PersonOnly => return None,
        Err(refused) => {
            let grant = Err(refused.to_string());
            return Some(HistoryLook { grant });
        }
    };
    let ports = ports_of(app).ok_or_else(|| "no ports are installed".to_string());
    let grant = ports.map(|ports| {
        Some(Grant {
            ports,
            admitted,
            document: key,
        })
    });
    Some(HistoryLook { grant })
}

impl HistoryLook {
    /// Ask `query`; `None` when the document lies in no repository. Blocks,
    /// so a job calls it.
    pub(super) fn ask(self, query: HistoryQuery) -> Result<Option<HistoryAnswer>, NoLook> {
        let Some(grant) = self.grant.map_err(NoLook::Failed)? else {
            return Ok(None);
        };
        let Grant {
            ports,
            admitted,
            document,
        } = grant;
        let read = HistoryRead { document, query };
        let answer = Performer::within(&ports, admitted, |performer| {
            performer.perform(Effect::ViewHistory(read))
        });
        answered(answer)
    }
}

/// What the port's `answer` comes to. One that is lost or overdue is a
/// failed read, so no surface waits for it forever.
fn answered(answer: Result<EffectResult, NotPerformed>) -> Result<Option<HistoryAnswer>, NoLook> {
    let why = match answer {
        Ok(EffectResult::HistoryViewed(Ok(answer))) => return Ok(answer),
        Ok(EffectResult::HistoryViewed(Err(VersionFailure::FolderMissing))) => {
            return Err(NoLook::FolderMissing);
        }
        Ok(EffectResult::HistoryViewed(Err(failure))) => no_version(&failure),
        Ok(EffectResult::Unsupported(_)) => "no version history is installed".into(),
        Ok(_) => return Err(unexpected()),
        Err(NotPerformed::Refused(refused)) => refused.to_string(),
        Err(NotPerformed::Lost) => "the version history lost the read".into(),
        Err(NotPerformed::Overdue) => OVERDUE.into(),
    };
    Err(NoLook::Failed(why))
}

/// The port answered another question than the one asked.
pub(super) fn unexpected() -> NoLook {
    NoLook::Failed("the version history answered something else".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_that_never_comes_is_a_failed_read() {
        for no_answer in [NotPerformed::Lost, NotPerformed::Overdue] {
            assert!(matches!(answered(Err(no_answer)), Err(NoLook::Failed(_))));
        }
    }

    #[test]
    fn no_folder_no_repository_and_a_failed_read_stay_apart() {
        let viewed = |outcome| answered(Ok(EffectResult::HistoryViewed(outcome)));

        assert_eq!(viewed(Ok(None)), Ok(None));
        assert_eq!(
            viewed(Err(VersionFailure::FolderMissing)),
            Err(NoLook::FolderMissing)
        );
        let broken = signex_io::Failure::Io("corrupt object".into()).into();
        assert_eq!(
            viewed(Err(broken)),
            Err(NoLook::Failed("corrupt object".into()))
        );
    }
}

//! The subjects this app's transports stamp (ADR-0008 D3, D17) and the
//! subject step of admission in front of every runner. The window's input is
//! the configurator's person; the agent socket and a headless run are agents
//! acting for that person. A stamp reads nothing of a request, so its content
//! never picks the subject.

use signex_commands::admission::{RuleId, Subject};
use signex_i18n::{RenderTranslatable as _, Translatable, ids, t};
use signex_io::OriginClass;

use super::{RefusalCause, RequestOutcome, RequestSurface};
use crate::app::Signex;
use crate::keymap::AppCommandId;

impl Signex {
    /// The window's stamp: only the window's own input is a person transport.
    pub(crate) fn window_subject(&self) -> Subject {
        Subject::person(self.configured_person.clone())
    }

    /// The stamp of the agent socket and of a headless run (`signex-cli`):
    /// an agent acting for the configurator's person.
    pub fn agent_subject(&self) -> Subject {
        Subject::agent(self.configured_person.clone())
    }

    /// [`Self::window_subject`] for a test outside this crate that drives the
    /// window ([`RequestSurface::window_for_tests`]).
    #[cfg(feature = "__internal_tests")]
    pub fn window_subject_for_tests(&self) -> Subject {
        self.window_subject()
    }

    /// The refusal when admission denies `command` to `subject` from
    /// `surface`. `Person` comes only through the window and the window
    /// stamps nothing else, so a subject that does not match its surface is
    /// refused too (`default-deny`). The window's own refusal is also said
    /// in Messages; an agent's and a headless run's reach their reply.
    pub(super) fn admission_refusal(
        &self,
        command: &AppCommandId,
        surface: RequestSurface,
        subject: &Subject,
    ) -> Option<RequestOutcome> {
        let window = matches!(surface, RequestSurface::Gui { .. });
        let rule = if window != (subject.origin() == OriginClass::Person) {
            RuleId::DefaultDeny
        } else {
            self.document_state.admission.subject_refusal(subject)?
        };
        if window {
            let line = t!(
                self.ui_state.i18n,
                ids::COMMAND_NEEDS_ADMISSION,
                "command" => command.as_str(),
                "rule" => rule.name(),
            );
            crate::diagnostics::log_warning(line.into_string());
        }
        let reason = admission_reason(command, rule);
        Some(RequestOutcome::refused(reason, RefusalCause::Denied(rule)))
    }

    /// Admission's subject step for owed work of `subject` that has not
    /// started: the en-US reason it is refused for, if it is (ADR-0008 D9).
    pub(crate) fn owed_subject_refusal(
        &self,
        command: &AppCommandId,
        subject: &Subject,
    ) -> Option<String> {
        let rule = self.document_state.admission.subject_refusal(subject)?;
        Some(admission_reason(command, rule))
    }
}

/// Why admission refused `command`, in en-US so a reply is locale-invariant.
fn admission_reason(command: &AppCommandId, rule: RuleId) -> String {
    Translatable::new(ids::COMMAND_NEEDS_ADMISSION)
        .arg("command", command.as_str())
        .arg("rule", rule.name())
        .render_en_us()
}

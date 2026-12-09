//! The subject a surface stamps on its request (ADR-0008 D3) and the subject
//! step of admission in front of every runner. The window's input is the
//! person; the agent socket and a headless run are agents acting for that
//! person. The surface picks the subject, never the request's content.

use signex_commands::admission::Subject;
use signex_i18n::{RenderTranslatable as _, Translatable, ids, t};

use super::{RefusalCause, RequestOutcome, RequestSurface};
use crate::app::Signex;
use crate::keymap::AppCommandId;

impl Signex {
    pub(crate) fn surface_subject(&self, surface: RequestSurface) -> Subject {
        let person = self.document_state.admission.person().clone();
        match surface {
            RequestSurface::Gui { .. } => Subject::person(person),
            RequestSurface::Headless | RequestSurface::Agent(_) => Subject::agent(person),
        }
    }

    /// The refusal when admission denies `command` from `surface` on its
    /// subject. The window's own refusal is also said in Messages; an
    /// agent's and a headless run's reach their reply.
    pub(super) fn admission_refusal(
        &self,
        command: &AppCommandId,
        surface: RequestSurface,
    ) -> Option<RequestOutcome> {
        let subject = self.surface_subject(surface);
        let rule = self.document_state.admission.subject_refusal(&subject)?;
        let (command, rule_name) = (command.as_str(), rule.name());
        if matches!(surface, RequestSurface::Gui { .. }) {
            let line = t!(
                self.ui_state.i18n,
                ids::COMMAND_NEEDS_ADMISSION,
                "command" => command,
                "rule" => rule_name,
            );
            crate::diagnostics::log_warning(line.into_string());
        }
        let reason = Translatable::new(ids::COMMAND_NEEDS_ADMISSION)
            .arg("command", command)
            .arg("rule", rule_name)
            .render_en_us();
        Some(RequestOutcome::refused(reason, RefusalCause::Denied(rule)))
    }
}

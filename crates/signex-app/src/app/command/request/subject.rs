//! The subjects this app's transports stamp (ADR-0008 D3, D17) and the
//! subject step of admission in front of every runner. The window's input is
//! the configurator's person; the agent socket and a headless run are agents
//! acting for that person. A stamp reads nothing of a request, so its content
//! never picks the subject.

use signex_commands::admission::{Decision, RuleId, Subject};
use signex_i18n::{RenderTranslatable as _, Translatable, ids, t};
use signex_io::OriginClass;

use super::{RefusalCause, RequestOutcome, RequestSurface};
use crate::app::Signex;
use crate::app::agent::{AgentPeer, Origin};
use crate::app::command::CommandArgs;
use crate::app::core::ports::admission::{Action, RunRight, decision_of};
use crate::keymap::AppCommandId;

/// What admission lets a request do.
pub(super) enum Admits {
    /// Its command runs on this right.
    Runs(RunRight),
    /// Nothing: the command has no catalog row, so nothing can run it, and
    /// its surface says so in its own words (`no_row.rs`).
    NoRow,
}

impl Signex {
    /// The window's stamp: only the window's own input is a person transport.
    pub(crate) fn window_subject(&self) -> Subject {
        window_subject(self)
    }

    /// The stamp of the agent socket and of a headless run (`signex-cli`):
    /// an agent acting for the configurator's person.
    pub fn agent_subject(&self) -> Subject {
        agent_subject(self)
    }

    /// The stamp of the transport behind `origin`: the window's for the
    /// person, an agent's for the socket and a headless run.
    pub(crate) fn subject_of(&self, origin: &Origin) -> Subject {
        subject_of(self, origin)
    }

    /// The subject of the command that runs now. A save reads it once,
    /// where it is asked, and carries it from there; nothing that lands
    /// later may call this.
    pub(crate) fn command_subject(&self) -> Subject {
        command_subject(self)
    }

    /// The core's decision on `command`'s own row for `subject`, with no
    /// mode (ADR-0008 D7).
    pub(crate) fn row_decision(&self, command: &AppCommandId, subject: &Subject) -> Decision {
        row_decision(self, command, subject)
    }

    /// The right of `subject` on the connection `peer` to run `command`, with
    /// no mode, its decision journaled as D7 says, to the project of the
    /// document `args` names: the rule, when it gives none.
    pub(crate) fn row_right(
        &mut self,
        (command, args): (&AppCommandId, &CommandArgs),
        subject: &Subject,
        peer: &AgentPeer,
    ) -> Result<RunRight, RuleId> {
        row_right(self, (command, args), subject, peer)
    }

    /// [`Self::window_subject`] for a test outside this crate that drives the
    /// window ([`RequestSurface::window_for_tests`]).
    #[cfg(feature = "__internal_tests")]
    pub fn window_subject_for_tests(&self) -> Subject {
        self.window_subject()
    }

    /// Admission of `command` with `args` for `subject` from `surface`, on
    /// the connection `peer`, journaled as D7 says to the project of the
    /// document `args` names: the right the request runs on, or its
    /// refusal. `Person` comes only through the window and the window stamps
    /// nothing else, so a subject that does not match its surface is refused
    /// too (`default-deny`). No mode applies here: the socket met its mode in
    /// its gate, and a headless run's policy narrowed it. The window's own
    /// refusal is also said in Messages; an agent's and a headless run's
    /// reach their reply.
    pub(super) fn request_admission(
        &mut self,
        (command, args): (&AppCommandId, &CommandArgs),
        surface: RequestSurface,
        subject: &Subject,
        peer: &AgentPeer,
    ) -> Result<Admits, RequestOutcome> {
        request_admission(self, (command, args), surface, subject, peer)
    }
}

fn window_subject(app: &Signex) -> Subject {
    Subject::person(app.configured_person.clone())
}

fn command_subject(app: &Signex) -> Subject {
    app.subject_of(&app.agent.origin)
}

fn agent_subject(app: &Signex) -> Subject {
    Subject::agent(app.configured_person.clone())
}

fn subject_of(app: &Signex, origin: &Origin) -> Subject {
    if origin.is_agent() {
        app.agent_subject()
    } else {
        app.window_subject()
    }
}

fn row_decision(app: &Signex, command: &AppCommandId, subject: &Subject) -> Decision {
    let action = Action::of(app.command_metadata(command));
    app.document_state.admission.decide(subject, &action, None)
}

fn row_right(
    app: &mut Signex,
    (command, args): (&AppCommandId, &CommandArgs),
    subject: &Subject,
    peer: &AgentPeer,
) -> Result<RunRight, RuleId> {
    let asked = admit_row(app, command, subject);
    let decision = decision_of(&asked);
    app.journal_decision(subject, peer, (command.as_str(), Some(args)), decision);
    asked.map_err(|decision| decision.rule)
}

/// The core's answer on `command`'s own row for `subject`, with no mode
/// (ADR-0008 D7), not journaled.
fn admit_row(
    app: &Signex,
    command: &AppCommandId,
    subject: &Subject,
) -> Result<RunRight, Decision> {
    let admission = &app.document_state.admission;
    admission.admit_run(subject, app.command_metadata(command), None)
}

fn request_admission(
    app: &mut Signex,
    (command, args): (&AppCommandId, &CommandArgs),
    surface: RequestSurface,
    subject: &Subject,
    peer: &AgentPeer,
) -> Result<Admits, RequestOutcome> {
    let window = matches!(surface, RequestSurface::Gui { .. });
    let asked = if window != (subject.origin() == OriginClass::Person) {
        Err(Decision::deny(RuleId::DefaultDeny))
    } else {
        admit_row(app, command, subject)
    };
    let decision = decision_of(&asked);
    app.journal_decision(subject, peer, (command.as_str(), Some(args)), decision);
    // Anything but an Allow is refused here: with no mode nothing asks, and
    // nothing runs unasked.
    let rule = match asked {
        Ok(right) => return Ok(Admits::Runs(right)),
        Err(Decision {
            rule: RuleId::NoCatalogRow,
            ..
        }) => return Ok(Admits::NoRow),
        Err(decision) => decision.rule,
    };
    if window {
        let line = t!(
            app.ui_state.i18n,
            ids::COMMAND_NEEDS_ADMISSION,
            "command" => command.as_str(),
            "rule" => rule.name(),
        );
        crate::diagnostics::log_warning(line.into_string());
    }
    let reason = admission_reason(command, rule);
    Err(RequestOutcome::refused(reason, RefusalCause::Denied(rule)))
}

/// Why admission refused `command`, in en-US so a reply is locale-invariant.
pub(crate) fn admission_reason(command: &AppCommandId, rule: RuleId) -> String {
    admission_refusal(command, rule).render_en_us()
}

/// [`admission_reason`] as a catalog text.
pub(crate) fn admission_refusal(command: &AppCommandId, rule: RuleId) -> Translatable {
    Translatable::new(ids::COMMAND_NEEDS_ADMISSION)
        .arg("command", command.as_str())
        .arg("rule", rule.name())
}

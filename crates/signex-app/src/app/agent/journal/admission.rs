//! Admission's decisions in the admission journal (ADR-0008 D7): every one
//! that is not Allow, and every one for a subject that is not the person. A
//! decision is often made where no task can be returned, so its line waits
//! on the admission queue until the update, or a headless request, ends
//! ([`Signex::start_admission_lines`]). See `docs/AGENT_JOURNALS.md`.

use std::path::PathBuf;

use chrono::{SecondsFormat, Utc};
use iced::Task;
use signex_commands::admission::{Decision, Subject};
use signex_commands::permission::PermissionVerdict;
use signex_io::OriginClass;

use super::append::Journal;
use super::entry::{AdmissionEntry, BeyondClass, JOURNAL_VERSION};
use crate::app::agent::AgentPeer;
use crate::app::command::{CommandArgs, OperandValue};
use crate::app::core::ports::admission::is_journaled;
use crate::app::{Message, Signex};

impl Signex {
    /// Journal admission's `decision` on `command` for `subject`, whose
    /// connection is `peer`, if D7 journals it: to the project of the
    /// document `args` names, else to every open project.
    pub(crate) fn journal_decision(
        &mut self,
        subject: &Subject,
        peer: &AgentPeer,
        (command, args): (&str, Option<&CommandArgs>),
        decision: Decision,
    ) {
        journal_decision(self, subject, peer, (command, args), decision)
    }

    /// Start writing the admission lines that wait, where a task can be
    /// returned: at the end of every update and of every request.
    pub(crate) fn start_admission_lines(&mut self) -> Task<Message> {
        start_admission_lines(self)
    }

    /// The project file of the document `args` names, or every open one.
    fn decision_projects(&self, args: Option<&CommandArgs>) -> Vec<PathBuf> {
        decision_projects(self, args)
    }
}

fn journal_decision(
    app: &mut Signex,
    subject: &Subject,
    peer: &AgentPeer,
    (command, args): (&str, Option<&CommandArgs>),
    decision: Decision,
) {
    if is_journaled(subject, &decision) {
        hold_admission_line(app, (subject, peer), (command, args), decision, None);
    }
}

/// Journal that the run of `command`, let in by `decision`, changed documents
/// outside its class (ADR-0008 D10): a line of its own, whoever the subject
/// is, to the projects its decision's line goes to.
pub(crate) fn journal_beyond_class(
    app: &mut Signex,
    asked_by: (&Subject, &AgentPeer),
    (command, args): (&str, &CommandArgs),
    decision: Decision,
    beyond: BeyondClass,
) {
    hold_admission_line(app, asked_by, (command, Some(args)), decision, Some(beyond));
}

fn hold_admission_line(
    app: &mut Signex,
    (subject, peer): (&Subject, &AgentPeer),
    (command, args): (&str, Option<&CommandArgs>),
    decision: Decision,
    beyond: Option<BeyondClass>,
) {
    if !app.agent.journals_on {
        return;
    }
    let (pid, client) = peer.clone();
    // The app's clock port, not a clock read of its own (ADR-0006).
    let at = app.ui_state.io.clock.now().with_timezone(&Utc);
    let mut entry = AdmissionEntry {
        v: JOURNAL_VERSION,
        ts: at.to_rfc3339_opts(SecondsFormat::Millis, true),
        pid,
        client: client.or_else(|| app.agent.run_client.clone()),
        subject: origin_name(subject.origin()),
        command: command.to_string(),
        verdict: verdict_name(decision.verdict).to_string(),
        rule: decision.rule.name().to_string(),
        beyond,
    };
    if let Some(token) = app.agent.token_text() {
        // Before the free fields are cut to length (see `scrub`).
        entry.scrub(token);
    }
    let line = entry.to_line();
    // The line is stamped for the decision's own subject; the stamp runs no
    // decision of its own, so writing it journals nothing (round 13).
    for project in app.decision_projects(args) {
        app.hold_journal_line(&project, Journal::Admission, line.clone(), subject.clone());
    }
}

fn start_admission_lines(app: &mut Signex) -> Task<Message> {
    let started = app.agent.admission_journal.start_idle();
    Task::batch([started, app.report_unwritten_journal_lines()])
}

fn decision_projects(app: &Signex, args: Option<&CommandArgs>) -> Vec<PathBuf> {
    let named = match args.and_then(|args| args.operand("document")) {
        Some(OperandValue::Document(target)) => app.resolve_document_target(target).ok(),
        _ => None,
    };
    match named.and_then(|entry| entry.project) {
        Some(project) => vec![project.path],
        None => app.open_project_files(),
    }
}

fn origin_name(origin: OriginClass) -> String {
    match origin {
        OriginClass::Person => "person".to_string(),
        OriginClass::Agent => "agent".to_string(),
        OriginClass::Service => "service".to_string(),
        // No transport stamps another class yet (D3).
        other => format!("{other:?}"),
    }
}

fn verdict_name(verdict: PermissionVerdict) -> &'static str {
    match verdict {
        PermissionVerdict::Allow => "allow",
        PermissionVerdict::Ask => "ask",
        PermissionVerdict::Refuse => "deny",
    }
}

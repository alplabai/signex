//! The agent channel's permission modes in the app (#2274, Caner 2026-11-27):
//! the person's mode per project and per connection, the gate a request
//! meets after the allowlist and the document gate, and the requests that
//! wait for the person's answer. The table of modes is
//! `signex_commands::permission`; the approval line is
//! `view/overlays/agent_approval.rs`. See `docs/AGENT_SOCKET.md`,
//! "Permission modes".

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use iced::{Subscription, Task};
use signex_commands::admission::{Decision, RuleId, Subject};
use signex_i18n::{I18n, RenderTranslatable as _, Translatable, ids, t};
use signex_io::ActorId;

use super::deferred::OwedWork;

use super::deferred::DeferredRequest;
use super::handler::Verdict;
use super::journal::AccessEntry;
use super::reply::Status;
use super::{AgentMsg, ConnectionId, Origin};
use crate::app::command::request::admission_reason;
use crate::app::command::{CommandArgs, CommandRequest, OperandValue};
use crate::app::core::ports::admission::{Action, ConsentRequest, ModeFacts};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::keymap::permission::{AgentPermissionMode, PermissionClass, PermissionVerdict};

/// How long a request waits for the person's answer before it is refused.
pub(crate) const APPROVAL_TIMEOUT: Duration = Duration::from_secs(60);

/// How long the next request's answers take no click after the person
/// answered one, so the second click of a double-click on Allow does not
/// answer it (decided by Caner 2026-12-06, #3320).
pub(crate) const ANSWER_GUARD: Duration = Duration::from_millis(400);

/// A connection as the person sees it: its process and the name its client
/// gives. Session allowances and a connection's own mode belong to it.
pub type AgentPeer = (Option<u32>, Option<String>);

/// The person's answer to a waiting request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalAnswer {
    Allow,
    /// Allow, and let the connection's next requests of the same class run
    /// without asking until it closes.
    AllowForSession,
    Deny,
}

/// A request that waits for the person's answer.
pub(crate) struct PendingApproval {
    pub(crate) peer: AgentPeer,
    class: PermissionClass,
    pub(crate) request: CommandRequest,
    /// The named document's name, as the approval line shows it.
    pub(crate) document: String,
    /// Its project's file (`None`: a document of no project).
    pub(super) project: Option<PathBuf>,
    origin: Origin,
    /// The subject the socket stamped on it: only a `Person` of its acting
    /// user answers it (ADR-0008 D7).
    pub(super) subject: Subject,
}

/// The Preferences draft of the mode of the project in view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentModeDraft {
    pub(crate) project: PathBuf,
    /// The project's name, for the setting's help.
    pub(crate) name: String,
    pub(crate) saved: AgentPermissionMode,
    pub(crate) draft: AgentPermissionMode,
}

/// What the app keeps for the permission modes. A person's choice only: no
/// catalog command and no request field can loosen it.
#[derive(Default)]
pub(crate) struct PermissionState {
    /// The mode per project, by its `.snxprj` path (`prefs.json`
    /// `agent_permission_modes`); a project not listed is Manual.
    pub(crate) project_modes: BTreeMap<PathBuf, AgentPermissionMode>,
    /// The projects, by their `.snxprj` path, whose person granted agents
    /// `network-read` (#3686, `prefs.json` `agent_network_read`); a project
    /// not listed keeps its agents offline, whatever a client claims.
    pub(crate) network_read: BTreeSet<PathBuf>,
    /// The connections seen since they opened, each with the mode the person
    /// gave it for this session (`None`: the project's).
    pub(crate) peers: BTreeMap<AgentPeer, Option<AgentPermissionMode>>,
    /// The name each client process gave on its first request (`None`: it
    /// gave none), kept until its connections close (#3301): a later name, or
    /// none, would key a new peer and drop the mode the person set.
    client_names: BTreeMap<Option<u32>, Option<String>>,
    /// "Allow for this session": the classes a connection runs unasked, per
    /// acting user, connection and class (ADR-0008 D7).
    allowances: Vec<(ActorId, AgentPeer, PermissionClass)>,
    /// The requests waiting for the person's answer, by ticket (oldest
    /// first).
    pub(crate) pending: BTreeMap<u64, PendingApproval>,
    /// Set by an answer for [`ANSWER_GUARD`]: the next request's answers
    /// are greyed and an answer is dropped. The number names the guard, so
    /// an older guard's end leaves a newer one on.
    pub(crate) answer_guard: Option<u64>,
    /// The number the next guard takes.
    guards: u64,
}

impl PermissionState {
    pub(crate) fn with_project_modes(
        project_modes: BTreeMap<PathBuf, AgentPermissionMode>,
    ) -> Self {
        Self {
            project_modes,
            ..Self::default()
        }
    }

    /// The person's mode for `project`.
    pub(crate) fn project_mode(&self, project: &Path) -> AgentPermissionMode {
        self.project_modes.get(project).copied().unwrap_or_default()
    }

    /// Did the person grant agents `network-read` on `project` (#3686)?
    pub(crate) fn grants_network_read(&self, project: &Path) -> bool {
        self.network_read.contains(project)
    }

    /// The mode a request of `peer` on `project` meets: the connection's own
    /// mode, else the project's, and never looser than the mode the client
    /// `asked` for itself.
    pub(crate) fn mode_for(
        &self,
        peer: &AgentPeer,
        project: Option<&Path>,
        asked: Option<AgentPermissionMode>,
    ) -> AgentPermissionMode {
        let own = self.peers.get(peer).copied().flatten();
        let mode =
            own.unwrap_or_else(|| project.map_or_else(Default::default, |p| self.project_mode(p)));
        asked.map_or(mode, |asked| mode.stricter(asked))
    }

    /// The name process `pid`'s requests go under: the one it gave first,
    /// whatever `asked` says now.
    pub(super) fn client_name(&mut self, pid: Option<u32>, asked: Option<&str>) -> Option<String> {
        self.client_names
            .entry(pid)
            .or_insert_with(|| asked.map(str::to_string))
            .clone()
    }

    /// Every connection of process `pid` has closed: its session allowances
    /// and its own modes go. The tickets of its waiting requests are
    /// returned, taken out of the queue.
    pub(super) fn forget_pid(&mut self, pid: Option<u32>) -> Vec<(u64, PendingApproval)> {
        self.client_names.remove(&pid);
        self.peers.retain(|(who, _), _| *who != pid);
        self.allowances.retain(|(_, (who, _), _)| *who != pid);
        let gone: Vec<u64> = self
            .pending
            .iter()
            .filter(|(_, pending)| pending.peer.0 == pid)
            .map(|(ticket, _)| *ticket)
            .collect();
        gone.into_iter()
            .filter_map(|ticket| Some((ticket, self.pending.remove(&ticket)?)))
            .collect()
    }
}

/// The connection a command run under `origin` comes from; none for the
/// person.
pub(crate) fn peer_of(origin: &Origin) -> AgentPeer {
    match origin {
        Origin::Agent { pid, client } => (*pid, client.clone()),
        Origin::Person => (None, None),
    }
}

/// `peer` as the person reads it: its client's name, else its process.
pub(crate) fn agent_peer_label(peer: &AgentPeer, i18n: &I18n) -> String {
    match peer {
        (_, Some(client)) => client.clone(),
        (Some(pid), None) => {
            t!(i18n, ids::OVERLAY_AGENT_APPROVAL_PID, "pid" => pid.to_string()).into_string()
        }
        (None, None) => t!(i18n, ids::OVERLAY_AGENT_APPROVAL_UNNAMED).into_string(),
    }
}

/// The catalog label of each mode, in the order the Preferences row lists
/// them.
pub(crate) fn mode_label(mode: AgentPermissionMode) -> signex_i18n::MessageId {
    match mode {
        AgentPermissionMode::Plan => ids::PREFERENCES_AGENT_MODE_PLAN,
        AgentPermissionMode::Manual => ids::PREFERENCES_AGENT_MODE_MANUAL,
        AgentPermissionMode::AutoEdit => ids::PREFERENCES_AGENT_MODE_AUTO_EDIT,
        AgentPermissionMode::FullAuto => ids::PREFERENCES_AGENT_MODE_FULL_AUTO,
    }
}

fn refusal(reason: Translatable) -> Verdict {
    (Status::Refused, Some(reason.render_en_us()), None)
}

/// Why a mode refuses `command` (Plan, or a stricter one the client asked).
fn plan_mode_refusal(command: &str) -> Translatable {
    Translatable::new(ids::COMMAND_NEEDS_AGENT_PLAN_MODE).arg("command", command)
}

/// Why admission denied `command` by `rule`, in en-US: a mode's refusal
/// keeps its own words.
pub(super) fn denial_reason(command: &AppCommandId, rule: RuleId) -> String {
    match rule {
        RuleId::ModeRefuses => plan_mode_refusal(command.as_str()).render_en_us(),
        rule => admission_reason(command, rule),
    }
}

/// What admission says about an agent's request, with what parking it for
/// the person's answer needs.
struct AgentAdmission {
    class: PermissionClass,
    decision: Decision,
    /// The named document's name and its project's file (not looked up for
    /// a read, which never waits).
    named: Option<(String, Option<PathBuf>)>,
}

impl Signex {
    /// The connection the request running now comes from.
    pub(crate) fn agent_peer(&self) -> AgentPeer {
        peer_of(&self.agent.origin)
    }

    /// The `document` a request names: its name and its project's file. A
    /// document with no file of its own (a component row) still resolves.
    fn agent_named_document(&mut self, args: &CommandArgs) -> Option<(String, Option<PathBuf>)> {
        agent_named_document(self, args)
    }

    /// Admission for an agent's request (ADR-0008 D7, D8): the `subject` the
    /// socket stamped, the command's row, and the mode `peer` meets on the
    /// project `args` names, never looser than the mode the client `asked`
    /// for itself. `let_in`: the request was let in before, by a recorded
    /// answer of the person (D7) or as owed work the mode let in (#3684). A
    /// mode that now asks lets a recorded answer, and owed work whose change
    /// is still to be made, run; it denies owed work whose change is made,
    /// until park-and-ask lands (#3731). The caller journals the decision as
    /// the outcome it comes to (D7).
    fn admit_agent(
        &mut self,
        subject: &Subject,
        peer: &AgentPeer,
        (command, args): (&AppCommandId, &CommandArgs),
        asked: Option<AgentPermissionMode>,
        let_in: Option<OwedWork>,
    ) -> AgentAdmission {
        admit_agent(self, subject, peer, (command, args), asked, let_in)
    }

    /// Work of `peer` let in before meets admission again before it runs
    /// (#3684; ADR-0008 D7, D9), under the `subject` it was stamped with: the
    /// rule when admission now denies it. A mode that now asks lets it run
    /// when the person's recorded answer let it in (`Answered`) or the mode
    /// did and its change is still to be made (`NotStarted`); it denies work
    /// whose change is made (`Applied`, `owed-work`) until park-and-ask
    /// lands (#3731). The client's own `mode` was met on arrival and can
    /// only have refused then, so it is not needed here. The decision is
    /// journaled (D7).
    pub(super) fn owed_refusal(
        &mut self,
        subject: &Subject,
        peer: &AgentPeer,
        (command, args): (&AppCommandId, &CommandArgs),
        let_in: OwedWork,
    ) -> Option<RuleId> {
        owed_refusal(self, subject, peer, (command, args), let_in)
    }

    /// Admission's gate for a socket request (#2274; ADR-0008 D7), after the
    /// allowlist and the document gate: `None` lets the request run now;
    /// otherwise its verdict (a refusal, or a wait for the person's answer)
    /// and the task it left. Deny overrides, so nothing that admission denies
    /// waits for an answer first. `asked` is the mode the client sent for
    /// itself. The decision is journaled as the outcome it comes to: an Ask
    /// with no open document to ask about is refused, and journaled so (D7).
    pub(super) fn permission_gate(
        &mut self,
        request: &CommandRequest,
        asked: Option<AgentPermissionMode>,
    ) -> Option<(Verdict, Task<Message>)> {
        permission_gate(self, request, asked)
    }

    /// Park `pending` until the person answers: one line in Messages and the
    /// approval line at the bottom of the window, never a dialog. The reply
    /// waits on a ticket as a request waiting for its reads does, and the
    /// ticket's timer ([`Signex::approval_timers`]) refuses it after
    /// [`APPROVAL_TIMEOUT`].
    fn park_for_approval(&mut self, pending: PendingApproval) -> (Verdict, Task<Message>) {
        park_for_approval(self, pending)
    }

    /// One timer per waiting request: it reports the ticket timed out after
    /// [`APPROVAL_TIMEOUT`], and ends with the wait (an answer drops it).
    /// Both timers wait on the app's clock port (#3619).
    pub(super) fn approval_timers(&self) -> Subscription<Message> {
        approval_timers(self)
    }

    /// The answer guard `guard` ran its time: the waiting request's answers
    /// take clicks again. An older guard's end leaves a newer one on.
    pub(super) fn handle_answer_guard_ended(&mut self, guard: u64) {
        handle_answer_guard_ended(self, guard)
    }

    /// The person answered the request waiting on `ticket`. An answer to a
    /// request already answered (or timed out) does nothing, and neither
    /// does one within [`ANSWER_GUARD`] of the last answer (#3320): its
    /// buttons were greyed. The window's answer is the person's `answer`
    /// call (ADR-0008 D7): when admission does not record it, Messages says
    /// why and the request still waits.
    pub(super) fn handle_approval_answered(
        &mut self,
        ticket: u64,
        answer: ApprovalAnswer,
    ) -> Task<Message> {
        handle_approval_answered(self, ticket, answer)
    }

    /// Nobody answered the request waiting on `ticket` in time: refused, with
    /// nothing changed.
    pub(super) fn handle_approval_timed_out(&mut self, ticket: u64) -> Task<Message> {
        handle_approval_timed_out(self, ticket)
    }

    /// Every connection of `pid` closed: its allowances and its own modes
    /// go, and what it left waiting is refused.
    pub(super) fn forget_agent_pid(&mut self, pid: Option<u32>) {
        forget_agent_pid(self, pid)
    }

    /// The connection `connection` closed (#3701): every request of it still
    /// waiting is marked closed, so the gate turns it away when its work
    /// lands, never as a headless run's; one waiting for the person's answer
    /// is refused now. Keyed on the connection, never on its process and
    /// name, which a new process can take.
    pub(super) fn close_agent_connection(&mut self, connection: &ConnectionId) {
        close_agent_connection(self, connection)
    }

    /// Refuse `pending`, parked on `ticket`: its connection closed.
    fn refuse_parked_of_closed(&mut self, ticket: u64, pending: &PendingApproval) {
        refuse_parked_of_closed(self, ticket, pending)
    }

    /// A connection the person can give a mode of its own.
    pub(super) fn note_agent_peer(&mut self, peer: AgentPeer) {
        note_agent_peer(self, peer)
    }

    /// The person gave `peer` a mode of its own for this session, or (`None`)
    /// put it back on the project's. Every open project records it.
    pub(crate) fn choose_agent_connection_mode(
        &mut self,
        peer: AgentPeer,
        mode: Option<AgentPermissionMode>,
    ) -> Task<Message> {
        choose_agent_connection_mode(self, peer, mode)
    }

    /// The Preferences draft of the mode of the project in view; `None`
    /// while no project is.
    pub(crate) fn agent_mode_draft(&self) -> Option<AgentModeDraft> {
        agent_mode_draft(self)
    }

    /// Preferences Save: the drafted mode becomes the project's, is written
    /// to `prefs.json` off the UI thread and is recorded in the project's
    /// access journal. `None` when the draft did not change it.
    pub(crate) fn commit_agent_mode_draft(&mut self) -> Option<Task<Message>> {
        commit_agent_mode_draft(self)
    }

    /// One access line for `pending` in its project's journal: `event` with
    /// the command and the document it names.
    fn journal_approval(
        &mut self,
        pending: &PendingApproval,
        event: &'static str,
    ) -> Task<Message> {
        journal_approval(self, pending, event)
    }
}

fn agent_named_document(app: &mut Signex, args: &CommandArgs) -> Option<(String, Option<PathBuf>)> {
    let Some(OperandValue::Document(target)) = args.operand("document") else {
        return None;
    };
    let entry = app.resolve_document_target(target).ok()?;
    Some((entry.name, entry.project.map(|p| p.path)))
}

fn admit_agent(
    app: &mut Signex,
    subject: &Subject,
    peer: &AgentPeer,
    (command, args): (&AppCommandId, &CommandArgs),
    asked: Option<AgentPermissionMode>,
    let_in: Option<OwedWork>,
) -> AgentAdmission {
    let action = Action::of(app.command_metadata(command));
    let class = match action {
        Action::Row {
            capability: Some(capability),
            ..
        } => capability.permission_class(),
        _ => PermissionClass::Read,
    };
    let named = if class == PermissionClass::Read {
        None
    } else {
        app.agent_named_document(args)
    };
    let project = named.as_ref().and_then(|(_, project)| project.as_deref());
    let allowance = (app.agent.permission.allowances.iter())
        .any(|(actor, who, held)| Some(actor) == subject.actor() && who == peer && *held == class);
    let facts = ModeFacts {
        mode: app.agent.permission.mode_for(peer, project, asked),
        allowance,
        answered: match let_in {
            Some(OwedWork::Answered(proof)) => Some(proof),
            _ => None,
        },
        owed: let_in.and_then(OwedWork::owed_mark),
    };
    let decision = app
        .document_state
        .admission
        .decide(subject, &action, Some(&facts));
    AgentAdmission {
        class,
        decision,
        named,
    }
}

fn owed_refusal(
    app: &mut Signex,
    subject: &Subject,
    peer: &AgentPeer,
    (command, args): (&AppCommandId, &CommandArgs),
    let_in: OwedWork,
) -> Option<RuleId> {
    let what = (command, args);
    let decision = app
        .admit_agent(subject, peer, what, None, Some(let_in))
        .decision;
    app.journal_decision(subject, peer, (command.as_str(), Some(args)), decision);
    (decision.verdict == PermissionVerdict::Refuse).then_some(decision.rule)
}

fn permission_gate(
    app: &mut Signex,
    request: &CommandRequest,
    asked: Option<AgentPermissionMode>,
) -> Option<(Verdict, Task<Message>)> {
    let peer = app.agent_peer();
    let subject = app.agent_subject();
    let what = (&request.command, &request.args);
    let AgentAdmission {
        class,
        decision,
        named,
    } = app.admit_agent(&subject, &peer, what, asked, None);
    let command = request.command.as_str();
    let outcome = match (decision.verdict, &named) {
        (PermissionVerdict::Ask, None) => Decision::deny(decision.rule),
        _ => decision,
    };
    app.journal_decision(&subject, &peer, (command, Some(&request.args)), outcome);
    match decision.verdict {
        PermissionVerdict::Allow => None,
        PermissionVerdict::Refuse => {
            let why = denial_reason(&request.command, decision.rule);
            Some(((Status::Refused, Some(why), None), Task::none()))
        }
        PermissionVerdict::Ask => {
            let Some((document, project)) = named else {
                let why = Translatable::new(ids::COMMAND_NEEDS_AGENT_APPROVAL_NO_DOCUMENT)
                    .arg("command", command);
                return Some((refusal(why), Task::none()));
            };
            let pending = PendingApproval {
                peer,
                class,
                request: request.clone(),
                document,
                project,
                origin: app.agent.origin.clone(),
                subject,
            };
            Some(app.park_for_approval(pending))
        }
    }
}

fn park_for_approval(app: &mut Signex, pending: PendingApproval) -> (Verdict, Task<Message>) {
    let ticket = app.document_state.next_agent_ticket();
    let asked = t!(
        app.ui_state.i18n,
        ids::OVERLAY_AGENT_APPROVAL_ASKED,
        "client" => agent_peer_label(&pending.peer, &app.ui_state.i18n),
        "command" => pending.request.command.as_str(),
        "document" => pending.document.as_str(),
        "seconds" => APPROVAL_TIMEOUT.as_secs(),
    );
    crate::diagnostics::log_info(asked.into_string());
    let journaled = app.journal_approval(&pending, "approval_asked");
    app.agent.deferred = Some(DeferredRequest {
        ticket,
        if_revision: pending.request.if_revision,
    });
    // The Ask opens a consent ticket bound to this very request (D7).
    let operands = super::consent::consent_operands(&pending.request);
    let request = ConsentRequest {
        command: pending.request.command.as_str(),
        operands: &operands,
    };
    let project = pending.project.as_deref();
    (app.document_state).ask_consent(ticket, &request, project, &pending.subject);
    app.agent.permission.pending.insert(ticket, pending);
    // A wait, not a refusal at the gate: no access line for it.
    app.agent.reached_handler = true;
    let waiting = refusal(Translatable::new(ids::COMMAND_NEEDS_AGENT_APPROVAL_WAITING));
    (waiting, journaled)
}

fn approval_timers(app: &Signex) -> Subscription<Message> {
    let clock = app.ui_state.io.clock;
    let timeouts = app.agent.permission.pending.keys().map(|ticket| {
        Subscription::run_with((*ticket, clock), |(ticket, clock)| {
            let (ticket, clock) = (*ticket, *clock);
            iced::futures::stream::once(async move {
                clock.sleep(APPROVAL_TIMEOUT).await;
                Message::Agent(AgentMsg::ApprovalTimedOut { ticket })
            })
        })
    });
    // The answer guard's end (#3320), while one is on.
    let guard = app.agent.permission.answer_guard.map(|guard| {
        Subscription::run_with(("agent-answer-guard", guard, clock), |(_, guard, clock)| {
            let (guard, clock) = (*guard, *clock);
            iced::futures::stream::once(async move {
                clock.sleep(ANSWER_GUARD).await;
                Message::Agent(AgentMsg::AnswerGuardEnded { guard })
            })
        })
    });
    Subscription::batch(timeouts.chain(guard))
}

fn handle_answer_guard_ended(app: &mut Signex, guard: u64) {
    let state = &mut app.agent.permission;
    if state.answer_guard == Some(guard) {
        state.answer_guard = None;
    }
}

fn handle_approval_answered(
    app: &mut Signex,
    ticket: u64,
    answer: ApprovalAnswer,
) -> Task<Message> {
    if app.agent.permission.answer_guard.is_some() {
        return Task::none();
    }
    if !app.agent.permission.pending.contains_key(&ticket)
        || !app.record_window_answer(ticket, answer != ApprovalAnswer::Deny)
    {
        return Task::none();
    }
    let Some(pending) = app.agent.permission.pending.remove(&ticket) else {
        return Task::none();
    };
    let state = &mut app.agent.permission;
    state.guards += 1;
    state.answer_guard = Some(state.guards);
    let event = match answer {
        ApprovalAnswer::Deny => {
            let journaled = app.journal_approval(&pending, "denied");
            let reason = Translatable::new(ids::COMMAND_NEEDS_AGENT_APPROVAL_DENIED)
                .arg("command", pending.request.command.as_str())
                .arg("document", pending.document.as_str());
            app.answer_parked(ticket, pending.request.command.as_str(), reason);
            return journaled;
        }
        ApprovalAnswer::Allow => "approved",
        ApprovalAnswer::AllowForSession => {
            if let Some(actor) = pending.subject.actor() {
                let allowance = (actor.clone(), pending.peer.clone(), pending.class);
                let allowances = &mut app.agent.permission.allowances;
                if !allowances.contains(&allowance) {
                    allowances.push(allowance);
                }
            }
            "approved_for_session"
        }
    };
    let journaled = app.journal_approval(&pending, event);
    let PendingApproval {
        request,
        project,
        origin,
        ..
    } = pending;
    let ran = app.run_after_approval(ticket, request, project, origin);
    Task::batch([journaled, ran])
}

fn handle_approval_timed_out(app: &mut Signex, ticket: u64) -> Task<Message> {
    let Some(pending) = app.agent.permission.pending.remove(&ticket) else {
        return Task::none();
    };
    app.document_state.withdraw_consent(ticket);
    let journaled = app.journal_approval(&pending, "approval_timed_out");
    let reason = Translatable::new(ids::COMMAND_NEEDS_AGENT_APPROVAL_TIMED_OUT)
        .arg("command", pending.request.command.as_str())
        .arg("seconds", APPROVAL_TIMEOUT.as_secs());
    app.answer_parked(ticket, pending.request.command.as_str(), reason);
    journaled
}

fn forget_agent_pid(app: &mut Signex, pid: Option<u32>) {
    for (ticket, pending) in app.agent.permission.forget_pid(pid) {
        app.refuse_parked_of_closed(ticket, &pending);
    }
}

fn close_agent_connection(app: &mut Signex, connection: &ConnectionId) {
    let mut parked = Vec::new();
    for (ticket, waiting) in &mut app.agent.waiting {
        if waiting.reply.connection() == connection {
            waiting.closed = true;
            parked.push(*ticket);
        }
    }
    parked.sort_unstable();
    for ticket in parked {
        if let Some(pending) = app.agent.permission.pending.remove(&ticket) {
            app.refuse_parked_of_closed(ticket, &pending);
        }
    }
}

fn refuse_parked_of_closed(app: &mut Signex, ticket: u64, pending: &PendingApproval) {
    app.document_state.withdraw_consent(ticket);
    let reason = Translatable::new(ids::COMMAND_NEEDS_AGENT_APPROVAL_CLOSED)
        .arg("command", pending.request.command.as_str());
    app.answer_parked(ticket, pending.request.command.as_str(), reason);
}

fn note_agent_peer(app: &mut Signex, peer: AgentPeer) {
    app.agent.permission.peers.entry(peer).or_insert(None);
}

fn choose_agent_connection_mode(
    app: &mut Signex,
    peer: AgentPeer,
    mode: Option<AgentPermissionMode>,
) -> Task<Message> {
    let Some(own) = app.agent.permission.peers.get_mut(&peer) else {
        return Task::none();
    };
    if *own == mode {
        return Task::none();
    }
    *own = mode;
    let open = app.open_project_files();
    let (pid, client) = peer;
    let name = mode.map_or("project", AgentPermissionMode::name);
    app.journal_access_to(&open, |ts, _| {
        AccessEntry::new(ts, "mode", "socket")
            .with_peer(pid, client.clone())
            .with_reason(name)
    })
}

fn agent_mode_draft(app: &Signex) -> Option<AgentModeDraft> {
    let project = app.document_state.active_document_project()?;
    let saved = app.agent.permission.project_mode(&project.path);
    Some(AgentModeDraft {
        project: project.path.clone(),
        name: project.data.name.clone(),
        saved,
        draft: saved,
    })
}

fn commit_agent_mode_draft(app: &mut Signex) -> Option<Task<Message>> {
    let draft = app.ui_state.preferences_pages.agent_mode.as_mut()?;
    if draft.draft == draft.saved {
        return None;
    }
    draft.saved = draft.draft;
    let (project, mode) = (draft.project.clone(), draft.draft);
    app.agent
        .permission
        .project_modes
        .insert(project.clone(), mode);
    let written = project.clone();
    let write =
        crate::fonts::background_pref_write(crate::fonts::AGENT_MODES_PREF_KEY, move || {
            crate::fonts::write_agent_mode_pref(&written, mode);
        });
    let journaled = app.journal_access_to(&[project], |ts, _| {
        AccessEntry::new(ts, "mode", "socket").with_reason(mode.name())
    });
    Some(Task::batch([write, journaled]))
}

fn journal_approval(
    app: &mut Signex,
    pending: &PendingApproval,
    event: &'static str,
) -> Task<Message> {
    let Some(project) = pending.project.clone() else {
        return Task::none();
    };
    let (pid, client) = pending.peer.clone();
    let what = format!("{} {}", pending.request.command.as_str(), pending.document);
    app.journal_access_to(&[project], |ts, _| {
        AccessEntry::new(ts, event, "socket")
            .with_peer(pid, client.clone())
            .with_reason(what.clone())
    })
}

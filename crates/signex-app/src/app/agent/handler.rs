//! The app's side of the agent channel (#1924): everything a request does
//! happens here, inside `Signex::update`, so it is one step of the same queue
//! as a click. A request names its document, runs through the command's own
//! handler (the engine channel) and never reads or writes the active tab,
//! focus, panels, selection or tool. Every request is logged to Messages.

use iced::{Subscription, Task};
use serde_json::Value;
use signex_commands::agent::{self as wire, Request, Status};

use signex_io::{Lost, OpenProjects, ProjectClaim, answer_inline};

use super::journal::record::rights_within;
use super::journal::{AccessEntry, Lane};
use super::reply::{RequestMessages, changed_between};
use super::wire::request_refusal;
use super::{AgentCall, AgentMsg, Input, allow, listener};
use crate::app::command::{AgentGatePassed, CommandRequest, RequestOutcome, RequestSurface};
use crate::app::{Message, Signex};
use crate::configure::native::project_key;
use crate::keymap::AppCommandId;

/// What running one request came to: the status, its reason and its data.
pub(super) type Verdict = (Status, Option<String>, Option<Value>);

/// The headless run that holds a project: its process, `None` while it has
/// not written its registry entry, and where that entry is.
pub(crate) type HeldByRun = (Option<u32>, String);

/// The longest reason or command text the Messages line repeats.
const LOGGED_TEXT_CHARS: usize = 200;

/// How often an unregistered project is tried again while listening.
pub(super) const REGISTRY_RETRY: std::time::Duration = std::time::Duration::from_secs(5);

/// How many times a failed listener is restarted before it stays off.
pub(super) const MAX_RESTARTS: u32 = 5;

/// The wait before restart number `restarts` + 1 (2, 4, 8, 16, 32 s), or
/// `None` once it has been restarted [`MAX_RESTARTS`] times.
pub(super) fn restart_delay(restarts: u32) -> Option<std::time::Duration> {
    (restarts < MAX_RESTARTS).then(|| std::time::Duration::from_secs(2_u64 << restarts))
}

fn refused(reason: impl Into<String>) -> Verdict {
    (Status::Refused, Some(reason.into()), None)
}

/// `text` as one safe, bounded piece of a Messages line: control characters
/// and anything past [`LOGGED_TEXT_CHARS`] are dropped.
fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .take(LOGGED_TEXT_CHARS)
        .collect()
}

impl Signex {
    /// Route one agent message. The Command Log's footer follows the
    /// listener's endpoint (#2458).
    pub(crate) fn dispatch_agent_message(&mut self, message: AgentMsg) -> Task<Message> {
        dispatch_agent_message(self, message)
    }

    /// Where the agent socket listens, while it does.
    pub(crate) fn agent_listening_endpoint(&self) -> Option<String> {
        agent_listening_endpoint(self)
    }

    fn route_agent_message(&mut self, message: AgentMsg) -> Task<Message> {
        route_agent_message(self, message)
    }

    /// The subscription that listens for agents; none while the "Allow agent
    /// connections" setting is off.
    ///
    /// While a listener is up and the last registry write left a project
    /// unregistered, a timer asks for another try every [`REGISTRY_RETRY`].
    pub(crate) fn agent_listener_subscription(&self) -> Subscription<Message> {
        agent_listener_subscription(self)
    }

    /// The Save of Preferences committed the draft of "Allow agent
    /// connections". Turning it off forgets the listener here; its
    /// subscription ends with the next `subscription()` and closes the socket
    /// and every connection.
    pub(crate) fn commit_agent_connections_pref(&mut self) {
        commit_agent_connections_pref(self)
    }

    /// Write the registry for the projects open now, if they changed since it
    /// was last written, whether or not agent connections are on: an open
    /// project is listed (with the endpoint once a listener is up, without one
    /// before), so a headless run never works on a file open here. A headless
    /// app lists nothing: it is the run. Called at the end of every update; the
    /// write runs on a worker.
    pub(crate) fn sync_agent_registry(&mut self) -> Option<Task<Message>> {
        sync_agent_registry(self)
    }

    /// The quit path: close the listener and remove its files before `next`,
    /// so an exit that skips the subscription's own cleanup leaves none.
    ///
    /// It also cleans the boot ids a listener of this run reported, with the
    /// setting off, and removes this process's registry entries (the projects
    /// are closing with it) and releases its locks. A headless app, which
    /// listed nothing, adds no task.
    pub(crate) fn agent_cleanup_then(&mut self, next: Task<Message>) -> Task<Message> {
        agent_cleanup_then(self, next)
    }

    /// The window claims the project it is about to open: it takes the shared
    /// lock on the project's lock file, now, in the update that opens it, and
    /// holds it for as long as the project stays open. Many windows can hold
    /// it; a headless `signex-cli` run holds it exclusively, so while one runs
    /// this fails with the run's process and its entry file, and the app does
    /// not open a project an agent is editing without a window. The lock is
    /// what `signex-cli` finds when it looks: nothing can slip in between this
    /// and the registry entry, which is written later, on a worker. One small
    /// file open and a non-blocking lock, the class of IO that reading the
    /// project file here is. Only the window lists (and claims): an app made
    /// for a test, and the headless run itself, do not. A lock that cannot be
    /// made for another reason is said in Messages and the project opens.
    pub(crate) fn claim_project(&mut self, project: &std::path::Path) -> Result<(), HeldByRun> {
        claim_project(self, project)
    }

    fn handle_agent_request(&mut self, call: AgentCall) -> Task<Message> {
        handle_agent_request(self, call)
    }

    /// Record a request turned away at the gate in the access journal. The
    /// project it names records it; a request that names none (a bad token, a
    /// malformed line) goes to every open project, each seeing only what is
    /// not another project's path.
    pub(super) fn journal_turned_away(
        &mut self,
        pid: Option<u32>,
        reason: Option<&str>,
        named: Option<std::path::PathBuf>,
    ) -> Task<Message> {
        journal_turned_away(self, pid, reason, named)
    }

    /// Answer a request that waited for its reads; its Command Log row takes
    /// the outcome now.
    pub(super) fn send_agent_reply(
        &mut self,
        id: Option<&str>,
        pid: Option<u32>,
        caught: RequestMessages,
        before: &super::ChangeSnapshot,
        verdict: Verdict,
        reply: &super::AgentReply,
    ) {
        send_agent_reply(self, id, pid, caught, before, verdict, reply)
    }

    /// Log one request and answer it on its connection with what it did.
    fn answer_agent(
        &mut self,
        id: Option<&str>,
        pid: Option<u32>,
        caught: RequestMessages,
        before: &super::ChangeSnapshot,
        (status, reason, data): Verdict,
        reply: &super::AgentReply,
    ) {
        answer_agent(self, id, pid, caught, before, (status, reason, data), reply)
    }

    /// Read, check and run one request. The id is returned only once the
    /// token proved the request is from a client that holds it. The request
    /// as read comes back too, so a refusal's journal entry does not read
    /// the line again.
    fn agent_verdict(
        &mut self,
        input: &Input,
    ) -> (Option<String>, Verdict, Task<Message>, Option<Request>) {
        agent_verdict(self, input)
    }

    /// The client's name goes on the origin of this request, the one its
    /// process gave first (#3301); what it says it may do is recorded when it
    /// first says it or changes it.
    fn note_agent_identity(&mut self, request: &Request) -> Task<Message> {
        note_agent_identity(self, request)
    }

    fn run_agent_command(&mut self, request: &Request) -> (Verdict, Task<Message>) {
        run_agent_command(self, request)
    }
}

fn dispatch_agent_message(app: &mut Signex, message: AgentMsg) -> Task<Message> {
    let task = app.route_agent_message(message);
    app.sync_command_log_endpoint();
    task
}

fn agent_listening_endpoint(app: &Signex) -> Option<String> {
    app.agent
        .endpoint
        .clone()
        .filter(|_| app.ui_state.agent_connections_enabled)
}

fn route_agent_message(app: &mut Signex, message: AgentMsg) -> Task<Message> {
    match message {
        AgentMsg::Request(call) => app.handle_agent_request(call),
        AgentMsg::EditReadsLoaded(loaded) => {
            app.document_state.agent_edit_landed();
            app.handle_edit_reads_loaded(*loaded)
        }
        AgentMsg::CheckFinished(finished) => {
            app.document_state.agent_edit_landed();
            app.handle_check_finished(&finished)
        }
        AgentMsg::CopperChecked(checked) => app.copper_check_landed(&checked),
        AgentMsg::AnnotationsListed(listed) => app.handle_annotations_listed(*listed),
        AgentMsg::NotebookRead(read) => app.handle_notebook_read(*read),
        AgentMsg::QueryAnswered(answered) => app.handle_query_answered(*answered),
        AgentMsg::ReadingLanded(landed) => app.handle_reading_landed(*landed),
        AgentMsg::SaveSettled(settled) => app.handle_save_settled(*settled),
        AgentMsg::ApprovalAnswered { ticket, answer } => {
            app.handle_approval_answered(ticket, answer)
        }
        AgentMsg::ApprovalTimedOut { ticket } => app.handle_approval_timed_out(ticket),
        AgentMsg::AnswerGuardEnded { guard } => {
            app.handle_answer_guard_ended(guard);
            Task::none()
        }
        AgentMsg::PeerRefused { pid, reason } => {
            let reason = printable(&reason);
            crate::diagnostics::log_warning(format!(
                "Agent connection refused ({}): {reason}",
                pid_text(pid)
            ));
            // A connection turned away names no project: every open one
            // records it, with no path in the line.
            let open = app.open_project_files();
            app.journal_access_to(&open, |ts, _| {
                AccessEntry::new(ts, "refused", "socket")
                    .with_peer(pid, None)
                    .with_reason(reason.clone())
            })
        }
        AgentMsg::ConnectionOpened { pid } => {
            // Every open project records the connection, with no path; a
            // project opened while it lasts has no `accepted` and so gets
            // no `closed`.
            let open = app.open_project_files();
            app.agent
                .connections
                .entry(pid)
                .or_default()
                .push_back(open.clone());
            app.journal_access_to(&open, |ts, _| {
                AccessEntry::new(ts, "accepted", "socket").with_peer(pid, None)
            })
        }
        AgentMsg::ConnectionClosed { pid, connection } => {
            app.close_agent_connection(&connection);
            // Only the projects that saw it open, and are still open (one
            // closed meanwhile has nowhere to write it), get the line.
            let opened_with = app
                .agent
                .connections
                .get_mut(&pid)
                .and_then(std::collections::VecDeque::pop_front)
                .unwrap_or_default();
            if app
                .agent
                .connections
                .get(&pid)
                .is_some_and(|left| left.is_empty())
            {
                app.agent.connections.remove(&pid);
                app.agent
                    .claimed_rights_seen
                    .retain(|(who, _), _| *who != pid);
                // Its session allowances and own modes end with it (#2274).
                app.forget_agent_pid(pid);
            }
            let still_open: Vec<_> = app
                .open_project_files()
                .into_iter()
                .filter(|project| opened_with.contains(project))
                .collect();
            app.journal_access_to(&still_open, |ts, _| {
                AccessEntry::new(ts, "closed", "socket").with_peer(pid, None)
            })
        }
        AgentMsg::JournalDrained {
            project,
            queue,
            owner,
            lane,
            mut failures,
            kept,
        } => {
            if let Some(ticket) = kept
                && !app.agent.journal.claim_kept(ticket, lane)
            {
                failures.clear();
            }
            // The admission journal writes at every agent request, so the
            // window says its failure once per project instance until it
            // writes again (#3809 review); a headless run's reply says what
            // its own request met. The edit and access journals say each one.
            if lane == Lane::Admission {
                failures.dedup();
                let queue = &mut app.agent.admission_journal;
                let newly = queue.newly_failing(owner, &project, &failures);
                if !newly && app.headless_answers().is_none() {
                    failures.clear();
                }
            }
            for failure in failures {
                crate::diagnostics::log_warning(format!("Agent journal: {failure}"));
            }
            match queue {
                Some(drained) => app.agent.queue_of(lane).drained(drained),
                None => Task::none(),
            }
        }
        AgentMsg::AdmissionJournalFlushedAtClose {
            project,
            owner,
            mut failures,
            kept,
        } => {
            if let Some(ticket) = kept
                && !app.agent.journal.claim_kept(ticket, Lane::Admission)
            {
                failures.clear();
            }
            // A headless run's reply says what its own request met.
            if app.headless_answers().is_none() {
                let queue = &mut app.agent.admission_journal;
                failures = queue.unsaid_at_close(Some(owner), &project, failures);
            }
            for failure in failures {
                crate::diagnostics::log_warning(format!("Agent journal: {failure}"));
            }
            Task::none()
        }
        AgentMsg::ListenerStarted { boot_id, endpoint } => {
            // A start that lands after the setting went off, or from a
            // listener the app has since replaced, is ignored; that
            // subscription is already being dropped.
            if !app.ui_state.agent_connections_enabled
                || app.agent.boot_id() != Some(boot_id.as_str())
            {
                return Task::none();
            }
            crate::diagnostics::log_info(format!("Agent connections: listening on {endpoint}"));
            app.agent.endpoint = Some(endpoint);
            app.agent.registered = None;
            // The last listener's registry trouble is not this one's.
            app.agent.registry_retry = false;
            app.agent.registry_in_flight = false;
            app.agent.note_touched(boot_id);
            app.sync_agent_registry().unwrap_or_else(Task::none)
        }
        AgentMsg::ListenerHealthy { boot_id } => {
            // Only a listener that has served a connection earns back its
            // restarts; one that binds and then fails does not.
            if app.agent.boot_id() == Some(boot_id.as_str()) {
                app.agent.restarts = 0;
            }
            Task::none()
        }
        AgentMsg::ListenerFailed { boot_id, reason } => {
            if app.agent.boot_id() != Some(boot_id.as_str()) {
                return Task::none();
            }
            app.agent.listener_closed();
            let Some(delay) = restart_delay(app.agent.restarts) else {
                crate::diagnostics::log_warning(format!(
                    "Agent connections: stopped: {reason}; it failed {MAX_RESTARTS} times, so it stays off. Turn \"Allow agent connections\" off and on in Preferences to try again"
                ));
                return Task::none();
            };
            app.agent.restarts += 1;
            crate::diagnostics::log_warning(format!(
                "Agent connections: stopped: {reason}; trying again in {} s",
                delay.as_secs()
            ));
            Task::perform(crate::io_ports::sleep(delay), move |()| {
                Message::Agent(AgentMsg::RestartListener {
                    boot_id: boot_id.clone(),
                })
            })
        }
        AgentMsg::RestartListener { boot_id } => {
            // New ids make a new subscription identity, which iced starts.
            if app.ui_state.agent_connections_enabled
                && app.agent.boot_id() == Some(boot_id.as_str())
            {
                app.agent.rotate_ids();
            }
            Task::none()
        }
        AgentMsg::RegistrySynced { boot_id, result } => {
            // The result of a listener that is gone is not this one's.
            if app.agent.boot_id() != Some(boot_id.as_str()) {
                return Task::none();
            }
            app.agent.registry_in_flight = false;
            match result {
                Ok(()) => app.agent.registry_retry = false,
                Err(why) => {
                    // Said once per run of failures, not at every retry.
                    if !app.agent.registry_retry {
                        crate::diagnostics::log_warning(format!(
                            "Agent connections: registry: {why}; trying again every {} s",
                            REGISTRY_RETRY.as_secs()
                        ));
                    }
                    app.agent.registry_retry = true;
                }
            }
            Task::none()
        }
        AgentMsg::RegistryRetryTick => {
            // A write that has not finished (a peer that does not answer)
            // is not piled on.
            if app.agent.registry_in_flight {
                return Task::none();
            }
            // The locks that could not be made are tried again with it.
            app.agent.lock_failed.clear();
            app.agent.unresolved.clear();
            app.agent.registered = None;
            app.sync_agent_registry().unwrap_or_else(Task::none)
        }
    }
}

fn agent_listener_subscription(app: &Signex) -> Subscription<Message> {
    let listening = listener::subscription(
        app.agent
            .listener_config(app.ui_state.agent_connections_enabled),
    );
    let retry = if app.agent.registry_retry || !app.agent.lock_failed.is_empty() {
        iced::time::every(REGISTRY_RETRY).map(|_| Message::Agent(AgentMsg::RegistryRetryTick))
    } else {
        Subscription::none()
    };
    Subscription::batch([listening, retry, app.approval_timers()])
}

fn commit_agent_connections_pref(app: &mut Signex) {
    let wanted = app.ui_state.preferences_draft_agent_connections_enabled;
    if wanted == app.ui_state.agent_connections_enabled {
        return;
    }
    app.ui_state.agent_connections_enabled = wanted;
    if wanted {
        app.agent.restarts = 0;
        // On by the person's choice: an extension may ask again once it
        // is off (#4039).
        app.ui_state
            .preferences_pages
            .agent_connections_ask_cancelled = false;
        crate::diagnostics::log_info(
            "Agent connections: on; an agent running as you can now connect",
        );
    } else {
        app.agent.listener_closed();
        app.agent.rotate_ids();
        crate::diagnostics::log_info(
            "Agent connections: off; the socket is closed and connections are dropped",
        );
    }
}

fn sync_agent_registry(app: &mut Signex) -> Option<Task<Message>> {
    if !app.agent.lists_projects {
        return None;
    }
    let boot_id = app.agent.boot_id()?.to_string();
    let lease = app.agent.lease.clone()?;
    let mut projects: Vec<_> = app
        .document_state
        .projects
        .iter()
        .map(|project| project.path.clone())
        .collect();
    projects.sort();
    // A project that got open some way that did not claim it (the open
    // handler does) is claimed now; a claim that failed is not tried again
    // here before the retry tick, nor a path that did not resolve before
    // the retry time has passed (a clock set back makes it due).
    let now = app.ui_state.io.clock.now();
    for project in &projects {
        if app.agent.project_locks.contains_key(project)
            || app.agent.lock_failed.contains(project)
            || app.agent.unresolved.get(project).is_some_and(|tried| {
                (now - *tried)
                    .to_std()
                    .is_ok_and(|waited| waited < REGISTRY_RETRY)
            })
        {
            continue;
        }
        if let Err((pid, _)) = app.claim_project(project) {
            // A run took the project after the window's claim failed to be
            // made: said once, as its own warning.
            if app.agent.lock_warned.insert(project.clone()) {
                // A run that has not written its entry yet has no pid.
                let run = pid.map_or_else(
                    || "another signex-cli run".to_string(),
                    |pid| format!("a signex-cli run (pid {pid})"),
                );
                crate::diagnostics::log_warning(format!(
                    "Agent registry: {run} now holds {}, which is open here. Save your work \
                         and reopen the project after the run ends.",
                    project.display()
                ));
            }
            app.agent.lock_failed.insert(project.clone());
        }
    }
    // A project that closed lets go of its lock, unless a save of it is
    // still being written: a run that took the lock then would read the
    // old file and write over the save. The lock goes with the update that
    // reports the save done.
    let saving = app.document_state.document_saves.is_any_saving()
        || !app.library.writes.busy_roots().is_empty();
    app.agent
        .project_locks
        .retain(|path, _| saving || projects.contains(path));
    app.agent.lock_failed.retain(|path| projects.contains(path));
    app.agent.lock_warned.retain(|path| projects.contains(path));
    app.agent
        .unresolved
        .retain(|path, _| projects.contains(path));
    if app.agent.registered.as_ref() == Some(&projects) {
        return None;
    }
    app.agent.registered = Some(projects.clone());
    app.agent.registry_in_flight = true;
    app.agent.registry_seq += 1;
    let seq = app.agent.registry_seq;
    // No endpoint while no listener is up: the entries then say the app has
    // the project open and does not listen.
    let endpoint = app.agent.endpoint.clone();
    let listed_as = boot_id.clone();
    Some(Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let open = OpenProjects {
                    seq,
                    boot_id: listed_as,
                    endpoint,
                    protocol: wire::PROTOCOL.to_string(),
                    projects: projects
                        .iter()
                        .map(|project| project_key(project))
                        .collect::<Result<_, _>>()?,
                };
                answer_inline(|reply| lease.list(open, reply))
                    .unwrap_or_else(|Lost| Err("the registry write did not answer".to_string()))
            })
            .await
            .unwrap_or_else(|error| Err(format!("the registry write did not finish: {error}")))
        },
        move |result| {
            Message::Agent(AgentMsg::RegistrySynced {
                boot_id: boot_id.clone(),
                result,
            })
        },
    ))
}

fn agent_cleanup_then(app: &mut Signex, next: Task<Message>) -> Task<Message> {
    if !app.agent.lists_projects {
        return next;
    }
    let mut ids = std::mem::take(&mut app.agent.touched);
    if let Some(current) = app.agent.boot_id()
        && !ids.iter().any(|id| id == current)
    {
        ids.push(current.to_string());
    }
    let Some(lease) = app.agent.lease.clone() else {
        return next;
    };
    if ids.is_empty() {
        return next;
    }
    app.agent.listener_closed();
    // Nothing is listed again after the exit path: an update that runs
    // before the process ends must not write the entries back.
    app.agent.lists_projects = false;
    // The locks go with this task, which runs after the document, autosave
    // and library writes of the quit path: dropping them here would let a
    // run read a project whose last save is still being written.
    let locks = std::mem::take(&mut app.agent.project_locks);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                for id in &ids {
                    listener::cleanup(&*lease, id, true);
                }
                drop(locks);
            })
            .await
            .ok();
        },
        |()| Message::noop(),
    )
    .chain(next)
}

fn claim_project(app: &mut Signex, project: &std::path::Path) -> Result<(), HeldByRun> {
    if !app.agent.lists_projects || app.agent.project_locks.contains_key(project) {
        return Ok(());
    }
    let Some(lease) = app.agent.lease.clone() else {
        return Ok(());
    };
    let claim = match project_key(project) {
        Ok(key) => answer_inline(|reply| lease.claim(key, reply))
            .unwrap_or_else(|Lost| ProjectClaim::Failed("the lock did not answer".to_string())),
        Err(why) => ProjectClaim::Failed(why),
    };
    // Not asked again at every update: see `sync_agent_registry`.
    if matches!(claim, ProjectClaim::Unresolved) {
        app.agent
            .unresolved
            .insert(project.to_path_buf(), app.ui_state.io.clock.now());
        return Ok(());
    }
    app.agent.unresolved.remove(project);
    let why = match claim {
        ProjectClaim::Held(hold) => {
            app.agent.lock_failed.remove(project);
            app.agent.lock_warned.remove(project);
            app.agent.project_locks.insert(project.to_path_buf(), hold);
            return Ok(());
        }
        ProjectClaim::HeldByRun { pid, listing } => return Err((pid, listing)),
        ProjectClaim::Failed(why) => why,
        other => format!("{other:?}"),
    };
    // Said once, and not tried again before the retry tick.
    if app.agent.lock_warned.insert(project.to_path_buf()) {
        crate::diagnostics::log_warning(format!(
            "Agent registry: {} could not be locked: {why}; trying again every {} s",
            project.display(),
            REGISTRY_RETRY.as_secs()
        ));
    }
    app.agent.lock_failed.insert(project.to_path_buf());
    Ok(())
}

fn handle_agent_request(app: &mut Signex, call: AgentCall) -> Task<Message> {
    // One Command Log row per request, whatever it runs inside (#2458).
    let ticket = app.command_log_enter();
    let caught = RequestMessages::begin();
    let before = app.change_snapshot();
    let origin = super::Origin::agent(call.pid);
    app.agent.reached_handler = false;
    app.begin_request_events();
    // The peer as the request named itself, for a re-check of its mode.
    let (id, verdict, task, peer, read) = app.with_origin(origin, |app| {
        let (id, verdict, task, read) = app.agent_verdict(&call.input);
        (id, verdict, task, app.agent_peer(), read)
    });
    // `hello` ran no command: no Command Log row and no journal line, only
    // the Messages line every request leaves.
    if id.as_deref() == Some(wire::HELLO) {
        app.command_log_leave(ticket);
        app.answer_agent(
            id.as_deref(),
            call.pid,
            caught,
            &before,
            verdict,
            &call.reply,
        );
        return task;
    }
    let (status, reason, _) = &verdict;
    let (status, reason) = (*status, reason.clone());
    // A request turned away before its command was looked at is an access
    // event; one the command's own handler refused is in the edit journal.
    let turned_away = if status == Status::Refused && !app.agent.reached_handler {
        let named = read.and_then(|request| app.project_named_by(&request.operands));
        app.journal_turned_away(call.pid, reason.as_deref(), named)
    } else {
        Task::none()
    };
    let waits = app.agent.deferred.is_some();
    let input = &call.input;
    app.log_agent_request(
        ticket,
        call.pid,
        input,
        id.as_deref(),
        (status, reason, verdict.2.as_ref()),
        waits,
    );
    // A command waiting for its reads answers when they land (#2199), with
    // what its run then changed and logged.
    if let Some(deferred) = app.agent.deferred.take() {
        // The token matched: the request was let in with this one.
        let waiting = super::deferred::WaitingReply {
            id,
            pid: call.pid,
            peer,
            // The socket's stamp; its owed work meets admission again
            // under it (ADR-0008 D3, D9).
            subject: app.agent_subject(),
            reply: call.reply,
            token: app.agent.token().map(|t| t.as_str().to_string()),
            if_revision: deferred.if_revision,
            asked_at: app.document_state.read_revision(),
            events: Some(app.agent.request_events.end()),
            closed: false,
        };
        app.agent.waiting.insert(deferred.ticket, waiting);
        // A landed edit that waits for its check replies with this run's lines (#4114).
        app.keep_copper_check_reply(deferred.ticket, caught, before);
        return Task::batch([task, turned_away]);
    }
    app.answer_agent(
        id.as_deref(),
        call.pid,
        caught,
        &before,
        verdict,
        &call.reply,
    );
    Task::batch([task, turned_away])
}

fn journal_turned_away(
    app: &mut Signex,
    pid: Option<u32>,
    reason: Option<&str>,
    named: Option<std::path::PathBuf>,
) -> Task<Message> {
    let why = reason.map(printable);
    let to = named.map_or_else(|| app.open_project_files(), |project| vec![project]);
    app.journal_access_to(&to, |ts, _| {
        let entry = AccessEntry::new(ts, "refused", "socket").with_peer(pid, None);
        match &why {
            Some(why) => entry.with_reason(why.clone()),
            None => entry,
        }
    })
}

fn send_agent_reply(
    app: &mut Signex,
    id: Option<&str>,
    pid: Option<u32>,
    caught: RequestMessages,
    before: &super::ChangeSnapshot,
    verdict: Verdict,
    reply: &super::AgentReply,
) {
    if let Some(id) = id {
        app.settle_agent_log_row(pid, id, verdict.0, verdict.1.as_deref(), verdict.2.as_ref());
    }
    app.answer_agent(id, pid, caught, before, verdict, reply);
}

fn answer_agent(
    app: &mut Signex,
    id: Option<&str>,
    pid: Option<u32>,
    caught: RequestMessages,
    before: &super::ChangeSnapshot,
    (status, reason, data): Verdict,
    reply: &super::AgentReply,
) {
    let changed = changed_between(before, &app.change_snapshot());
    let events = app.take_request_events(status, &changed);
    // What the command logged, before this request's own line.
    let messages = caught.finish();
    let named = id.map_or_else(
        || "(no command)".to_string(),
        |id| format!("`{}`", printable(id)),
    );
    let why = reason
        .as_deref()
        .map(|why| format!(": {}", printable(why)))
        .unwrap_or_default();
    let line = format!(
        "Agent request ({}): {named} -> {}{why}",
        pid_text(pid),
        status_text(status)
    );
    if status.is_ok() {
        crate::diagnostics::log_info(line);
    } else {
        crate::diagnostics::log_warning(line);
    }
    // #4132: a refusal with a name carries it.
    let code = app
        .document_state
        .refusal_code()
        .filter(|_| status == Status::Refused);
    reply.send(wire::reply_line(
        id,
        status,
        reason.as_deref(),
        code,
        data.as_ref(),
        &messages,
        (&changed, &events),
    ));
}

fn agent_verdict(
    app: &mut Signex,
    input: &Input,
) -> (Option<String>, Verdict, Task<Message>, Option<Request>) {
    // A refusal's name belongs to the request that gave it (#4132).
    app.document_state.clear_refusal_code();
    let line = match input {
        Input::Line(line) => line,
        Input::Oversized => {
            let why = format!(
                "the request is larger than {} bytes",
                wire::MAX_REQUEST_BYTES
            );
            return (None, refused(why), Task::none(), None);
        }
        Input::NotUtf8 => {
            let why = refused("the request is not UTF-8 text");
            return (None, why, Task::none(), None);
        }
    };
    let read = wire::parse_request(line).map_err(request_refusal);
    // A connection that outlived the setting is not served.
    if !app.ui_state.agent_connections_enabled || app.agent.endpoint.is_none() {
        let off = refused("agent connections are off");
        return (None, off, Task::none(), read.ok());
    }
    let request = match read {
        Ok(request) => request,
        Err(why) => return (None, refused(why), Task::none(), None),
    };
    if !app
        .agent
        .token()
        .is_some_and(|token| token.matches(&request.token))
    {
        let why = refused("the session token is missing or wrong");
        return (None, why, Task::none(), Some(request));
    }
    let id = request.id.clone();
    if id == wire::HELLO {
        let verdict = hello_verdict(&request);
        return (Some(id), verdict, Task::none(), Some(request));
    }
    // The app is modal while a branch switch's checkout runs (#3076):
    // every command is refused until it reports back.
    if let Some(branch) = app.checkout_branch() {
        let why =
            format!("a branch switch is running (to {branch}); try again once it has finished");
        return (Some(id), refused(why), Task::none(), Some(request));
    }
    let identity = app.note_agent_identity(&request);
    let (verdict, task) = app.run_agent_command(&request);
    let task = Task::batch([task, identity]);
    (Some(id), verdict, task, Some(request))
}

/// The answer to `hello`: what this app speaks. It reads nothing of the app
/// and is no catalog command.
fn hello_verdict(request: &Request) -> Verdict {
    if !request.operands.is_empty() {
        return refused("`hello` takes no arguments");
    }
    let hello = wire::Hello::of(crate::about::VERSION);
    (Status::Answered, None, Some(serde_json::json!(hello)))
}

fn note_agent_identity(app: &mut Signex, request: &Request) -> Task<Message> {
    let super::Origin::Agent { pid, .. } = app.agent.origin else {
        return Task::none();
    };
    let named = app
        .agent
        .permission
        .client_name(pid, request.client.as_deref());
    if let super::Origin::Agent { client, .. } = &mut app.agent.origin {
        *client = named.clone();
    }
    let client = named;
    app.note_agent_peer((pid, client.clone()));
    if request.claimed_rights.is_empty() {
        return Task::none();
    }
    // The rights go only to the project the request names, and only the
    // paths inside it.
    let Some(project) = app.project_named_by(&request.operands) else {
        return Task::none();
    };
    let seen = (client.clone(), request.claimed_rights.clone());
    let key = (pid, project.clone());
    if app.agent.claimed_rights_seen.get(&key) == Some(&seen) {
        return Task::none();
    }
    app.agent.claimed_rights_seen.insert(key, seen);
    let claimed_rights = request.claimed_rights.clone();
    app.journal_access_to(&[project], |ts, folder| {
        AccessEntry::new(ts, "grants", "socket")
            .with_peer(pid, client.clone())
            .with_capabilities(rights_within(&claimed_rights, folder))
    })
}

fn run_agent_command(app: &mut Signex, request: &Request) -> (Verdict, Task<Message>) {
    let none = Task::none;
    let Ok(command) = AppCommandId::new(request.id.as_str()) else {
        return (refused("not a command id"), none());
    };
    if let Some(why) = allow::refusal(&app.commands, &command) {
        return (refused(why), none());
    }
    if let Some(why) = app.commands.row(command.as_str()).and_then(|meta| {
        agent_network_refusal(app, meta, &request.operands, &request.claimed_rights)
    }) {
        return (refused(why), none());
    }
    let mut texts: Vec<String> = request
        .operands
        .iter()
        .map(|(name, text)| format!("{name}={text}"))
        .collect();
    // A command client's open leaves the person's tab in front unless it
    // asks for `behind=false` (#4147); the handler reads only the operand.
    if allow::opens_in_project(command.as_str())
        && !request.operands.iter().any(|(name, _)| name == "behind")
    {
        texts.push("behind=true".to_string());
    }
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let mut args = match app.parse_operands(&command, &refs) {
        Ok(args) => args,
        Err(error) => return (refused(error.render_en_us()), none()),
    };
    if allow::opens_in_project(command.as_str()) {
        args = match super::document_gate::open_by_resolved_path(app, &command, &args, &texts) {
            Ok(args) => args,
            Err(why) => return (refused(why), none()),
        };
    }
    // The window layout names no document (#2249), but for `view_rotate`,
    // which names the board whose view turns (#2550): the request path
    // refuses its `if_revision`, and its runner marks the handler reached.
    let window_layout = allow::is_window_layout(&command);
    if (!window_layout || allow::names_its_view(&command))
        && let Err(why) = app.check_agent_document(&command, &args)
    {
        return (refused(why), none());
    }
    let (if_revision, asked) = (request.if_revision, request.mode);
    let request = CommandRequest::new(command, args).with_if_revision(if_revision);
    // The person's permission mode (#2274); a refusal here is an access
    // event, like the gates above.
    if let Some(gated) = app.permission_gate(&request, asked) {
        return gated;
    }
    if !window_layout {
        app.agent.reached_handler = true;
    }
    let surface = RequestSurface::Agent(AgentGatePassed::after_gate());
    let subject = app.agent_subject();
    match app.run_command_request(surface, subject, request) {
        (RequestOutcome::Waiting { ticket }, task) => {
            app.agent.deferred = Some(super::deferred::DeferredRequest {
                ticket,
                if_revision,
            });
            (refused("waiting for its reads"), task)
        }
        // #4075: an edit's reply names the undo group it made.
        (outcome, task) => (outcome.into_channel_verdict(), task),
    }
}

/// Why `meta` is refused for reaching the network: `network-read` is the
/// person's grant on the project `operands` name, and the rights the request
/// claims only narrow it (#3686). `None` when it may run.
pub(super) fn agent_network_refusal(
    app: &Signex,
    meta: &crate::command::catalog::CommandMetadata,
    operands: &[(String, String)],
    claimed_rights: &[String],
) -> Option<String> {
    let person_grants = || {
        app.project_named_by(operands)
            .is_some_and(|project| app.agent.permission.grants_network_read(&project))
    };
    allow::network_refusal(meta, person_grants, claimed_rights)
}

fn pid_text(pid: Option<u32>) -> String {
    pid.map_or_else(|| "pid unknown".to_string(), |pid| format!("pid {pid}"))
}

fn status_text(status: Status) -> &'static str {
    match status {
        Status::Ran => "ran",
        Status::Answered => "answered",
        Status::Refused => "refused",
        Status::Failed => "failed",
    }
}

#[cfg(test)]
mod command_log_tests {
    //! #2458: an agent request is one Command Log row, with its client.

    use serde_json::{Value, json};

    use super::super::Input;
    use super::super::tests::{app_at_work, ask_raw_as};
    use crate::app::Signex;
    use crate::panels::command_log::{LogOutcome, LogRow, LogSource};

    fn request(app: &Signex, id: &str, args: Value, client: Option<&str>) -> String {
        let token = app.agent.token().expect("a token").as_str().to_string();
        let mut line = json!({"token": token, "id": id, "args": args});
        if let Some(client) = client {
            line["client"] = json!(client);
        }
        line.to_string()
    }

    fn rows(app: &Signex) -> Vec<LogRow> {
        app.ui_state.command_log.log.rows().cloned().collect()
    }

    #[test]
    fn an_agent_request_is_one_row_naming_its_client_and_pid() {
        let mut app = app_at_work();
        let before = rows(&app).len();
        let line = request(&app, "list_documents", json!({}), Some("bringup-script"));
        let reply = ask_raw_as(&mut app, 4242, Input::Line(line));
        assert_eq!(reply["status"], "answered", "{reply}");
        let rows = rows(&app);
        assert_eq!(rows.len(), before + 1, "{rows:?}");
        let row = rows.last().unwrap();
        assert_eq!(row.command, "list_documents");
        assert_eq!(
            row.source,
            LogSource::Agent {
                client: Some("bringup-script".to_string()),
                pid: Some(4242)
            }
        );
        assert_eq!(row.outcome, LogOutcome::Ok(None));
    }

    /// #3685: a socket client that calls itself `signex-cli` is still a
    /// socket client; its name is only the row's label.
    #[test]
    fn a_socket_client_naming_itself_the_cli_is_logged_as_an_agent() {
        let mut app = app_at_work();
        let line = request(&app, "list_documents", json!({}), Some("signex-cli"));
        let _reply = ask_raw_as(&mut app, 4243, Input::Line(line));
        let row = rows(&app).pop().expect("a row");
        assert_eq!(
            row.source,
            LogSource::Agent {
                client: Some("signex-cli".to_string()),
                pid: Some(4243)
            }
        );
    }

    /// #3685: a headless run's agent rows are the CLI's, whatever name the
    /// run goes under; a window's are agents, whatever name the client gives.
    #[test]
    fn an_agent_row_is_classed_by_its_transport() {
        let mut app = app_at_work();
        let named = |name: &str| Some(name.to_string());
        assert_eq!(
            app.agent_log_source(named("signex-cli"), Some(7)),
            LogSource::Agent {
                client: named("signex-cli"),
                pid: Some(7)
            }
        );
        app.configure_headless(Default::default());
        assert_eq!(
            app.agent_log_source(named("bot"), Some(8)),
            LogSource::Cli { pid: Some(8) }
        );
        assert_eq!(
            app.agent_log_source(None, Some(9)),
            LogSource::Cli { pid: Some(9) }
        );
    }

    #[test]
    fn a_refused_request_is_a_failed_row_with_the_reason_and_its_arguments() {
        let mut app = app_at_work();
        let line = request(&app, "undo", json!({"at": [1, 2]}), None);
        let reply = ask_raw_as(&mut app, 4244, Input::Line(line));
        assert_eq!(reply["status"], "refused", "{reply}");
        let row = rows(&app).pop().expect("a row");
        assert_eq!(row.command, "undo");
        assert_eq!(row.operands.get("at"), Some(&json!([1, 2])));
        assert_eq!(
            row.outcome,
            LogOutcome::Failed(reply["reason"].as_str().unwrap_or_default().to_string())
        );
        assert_eq!(
            row.source,
            LogSource::Agent {
                client: None,
                pid: Some(4244)
            }
        );
    }

    #[test]
    fn a_request_with_a_wrong_token_is_not_logged_and_no_token_reaches_the_log() {
        let mut app = app_at_work();
        let before = rows(&app).len();
        let wrong = json!({"token": "not-the-token", "id": "list_documents", "args": {}});
        let _reply = ask_raw_as(&mut app, 4245, Input::Line(wrong.to_string()));
        assert_eq!(rows(&app).len(), before, "no command was let in");

        let line = request(&app, "list_documents", json!({}), None);
        let _reply = ask_raw_as(&mut app, 4245, Input::Line(line));
        let token = app.agent.token().expect("a token").as_str().to_string();
        assert!(!app.ui_state.command_log.log.to_jsonl().contains(&token));
    }
}

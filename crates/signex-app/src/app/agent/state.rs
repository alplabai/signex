//! What the app keeps for the agent channel (#1924): this boot's id and token,
//! the lease that holds its projects, and what the listener has reported.
//! Nothing here opens a file or a socket; the lease and the listener's
//! subscription do.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_io::{ProjectHold, ProjectLease};

use super::journal::queue::{JournalQueue, Lane};
use super::listener::ListenerConfig;
use super::project_lease::test_lease;
use super::token::{Token, boot_id};
use crate::app::core::ports::admission::RunRight;

/// How many boot ids the quit path remembers (restarts and toggles each add
/// one); cleaning an id twice is harmless.
pub(super) const MAX_TOUCHED: usize = 32;

/// The client name and the rights it last reported.
pub(super) type SeenRights = (Option<String>, Vec<String>);

pub(crate) struct AgentState {
    /// `None` when the system gave no randomness: the listener never starts.
    ids: Option<(String, Token)>,
    /// Holds and lists this window's projects (`Signex::boot` gives the window
    /// its own); `None` in an app that is not the person's window, and for a
    /// user with no runtime folder.
    pub(super) lease: Option<Arc<dyn ProjectLease>>,
    /// The temporary folder a test run's runtime directory is in, removed with
    /// the app (see `project_lease::test_lease`); `None` outside tests.
    pub(super) _test_dir: Option<tempfile::TempDir>,
    /// The socket (or pipe) the listener reported once it was up; `None`
    /// while it is not listening.
    pub(super) endpoint: Option<String>,
    /// The projects the registry was last written for.
    pub(super) registered: Option<Vec<PathBuf>>,
    /// True while an agent request runs, so the code under it can tell an
    /// agent's call from a click.
    pub(crate) serving: bool,
    /// The run of `update_pcb_from_schematic` from operands waiting for its
    /// change list, with its caller's ticket (#2470, #2987): its state and
    /// its call, apart from the person's dialog (#3032).
    pub(crate) update_pcb_run: Option<Box<crate::app::update_pcb::UpdatePcbRun>>,
    /// The last Update PCB read-job number given out. One counter for the
    /// dialog and the runs, so a late result never matches another's read.
    update_pcb_reads: u64,
    /// Who the command running now comes from; the person outside
    /// [`Signex::with_origin`].
    pub(crate) origin: super::Origin,
    /// The right of the request whose command is being dispatched to the
    /// window's handlers, until its own handler takes it
    /// (`command/request/handed.rs`); `None` outside such a dispatch.
    pub(crate) handed_right: Option<RunRight>,
    /// Whether agent commands and connections are journaled (#2253): the
    /// window always does; a headless run only when it may save.
    pub(crate) journals_on: bool,
    /// The name a headless run gave itself, for the lines of its commands.
    pub(crate) run_client: Option<String>,
    /// The file a headless run was started on: the one project its library
    /// names are read against (#4048). `None` in the window.
    pub(crate) run_project: Option<PathBuf>,
    /// Whether the request being answered got as far as its command's
    /// handler; a refusal before that is an access event.
    pub(super) reached_handler: bool,
    /// The journal lines waiting to be written, by project folder.
    pub(crate) journal: JournalQueue,
    /// The admission journal's lines (ADR-0008 D7), on a queue of their own
    /// that shares `journal`'s gate, so the quit path waits for both.
    pub(crate) admission_journal: JournalQueue,
    /// The journal lines of projects whose bind has not answered yet, in
    /// order: stamped when it lands, not written when it does not.
    pub(crate) journal_waiting:
        std::collections::HashMap<crate::app::ProjectId, super::journal::enqueue::Waiting>,
    /// The projects whose bind is running.
    pub(crate) journal_binds_running: std::collections::HashSet<crate::app::ProjectId>,
    /// What the quit and a project's close wait for so that commits queued
    /// behind a bind are made. Boxed: the size budget (#2412).
    pub(crate) commit_waits: Box<crate::app::commit_waits::CommitWaits>,
    /// How long a folder rename waits for its project's journal writes in
    /// flight before it is refused (a test shortens it).
    pub(crate) rename_journal_wait: std::time::Duration,
    /// How long a project's close waits for its journal writes, the summary
    /// read it makes and the bind its commits wait for, side by side (a
    /// test shortens it).
    pub(crate) close_journal_wait: std::time::Duration,
    /// How long the quit waits for the journal in total, counted from when
    /// its journal step runs (a test shortens it).
    pub(crate) quit_journal_wait: std::time::Duration,
    /// The read a project's close makes of its edit journal for the
    /// commits that want a summary, by project: made for a commit running
    /// or queued, dropped once none uses it.
    pub(crate) closing_reads:
        std::collections::HashMap<crate::app::ProjectId, super::journal::summary_read::ClosingRead>,
    /// The lines not written since they were last said: the folder, the
    /// project instance (none for a project not open), the lane and the
    /// Messages line.
    pub(crate) journal_refused: Vec<(PathBuf, Option<crate::app::ProjectId>, Lane, String)>,
    /// What each client process last said it may do on each project, so a
    /// change is recorded once and not at every request.
    pub(super) claimed_rights_seen: std::collections::BTreeMap<(Option<u32>, PathBuf), SeenRights>,
    /// For each client process, the open connections in the order they opened,
    /// each with the projects that were open when it did: only those get its
    /// `closed` line (a project opened since has no `accepted` to match).
    pub(super) connections:
        std::collections::BTreeMap<Option<u32>, std::collections::VecDeque<Vec<PathBuf>>>,
    /// This run of the app: the revisions and undo groups in the edit journal
    /// belong to it, and a replay is refused in any other (#2253).
    pub(crate) session: String,
    /// Whether the open projects are listed in the registry: the window the
    /// person works in (`Signex::boot`) does. An app made otherwise (a test, a
    /// headless run, which holds its project itself) does not.
    pub(crate) lists_projects: bool,
    /// The number of the last registry write started: they run on worker
    /// threads, and the lease drops one older than the last that ran.
    pub(super) registry_seq: u64,
    /// The shared lock this window holds on each project it has open, by the
    /// project's path, for as long as it stays open (see `claim_project`).
    pub(super) project_locks: std::collections::BTreeMap<PathBuf, Box<dyn ProjectHold>>,
    /// The open projects whose lock could not be made (it failed, or a run
    /// took the project first): not tried again at every update, only at the
    /// registry retry tick.
    pub(super) lock_failed: std::collections::BTreeSet<PathBuf>,
    /// Of those, the ones already said in Messages, so it is said once.
    pub(super) lock_warned: std::collections::BTreeSet<PathBuf>,
    /// The open projects whose path did not resolve, with when it was last
    /// tried by the app's clock: tried again at an update once the registry
    /// retry time has passed, so no timer runs for them and no update asks
    /// every time.
    pub(super) unresolved: std::collections::BTreeMap<PathBuf, chrono::DateTime<chrono::Local>>,
    /// The boot ids whose files this app may have made, for the quit path.
    pub(super) touched: Vec<String>,
    /// The last registry write failed or left a project to another instance;
    /// while it is set (and a listener is up) a timer retries it.
    pub(super) registry_retry: bool,
    /// A registry write is running; a retry tick waits for it.
    pub(super) registry_in_flight: bool,
    /// How many times a failed listener was restarted since it last started.
    pub(super) restarts: u32,
    /// The ticket and `if_revision` of the request just run when it waits
    /// for its reads (#2199): its reply is sent when they land, not now.
    pub(crate) deferred: Option<super::deferred::DeferredRequest>,
    /// The queries that wait for files, for a bind or for their project to
    /// settle, by ticket (#2326), and the exports that wait for the last
    /// (#4445).
    pub(crate) readings: std::collections::BTreeMap<u64, crate::app::command::queries::ParkedQuery>,
    /// The saves of a board reuse block that are answered once the block's
    /// file is written or is not, by ticket, each with its board (#2410).
    pub(crate) block_saves:
        std::collections::BTreeMap<u64, (std::path::PathBuf, super::WaitingCommand)>,
    /// How long one of them waits for its project folder to be bound, or
    /// for the project to be read again after a change (a test shortens it).
    pub(crate) read_wait: std::time::Duration,
    /// The state the files were in when the command running again now was
    /// first asked for; `None` while a command runs for the first time. Set
    /// only for the length of that run (#4445).
    pub(crate) rerun_asked_at: Option<crate::app::state::reads::ReadRevision>,
    /// The project that command was asked for, also when another is in view
    /// by now; `None` while a command runs for the first time or reads none.
    /// Set for the same length (#4445).
    pub(crate) rerun_project: Option<crate::app::ProjectId>,
    /// The replies of requests waiting for their reads, by ticket.
    pub(super) waiting: std::collections::HashMap<u64, super::deferred::WaitingReply>,
    /// The sketch moves whose solve is still owed, admitted again at every
    /// update until it lands (ADR-0008 D9).
    pub(super) owed_solves: Vec<super::owed_solve::OwedSolve>,
    /// The answers of edits that landed and wait for their DRC check, by
    /// ticket (#4114).
    pub(super) owed_copper: std::collections::HashMap<u64, super::owed_copper::OwedCopperCheck>,
    /// The notebook read a waiting reference command runs again on: the
    /// project it read and the read, `None` when it failed. Set only for
    /// the length of that run (#3022, `notebook_references`).
    pub(crate) notebook_read: Option<(
        crate::app::ProjectId,
        Option<Arc<crate::panels::annotations::NotebookScan>>,
    )>,
    /// When the request running now (an edit list, #3615, or a single
    /// command, #4218) landed the person's typed drafts: those steps are the
    /// person's, so the request's undo group is looked for only after this
    /// mark (`Signex::mark_person_drafts_landed`). Taken when the request's
    /// group is read.
    pub(crate) drafts_landed: Option<signex_engine::StepMark>,
    /// What the agent's request running now changed so far.
    pub(crate) request_events: super::request_events::RequestEvents,
    /// The person's permission modes, the session allowances and the
    /// requests waiting for the person's answer (#2274).
    pub(crate) permission: super::permission::PermissionState,
}

impl AgentState {
    /// A new Update PCB read-job number, unique across the dialog and runs.
    pub(crate) fn next_update_pcb_job(&mut self) -> u64 {
        self.update_pcb_reads += 1;
        self.update_pcb_reads
    }

    /// The journal queue a drain of `lane` came from.
    pub(crate) fn queue_of(&mut self, lane: Lane) -> &mut JournalQueue {
        match lane {
            Lane::Records => &mut self.journal,
            Lane::Admission => &mut self.admission_journal,
        }
    }

    /// `project`'s folder was renamed to `to`: its journal lines in both
    /// queues, and those waiting for a bind, are of `to` from now on.
    pub(crate) fn journal_folder_moved(&mut self, project: crate::app::ProjectId, to: &Path) {
        self.journal.moved(project, to);
        self.admission_journal.moved(project, to);
        if let Some(waiting) = self.journal_waiting.get_mut(&project) {
            waiting.moved(to);
        }
    }

    pub(crate) fn new() -> Self {
        let ids = boot_id().zip(Token::generate());
        // A test's app lists its open projects and listens too, however it was
        // made: never in the user's folder.
        let (lease, test_dir) = if crate::config_root::is_test_redirect_active() {
            let (lease, root) = test_lease();
            (Some(lease), root)
        } else {
            (None, None)
        };
        let journal = JournalQueue::default();
        let admission_journal = journal.sharing_gate();
        Self {
            ids,
            lease,
            _test_dir: test_dir,
            endpoint: None,
            registered: None,
            serving: false,
            update_pcb_run: None,
            update_pcb_reads: 0,
            origin: super::Origin::Person,
            handed_right: None,
            journals_on: false,
            run_client: None,
            run_project: None,
            reached_handler: false,
            journal,
            admission_journal,
            journal_waiting: std::collections::HashMap::new(),
            journal_binds_running: std::collections::HashSet::new(),
            commit_waits: Box::default(),
            rename_journal_wait: super::journal::flush::CLOSE_WAIT,
            close_journal_wait: super::journal::flush::CLOSE_WAIT,
            quit_journal_wait: super::journal::flush::QUIT_WAIT,
            closing_reads: std::collections::HashMap::new(),
            journal_refused: Vec::new(),
            claimed_rights_seen: std::collections::BTreeMap::new(),
            connections: std::collections::BTreeMap::new(),
            session: uuid::Uuid::now_v7().to_string(),
            lists_projects: false,
            registry_seq: 0,
            project_locks: std::collections::BTreeMap::new(),
            lock_failed: std::collections::BTreeSet::new(),
            lock_warned: std::collections::BTreeSet::new(),
            unresolved: std::collections::BTreeMap::new(),
            touched: Vec::new(),
            registry_retry: false,
            registry_in_flight: false,
            restarts: 0,
            deferred: None,
            readings: std::collections::BTreeMap::new(),
            block_saves: std::collections::BTreeMap::new(),
            read_wait: crate::app::core::ports::effect::SAVE_OVERDUE_AFTER,
            rerun_asked_at: None,
            rerun_project: None,
            waiting: std::collections::HashMap::new(),
            owed_solves: Vec::new(),
            owed_copper: std::collections::HashMap::new(),
            notebook_read: None,
            drafts_landed: None,
            request_events: super::request_events::RequestEvents::default(),
            permission: super::permission::PermissionState::default(),
        }
    }

    /// [`Self::new`] with the person's permission mode per project (#2274)
    /// and the projects they granted `network-read` (#3686), as `prefs.json`
    /// keeps them.
    pub(crate) fn with_person_grants(prefs: Option<&serde_json::Value>) -> Self {
        let mut permission = super::permission::PermissionState::with_project_modes(
            crate::fonts::read_agent_modes_from(prefs),
        );
        permission.network_read = crate::fonts::read_agent_network_read_from(prefs);
        Self {
            permission,
            ..Self::new()
        }
    }

    pub(super) fn token(&self) -> Option<&Token> {
        self.ids.as_ref().map(|(_, token)| token)
    }

    /// The session token as text, for the one place that must keep it out of
    /// a journal.
    pub(super) fn token_text(&self) -> Option<&str> {
        self.token().map(Token::as_str)
    }

    /// What the listener's subscription runs on, `None` while the setting is
    /// off (nothing is then created) or this boot has no ids or lease.
    pub(super) fn listener_config(&self, enabled: bool) -> Option<ListenerConfig> {
        if !enabled {
            return None;
        }
        let (boot_id, token) = self.ids.as_ref()?;
        Some(ListenerConfig {
            boot_id: boot_id.clone(),
            token: token.clone(),
            lease: self.lease.clone()?,
        })
    }

    /// Forget a running listener: the setting went off, or it failed.
    pub(super) fn listener_closed(&mut self) {
        self.endpoint = None;
        self.registered = None;
        self.registry_retry = false;
        self.registry_in_flight = false;
    }

    /// New ids for the next time the setting goes on. A listener that is
    /// being dropped removes the files named by its own boot id, which a new
    /// one must not share, and an old token never works again. The old id
    /// stays in `touched`: a registry write of that listener can still land
    /// after its cleanup, and the quit path removes it.
    pub(super) fn rotate_ids(&mut self) {
        self.ids = boot_id().zip(Token::generate());
    }

    /// Remember that the listener `boot_id` ran, for the quit path. The list
    /// is bounded: past [`MAX_TOUCHED`] the oldest id is dropped.
    pub(super) fn note_touched(&mut self, boot_id: String) {
        if self.touched.contains(&boot_id) {
            return;
        }
        self.touched.push(boot_id);
        if self.touched.len() > MAX_TOUCHED {
            self.touched.remove(0);
        }
    }

    /// The id of the listener the app wants now.
    pub(super) fn boot_id(&self) -> Option<&str> {
        self.ids.as_ref().map(|(id, _)| id.as_str())
    }
}

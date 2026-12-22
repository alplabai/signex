//! What the app keeps for the agent channel (#1924): this boot's id and token,
//! where the runtime directory is, and what the listener has reported. Nothing
//! here opens a file or a socket; that happens in the listener's subscription.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use super::files;
use super::journal::queue::{JournalQueue, Lane};
use super::listener::ListenerConfig;
use super::registry::Owner;
use super::token::{Token, boot_id};

/// How many boot ids the quit path remembers (restarts and toggles each add
/// one); cleaning an id twice is harmless.
pub(super) const MAX_TOUCHED: usize = 32;

/// The client name and the rights it last reported.
pub(super) type SeenGrants = (Option<String>, Vec<String>);

pub(crate) struct AgentState {
    /// `None` when the system gave no randomness: the listener never starts.
    ids: Option<(String, Token)>,
    pub(super) runtime_dir: Result<PathBuf, String>,
    /// The temporary folder a test run's runtime directory is in, removed with
    /// the app (see `files::test_runtime_dir`); `None` outside tests.
    _test_dir: Option<tempfile::TempDir>,
    /// The user's other possible runtime folders to look in for a headless
    /// run's lock; `None` asks `files::alternate_dirs` each time (a test names
    /// its own).
    pub(super) alternates: Option<Vec<PathBuf>>,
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
    /// How long a folder rename waits for its project's journal writes in
    /// flight before it is refused (a test shortens it).
    pub(crate) rename_journal_wait: std::time::Duration,
    /// The lines not written since they were last said: the folder, the
    /// project instance (none for a project not open), the lane and the
    /// Messages line.
    pub(crate) journal_refused: Vec<(PathBuf, Option<crate::app::ProjectId>, Lane, String)>,
    /// What each client process last said it may do on each project, so a
    /// change is recorded once and not at every request.
    pub(super) grants_seen: std::collections::BTreeMap<(Option<u32>, PathBuf), SeenGrants>,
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
    /// Serialises registry writes and removals, which run on worker threads;
    /// holds the number of the last write that ran (`registry::sync_in_order`).
    pub(super) registry_lock: Arc<Mutex<u64>>,
    /// The number of the last write started.
    pub(super) registry_seq: u64,
    /// The number of the first registry write started after the current
    /// listener came up; `None` while no listener is up (#4179).
    listening_from_seq: Option<u64>,
    /// Whether a client can attach now: a write numbered from
    /// `listening_from_seq` on landed, so the entries name the endpoint.
    listening: bool,
    /// The shared lock this window holds on each project it has open, by the
    /// project's path, for as long as it stays open (see `claim_project`).
    pub(super) project_locks: std::collections::BTreeMap<PathBuf, std::fs::File>,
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
    /// When an agent's edit list landed the person's typed drafts, in the
    /// request running now: those steps are the person's, so the request's
    /// undo group is looked for only after this mark (#3615). Taken when
    /// the request's group is read.
    pub(crate) drafts_landed: Option<signex_engine::StepMark>,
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
        let (runtime_dir, test_dir) = if cfg!(test) {
            let (dir, root) = files::test_runtime_dir();
            (Ok(dir), root)
        } else {
            (files::runtime_dir(), None)
        };
        let journal = JournalQueue::default();
        let admission_journal = journal.sharing_gate();
        Self {
            ids,
            runtime_dir,
            _test_dir: test_dir,
            alternates: None,
            endpoint: None,
            registered: None,
            serving: false,
            update_pcb_run: None,
            update_pcb_reads: 0,
            origin: super::Origin::Person,
            journals_on: false,
            run_client: None,
            run_project: None,
            reached_handler: false,
            journal,
            admission_journal,
            journal_waiting: std::collections::HashMap::new(),
            journal_binds_running: std::collections::HashSet::new(),
            rename_journal_wait: super::journal::queue::CLOSE_WAIT,
            journal_refused: Vec::new(),
            grants_seen: std::collections::BTreeMap::new(),
            connections: std::collections::BTreeMap::new(),
            session: uuid::Uuid::now_v7().to_string(),
            lists_projects: false,
            registry_lock: Arc::default(),
            registry_seq: 0,
            listening_from_seq: None,
            listening: false,
            project_locks: std::collections::BTreeMap::new(),
            lock_failed: std::collections::BTreeSet::new(),
            lock_warned: std::collections::BTreeSet::new(),
            unresolved: std::collections::BTreeMap::new(),
            touched: Vec::new(),
            registry_retry: false,
            registry_in_flight: false,
            restarts: 0,
            deferred: None,
            waiting: std::collections::HashMap::new(),
            owed_solves: Vec::new(),
            owed_copper: std::collections::HashMap::new(),
            notebook_read: None,
            drafts_landed: None,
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

    /// Use the runtime directory of a test run (an integration test boots the
    /// real window): it must never list its projects in the user's registry.
    pub(crate) fn use_test_runtime_dir(&mut self) {
        let (dir, root) = files::test_runtime_dir();
        self.runtime_dir = Ok(dir);
        self._test_dir = root;
    }

    /// The other runtime folders to look in for a headless run's lock.
    pub(super) fn alternate_dirs(&self, primary: &std::path::Path) -> Vec<PathBuf> {
        self.alternates
            .clone()
            .unwrap_or_else(|| files::alternate_dirs(primary))
    }

    pub(super) fn token(&self) -> Option<&Token> {
        self.ids.as_ref().map(|(_, token)| token)
    }

    /// The session token as text, for the one place that must keep it out of
    /// a journal.
    pub(super) fn token_text(&self) -> Option<&str> {
        self.token().map(Token::as_str)
    }

    pub(super) fn runtime_dir(&self) -> Result<&PathBuf, &str> {
        self.runtime_dir.as_ref().map_err(String::as_str)
    }

    /// [`Self::runtime_dir`] for tests outside the agent module.
    #[cfg(test)]
    pub(crate) fn runtime_dir_for_tests(&self) -> Result<&PathBuf, &str> {
        self.runtime_dir()
    }

    /// What the listener's subscription runs on, `None` while the setting is
    /// off (nothing is then created) or this boot has no ids or directory.
    pub(super) fn listener_config(&self, enabled: bool) -> Option<ListenerConfig> {
        if !enabled {
            return None;
        }
        let (boot_id, token) = self.ids.as_ref()?;
        Some(ListenerConfig {
            dir: self.runtime_dir.as_ref().ok()?.clone(),
            boot_id: boot_id.clone(),
            token: token.clone(),
            registry_lock: self.registry_lock.clone(),
        })
    }

    /// This run as the registry entries name it. Its endpoint is empty while no
    /// listener is up: the entries then say the app has the project open and
    /// does not listen.
    pub(super) fn owner(&self) -> Option<Owner> {
        Some(Owner {
            pid: std::process::id(),
            boot_id: self.ids.as_ref()?.0.clone(),
            endpoint: self.endpoint.clone().unwrap_or_default(),
        })
    }

    /// Forget a running listener: the setting went off, or it failed.
    pub(super) fn listener_closed(&mut self) {
        self.endpoint = None;
        self.registered = None;
        self.registry_retry = false;
        self.registry_in_flight = false;
        self.listening_from_seq = None;
        self.listening = false;
    }

    /// The listener came up at `endpoint`: a client can attach once a
    /// registry write started from now on lands (#4179).
    pub(super) fn listener_started(&mut self, endpoint: String) {
        self.endpoint = Some(endpoint);
        self.listening_from_seq = Some(self.registry_seq + 1);
        self.listening = false;
    }

    /// The registry write numbered `seq` landed. A write started before the
    /// listener came up names no endpoint, so it does not count.
    pub(super) fn registry_written(&mut self, seq: u64) {
        let names_endpoint = self.listening_from_seq.is_some_and(|first| seq >= first);
        if self.endpoint.is_some() && names_endpoint {
            self.listening = true;
        }
    }

    /// Can an agent client attach now (#4179)? Never in a headless run,
    /// which writes no registry entry.
    pub(crate) fn is_listening(&self) -> bool {
        self.listening
    }

    /// This listener's boot id and the number of the last registry write
    /// started, for a test that answers that write itself.
    #[cfg(test)]
    pub(crate) fn registry_write_for_tests(&self) -> (String, u64) {
        let boot_id = self.boot_id().unwrap_or_default().to_owned();
        (boot_id, self.registry_seq)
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

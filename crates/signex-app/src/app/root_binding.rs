//! The GUI adapter's side of store-root binding (write-ledger.md, B7): a
//! project's folder is bound as a store root when the project loads, as an
//! effect run on the blocking pool, so `update` never opens a folder. The
//! person's open is the trusted grant: admission stamps the bind, the
//! release and the rebind for the window's person alone
//! (`Admission::issue_bind` and its siblings), and records a binding only
//! from the completion `perform` hands back. A bind that lands after its
//! project closed, or after its folder moved, is released at once.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_io::{BindEpoch, BindRefusal, Lost, Reply, SeparatorRule, StoreKey};

use crate::app::core::ports::admission::{
    BindCompletion, BindHolder, BindRecorded, NotAdmitted, OwedRelease,
};
use crate::app::core::ports::effect::{
    EffectResult, InstalledPorts, Issued, MissingPort, PortSet, perform,
};
use crate::app::{Message, ProjectMsg, Signex};
use crate::ignore::IgnoreResult as _;
use crate::io_ports::worker::run_job;

use super::state::ProjectId;

/// The host's path separators, a shell fact (ADR-0006, "Host facts").
pub(super) const HOST_SEPARATORS: SeparatorRule = if cfg!(windows) {
    SeparatorRule::SlashAndBackslash
} else {
    SeparatorRule::Slash
};

/// What a release that did not happen comes to, said after why.
const RETRIED: &str =
    "no project reaches it now, and its release is tried again at the next open or close";

impl Signex {
    /// The configurator's step: install `ports`, which every effect this
    /// shell runs is performed through.
    ///
    /// # Errors
    ///
    /// [`MissingPort`] when `ports` lacks a required port; nothing is
    /// installed, and the configurator refuses to start.
    pub fn configure_ports(&mut self, ports: PortSet) -> Result<(), MissingPort> {
        configure_ports(self, ports)
    }

    /// Bind `folder`, the folder of the project `project` that just loaded,
    /// as a store root, off the update thread. Nothing when no configurator
    /// installed ports.
    pub(crate) fn bind_project_root(&mut self, project: ProjectId, folder: &Path) -> Task<Message> {
        bind_project_root(self, project, folder)
    }

    /// The project `project`'s folder moved to `to` in a rename the person
    /// authorised: move its store root, which the root store does only when
    /// the folder at `to` is the one bound before.
    pub(crate) fn rebind_project_root(&mut self, project: ProjectId, to: &Path) -> Task<Message> {
        rebind_project_root(self, project, to)
    }

    /// A project root's bind or rebind finished: record the binding,
    /// release a stale one (nothing is bound in its place), or say why the
    /// folder could not be bound.
    pub(crate) fn handle_root_bound(
        &mut self,
        project: ProjectId,
        result: Result<BindCompletion, String>,
    ) -> Task<Message> {
        handle_root_bound(self, project, result)
    }

    /// `project`'s folder rename ended: its journal lines that waited are
    /// stamped where it is now, or wait on for a bind running.
    pub(crate) fn journal_rename_ended(&mut self, project: ProjectId) -> Task<Message> {
        journal_rename_ended(self, project)
    }

    /// The configurator's step at a run's start, before anything opens:
    /// bind `run_folder` and each of `allow` as store roots, inline, as the
    /// CLI runs its effects (ADR-0006, "How the runner runs").
    ///
    /// # Errors
    ///
    /// The first folder that cannot be bound, in words that name it and, for
    /// a volume without a stable identity, point at a local copy.
    pub fn bind_run_roots(&mut self, run_folder: &Path, allow: &[PathBuf]) -> Result<(), String> {
        bind_run_roots(self, run_folder, allow)
    }

    /// The project `project` closed: release its store root, and stamp the
    /// releases still owed. `None` when there is nothing to release.
    pub(crate) fn release_project_root(&mut self, project: ProjectId) -> Option<Task<Message>> {
        release_project_root(self, project)
    }

    /// The rest of [`Self::release_project_root`] once the bind its commits
    /// waited for answered: admit them, then release the root after them and
    /// after `journal`, the close's lines still to be written.
    pub(crate) fn close_bound_root(
        &mut self,
        project: ProjectId,
        journal: Option<Task<Message>>,
    ) -> Option<Task<Message>> {
        close_bound_root(self, project, journal)
    }

    /// Run a release that was held after its project closed.
    pub(crate) fn run_root_release(&self, owed: OwedRelease) -> Task<Message> {
        run_release(self, owed)
    }

    /// The release of the bind of `root` at `epoch` finished: owed no
    /// longer once the store answered it; otherwise said in Messages and
    /// owed still, so the person's next open or close tries it again.
    pub(crate) fn handle_root_released(
        &mut self,
        root: &StoreKey,
        epoch: BindEpoch,
        result: Result<bool, String>,
    ) -> Task<Message> {
        handle_root_released(self, root, epoch, result)
    }
}

fn configure_ports(app: &mut Signex, ports: PortSet) -> Result<(), MissingPort> {
    let ports = InstalledPorts::install(ports)?;
    // The other half of the rule `configure_headless` enforces, for a host
    // made headless before its ports are installed.
    if app.confines_every_subject_to_project() {
        ports.drop_version_recorder();
    }
    hold_ports(app, Some(Arc::new(ports)));
    Ok(())
}

/// Give the app the ports its effects and its library mounts work through;
/// `None` for an app without any.
pub(super) fn hold_ports(app: &mut Signex, ports: Option<Arc<InstalledPorts>>) {
    if let Some(ports) = &ports {
        app.library.mounts.hold_ports(ports);
    }
    app.effect_ports = ports;
}

fn bind_project_root(app: &mut Signex, project: ProjectId, folder: &Path) -> Task<Message> {
    if app.effect_ports.is_none() {
        return Task::none();
    }
    let Some(root) = folder_key(folder) else {
        crate::diagnostics::log_warning(format!(
            "{} cannot be named as a store root, so it is not bound",
            folder.display()
        ));
        return Task::none();
    };
    let owed = match release_owed_before_binding(app, &root) {
        Ok(owed) => owed,
        Err(owed) => return owed,
    };
    let issued = app.document_state.admission.issue_bind(
        &app.window_subject(),
        root.clone(),
        BindHolder::Project(project),
    );
    if issued.is_ok() {
        // Its journal lines wait for the bind's answer (IO grant series S4).
        app.journal_bind_started(project);
    }
    owed.chain(bind_off_thread(app, project, &root, issued))
}

/// A person's bind of `root` is the next chance to stamp the releases
/// still owed; they run before the bind, so a key is never held twice
/// for long. `Err` (said in Messages) when the release of a bind of
/// `root` itself stays owed: the bind waits. Either way, the releases.
pub(super) fn release_owed_before_binding(
    app: &mut Signex,
    root: &StoreKey,
) -> Result<Task<Message>, Task<Message>> {
    let owed = retry_owed_releases(app).unwrap_or_else(Task::none);
    if app.document_state.admission.is_release_owed(root) {
        crate::diagnostics::log_warning(format!(
            "{root} was not bound: the release of its last bind could not be stamped yet"
        ));
        return Err(owed);
    }
    Ok(owed)
}

/// Stamp and run the releases still owed for closed projects, as the
/// window's person; a release that still cannot be stamped is said in
/// Messages and stays owed. `None` when no release is owed.
fn retry_owed_releases(app: &mut Signex) -> Option<Task<Message>> {
    let subject = app.window_subject();
    let owed = app.document_state.retry_owed_releases(&subject);
    if owed.is_empty() {
        return None;
    }
    Some(Task::batch(
        owed.into_iter().map(|release| run_release(app, release)),
    ))
}

fn rebind_project_root(app: &mut Signex, project: ProjectId, to: &Path) -> Task<Message> {
    if app.effect_ports.is_none() {
        return Task::none();
    }
    let Some(to_key) = folder_key(to) else {
        crate::diagnostics::log_warning(format!(
            "{} cannot be named as a store root, so the renamed project is not bound",
            to.display()
        ));
        return Task::none();
    };
    let owed = match release_owed_before_binding(app, &to_key) {
        Ok(owed) => owed,
        Err(owed) => return owed,
    };
    let issued =
        app.document_state
            .admission
            .issue_rebind(&app.window_subject(), project, to_key.clone());
    if issued.is_ok() {
        // Lines made from here wait for the rebind's answer, not the old
        // root still recorded (IO grant series S4).
        app.journal_bind_started(project);
    }
    owed.chain(bind_off_thread(app, project, &to_key, issued))
}

/// Run `issued`, a bind of `root` for `project`, on the blocking pool;
/// its answer comes back as `ProjectMsg::RootBound`. A refusal to issue
/// it is said in Messages.
fn bind_off_thread(
    app: &Signex,
    project: ProjectId,
    root: &StoreKey,
    issued: Result<Issued, NotAdmitted>,
) -> Task<Message> {
    let issued = match issued {
        Ok(issued) => issued,
        Err(refused) => {
            crate::diagnostics::log_warning(format!("{root} was not bound: {refused}"));
            return Task::none();
        }
    };
    let ports = app.effect_ports.clone();
    Task::perform(run_effect(ports, issued), move |result| {
        let result = result.and_then(|done| match done {
            EffectResult::RootBound(completion) => Ok(completion),
            _ => Err("the root store answered something else".to_string()),
        });
        Message::Project(ProjectMsg::RootBound {
            project_id: project,
            result,
        })
    })
}

fn handle_root_bound(
    app: &mut Signex,
    project: ProjectId,
    result: Result<BindCompletion, String>,
) -> Task<Message> {
    let recorded = record_root_bound(app, project, result);
    let recorded = Task::batch([recorded, app.close_bind_answered(project)]);
    if app.document_state.project_folder_renames.contains(&project) {
        // A bind that lands while the folder moves stamps nothing: the
        // lines wait until the rename ends (`journal_rename_ended`).
        app.agent.journal_binds_running.remove(&project);
        return recorded;
    }
    let is_bound = is_bound_where_it_is(app, project);
    let journal = app.journal_bind_finished(project, is_bound);
    // The saves and the reads of queries that waited for a bind run now;
    // refused when it was not.
    Task::batch([
        recorded,
        journal,
        app.saves_after_bind(),
        app.reads_after_wait(),
    ])
}

/// Is the root recorded for `project` the key of the folder it is in now?
/// A rebind whose answer was lost leaves the old folder's root recorded,
/// and that never stamps the project's lines.
fn is_bound_where_it_is(app: &Signex, project: ProjectId) -> bool {
    let current = project_folder(app, project).as_deref().and_then(folder_key);
    let root_now = app.document_state.admission.project_root(project);
    root_now.is_some() && root_now == current.as_ref()
}

/// `project`'s folder rename ended, moved or not, and no bind of it runs
/// now (a rebind not issued, a failed move): the lines that waited are
/// stamped under the root it has where it is, else not written, and said.
/// While a bind runs they wait for its answer.
fn journal_rename_ended(app: &mut Signex, project: ProjectId) -> Task<Message> {
    if app.agent.journal_binds_running.contains(&project) {
        return Task::none();
    }
    let is_bound = is_bound_where_it_is(app, project);
    let journal = app.journal_bind_finished(project, is_bound);
    Task::batch([journal, app.saves_after_bind(), app.reads_after_wait()])
}

fn record_root_bound(
    app: &mut Signex,
    project: ProjectId,
    result: Result<BindCompletion, String>,
) -> Task<Message> {
    let completion = match result {
        Ok(completion) => completion,
        Err(why) => {
            // Known limit: a bind the store made whose answer was lost is
            // held with no epoch to release it by (ADR-0008 D4, S1 note).
            crate::diagnostics::log_warning(format!("a project folder was not bound: {why}"));
            return Task::none();
        }
    };
    let current = project_folder(app, project);
    // A closed project whose commits wait for this bind still takes it: its
    // release follows them.
    let current_key = match current.as_deref() {
        Some(folder) => folder_key(folder),
        None => app.agent.commit_waits.closing_folder(project).cloned(),
    };
    let recorded = app.document_state.record_project_bind(
        &app.window_subject(),
        project,
        &completion,
        current_key.as_ref(),
    );
    let root = completion.root();
    match recorded {
        BindRecorded::Bound => Task::none(),
        BindRecorded::NotBound => {
            let line = completion.refusal().map_or_else(
                || format!("{root} was not bound: the root store answered something else"),
                |refusal| refused_message(root, refusal),
            );
            crate::diagnostics::log_warning(line);
            unbind_where_the_project_is_not(app, project, current, current_key)
        }
        BindRecorded::NotThisProjects(release) => {
            crate::diagnostics::log_warning(format!(
                "a bind of {root} answered for another holder was not recorded"
            ));
            release.map_or_else(Task::none, |release| run_release(app, *release))
        }
        BindRecorded::Stale(release) => {
            crate::diagnostics::log_info(format!(
                "{root} was bound after its project closed or moved; the bind is released"
            ));
            let released = run_release(app, *release);
            // The project is still open in another folder: a late result
            // binds nothing there (Hakan, 2026-12-20); a reopen binds it.
            if let Some(folder) = current
                && current_key.as_ref() != Some(root)
            {
                say_unbound_until_reopened(&folder);
            }
            released
        }
    }
}

/// After a refused bind or rebind: when the root recorded for `project`
/// is not the folder it is in now (a rebind after an authorised rename
/// was refused), release the recorded bind. Nothing is bound in its place:
/// a refusal creates no authority (Hakan, 2026-12-20), so the project
/// stays unbound until the person closes it and opens it again.
fn unbind_where_the_project_is_not(
    app: &mut Signex,
    project: ProjectId,
    current: Option<PathBuf>,
    current_key: Option<StoreKey>,
) -> Task<Message> {
    let recorded = app.document_state.admission.project_root(project).cloned();
    let (Some(recorded), Some(folder)) = (recorded, current) else {
        return Task::none();
    };
    if current_key.as_ref() == Some(&recorded) {
        return Task::none();
    }
    crate::diagnostics::log_info(format!(
        "{recorded} could not be moved with its project; its bind is released"
    ));
    say_unbound_until_reopened(&folder);
    release_project_root(app, project).unwrap_or_else(Task::none)
}

/// Messages: the project in `folder` has no bound root now, and gets one
/// only when the person closes it and opens it again (opening an open
/// project only shows it).
fn say_unbound_until_reopened(folder: &Path) {
    crate::diagnostics::log_warning(format!(
        "the project in {} has no bound store root; it stays unbound until it is closed and opened again",
        folder.display()
    ));
}

/// The folder of the open project `project`.
fn project_folder(app: &Signex, project: ProjectId) -> Option<PathBuf> {
    app.document_state
        .projects
        .iter()
        .find(|loaded| loaded.id == project)
        .map(|loaded| loaded.path.parent().unwrap_or(&loaded.path).to_path_buf())
}

fn bind_run_roots(app: &mut Signex, run_folder: &Path, allow: &[PathBuf]) -> Result<(), String> {
    let key_of = |dir: &Path| {
        folder_key(dir).ok_or_else(|| format!("{} cannot be named as a store root", dir.display()))
    };
    let run = bind_inline(app, key_of(run_folder)?)?;
    let allowed = allow
        .iter()
        .map(|dir| key_of(dir).and_then(|key| bind_inline(app, key)))
        .collect::<Result<Vec<_>, _>>()?;
    app.document_state
        .record_run_binds(&run, &allowed)
        .map_err(|refused| {
            refused.refusal().map_or_else(
                || format!("{} was not bound", refused.root()),
                |refusal| refused_message(refused.root(), refusal),
            )
        })
}

/// Bind `root` and wait for the answer the port gives before it
/// returns: only where no update thread runs (a run's start).
fn bind_inline(app: &Signex, root: StoreKey) -> Result<BindCompletion, String> {
    let ports = app
        .effect_ports
        .clone()
        .ok_or_else(|| "no ports are installed".to_string())?;
    let issued = app
        .document_state
        .admission
        .issue_bind(&app.window_subject(), root.clone(), BindHolder::Run)
        .map_err(|refused| format!("{root} was not bound: {refused}"))?;
    let (answer, answered) = std::sync::mpsc::channel();
    perform(
        &ports,
        issued,
        Reply::new(move |done: Result<EffectResult, Lost>| {
            answer.send(done).ignore("the run's start stopped waiting");
        }),
    );
    // Known limit: when the answer is lost or late, a bind the store
    // made stays held with no epoch to release it by (ADR-0008 D4, S1
    // note); the run is refused either way.
    match answered.try_recv() {
        Ok(Ok(EffectResult::RootBound(completion))) => Ok(completion),
        Ok(Ok(_)) => Err(format!(
            "{root} was not bound: the root store answered something else"
        )),
        Ok(Err(Lost)) => Err(format!(
            "{root} was not bound: the root store lost the bind"
        )),
        Err(_) => Err(format!(
            "{root} was not bound: the root store did not answer before it returned"
        )),
    }
}

fn release_project_root(app: &mut Signex, project: ProjectId) -> Option<Task<Message>> {
    app.effect_ports.as_ref()?;
    // Asked before the flush, which forgets the bind running.
    let awaited = app.bind_awaited_at_close(project);
    // The project's journal lines are taken while its bind is still the
    // project's, and written before its release runs: the release is the
    // step that cannot be undone, so it comes last (Hakan, 2026-12-21).
    // The commits that want a summary read the journal once more, after
    // the flush and before the release (S5a).
    let closing = app.closing_summary_read(project);
    let journal = app.journal_close_flush(project, closing);
    // An Export Job run still going writes under a stamp minted here, and
    // holds the release until it ends (`output_job/pipeline/closing.rs`).
    app.admit_closing_runs(project);
    match awaited {
        Some(folder) => Some(app.hold_close_for_bind(project, folder, journal)),
        None => close_bound_root(app, project, journal),
    }
}

fn close_bound_root(
    app: &mut Signex,
    project: ProjectId,
    journal: Option<Task<Message>>,
) -> Option<Task<Message>> {
    // The commits still queued run under a stamp minted here, and hold the
    // release as the runs do.
    app.admit_closing_commits(project);
    let owed = retry_owed_releases(app);
    let closed = app
        .document_state
        .close_project_root(&app.window_subject(), project);
    let closed = match (journal, closed) {
        (journal, Some(release)) if app.is_root_in_use(project) => {
            Some(app.hold_release(project, release, journal))
        }
        (Some(journal), Some(release)) => Some(journal.chain(run_release(app, release))),
        (journal, release) => journal.or(release.map(|release| run_release(app, release))),
    };
    if owed.is_none() && closed.is_none() {
        return None;
    }
    Some(Task::batch(owed.into_iter().chain(closed)))
}

/// Run `owed`'s release on the blocking pool; its answer comes back as
/// `ProjectMsg::RootReleased`. A release that could not be stamped is
/// said in Messages and stays owed.
pub(super) fn run_release(app: &Signex, owed: OwedRelease) -> Task<Message> {
    let OwedRelease {
        root,
        epoch,
        release,
    } = owed;
    let issued = match release {
        Ok(issued) => issued,
        Err(refused) => {
            crate::diagnostics::log_warning(format!(
                "{root} was not released: {refused}; {RETRIED}"
            ));
            return Task::none();
        }
    };
    let ports = app.effect_ports.clone();
    Task::perform(run_effect(ports, issued), move |result| {
        let result = result.and_then(|done| match done {
            EffectResult::RootReleased(was_held) => Ok(was_held),
            _ => Err("the root store answered something else".to_string()),
        });
        Message::Project(ProjectMsg::RootReleased {
            root,
            epoch,
            result,
        })
    })
}

fn handle_root_released(
    app: &mut Signex,
    root: &StoreKey,
    epoch: BindEpoch,
    result: Result<bool, String>,
) -> Task<Message> {
    match result {
        Ok(was_held) => {
            app.document_state.root_release_completed(root, epoch);
            if !was_held {
                crate::diagnostics::log_info(format!("{root} was no longer held"));
            }
        }
        Err(why) => {
            app.document_state.root_release_failed(root, epoch);
            crate::diagnostics::log_warning(format!("{root} was not released: {why}; {RETRIED}"));
        }
    }
    Task::none()
}

/// The Messages line for a folder the root store refused. A volume without a
/// stable identity points the person at a local copy.
pub(crate) fn refused_message(root: &StoreKey, refusal: &BindRefusal) -> String {
    match refusal {
        BindRefusal::NoStableIdentity => format!(
            "{root} cannot be bound as a store root: {refusal}. Copy the project to a local \
             drive and open the copy before you edit it."
        ),
        _ => format!("{root} cannot be bound as a store root: {refusal}"),
    }
}

/// Perform `issued` on the blocking pool and wait for its one completion.
/// The reply travels into the job, so a port that drops it posts `Lost`.
pub(crate) async fn run_effect(
    ports: Option<Arc<InstalledPorts>>,
    issued: Issued,
) -> Result<EffectResult, String> {
    let Some(ports) = ports else {
        return Err("no ports are installed".into());
    };
    run_job(move || perform_here(&ports, issued).map_err(|lost| lost.to_string())).await?
}

/// Why an effect performed here came back without its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NoEffectAnswer {
    /// The port dropped its reply unsent: whether its work happened is not
    /// known.
    Lost,
    /// The reply went away without an answer or a drop.
    NeverArrived,
}

impl std::fmt::Display for NoEffectAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Lost => "the port lost its work",
            Self::NeverArrived => "the port's answer never arrived",
        })
    }
}

/// Perform `issued` on this thread and wait, unbounded, for its one
/// completion: the effect runner's worker half, which keeps what the effect
/// holds (a save's in-flight token and order slot) until the port answers.
/// The deadline is a separate timer's (write-ledger.md, Stage C).
pub(crate) fn perform_here(
    ports: &InstalledPorts,
    issued: Issued,
) -> Result<EffectResult, NoEffectAnswer> {
    let (answer, answered) = std::sync::mpsc::channel();
    let reply = Reply::new(move |done: Result<EffectResult, Lost>| {
        answer.send(done).ignore("the waiting worker was dropped");
    });
    perform(ports, issued, reply);
    match answered.recv() {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(Lost)) => Err(NoEffectAnswer::Lost),
        Err(_) => Err(NoEffectAnswer::NeverArrived),
    }
}

/// The store key of the absolute folder `dir`: its root (a drive or `/`) and
/// each name below it. `None` for a relative path or one with `..`.
pub(crate) fn folder_key(dir: &Path) -> Option<StoreKey> {
    let mut root = Vec::new();
    let mut names = Vec::new();
    for part in dir.components() {
        match part {
            Component::Prefix(prefix) => root.extend(prefix.as_os_str().as_encoded_bytes()),
            Component::RootDir => root.extend(std::path::MAIN_SEPARATOR_STR.as_bytes()),
            Component::Normal(name) => names.push(name),
            Component::CurDir | Component::ParentDir => return None,
        }
    }
    let base = StoreKey::root(root).ok()?;
    names.into_iter().try_fold(base, |key, name| {
        key.join_host_name(name.as_encoded_bytes(), HOST_SEPARATORS)
            .ok()
    })
}

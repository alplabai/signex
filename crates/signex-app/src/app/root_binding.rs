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
const HOST_SEPARATORS: SeparatorRule = if cfg!(windows) {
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
        self.effect_ports = Some(Arc::new(InstalledPorts::install(ports)?));
        Ok(())
    }

    /// Bind `folder`, the folder of the project `project` that just loaded,
    /// as a store root, off the update thread. Nothing when no configurator
    /// installed ports.
    pub(crate) fn bind_project_root(&mut self, project: ProjectId, folder: &Path) -> Task<Message> {
        if self.effect_ports.is_none() {
            return Task::none();
        }
        let Some(root) = folder_key(folder) else {
            crate::diagnostics::log_warning(format!(
                "{} cannot be named as a store root, so it is not bound",
                folder.display()
            ));
            return Task::none();
        };
        let owed = match self.release_owed_before_binding(&root) {
            Ok(owed) => owed,
            Err(owed) => return owed,
        };
        let issued = self.document_state.admission.issue_bind(
            &self.window_subject(),
            root.clone(),
            BindHolder::Project(project),
        );
        owed.chain(self.bind_off_thread(project, &root, issued))
    }

    /// A person's bind of `root` is the next chance to stamp the releases
    /// still owed; they run before the bind, so a key is never held twice
    /// for long. `Err` (said in Messages) when the release of a bind of
    /// `root` itself stays owed: the bind waits. Either way, the releases.
    fn release_owed_before_binding(
        &mut self,
        root: &StoreKey,
    ) -> Result<Task<Message>, Task<Message>> {
        let owed = self.retry_owed_releases().unwrap_or_else(Task::none);
        if self.document_state.admission.is_release_owed(root) {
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
    fn retry_owed_releases(&mut self) -> Option<Task<Message>> {
        let subject = self.window_subject();
        let owed = self.document_state.admission.retry_owed_releases(&subject);
        if owed.is_empty() {
            return None;
        }
        Some(Task::batch(
            owed.into_iter().map(|release| self.release(release)),
        ))
    }

    /// The project `project`'s folder moved to `to` in a rename the person
    /// authorised: move its store root, which the root store does only when
    /// the folder at `to` is the one bound before.
    pub(crate) fn rebind_project_root(&mut self, project: ProjectId, to: &Path) -> Task<Message> {
        if self.effect_ports.is_none() {
            return Task::none();
        }
        let Some(to_key) = folder_key(to) else {
            crate::diagnostics::log_warning(format!(
                "{} cannot be named as a store root, so the renamed project is not bound",
                to.display()
            ));
            return Task::none();
        };
        let owed = match self.release_owed_before_binding(&to_key) {
            Ok(owed) => owed,
            Err(owed) => return owed,
        };
        let issued = self.document_state.admission.issue_rebind(
            &self.window_subject(),
            project,
            to_key.clone(),
        );
        owed.chain(self.bind_off_thread(project, &to_key, issued))
    }

    /// Run `issued`, a bind of `root` for `project`, on the blocking pool;
    /// its answer comes back as `ProjectMsg::RootBound`. A refusal to issue
    /// it is said in Messages.
    fn bind_off_thread(
        &self,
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
        let ports = self.effect_ports.clone();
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

    /// A project root's bind or rebind finished: record the binding,
    /// release a stale one (and bind the project's folder again when it
    /// moved meanwhile), or say why the folder could not be bound.
    pub(crate) fn handle_root_bound(
        &mut self,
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
        let current = self.project_folder(project);
        let current_key = current.as_deref().and_then(folder_key);
        let recorded = self.document_state.admission.record_project_bind(
            &self.window_subject(),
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
                self.bind_where_the_project_is(project, current, current_key)
            }
            BindRecorded::NotThisProjects(release) => {
                crate::diagnostics::log_warning(format!(
                    "a bind of {root} answered for another holder was not recorded"
                ));
                release.map_or_else(Task::none, |release| self.release(*release))
            }
            BindRecorded::Stale(release) => {
                crate::diagnostics::log_info(format!(
                    "{root} was bound after its project closed or moved; the bind is released"
                ));
                let released = self.release(*release);
                // The project is still open in another folder: bind that one.
                match current {
                    Some(folder) if current_key.as_ref() != Some(root) => {
                        Task::batch([released, self.bind_project_root(project, &folder)])
                    }
                    _ => released,
                }
            }
        }
    }

    /// After a refused bind or rebind: when the root recorded for `project`
    /// is not the folder it is in now (a rebind after an authorised rename
    /// was refused), release the recorded bind and bind the current folder.
    /// Nothing when no root is recorded, so a refused first bind is not
    /// tried again.
    fn bind_where_the_project_is(
        &mut self,
        project: ProjectId,
        current: Option<PathBuf>,
        current_key: Option<StoreKey>,
    ) -> Task<Message> {
        let recorded = self.document_state.admission.project_root(project).cloned();
        let (Some(recorded), Some(folder)) = (recorded, current) else {
            return Task::none();
        };
        if current_key.as_ref() == Some(&recorded) {
            return Task::none();
        }
        crate::diagnostics::log_info(format!(
            "{recorded} could not be moved with its project; {} is bound instead",
            folder.display()
        ));
        let released = self
            .release_project_root(project)
            .unwrap_or_else(Task::none);
        Task::batch([released, self.bind_project_root(project, &folder)])
    }

    /// The folder of the open project `project`.
    fn project_folder(&self, project: ProjectId) -> Option<PathBuf> {
        self.document_state
            .projects
            .iter()
            .find(|loaded| loaded.id == project)
            .map(|loaded| loaded.path.parent().unwrap_or(&loaded.path).to_path_buf())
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
        let key_of = |dir: &Path| {
            folder_key(dir)
                .ok_or_else(|| format!("{} cannot be named as a store root", dir.display()))
        };
        let run = self.bind_inline(key_of(run_folder)?)?;
        let allowed = allow
            .iter()
            .map(|dir| key_of(dir).and_then(|key| self.bind_inline(key)))
            .collect::<Result<Vec<_>, _>>()?;
        self.document_state
            .admission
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
    fn bind_inline(&self, root: StoreKey) -> Result<BindCompletion, String> {
        let ports = self
            .effect_ports
            .clone()
            .ok_or_else(|| "no ports are installed".to_string())?;
        let issued = self
            .document_state
            .admission
            .issue_bind(&self.window_subject(), root.clone(), BindHolder::Run)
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

    /// The project `project` closed: release its store root, and stamp the
    /// releases still owed. `None` when there is nothing to release.
    pub(crate) fn release_project_root(&mut self, project: ProjectId) -> Option<Task<Message>> {
        self.effect_ports.as_ref()?;
        let owed = self.retry_owed_releases();
        let closed = self
            .document_state
            .admission
            .close_project_root(&self.window_subject(), project)
            .map(|release| self.release(release));
        if owed.is_none() && closed.is_none() {
            return None;
        }
        Some(Task::batch(owed.into_iter().chain(closed)))
    }

    /// Run `owed`'s release on the blocking pool; its answer comes back as
    /// `ProjectMsg::RootReleased`. A release that could not be stamped is
    /// said in Messages and stays owed.
    fn release(&self, owed: OwedRelease) -> Task<Message> {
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
        let ports = self.effect_ports.clone();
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

    /// The release of the bind of `root` at `epoch` finished: owed no
    /// longer once the store answered it; otherwise said in Messages and
    /// owed still, so the person's next open or close tries it again.
    pub(crate) fn handle_root_released(
        &mut self,
        root: &StoreKey,
        epoch: BindEpoch,
        result: Result<bool, String>,
    ) -> Task<Message> {
        let admission = &mut self.document_state.admission;
        match result {
            Ok(was_held) => {
                admission.release_completed(root, epoch);
                if !was_held {
                    crate::diagnostics::log_info(format!("{root} was no longer held"));
                }
            }
            Err(why) => {
                admission.release_failed(root, epoch);
                crate::diagnostics::log_warning(format!(
                    "{root} was not released: {why}; {RETRIED}"
                ));
            }
        }
        Task::none()
    }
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
    let (answer, answered) = iced::futures::channel::oneshot::channel();
    let reply = Reply::new(move |done: Result<EffectResult, Lost>| {
        answer.send(done).ignore("the waiting future was dropped");
    });
    run_job(move || perform(&ports, issued, reply)).await?;
    match answered.await {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(Lost)) => Err("the port lost its work".into()),
        Err(_) => Err("the port's answer never arrived".into()),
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

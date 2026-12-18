//! The GUI adapter's side of store-root binding (write-ledger.md, B7): a
//! project's folder is bound as a store root when the project loads, as an
//! effect run on the blocking pool, so `update` never opens a folder. The
//! person's open is the trusted grant: admission stamps the bind for the
//! window's person and that one root (`Admission::admit_bind`). The binding
//! is recorded in the core with its epoch when the bind completes, and
//! released when the project closes; a bind that lands after its project
//! closed is released at once.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_io::{BindEpoch, BindOutcome, BindRefusal, Lost, Reply, SeparatorRule, StoreKey};

use crate::app::core::ports::admission::Recorded;
use crate::app::core::ports::effect::{
    Effect, EffectResult, InstalledPorts, Issued, MissingPort, PortSet, perform,
};
use crate::app::{Message, ProjectMsg, Signex};
use crate::configure::Admitted;
use crate::ignore::IgnoreResult as _;
use crate::io_ports::worker::run_job;

use super::state::ProjectId;

/// The host's path separators, a shell fact (ADR-0006, "Host facts").
const HOST_SEPARATORS: SeparatorRule = if cfg!(windows) {
    SeparatorRule::SlashAndBackslash
} else {
    SeparatorRule::Slash
};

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
        let Some(root) = folder_key(folder) else {
            crate::diagnostics::log_warning(format!(
                "{} cannot be named as a store root, so it is not bound",
                folder.display()
            ));
            return Task::none();
        };
        self.bind_off_thread(project, Effect::BindRoot(root.clone()), root)
    }

    /// The project `project`'s folder moved from `from` to `to` in a rename
    /// the person authorised: move its store root, which the root store does
    /// only when the folder at `to` is the one bound at `from`.
    pub(crate) fn rebind_project_root(&mut self, project: ProjectId, to: &Path) -> Task<Message> {
        let Some(from) = self
            .document_state
            .admission
            .roots_mut()
            .project_root(project)
            .cloned()
        else {
            return Task::none();
        };
        let Some(to) = folder_key(to) else {
            return Task::none();
        };
        let effect = Effect::RebindRoot {
            from,
            to: to.clone(),
        };
        self.bind_off_thread(project, effect, to)
    }

    /// Run `effect`, a bind of `root` for `project`, on the blocking pool;
    /// its answer comes back as `ProjectMsg::RootBound`.
    fn bind_off_thread(&self, project: ProjectId, effect: Effect, root: StoreKey) -> Task<Message> {
        let Some(issued) = self.issue_root_effect(effect, &root) else {
            return Task::none();
        };
        let ports = self.effect_ports.clone();
        Task::perform(run_effect(ports, issued), move |result| {
            let outcome = result.and_then(|done| match done {
                EffectResult::RootBound(outcome) => Ok(outcome),
                _ => Err("the root store answered something else".to_string()),
            });
            Message::Project(ProjectMsg::RootBound {
                project_id: project,
                root,
                outcome,
            })
        })
    }

    /// A project root's bind finished: record the binding, release a stale
    /// one, or say why the folder could not be bound.
    pub(crate) fn handle_root_bound(
        &mut self,
        project: ProjectId,
        root: StoreKey,
        outcome: Result<BindOutcome, String>,
    ) -> Task<Message> {
        match outcome {
            Ok(BindOutcome::Bound { epoch }) => {
                let is_open = self.document_state.projects.iter().any(|p| p.id == project);
                let recorded = self.document_state.admission.roots_mut().project_bound(
                    project,
                    root.clone(),
                    epoch,
                    is_open,
                );
                match recorded {
                    Recorded::Bound => Task::none(),
                    Recorded::Stale => self.release_root(root),
                }
            }
            Ok(BindOutcome::Refused(refusal)) => {
                crate::diagnostics::log_warning(refused_message(&root, &refusal));
                Task::none()
            }
            // `BindOutcome` is non-exhaustive: an outcome this build does not
            // know binds nothing.
            Ok(other) => {
                crate::diagnostics::log_warning(format!(
                    "{root} was not bound: the root store answered {other:?}"
                ));
                Task::none()
            }
            Err(why) => {
                crate::diagnostics::log_warning(format!("{root} was not bound: {why}"));
                Task::none()
            }
        }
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
        let run_key = key_of(run_folder)?;
        let allow_keys = allow
            .iter()
            .map(|dir| key_of(dir))
            .collect::<Result<Vec<_>, _>>()?;
        let mut newest = self.bind_inline(&run_key)?;
        for key in &allow_keys {
            newest = newest.max(self.bind_inline(key)?);
        }
        self.document_state
            .admission
            .roots_mut()
            .run_bound(run_key, allow_keys, newest);
        Ok(())
    }

    /// Bind `root` and wait for the answer the port gives before it
    /// returns: only where no update thread runs (a run's start).
    fn bind_inline(&self, root: &StoreKey) -> Result<BindEpoch, String> {
        let ports = self
            .effect_ports
            .clone()
            .ok_or_else(|| "no ports are installed".to_string())?;
        let issued = self
            .issue_root_effect(Effect::BindRoot(root.clone()), root)
            .ok_or_else(|| format!("{root} was not admitted for binding"))?;
        let (answer, answered) = std::sync::mpsc::channel();
        perform(
            &ports,
            issued,
            Reply::new(move |done: Result<EffectResult, Lost>| {
                answer.send(done).ignore("the run's start stopped waiting");
            }),
        );
        match answered.try_recv() {
            Ok(Ok(EffectResult::RootBound(BindOutcome::Bound { epoch }))) => Ok(epoch),
            Ok(Ok(EffectResult::RootBound(BindOutcome::Refused(refusal)))) => {
                Err(refused_message(root, &refusal))
            }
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

    /// The project `project` closed: release its store root.
    pub(crate) fn release_project_root(&mut self, project: ProjectId) -> Option<Task<Message>> {
        let root = self
            .document_state
            .admission
            .roots_mut()
            .project_closed(project)?;
        Some(self.release_root(root))
    }

    fn release_root(&mut self, root: StoreKey) -> Task<Message> {
        let Some(issued) = self.issue_root_effect(Effect::ReleaseRoot(root.clone()), &root) else {
            return Task::none();
        };
        let ports = self.effect_ports.clone();
        Task::future(async move {
            match run_effect(ports, issued).await {
                Ok(EffectResult::RootReleased(true)) => {}
                Ok(EffectResult::RootReleased(false)) => {
                    crate::diagnostics::log_info(format!("{root} was no longer held"));
                }
                Ok(_) => crate::diagnostics::log_warning(format!(
                    "{root} was not released: the root store answered something else"
                )),
                Err(why) => {
                    crate::diagnostics::log_warning(format!("{root} was not released: {why}"));
                }
            }
        })
        .discard()
    }

    /// `effect` on `root` admitted for the window's person, or `None` when
    /// no ports are installed or admission refused it (said in Messages).
    fn issue_root_effect(&self, effect: Effect, root: &StoreKey) -> Option<Issued> {
        self.effect_ports.as_ref()?;
        let admitted: Admitted = match self
            .document_state
            .admission
            .admit_bind(&self.window_subject(), root.clone())
        {
            Ok(admitted) => admitted,
            Err(refused) => {
                crate::diagnostics::log_warning(format!("{root} was not bound: {refused}"));
                return None;
            }
        };
        match effect.issue(&admitted) {
            Ok(issued) => Some(issued),
            Err(rule) => {
                crate::diagnostics::log_warning(format!("{root} was not bound: {}", rule.name()));
                None
            }
        }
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
async fn run_effect(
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

//! The `ProjectLease` port on one machine: kernel locks and small files in the
//! user's private runtime folder, which every window and `signex-cli` run of
//! the user shares. Layout and rules: `docs/AGENT_SOCKET.md`, "Files",
//! "Registry" and "Client". It answers before it returns.

mod channel;
mod files;
mod lookup;
mod registry;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use signex_io::{
    ChannelAccess, ChannelToken, LeaseFence, OpenProjects, ProjectClaim, ProjectHold,
    ProjectHolder, ProjectLease, Reply, RunningApp, StoreKey,
};

use crate::scoped_fs::path_of;
use registry::{ClaimFailure, Owner};

/// The fence of every hold here: the kernel drops a lock with the process
/// that has it, so no hold outlives its holder and there is no older one to
/// tell apart (ADR-0008 D11, "with a constant fence").
const LOCK_FENCE: LeaseFence = LeaseFence(0);

/// The leases of one user on this machine.
#[derive(Debug)]
pub struct NativeProjectLease {
    dir: PathBuf,
    /// The user's other possible runtime folders, where a lock counts too;
    /// `None` asks `files::alternate_dirs` each time.
    alternates: Option<Vec<PathBuf>>,
    /// Serialises the listings and removals, which run on worker threads;
    /// holds the number of the last listing written.
    listed: Mutex<u64>,
}

impl NativeProjectLease {
    /// The leases in the user's own runtime folder.
    ///
    /// # Errors
    ///
    /// The user has no such folder.
    pub fn of_user() -> Result<Self, String> {
        Ok(Self {
            dir: files::runtime_dir()?,
            alternates: None,
            listed: Mutex::default(),
        })
    }

    /// The leases in `dir`, looking for other holders in `alternates` as
    /// well: nothing outside those folders is looked at (a test's own).
    #[must_use]
    pub fn in_folder(dir: PathBuf, alternates: Vec<PathBuf>) -> Self {
        Self {
            dir,
            alternates: Some(alternates),
            listed: Mutex::default(),
        }
    }

    fn alternates(&self) -> Vec<PathBuf> {
        self.alternates
            .clone()
            .unwrap_or_else(|| files::alternate_dirs(&self.dir))
    }

    fn claimed(&self, project: &Path) -> ProjectClaim {
        let Ok(canonical) = std::fs::canonicalize(project) else {
            return ProjectClaim::Unresolved;
        };
        // The lock here first, then a look at the user's other runtime folders
        // for a headless run holding the project (another environment): a run
        // that locks its own folder meanwhile is then seen by one of the two.
        let claimed = registry::claim_checked(
            &self.dir,
            &canonical,
            &self.alternates(),
            || registry::claim_shared(&self.dir, &canonical),
            || {},
        );
        match claimed {
            Ok(lock) => ProjectClaim::Held(Box::new(WindowHold { _lock: lock })),
            Err(ClaimFailure::Run(pid, entry)) => ProjectClaim::HeldByRun {
                pid: (pid != 0).then_some(pid),
                listing: entry.display().to_string(),
            },
            Err(ClaimFailure::Other(why)) => ProjectClaim::Failed(why),
        }
    }

    fn write_listing(&self, open: OpenProjects) -> Result<(), String> {
        let projects = open
            .projects
            .iter()
            .map(path_or_why)
            .collect::<Result<Vec<_>, _>>()?;
        let owner = Owner {
            pid: std::process::id(),
            boot_id: open.boot_id,
            endpoint: open.endpoint.unwrap_or_default(),
            protocol: Some(open.protocol),
        };
        registry::sync_in_order(&self.dir, &owner, &projects, open.seq, &self.listed)
    }

    /// The folder `app` keeps its token in: this one, or the other one of the
    /// user its project was found in.
    fn folder_of(&self, app: &RunningApp) -> PathBuf {
        let has_token = |dir: &Path| channel::token_path(dir, &app.boot_id).exists();
        if has_token(&self.dir) {
            return self.dir.clone();
        }
        self.alternates()
            .into_iter()
            .find(|other| files::check_dir(other).is_ok() && has_token(other))
            .unwrap_or_else(|| self.dir.clone())
    }

    fn close(&self, boot_id: &str, and_listing: bool) -> Vec<String> {
        // Under the lock, so it does not interleave with a listing. One that
        // runs after it can still land; the quit path closes again.
        let _listing = self.listed.lock().unwrap_or_else(PoisonError::into_inner);
        let mut left = channel::close(&self.dir, boot_id);
        if and_listing {
            let owner = Owner {
                pid: std::process::id(),
                boot_id: boot_id.to_string(),
                endpoint: channel::endpoint_name(&self.dir, boot_id),
                protocol: None,
            };
            left.extend(registry::remove_all(&self.dir, &owner).err());
        }
        left
    }
}

/// The path `project` names, or that it names none.
fn path_or_why(project: &StoreKey) -> Result<PathBuf, String> {
    path_of(project).ok_or_else(|| format!("{project} is not a path on this system"))
}

/// A window's claim: the shared lock, for as long as the project stays open.
#[derive(Debug)]
struct WindowHold {
    _lock: std::fs::File,
}

impl ProjectHold for WindowHold {
    fn fence(&self) -> LeaseFence {
        LOCK_FENCE
    }
}

impl ProjectLease for NativeProjectLease {
    fn look_up(&self, project: StoreKey, reply: Reply<Result<ProjectHolder, String>>) {
        reply.send(
            path_or_why(&project)
                .and_then(|path| lookup::lookup_with(&self.dir, &path, &self.alternates())),
        );
    }

    fn remove_stale(&self, project: StoreKey, reply: Reply<Result<(), String>>) {
        reply.send(path_or_why(&project).and_then(|path| lookup::remove_stale(&self.dir, &path)));
    }

    fn hold(&self, project: StoreKey, reply: Reply<Result<Box<dyn ProjectHold>, String>>) {
        reply.send(
            path_or_why(&project)
                .and_then(|path| lookup::hold_with(&self.dir, &path, &self.alternates()))
                .map(|hold| Box::new(hold) as Box<dyn ProjectHold>),
        );
    }

    fn claim(&self, project: StoreKey, reply: Reply<ProjectClaim>) {
        reply.send(match path_or_why(&project) {
            Ok(path) => self.claimed(&path),
            Err(why) => ProjectClaim::Failed(why),
        });
    }

    fn list(&self, open: OpenProjects, reply: Reply<Result<(), String>>) {
        reply.send(self.write_listing(open));
    }

    fn open_channel(
        &self,
        boot_id: String,
        token: ChannelToken,
        reply: Reply<Result<String, String>>,
    ) {
        reply.send(channel::open(&self.dir, &boot_id, &token));
    }

    fn protect_channel(&self, boot_id: String, reply: Reply<Result<(), String>>) {
        reply.send(channel::protect(&self.dir, &boot_id));
    }

    fn channel_access(&self, app: RunningApp, reply: Reply<Result<ChannelAccess, String>>) {
        reply.send(if channel::is_boot_id(&app.boot_id) {
            channel::access(&self.folder_of(&app), &app.boot_id)
        } else {
            Err("not attaching: the running Signex has no usable id".to_string())
        });
    }

    fn close_channel(&self, boot_id: String, and_listing: bool, reply: Reply<Vec<String>>) {
        reply.send(self.close(&boot_id, and_listing));
    }
}

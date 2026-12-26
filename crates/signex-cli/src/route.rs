//! Where a run works (#1924): through a running Signex that has the project
//! open, or headless, holding the project for the run. Who has it is read and
//! checked by the `ProjectLease` port; this only decides.

use std::path::Path;
use std::sync::Arc;

use signex_app::configure::native::{native_project_lease, project_key};
use signex_io::{ProjectHold, ProjectHolder, ProjectLease, RunningApp, StoreKey, answer_inline};

use crate::cli::Route;

pub enum Placement {
    /// Send the commands to this running app, which `lease` found.
    Attach {
        lease: Arc<dyn ProjectLease>,
        app: RunningApp,
    },
    /// Run here. The hold is the project's registry entry and lock for the
    /// run, released when it drops. A headless run never goes without one.
    Headless(Box<dyn ProjectHold>),
}

/// Decide for `project` (canonical) from the user's own registry.
pub fn place(route: Route, project: &Path) -> Result<Placement, String> {
    place_in(route, native_project_lease(), project)
}

fn place_in(
    route: Route,
    lease: Result<Arc<dyn ProjectLease>, String>,
    project: &Path,
) -> Result<Placement, String> {
    let name = project.display();
    let no_gui = |why: String| format!("--attach: no running Signex has {name} open ({why})");
    // What cannot be read cannot be trusted: a run that cannot tell who holds
    // the project does not go on without holding it.
    let cannot_look = |why: String| {
        if route == Route::Attach {
            no_gui(why)
        } else {
            format!("cannot look for a running Signex or a run that holds {name}: {why}")
        }
    };
    let lease = lease.map_err(cannot_look)?;
    let key = project_key(project).map_err(cannot_look)?;
    let found = look_up(&*lease, &key).map_err(cannot_look)?;
    match found {
        ProjectHolder::App(app) if route == Route::Headless => Err(format!(
            "--headless: {name} is open in a running Signex (process {}); refusing to edit a \
             file that is open in a window. Leave out --headless to work through it",
            app.pid
        )),
        ProjectHolder::App(app) => Ok(Placement::Attach { lease, app }),
        ProjectHolder::NotListening { pid } => Err(not_listening(&name, pid)),
        ProjectHolder::HeadlessRun { pid } if route == Route::Attach => {
            Err(no_gui(format!("a headless run, process {pid}, holds it")))
        }
        ProjectHolder::HeadlessRun { pid } => Err(format!(
            "the project is held by another signex-cli run (pid {pid}): {name}"
        )),
        ProjectHolder::Free | ProjectHolder::Stale => {
            if found == ProjectHolder::Stale
                && let Err(why) = remove_stale(&*lease, &key)
            {
                eprintln!("[signex-cli] a stale entry for {name} was left in place: {why}");
            }
            if route == Route::Attach {
                return Err(no_gui("no live entry".into()));
            }
            held(route, lease, &key, project)
        }
        // A holder this program does not know: never worked beside.
        _ => Err(cannot_look("the project has an unknown holder".into())),
    }
}

/// Why a lease that never answers is an error: it says nothing of the holder.
const NO_ANSWER: &str = "the lease did not answer";

fn look_up(lease: &dyn ProjectLease, project: &StoreKey) -> Result<ProjectHolder, String> {
    answer_inline(|reply| lease.look_up(project.clone(), reply)).map_err(|_| NO_ANSWER)?
}

fn remove_stale(lease: &dyn ProjectLease, project: &StoreKey) -> Result<(), String> {
    answer_inline(|reply| lease.remove_stale(project.clone(), reply)).map_err(|_| NO_ANSWER)?
}

fn hold(lease: &dyn ProjectLease, project: &StoreKey) -> Result<Box<dyn ProjectHold>, String> {
    answer_inline(|reply| lease.hold(project.clone(), reply)).map_err(|_| NO_ANSWER)?
}

/// A Signex has the project open and does not listen: the run does not edit
/// the same files behind it, for any route.
fn not_listening(project: &impl std::fmt::Display, pid: Option<u32>) -> String {
    match pid {
        Some(pid) => format!(
            "{project} is open in Signex (pid {pid}). To let an agent work on it, turn on \
             Preferences > Allow agent connections."
        ),
        // Someone holds the project and no entry says who (yet).
        None => format!(
            "{project} is open in Signex, or held by a signex-cli run that is just starting. \
             To let an agent work on it, turn on Preferences > Allow agent connections."
        ),
    }
}

/// Take the hold. If that fails under `Auto` because a running Signex
/// registered the project in between, attach to it; otherwise fail.
fn held(
    route: Route,
    lease: Arc<dyn ProjectLease>,
    key: &StoreKey,
    project: &Path,
) -> Result<Placement, String> {
    match hold(&*lease, key) {
        Ok(hold) => Ok(Placement::Headless(hold)),
        Err(why) => match look_up(&*lease, key) {
            Ok(ProjectHolder::App(app)) if route == Route::Auto => {
                Ok(Placement::Attach { lease, app })
            }
            Ok(ProjectHolder::NotListening { pid }) => Err(not_listening(&project.display(), pid)),
            _ => Err(format!("cannot hold {}: {why}", project.display())),
        },
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::net::UnixListener;

    use signex_app::configure::native::native_project_lease_in;
    use signex_io::{OpenProjects, ProjectClaim};

    use super::*;

    /// A running app registered the project between the lookup and the hold:
    /// the hold is refused, and `Auto` attaches instead of going on without
    /// one. A forced `--headless` fails.
    #[test]
    fn a_hold_refused_for_a_running_app_attaches_under_auto_and_fails_otherwise() {
        let root = tempfile::Builder::new()
            .prefix("s")
            .tempdir_in("/tmp")
            .unwrap();
        let dir = root.path().join("signex-agent");
        let project = root.path().join("P.snxprj");
        std::fs::write(&project, "{}").unwrap();
        let key = project_key(&project).unwrap();
        let lease = native_project_lease_in(dir.clone(), Vec::new());
        // The app's window has the project open, and the app lists it.
        let window = answer_inline(|reply| lease.claim(key.clone(), reply)).unwrap();
        assert!(matches!(window, ProjectClaim::Held(_)), "{window:?}");
        let boot = "cccccccccccccccc";
        let socket = dir.join(format!("{boot}.sock"));
        let _listener = UnixListener::bind(&socket).unwrap();
        let open = OpenProjects {
            seq: 1,
            boot_id: boot.into(),
            endpoint: Some(socket.display().to_string()),
            protocol: signex_commands::agent::PROTOCOL.into(),
            projects: vec![key.clone()],
        };
        answer_inline(|reply| lease.list(open, reply))
            .unwrap()
            .unwrap();

        assert!(matches!(
            held(Route::Auto, lease.clone(), &key, &project),
            Ok(Placement::Attach { .. })
        ));
        let why = held(Route::Headless, lease, &key, &project).err().unwrap();
        assert!(why.contains("cannot hold"), "{why}");
    }
}

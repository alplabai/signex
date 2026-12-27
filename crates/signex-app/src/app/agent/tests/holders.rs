//! The other holders of a project, for the tests: headless runs and windows
//! that take it through a lease of their own on a scratch runtime folder, and
//! what they and this app leave in it (`docs/AGENT_SOCKET.md`, "Registry").

use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use signex_io::{
    OpenProjects, ProjectClaim, ProjectHold, ProjectHolder, ProjectLease, answer_inline,
};

use crate::configure::native::{native_project_lease_in, project_key};

/// The format of an entry this app writes.
pub(super) const FORMAT: u32 = 3;

/// A lease of its own on `dir`, as another process has.
pub(super) fn lease_on(dir: &Path, others: &[PathBuf]) -> Arc<dyn ProjectLease> {
    native_project_lease_in(dir.to_path_buf(), others.to_vec())
}

/// Hold `project` in `dir`, as a headless run does.
pub(super) fn hold(dir: &Path, project: &Path) -> Result<Box<dyn ProjectHold>, String> {
    hold_among(dir, project, &[])
}

/// [`hold`], with `others` as the user's other runtime folders.
pub(super) fn hold_among(
    dir: &Path,
    project: &Path,
    others: &[PathBuf],
) -> Result<Box<dyn ProjectHold>, String> {
    let key = project_key(project)?;
    answer_inline(|reply| lease_on(dir, others).hold(key, reply)).expect("answered")
}

/// Who has `project`, as a client asks.
pub(super) fn lookup(dir: &Path, project: &Path) -> ProjectHolder {
    lookup_among(dir, project, &[])
}

/// [`lookup`], with `others` as the user's other runtime folders.
pub(super) fn lookup_among(dir: &Path, project: &Path, others: &[PathBuf]) -> ProjectHolder {
    let key = project_key(project).expect("a key");
    answer_inline(|reply| lease_on(dir, others).look_up(key, reply))
        .expect("answered")
        .expect("a lookup")
}

/// Another window's claim on `project`.
pub(super) fn claim(dir: &Path, project: &Path) -> Box<dyn ProjectHold> {
    let key = project_key(project).expect("a key");
    match answer_inline(|reply| lease_on(dir, &[]).claim(key, reply)) {
        Ok(ProjectClaim::Held(hold)) => hold,
        other => panic!("a window could not claim the project: {other:?}"),
    }
}

/// List `project` as open in this process under `boot_id`.
pub(super) fn list(dir: &Path, boot_id: &str, endpoint: Option<&str>, project: &Path) {
    let open = OpenProjects {
        seq: 1,
        boot_id: boot_id.to_string(),
        endpoint: endpoint.map(str::to_string),
        protocol: signex_commands::agent::PROTOCOL.to_string(),
        projects: vec![project_key(project).expect("a key")],
    };
    answer_inline(|reply| lease_on(dir, &[]).list(open, reply))
        .expect("answered")
        .expect("listed");
}

/// The runtime folder and its registry, made private as a run makes them.
pub(super) fn prepare(dir: &Path) {
    for folder in [dir.to_path_buf(), registry(dir)] {
        std::fs::create_dir_all(&folder).expect("a folder");
        std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))
            .expect("made private");
    }
}

pub(super) fn registry(dir: &Path) -> PathBuf {
    dir.join("registry")
}

/// Where the entry of `project` is in `dir`: the name a run of a scratch
/// folder gives it, which is of the project alone.
pub(super) fn entry_file(dir: &Path, project: &Path) -> PathBuf {
    let scratch = tempfile::tempdir().expect("a temp folder");
    let run = scratch.path().join("run");
    let _held = hold(&run, project).expect("nobody holds it there");
    let entry = std::fs::read_dir(registry(&run))
        .expect("its registry")
        .flatten()
        .map(|item| item.path())
        .find(|path| path.extension().is_some_and(|kind| kind == "json"))
        .expect("its entry");
    registry(dir).join(entry.file_name().expect("a name"))
}

/// The entry at `file`, if there is one.
pub(super) fn read_entry(file: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()
}

/// Write the entry another app of process `pid` leaves for `project`.
pub(super) fn plant_app(dir: &Path, project: &Path, pid: u32, boot_id: &str, socket: &str) {
    prepare(dir);
    let canonical = std::fs::canonicalize(project).expect("the project");
    let entry = json!({
        "format": FORMAT,
        "kind": "gui",
        "project": canonical.to_string_lossy(),
        "pid": pid,
        "socket": socket,
        "boot_id": boot_id,
    });
    std::fs::write(entry_file(dir, project), entry.to_string()).expect("the entry");
}

/// The exclusive lock of a run that has not written its entry yet.
pub(super) fn lock_without_entry(dir: &Path, project: &Path) -> std::fs::File {
    prepare(dir);
    let lock = std::fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(entry_file(dir, project).with_extension("lock"))
        .expect("the lock file");
    lock.try_lock().expect("nobody holds it");
    lock
}

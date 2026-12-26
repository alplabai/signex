//! The registry: one small file per open project in the runtime directory,
//! naming the process that holds it and where to reach it (#1924). A client
//! (`lookup`) reads the entry of its project, and connects to the endpoint
//! its boot id names with the token in `<boot_id>.token` beside it. The
//! format is in `docs/AGENT_SOCKET.md`, "Registry".

use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::channel::{endpoint_name, is_boot_id};
use super::files::{self, REGISTRY_DIR};

/// The version of the entry format. A change that breaks a reader moves it.
/// 2 added `kind`; an entry without one is a format 1 entry of a GUI. 3: a
/// `gui` entry with an empty `socket` is an app that has the project open and
/// does not listen (agent connections off); a reader of format 2 would take it
/// for a stale one, so it must not read it at all.
pub(super) const FORMAT: u32 = 3;

/// The largest entry this app reads back while cleaning up.
const MAX_ENTRY_BYTES: u64 = 64 * 1024;

/// Who holds a project: a running app that listens, or a headless
/// `signex-cli` run, which has no endpoint.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    #[default]
    Gui,
    Headless,
}

/// One entry, as written to `<registry>/<digest of the project path>.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) format: u32,
    #[serde(default)]
    pub(super) kind: Kind,
    /// The project file's canonical path.
    pub(super) project: String,
    pub(super) pid: u32,
    /// The Unix socket path, or the Windows pipe name; empty for a headless
    /// run.
    pub(super) socket: String,
    pub(super) boot_id: String,
    /// The version of the wire a running app speaks. `None` for an app from
    /// before the versions and for a headless run. A reader that does not
    /// know the key ignores it, so [`FORMAT`] stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) protocol: Option<String>,
}

/// This app run, as the entries name it.
#[derive(Debug, Clone)]
pub(super) struct Owner {
    pub(super) pid: u32,
    pub(super) boot_id: String,
    pub(super) endpoint: String,
    /// The version of the wire it speaks, as its caller names it.
    pub(super) protocol: Option<String>,
}

/// The file name of the entry of the project at the canonical path: 32 hex
/// characters of its SHA-256, so the name is stable and holds no path text.
pub(super) fn entry_file_name(canonical: &Path) -> String {
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    let hex: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    format!("{hex}.json")
}

/// Where the entry of the project at `canonical` is in `dir`.
pub(super) fn entry_path(dir: &Path, canonical: &Path) -> PathBuf {
    dir.join(REGISTRY_DIR).join(entry_file_name(canonical))
}

/// [`sync`] for the write number `seq`, under `applied`, the number of the last
/// write that ran: writes run on worker threads and can reach this lock out of
/// order, and an older list must never be written after a newer one. A write
/// older than the last applied is dropped.
pub(super) fn sync_in_order(
    dir: &Path,
    owner: &Owner,
    projects: &[PathBuf],
    seq: u64,
    applied: &std::sync::Mutex<u64>,
) -> Result<(), String> {
    let mut last = applied
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if seq < *last {
        return Ok(());
    }
    *last = seq;
    sync(dir, owner, projects)
}

/// Write the entry of every project in `projects` and remove this run's other
/// entries (a closed project). Entries of other processes are never touched.
/// With an empty `owner.endpoint` the entry says the app has the project open
/// and does not listen. The runtime folder is made first, as `hold` does: with
/// agent connections off no listener ever makes it. A project that cannot be
/// resolved is named in the error, after the rest was done.
pub(super) fn sync(dir: &Path, owner: &Owner, projects: &[PathBuf]) -> Result<(), String> {
    files::prepare_dir(dir)?;
    let registry = dir.join(REGISTRY_DIR);
    files::prepare_dir(&registry)?;
    let mut wanted = BTreeSet::new();
    let mut problems = Vec::new();
    // A project that did not resolve is still open: its entry cannot be named,
    // so no entry of this run is removed this time.
    let mut unresolved = false;
    for project in projects {
        let canonical = match std::fs::canonicalize(project) {
            Ok(canonical) => canonical,
            Err(error) => {
                unresolved = true;
                problems.push(format!("{}: {error}", project.display()));
                continue;
            }
        };
        let name = entry_file_name(&canonical);
        // The other instance of this project that is alive keeps its entry.
        let existing = read_entry(&registry.join(&name));
        // An entry a newer Signex wrote is not ours to judge or replace.
        if existing.as_ref().is_some_and(|entry| !is_known(entry)) {
            problems.push(format!(
                "{} has an entry in a newer format, which is left alone",
                canonical.display()
            ));
            continue;
        }
        let entry = Entry {
            format: FORMAT,
            kind: Kind::Gui,
            project: canonical.to_string_lossy().into_owned(),
            pid: owner.pid,
            socket: owner.endpoint.clone(),
            boot_id: owner.boot_id.clone(),
            protocol: owner.protocol.clone(),
        };
        if existing.as_ref() == Some(&entry) {
            // Already written: a retry does not rewrite it.
            wanted.insert(name);
            continue;
        }
        // The window holds the project's lock while it is open (`claim_shared`),
        // so no headless run has it: a headless entry here is a dead run's.
        // Another window's entry is judged by its process and its socket.
        let live = |entry: &Entry| entry.kind == Kind::Gui && entry_is_live(dir, entry);
        if !may_take_over(existing.as_ref(), owner, live) {
            problems.push(format!(
                "{} is also open in process {}, which keeps its entry",
                canonical.display(),
                existing.as_ref().map_or(0, |entry| entry.pid)
            ));
            continue;
        }
        let text = serde_json::to_string_pretty(&entry).map_err(|error| error.to_string())?;
        match files::write_private(&registry.join(&name), text.as_bytes()) {
            Ok(()) => {
                wanted.insert(name);
            }
            Err(why) => problems.push(why),
        }
    }
    if !unresolved {
        problems.extend(remove_own_except(&registry, owner, &wanted));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

/// Whether this run may write over `existing`, the entry already at its
/// file: there is none, it is ours (this process, or this boot id), or it is
/// stale. Another live instance keeps its entry. `live` says whether the
/// entry's instance is still there.
fn may_take_over(existing: Option<&Entry>, owner: &Owner, live: impl Fn(&Entry) -> bool) -> bool {
    existing.is_none_or(|entry| {
        entry.pid == owner.pid || entry.boot_id == owner.boot_id || !live(entry)
    })
}

/// Is the instance an entry names still there: its process runs (a reused
/// process id of an unrelated process is not enough) and its socket answers a
/// connection, which is closed at once without sending a byte. A dead
/// instance's entry is stale.
///
/// A file in a shared folder is not trusted for where to connect: the entry
/// must carry a boot id of the right form and name exactly the endpoint that
/// boot id gives in `dir`, and only that endpoint is probed. An entry that
/// names anything else (a link, another folder, a network path) is stale.
///
/// A headless run has no endpoint: its entry is live while its process holds
/// the project's lock file, a kernel lock that dies with the process, so a
/// killed run and a reused process id are both stale (see `lock_is_held`).
pub(super) fn entry_is_live(dir: &Path, entry: &Entry) -> bool {
    if !is_boot_id(&entry.boot_id) {
        return false;
    }
    match entry.kind {
        Kind::Headless => {
            entry.socket.is_empty() && lock_is_held(&lock_path(dir, Path::new(&entry.project)))
        }
        // An app that has the project open and does not listen (agent
        // connections off). From another window's side only its process can be
        // judged (a client judges by the lock, see `lookup::lookup_with`).
        Kind::Gui if entry.socket.is_empty() => pid_alive(entry.pid),
        Kind::Gui => attachable(dir, entry),
    }
}

/// Whether a client may connect to the app an entry names: its boot id has the
/// right form, `socket` is the endpoint that boot id gives, its process runs
/// and the endpoint answers.
pub(super) fn attachable(dir: &Path, entry: &Entry) -> bool {
    is_boot_id(&entry.boot_id)
        && !entry.socket.is_empty()
        && entry.socket == endpoint_name(dir, &entry.boot_id)
        && pid_alive(entry.pid)
        && endpoint_answers(&entry.socket)
}

/// The process of a live headless run that holds `canonical` (a project's
/// canonical path), and the entry file that says so, if one does. A runtime
/// folder that is not ours and private, or an entry that is not a plain file of
/// ours in a format this app knows, holds nothing.
pub(super) fn held_by_headless(dir: &Path, canonical: &Path) -> Option<(u32, PathBuf)> {
    if let Err(why) = files::check_dir(dir) {
        tracing::debug!("agent registry not read: {why}");
        return None;
    }
    let path = entry_path(dir, canonical);
    let entry = read_entry(&path).filter(is_known)?;
    (entry.kind == Kind::Headless && entry_is_live(dir, &entry)).then_some((entry.pid, path))
}

/// The process and entry file for the notice of an open refused because a
/// headless run holds the project's lock: `(0, entry file)` when no entry names
/// the run yet (it writes its entry just after it takes the lock).
pub(super) fn headless_holder(dir: &Path, canonical: &Path) -> (u32, PathBuf) {
    held_by_headless(dir, canonical).unwrap_or_else(|| (0, entry_path(dir, canonical)))
}

/// Whether this app reads the format of `entry`: a newer one is data of a
/// Signex that knows more, never judged stale and never replaced.
pub(super) fn is_known(entry: &Entry) -> bool {
    entry.format <= FORMAT
}

/// The lock file of the project at `canonical` in `dir`, beside its entry.
pub(super) fn lock_path(dir: &Path, canonical: &Path) -> PathBuf {
    let name = entry_file_name(canonical).replace(".json", ".lock");
    dir.join(REGISTRY_DIR).join(name)
}

/// Open (making it if need be, 0600, never through a link) and exclusively
/// lock the lock file at `path`. The lock is the run's life: the kernel drops
/// it when the process ends, however it ends. Fails if another process holds
/// it. A lock file is never deleted (an empty 0600 file is harmless): deleting
/// one while locked lets a second holder lock the unlinked file.
///
/// A reader's momentary lock in [`lock_is_held`] can make one attempt fail, so
/// a few are made with short pauses before the project counts as held.
pub(super) fn acquire_lock(path: &Path) -> Result<std::fs::File, String> {
    acquire_lock_with(path, Lock::Exclusive, LOCK_ATTEMPTS, LOCK_PAUSE, || {}).map_err(|why| {
        match why {
            LockError::Held => HELD_MESSAGE.to_string(),
            LockError::Other(text) => text,
        }
    })
}

const LOCK_ATTEMPTS: u32 = 5;
const LOCK_PAUSE: std::time::Duration = std::time::Duration::from_millis(20);

/// What a project lock says when it is refused.
pub(super) const HELD_MESSAGE: &str =
    "the project is held by another signex-cli run or open in a Signex";

/// Who may hold a project at once: any number of windows (shared), or one
/// headless run (exclusive), never both. A reader asks for exclusive without
/// waiting, which fails while anyone holds it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Lock {
    Shared,
    Exclusive,
}

pub(super) enum LockError {
    /// The other kind of holder has it.
    Held,
    Other(String),
}

/// A window's claim on the project at `canonical`: the shared lock, taken
/// synchronously when the project opens and held (by the returned file) for as
/// long as it stays open. Fails with `Held` while a headless run holds it. The
/// runtime folder is made first, as for any hold.
pub(super) fn claim_shared(dir: &Path, canonical: &Path) -> Result<std::fs::File, LockError> {
    files::prepare_dir(dir).map_err(LockError::Other)?;
    files::prepare_dir(&dir.join(REGISTRY_DIR)).map_err(LockError::Other)?;
    // One attempt, no pause: this runs inside the update (a pause there stalls
    // the window), and it is retried at the registry tick. Only the CLI's
    // `acquire_lock` waits out a reader's momentary lock.
    acquire_lock_with(
        &lock_path(dir, canonical),
        Lock::Shared,
        1,
        std::time::Duration::ZERO,
        || {},
    )
}

/// Why a window's checked claim failed.
pub(super) enum ClaimFailure {
    /// A headless run holds the project: its process (`0` while it has not
    /// written its entry) and entry file.
    Run(u32, PathBuf),
    Other(String),
}

/// A window's claim, with the other runtime folders looked at AFTER its own
/// lock is taken: a run that locks its own folder meanwhile either sees this
/// lock (and refuses) or is seen here (and this refuses), so the two can both
/// refuse but never both pass. `claim` makes the one attempt (a seam for a
/// test); a `Held` that is not an exclusive lock was a reader's momentary one,
/// so it is tried once more. `between` runs after the lock and before the look
/// (a test checks the order there).
pub(super) fn claim_checked(
    dir: &Path,
    canonical: &Path,
    alternates: &[PathBuf],
    mut claim: impl FnMut() -> Result<std::fs::File, LockError>,
    between: impl FnOnce(),
) -> Result<std::fs::File, ClaimFailure> {
    let held = || {
        let (pid, entry) = headless_holder(dir, canonical);
        ClaimFailure::Run(pid, entry)
    };
    let lock = match claim() {
        Ok(lock) => lock,
        Err(LockError::Other(why)) => return Err(ClaimFailure::Other(why)),
        Err(LockError::Held) => {
            if lock_is_held_exclusively(&lock_path(dir, canonical)) {
                return Err(held());
            }
            match claim() {
                Ok(lock) => lock,
                Err(LockError::Held) => return Err(held()),
                Err(LockError::Other(why)) => return Err(ClaimFailure::Other(why)),
            }
        }
    };
    between();
    if let Some((pid, path)) = held_by_headless_in(alternates, canonical) {
        // The lock goes with `lock`: the project is not claimed.
        drop(lock);
        return Err(ClaimFailure::Run(pid, path));
    }
    Ok(lock)
}

/// [`acquire_lock`] for either kind, with its attempts and pause; `before_verify`
/// runs between the lock and the check that the path still names the file (a
/// test swaps the file there).
pub(super) fn acquire_lock_with(
    path: &Path,
    how: Lock,
    attempts: u32,
    pause: std::time::Duration,
    before_verify: impl FnMut(),
) -> Result<std::fs::File, LockError> {
    acquire_lock_observed(path, how, attempts, pause, before_verify, || {})
}

/// [`acquire_lock_with`], with `on_held` run after each attempt that finds the
/// lock held and before its pause (a test releases a reader there, #2955).
fn acquire_lock_observed(
    path: &Path,
    how: Lock,
    attempts: u32,
    pause: std::time::Duration,
    mut before_verify: impl FnMut(),
    mut on_held: impl FnMut(),
) -> Result<std::fs::File, LockError> {
    for attempt in 1..=attempts {
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        let file = options.open(path).map_err(|error| {
            LockError::Other(format!("cannot open {}: {error}", path.display()))
        })?;
        let meta = file
            .metadata()
            .map_err(|error| LockError::Other(error.to_string()))?;
        if !meta.is_file() || !owned_by_us(&meta) {
            return Err(LockError::Other(format!(
                "{} is not a plain file of this user",
                path.display()
            )));
        }
        let locked = match how {
            Lock::Exclusive => file.try_lock(),
            Lock::Shared => file.try_lock_shared(),
        };
        match locked {
            Ok(()) => {
                before_verify();
                // The path must still name the file that is locked: one that was
                // replaced since the open is a lock on nothing anyone else sees.
                if names_same_file(&file, path) {
                    return Ok(file);
                }
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                on_held();
                if attempt < attempts {
                    std::thread::sleep(pause);
                }
            }
            Err(std::fs::TryLockError::Error(error)) => {
                return Err(LockError::Other(format!(
                    "cannot lock {}: {error}",
                    path.display()
                )));
            }
        }
    }
    Err(LockError::Held)
}

/// Whether `path` still names the file `file` was opened as. (Where an open
/// file cannot be deleted or replaced, it always does.)
#[cfg(unix)]
fn names_same_file(file: &std::fs::File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    match (file.metadata(), std::fs::symlink_metadata(path)) {
        (Ok(opened), Ok(named)) => opened.dev() == named.dev() && opened.ino() == named.ino(),
        _ => false,
    }
}

#[cfg(not(unix))]
fn names_same_file(_file: &std::fs::File, _path: &Path) -> bool {
    true
}

/// Is the lock file at `path` locked, shared or exclusive, by a living
/// process? An exclusive try fails while anyone holds it; taking it proves
/// every holder is gone (it is released at once); a file that is missing or not
/// a plain file of ours holds nothing.
pub(super) fn lock_is_held(path: &Path) -> bool {
    open_plain_lock_file(path)
        .is_some_and(|file| matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
}

/// Is the lock file at `path` held EXCLUSIVELY (by a headless run)? A shared
/// holder (another window) does not count: a shared try fails only while an
/// exclusive lock is held.
pub(super) fn lock_is_held_exclusively(path: &Path) -> bool {
    open_plain_lock_file(path).is_some_and(|file| {
        matches!(
            file.try_lock_shared(),
            Err(std::fs::TryLockError::WouldBlock)
        )
    })
}

/// The lock file at `path`, opened without following a link or blocking, if it
/// is a plain file of ours.
fn open_plain_lock_file(path: &Path) -> Option<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path).ok()?;
    file.metadata()
        .is_ok_and(|meta| meta.is_file() && owned_by_us(&meta))
        .then_some(file)
}

/// A headless run holding `canonical` exclusively in one of the user's other
/// runtime folders (`alternates`): its process (`0` while it has not written its
/// entry) and entry file. A folder that is not ours and private is not looked
/// at (the same rule as every reader).
pub(super) fn held_by_headless_in(
    alternates: &[PathBuf],
    canonical: &Path,
) -> Option<(u32, PathBuf)> {
    alternates
        .iter()
        .filter(|dir| files::check_dir(dir).is_ok())
        .find(|dir| lock_is_held_exclusively(&lock_path(dir, canonical)))
        .map(|dir| headless_holder(dir, canonical))
}

/// Whether `meta` is a file of this user (where the system says who owns it).
#[cfg(unix)]
fn owned_by_us(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt as _;
    meta.uid() == files::own_uid()
}

/// Where the system does not say who owns a file, the user's profile folder is
/// private by its ACL (see `files::runtime_dir`).
#[cfg(not(unix))]
fn owned_by_us(_meta: &std::fs::Metadata) -> bool {
    true
}

/// Does a socket answer a connection? The connect does not block, so a peer
/// that does not accept cannot hang it. Where it would block, Linux answers
/// `EAGAIN` (or `EINPROGRESS`), which counts as there. macOS answers
/// `ECONNREFUSED` for a full backlog, so a stalled peer whose backlog has
/// filled may be taken for a dead one there; the only effect is that the
/// registry then points at this instance. The connection is closed at once and
/// the descriptor is close-on-exec.
#[cfg(unix)]
fn endpoint_answers(socket: &str) -> bool {
    let path = socket.as_bytes();
    // SAFETY: plain socket calls on a descriptor made and closed here, and a
    // zeroed `sockaddr_un` filled within its bounds.
    unsafe {
        let mut address: libc::sockaddr_un = std::mem::zeroed();
        if path.len() >= address.sun_path.len() || path.contains(&0) {
            return false;
        }
        address.sun_family = libc::AF_UNIX as libc::sa_family_t;
        for (slot, byte) in address.sun_path.iter_mut().zip(path) {
            *slot = *byte as libc::c_char;
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let kind = libc::SOCK_STREAM | libc::SOCK_CLOEXEC;
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        let kind = libc::SOCK_STREAM;
        let fd = libc::socket(libc::AF_UNIX, kind, 0);
        if fd < 0 {
            return false;
        }
        // Close-on-exec at once where `socket` could not set it, and
        // non-blocking; either failing ends the probe.
        let flags = libc::fcntl(fd, libc::F_GETFL);
        let prepared = flags >= 0
            && libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) >= 0
            && libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) >= 0;
        if !prepared {
            libc::close(fd);
            return false;
        }
        let size = std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
        let connected = libc::connect(fd, (&raw const address).cast(), size) == 0;
        let error = std::io::Error::last_os_error().raw_os_error();
        libc::close(fd);
        connect_answered(connected, error)
    }
}

/// What a non-blocking connect's result says: it connected, or it would
/// block (the peer exists but is busy). Anything else (no file, refused) is
/// no peer.
#[cfg(unix)]
fn connect_answered(connected: bool, error: Option<i32>) -> bool {
    connected || matches!(error, Some(libc::EINPROGRESS | libc::EAGAIN))
}

/// Does a pipe answer a connection? The pipe is opened for identification
/// only: with the default (impersonation) a server that squats a stale
/// entry's name could act as the probing user.
#[cfg(windows)]
fn endpoint_answers(pipe: &str) -> bool {
    use std::os::windows::fs::OpenOptionsExt as _;
    /// `ERROR_PIPE_BUSY`: the pipe exists and all its instances are in use.
    const PIPE_BUSY: i32 = 231;
    /// `SECURITY_IDENTIFICATION` (`SecurityIdentification << 16`); `std` adds
    /// `SECURITY_SQOS_PRESENT` itself.
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    match std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(pipe)
    {
        Ok(_connected) => true,
        Err(error) => error.raw_os_error() == Some(PIPE_BUSY),
    }
}

/// Is a process with this id running? A process of another user counts: it
/// exists, though it cannot be signalled.
#[cfg(unix)]
fn pid_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid == 0 {
        return false;
    }
    // SAFETY: signal 0 sends nothing; it only reports whether the process exists.
    let found = unsafe { libc::kill(pid, 0) } == 0;
    found || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(windows)]
fn pid_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ACCESS_DENIED, GetLastError, STILL_ACTIVE,
    };
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // SAFETY: plain calls; the handle is closed before returning.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return GetLastError() == ERROR_ACCESS_DENIED;
        }
        let mut code = 0_u32;
        let read = GetExitCodeProcess(process, &mut code);
        CloseHandle(process);
        read != 0 && code == STILL_ACTIVE as u32
    }
}

/// Remove every entry of this run (the app is quitting, or a headless run
/// ends). The lock files stay.
pub(super) fn remove_all(dir: &Path, owner: &Owner) -> Result<(), String> {
    let registry = dir.join(REGISTRY_DIR);
    if !registry.is_dir() {
        return Ok(());
    }
    let problems = remove_own_except(&registry, owner, &BTreeSet::new());
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; "))
    }
}

/// Remove the entries in `registry` this run wrote and that are not named in
/// `keep`; what could not be removed comes back as reasons.
fn remove_own_except(registry: &Path, owner: &Owner, keep: &BTreeSet<String>) -> Vec<String> {
    let listing = match std::fs::read_dir(registry) {
        Ok(listing) => listing,
        Err(error) => return vec![format!("cannot list {}: {error}", registry.display())],
    };
    let mut problems = Vec::new();
    for item in listing.flatten() {
        let name = item.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".json") || keep.contains(&name) {
            continue;
        }
        let path = item.path();
        // By process: an entry this process wrote under an earlier boot id (the
        // setting went off and on) is still its own.
        if read_entry(&path).is_some_and(|entry| is_known(&entry) && entry.pid == owner.pid)
            && let Err(why) = files::remove_if_ours(&path)
        {
            problems.push(why);
        }
    }
    problems
}

/// The entry in the file at `path`, if it is a small plain file of this user
/// holding one. The file is opened without following a link and without
/// blocking (a FIFO put in its place is not opened for reading), and checked
/// on the descriptor it was opened as, so a swap after the open changes nothing.
pub(super) fn read_entry(path: &Path) -> Option<Entry> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(not(unix))]
    {
        if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return None;
        }
    }
    let file = options.open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_ENTRY_BYTES || !owned_by_us(&meta) {
        return None;
    }
    let mut text = String::new();
    file.take(MAX_ENTRY_BYTES).read_to_string(&mut text).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(test)]
mod tests;

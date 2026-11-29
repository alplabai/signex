//! The Python audit events the sandbox rules on, and what each stands for:
//! a program, the network, native code, a file, or a route refused
//! outright because no rule could check it (`docs/NOTEBOOK_CELLS.md`,
//! "Security boundary").

use super::{Access, RefusalKind};

/// The audit events that start a program, by prefix.
const PROGRAM_EVENTS: [&str; 9] = [
    "subprocess.",
    "os.system",
    "os.exec",
    "os.posix_spawn",
    "os.spawn",
    "os.fork",
    "os.startfile",
    "pty.spawn",
    "_winapi.CreateProcess",
];

/// The audit events that reach the network, by prefix.
const NETWORK_EVENTS: [&str; 8] = [
    "socket.",
    "urllib.Request",
    "http.client.",
    "ftplib.",
    "smtplib.",
    "poplib.",
    "imaplib.",
    "webbrowser.open",
];

/// The audit events that load native code, by prefix. The `gc` walks are
/// here too: they hand a cell the extension loader the worker wraps.
/// SQLite's extension loading maps a library the cell may have written.
/// `mmap` is here too: its event does not carry the protection, and an
/// executable mapping is native code (security review 2, M2).
const NATIVE_EVENTS: [&str; 9] = [
    "ctypes.",
    "cffi.",
    "os.add_dll_directory",
    "gc.get_objects",
    "gc.get_referrers",
    "gc.get_referents",
    "sqlite3.enable_load_extension",
    "sqlite3.load_extension",
    "mmap.__new__",
];

/// The audit events that signal or limit a process: the app, or every
/// process the person owns (`os.kill(-1, 9)`). None is the cell's to make
/// (security review 2, blocker 1).
const PROCESS_EVENTS: [&str; 6] = [
    "os.kill",
    "os.killpg",
    "signal.pthread_kill",
    "signal.pidfd_send_signal",
    "resource.prlimit",
    "resource.setrlimit",
];

/// The `fcntl` commands that hand a file's signals to another process
/// (`F_SETOWN`, `F_SETSIG`, `F_SETOWN_EX`: with `O_ASYNC` a write then
/// signals the app; security review 3, blocker 2), or reach past the cell
/// otherwise: `F_SETLEASE` stalls the app's own open of a project file,
/// `F_NOTIFY` signals on a folder's changes (review 4, nit).
pub const SIGNAL_OWNER_FCNTL: [i64; 5] = [8, 10, 15, 1024, 1026];

/// The `ioctl` requests that do the same (`FIOSETOWN`, `SIOCSPGRP`).
pub const SIGNAL_OWNER_IOCTL: [i64; 2] = [0x8901, 0x8902];

/// The event a new Python thread raises; the hook counts them against
/// [`MAX_CELL_THREADS`].
pub const THREAD_EVENT: &str = "_thread.start_new_thread";

/// The most threads a cell may start: enough for a thread pool, few
/// enough that they do not use up the person's process count (security
/// review 3, minor 3).
pub const MAX_CELL_THREADS: u32 = 64;

/// Whether a cell that started `started` threads already may start one
/// more.
pub fn may_start_thread(started: u32) -> bool {
    started < MAX_CELL_THREADS
}

/// Whether the `fcntl.fcntl` or `fcntl.ioctl` event with `args` (fd,
/// command, ...) hands a file's signals to a process.
fn sets_signal_owner(event: &str, args: &[String]) -> bool {
    let command = args.get(1).and_then(|arg| arg.parse::<i64>().ok());
    match (event, command) {
        ("fcntl.fcntl", Some(command)) => SIGNAL_OWNER_FCNTL.contains(&command),
        ("fcntl.ioctl", Some(request)) => SIGNAL_OWNER_IOCTL.contains(&request),
        // A command the hook cannot read is refused.
        ("fcntl.fcntl" | "fcntl.ioctl", None) => true,
        _ => false,
    }
}

/// The audit events of modules that open files through their own layer,
/// past every file rule (`_winapi.CreateFile`, `sqlite3.connect` and
/// `ATTACH`, `dbm.open`), by prefix. All are refused but
/// [`WINAPI_ALLOWED`].
const UNCHECKED_EVENTS: [&str; 3] = ["_winapi.", "sqlite3.", "dbm."];

/// The `_winapi` events a cell may raise. None: every `_winapi` call that
/// names a file, a pipe, a junction or a process is refused.
const WINAPI_ALLOWED: [&str; 0] = [];

/// The events that make a link. The OS reads a link's target from the
/// link's own folder, which no rule here sees, so none is made.
const LINK_EVENTS: [&str; 3] = ["os.symlink", "os.link", "_winapi.CreateJunction"];

/// The events whose arguments at these positions are a folder handle
/// (`dir_fd`, `src_dir_fd`, `dst_dir_fd`): the kernel resolves the path
/// from that folder, which the rule cannot see, so any but `None` or `-1`
/// is refused.
const DIR_FD_POSITIONS: [(&str, &[usize]); 9] = [
    ("os.chmod", &[2]),
    ("os.chown", &[3]),
    ("os.link", &[2, 3]),
    ("os.mkdir", &[2]),
    ("os.remove", &[1]),
    ("os.rename", &[2, 3]),
    ("os.rmdir", &[1]),
    ("os.symlink", &[2]),
    ("os.utime", &[3]),
];

/// The events that list a folder: a folder handle (`os.listdir(fd)`) in
/// place of the path is refused like a `dir_fd`.
const LIST_EVENTS: [&str; 2] = ["os.listdir", "os.scandir"];

/// The modules whose import alone hands a cell native code (Q65), raw
/// memory (the C-API test modules), an interpreter of its own (the
/// sub-interpreter modules), or files past the file rules (`_winapi`,
/// `_overlapped`, SQLite and the `dbm` stores).
const NATIVE_MODULES: [&str; 20] = [
    "ctypes",
    "_ctypes",
    "cffi",
    "_cffi_backend",
    "_testcapi",
    "_testinternalcapi",
    "_xxsubinterpreters",
    "_interpreters",
    "_xxinterpchannels",
    "_interpchannels",
    "_interpqueues",
    "_winapi",
    "_overlapped",
    "sqlite3",
    "_sqlite3",
    "dbm",
    "_dbm",
    "_gdbm",
    "shelve",
    "msvcrt",
];

/// The file suffixes of an extension module.
const NATIVE_SUFFIXES: [&str; 4] = [".so", ".pyd", ".dylib", ".dll"];

/// The audit events on a path, its first argument, and whether each
/// writes. `open` writes when its mode or flags do.
const FILE_EVENTS: [(&str, bool); 21] = [
    ("open", false),
    ("os.listdir", false),
    ("os.scandir", false),
    ("glob.glob", false),
    ("glob.glob/2", false),
    ("os.chdir", false),
    ("os.getxattr", false),
    ("os.listxattr", false),
    ("os.mkdir", true),
    ("os.remove", true),
    ("os.rmdir", true),
    ("os.rename", true),
    ("os.truncate", true),
    ("os.chmod", true),
    ("os.chown", true),
    ("os.chflags", true),
    ("os.utime", true),
    ("os.setxattr", true),
    ("os.removexattr", true),
    ("os.symlink", true),
    ("os.link", true),
];

/// The audit events on two paths: whether the first and the second are
/// written (`os.rename(src, dst)`, `shutil.copyfile(src, dst)`).
pub(super) const TWO_PATH_EVENTS: [(&str, bool, bool); 6] = [
    ("os.rename", true, true),
    ("os.link", true, true),
    ("os.symlink", true, true),
    ("shutil.copyfile", false, true),
    ("shutil.copytree", false, true),
    ("shutil.move", true, true),
];

fn has_prefix(event: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| event.starts_with(prefix))
}

/// Whether the sandbox has a rule for the audit event `event`: the
/// runtime turns the arguments of only these into text.
pub fn rules_on(event: &str) -> bool {
    has_prefix(event, &PROGRAM_EVENTS)
        || has_prefix(event, &NETWORK_EVENTS)
        || has_prefix(event, &NATIVE_EVENTS)
        || has_prefix(event, &UNCHECKED_EVENTS)
        || PROCESS_EVENTS.contains(&event)
        || event == "fcntl.fcntl"
        || event == "fcntl.ioctl"
        || event == THREAD_EVENT
        || event == "import"
        || !path_positions(event).is_empty()
}

/// The arguments of the audit event `event` that are paths, which the
/// runtime resolves (links) before it asks.
pub fn path_positions(event: &str) -> &'static [usize] {
    if TWO_PATH_EVENTS.iter().any(|(name, ..)| *name == event) {
        &[0, 1]
    } else if FILE_EVENTS.iter().any(|(name, _)| *name == event) {
        &[0]
    } else if event == "import" {
        &[1]
    } else {
        &[]
    }
}

/// What the event `event` with `args` is refused as whatever its paths
/// say, if it is: a link, the working folder, a folder handle, or a route
/// past the file rules. Decided before any path is looked at.
pub(super) fn refused_outright(event: &str, args: &[String]) -> Option<RefusalKind> {
    if LINK_EVENTS.contains(&event) {
        return Some(RefusalKind::MakeLink);
    }
    if PROCESS_EVENTS.contains(&event) || sets_signal_owner(event, args) {
        return Some(RefusalKind::OtherProcess);
    }
    if event == "os.chdir" {
        return Some(RefusalKind::FolderHandle);
    }
    let handle_at = |index: &usize| {
        args.get(*index)
            .is_some_and(|arg| arg != "None" && arg != "-1")
    };
    let dir_fd = DIR_FD_POSITIONS
        .iter()
        .find(|(name, _)| *name == event)
        .is_some_and(|(_, positions)| positions.iter().any(handle_at));
    let listed_handle =
        LIST_EVENTS.contains(&event) && args.first().is_some_and(|arg| is_descriptor(arg));
    if dir_fd || listed_handle {
        return Some(RefusalKind::FolderHandle);
    }
    // A folder its owner cannot list, write and enter hides what is in it
    // from the sweep and the write quota; and no cell changes a mode
    // (`os.chmod` stands for `chmod`, `fchmod` and `lchmod`; seccomp
    // refuses them too) (review of PR #3276, major 1).
    if event == "os.chmod" || (event == "os.mkdir" && !owner_has_rwx(args.get(1))) {
        return Some(RefusalKind::Mode);
    }
    let unchecked = has_prefix(event, &UNCHECKED_EVENTS)
        && !has_prefix(event, &PROGRAM_EVENTS)
        && !has_prefix(event, &NATIVE_EVENTS)
        && !WINAPI_ALLOWED.contains(&event);
    unchecked.then_some(RefusalKind::UncheckedRoute)
}

/// The owner's read, write and enter bits of a folder mode.
pub const OWNER_RWX: u32 = 0o700;

/// Whether the `os.mkdir` mode argument `mode` gives the owner read, write
/// and enter: no mode given is Python's default (`0o777`); one that is not
/// a number is not.
fn owner_has_rwx(mode: Option<&String>) -> bool {
    match mode.map(String::as_str) {
        None | Some("None") => true,
        Some(text) => text
            .parse::<i64>()
            .is_ok_and(|mode| mode & i64::from(OWNER_RWX) == i64::from(OWNER_RWX)),
    }
}

/// Whether the event's path argument at `index` is written.
pub(super) fn writes_at(event: &str, args: &[String], index: usize) -> bool {
    if let Some(&(_, first, second)) = TWO_PATH_EVENTS.iter().find(|(name, ..)| *name == event) {
        return if index == 0 { first } else { second };
    }
    matches!(
        classify(event, args),
        Some(Access::File { write: true, .. })
    )
}

/// The access a Python audit event `event` with `args` stands for, if the
/// sandbox rules on it. For an event on two paths this is the first.
pub fn classify(event: &str, args: &[String]) -> Option<Access> {
    let call = event.to_string();
    if has_prefix(event, &PROGRAM_EVENTS) {
        return Some(Access::StartProgram { call });
    }
    if has_prefix(event, &NETWORK_EVENTS) {
        return Some(Access::Network { call });
    }
    if has_prefix(event, &NATIVE_EVENTS) {
        return Some(Access::NativeCode { call, path: None });
    }
    if event == "import" {
        return import_access(args);
    }
    let writes = FILE_EVENTS
        .iter()
        .find(|(name, _)| *name == event)
        .map(|&(_, writes)| writes)
        .or_else(|| {
            TWO_PATH_EVENTS
                .iter()
                .find(|(name, ..)| *name == event)
                .map(|&(_, writes, _)| writes)
        })?;
    let path = args.first()?.clone();
    // `open(3)`: a file already open, by number.
    if is_descriptor(&path) {
        return None;
    }
    let open_writes = event == "open"
        && (args.get(1).is_some_and(|mode| writes_mode(mode))
            || args
                .get(2)
                .and_then(|flags| flags.parse::<i64>().ok())
                .is_some_and(writes_flags));
    Some(Access::File {
        call,
        path,
        write: writes || open_writes,
    })
}

/// The `import` event (module, filename, ...): a module that hands out
/// native code, or an extension module loaded from a file.
fn import_access(args: &[String]) -> Option<Access> {
    let module = args.first()?;
    let top = module.split('.').next().unwrap_or(module);
    if NATIVE_MODULES.contains(&top) {
        return Some(Access::NativeCode {
            call: format!("import {top}"),
            path: None,
        });
    }
    let file = args.get(1).filter(|file| is_native_file(file))?;
    Some(Access::NativeCode {
        call: format!("import {module}"),
        path: Some(file.clone()),
    })
}

/// Whether `file` names an extension module, by its suffix
/// (`_x.cpython-312-x86_64-linux-gnu.so`, `x.pyd`).
pub fn is_native_file(file: &str) -> bool {
    let lower = file.to_ascii_lowercase();
    NATIVE_SUFFIXES.iter().any(|suffix| lower.ends_with(suffix))
}

pub(super) fn is_descriptor(path: &str) -> bool {
    path.parse::<i64>().is_ok()
}

/// Whether an `open` mode writes: `w`, `a`, `x` or `+`.
fn writes_mode(mode: &str) -> bool {
    mode.contains(['w', 'a', 'x', '+'])
}

/// Whether `os.open` flags write: write or read-write access, or create,
/// truncate or append, by this platform's values.
fn writes_flags(flags: i64) -> bool {
    // O_WRONLY | O_RDWR, the same on every platform.
    const ACCESS: i64 = 0b11;
    #[cfg(target_os = "linux")]
    const CHANGES: i64 = 0o100 | 0o1000 | 0o2000;
    #[cfg(target_os = "macos")]
    const CHANGES: i64 = 0x200 | 0x400 | 0x8;
    #[cfg(windows)]
    const CHANGES: i64 = 0x100 | 0x200 | 0x8;
    // Elsewhere any flag past the access mode counts as a write.
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    const CHANGES: i64 = !ACCESS;
    flags & (ACCESS | CHANGES) != 0
}

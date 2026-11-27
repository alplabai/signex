//! What a cell may do (mockup row 200; DECISIONS 2026-11-27, Q64 and Q65):
//! read files inside its project and the runtime's own library, write only
//! under `notebook/` and `.signex/cells/` and never a Signex document, and
//! nothing else of the machine. Starting a program, opening a network
//! connection, loading native code and opening a file outside the project
//! are refused with a `PermissionError` and one plain sentence; only that
//! cell fails.
//!
//! The runtime reports each attempt as a Python audit event
//! ([`SandboxPolicy::check_event`]); this module decides, and is the only
//! place that does. The audit hook is one layer: the worker process and
//! its OS confinement are the others (`docs/NOTEBOOK_CELLS.md`, "Sandbox").

use serde::{Deserialize, Serialize};

/// Something a cell tried that the sandbox rules on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "access", rename_all = "snake_case")]
pub enum Access {
    /// Start a program: `subprocess.run`, `os.system`, `os.exec*`, ...
    StartProgram { call: String },
    /// Open a network connection or look up a host.
    Network { call: String },
    /// Open, list, create, change or remove a file or folder.
    File {
        call: String,
        path: String,
        write: bool,
    },
    /// Load native code: `ctypes`, `cffi`, or an extension module from
    /// `path` (`None` when the call names no file).
    NativeCode { call: String, path: Option<String> },
}

/// Why an access was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalKind {
    StartProgram,
    Network,
    OutsideProject,
    /// A write inside the project but outside `notebook/` and
    /// `.signex/cells/`, or onto a Signex document.
    WriteNotAllowed,
    NativeCode,
}

/// A refused access: what the cell called and why it was refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refusal {
    pub kind: RefusalKind,
    /// The Python call, `subprocess.run`, or the event that named it.
    pub call: String,
}

impl Refusal {
    /// The `PermissionError` text the cell raises.
    pub fn error_text(&self) -> String {
        let why = match self.kind {
            RefusalKind::StartProgram => "cells cannot start programs",
            RefusalKind::Network => "cells cannot open network connections",
            RefusalKind::OutsideProject => "cells cannot open files outside this project",
            RefusalKind::WriteNotAllowed => {
                "cells can write only under notebook/ and .signex/cells/, never a Signex document"
            }
            RefusalKind::NativeCode => "cells cannot load native code",
        };
        format!("PermissionError: {why}.")
    }

    /// The sentence that names the call: `subprocess.run is blocked in
    /// notebook cells.`
    pub fn blocked_sentence(&self) -> String {
        format!("{} is blocked in notebook cells.", self.call)
    }
}

/// The sentence every refusal is explained with.
pub const SANDBOX_RULE: &str = "Notebook cells can read files inside this project and write \
     only under notebook/ and .signex/cells/, never a Signex document. They cannot start \
     programs (subprocess, os.system), open network connections, load native code (ctypes, \
     cffi), or open files outside the project folder.";

/// The folders inside the project a cell may write in (Q64).
pub const CELL_WRITE_FOLDERS: [&str; 2] = ["notebook", ".signex/cells"];

/// Every Signex document's extension starts with this (`.snxsch`,
/// `.snxprj`, `.snxnbk`, ...); a cell never writes one.
const SIGNEX_EXTENSION_PREFIX: &str = "snx";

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
const NATIVE_EVENTS: [&str; 6] = [
    "ctypes.",
    "cffi.",
    "os.add_dll_directory",
    "gc.get_objects",
    "gc.get_referrers",
    "gc.get_referents",
];

/// Whether the sandbox has a rule for the audit event `event`: the
/// runtime turns the arguments of only these into text.
pub fn rules_on(event: &str) -> bool {
    let named = |prefixes: &[&str]| prefixes.iter().any(|prefix| event.starts_with(prefix));
    named(&PROGRAM_EVENTS)
        || named(&NETWORK_EVENTS)
        || named(&NATIVE_EVENTS)
        || event == "import"
        || !path_positions(event).is_empty()
}

/// The arguments of the audit event `event` that are paths, which the
/// runtime resolves (links, the working folder) before it asks.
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

/// The modules whose import alone hands a cell native code (Q65), raw
/// memory (the C-API test modules) or an interpreter of its own (the
/// sub-interpreter modules).
const NATIVE_MODULES: [&str; 11] = [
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
const TWO_PATH_EVENTS: [(&str, bool, bool); 6] = [
    ("os.rename", true, true),
    ("os.link", true, true),
    ("os.symlink", true, true),
    ("shutil.copyfile", false, true),
    ("shutil.copytree", false, true),
    ("shutil.move", true, true),
];

/// The rules for one cell run: the project folder it may read, the
/// folders it may write in and the folders it may only read (the
/// runtime's own library, the only place native code may load from).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxPolicy {
    roots: PolicyRoots,
    project: Vec<String>,
    writable: Vec<Vec<String>>,
    read_only: Vec<Vec<String>>,
}

/// The folders a policy is made from, as given: what the app hands the
/// worker process, which makes the same policy from them
/// ([`SandboxPolicy::from_roots`]).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PolicyRoots {
    pub project: String,
    #[serde(default)]
    pub read_only: Vec<String>,
}

impl SandboxPolicy {
    /// The policy of a cell in the project at `project_root`, an absolute
    /// path. The runtime hands over paths with links resolved; a relative
    /// path is taken from the project folder, where a cell runs.
    pub fn new(project_root: &str) -> Self {
        let project = components(project_root, &[]);
        let writable = CELL_WRITE_FOLDERS
            .iter()
            .map(|folder| components(folder, &project))
            .collect();
        Self {
            roots: PolicyRoots {
                project: project_root.to_string(),
                read_only: Vec::new(),
            },
            project,
            writable,
            read_only: Vec::new(),
        }
    }

    /// The policy with `folder` (absolute) open for reading too.
    pub fn with_read_only(mut self, folder: &str) -> Self {
        self.roots.read_only.push(folder.to_string());
        self.read_only.push(components(folder, &[]));
        self
    }

    /// The policy `roots` describe.
    pub fn from_roots(roots: &PolicyRoots) -> Self {
        roots
            .read_only
            .iter()
            .fold(Self::new(&roots.project), |policy, folder| {
                policy.with_read_only(folder)
            })
    }

    /// The folders this policy was made from.
    pub fn roots(&self) -> &PolicyRoots {
        &self.roots
    }

    /// Allow or refuse `access`.
    pub fn check(&self, access: &Access) -> Result<(), Refusal> {
        let refuse = |kind: RefusalKind, call: &str| {
            Err(Refusal {
                kind,
                call: call.to_string(),
            })
        };
        match access {
            Access::StartProgram { call } => refuse(RefusalKind::StartProgram, call),
            Access::Network { call } => refuse(RefusalKind::Network, call),
            Access::NativeCode { call, path } => {
                let from_runtime = path.as_deref().is_some_and(|path| {
                    let path = components(path, &self.project);
                    self.read_only.iter().any(|root| inside(&path, root))
                });
                if from_runtime {
                    Ok(())
                } else {
                    refuse(RefusalKind::NativeCode, call)
                }
            }
            Access::File { call, path, write } => {
                let path = components(path, &self.project);
                if !write {
                    let readable = inside(&path, &self.project)
                        || self.read_only.iter().any(|root| inside(&path, root));
                    return if readable {
                        Ok(())
                    } else {
                        refuse(RefusalKind::OutsideProject, call)
                    };
                }
                if !inside(&path, &self.project) {
                    return refuse(RefusalKind::OutsideProject, call);
                }
                let in_cell_folder = self.writable.iter().any(|root| inside(&path, root));
                if in_cell_folder && !is_signex_document(&path) {
                    Ok(())
                } else {
                    refuse(RefusalKind::WriteNotAllowed, call)
                }
            }
        }
    }

    /// Allow or refuse the audit event `event` with its arguments as text;
    /// an event the sandbox has no rule for is allowed. An event on two
    /// paths (`os.rename`) is checked on both.
    pub fn check_event(&self, event: &str, args: &[String]) -> Result<(), Refusal> {
        if let Some(access) = classify(event, args) {
            self.check(&access)?;
        }
        if let Some(&(_, _, write)) = TWO_PATH_EVENTS.iter().find(|(name, ..)| *name == event)
            && let Some(path) = args.get(1).filter(|path| !is_descriptor(path))
        {
            self.check(&Access::File {
                call: event.to_string(),
                path: path.clone(),
                write,
            })?;
        }
        Ok(())
    }
}

/// The access a Python audit event `event` with `args` stands for, if the
/// sandbox rules on it. For an event on two paths this is the first.
pub fn classify(event: &str, args: &[String]) -> Option<Access> {
    let call = event.to_string();
    let named = |prefixes: &[&str]| prefixes.iter().any(|prefix| event.starts_with(prefix));
    if named(&PROGRAM_EVENTS) {
        return Some(Access::StartProgram { call });
    }
    if named(&NETWORK_EVENTS) {
        return Some(Access::Network { call });
    }
    if named(&NATIVE_EVENTS) {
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

fn is_descriptor(path: &str) -> bool {
    path.parse::<i64>().is_ok()
}

fn inside(path: &[String], root: &[String]) -> bool {
    !root.is_empty() && path.starts_with(root)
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

/// Whether the last component of `path` is a Signex document: its
/// extension starts with `snx`, in any case. Trailing dots and spaces are
/// dropped first, as Windows drops them when it opens the file, and an
/// NTFS stream (`x.snxsch:s`) still names the file.
fn is_signex_document(path: &[String]) -> bool {
    let Some(name) = path.last() else {
        return false;
    };
    let name = name.trim_end_matches(['.', ' ']);
    let name = name.split(':').next().unwrap_or(name);
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        extension
            .to_ascii_lowercase()
            .starts_with(SIGNEX_EXTENSION_PREFIX)
    })
}

/// Whether the absolute path `path` is `folder` or lies inside it, by the
/// rules the sandbox reads paths with.
pub fn is_inside(path: &str, folder: &str) -> bool {
    inside(&components(path, &[]), &components(folder, &[]))
}

/// `path` as its folder names, with `.` and `..` applied, a Windows drive
/// letter kept in lower case, `\` read as `/` and the verbatim prefixes
/// (`\\?\C:\`, `\\?\UNC\server\share`) read as the plain form. A relative
/// path is taken from `base`.
fn components(path: &str, base: &[String]) -> Vec<String> {
    let path = plain_form(&path.replace('\\', "/"));
    let absolute = path.starts_with('/') || has_drive(&path);
    let mut parts: Vec<String> = if absolute { Vec::new() } else { base.to_vec() };
    for (index, part) in path.split('/').enumerate() {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            drive if index == 0 && has_drive(drive) => parts.push(drive.to_ascii_lowercase()),
            other => parts.push(other.to_string()),
        }
    }
    parts
}

/// `//?/C:/x` as `C:/x` and `//?/UNC/server/share` as `//server/share`
/// (also with `//./`); any other path as it is.
fn plain_form(path: &str) -> String {
    let rest = path
        .strip_prefix("//?/")
        .or_else(|| path.strip_prefix("//./"));
    match rest {
        Some(rest) => match rest.get(..4) {
            Some(unc) if unc.eq_ignore_ascii_case("unc/") => format!("//{}", &rest[4..]),
            _ => rest.to_string(),
        },
        None => path.to_string(),
    }
}

fn has_drive(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

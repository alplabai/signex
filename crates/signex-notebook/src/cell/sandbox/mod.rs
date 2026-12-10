//! What a cell may do (mockup row 200; DECISIONS 2026-11-27, Q64 and Q65):
//! read files inside its project and the runtime's own library, write only
//! under `notebook/` and `.signex/cells/` and never a Signex document, and
//! nothing else of the machine. Starting a program, opening a network
//! connection, loading native code, making a link, holding a folder
//! handle and opening a file outside the project are refused with a
//! `PermissionError` and one plain sentence; only that cell fails.
//!
//! The runtime reports each attempt as a Python audit event
//! ([`SandboxPolicy::check_raw_event`]); this module decides, and is the
//! only place that does. The audit hook is one layer: the worker process
//! and its OS confinement are the others (`docs/NOTEBOOK_CELLS.md`,
//! "Security boundary").

mod events;
mod paths;

use serde::{Deserialize, Serialize};

pub use events::{
    MAX_CELL_THREADS, OWNER_RWX, SIGNAL_OWNER_FCNTL, SIGNAL_OWNER_IOCTL, THREAD_EVENT, classify,
    is_native_file, may_start_thread, path_positions, rules_on,
};
pub use paths::{FileProbe, UNREADABLE};

use events::{TWO_PATH_EVENTS, is_descriptor, refused_outright, writes_at};
use paths::{components, inside, is_signex_document, split_name};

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
    /// `os.symlink`, `os.link`, `_winapi.CreateJunction`.
    MakeLink,
    /// `os.chdir`, a `dir_fd`, or `open` of a folder: a handle the kernel
    /// resolves paths from, past the rules.
    FolderHandle,
    /// A module that opens files through its own layer: `_winapi`,
    /// `sqlite3`, `dbm`.
    UncheckedRoute,
    /// `os.kill`, `os.killpg`, `signal.pthread_kill`, `resource.prlimit`,
    /// an `fcntl` or `ioctl` that hands a file's signals to a process:
    /// signalling or limiting a process, the app's included.
    OtherProcess,
    /// A thread past [`MAX_CELL_THREADS`].
    TooManyThreads,
    /// `os.rename` or `shutil.move` of a folder.
    MoveFolder,
    /// `os.chmod`, or `os.mkdir` of a folder its owner cannot list, write
    /// and enter (which would hide its files from the sweep and the quota).
    Mode,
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
                "cells can write only under notebook/cell-output/ and .signex/cells/, never a Signex document"
            }
            RefusalKind::NativeCode => "cells cannot load native code",
            RefusalKind::MakeLink => "cells cannot make links",
            RefusalKind::FolderHandle => {
                "cells cannot change the working folder or open a folder as a file"
            }
            RefusalKind::UncheckedRoute => {
                "cells cannot open files through _winapi, sqlite3 or dbm"
            }
            RefusalKind::OtherProcess => "cells cannot signal or limit a process",
            RefusalKind::TooManyThreads => "a cell cannot start more than 64 threads",
            RefusalKind::MoveFolder => "cells cannot move or rename a folder",
            RefusalKind::Mode => {
                "cells cannot change a mode or make a folder they cannot read, write and enter"
            }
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
     only under notebook/cell-output/ and .signex/cells/, never a Signex document. They \
     cannot start \
     programs (subprocess, os.system), open network connections, load native code \
     (ctypes, cffi), make links, or open files outside the project folder.";

/// The folder in `notebook/` a cell writes its output files in: the rest of
/// `notebook/` (the notebook, its chapters and attachments, helper `.py`
/// files) is read only to cells (Caner, 2026-11-28).
pub const CELL_OUTPUT_DIR: &str = "notebook/cell-output";

/// The folders inside the project a cell may write in (Q64, narrowed by
/// Caner, 2026-11-28).
pub const CELL_WRITE_FOLDERS: [&str; 2] = [CELL_OUTPUT_DIR, ".signex/cells"];

/// Every Signex document's extension starts with this (`.snxsch`,
/// `.snxprj`, `.snxnbk`, ...); a cell never writes one.
const SIGNEX_EXTENSION_PREFIX: &str = "snx";

/// Whether the last part of a path, `name`, names a Signex document: the
/// sandbox's own reading, which the sweep after a run uses as well.
pub fn names_signex_document(name: &str) -> bool {
    paths::names_document(name, SIGNEX_EXTENSION_PREFIX)
}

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

/// A folder of the policy as its components; a form that is outside
/// every folder gives none, so nothing is inside it.
fn root_components(path: &str, base: &[String]) -> Vec<String> {
    components(path, base).unwrap_or_default()
}

impl SandboxPolicy {
    /// The policy of a cell in the project at `project_root`, an absolute
    /// path. The runtime hands over paths with links resolved; a relative
    /// path is taken from the project folder, where a cell runs and stays
    /// (`os.chdir` is refused).
    pub fn new(project_root: &str) -> Self {
        let project = root_components(project_root, &[]);
        let writable = CELL_WRITE_FOLDERS
            .iter()
            .map(|folder| root_components(folder, &project))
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
        self.read_only.push(root_components(folder, &[]));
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

    /// The text `path` reads as from the project folder; `None` for a
    /// form outside every folder.
    fn parts(&self, path: &str) -> Option<Vec<String>> {
        components(path, &self.project)
    }

    fn in_some_root(&self, path: &[String]) -> bool {
        inside(path, &self.project) || self.read_only.iter().any(|root| inside(path, root))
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
                let from_runtime = path
                    .as_deref()
                    .and_then(|path| self.parts(path))
                    .is_some_and(|path| self.read_only.iter().any(|root| inside(&path, root)));
                if from_runtime {
                    Ok(())
                } else {
                    refuse(RefusalKind::NativeCode, call)
                }
            }
            Access::File { call, path, write } => {
                let Some(path) = self.parts(path) else {
                    return refuse(RefusalKind::OutsideProject, call);
                };
                if !write {
                    return if self.in_some_root(&path) {
                        Ok(())
                    } else {
                        refuse(RefusalKind::OutsideProject, call)
                    };
                }
                if !inside(&path, &self.project) {
                    return refuse(RefusalKind::OutsideProject, call);
                }
                let in_cell_folder = self.writable.iter().any(|root| inside(&path, root));
                // Any part inside the project: a file in a `*.snxlib/` folder
                // is a Signex document's too.
                let parts = &path[self.project.len()..];
                if in_cell_folder && !is_signex_document(parts, SIGNEX_EXTENSION_PREFIX) {
                    Ok(())
                } else {
                    refuse(RefusalKind::WriteNotAllowed, call)
                }
            }
        }
    }

    /// Allow or refuse the audit event `event` with its arguments as text,
    /// its paths already resolved; an event the sandbox has no rule for is
    /// allowed. An event on two paths (`os.rename`) is checked on both.
    pub fn check_event(&self, event: &str, args: &[String]) -> Result<(), Refusal> {
        if let Some(kind) = refused_outright(event, args) {
            return Err(Refusal {
                kind,
                call: event.to_string(),
            });
        }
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

    /// [`Self::check_event`] for the event as the runtime saw it: what is
    /// refused outright is refused before any path is looked at; each path
    /// argument is then [resolved](Self::resolve) through `probe`, and
    /// `open` of a folder is refused (a folder handle).
    pub fn check_raw_event(
        &self,
        event: &str,
        args: &[String],
        probe: &dyn FileProbe,
    ) -> Result<(), Refusal> {
        if let Some(kind) = refused_outright(event, args) {
            return Err(Refusal {
                kind,
                call: event.to_string(),
            });
        }
        let mut resolved = args.to_vec();
        for &index in path_positions(event) {
            let Some(arg) = args.get(index) else {
                continue;
            };
            if arg == "None" || is_descriptor(arg) {
                continue;
            }
            let write = writes_at(event, args, index);
            let real = self.resolve(arg, write, probe);
            // An import's file is only judged as native code or not; a path
            // decided outside keeps its text, which is outside too.
            resolved[index] = if event == "import" && real == UNREADABLE {
                arg.clone()
            } else {
                real
            };
        }
        let opened = resolved
            .first()
            .filter(|path| event == "open" && path.as_str() != "None" && !is_descriptor(path));
        if let Some(path) = opened
            && path != UNREADABLE
            && probe.is_folder(path)
        {
            return Err(Refusal {
                kind: RefusalKind::FolderHandle,
                call: event.to_string(),
            });
        }
        // Moving a folder moves every file in it, the person's chapters
        // included, to paths the app does not know (review 4, major 5).
        let moved_folder = (event == "os.rename" || event == "shutil.move")
            && resolved
                .first()
                .is_some_and(|path| path != UNREADABLE && probe.is_folder(path));
        if moved_folder {
            return Err(Refusal {
                kind: RefusalKind::MoveFolder,
                call: event.to_string(),
            });
        }
        self.check_event(event, &resolved)
    }

    /// `path` as the sandbox checks it. Decided by its text first, with no
    /// filesystem call: a form outside every folder, or a path outside the
    /// project and every read-only folder, is [`UNREADABLE`]. A path
    /// inside one is resolved through `probe`, links and all; one not
    /// there yet has its folder resolved. A `write` whose folder does not
    /// resolve is [`UNREADABLE`].
    pub fn resolve(&self, path: &str, write: bool, probe: &dyn FileProbe) -> String {
        let Some(parts) = self.parts(path) else {
            return UNREADABLE.to_string();
        };
        if !self.in_some_root(&parts) {
            return UNREADABLE.to_string();
        }
        let raw = if is_absolute(path) {
            path.to_string()
        } else {
            join(&self.roots.project, path)
        };
        if let Some(real) = probe.canonical(&raw) {
            return real;
        }
        let parent = split_name(&raw)
            .and_then(|(folder, name)| probe.canonical(folder).map(|real| (real, name)));
        match parent {
            Some((real, name)) => join(&real, name),
            None if write => UNREADABLE.to_string(),
            None => raw,
        }
    }
}

/// Whether `path` is absolute: from `/`, a drive's root or a share.
fn is_absolute(path: &str) -> bool {
    let slashed = path.replace('\\', "/");
    let bytes = slashed.as_bytes();
    slashed.starts_with('/')
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'/')
}

/// Whether the absolute path `path` is `folder` or lies inside it, by the
/// rules the sandbox reads paths with.
pub fn is_inside(path: &str, folder: &str) -> bool {
    match (components(path, &[]), components(folder, &[])) {
        (Some(path), Some(folder)) => inside(&path, &folder),
        _ => false,
    }
}

/// `relative` under `folder`, with the folder's own separator: a Windows
/// verbatim path (`\\?\C:\x`) takes no `/`.
fn join(folder: &str, relative: &str) -> String {
    let folder = folder.trim_end_matches(['/', '\\']);
    if folder.contains('\\') {
        format!("{folder}\\{}", relative.replace('/', "\\"))
    } else {
        format!("{folder}/{relative}")
    }
}

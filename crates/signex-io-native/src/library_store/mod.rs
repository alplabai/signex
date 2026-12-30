//! `NativeLibraryStore`: the `LibraryStore` port over the library adapters of
//! `signex-library`. It keeps the open libraries and the server sessions of
//! their edit locks. A request runs to its end inside the call, on the
//! runner's worker.

mod change;
mod open;
mod row_locks;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, TryLockError};

use signex_io::{EffectScope, Reply, StoreKey};
use signex_library::adapters::database::DatabaseAdapter;
use signex_library::ports::{
    LibraryAnswer, LibraryOutcome, LibraryQuestion, LibraryRequest, LibraryStore, MountAccess,
    MountedLibrary, answers,
};
use signex_library::{LibraryAdapter, LibraryError, LibraryProvenance, LocalGitAdapter};

use crate::scoped_fs::path_of;
pub use open::{open_library, open_server};
use row_locks::{LockOwner, RowLocks};

/// A library as the host opened it.
pub enum OpenedLibrary {
    /// Kept in files, with the provenance its file held at the open.
    Local {
        library: Box<dyn LibraryAdapter>,
        provenance: LibraryProvenance,
    },
    Server(Arc<DatabaseAdapter>),
}

impl From<LocalGitAdapter> for OpenedLibrary {
    fn from(local: LocalGitAdapter) -> Self {
        Self::Local {
            provenance: local.provenance(),
            library: Box::new(local),
        }
    }
}

/// How the host opens a library: which library server it trusts, and with
/// whose token, is the host's to say.
pub trait LibraryOpener: Send + Sync {
    /// Open the library whose `.snxlib` file is at `path`.
    ///
    /// # Errors
    ///
    /// Why it did not open.
    fn open(&self, path: &Path, access: MountAccess) -> Result<OpenedLibrary, LibraryError>;
}

/// The libraries one host has open, by their `.snxlib` file.
pub struct NativeLibraryStore {
    opener: Box<dyn LibraryOpener>,
    mounted: Mutex<HashMap<PathBuf, Arc<Mounted>>>,
}

impl NativeLibraryStore {
    pub fn new(opener: Box<dyn LibraryOpener>) -> Self {
        Self {
            opener,
            mounted: Mutex::default(),
        }
    }

    fn answer(&self, scope: &EffectScope, request: LibraryRequest) -> LibraryOutcome {
        let writes = request.writes();
        if let Some(outside) = (request.keys().into_iter()).find(|key| !reaches(scope, key, writes))
        {
            return Err(LibraryError::Unauthorized(format!(
                "{outside} lies outside what this request may reach"
            )));
        }
        match request {
            LibraryRequest::Mount { library, access } => self.mount(&file_of(&library)?, access),
            LibraryRequest::Release { library } => self.release(&file_of(&library)?),
            LibraryRequest::Read { library, questions } => {
                let mounted = self.mounted(&file_of(&library)?)?;
                let answers = mounted.with(|library| answers(library, &questions));
                Ok(LibraryAnswer::Read(answers))
            }
            LibraryRequest::ReadOnce { library, questions } => {
                self.read_once(&file_of(&library)?, &questions)
            }
            LibraryRequest::Write {
                library,
                change,
                message,
            } => {
                let mounted = self.mounted(&file_of(&library)?)?;
                change::write(&mounted, change, &message)
            }
            LibraryRequest::Relocate { from, to } => {
                self.relocate(&file_of(&from)?, &file_of(&to)?)
            }
            LibraryRequest::Lock { library, ask } => {
                let mounted = self.mounted(&file_of(&library)?)?;
                let Backing::Server(server) = &mounted.backing else {
                    return Err(LibraryError::Backend(
                        "a library kept in files has no row locks".into(),
                    ));
                };
                let asked_by = LockOwner::of(scope);
                (mounted.locks.answer(server, &asked_by, ask)).map(LibraryAnswer::Lock)
            }
        }
    }

    fn open_libraries(&self) -> MutexGuard<'_, HashMap<PathBuf, Arc<Mounted>>> {
        self.mounted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn mounted(&self, file: &Path) -> Result<Arc<Mounted>, LibraryError> {
        let found = self.open_libraries().get(file).cloned();
        found.ok_or_else(|| not_open(file))
    }

    fn mount(&self, file: &Path, access: MountAccess) -> LibraryOutcome {
        if let Ok(open) = self.mounted(file) {
            return open.mounted_as(file, access);
        }
        // Opened with no lock held: a server may take long to answer.
        let opened = Arc::new(Mounted {
            access,
            backing: self.opener.open(file, access)?.into(),
            locks: RowLocks::default(),
        });
        // One opened there meanwhile stays, and this one is dropped.
        let mounted = Arc::clone(
            self.open_libraries()
                .entry(file.to_path_buf())
                .or_insert(opened),
        );
        mounted.mounted_as(file, access)
    }

    /// Read the library's own files, past the open libraries.
    fn read_once(&self, file: &Path, questions: &[LibraryQuestion]) -> LibraryOutcome {
        match (self.opener).open(file, MountAccess::ReadOnlyWithoutHistory)? {
            OpenedLibrary::Local { library, .. } => {
                Ok(LibraryAnswer::Read(answers(&*library, questions)))
            }
            OpenedLibrary::Server(_) => Err(LibraryError::InvalidData(format!(
                "{} lives on a library server and has no files to read; open it first",
                file.display()
            ))),
        }
    }

    fn release(&self, file: &Path) -> LibraryOutcome {
        let closed = self.open_libraries().remove(file);
        let closed = closed.ok_or_else(|| not_open(file))?;
        Ok(LibraryAnswer::Released {
            held_back: closed.with(|library| library.take_held_back_files()),
        })
    }

    /// The library is under both names while it moves, and the table is free:
    /// a request on it waits for the move, one on another library does not.
    fn relocate(&self, from: &Path, to: &Path) -> LibraryOutcome {
        let mounted = self.hold_name(from, to)?;
        let moved = mounted.relocate(from, to);
        let mut open = self.open_libraries();
        let is_still_open = open.contains_key(from);
        if moved.is_ok() {
            open.remove(from);
        }
        // Closed while it moved: it is closed under the new name too.
        if moved.is_err() || !is_still_open {
            open.remove(to);
        }
        moved.map(|()| LibraryAnswer::Relocated)
    }

    /// Put the library open at `from` under the name `to` as well.
    fn hold_name(&self, from: &Path, to: &Path) -> Result<Arc<Mounted>, LibraryError> {
        let mut open = self.open_libraries();
        if open.contains_key(to) {
            return Err(LibraryError::Conflict(format!(
                "library at {} is already mounted",
                to.display()
            )));
        }
        let mounted = open.get(from).cloned().ok_or_else(|| not_open(from))?;
        open.insert(to.to_path_buf(), Arc::clone(&mounted));
        Ok(mounted)
    }
}

impl LibraryStore for NativeLibraryStore {
    fn run(&self, scope: &EffectScope, request: LibraryRequest, reply: Reply<LibraryOutcome>) {
        reply.send(self.answer(scope, request));
    }
}

/// One open library.
struct Mounted {
    access: MountAccess,
    backing: Backing,
    locks: RowLocks,
}

enum Backing {
    Local {
        /// Behind a lock only a relocation takes for writing.
        library: RwLock<Box<dyn LibraryAdapter>>,
        provenance: LibraryProvenance,
    },
    Server(Arc<DatabaseAdapter>),
}

impl From<OpenedLibrary> for Backing {
    fn from(opened: OpenedLibrary) -> Self {
        match opened {
            OpenedLibrary::Local {
                library,
                provenance,
            } => Self::Local {
                library: RwLock::new(library),
                provenance,
            },
            OpenedLibrary::Server(server) => Self::Server(server),
        }
    }
}

impl Mounted {
    fn with<T>(&self, run: impl FnOnce(&dyn LibraryAdapter) -> T) -> T {
        match &self.backing {
            Backing::Local { library, .. } => {
                let library = library.read().unwrap_or_else(PoisonError::into_inner);
                run(&**library)
            }
            Backing::Server(server) => run(&**server),
        }
    }

    /// The answer to a mount of this library, open at `file`, as `access`.
    fn mounted_as(&self, file: &Path, access: MountAccess) -> LibraryOutcome {
        if self.access == access {
            return Ok(self.describe());
        }
        Err(LibraryError::Conflict(format!(
            "library at {} is already open another way; close it first",
            file.display()
        )))
    }

    fn describe(&self) -> LibraryAnswer {
        let provenance = match &self.backing {
            Backing::Local { provenance, .. } => provenance.clone(),
            // A server library records none: it has no repository or remote.
            Backing::Server(_) => LibraryProvenance::default(),
        };
        self.with(|library| {
            LibraryAnswer::Mounted(Box::new(MountedLibrary {
                manifest: library.manifest().clone(),
                folder: library.root_dir().map(Path::to_path_buf),
                provenance,
                read_only: self.access != MountAccess::ReadWrite,
                on_server: matches!(self.backing, Backing::Server(_)),
            }))
        })
    }

    /// Refuse any write to a library opened read-only.
    fn may_write(&self) -> Result<(), LibraryError> {
        if self.access == MountAccess::ReadWrite {
            return Ok(());
        }
        Err(LibraryError::ReadOnly {
            library: self.with(|library| library.manifest().library.name.clone()),
        })
    }

    fn relocate(&self, from: &Path, to: &Path) -> Result<(), LibraryError> {
        self.may_write()?;
        let Backing::Local { library, .. } = &self.backing else {
            return Err(LibraryError::Backend(
                "a library on a server cannot follow a renamed file; open it again".into(),
            ));
        };
        // Never waits: a read still running is told of, not waited for.
        let mut library = match library.try_write() {
            Ok(library) => library,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return Err(LibraryError::Conflict(format!(
                    "library at {} is being read; try again in a moment",
                    from.display()
                )));
            }
        };
        library.relocate_library_file(to)
    }
}

/// Whether `scope` may reach `key`. A library's key stands for its file and
/// the folder it lies in, which the library adapter keeps its writes to.
pub(crate) fn reaches(scope: &EffectScope, key: &StoreKey, writes: bool) -> bool {
    let confine = scope.confine();
    let roots = if writes {
        confine.write()
    } else {
        confine.read()
    };
    roots.iter().any(|root| key.starts_with(root))
}

/// The `.snxlib` file `library` names.
pub(crate) fn file_of(library: &StoreKey) -> Result<PathBuf, LibraryError> {
    path_of(library).ok_or_else(|| {
        LibraryError::NotFound(format!(
            "{library} is not a path this computer can hold a library at"
        ))
    })
}

fn not_open(file: &Path) -> LibraryError {
    LibraryError::NotFound(format!("no library is open at {}", file.display()))
}

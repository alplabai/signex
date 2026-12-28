//! `NativeLibraryStore`: the `LibraryStore` port over the library adapters of
//! `signex-library`. It keeps the open libraries and the server sessions of
//! their edit locks. A request runs to its end inside the call, on the
//! runner's worker.

mod change;
mod question;
mod row_locks;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, TryLockError};

use signex_io::{EffectScope, Reply, StoreKey};
use signex_library::adapters::database::DatabaseAdapter;
use signex_library::ports::{
    LibraryAnswer, LibraryOutcome, LibraryRequest, LibraryStore, MountAccess, MountedLibrary,
};
use signex_library::{LibraryAdapter, LibraryError, LibraryProvenance, LocalGitAdapter};

use crate::scoped_fs::path_of;
use row_locks::RowLocks;

/// A library as the host opened it.
pub enum OpenedLibrary {
    Local(Box<LocalGitAdapter>),
    Server(Arc<DatabaseAdapter>),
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
                let answers = mounted.with(|library| {
                    let asked = questions.iter();
                    asked.map(|asked| question::ask(library, asked)).collect()
                });
                Ok(LibraryAnswer::Read(answers))
            }
            LibraryRequest::Write {
                library,
                change,
                message,
            } => {
                let mounted = self.mounted(&file_of(&library)?)?;
                change::write(&mounted, change, &message)
            }
            LibraryRequest::Relocate { from, to } => self.relocate(&file_of(&from)?, file_of(&to)?),
            LibraryRequest::Lock { library, ask } => {
                let mounted = self.mounted(&file_of(&library)?)?;
                let Backing::Server(server) = &mounted.backing else {
                    return Err(LibraryError::Backend(
                        "a library kept in files has no row locks".into(),
                    ));
                };
                (mounted.locks.answer(server, ask)).map(LibraryAnswer::Lock)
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
        let open = self.mounted(file).ok();
        if let Some(open) = open.filter(|open| open.access == access) {
            return Ok(open.describe());
        }
        // Opened with no lock held: a server may take long to answer.
        let mounted = Arc::new(Mounted {
            access,
            backing: self.opener.open(file, access)?.into(),
            locks: RowLocks::default(),
        });
        let answer = mounted.describe();
        self.open_libraries().insert(file.to_path_buf(), mounted);
        Ok(answer)
    }

    fn release(&self, file: &Path) -> LibraryOutcome {
        let closed = self.open_libraries().remove(file);
        let closed = closed.ok_or_else(|| not_open(file))?;
        Ok(LibraryAnswer::Released {
            held_back: closed.with(|library| library.take_held_back_files()),
        })
    }

    fn relocate(&self, from: &Path, to: PathBuf) -> LibraryOutcome {
        let mut open = self.open_libraries();
        if open.contains_key(&to) {
            return Err(LibraryError::Conflict(format!(
                "library at {} is already mounted",
                to.display()
            )));
        }
        let mounted = open.get(from).cloned().ok_or_else(|| not_open(from))?;
        mounted.relocate(from, &to)?;
        open.remove(from);
        open.insert(to, mounted);
        Ok(LibraryAnswer::Relocated)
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
    /// Behind a lock only a relocation takes for writing.
    Local(RwLock<Box<LocalGitAdapter>>),
    Server(Arc<DatabaseAdapter>),
}

impl From<OpenedLibrary> for Backing {
    fn from(opened: OpenedLibrary) -> Self {
        match opened {
            OpenedLibrary::Local(local) => Self::Local(RwLock::new(local)),
            OpenedLibrary::Server(server) => Self::Server(server),
        }
    }
}

impl Mounted {
    fn with<T>(&self, run: impl FnOnce(&dyn LibraryAdapter) -> T) -> T {
        match &self.backing {
            Backing::Local(local) => {
                let local = local.read().unwrap_or_else(PoisonError::into_inner);
                run(&**local)
            }
            Backing::Server(server) => run(&**server),
        }
    }

    fn describe(&self) -> LibraryAnswer {
        let provenance = match &self.backing {
            Backing::Local(local) => {
                let local = local.read().unwrap_or_else(PoisonError::into_inner);
                local.provenance()
            }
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
        let Backing::Local(local) = &self.backing else {
            return Err(LibraryError::Backend(
                "a library on a server cannot follow a renamed file; open it again".into(),
            ));
        };
        // Never waits: a read still running is told of, not waited for.
        let mut local = match local.try_write() {
            Ok(local) => local,
            Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return Err(LibraryError::Conflict(format!(
                    "library at {} is being read; try again in a moment",
                    from.display()
                )));
            }
        };
        local.relocate_library_file(to)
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

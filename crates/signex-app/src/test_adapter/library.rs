//! Libraries for a test: the store of an app no configurator set up, the
//! person who opens them, and a stub the next mount opens instead of a file.

use std::cell::RefCell;
use std::path::Path;
use std::sync::Arc;

use signex_commands::admission::Subject;
use signex_commands::capability::Capability;
#[cfg(test)]
use signex_library::adapters::database::DatabaseAdapter;
use signex_library::ports::{LibraryChange, LibraryQuestion, LibraryReply, LibraryWritten};
use signex_library::{
    ClassEntry, CommitOutcome, ComponentRow, LibraryAdapter, LibraryError, PrimitiveRef, RowId,
    Symbol,
};
use uuid::Uuid;

use crate::app::core::ports::admission::{Admission, Admitted, EffectTarget};
use crate::app::core::ports::effect::InstalledPorts;
use crate::app::root_binding::folder_key;
use crate::library::access::{LibraryAccess, LibraryAsker};
use crate::library::state::LibraryState;

/// What a mount opens instead of the file it names.
pub(crate) enum StubLibrary {
    Local(Box<dyn LibraryAdapter>),
    #[cfg(test)]
    Server(Arc<DatabaseAdapter>),
}

thread_local! {
    static NEXT: RefCell<Option<StubLibrary>> = const { RefCell::new(None) };
}

/// Run `mount` with `stub` as what the library it opens on this thread is.
pub(crate) fn opening<T>(stub: StubLibrary, mount: impl FnOnce() -> T) -> T {
    NEXT.set(Some(stub));
    let mounted = mount();
    NEXT.take();
    mounted
}

/// The stub the open on this thread takes, if a test left one.
pub(crate) fn next_stub() -> Option<StubLibrary> {
    NEXT.take()
}

/// The ports the libraries of an app no configurator set up are reached
/// through.
pub(crate) fn library_ports() -> Arc<InstalledPorts> {
    let ports = InstalledPorts::install(crate::configure::native::headless_ports());
    Arc::new(ports.expect("the native set has every required port"))
}

/// Run `ask` as the person of a desktop app with no project open.
pub(crate) fn as_person<T>(ask: impl FnOnce(&LibraryAsker<'_>) -> T) -> T {
    let (admission, person) = crate::app::desktop_admission();
    ask(&LibraryAsker::new(&admission, &[], Subject::person(person)))
}

/// An open library as a test reads and writes it beside the app: through the
/// same store, so the library sees each change as one of its own.
pub struct StoredLibrary(LibraryAccess);

impl StoredLibrary {
    fn change(&self, change: LibraryChange, message: &str) -> Result<LibraryWritten, LibraryError> {
        let (admission, person) = crate::app::desktop_admission();
        let save = admission
            .admit_library_save(&Subject::person(person), self.0.key().clone())
            .map_err(|refused| LibraryError::Unauthorized(refused.to_string()))?;
        self.0.change_under(&save, change, message)
    }

    fn commit(&self, change: LibraryChange, message: &str) -> Result<CommitOutcome, LibraryError> {
        match self.change(change, message)? {
            LibraryWritten::Committed(outcome) => Ok(outcome),
            other => panic!("a commit answered {other:?}"),
        }
    }

    pub fn read_row(&self, table: &str, row: RowId) -> Result<ComponentRow, LibraryError> {
        self.0.read_row(table, row)
    }

    pub fn read_table(&self, table: &str) -> Result<Vec<ComponentRow>, LibraryError> {
        let asked = vec![LibraryQuestion::Table(table.to_owned())];
        match self.0.ask(asked)?.pop() {
            Some(Ok(LibraryReply::Table(rows))) => Ok(rows),
            Some(Err(error)) => Err(error),
            other => panic!("a table read answered {other:?}"),
        }
    }

    pub fn library_classes(&self) -> Vec<ClassEntry> {
        self.0.library_classes().expect("the classes are answered")
    }

    pub fn insert_row(
        &self,
        table: &str,
        row: ComponentRow,
        message: &str,
    ) -> Result<(), LibraryError> {
        let (table, row) = (table.to_owned(), Box::new(row));
        self.change(LibraryChange::InsertRow { table, row }, message)
            .map(drop)
    }

    pub fn update_row(
        &self,
        table: &str,
        row: ComponentRow,
        message: &str,
    ) -> Result<(), LibraryError> {
        let change = LibraryChange::UpdateRow {
            table: table.to_owned(),
            row: Box::new(row),
            assets: Vec::new(),
        };
        self.change(change, message).map(drop)
    }

    pub fn create_empty_table(&self, table: &str, message: &str) -> Result<(), LibraryError> {
        self.change(LibraryChange::CreateTable(table.to_owned()), message)
            .map(drop)
    }

    pub fn save_symbol(&self, symbol: Symbol, message: &str) -> Result<(), LibraryError> {
        self.change(LibraryChange::SaveSymbol(Box::new(symbol)), message)
            .map(drop)
    }

    pub fn commit_external_change(
        &self,
        file: &Path,
        message: &str,
    ) -> Result<CommitOutcome, LibraryError> {
        self.commit(LibraryChange::CommitFile(file.to_path_buf()), message)
    }

    pub fn commit_pending(&self, message: &str) -> Result<CommitOutcome, LibraryError> {
        self.commit(LibraryChange::CommitPending, message)
    }
}

impl LibraryState {
    /// The open library `library_id`, for a test to read or write.
    pub fn stored(&self, library_id: Uuid) -> Option<StoredLibrary> {
        as_person(|person| self.mounts.access(library_id, person)).map(StoredLibrary)
    }

    /// The symbol `r` names in the open libraries.
    pub fn stored_symbol(&self, r: &PrimitiveRef) -> Result<Option<Symbol>, LibraryError> {
        as_person(|person| self.shared_resolver(person)).resolve_symbol(r)
    }

    /// Whether the store answers for a library open at `path`, by the name a
    /// library at `path` is opened under now.
    pub fn is_mounted_at(&self, path: &Path) -> bool {
        let access = as_person(|person| self.mounts.access_to_open(path, person));
        access.is_ok_and(|library| library.list_tables().is_ok())
    }

    /// Close `library_id` in the store and leave it listed as open.
    pub fn unmount(&mut self, library_id: Uuid) {
        as_person(|person| self.mounts.close(library_id, person));
    }

    /// Ask the store what no commit of an open library holds, as a finished
    /// write does: for a test that wrote through [`StoredLibrary`].
    pub fn ask_uncommitted(&mut self) {
        for (library_id, library) in as_person(|person| self.accesses(person)) {
            let commits = library.commit_state().expect("the store answers");
            self.mounts.note_commits(library_id, commits);
        }
        self.sync_uncommitted();
    }
}

/// Every file under `dir`, with its bytes.
#[cfg(test)]
pub(crate) fn bytes_under(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let bytes = std::fs::read(&path).expect("a file");
                files.insert(path, bytes);
            }
        }
    }
    files
}

/// The stamp a rename of `old` to `new` is admitted with, for the folder that
/// holds both.
pub(crate) fn rename_stamp(old: &Path, new: &Path) -> Result<Admitted, LibraryError> {
    let folder = (old.ancestors().skip(1).find(|dir| new.starts_with(dir)))
        .and_then(folder_key)
        .ok_or_else(|| LibraryError::Backend(format!("{} has no folder", old.display())))?;
    let (admission, person): (Admission, _) = crate::app::desktop_admission();
    let save = admission
        .admit_library_save(&Subject::person(person), folder.clone())
        .map_err(|refused| LibraryError::Unauthorized(refused.to_string()))?;
    Ok(Admitted::for_effect_tests(
        save.scope().clone(),
        Capability::Save,
        EffectTarget::Under(folder),
    ))
}

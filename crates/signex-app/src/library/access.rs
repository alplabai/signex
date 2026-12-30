//! Open libraries through the `LibraryStore` port (ADR-0006, port table,
//! S-L).
//!
//! The adapter of an open library stays inside the store. The app keeps a
//! [`LibraryHandle`] of each: the key it was opened under and what was read
//! of it at the open. Whatever needs the library itself is made a
//! [`LibraryAccess`] on the update thread, for one job and the one subject
//! that asked for it, and drops it with the job. Its methods wait for the
//! store's answer on the calling thread, as the adapter's own did. What a
//! write and an edit lock add is in [`writing`].

mod writing;

pub(crate) use writing::OpenAt;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use signex_commands::admission::Subject;
use signex_io::StoreKey;
use signex_library::manifest::{LibraryMode, WorkflowMode};
use signex_library::ports::{
    LibraryAnswer, LibraryOutcome, LibraryQuestion, LibraryReply, LibraryRequest, MountAccess,
    MountedLibrary, RowAt,
};
#[cfg(any(test, feature = "__internal_tests"))]
use signex_library::{
    ClassEntry,
    ports::{LibraryChange, LibraryWritten},
};
use signex_library::{
    ComponentRow, Footprint, LibraryError, Manifest, RowId, SimModel, Symbol, UncommittedChanges,
};
use uuid::Uuid;

use super::held_back::log_held_back;
use super::state::{LibraryState, RowDrafts};
use crate::app::core::ports::admission::{Admission, Admitted, NotAdmitted};
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts};
use crate::app::distributor_port::library_key;
use crate::app::root_binding::perform_here;
use crate::app::{LoadedProject, Signex};
use crate::persist::SaveClaim;

/// The ports the library effects go to: the app's own set. Shared, because
/// the mounts of the start are planned before the configurator's ports are
/// there, and run after.
#[derive(Clone, Default)]
pub(crate) struct LibraryPorts(Arc<Mutex<Option<Arc<InstalledPorts>>>>);

impl LibraryPorts {
    fn installed(&self) -> Result<Arc<InstalledPorts>, LibraryError> {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if held.is_none() {
            *held = ports_of_no_configurator();
        }
        (held.clone()).ok_or_else(|| LibraryError::Backend("no library store is installed".into()))
    }

    /// Take `ports` where there are none, or instead of the held ones when
    /// `replace` says no library was opened through them.
    fn hold(&self, ports: &Arc<InstalledPorts>, replace: bool) {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if replace || held.is_none() {
            *held = Some(Arc::clone(ports));
        }
    }

    /// Do `request` under `stamp` and wait for the store's answer.
    fn run(&self, stamp: &Admitted, request: LibraryRequest) -> LibraryOutcome {
        let ports = self.installed()?;
        let issued = Effect::UseLibrary(request)
            .issue(stamp)
            .map_err(|refused| LibraryError::Unauthorized(refused.to_string()))?;
        match perform_here(&ports, issued) {
            Ok(EffectResult::LibraryAnswered(outcome)) => outcome,
            Ok(EffectResult::Unsupported(_)) => Err(LibraryError::Backend(
                "no library store is installed".into(),
            )),
            Ok(_) => Err(other_answer()),
            Err(no_answer) => Err(LibraryError::Backend(no_answer.to_string())),
        }
    }
}

/// An app no configurator set up opens no library, a test's app excepted.
#[cfg(not(any(test, feature = "__internal_tests")))]
const fn ports_of_no_configurator() -> Option<Arc<InstalledPorts>> {
    None
}

#[cfg(any(test, feature = "__internal_tests"))]
fn ports_of_no_configurator() -> Option<Arc<InstalledPorts>> {
    Some(crate::test_adapter::library::library_ports())
}

fn other_answer() -> LibraryError {
    LibraryError::Backend("the library store answered something else".into())
}

/// Who asks for a library, and what names it: made for one request on the
/// update thread, never kept.
pub struct LibraryAsker<'a> {
    admission: &'a Admission,
    projects: &'a [LoadedProject],
    subject: Subject,
}

impl<'a> LibraryAsker<'a> {
    pub(crate) fn new(
        admission: &'a Admission,
        projects: &'a [LoadedProject],
        subject: Subject,
    ) -> Self {
        Self {
            admission,
            projects,
            subject,
        }
    }

    /// The key a library at `path` is opened under now. One already open is
    /// addressed by its handle's key: a project opened since may spell its
    /// folder another way.
    fn key_of(&self, path: &Path) -> Result<StoreKey, LibraryError> {
        library_key(self.projects, path).ok_or_else(|| {
            LibraryError::Backend(format!("{} cannot be named as a store key", path.display()))
        })
    }

    fn stamp(&self, key: &StoreKey) -> Stamp {
        Stamp::own((self.admission).admit_library_read(&self.subject, key.clone()))
    }
}

/// What the requests of one [`LibraryAccess`] go under.
enum Stamp {
    Own(Box<Admitted>),
    /// The one the claim of its write was admitted with.
    Claimed(SaveClaim),
    /// Why there is none: each request is then refused with it.
    Refused(String),
}

impl Stamp {
    fn own(stamp: Result<Admitted, NotAdmitted>) -> Self {
        match stamp {
            Ok(stamp) => Self::Own(Box::new(stamp)),
            Err(refused) => Self::Refused(refused.to_string()),
        }
    }

    fn admitted(&self) -> Result<&Admitted, LibraryError> {
        let stamp = match self {
            Self::Own(stamp) => Some(&**stamp),
            Self::Claimed(claim) => claim.stamp(),
            Self::Refused(why) => return Err(LibraryError::Unauthorized(why.clone())),
        };
        stamp.ok_or_else(|| LibraryError::Unauthorized("the write was not admitted".into()))
    }
}

/// Saved changes no commit holds yet, as the store last told of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommitState(pub(crate) Option<UncommittedChanges>);

/// An open library, as the app knows it without asking the store.
pub struct LibraryHandle {
    /// Where it was opened; a library is asked nowhere else.
    ports: LibraryPorts,
    key: StoreKey,
    library: MountedLibrary,
    read_only: bool,
    commits: CommitState,
    /// Shared with every [`LibraryAccess`] made of it, so a rename can tell
    /// that one is still in use.
    readers: Arc<()>,
}

impl LibraryHandle {
    pub(crate) fn manifest(&self) -> &Manifest {
        &self.library.manifest
    }

    pub(crate) fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub(crate) fn is_on_server(&self) -> bool {
        self.library.on_server
    }

    /// The folder that holds its files; `None` on a library server.
    pub(crate) fn folder(&self) -> Option<&Path> {
        self.library.folder.as_deref()
    }

    /// The address and the auth its `.snxlib` names, for one on a library
    /// server.
    pub(crate) fn server(&self) -> Option<(&str, &str)> {
        match &self.library.manifest.mode {
            LibraryMode::Database { url, auth } if self.library.on_server => Some((url, auth)),
            _ => None,
        }
    }

    pub(crate) fn uncommitted(&self) -> Option<&UncommittedChanges> {
        self.commits.0.as_ref()
    }
}

/// The open libraries of one `LibraryState`, by library id, and the ports
/// they are reached through.
#[derive(Default)]
pub struct LibraryMounts {
    handles: HashMap<Uuid, LibraryHandle>,
    /// How many preparations of a key are on their way. The store opens a
    /// file once, so a second one holds what the first one opened.
    preparing: HashMap<StoreKey, usize>,
    ports: LibraryPorts,
}

impl LibraryMounts {
    /// Reach the libraries through `ports`, the app's own. Those a library
    /// was opened through, or is opening through, stay: it is open in their
    /// store.
    pub(crate) fn hold_ports(&self, ports: &Arc<InstalledPorts>) {
        let is_idle = self.handles.is_empty() && self.preparing.is_empty();
        self.ports.hold(ports, is_idle);
    }

    pub(crate) fn get(&self, library_id: Uuid) -> Option<&LibraryHandle> {
        self.handles.get(&library_id)
    }

    pub(crate) fn ids(&self) -> impl Iterator<Item = Uuid> + '_ {
        self.handles.keys().copied()
    }

    /// Whether `library_id` is open from a library server.
    pub(crate) fn is_on_server(&self, library_id: Uuid) -> bool {
        self.get(library_id)
            .is_some_and(LibraryHandle::is_on_server)
    }

    /// The access of `asker` to the open library `library_id`.
    pub(crate) fn access(
        &self,
        library_id: Uuid,
        asker: &LibraryAsker<'_>,
    ) -> Option<LibraryAccess> {
        self.access_under(library_id, |key| asker.stamp(key))
    }

    fn access_under(
        &self,
        library_id: Uuid,
        stamp: impl FnOnce(&StoreKey) -> Stamp,
    ) -> Option<LibraryAccess> {
        let handle = self.get(library_id)?;
        Some(LibraryAccess {
            ports: handle.ports.clone(),
            stamp: stamp(&handle.key),
            key: handle.key.clone(),
            library_id,
            name: handle.library.manifest.library.name.clone(),
            on_server: handle.library.on_server,
            read_only: handle.read_only,
            workflow: handle.library.manifest.workflow.mode,
            folder: handle.library.folder.clone(),
            _reader: Arc::clone(&handle.readers),
        })
    }

    /// The access of `asker` to open the library at `path`.
    pub(crate) fn access_to_open(
        &self,
        path: &Path,
        asker: &LibraryAsker<'_>,
    ) -> Result<LibraryAccess, LibraryError> {
        let key = asker.key_of(path)?;
        Ok(self.access_at(key, path, asker))
    }

    /// The access of `asker` to `key`, which the library at `path` was asked
    /// to be opened under.
    pub(crate) fn access_at(
        &self,
        key: StoreKey,
        path: &Path,
        asker: &LibraryAsker<'_>,
    ) -> LibraryAccess {
        LibraryAccess {
            ports: self.ports.clone(),
            stamp: asker.stamp(&key),
            key,
            library_id: Uuid::nil(),
            name: file_name(path),
            on_server: false,
            read_only: false,
            workflow: WorkflowMode::default(),
            folder: None,
            _reader: Arc::default(),
        }
    }

    /// Keep the library `access` opened.
    pub(crate) fn insert(
        &mut self,
        access: &LibraryAccess,
        library: MountedLibrary,
        read_only: bool,
        commits: CommitState,
    ) {
        let read_only = read_only || library.read_only;
        let handle = LibraryHandle {
            ports: access.ports.clone(),
            key: access.key.clone(),
            read_only,
            library,
            // As `LibraryAccess::commit_state` answers for one.
            commits: if read_only {
                CommitState::default()
            } else {
                commits
            },
            readers: Arc::default(),
        };
        self.handles
            .insert(handle.library.manifest.library.library_id, handle);
    }

    /// Close the open library `library_id`, in the store too unless a
    /// preparation still holds it there. What its last commits left out is
    /// said in Messages.
    pub(crate) fn close(&mut self, library_id: Uuid, asker: &LibraryAsker<'_>) {
        let access = self.access(library_id, asker);
        self.handles.remove(&library_id);
        if let Some(access) = access {
            self.release_unused(&access);
        }
    }

    /// The store told of `commits` of the open library `library_id`.
    pub(crate) fn note_commits(&mut self, library_id: Uuid, commits: CommitState) {
        if let Some(handle) = self.handles.get_mut(&library_id) {
            handle.commits = commits;
        }
    }

    /// A preparation of `key` starts. [`Self::prepared`] ends it.
    pub(crate) fn preparing(&mut self, key: &StoreKey) {
        *self.preparing.entry(key.clone()).or_default() += 1;
    }

    /// A preparation of `key` came back, whatever becomes of it.
    pub(crate) fn prepared(&mut self, key: &StoreKey) {
        let left = self.preparing.get(key).map_or(0, |count| count - 1);
        if left == 0 {
            self.preparing.remove(key);
        } else {
            self.preparing.insert(key.clone(), left);
        }
    }

    /// Close the library `access` reaches in the store, unless one is open
    /// under its key or another preparation of that key is on its way: that
    /// one holds the same library.
    pub(crate) fn release_unused(&self, access: &LibraryAccess) {
        let key = &access.key;
        let is_open = self.handles.values().any(|handle| handle.key == *key);
        if is_open || self.preparing.contains_key(key) {
            return;
        }
        match access.release() {
            // It never opened.
            Ok(()) | Err(LibraryError::NotFound(_)) => {}
            Err(error) => crate::diagnostics::log_warning(format!(
                "Library {} was closed, but the library store still holds it: {error}",
                access.name
            )),
        }
    }

    /// The open library `library_id` was renamed on disk from `old` to
    /// `new`: follow it, under the stamp the rename was admitted with. The
    /// store commits the rename, so it is asked what that left out.
    pub(crate) fn relocate(
        &mut self,
        library_id: Uuid,
        (old, new): (&Path, &Path),
        asker: &LibraryAsker<'_>,
        stamp: &Admitted,
    ) -> Result<(), LibraryError> {
        let to = asker.key_of(new)?;
        let handle = (self.handles.get_mut(&library_id))
            .ok_or_else(|| LibraryError::NotFound(old.display().to_string()))?;
        // The bundled stock library is open for writing in the store.
        if handle.read_only {
            return Err(LibraryError::ReadOnly {
                library: handle.library.manifest.library.name.clone(),
            });
        }
        // A read planned under the old name would not find the library.
        if Arc::strong_count(&handle.readers) > 1 {
            return Err(LibraryError::Conflict(format!(
                "library at {} is being read; try again in a moment",
                old.display()
            )));
        }
        let follow = LibraryRequest::Relocate {
            from: handle.key.clone(),
            to: to.clone(),
        };
        match handle.ports.run(stamp, follow)? {
            LibraryAnswer::Relocated => handle.key = to,
            _ => return Err(other_answer()),
        }
        if handle.library.folder.is_some() {
            handle.library.folder = new.parent().map(Path::to_path_buf);
        }
        let access = self.access(library_id, asker);
        if let Some(commits) = access.and_then(|access| access.commit_state()) {
            self.note_commits(library_id, commits);
        }
        Ok(())
    }
}

/// How a library not open yet is named in Messages.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// One subject's way to one library, for one job. Each method asks the store
/// and waits: background reads call them on a worker.
pub struct LibraryAccess {
    ports: LibraryPorts,
    stamp: Stamp,
    key: StoreKey,
    /// Nil until the store opened the library, as what follows is empty.
    library_id: Uuid,
    name: String,
    on_server: bool,
    read_only: bool,
    workflow: WorkflowMode,
    /// The folder that holds its files; `None` on a library server.
    folder: Option<PathBuf>,
    _reader: Arc<()>,
}

impl LibraryAccess {
    /// The key it asks for.
    pub(crate) fn key(&self) -> &StoreKey {
        &self.key
    }

    /// The library it reaches.
    pub(crate) fn library_id(&self) -> Uuid {
        self.library_id
    }

    fn run(&self, request: LibraryRequest) -> LibraryOutcome {
        self.ports.run(self.stamp.admitted()?, request)
    }

    /// Open the library, or be told what the one open there is.
    pub(crate) fn mount(&mut self, access: MountAccess) -> Result<MountedLibrary, LibraryError> {
        let library = self.key.clone();
        match self.run(LibraryRequest::Mount { library, access })? {
            LibraryAnswer::Mounted(mounted) => {
                self.name.clone_from(&mounted.manifest.library.name);
                self.library_id = mounted.manifest.library.library_id;
                self.on_server = mounted.on_server;
                self.read_only = mounted.read_only;
                self.workflow = mounted.manifest.workflow.mode;
                self.folder.clone_from(&mounted.folder);
                Ok(*mounted)
            }
            _ => Err(other_answer()),
        }
    }

    /// Refuse a library server's library where it would open on the update
    /// thread: its server is only asked from the blocking pool. A read of the
    /// library's own files, which such a library has not got, asks no server.
    pub(crate) fn refuse_server_library(&self) -> Result<(), LibraryError> {
        let library = self.key.clone();
        let questions = Vec::new();
        self.run(LibraryRequest::ReadOnce { library, questions })
            .map(drop)
    }

    fn release(&self) -> Result<(), LibraryError> {
        let library = self.key.clone();
        match self.run(LibraryRequest::Release { library })? {
            LibraryAnswer::Released { held_back } => {
                log_held_back(&self.name, held_back);
                Ok(())
            }
            _ => Err(other_answer()),
        }
    }

    /// The answers to `questions`, each with its own failure; `Err` when the
    /// store answered none.
    pub(crate) fn ask(
        &self,
        questions: Vec<LibraryQuestion>,
    ) -> Result<Vec<Result<LibraryReply, LibraryError>>, LibraryError> {
        let library = self.key.clone();
        match self.run(LibraryRequest::Read { library, questions })? {
            LibraryAnswer::Read(answers) => Ok(answers),
            _ => Err(other_answer()),
        }
    }

    fn one(&self, question: LibraryQuestion) -> Result<LibraryReply, LibraryError> {
        let answer = self.ask(vec![question])?.pop();
        answer.unwrap_or_else(|| Err(other_answer()))
    }

    pub(crate) fn read_row(&self, table: &str, row: RowId) -> Result<ComponentRow, LibraryError> {
        let at = RowAt {
            table: table.to_owned(),
            row,
        };
        match self.one(LibraryQuestion::Row(at))? {
            LibraryReply::Row(row) => Ok(*row),
            _ => Err(other_answer()),
        }
    }

    pub(crate) fn list_tables(&self) -> Result<Vec<String>, LibraryError> {
        match self.one(LibraryQuestion::Tables)? {
            LibraryReply::Tables(tables) => Ok(tables),
            _ => Err(other_answer()),
        }
    }

    pub(crate) fn get_symbol(&self, uuid: Uuid) -> Result<Symbol, LibraryError> {
        match self.one(LibraryQuestion::Symbol(uuid))? {
            LibraryReply::Symbol(symbol) => Ok(*symbol),
            _ => Err(other_answer()),
        }
    }

    pub(crate) fn get_footprint(&self, uuid: Uuid) -> Result<Footprint, LibraryError> {
        match self.one(LibraryQuestion::Footprint(uuid))? {
            LibraryReply::Footprint(footprint) => Ok(*footprint),
            _ => Err(other_answer()),
        }
    }

    pub(crate) fn get_sim(&self, uuid: Uuid) -> Result<SimModel, LibraryError> {
        match self.one(LibraryQuestion::Sim(uuid))? {
            LibraryReply::Sim(sim) => Ok(*sim),
            _ => Err(other_answer()),
        }
    }

    #[cfg(any(test, feature = "__internal_tests"))]
    pub(crate) fn library_classes(&self) -> Result<Vec<ClassEntry>, LibraryError> {
        match self.one(LibraryQuestion::Classes)? {
            LibraryReply::Classes(classes) => Ok(classes),
            _ => Err(other_answer()),
        }
    }

    /// Make `change` under `stamp`, for a test that writes beside the app.
    #[cfg(any(test, feature = "__internal_tests"))]
    pub(crate) fn change_under(
        &self,
        stamp: &Admitted,
        change: LibraryChange,
        message: &str,
    ) -> Result<LibraryWritten, LibraryError> {
        self.write_under(stamp, change, message)
    }

    /// The saved changes no commit holds, and a Messages line for each file
    /// a commit had to leave out since the last answer (#1729). `None` when
    /// the store did not say. A library on a server commits nothing to git,
    /// and one open read-only commits nothing at all: no banner, no line,
    /// whatever its adapter would answer.
    pub(crate) fn commit_state(&self) -> Option<CommitState> {
        if self.on_server || self.read_only {
            return Some(CommitState::default());
        }
        let asked = vec![LibraryQuestion::Uncommitted, LibraryQuestion::HeldBack];
        let answers = match self.ask(asked) {
            Ok(answers) => answers,
            // It was closed meanwhile.
            Err(LibraryError::NotFound(_)) => return None,
            Err(error) => {
                crate::diagnostics::log_warning(format!(
                    "Library {}: its uncommitted changes could not be read ({error})",
                    self.name
                ));
                return None;
            }
        };
        let mut commits = None;
        for answer in answers {
            match answer {
                Ok(LibraryReply::Uncommitted(changes)) => commits = Some(CommitState(changes)),
                Ok(LibraryReply::HeldBack(files)) => log_held_back(&self.name, files),
                Ok(_) | Err(_) => {}
            }
        }
        commits
    }
}

/// The libraries of `app`, the core map of its open rows, and who asks now:
/// each borrowed apart from the others.
pub(crate) fn library_parts(
    app: &mut Signex,
) -> (&mut LibraryState, &mut RowDrafts, LibraryAsker<'_>) {
    let subject = app.command_subject();
    let asker = LibraryAsker::new(
        &app.document_state.admission,
        &app.document_state.projects,
        subject,
    );
    let drafts = &mut app.document_state.row_drafts;
    (&mut app.library, drafts, asker)
}

/// Who asks for a library of `app` now.
pub(crate) fn asker_of(app: &Signex) -> LibraryAsker<'_> {
    let documents = &app.document_state;
    LibraryAsker::new(
        &documents.admission,
        &documents.projects,
        app.command_subject(),
    )
}

/// An access to open `path` in a store of its own, for a test that prepares
/// a mount apart from the state it lands on.
#[cfg(any(test, feature = "__internal_tests"))]
pub(crate) fn lone_access(path: &Path) -> Result<LibraryAccess, LibraryError> {
    let mounts = LibraryMounts::default();
    crate::test_adapter::library::as_person(|person| mounts.access_to_open(path, person))
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;

//! New files through the document store (write-ledger.md, Stage D): one
//! creation is admitted for the subject that asked, for the one folder it
//! creates in, and run on a worker. Each file is written only where none is,
//! folders are made level by level, and a creation that fails takes back what
//! it made. A folder that is not bound is refused, never written another way.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::Subject;
use signex_io::{DocumentWrite, Expect, Failure, Made, StoreKey, WriteOutcome};
use signex_types::project::{encode_project, parse_project_bytes};

use super::save_port::{SavePlace, StoreSave, UnboundSave, admit_save};
use super::store_write::version_of;
use crate::app::core::ports::admission::{Admitted, EffectTarget};
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts, SAVE_OVERDUE_AFTER};
use crate::app::handlers::dock::project_navigation::add_io::on_blocking_pool;
use crate::app::project_entry_disk::{EntryPatch, register_entry};
use crate::app::root_binding::{folder_key, perform_here};
use crate::app::state::{CaseFold, ProjectId};
use crate::app::{Message, Signex};
use crate::io_ports::TimeLimit;
use crate::persist::ContentHash;

/// How often a project file that changed under its patch is read again.
const PATCH_TRIES: usize = 3;

type Work<T> = Box<dyn FnOnce(&mut StoreFiles) -> Result<T, String> + Send>;
type Land<T> = Box<dyn FnOnce(Result<T, CreationFailed>) -> Message + Send>;

/// Why a creation ended without its files.
pub(crate) struct CreationFailed {
    pub why: String,
    /// The open project's folder is not bound: the card that offers Save
    /// Project As was asked for.
    pub is_unbound_project: bool,
}

impl From<String> for CreationFailed {
    fn from(why: String) -> Self {
        Self {
            why,
            is_unbound_project: false,
        }
    }
}

/// A creation that waits for its folder's bind.
pub(crate) type HeldCreation = Box<dyn FnOnce(&mut Signex) -> Task<Message> + Send>;

/// Where a creation writes.
pub(crate) struct CreatePlace {
    /// The open project it creates in; `None` for a folder of no project.
    pub project: Option<ProjectId>,
    /// The folder that must be bound; everything is created below it.
    pub folder: PathBuf,
    /// The file the creation is named after in what it says.
    pub file: PathBuf,
    /// A file directly in `folder` that a person's bind of it is held for.
    pub beside: PathBuf,
}

/// One creation: what its worker does and the message its end posts.
pub(crate) struct Creation<T> {
    place: CreatePlace,
    asked_by: Subject,
    /// It waited for its folder's bind already.
    has_waited: bool,
    work: Work<T>,
    land: Land<T>,
}

impl<T: Send + 'static> Creation<T> {
    pub(crate) fn new(
        place: CreatePlace,
        asked_by: Subject,
        work: impl FnOnce(&mut StoreFiles) -> Result<T, String> + Send + 'static,
        land: impl FnOnce(Result<T, CreationFailed>) -> Message + Send + 'static,
    ) -> Self {
        Self {
            place,
            asked_by,
            has_waited: false,
            work: Box::new(work),
            land: Box::new(land),
        }
    }

    /// Run it: now, once its folder is bound, or refused with the reason.
    /// Only for a shell with ports.
    pub(crate) fn begin(self, app: &mut Signex) -> Task<Message> {
        let Some(ports) = app.effect_ports.clone() else {
            let why = "no ports are installed".to_string();
            return Task::done((self.land)(Err(why.into())));
        };
        let place = SavePlace {
            project: self.place.project,
            folder: self.place.folder.clone(),
            sheet: self.place.file.clone(),
            is_save_as: false,
        };
        // Refused after it waited: it does not ask for the same bind again.
        let is_refused = self.has_waited && app.document_state.is_loose_place_refused(&place);
        let binds = &app.agent.journal_binds_running;
        if !is_refused
            && (app.document_state).save_waits_for_bind(
                &self.place.beside,
                &place,
                &self.asked_by,
                |project| binds.contains(&project),
            )
        {
            crate::diagnostics::log_info(format!(
                "{} is created once its folder is bound",
                self.place.file.display()
            ));
            let held = Self {
                has_waited: true,
                ..self
            };
            let held: HeldCreation = Box::new(move |app| held.begin(app));
            app.creations_waiting.push(held);
            return Task::none();
        }
        let folder = &self.place.folder;
        match admit_save(
            app,
            ports,
            folder,
            &place,
            self.asked_by.clone(),
            EffectTarget::Under,
        ) {
            Ok(save) => self.run(StoreFiles::under(save, place.folder)),
            Err(refused) => {
                let is_in_project = self.place.project.is_some();
                let failed = CreationFailed {
                    why: refusal_text(&self.place, &refused),
                    is_unbound_project: is_in_project && UnboundSave::find(&refused).is_some(),
                };
                if is_in_project {
                    // The card offers Save Project As.
                    app.report_save_failure("Failed to create the file", &refused);
                }
                Task::done((self.land)(Err(failed)))
            }
        }
    }

    fn run(self, mut files: StoreFiles) -> Task<Message> {
        let (work, land) = (self.work, self.land);
        let ended = async move {
            let done =
                on_blocking_pool(move || work(&mut files).map_err(|why| files.undone(why))).await;
            land(done.map_err(CreationFailed::from))
        };
        Task::perform(ended, |message| message)
    }
}

/// Why nothing was created. An unbound folder of no project is a location the
/// person picked, so the way out is another pick.
fn refusal_text(place: &CreatePlace, refused: &anyhow::Error) -> String {
    match UnboundSave::find(refused) {
        Some(unbound) if unbound.project.is_none() => {
            let reason = unbound.reason.as_ref().map_or_else(
                || "Messages says why the folder was not bound".to_string(),
                ToString::to_string,
            );
            format!(
                "{} was not created: the folder {} is not bound for writing ({reason}). Pick \
                 another folder, on a local drive if this one cannot be bound",
                place.file.display(),
                place.folder.display()
            )
        }
        _ => format!("{refused:#}"),
    }
}

/// The creations that waited for a bind go on, each checked again.
pub(super) fn creations_after_bind(app: &mut Signex) -> Task<Message> {
    let waiting = std::mem::take(&mut app.creations_waiting);
    Task::batch(waiting.into_iter().map(|held| held(app)))
}

/// Why a file was not created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotCreated {
    /// A file is there already; it was left alone.
    Exists,
    Failed(String),
}

impl std::fmt::Display for NotCreated {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Exists => "destination already exists",
            Self::Failed(why) => why,
        })
    }
}

/// The worker's hands on the store: one folder, and what this creation made
/// in it.
pub(crate) struct StoreFiles {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    folder: PathBuf,
    made: Vec<Made>,
}

impl StoreFiles {
    /// The folder everything it does lies below.
    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    /// The stamp alone, for the library store to follow a rename.
    pub(crate) fn into_stamp(self) -> Admitted {
        self.admitted
    }

    pub(super) fn under(save: StoreSave, folder: PathBuf) -> Self {
        Self {
            ports: save.ports,
            admitted: save.admitted,
            folder,
            made: Vec::new(),
        }
    }

    /// Write `bytes` as the new file `path`, its folder being there; a file
    /// already there is never replaced.
    pub(crate) fn create(&mut self, path: &Path, bytes: &[u8]) -> Result<(), NotCreated> {
        let key = key_of(path).map_err(NotCreated::Failed)?;
        let written = match self.write(&key, bytes, Expect::Absent) {
            Ok(WriteOutcome::Written { .. }) => Ok(()),
            Ok(WriteOutcome::ExpectationFailed { .. }) => Err(NotCreated::Exists),
            Ok(WriteOutcome::Failed(failure)) => Err(NotCreated::Failed(words(&failure))),
            Ok(_) => Err(NotCreated::Failed(OTHER_ANSWER.into())),
            Err(why) => Err(NotCreated::Failed(why)),
        };
        match written {
            Err(NotCreated::Failed(why)) if !self.holds(path, bytes) => {
                Err(NotCreated::Failed(why))
            }
            Err(NotCreated::Exists) => Err(NotCreated::Exists),
            _ => {
                let version = version_of(ContentHash::of(bytes));
                self.made.push(Made::Document { key, version });
                Ok(())
            }
        }
    }

    /// [`Self::create`], making the missing folders above `path` first.
    pub(crate) fn create_with_folders(
        &mut self,
        path: &Path,
        bytes: &[u8],
    ) -> Result<(), NotCreated> {
        if let Some(parent) = path.parent() {
            self.make_folders(parent).map_err(NotCreated::Failed)?;
        }
        self.create(path, bytes)
    }

    /// Make `dir` and each missing folder between it and the bound folder.
    pub(crate) fn make_folders(&mut self, dir: &Path) -> Result<(), String> {
        let failed = |why: String| format!("create folder {}: {why}", dir.display());
        let below = dir
            .strip_prefix(&self.folder)
            .map_err(|_| failed(format!("it is not below {}", self.folder.display())))?;
        let mut at = self.folder.clone();
        for level in below.components() {
            if !matches!(level, Component::Normal(_)) {
                return Err(failed("it is not a plain path".into()));
            }
            at.push(level);
            let key = key_of(&at)?;
            match self.ask(Effect::MakeDocumentFolder(key.clone())) {
                Ok(EffectResult::DocumentsChanged(Ok(true))) => self.made.push(Made::Folder(key)),
                Ok(EffectResult::DocumentsChanged(Ok(false))) => {}
                Ok(EffectResult::DocumentsChanged(Err(failure))) => {
                    return Err(failed(words(&failure)));
                }
                Ok(_) => return Err(failed(OTHER_ANSWER.into())),
                Err(why) => return Err(failed(why)),
            }
        }
        Ok(())
    }

    /// What the file at `path` holds; `None` when there is none, or no folder
    /// for it yet.
    pub(crate) fn read(&self, path: &Path) -> Result<Option<Vec<u8>>, String> {
        match self.ask(Effect::ReadDocument(key_of(path)?))? {
            EffectResult::ReadDocument(Ok(bytes)) => Ok(Some(bytes)),
            EffectResult::ReadDocument(Err(Failure::NotFound | Failure::MissingParentDir)) => {
                Ok(None)
            }
            EffectResult::ReadDocument(Err(failure)) => Err(words(&failure)),
            _ => Err(OTHER_ANSWER.into()),
        }
    }

    /// Replace the file at `path`, read as `seen`. `false`: it holds
    /// something else by now and was left alone.
    pub(crate) fn replace(
        &self,
        path: &Path,
        bytes: &[u8],
        seen: ContentHash,
    ) -> Result<bool, String> {
        let why = match self.write(&key_of(path)?, bytes, Expect::Version(version_of(seen))) {
            Ok(WriteOutcome::Written { .. }) => return Ok(true),
            Ok(WriteOutcome::ExpectationFailed { .. }) => return Ok(false),
            Ok(WriteOutcome::Failed(failure)) => words(&failure),
            Ok(_) => OTHER_ANSWER.into(),
            Err(why) => why,
        };
        if self.holds(path, bytes) {
            return Ok(true);
        }
        Err(why)
    }

    /// Remove the file `path` an earlier creation wrote as `written`.
    /// `false`: it is gone, or holds something else by now and was left alone.
    pub(crate) fn take_back(&self, path: &Path, written: ContentHash) -> Result<bool, String> {
        let made = Made::Document {
            key: key_of(path)?,
            version: version_of(written),
        };
        match self.ask(Effect::TakeBack(made))? {
            EffectResult::DocumentsChanged(taken) => taken.map_err(|failure| words(&failure)),
            _ => Err(OTHER_ANSWER.into()),
        }
    }

    /// Create the sheet `path` holding `text` and list it as `entry` in the
    /// saved project at `project_file`, so both are there or neither (#1821).
    pub(crate) fn create_listed_sheet(
        &mut self,
        (path, text): (&Path, &str),
        project_file: &Path,
        entry: &str,
        fold: CaseFold,
    ) -> Result<EntryPatch, String> {
        self.create(path, text.as_bytes())
            .map_err(|why| format!("write blank sheet to {}: {why}", path.display()))?;
        self.list_sheet(project_file, entry, fold).map_err(|why| {
            format!("the project file could not be written, so {entry} was not kept ({why})")
        })
    }

    /// Add only the row `entry` to the saved project, as
    /// `project_entry_disk::add_sheet_entry` does. A project file changed in
    /// between is read again.
    fn list_sheet(
        &self,
        project_file: &Path,
        entry: &str,
        fold: CaseFold,
    ) -> Result<EntryPatch, String> {
        let dir = project_file.parent().unwrap_or(Path::new(""));
        let is_there = |name: &str| self.read(&dir.join(name)).is_ok_and(|file| file.is_some());
        for _ in 0..PATCH_TRIES {
            let bytes = match self.read(project_file) {
                Ok(Some(bytes)) => bytes,
                Ok(None) => return Ok(EntryPatch::NoProjectFile),
                Err(why) => return Ok(EntryPatch::Unreadable(why)),
            };
            let mut data = match parse_project_bytes(project_file, &bytes, is_there) {
                Ok(data) => data,
                Err(error) => return Ok(EntryPatch::Unreadable(error.to_string())),
            };
            if !register_entry(&mut data, entry, fold) {
                return Ok(EntryPatch::NotListed);
            }
            let read = ContentHash::of(&bytes);
            let patched = encode_project(&data).map_err(|error| error.to_string())?;
            if self.replace(project_file, &patched, read)? {
                return Ok(EntryPatch::Patched(Arc::new(patched), read));
            }
        }
        Err("another program keeps changing it".into())
    }

    /// Take back what this creation made, the last first, and name in `why`
    /// what may still be there: a file changed since and a folder that holds
    /// something else stay, and the store says only that it removed nothing.
    pub(crate) fn undone(&mut self, why: String) -> String {
        let mut left = Vec::new();
        while let Some(made) = self.made.pop() {
            let key = made.key().to_string();
            let answer = self.ask(Effect::TakeBack(made));
            if !matches!(answer, Ok(EffectResult::DocumentsChanged(Ok(true)))) {
                left.push(key);
            }
        }
        if left.is_empty() {
            return why;
        }
        format!(
            "{why}; these may still be there, look at them before you delete them: {}",
            left.join(", ")
        )
    }

    fn write(&self, key: &StoreKey, bytes: &[u8], expect: Expect) -> Result<WriteOutcome, String> {
        let write = DocumentWrite {
            key: key.clone(),
            bytes: bytes.to_vec(),
            expect,
            deadline: TimeLimit::starting(SAVE_OVERDUE_AFTER).ends_at(),
        };
        match self.ask(Effect::WriteDocument(write))? {
            EffectResult::WriteDocument(outcome) => Ok(outcome),
            EffectResult::Unsupported(_) => Err("no document store is installed".into()),
            _ => Err(OTHER_ANSWER.into()),
        }
    }

    /// Whether the file at `path` holds exactly `bytes`: what a write that
    /// failed late, or whose answer was lost, is judged by.
    fn holds(&self, path: &Path, bytes: &[u8]) -> bool {
        self.read(path)
            .is_ok_and(|found| found.as_deref() == Some(bytes))
    }

    pub(super) fn ask(&self, effect: Effect) -> Result<EffectResult, String> {
        self.ask_with(&self.admitted, effect)
    }

    /// Perform `effect` under `grant`, another admission of the same asker.
    pub(super) fn ask_with(
        &self,
        grant: &Admitted,
        effect: Effect,
    ) -> Result<EffectResult, String> {
        let issued = effect
            .issue(grant)
            .map_err(|refused| format!("it was not issued: {refused}"))?;
        perform_here(&self.ports, issued).map_err(|no_answer| no_answer.to_string())
    }
}

pub(super) const OTHER_ANSWER: &str = "the store answered something else";

pub(crate) fn key_of(path: &Path) -> Result<StoreKey, String> {
    folder_key(path).ok_or_else(|| format!("{} cannot be named as a store key", path.display()))
}

pub(crate) fn words(failure: &Failure) -> String {
    crate::app::store_failure::failure_text(
        failure,
        "the folder it was admitted for",
        "the store could not do it",
    )
}

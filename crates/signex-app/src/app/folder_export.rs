//! The files one export makes into a folder: Fabrication Outputs, the PNG
//! pages, the assembly drawings. The folder, picked or named by a command,
//! is admitted on the update thread for that one export, and the job lands
//! the files through the `ArtifactSink` port (write-ledger.md, "A command's
//! export", "A picked folder").

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_io::{
    ArtifactWrite, Failure, NotLanded, PickedFolderOutcome, PickedFolderWrite, StoreKey,
};

use super::agent::WaitingCommand;
use super::command_export::{CommandRoute, ProjectExport};
use super::library_folder_check::LibraryFolderCheck;
use super::picked_file::ports_of;
use super::root_binding::{HOST_SEPARATORS, folder_key};
use super::store_failure::{failure_text, unanswered};
use crate::app::Signex;
use crate::app::core::ports::admission::{Action, Admitted};
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts, Performer};
use crate::app::state::scope::CaseFold;
use crate::io_ports::FolderPick;

/// One made file and its name in the folder, `/`-separated when it goes
/// into a subfolder.
pub(crate) struct FolderFile {
    pub(crate) name: String,
    pub(crate) bytes: Vec<u8>,
}

/// Why an export into a folder stopped at `at`, and how many of its files
/// had landed by then, in the order given.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct FolderRefusal {
    pub(crate) at: PathBuf,
    pub(crate) why: String,
    pub(crate) landed: usize,
}

impl FolderRefusal {
    /// `why`, before any file landed.
    pub(super) fn nothing_landed(at: &Path, why: impl Into<String>) -> Self {
        Self {
            at: at.to_path_buf(),
            why: why.into(),
            landed: 0,
        }
    }

    /// The refusal as one line for the whole export, with the files that
    /// are in the folder already.
    pub(crate) fn said(&self) -> String {
        match self.landed {
            0 => self.to_string(),
            landed => format!("{self} (files already written: {landed})"),
        }
    }
}

impl fmt::Display for FolderRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.at.display(), self.why)
    }
}

/// Where an export's files go, written once: [`Self::write`] consumes it.
pub(crate) enum FolderTarget {
    /// The folder the person picked, under the grant of that folder.
    Picked(GrantedFolder),
    /// The folder a command named inside an open project, or why not.
    Project {
        folder: PathBuf,
        export: Result<Box<ProjectExport>, String>,
        check: LibraryFolderCheck,
    },
    /// The folder a command named outside every open project.
    Outside(GrantedFolder),
}

/// A folder no root is bound for and the grant to write one export into it.
/// A refused grant is kept and said by that write.
pub(crate) struct GrantedFolder {
    path: PathBuf,
    grant: Result<Box<FolderGrant>, String>,
    /// What the folder's listing is judged by before a file lands (#4306).
    check: LibraryFolderCheck,
}

struct FolderGrant {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    key: StoreKey,
}

impl Signex {
    /// Refuse a folder no folder export writes into (#4287), its `..` taken
    /// out first: what its path says
    /// ([`protected_folder`](crate::app::notebook_project::protected_folder):
    /// a Signex document's name, or a folder below one, or a reserved
    /// place), and a known library's own places (signex-library's
    /// `is_library_place`). Only the path and the app's library lists are
    /// read, never the disk, so a link into a library is not followed. A
    /// library that is neither open nor listed is found when the export
    /// lists its folder before writing ([`LibraryFolderCheck`], #4306).
    pub(crate) fn refuse_export_folder(&self, folder: &Path) -> Result<(), Translatable> {
        refuse_export_folder(self, folder)
    }

    /// [`Self::refuse_export_folder`] for the folder `export_assembly_svg`
    /// or `export_sheet_png` names: its last name also keeps the #4254 rule
    /// of a file's name ([`protected_target`], any `.snx*`), so a folder
    /// such as `out.snx_backup` is refused there (Caner, #4313).
    ///
    /// [`protected_target`]: crate::app::notebook_project::protected_target
    pub(crate) fn refuse_command_export_folder(&self, folder: &Path) -> Result<(), Translatable> {
        refuse_command_export_folder(self, folder)
    }

    /// Refuse an Output Job's folder `relative` below the job file's folder
    /// `job_dir` (#4315): the reserved places (`.git`, a name Windows would
    /// change) on `relative` alone, as before, so a parent folder of the job
    /// is never judged by them; a document's place and a known library's
    /// place on the whole resolved folder, as [`Self::refuse_export_folder`],
    /// and on the zip's folder when `packaging` puts the zip beside the run's
    /// folder.
    pub(crate) fn refuse_job_folder(
        &self,
        job_dir: &Path,
        relative: &Path,
        packaging: &signex_types::output_job::Packaging,
    ) -> Result<(), Translatable> {
        refuse_job_folder(self, job_dir, relative, packaging)
    }

    /// Admit the window's person's one export into the folder they picked.
    /// The grant needs the folder dialog's own answer.
    pub(crate) fn admit_picked_folder(&self, pick: FolderPick) -> FolderTarget {
        admit_picked_folder(self, pick)
    }

    /// Admit the files `waiting` makes into the folder it named. With
    /// `confine` (an agent's write) they stay inside that folder.
    pub(crate) fn admit_command_folder(
        &self,
        waiting: &WaitingCommand,
        folder: PathBuf,
        confine: Option<&Path>,
    ) -> FolderTarget {
        admit_command_folder(self, waiting, folder, confine)
    }
}

fn refuse_command_export_folder(app: &Signex, folder: &Path) -> Result<(), Translatable> {
    let named = signex_types::lexical_path::normalize_clamped(folder);
    crate::app::notebook_project::protected_target(&named)?;
    refuse_export_folder(app, folder)
}

fn refuse_export_folder(app: &Signex, folder: &Path) -> Result<(), Translatable> {
    let folder = signex_types::lexical_path::normalize_clamped(folder);
    crate::app::notebook_project::protected_folder(&folder)?;
    refuse_library_place(app, &folder)
}

fn refuse_job_folder(
    app: &Signex,
    job_dir: &Path,
    relative: &Path,
    packaging: &signex_types::output_job::Packaging,
) -> Result<(), Translatable> {
    crate::app::notebook_project::reserved_target(relative)?;
    refuse_place_of_another(app, &job_dir.join(relative))?;
    // A folder below the job file's has the zip beside it, in its parent
    // (Package's `build_zip`); the job's own folder has it inside.
    match (packaging.zips_beside_folder(), relative.parent()) {
        (true, Some(parent)) => refuse_place_of_another(app, &job_dir.join(parent)),
        _ => Ok(()),
    }
}

/// Refuse `folder` when it is a Signex document's place or a known
/// library's, its `..` taken out first.
fn refuse_place_of_another(app: &Signex, folder: &Path) -> Result<(), Translatable> {
    let folder = signex_types::lexical_path::normalize_clamped(folder);
    crate::app::notebook_project::document_folder(&folder)?;
    refuse_library_place(app, &folder)
}

/// Refuse `folder` (normalised) when it is a place of a library the app
/// knows (`signex_library::writer::is_library_place`).
fn refuse_library_place(app: &Signex, folder: &Path) -> Result<(), Translatable> {
    let fold = app.identity_fold_for(folder);
    let files = known_library_files(app);
    let projects: Vec<&Path> = (app.document_state.projects.iter())
        .filter_map(|project| project.path.parent())
        .collect();
    let refused = (files.iter()).find(|file| library_place(file, folder, &projects, fold));
    match refused {
        Some(file) => Err(library_folder_refusal(file, folder)),
        None => Ok(()),
    }
}

/// The refusal of `folder`, a place of the library whose `.snxlib` file is
/// `file` (#4287; #4306 for a library found on the disk).
pub(super) fn library_folder_refusal(file: &Path, folder: &Path) -> Translatable {
    Translatable::new(ids::NOTEBOOK_TAB_CMD_LIBRARY_FOLDER)
        .arg(
            "library",
            file.file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned()),
        )
        .arg("value", folder.display().to_string())
}

/// The `.snxlib` file of every library the app knows, from its lists only:
/// the open ones, the open projects' listed ones, the global and installed
/// ones and the stock library.
fn known_library_files(app: &Signex) -> Vec<PathBuf> {
    let library = &app.library;
    let open = (library.open_libraries.iter()).map(|open| open.root.clone());
    let listed = (app.document_state.projects.iter()).flat_map(|project| {
        (project.data.libraries.iter()).map(|entry| project.data.resolve_library_path(entry))
    });
    let global = (library.global_libraries.iter()).map(|entry| entry.path.clone());
    let installed = library.installed_libraries.iter().cloned();
    let stock = library.stock_library.iter().cloned();
    open.chain(listed)
        .chain(global)
        .chain(installed)
        .chain(stock)
        .collect()
}

/// Whether `folder` is one of the places of the library whose `.snxlib`
/// file is `file` (`signex_library::writer::is_library_place`): inside one
/// of its kind folders, or its own folder itself, compared by the identity
/// rule `fold`, unless that own folder is the folder of a project in
/// `projects`, as a library delete takes such a folder for the project's.
/// Any other folder under the root, such as a project's `Outputs/` beside a
/// project library, is not the library's.
pub(super) fn library_place(
    file: &Path,
    folder: &Path,
    projects: &[&Path],
    fold: CaseFold,
) -> bool {
    signex_library::writer::is_library_place(file, folder, projects, fold)
}

fn admit_picked_folder(app: &Signex, pick: FolderPick) -> FolderTarget {
    let grant = grant_picked_folder(app, &pick);
    let check = LibraryFolderCheck::of(app, &pick);
    FolderTarget::Picked(GrantedFolder {
        path: pick.into_path(),
        grant,
        check,
    })
}

fn admit_command_folder(
    app: &Signex,
    waiting: &WaitingCommand,
    folder: PathBuf,
    confine: Option<&Path>,
) -> FolderTarget {
    let check = LibraryFolderCheck::of(app, &folder);
    match app.admit_command_export(waiting, &folder, confine) {
        CommandRoute::Project(export) => FolderTarget::Project {
            folder,
            export,
            check,
        },
        CommandRoute::Direct { confine } => FolderTarget::Outside(GrantedFolder {
            grant: grant_command_folder(app, waiting, &folder, confine.as_deref()),
            path: folder,
            check,
        }),
    }
}

fn grant_command_folder(
    app: &Signex,
    waiting: &WaitingCommand,
    folder: &Path,
    confine: Option<&Path>,
) -> Result<Box<FolderGrant>, String> {
    let ports = ports_of(app).ok_or("no ports are installed")?;
    let key = named_key(folder).ok_or("its path cannot be named as a store key")?;
    // An agent whose document is in no open project has an empty `confine`,
    // which names no folder it may write in.
    let within = confine
        .map(|dir| named_key(dir).ok_or_else(|| outside_confine(folder)))
        .transpose()?;
    let command = waiting.command.as_str();
    let action = Action::of(crate::command::catalog::metadata_for_str(command));
    let subject = app.subject_of(&waiting.origin);
    let admitted = app
        .document_state
        .admission
        .admit_command_folder(&subject, &action, key.clone(), within)
        .map_err(|refused| refused.to_string())?;
    Ok(Box::new(FolderGrant {
        ports,
        admitted,
        key,
    }))
}

/// The key of a path a command named: a relative one, or one with `..`, is a
/// root of its own, so the store takes it as it was written.
fn named_key(path: &Path) -> Option<StoreKey> {
    folder_key(path).or_else(|| StoreKey::root(path.as_os_str().as_encoded_bytes()).ok())
}

/// An agent's folder outside the one it may write in.
fn outside_confine(folder: &Path) -> String {
    Translatable::new(ids::NOTEBOOK_TAB_CMD_WRITE_OUTSIDE)
        .arg("path", folder.display().to_string())
        .render_en_us()
}

fn grant_picked_folder(app: &Signex, folder: &Path) -> Result<Box<FolderGrant>, String> {
    // A picked folder no export writes into is refused before anything
    // lands, as a command's is (#4287).
    app.refuse_export_folder(folder)
        .map_err(|why| why.render(&*app.ui_state.i18n))?;
    let ports = ports_of(app).ok_or("no ports are installed")?;
    let key = folder_key(folder).ok_or("it is not a full folder path without `..`")?;
    let admitted = app
        .document_state
        .admission
        .admit_picked_folder(&app.window_subject(), key.clone())
        .map_err(|refused| refused.to_string())?;
    Ok(Box::new(FolderGrant {
        ports,
        admitted,
        key,
    }))
}

impl FolderTarget {
    pub(crate) fn folder(&self) -> &Path {
        match self {
            Self::Picked(granted) | Self::Outside(granted) => &granted.path,
            Self::Project { folder, .. } => folder,
        }
    }

    /// Land `files` in the folder, which is made when it is missing, each
    /// replacing the file of its name. Every name and place is checked
    /// before the first file lands, and a link at a file's name or on its
    /// way below the folder is refused (#2983). Blocks, so a job calls it.
    ///
    /// # Errors
    ///
    /// Where it stopped and why.
    pub(crate) fn write(self, files: Vec<FolderFile>) -> Result<(), FolderRefusal> {
        match self {
            Self::Picked(granted) => granted.within(&files, |store| store.write_picked()),
            Self::Outside(granted) => granted.within(&files, |store| store.write_by_path()),
            Self::Project {
                folder,
                export,
                check,
            } => export
                .map_err(|why| FolderRefusal::nothing_landed(&folder, why))?
                .write_files(&folder, &files, &check),
        }
    }
}

impl GrantedFolder {
    /// Spend the grant on one `write` of `files`.
    fn within(
        self,
        files: &[FolderFile],
        write: impl FnOnce(&FolderStore<'_, '_>) -> Result<(), FolderRefusal>,
    ) -> Result<(), FolderRefusal> {
        let Self { path, grant, check } = self;
        let FolderGrant {
            ports,
            admitted,
            key,
        } = *grant.map_err(|why| FolderRefusal::nothing_landed(&path, why))?;
        Performer::within(&ports, admitted, |performer| {
            let store = FolderStore {
                performer,
                path: &path,
                key: &key,
                files,
            };
            store.refuse_library_folder(&check)?;
            write(&store)
        })
    }
}

/// The sink, reached under one folder's grant for its one export.
struct FolderStore<'p, 'a> {
    performer: &'p Performer<'a>,
    path: &'p Path,
    key: &'p StoreKey,
    files: &'p [FolderFile],
}

impl FolderStore<'_, '_> {
    /// Refuse the folder when it holds a library's file (#4306): listed
    /// under this export's grant, that folder alone, and judged where it
    /// really lies (#4344).
    fn refuse_library_folder(&self, check: &LibraryFolderCheck) -> Result<(), FolderRefusal> {
        let listed = match (self.performer).perform(Effect::ListGrantedFolder(self.key.clone())) {
            Ok(EffectResult::GrantedFolderListed(listed)) => listed,
            other => return Err(FolderRefusal::nothing_landed(self.path, unanswered(other))),
        };
        (check.judge_granted(self.path, listed))
            .map_err(|why| FolderRefusal::nothing_landed(self.path, why))
    }

    fn write_picked(&self) -> Result<(), FolderRefusal> {
        match self.perform(Effect::WritePickedFolder)? {
            // The write by path such an export has always had there, as a
            // picked file has (write-ledger.md, "A picked folder").
            Err(NotLanded {
                failure: Failure::NoStableIdentity,
                landed: 0,
                ..
            }) => self.write_by_path(),
            Err(stopped) => {
                let why = self.said(&stopped.failure);
                Err(self.stopped(&stopped, why))
            }
            Ok(()) => Ok(()),
        }
    }

    fn write_by_path(&self) -> Result<(), FolderRefusal> {
        self.perform(Effect::WriteFolderByPath)?.map_err(|stopped| {
            let why = match &stopped.failure {
                Failure::LinkAtName => {
                    "it is a symbolic link; writing through a link is refused".into()
                }
                Failure::RefusedReference => outside_confine(self.path),
                other => self.said(other),
            };
            self.stopped(&stopped, why)
        })
    }

    fn perform(
        &self,
        effect: fn(PickedFolderWrite) -> Effect,
    ) -> Result<PickedFolderOutcome, FolderRefusal> {
        let files = self.files.iter();
        let write = PickedFolderWrite {
            folder: self.key.clone(),
            files: files
                .map(|file| artifact_of(self.path, self.key, file))
                .collect::<Result<_, _>>()?,
        };
        match self.performer.perform(effect(write)) {
            Ok(EffectResult::PickedFolderWritten(outcome)) => Ok(outcome),
            other => Err(FolderRefusal::nothing_landed(self.path, unanswered(other))),
        }
    }

    fn said(&self, failure: &Failure) -> String {
        failure_text(
            failure,
            "the folder that was picked",
            "the store could not write it",
        )
    }

    /// `stopped` for the reason `why`, its place under the folder.
    fn stopped(&self, stopped: &NotLanded, why: String) -> FolderRefusal {
        let below = stopped.at.names().skip(self.key.names().len());
        FolderRefusal {
            at: below.fold(self.path.to_path_buf(), |path, name| {
                path.join(&*String::from_utf8_lossy(name))
            }),
            why,
            landed: stopped.landed,
        }
    }
}

/// `file` as a write below the folder of `key`.
pub(super) fn artifact_of(
    folder: &Path,
    key: &StoreKey,
    file: &FolderFile,
) -> Result<ArtifactWrite, FolderRefusal> {
    let parts = parts_of(folder, &file.name)?;
    let key = parts
        .iter()
        .try_fold(key.clone(), |key, part| {
            key.join_host_name(part.as_bytes(), HOST_SEPARATORS)
        })
        .map_err(|_| not_a_name(folder, &file.name))?;
    Ok(ArtifactWrite {
        key,
        bytes: file.bytes.clone(),
        replace: true,
    })
}

/// The parts of a file's `name`. One that is empty, absolute or steps out of
/// the folder is refused.
fn parts_of<'n>(folder: &Path, name: &'n str) -> Result<Vec<&'n str>, FolderRefusal> {
    let plain = |part: &str| {
        !part.is_empty()
            && !part.contains('\\')
            && Path::new(part)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
    };
    let parts: Vec<&str> = name.split('/').collect();
    match parts.iter().all(|part| plain(part)) {
        true => Ok(parts),
        false => Err(not_a_name(folder, name)),
    }
}

fn not_a_name(folder: &Path, name: &str) -> FolderRefusal {
    FolderRefusal::nothing_landed(
        folder,
        format!("{name}: not a file name inside the output folder"),
    )
}

//! The files one export makes into a folder: Fabrication Outputs, the PNG
//! pages, the assembly drawings. A folder the person picked is admitted on
//! the update thread, for that one export, and the job lands the files
//! through the `ArtifactSink` port (write-ledger.md, "A picked folder").

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_io::{ArtifactWrite, Failure, NotLanded, PickedFolderWrite, StoreKey};

use super::command_export::CommandRoute;
use super::picked_file::ports_of;
use super::root_binding::{HOST_SEPARATORS, folder_key};
use super::store_failure::{failure_text, unanswered};
use crate::app::Signex;
use crate::app::core::ports::admission::Admitted;
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts, Performer};
use crate::app::notebook_project::confined_write;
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
    Picked(PickedFolder),
    /// The folder a command named.
    Command {
        folder: PathBuf,
        route: CommandRoute,
    },
}

#[cfg(test)]
impl FolderTarget {
    /// `folder` as a command names it outside every open project.
    pub(crate) fn outside_projects(folder: &Path) -> Self {
        Self::Command {
            folder: folder.to_path_buf(),
            route: CommandRoute::Direct { confine: None },
        }
    }
}

/// A picked folder and the grant to write one export into it. A refused
/// grant is kept and said by that write.
pub(crate) struct PickedFolder {
    path: PathBuf,
    grant: Result<Box<FolderGrant>, String>,
}

struct FolderGrant {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    key: StoreKey,
}

impl Signex {
    /// Admit the window's person's one export into the folder they picked.
    /// The grant needs the folder dialog's own answer.
    pub(crate) fn admit_picked_folder(&self, pick: FolderPick) -> FolderTarget {
        admit_picked_folder(self, pick)
    }
}

fn admit_picked_folder(app: &Signex, pick: FolderPick) -> FolderTarget {
    let grant = grant_picked_folder(app, &pick);
    FolderTarget::Picked(PickedFolder {
        path: pick.into_path(),
        grant,
    })
}

fn grant_picked_folder(app: &Signex, folder: &Path) -> Result<Box<FolderGrant>, String> {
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
            Self::Picked(picked) => &picked.path,
            Self::Command { folder, .. } => folder,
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
            Self::Picked(picked) => picked.write(files),
            Self::Command { folder, route } => {
                let refused = |why| FolderRefusal::nothing_landed(&folder, why);
                match route {
                    CommandRoute::Project(export) => {
                        export.map_err(refused)?.write_files(&folder, &files)
                    }
                    CommandRoute::Direct { confine } => {
                        confined_write(confine.as_deref(), &folder).map_err(refused)?;
                        write_directly(&folder, &files)
                    }
                }
            }
        }
    }
}

impl PickedFolder {
    fn write(self, files: Vec<FolderFile>) -> Result<(), FolderRefusal> {
        let Self { path, grant } = self;
        let refused = |why: String| FolderRefusal::nothing_landed(&path, why);
        let FolderGrant {
            ports,
            admitted,
            key,
        } = *grant.map_err(refused)?;
        let write = PickedFolderWrite {
            files: files
                .iter()
                .map(|file| artifact_of(&path, &key, file))
                .collect::<Result<_, _>>()?,
            folder: key,
        };
        let answer = Performer::within(&ports, admitted, |performer| {
            performer.perform(Effect::WritePickedFolder(write))
        });
        match answer {
            Ok(EffectResult::PickedFolderWritten(Ok(()))) => Ok(()),
            // The direct write such an export has always had there, as a
            // picked file has (write-ledger.md, "A picked folder").
            Ok(EffectResult::PickedFolderWritten(Err(NotLanded {
                failure: Failure::NoStableIdentity,
                landed: 0,
                ..
            }))) => write_directly(&path, &files),
            Ok(EffectResult::PickedFolderWritten(Err(stopped))) => Err(refusal(&path, &stopped)),
            other => Err(refused(unanswered(other))),
        }
    }
}

/// `stopped` in the words of a Messages line, its place under `folder`.
fn refusal(folder: &Path, stopped: &NotLanded) -> FolderRefusal {
    let above = folder_key(folder).map_or(0, |key| key.names().len());
    let at = stopped
        .at
        .names()
        .skip(above)
        .fold(folder.to_path_buf(), |path, name| {
            path.join(&*String::from_utf8_lossy(name))
        });
    FolderRefusal {
        at,
        why: failure_text(
            &stopped.failure,
            "the folder that was picked",
            "the store could not write it",
        ),
        landed: stopped.landed,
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

/// The write on the direct file system: a command's folder outside every
/// open project, and a picked one on a volume whose folders keep no stable
/// identity.
fn write_directly(folder: &Path, files: &[FolderFile]) -> Result<(), FolderRefusal> {
    // Every name is checked before anything is written.
    let paths = files
        .iter()
        .map(|file| file_path(folder, &file.name))
        .collect::<Result<Vec<_>, _>>()?;
    std::fs::create_dir_all(folder)
        .map_err(|e| FolderRefusal::nothing_landed(folder, e.to_string()))?;
    for (landed, (file, path)) in files.iter().zip(&paths).enumerate() {
        let failed = |e: std::io::Error| FolderRefusal {
            at: path.clone(),
            why: e.to_string(),
            landed,
        };
        // The ODB++ folder form names files `<name>-odb/<job>/...`.
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        signex_types::atomic_io::atomic_write(path, &file.bytes).map_err(failed)?;
    }
    Ok(())
}

/// Where the file `name` goes under `folder`, with no link on its way below
/// it (#2983): a committed `<name>-odb` link would carry the files out.
fn file_path(folder: &Path, name: &str) -> Result<PathBuf, FolderRefusal> {
    let mut path = folder.to_path_buf();
    for part in parts_of(folder, name)? {
        path.push(part);
        if std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(FolderRefusal::nothing_landed(
                &path,
                "it is a symbolic link; writing through a link is refused",
            ));
        }
    }
    Ok(path)
}

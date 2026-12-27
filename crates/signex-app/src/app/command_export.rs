//! How the files of a command's export land (#2326). Inside an open project
//! they go through the `ArtifactSink` port, under a stamp of the command's
//! own catalog row for the subject that asked, never as the window's
//! person's. Outside every open project an export of one file keeps its
//! direct write; an export into a folder goes by path through the same port
//! (`folder_export`; write-ledger.md, "A command's export").

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_i18n::{RenderTranslatable as _, Translatable, ids};
use signex_io::{ArtifactWrite, Failure, Listed, PlaceKind, Placement, StoreKey};

use super::agent::WaitingCommand;
use super::folder_export::{FolderFile, FolderRefusal, artifact_of};
use super::library_folder_check::LibraryFolderCheck;
use super::root_binding::folder_key;
use super::store_failure::{failure_text, unanswered};
use crate::app::Signex;
use crate::app::core::ports::admission::{Action, Admitted, EffectTarget};
use crate::app::core::ports::effect::{Effect, EffectResult, InstalledPorts, Performer};

/// How a command's export lands. Decided on the update thread, spent by the
/// job that writes.
pub(crate) enum CommandRoute {
    /// Inside an open project: through the sink, or why not. A refusal is
    /// kept and said by the write.
    Project(Result<Box<ProjectExport>, String>),
    /// Outside every open project: the direct write of an export of one file,
    /// with `confine` only inside that folder, links followed. An export into
    /// a folder takes only `confine` from here.
    Direct { confine: Option<PathBuf> },
}

/// One command export admitted under one folder of an open project.
pub(crate) struct ProjectExport {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    /// The project's folder, and the root key it is bound under.
    project: PathBuf,
    root: StoreKey,
    /// The folder every file of the export lies under.
    folder: StoreKey,
}

/// Why a command's file was not written.
pub(crate) enum FileRefusal {
    /// A whole sentence that names the file.
    Said(String),
    /// The cause alone.
    Because(String),
}

impl FileRefusal {
    /// The reason as said, a bare cause worded by `word`.
    pub(crate) fn worded(self, word: impl FnOnce(String) -> String) -> String {
        match self {
            Self::Said(sentence) => sentence,
            Self::Because(cause) => word(cause),
        }
    }
}

impl Signex {
    /// The route of the export `waiting` asked for, whose files all lie
    /// under `folder`. With `confine` (an agent's write) only the project of
    /// that folder counts.
    pub(crate) fn admit_command_export(
        &self,
        waiting: &WaitingCommand,
        folder: &Path,
        confine: Option<&Path>,
    ) -> CommandRoute {
        route_of(self, waiting, folder, confine)
    }

    /// `Err` when `path` lies in the `project` folder a command started in
    /// and that project is no longer open: the route decided at the write
    /// would then be the direct one.
    pub(crate) fn refuse_closed_project(&self, project: &Path, path: &Path) -> Result<(), String> {
        refuse_closed_project(self, project, path)
    }
}

fn refuse_closed_project(app: &Signex, project: &Path, path: &Path) -> Result<(), String> {
    let mut open = app.document_state.projects.iter();
    let inside = folder_key(project)
        .zip(folder_key(path))
        .is_some_and(|(root, key)| key.starts_with(&root));
    if inside && !open.any(|held| held.dir() == project) {
        return Err(not_bound(project));
    }
    Ok(())
}

/// Land `bytes` at `path` through the `export` of a
/// [`CommandRoute::Project`], as [`ProjectExport::write_file`] says.
pub(crate) fn write_admitted(
    export: Result<Box<ProjectExport>, String>,
    path: &Path,
    bytes: &[u8],
    replace: bool,
) -> Result<(), FileRefusal> {
    export
        .map_err(FileRefusal::Because)?
        .write_file(path, bytes, replace)
}

fn route_of(
    app: &Signex,
    waiting: &WaitingCommand,
    folder: &Path,
    confine: Option<&Path>,
) -> CommandRoute {
    let held = folder_key(folder).and_then(|key| {
        let projects = &app.document_state.projects;
        projects
            .iter()
            .filter(|project| confine.is_none_or(|dir| project.dir() == dir))
            .filter_map(|project| Some((project, folder_key(project.dir())?)))
            .filter(|(_, root)| key.starts_with(root))
            .max_by_key(|(_, root)| root.names().len())
            .map(|(project, root)| (project, root, key.clone()))
    });
    let Some((project, root, folder)) = held else {
        return CommandRoute::Direct {
            confine: confine.map(Path::to_path_buf),
        };
    };
    if app.document_state.admission.project_root(project.id) != Some(&root) {
        return CommandRoute::Project(Err(not_bound(project.dir())));
    }
    let Some(ports) = app.effect_ports.clone() else {
        return CommandRoute::Project(Err("no ports are installed".into()));
    };
    let command = waiting.command.as_str();
    let action = Action::of(crate::command::catalog::metadata_for_str(command));
    let admitted = app.document_state.admit_in_project(
        &app.subject_of(&waiting.origin),
        &action,
        project.id,
        EffectTarget::Under(folder.clone()),
    );
    let export = admitted.map(|admitted| {
        Box::new(ProjectExport {
            ports,
            admitted,
            project: project.dir().to_path_buf(),
            root,
            folder,
        })
    });
    CommandRoute::Project(export.map_err(|refused| refused.to_string()))
}

fn not_bound(project: &Path) -> String {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_ROOT_NOT_BOUND)
        .arg("path", project.display().to_string())
        .render_en_us()
}

impl ProjectExport {
    /// Land `bytes` at `path`, a file of the admitted folder, which is made
    /// when it is missing. Without `replace` only where no file is. Blocks,
    /// so a job calls it.
    ///
    /// # Errors
    ///
    /// Why nothing was written.
    fn write_file(self, path: &Path, bytes: &[u8], replace: bool) -> Result<(), FileRefusal> {
        let said = |id| {
            let sentence = Translatable::new(id).arg("value", path.display().to_string());
            Err(FileRefusal::Said(sentence.render_en_us()))
        };
        let key = folder_key(path).ok_or_else(|| {
            FileRefusal::Because("its path cannot be named as a store key".into())
        })?;
        self.within(|store| {
            let placed = store.probe(key.clone()).map_err(FileRefusal::Because)?;
            match placed.kind {
                _ if placed.link => {
                    return Err(FileRefusal::Because(store.said(&Failure::LinkAtName)));
                }
                PlaceKind::Folder | PlaceKind::Other => {
                    return said(ids::NOTEBOOK_TAB_CMD_TARGET_NOT_FILE);
                }
                PlaceKind::File if !replace => return said(ids::NOTEBOOK_TAB_CMD_TARGET_EXISTS),
                PlaceKind::File | PlaceKind::Nothing => {}
            }
            let write = ArtifactWrite {
                key,
                bytes: bytes.to_vec(),
                replace,
            };
            store
                .make_folder(store.folder.clone())
                .and_then(|()| store.land(Effect::WriteArtifact(write)))
                .map_err(FileRefusal::Because)
        })
    }

    /// Land `files` in `folder`, the admitted folder, as
    /// [`super::folder_export::FolderTarget::write`] says.
    pub(crate) fn write_files(
        self,
        folder: &Path,
        files: &[FolderFile],
        check: &LibraryFolderCheck,
    ) -> Result<(), FolderRefusal> {
        let refused = |why| FolderRefusal::nothing_landed(folder, why);
        let writes = files
            .iter()
            .map(|file| artifact_of(folder, &self.folder, file))
            .collect::<Result<Vec<_>, _>>()?;
        self.within(|store| {
            store.probe(store.folder.clone()).map_err(refused)?;
            // A library's folder the project does not list is found on the
            // disk (#4306).
            check.judge(folder, store.list_folder()).map_err(refused)?;
            for write in &writes {
                store.refuse_link_on_way(folder, &write.key)?;
            }
            store.make_folder(store.folder.clone()).map_err(refused)?;
            for (landed, (write, file)) in writes.into_iter().zip(files).enumerate() {
                store.land_below(write).map_err(|why| FolderRefusal {
                    at: folder.join(&file.name),
                    why,
                    landed,
                })?;
            }
            Ok(())
        })
    }

    fn within<T>(self, run: impl FnOnce(&Store<'_, '_>) -> T) -> T {
        let Self {
            ports,
            admitted,
            project,
            root,
            folder,
        } = self;
        Performer::within(&ports, admitted, |performer| {
            run(&Store {
                performer,
                project: &project,
                root: &root,
                folder: &folder,
            })
        })
    }
}

/// The sink, reached under one export's stamp. Every error is the cause.
struct Store<'p, 'a> {
    performer: &'p Performer<'a>,
    project: &'p Path,
    root: &'p StoreKey,
    folder: &'p StoreKey,
}

impl Store<'_, '_> {
    fn said(&self, failure: &Failure) -> String {
        match failure {
            Failure::NotBound => not_bound(self.project),
            other => failure_text(
                other,
                "the project the export writes in",
                "the store could not write it",
            ),
        }
    }

    /// Where `key` lies. A place the store holds under another bound root
    /// than the project's own is refused: the project is not bound then.
    fn probe(&self, key: StoreKey) -> Result<Placement, String> {
        match self.performer.perform(Effect::ProbeArtifact(key)) {
            Ok(EffectResult::ArtifactProbed(Ok(placed))) if placed.root == *self.root => Ok(placed),
            Ok(EffectResult::ArtifactProbed(Ok(_))) => Err(not_bound(self.project)),
            Ok(EffectResult::ArtifactProbed(Err(failure))) => Err(self.said(&failure)),
            other => Err(unanswered(other)),
        }
    }

    fn land(&self, effect: Effect) -> Result<(), String> {
        match self.performer.perform(effect) {
            Ok(EffectResult::ArtifactWritten(answer)) => answer.map_err(|why| self.said(&why)),
            other => Err(unanswered(other)),
        }
    }

    /// What the export's folder holds, one level; a missing answer is said
    /// as a failure the check refuses.
    fn list_folder(&self) -> Result<Vec<Listed>, Failure> {
        match self
            .performer
            .perform(Effect::ListFolder(self.folder.clone()))
        {
            Ok(EffectResult::FolderListed(listed)) => listed,
            other => Err(Failure::Io(unanswered(other))),
        }
    }

    fn make_folder(&self, folder: StoreKey) -> Result<(), String> {
        self.land(Effect::MakeArtifactFolder(folder))
    }

    /// Land `write`, its folders below the export's own made first.
    fn land_below(&self, write: ArtifactWrite) -> Result<(), String> {
        let way = write.key.names().len().saturating_sub(1);
        let parent = write
            .key
            .names()
            .take(way)
            .skip(self.folder.names().len())
            .try_fold(self.folder.clone(), |key, name| key.join(name))
            .map_err(|error| error.to_string())?;
        if parent != *self.folder {
            self.make_folder(parent)?;
        }
        self.land(Effect::WriteArtifact(write))
    }

    /// Refuse a link at the place `key` or on its way below the export's
    /// folder, `folder` on the disk (#2983).
    fn refuse_link_on_way(&self, folder: &Path, key: &StoreKey) -> Result<(), FolderRefusal> {
        let mut at = self.folder.clone();
        let mut path = folder.to_path_buf();
        for name in key.names().skip(self.folder.names().len()) {
            path.push(&*String::from_utf8_lossy(name));
            let refused = |why| FolderRefusal::nothing_landed(&path, why);
            at = at.join(name).map_err(|error| refused(error.to_string()))?;
            let placed = self.probe(at.clone()).map_err(refused)?;
            if placed.link {
                return Err(refused(self.said(&Failure::LinkAtName)));
            }
            if placed.kind == PlaceKind::Nothing {
                break;
            }
        }
        Ok(())
    }
}

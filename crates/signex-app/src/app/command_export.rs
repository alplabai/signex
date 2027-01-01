//! How the files of a command's export land (#2326): through the
//! `ArtifactSink` port, for the subject that asked, never as the window's
//! person's. Inside an open project under a stamp of the command's own
//! catalog row; outside every open project by path, under the grant of the
//! one folder it names (write-ledger.md, "A command's export"). An export
//! into a folder takes its route from here too (`folder_export`).

use std::path::{Path, PathBuf};

use signex_i18n::{MessageId, RenderTranslatable as _, Translatable, ids};
use signex_io::{
    ArtifactWrite, Failure, FileByPathWrite, FileNotWritten, Listed, PlaceKind, Placement, StoreKey,
};

use super::agent::WaitingCommand;
use super::export_stamp::{ExportStamp, answered_else};
use super::folder_export::{FolderFile, FolderGrant, FolderRefusal, artifact_of, named_key};
use super::library_folder_check::LibraryFolderCheck;
use super::notebook_project::target_exists;
use super::picked_file::ports_of;
use super::root_binding::{HOST_SEPARATORS, folder_key};
use super::running_exports::ExportHold;
use super::store_failure::failure_text;
use crate::app::Signex;
use crate::app::core::ports::admission::{Action, EffectTarget};
use crate::app::core::ports::effect::{Effect, EffectResult};

/// How a command's export lands. Decided on the update thread, spent by the
/// task that writes. A refusal is kept and said by the write.
pub(crate) enum CommandRoute {
    /// Inside an open project, under its bound root, or why not.
    Project(Result<Box<ProjectExport>, String>),
    /// Outside every open project, by path, or why not. With a confine (an
    /// agent's write) only inside that folder, links followed.
    Outside(Result<Box<FolderGrant>, FileRefusal>),
}

impl CommandRoute {
    /// [`ExportStamp::set_hold`] of the route's stamp, if it has one.
    pub(crate) fn set_hold(&mut self, hold: Option<ExportHold>) {
        match self {
            Self::Project(Ok(export)) => export.stamp.set_hold(hold),
            Self::Outside(Ok(grant)) => grant.stamp.set_hold(hold),
            Self::Project(Err(_)) | Self::Outside(Err(_)) => {}
        }
    }
}

/// One command export admitted under one folder of an open project.
pub(crate) struct ProjectExport {
    stamp: ExportStamp,
    /// The project's folder, and the root key it is bound under.
    project: PathBuf,
    root: StoreKey,
    /// The folder every file of the export lies under.
    folder: StoreKey,
    /// [`CommandArgs::agreed_before_switch`] of its command.
    ///
    /// [`CommandArgs::agreed_before_switch`]: super::command::CommandArgs::agreed_before_switch
    agreed_before_switch: bool,
}

/// Why a command's file was not written.
#[derive(Debug)]
pub(crate) enum FileRefusal {
    /// A whole sentence that names the file.
    Said(String),
    /// The whole sentence of a file outside the folder an agent writes in.
    Outside(String),
    /// The cause alone.
    Because(String),
    /// The cause alone: the file's folder was not made.
    FolderNotMade(String),
}

impl FileRefusal {
    /// The reason as said, a bare cause worded by `word`.
    pub(crate) fn worded(self, word: impl FnOnce(String) -> String) -> String {
        match self {
            Self::Said(sentence) | Self::Outside(sentence) => sentence,
            Self::Because(cause) | Self::FolderNotMade(cause) => word(cause),
        }
    }

    /// `place` lies outside the folder an agent may write in.
    fn outside(place: &Path) -> Self {
        Self::Outside(outside_confine(place))
    }

    /// A file is at `path` that the command may not replace.
    fn exists(agreed_before_switch: bool, path: &Path) -> Self {
        Self::Said(target_exists(agreed_before_switch, path).render_en_us())
    }

    /// The sentence `id` about `path`.
    fn about(id: MessageId, path: &Path) -> Self {
        let sentence = Translatable::new(id).arg("value", path.display().to_string());
        Self::Said(sentence.render_en_us())
    }
}

impl Signex {
    /// The route of the export `waiting` asked for, whose files all lie
    /// under `folder`. With `confine` (an agent's write) only the project of
    /// that folder counts.
    pub(super) fn admit_command_export(
        &self,
        waiting: &WaitingCommand,
        folder: &Path,
        confine: Option<&Path>,
    ) -> CommandRoute {
        route_of(self, waiting, folder, folder, confine)
    }

    /// [`Self::admit_command_export`] of the one file `path`.
    pub(crate) fn admit_command_file(
        &self,
        waiting: &WaitingCommand,
        path: &Path,
        confine: Option<&Path>,
    ) -> CommandRoute {
        admit_command_file(self, waiting, path, confine)
    }

    /// `Err` when `path` lies in the `project` folder a command started in
    /// and that project is no longer open: the route decided at the write
    /// would then be the one outside every open project.
    pub(crate) fn refuse_closed_project(&self, project: &Path, path: &Path) -> Result<(), String> {
        refuse_closed_project(self, project, path)
    }
}

fn admit_command_file(
    app: &Signex,
    waiting: &WaitingCommand,
    path: &Path,
    confine: Option<&Path>,
) -> CommandRoute {
    let folder = match path.parent() {
        // A bare name goes into the folder the app runs in.
        Some(parent) if parent.as_os_str().is_empty() => Path::new("."),
        Some(parent) => parent,
        None => path,
    };
    route_of(app, waiting, folder, path, confine)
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

/// The route of an export under `folder`; `named` is the place the command
/// named, which a refusal says.
fn route_of(
    app: &Signex,
    waiting: &WaitingCommand,
    folder: &Path,
    named: &Path,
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
        return CommandRoute::Outside(grant_outside(app, waiting, folder, named, confine));
    };
    if app.document_state.admission.project_root(project.id) != Some(&root) {
        return CommandRoute::Project(Err(not_bound(project.dir())));
    }
    let Some(ports) = app.effect_ports.clone() else {
        return CommandRoute::Project(Err("no ports are installed".into()));
    };
    let admitted = app.document_state.admit_in_project(
        &app.subject_of(&waiting.origin),
        &action_of(waiting),
        project.id,
        EffectTarget::Under(folder.clone()),
    );
    let export = admitted.map(|admitted| {
        Box::new(ProjectExport {
            stamp: ExportStamp::new(app, ports, admitted),
            project: project.dir().to_path_buf(),
            root,
            folder,
            agreed_before_switch: waiting.args.agreed_before_switch(),
        })
    });
    CommandRoute::Project(export.map_err(|refused| refused.to_string()))
}

/// The action of the catalog row of the command `waiting`.
pub(super) fn action_of(waiting: &WaitingCommand) -> Action {
    let command = waiting.command.as_str();
    Action::of(crate::command::catalog::metadata_for_str(command))
}

/// The grant of an export into `folder`, outside every open project.
fn grant_outside(
    app: &Signex,
    waiting: &WaitingCommand,
    folder: &Path,
    named: &Path,
    confine: Option<&Path>,
) -> Result<Box<FolderGrant>, FileRefusal> {
    let because = |why: &str| FileRefusal::Because(why.into());
    let ports = ports_of(app).ok_or_else(|| because("no ports are installed"))?;
    let key =
        named_key(folder).ok_or_else(|| because("its path cannot be named as a store key"))?;
    // An agent whose document is in no open project has an empty `confine`,
    // which names no folder it may write in.
    let within = confine
        .map(|dir| named_key(dir).ok_or_else(|| FileRefusal::outside(named)))
        .transpose()?;
    let admitted = app
        .document_state
        .admission
        .admit_command_folder(
            &app.subject_of(&waiting.origin),
            &action_of(waiting),
            key.clone(),
            within,
        )
        .map_err(|refused| FileRefusal::Because(refused.to_string()))?;
    let stamp = ExportStamp::new(app, ports, admitted);
    Ok(Box::new(FolderGrant {
        stamp,
        key,
        agreed_before_switch: waiting.args.agreed_before_switch(),
    }))
}

/// An agent's place outside the folder it may write in.
pub(super) fn outside_confine(place: &Path) -> String {
    Translatable::new(ids::NOTEBOOK_TAB_CMD_WRITE_OUTSIDE)
        .arg("path", place.display().to_string())
        .render_en_us()
}

fn not_bound(project: &Path) -> String {
    Translatable::new(ids::OUTPUT_JOB_PACKAGE_ROOT_NOT_BOUND)
        .arg("path", project.display().to_string())
        .render_en_us()
}

impl CommandRoute {
    /// Land `bytes` at `path`, the one file this route was admitted for. Its
    /// folder is made when it is missing. Without `replace` only where no
    /// file is; a link or anything but a file there is never replaced.
    ///
    /// # Errors
    ///
    /// Why nothing was written.
    pub(crate) async fn write_file(
        self,
        path: &Path,
        bytes: Vec<u8>,
        replace: bool,
    ) -> Result<(), FileRefusal> {
        match self {
            Self::Project(export) => {
                let export = export.map_err(FileRefusal::Because)?;
                export.write_file(path, bytes, replace).await
            }
            Self::Outside(grant) => {
                let grant = grant?;
                write_outside(&grant, path, bytes, replace).await
            }
        }
    }
}

/// [`CommandRoute::write_file`] outside every open project.
async fn write_outside(
    grant: &FolderGrant,
    path: &Path,
    bytes: Vec<u8>,
    replace: bool,
) -> Result<(), FileRefusal> {
    let name = path.file_name().map(|name| name.as_encoded_bytes());
    let key = name
        .and_then(|name| grant.key.join_host_name(name, HOST_SEPARATORS).ok())
        .ok_or_else(|| FileRefusal::Because("its path cannot be named as a store key".into()))?;
    let write = FileByPathWrite {
        file: ArtifactWrite {
            key,
            bytes,
            replace,
        },
        // A command's export never replaces a link.
        replaces_link: false,
    };
    let answer = grant.stamp.ask(Effect::WriteFileByPath(write)).await;
    let written = match answer.map_err(FileRefusal::Because)? {
        EffectResult::FileByPathWritten(written) => written,
        other => return Err(FileRefusal::Because(answered_else(&other))),
    };
    let said = |failure: &Failure| {
        failure_text(
            failure,
            "the folder the command named",
            "the store could not write it",
        )
    };
    written.map_err(|refused| match refused {
        FileNotWritten::AlreadyThere => FileRefusal::exists(grant.agreed_before_switch, path),
        FileNotWritten::NotAFile => FileRefusal::about(ids::NOTEBOOK_TAB_CMD_TARGET_NOT_FILE, path),
        FileNotWritten::FolderNotMade(failure) => FileRefusal::FolderNotMade(said(&failure)),
        FileNotWritten::Failed(Failure::RefusedReference) => FileRefusal::outside(path),
        FileNotWritten::Failed(failure) => FileRefusal::Because(said(&failure)),
    })
}

/// The sink, reached under one export's stamp. Every error is the cause.
impl ProjectExport {
    /// [`CommandRoute::write_file`] below the admitted folder.
    async fn write_file(
        &self,
        path: &Path,
        bytes: Vec<u8>,
        replace: bool,
    ) -> Result<(), FileRefusal> {
        let key = folder_key(path).ok_or_else(|| {
            FileRefusal::Because("its path cannot be named as a store key".into())
        })?;
        let placed = self
            .probe(key.clone())
            .await
            .map_err(FileRefusal::Because)?;
        match placed.kind {
            _ if placed.link => {
                return Err(FileRefusal::Because(self.said(&Failure::LinkAtName)));
            }
            PlaceKind::Folder | PlaceKind::Other => {
                return Err(FileRefusal::about(
                    ids::NOTEBOOK_TAB_CMD_TARGET_NOT_FILE,
                    path,
                ));
            }
            PlaceKind::File if !replace => {
                return Err(FileRefusal::exists(self.agreed_before_switch, path));
            }
            PlaceKind::File | PlaceKind::Nothing => {}
        }
        let write = ArtifactWrite {
            key,
            bytes,
            replace,
        };
        self.make_folder(self.folder.clone())
            .await
            .map_err(FileRefusal::Because)?;
        self.land(Effect::WriteArtifact(write))
            .await
            .map_err(FileRefusal::Because)
    }

    /// Land `files` in `folder`, the admitted folder, as
    /// [`super::folder_export::FolderTarget::write`] says.
    pub(super) async fn write_files(
        &self,
        folder: &Path,
        files: &[FolderFile],
        check: &LibraryFolderCheck,
    ) -> Result<(), FolderRefusal> {
        let refused = |why: String| FolderRefusal::nothing_landed(folder, why);
        let writes = files
            .iter()
            .map(|file| artifact_of(folder, &self.folder, file))
            .collect::<Result<Vec<_>, _>>()?;
        let placed = self.probe(self.folder.clone()).await.map_err(refused)?;
        // A library's folder the project does not list is found on the
        // disk (#4306), where the folder really lies (#4348).
        let listed = self.list_folder().await;
        check.judge(&placed, listed).map_err(refused)?;
        for write in &writes {
            self.refuse_link_on_way(folder, &write.key).await?;
        }
        self.make_folder(self.folder.clone())
            .await
            .map_err(refused)?;
        for (landed, (write, file)) in writes.into_iter().zip(files).enumerate() {
            self.land_below(write).await.map_err(|why| FolderRefusal {
                at: folder.join(&file.name),
                why,
                landed,
            })?;
        }
        Ok(())
    }

    fn said(&self, failure: &Failure) -> String {
        match failure {
            Failure::NotBound => not_bound(&self.project),
            other => failure_text(
                other,
                "the project the export writes in",
                "the store could not write it",
            ),
        }
    }

    /// Where `key` lies. A place the store holds under another bound root
    /// than the project's own is refused: the project is not bound then.
    async fn probe(&self, key: StoreKey) -> Result<Placement, String> {
        match self.stamp.ask(Effect::ProbeArtifact(key)).await? {
            EffectResult::ArtifactProbed(Ok(placed)) if placed.root == self.root => Ok(placed),
            EffectResult::ArtifactProbed(Ok(_)) => Err(not_bound(&self.project)),
            EffectResult::ArtifactProbed(Err(failure)) => Err(self.said(&failure)),
            other => Err(answered_else(&other)),
        }
    }

    async fn land(&self, effect: Effect) -> Result<(), String> {
        match self.stamp.ask(effect).await? {
            EffectResult::ArtifactWritten(answer) => answer.map_err(|why| self.said(&why)),
            other => Err(answered_else(&other)),
        }
    }

    /// What the export's folder holds, one level; a missing answer is said
    /// as a failure the check refuses.
    async fn list_folder(&self) -> Result<Vec<Listed>, Failure> {
        match self
            .stamp
            .ask(Effect::ListFolder(self.folder.clone()))
            .await
        {
            Ok(EffectResult::FolderListed(listed)) => listed,
            Ok(other) => Err(Failure::Io(answered_else(&other))),
            Err(why) => Err(Failure::Io(why)),
        }
    }

    async fn make_folder(&self, folder: StoreKey) -> Result<(), String> {
        self.land(Effect::MakeArtifactFolder(folder)).await
    }

    /// Land `write`, its folders below the export's own made first.
    async fn land_below(&self, write: ArtifactWrite) -> Result<(), String> {
        let way = write.key.names().len().saturating_sub(1);
        let parent = write
            .key
            .names()
            .take(way)
            .skip(self.folder.names().len())
            .try_fold(self.folder.clone(), |key, name| key.join(name))
            .map_err(|error| error.to_string())?;
        if parent != self.folder {
            self.make_folder(parent).await?;
        }
        self.land(Effect::WriteArtifact(write)).await
    }

    /// Refuse a link at the place `key` or on its way below the export's
    /// folder, `folder` on the disk (#2983).
    async fn refuse_link_on_way(&self, folder: &Path, key: &StoreKey) -> Result<(), FolderRefusal> {
        for (at, path) in self.places_on_way(folder, key)? {
            let refused = |why: String| FolderRefusal::nothing_landed(&path, why);
            let placed = self.probe(at).await.map_err(refused)?;
            if placed.link {
                return Err(refused(self.said(&Failure::LinkAtName)));
            }
            if placed.kind == PlaceKind::Nothing {
                break;
            }
        }
        Ok(())
    }

    /// The key and the path of each place from below the export's folder,
    /// `folder` on the disk, down to `key`.
    fn places_on_way(
        &self,
        folder: &Path,
        key: &StoreKey,
    ) -> Result<Vec<(StoreKey, PathBuf)>, FolderRefusal> {
        let mut at = self.folder.clone();
        let mut path = folder.to_path_buf();
        let mut places = Vec::new();
        for name in key.names().skip(self.folder.names().len()) {
            path.push(&*String::from_utf8_lossy(name));
            at = at
                .join(name)
                .map_err(|error| FolderRefusal::nothing_landed(&path, error.to_string()))?;
            places.push((at.clone(), path.clone()));
        }
        Ok(places)
    }
}

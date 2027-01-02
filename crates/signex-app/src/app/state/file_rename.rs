//! May a file of a project be renamed, what the rename holds meanwhile and
//! what its end means, as core operations of [`DocumentState`] (ADR-0006).
//! The lease, the libraries, the sheets' references and the folder on disk
//! are the shell's answers; the worker, the dialog and Messages are its too.

use std::path::{Path, PathBuf};

use signex_types::project::LibraryEntryKind;

use super::document_kinds::{has_sheet_extension, refuse_other_kinds_name};
use super::project_case::fold_of;
use super::reads::{ProjectReads, WholeRead};
use super::scope::path_is_under;
use super::{DocumentState, LoadedProject, MovedProjectDir, ProjectId, RenamedFile};
use crate::app::core::project::paths::path_key_with;
use crate::app::file_extension::has_extension;
use crate::app::parent_reference_disk::{ParentDisk, ParentDiskOutcomes};
use crate::app::path_ops::{
    FileRenameKind, FileRenameRequest, PathOpId, PathOpKind, ReferencePlan, RenameIoError,
};
use crate::app::project_entry_disk::EntryPatch;
use crate::app::project_sheets::lexically_normalize;

const BEING_SAVED: &str = "The project file is still being saved; try again in a moment.";

/// What the Rename dialog asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RenameQuestion {
    pub(crate) file: PathBuf,
    /// The owning project as the dialog opened.
    pub(crate) project: Option<ProjectId>,
    /// Its place among the open projects, as the dialog knows it.
    pub(crate) row: Option<usize>,
    pub(crate) typed: String,
    /// The project itself is renamed, not a file of it.
    pub(crate) is_project: bool,
}

impl RenameQuestion {
    /// Whether `now` asks for the same rename. The project's place may have
    /// changed since.
    pub(crate) fn is_still(&self, now: &Self) -> bool {
        self.file == now.file
            && self.project == now.project
            && self.is_project == now.is_project
            && self.typed == now.typed
    }

    fn name(&self) -> &str {
        self.typed.trim()
    }
}

/// The sheets of another project, or open loose ones, that place a file.
#[derive(Debug, Default)]
pub(crate) struct PlacedElsewhere {
    pub(crate) parents: Vec<PathBuf>,
    /// Why some sheet could not be ruled out.
    pub(crate) unknown: Option<String>,
}

/// What the check asks the shell, each only when its turn comes.
pub(crate) struct RenameAnswers<'a> {
    /// The folder the file is in was moved away and is still gone.
    pub(crate) moved_away: &'a dyn Fn(&Path) -> Option<&'a MovedProjectDir>,
    /// The library open read-only for want of its Git history that a move of
    /// the file would write into.
    pub(crate) history_missing: &'a dyn Fn(&Path) -> Option<String>,
    /// The references of the project at a row to the file, under a new name.
    pub(crate) references: &'a dyn Fn(usize, &str) -> ReferencePlan,
    /// Who places it, the given project left out.
    pub(crate) placed_elsewhere: &'a dyn Fn(Option<ProjectId>) -> PlacedElsewhere,
}

/// A rename that may go on.
#[derive(Debug)]
pub(crate) enum CheckedRename {
    /// It has that name already.
    SameName,
    /// A project library's file, to this path: the library has checks of its
    /// own.
    Library(PathBuf),
    File {
        to: PathBuf,
        new_name: String,
        plan: ReferencePlan,
    },
}

/// Why a file is not renamed.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RenameRefusal {
    /// The dialog says it.
    Said(String),
    /// So does Messages, in words of its own.
    Logged { shown: String, log: String },
    /// A library open read-only for want of its Git history holds the file.
    HistoryMissing(String),
    /// The project file is read-only and could not follow.
    ReadOnlyProject,
    /// These sheets place the file and are read-only.
    ReadOnlyParents(Vec<PathBuf>),
}

impl RenameRefusal {
    fn said(why: &str) -> Self {
        Self::Said(why.to_owned())
    }
}

/// A registered rename: its slot, and every file it holds meanwhile.
#[derive(Debug)]
pub(crate) struct RegisteredRename {
    pub(crate) id: PathOpId,
    pub(crate) files: Vec<PathBuf>,
}

/// The parents that follow a renamed file in memory.
#[derive(Debug)]
pub(crate) enum ParentsFollow {
    /// Every planned one; what could not follow is the person's to know.
    All(ReferencePlan),
    /// Its project is not open: only those already written on disk, so that
    /// a later save cannot put the old name back. `was_closed` when it was
    /// open as the rename began.
    Written {
        plan: ReferencePlan,
        was_closed: bool,
    },
}

/// A rename whose file moved.
#[derive(Debug)]
pub(crate) struct RenameLanded {
    /// What changed in its project; `None` when that is not open.
    pub(crate) renamed: Option<RenamedFile>,
    pub(crate) patch: EntryPatch,
    pub(crate) parents: ParentsFollow,
}

impl DocumentState {
    /// The new name of a file, when another file the Model knows sits in the
    /// same folder under it: a project's file, sheet, board or library, or an
    /// open tab. The file itself (a case-only rename) is no clash. A file
    /// only on disk is left to the worker, which refuses to overwrite it.
    pub(crate) fn rename_name_clash(&self, asked: &RenameQuestion) -> Option<String> {
        let name = asked.name();
        if asked.is_project || name.is_empty() || name.contains(['/', '\\']) {
            return None;
        }
        let candidate = asked.file.parent()?.join(name);
        let owner = (asked.project.and_then(|id| self.project_by_id(id)))
            .or_else(|| self.projects.get(asked.row?));
        let fold = fold_of(owner);
        let key = |path: &Path| path_key_with(&lexically_normalize(path), fold);
        let wanted = key(&candidate);
        if wanted == key(&asked.file) {
            return None;
        }
        let of_projects = self.projects.iter().flat_map(files_of);
        let tabs = self.tabs.iter().map(|tab| tab.path.clone());
        (of_projects.chain(tabs))
            .any(|known| key(&known) == wanted)
            .then(|| name.to_owned())
    }

    /// The sheets a rename waits for before it is checked: a sheet's rename
    /// re-points the sheets of its project, so they are of one state first.
    /// `None` when it renames no sheet of an open project.
    pub(crate) fn rename_waits_for(&self, asked: &RenameQuestion) -> Option<WholeRead> {
        if asked.is_project || !is_sheet(&asked.file) {
            return None;
        }
        let project = match asked.project {
            Some(id) => self.project_by_id(id)?,
            None => self.projects.get(asked.row?)?,
        };
        Some(WholeRead::of_project(project, ProjectReads::Sheets))
    }

    /// May the file of `asked` have its new name? In this order: the name,
    /// what runs on the file, a library, and what the rename would write
    /// besides the file. `asked.row` is where the project is now.
    pub(crate) fn check_file_rename(
        &self,
        asked: &RenameQuestion,
        answers: &RenameAnswers<'_>,
    ) -> Result<CheckedRename, RenameRefusal> {
        let file = asked.file.as_path();
        check_new_name(file, asked.name())?;
        let folder = (file.parent())
            .ok_or_else(|| RenameRefusal::said("Target file has no parent directory."))?;
        let to = folder.join(asked.name());
        if to == file {
            return Ok(CheckedRename::SameName);
        }
        if let Some(moves) = self.folder_moves(file, (answers.moved_away)(file)) {
            return Err(RenameRefusal::Said(moves.line(file, "rename")));
        }
        (self.refuse_rename_overlap(file, &to)).map_err(RenameRefusal::Said)?;
        self.refuse_rename_while_read(file)?;
        // A project library moves its entry, mount and open documents
        // together once the file rename lands (#739).
        if self.listed_library_kind(asked.row, file).is_some() {
            return Ok(CheckedRename::Library(to));
        }
        // No writes into a library open read-only for want of its Git
        // history (mockup row 138): moving a loose file inside it is one.
        if let Some(library) = (answers.history_missing)(file) {
            return Err(RenameRefusal::HistoryMissing(library));
        }
        let project = asked.row.and_then(|row| self.projects.get(row));
        // The move also rewrites the saved `.snxprj` (#2904).
        if project.is_some_and(|p| self.read_only_project_save(p.id).is_some()) {
            return Err(RenameRefusal::ReadOnlyProject);
        }
        // Planned before the file moves, while the walk can still reach it.
        // Only a schematic sheet can be placed; any other file skips the walk
        // so a malformed sheet cannot raise a notice.
        let plan = (asked.row.filter(|_| is_sheet(file)))
            .map(|row| (answers.references)(row, asked.name()))
            .unwrap_or_default();
        let owner = asked.project.or(project.map(|p| p.id));
        refuse_placed_elsewhere(file, (answers.placed_elsewhere)(owner))?;
        // A read-only parent would refuse the re-point after the file moved,
        // breaking the hierarchy (#1402).
        if !plan.read_only_parents.is_empty() {
            return Err(RenameRefusal::ReadOnlyParents(plan.read_only_parents));
        }
        Ok(CheckedRename::File {
            to,
            new_name: asked.name().to_owned(),
            plan,
        })
    }

    /// Refuse a rename whose source or destination collides with a move or
    /// delete still running. The text leads with the cause.
    pub(crate) fn refuse_rename_overlap(&self, from: &Path, to: &Path) -> Result<(), String> {
        (self.refuse_start_while_path_op(from, "renamed"))
            .and_then(|()| self.refuse_start_while_path_op(to, "renamed"))
            .map_err(|error| error.to_string())
    }

    /// An open still reading the file would land on the old path after the
    /// move, and a save of that tab would recreate it (#1096); a recovery
    /// check would lose the copy it finds (#1323); a restore would rewrite
    /// the old path.
    fn refuse_rename_while_read(&self, file: &Path) -> Result<(), RenameRefusal> {
        let opening =
            (self.pending_opens.find_under(file)).or_else(|| self.recovery_check_under(file));
        if let Some(opening) = opening {
            return Err(RenameRefusal::Logged {
                shown: "This file is still opening; rename it once it has opened.".into(),
                log: format!(
                    "Rename of {} refused: {} is still opening.",
                    file.display(),
                    opening.display()
                ),
            });
        }
        let Some(restoring) = self.pending_restores.find_under(file) else {
            return Ok(());
        };
        let label = restoring.file_name().map_or_else(
            || restoring.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        Err(RenameRefusal::Logged {
            shown: "A History restore of this file is still running; rename it once the restore \
                    has finished."
                .into(),
            log: format!("Rename refused: a History restore of {label} is still running."),
        })
    }

    /// A file at or under `target` whose recovery check has not reported.
    fn recovery_check_under(&self, target: &Path) -> Option<PathBuf> {
        let mut projects = self.projects.iter();
        let owner = projects.find(|p| path_is_under(target, p.dir(), p.case_fold));
        let fold = fold_of(owner);
        (self.recovery_check_due.iter())
            .chain(self.autosave.checking_paths())
            .find(|path| path_is_under(path, target, fold))
            .cloned()
    }

    /// The kind the project at `row` lists the library at `file` as.
    pub(crate) fn listed_library_kind(
        &self,
        row: Option<usize>,
        file: &Path,
    ) -> Option<LibraryEntryKind> {
        let data = &self.projects.get(row?)?.data;
        (data.libraries.iter())
            .find(|entry| data.resolve_library_path(entry) == file)
            .map(|entry| entry.kind)
    }

    /// The project at `row`, whose file `from` may now move to `to`: refused
    /// on a name another open board or diagram has, while the project file
    /// is busy, unless `admit` lets it into the folder, and for a planned
    /// parent its answer does not cover.
    pub(crate) fn check_rename_start<C: Fn(&Path) -> bool>(
        &self,
        row: Option<usize>,
        [from, to]: [&Path; 2],
        plan: &ReferencePlan,
        admit: impl FnOnce(ProjectId) -> Result<C, String>,
    ) -> Result<(ProjectId, PathBuf), String> {
        let project = (row.and_then(|row| self.projects.get(row)))
            .ok_or("The owning project is no longer open.")?;
        // A board already open at the new name, though its file is not on
        // disk (an unsaved board) (#2971).
        if self.pcb_path_clash(from, to) {
            return Err("A board with that name is already open.".into());
        }
        // The same for a diagram, whose edits stay held with its tab closed.
        if self.block_diagram_path_clash(from, to) {
            return Err("A block diagram with that name is open or has unsaved changes.".into());
        }
        (self.refuse_start_while_path_op(&project.path, "renamed"))
            .map_err(|error| error.to_string())?;
        // Its save would put the old name back (#1821).
        if self.document_saves.is_saving(&project.path) {
            return Err(BEING_SAVED.into());
        }
        let covers = admit(project.id)?;
        // A parent the store may not write would keep the old name for good.
        match plan.rewrites.iter().find(|r| !covers(&r.parent)) {
            Some(outside) => Err(format!(
                "{} places this sheet and lies outside the project folder, so it could not \
                 follow the new name.",
                outside.parent.display()
            )),
            None => Ok((project.id, project.path.clone())),
        }
    }

    /// Register the move of `moved`, from and to, in project `owner`. Opening
    /// or saving one of `dependents`, which the worker reads or rewrites, is
    /// refused meanwhile: a saved reference may exist only on disk (#1849).
    pub(crate) fn register_rename(
        &mut self,
        kind: PathOpKind,
        owner: ProjectId,
        moved: [PathBuf; 2],
        dependents: Vec<PathBuf>,
    ) -> RegisteredRename {
        let fold = self.fold_for_project(owner);
        let files = [moved.as_slice(), dependents.as_slice()].concat();
        let id =
            (self.pending_path_ops).begin_with_dependents(kind, moved.into(), dependents, fold);
        // A background read of the old file (project Replace) is out of date.
        self.note_documents_changed();
        RegisteredRename { id, files }
    }

    /// Nothing holds the files of the rename `id` any more.
    pub(crate) fn finish_rename(&mut self, id: PathOpId) {
        self.pending_path_ops.finish(id);
    }

    /// The worker of a rename ended, with `disk` what it did to the saved
    /// parents. When the file moved, its project lists the new name; the open
    /// documents and the parents follow after that, by the shell. `Err`:
    /// nothing in memory changed.
    pub(crate) fn rename_landed(
        &mut self,
        request: &FileRenameRequest,
        result: Result<EntryPatch, RenameIoError>,
        disk: &ParentDiskOutcomes,
    ) -> Result<RenameLanded, RenameIoError> {
        self.finish_rename(request.id);
        let patch = result?;
        // The file moved on disk: a background read of it is out of date.
        self.note_document_written_behind_engines();
        // By id: the project renamed in is not always the active one (#54).
        let renamed = (request.owner)
            .and_then(|id| self.follow_renamed_file(id, &request.from, &request.to, &patch));
        let FileRenameKind::Document(plan) = &request.kind;
        let parents = if renamed.is_some() {
            ParentsFollow::All(plan.clone())
        } else {
            ParentsFollow::Written {
                plan: written_only(plan, disk),
                was_closed: request.owner.is_some(),
            }
        };
        Ok(RenameLanded {
            renamed,
            patch,
            parents,
        })
    }
}

fn is_sheet(file: &Path) -> bool {
    has_extension(file, "snxsch")
}

/// The files `project` names: its own, its sheets, its board, and its
/// libraries with their folders.
fn files_of(project: &LoadedProject) -> Vec<PathBuf> {
    let (dir, data) = (project.dir(), &project.data);
    let mut files = vec![project.path.clone()];
    files.extend(data.sheets.iter().map(|sheet| dir.join(&sheet.filename)));
    files.extend(data.pcb_file.iter().map(|board| dir.join(board)));
    for entry in &data.libraries {
        let library = data.resolve_library_path(entry);
        files.extend(library.parent().map(Path::to_path_buf));
        files.push(library);
    }
    files
}

/// The name rules. A separator would leave the folder, and a native file
/// keeps its extension: without it no editor or project reference finds it.
fn check_new_name(file: &Path, name: &str) -> Result<(), RenameRefusal> {
    if name.is_empty() {
        return Err(RenameRefusal::said("Name cannot be empty."));
    }
    if name.contains(['/', '\\']) {
        return Err(RenameRefusal::said("Name cannot contain path separators."));
    }
    let named = Path::new(name);
    let extension = |path: &Path| path.extension().and_then(|e| e.to_str()).map(str::to_owned);
    let old = extension(file);
    if old == extension(named) {
        return Ok(());
    }
    let must_stay = match old {
        Some(ext) => format!("The file extension must stay \".{ext}\"."),
        None => "This file has no extension; the new name cannot add one.".to_owned(),
    };
    // A sheet given another kind's extension is also told which kind's.
    let other_kind = (has_sheet_extension(file))
        .then(|| refuse_other_kinds_name(named).err())
        .flatten();
    Err(RenameRefusal::Said(match other_kind {
        Some(why) => format!("{why}. {must_stay}"),
        None => must_stay,
    }))
}

/// Another open project's sheets that place the file are not re-pointed by
/// its rename: refuse rather than leave their symbols dangling.
fn refuse_placed_elsewhere(file: &Path, placed: PlacedElsewhere) -> Result<(), RenameRefusal> {
    let shown = if !placed.parents.is_empty() {
        let names: Vec<String> = (placed.parents.iter())
            .map(|parent| parent.display().to_string())
            .collect();
        format!(
            "Another open project or an open sheet places this sheet and would be left pointing \
             at the old name: {}",
            names.join(", ")
        )
    } else if let Some(why) = placed.unknown {
        format!(
            "Whether another project or open sheet places this sheet cannot be ruled out ({why}). \
             Try again once the project has been read."
        )
    } else {
        return Ok(());
    };
    let log = format!("Rename of {} refused: {shown}", file.display());
    Err(RenameRefusal::Logged { shown, log })
}

fn written_only(plan: &ReferencePlan, disk: &ParentDiskOutcomes) -> ReferencePlan {
    let is_written = |parent: &Path| disk.get(parent).is_some_and(ParentDisk::is_written);
    ReferencePlan {
        rewrites: (plan.rewrites.iter())
            .filter(|rewrite| is_written(&rewrite.parent))
            .cloned()
            .collect(),
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "file_rename_tests.rs"]
mod tests;

//! How an asked save goes (ADR-0006: the handler plans, the router runs), as
//! core operations of [`DocumentState`]: whether it is written now, waits, or
//! is refused, and what it expects to find at its file. The subject that
//! asked is a value of every one of them. The app side, which encodes the
//! document and runs the write, is `handlers/document_files/save_port.rs`,
//! `save_async.rs` and `project_save.rs`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use signex_commands::admission::{ScopeRefusal, ScopeTarget, Subject};
use signex_io::{OriginClass, StoreKey};
use signex_types::format::SnxSchematic;
use signex_types::format_version::FormatVersionError;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::DocumentState;
use crate::app::core::ports::admission::{Action, Admitted, EffectTarget, NotAdmitted};
use crate::app::core::save_refusal::SaveRefusal;
use crate::app::core::unbound_save::UnboundSave;
use crate::app::path_ops::PathOpId;
use crate::app::read_only_project::ReadOnlyProjectSave;
use crate::app::root_binding::folder_key;
use crate::app::state::ProjectId;
use crate::library::NewLibraryDefaults;
use crate::persist::{ContentHash, ProjectWritePlan};

/// The catalog row a save is admitted as.
const SAVE_DOCUMENT: &str = "save_document";

/// What refuses every save of a held board.
enum BoardSaveRefusal {
    /// A failed History restore dropped the board of its tab.
    NotReadAgain,
    /// Its format token.
    NewerFormat(String),
}

/// What refuses every save of a held project.
enum ProjectSaveRefusal {
    BehindDisk,
    NewerFormat(ReadOnlyProjectSave),
}

/// The refusal a format gives a document from a newer minor.
fn newer_format(refusal: FormatVersionError) -> SaveRefusal {
    SaveRefusal::NewerFormat(refusal.found().unwrap_or_default().to_owned())
}

/// How a write is compared with its file before it lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiskCheck {
    /// Refuse when the file changed or is gone (Ctrl+S). A Save As to
    /// another file replaces what is there when it runs: the dialog asked.
    Compare,
    /// Refuse when the file changed or its folder is gone; write it when only
    /// the file is gone.
    CompareWritingMissing,
    /// Write over what the refused save found, as the person chose on its
    /// card; a later change asks again.
    Overwrite,
}

/// What a save expects to find at its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SaveExpect {
    /// The version the document was loaded or last saved as; nothing, when
    /// none was ever recorded, so a file found there is never replaced
    /// unasked.
    Recorded,
    /// [`Self::Recorded`], or a file that is gone (a Save As onto the
    /// sheet's own file).
    RecordedOrAbsent,
    /// Exactly what the person was shown and chose to replace (the card's
    /// Overwrite, and Re-create for `None`): a later change asks again.
    Seen(Option<ContentHash>),
    /// What a read right before the write finds: a Save As to another file,
    /// whose replacement the dialog asked about.
    Found,
}

/// How a save asked by a subject goes.
pub(crate) enum SavePlan {
    /// It is written now, under this stamp.
    Write(AdmittedSave),
    /// The answer to the file's last write was lost: one read says what the
    /// file holds, then the save is asked again.
    ReadFirst(AdmittedSave),
    /// It runs again once the write of its file still running ends.
    Queued,
    /// It runs again once its folder's bind answered.
    WaitsForBind,
}

/// What Ctrl+S writes on a tab with no save of its own, in this order.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct TabSavePlan {
    /// The active sheet, when it is open. Its refusal stops the whole save.
    pub(crate) sheet: Option<PathBuf>,
    /// The board. Its refusal is reported, and the projects are still saved.
    pub(crate) board: Option<PathBuf>,
    /// The projects written if dirty: the active one, then the one that names
    /// the board, when that is another (a New PCB names it there).
    pub(crate) projects: Vec<ProjectId>,
}

/// An admitted save: its stamp, its file and who asked.
pub(crate) struct AdmittedSave {
    pub(crate) admitted: Admitted,
    pub(crate) key: StoreKey,
    pub(crate) asked_by: Subject,
}

/// Where a saved file lies: whose folder must be bound for it.
pub(crate) struct SavePlace {
    /// The open project that owns it; `None` for a file of no project.
    pub(crate) project: Option<ProjectId>,
    pub(crate) folder: PathBuf,
    /// The open sheet the save is of: under a Save As, not the file.
    pub(crate) sheet: PathBuf,
    pub(crate) is_save_as: bool,
}

impl DocumentState {
    /// How the save to `path` asked by `asked_by` goes; `save_as_from` is the
    /// sheet it writes when `path` is a Save As's target. A save that is not
    /// written now is kept here until it runs. `is_binding` says whether the
    /// bind of a project's folder still runs.
    pub(crate) fn plan_save(
        &mut self,
        path: &Path,
        save_as_from: Option<&Path>,
        asked_by: Subject,
        is_binding: impl Fn(ProjectId) -> bool,
    ) -> Result<SavePlan> {
        let place = self.save_place(path, save_as_from);
        let is_writing = self.document_saves.is_store_writing(path);
        if self.document_saves.is_store_write_overdue(path)
            || (is_writing && save_as_from.is_some())
        {
            anyhow::bail!(
                "{} was not saved: the last save of that file has not been answered by the store \
                 yet; save again once it has (Messages says when)",
                place.sheet.display()
            );
        }
        if is_writing {
            let mark = self.pending_path_ops.next_mark();
            self.queue_store_save((path.to_path_buf(), asked_by), mark);
            return Ok(SavePlan::Queued);
        }
        if self.save_waits_for_bind(path, &place, &asked_by, is_binding) {
            let from = save_as_from.map(Path::to_path_buf);
            self.hold_save_for_bind((path.to_path_buf(), asked_by), from);
            return Ok(SavePlan::WaitsForBind);
        }
        let save = self.admit_save(path, &place, asked_by, EffectTarget::Exact)?;
        let is_lost = self.document_saves.lost_store_write(path).is_some();
        // A Save As reads its target itself before it writes.
        if is_lost && save_as_from.is_none() {
            return Ok(SavePlan::ReadFirst(save));
        }
        Ok(SavePlan::Write(save))
    }

    /// Where the save to `path` lies.
    pub(crate) fn save_place(&self, path: &Path, save_as_from: Option<&Path>) -> SavePlace {
        // A project file is its own project's, whatever shares its folder.
        let owner = (self.projects.iter().find(|project| project.path == path))
            .or_else(|| self.project_owning(path));
        SavePlace {
            project: owner.map(|project| project.id),
            folder: owner.map_or_else(
                || path.parent().unwrap_or(path).to_path_buf(),
                |project| project.dir().to_path_buf(),
            ),
            sheet: save_as_from.unwrap_or(path).to_path_buf(),
            is_save_as: save_as_from.is_some(),
        }
    }

    /// Whether the save of `path` waits for its folder's bind. A person's save
    /// of a loose sheet whose folder is not bound asks for the bind (it starts
    /// at the end of this update), also after a refusal: the person may have
    /// given access since. An agent's never does.
    pub(crate) fn save_waits_for_bind(
        &mut self,
        path: &Path,
        place: &SavePlace,
        asked_by: &Subject,
        is_binding: impl Fn(ProjectId) -> bool,
    ) -> bool {
        if let Some(project) = place.project {
            return is_binding(project);
        }
        if self.admission.confines_a_person() || asked_by.origin() != OriginClass::Person {
            return false;
        }
        let Some(folder) = folder_key(&place.folder) else {
            return false;
        };
        if self.admission.is_loose_bind_running(&folder) {
            return true;
        }
        let is_unbound = self.admission.is_loose_refused(&folder)
            || !self.admission.loose_folders().any(|f| *f == folder);
        if is_unbound {
            self.forget_loose_refusal(&folder);
            self.want_loose_document(path);
        }
        is_unbound
    }

    /// Whether `place` is a folder of no project whose bind was refused.
    pub(crate) fn is_loose_place_refused(&self, place: &SavePlace) -> bool {
        place.project.is_none()
            && folder_key(&place.folder).is_some_and(|key| self.admission.is_loose_refused(&key))
    }

    /// The stamp of `asked_by`'s save of `path` in `place`; `reach` is the
    /// file alone, or everything under it for a creation.
    pub(crate) fn admit_save(
        &self,
        path: &Path,
        place: &SavePlace,
        asked_by: Subject,
        reach: fn(StoreKey) -> EffectTarget,
    ) -> Result<AdmittedSave> {
        let key = folder_key(path)
            .ok_or_else(|| anyhow::anyhow!("{} cannot be named as a store key", path.display()))?;
        let action = Action::of(crate::command::catalog::metadata_for_str(SAVE_DOCUMENT));
        let target = match place.project {
            Some(_) => ScopeTarget::ProjectReference,
            None => ScopeTarget::ProjectlessDocument,
        };
        let on = reach(key.clone());
        match self.admit_document_command(&asked_by, &action, place.project, target, on) {
            // A whole-store scope is made of every bound root, another
            // project's included: one of them must hold this sheet.
            Ok(admitted) if is_within_write_roots(&admitted, &key) => Ok(AdmittedSave {
                admitted,
                key,
                asked_by,
            }),
            Ok(_) | Err(NotAdmitted::Scope(ScopeRefusal::RootNotBound(_))) => {
                Err(self.unbound_save(path, place, &asked_by))
            }
            Err(refused) => Err(anyhow::anyhow!(
                "{} was not saved: it was not admitted: {refused}",
                path.display()
            )),
        }
    }

    /// The refusal of a save into a folder no root of its stamp holds. An
    /// agent's save of a loose sheet has no root a bind could give it, so it
    /// names the rule instead of a failed bind.
    pub(crate) fn unbound_save(
        &self,
        path: &Path,
        place: &SavePlace,
        asked_by: &Subject,
    ) -> anyhow::Error {
        if place.project.is_none() && asked_by.origin() != OriginClass::Person {
            return anyhow::anyhow!(
                "{} was not saved: it lies in no open project and in no folder this run was \
                 given, and an agent saves only inside those. The person at the window can save it",
                path.display()
            );
        }
        let reason = match place.project {
            Some(project) => self.admission.project_refusal(project),
            None => folder_key(&place.folder).and_then(|key| self.admission.loose_refusal(&key)),
        };
        UnboundSave {
            // A Save As into a project's folder is no save of that project:
            // its way out is another pick.
            project: place.project.filter(|_| !place.is_save_as),
            sheet: place.sheet.clone(),
            folder: place.folder.clone(),
            reason: reason.cloned(),
        }
        .into()
    }

    /// What a save checked as `check` expects at `target`.
    pub(crate) fn save_expectation(
        &self,
        check: DiskCheck,
        target: &Path,
        is_save_as: bool,
    ) -> SaveExpect {
        match check {
            DiskCheck::Compare if is_save_as => SaveExpect::Found,
            DiskCheck::Compare => SaveExpect::Recorded,
            DiskCheck::CompareWritingMissing => SaveExpect::RecordedOrAbsent,
            // No refusal recorded what was found: compared again, so the
            // person sees what they would replace.
            DiskCheck::Overwrite => (self.document_saves.seen_version(target))
                .map_or(SaveExpect::Recorded, SaveExpect::Seen),
        }
    }

    /// What the file held when the document at `source` was loaded or last
    /// saved, for a write that compares with it.
    pub(crate) fn recorded_version(
        &self,
        expect: SaveExpect,
        source: &Path,
    ) -> Option<ContentHash> {
        match expect {
            SaveExpect::Seen(_) | SaveExpect::Found => None,
            SaveExpect::Recorded | SaveExpect::RecordedOrAbsent => {
                self.document_saves.baseline(source)
            }
        }
    }

    /// The board of the PCB at `path`, unless it is stale or read-only.
    pub(crate) fn saveable_board(&self, path: &Path) -> Result<&PcbBoard> {
        self.board_to_save(path).map_err(|refusal| match refusal {
            BoardSaveRefusal::NotReadAgain => anyhow::anyhow!(
                "{} could not be re-read after a History restore, so the board in memory \
                 is stale; close and reopen the tab (saving now would undo the restore)",
                path.display()
            ),
            BoardSaveRefusal::NewerFormat(_) => anyhow::anyhow!(
                "{} opened read-only (newer format) — not saved",
                path.display()
            ),
        })
    }

    /// The board a save of the PCB held at `path` writes, or what refuses
    /// every save of it.
    fn board_to_save(&self, path: &Path) -> Result<&PcbBoard, BoardSaveRefusal> {
        let board = (self.pcb_board(path)).ok_or(BoardSaveRefusal::NotReadAgain)?;
        match &board.unknown.newer_minor_source {
            Some(token) => Err(BoardSaveRefusal::NewerFormat(token.clone())),
            None => Ok(board),
        }
    }

    /// What refuses every save of the PCB held at `path`, as
    /// [`Self::saveable_board`] finds it.
    pub(crate) fn board_save_refusal(&self, path: &Path) -> Option<SaveRefusal> {
        self.board_to_save(path).err().map(|refusal| match refusal {
            BoardSaveRefusal::NotReadAgain => SaveRefusal::StaleContent,
            BoardSaveRefusal::NewerFormat(token) => SaveRefusal::NewerFormat(token),
        })
    }

    /// What refuses every save of the sheet at `path`: the writer's check.
    pub(crate) fn sheet_save_refusal(&self, path: &Path) -> Option<SaveRefusal> {
        let sheet = self.engines.get(path)?.document();
        SnxSchematic::refuse_save_of(sheet).err().map(newer_format)
    }

    /// What refuses every save of the symbol at `path` but a person's own.
    pub(crate) fn symbol_save_refusal(&self, path: &Path) -> Option<SaveRefusal> {
        let draft = &self.symbol_editors.get(path)?.draft;
        draft.is_read_only().then_some(SaveRefusal::Repaired)
    }

    /// The bytes of the board at `path`; a copy gets `copy_id` (#2172).
    pub(crate) fn encode_board(&self, path: &Path, copy_id: Option<Uuid>) -> Result<Vec<u8>> {
        let mut board = self.saveable_board(path)?.clone();
        if let Some(id) = copy_id {
            board.uuid = id;
        }
        let text = signex_types::format::SnxPcb::new(board)
            .write_string()
            .with_context(|| format!("encode PCB {}", path.display()))?;
        Ok(text.into_bytes())
    }

    /// Everything the write of project `project_id` needs, taken before the
    /// worker starts; `defaults` are what a library it creates starts with.
    /// Also ends the Project tab's typing run, so what is typed after a save
    /// is its own undo step.
    pub(crate) fn plan_project_write(
        &mut self,
        project_id: ProjectId,
        defaults: NewLibraryDefaults,
    ) -> Result<ProjectWritePlan> {
        if let Some(history) = self.general_history.get_mut(&project_id) {
            history.close_run();
        }
        let project = self
            .project_by_id(project_id)
            .with_context(|| format!("project {project_id:?} vanished before write"))?;
        let mut pending: Vec<_> = project
            .pending_libraries
            .iter()
            .map(|(id, spec)| (*id, spec.clone()))
            .collect();
        // A stable order, so the entries land in the file the same way on
        // every save.
        pending.sort_by(|a, b| a.1.lib_path.cmp(&b.1.lib_path));
        Ok(ProjectWritePlan {
            project_id,
            path: project.path.clone(),
            snapshot: project.data.clone(),
            fold: project.case_fold,
            pending,
            defaults,
        })
    }

    /// Refuse a save project `project_id` may not have now; a refused save
    /// writes and creates nothing.
    pub(crate) fn refuse_project_save(&self, project_id: ProjectId) -> Result<()> {
        let project = self
            .project_by_id(project_id)
            .with_context(|| format!("project {project_id:?} is no longer loaded"))?;
        self.refuse_while_path_op(&project.path, "saved")?;
        self.refuse_project_while_delete_pending(project_id, "saved")?;
        self.refuse_during_branch_switch(&project.path)?;
        // Before any pending library is created, so a refused save writes
        // nothing.
        match self.lasting_project_refusal(project_id) {
            Some(ProjectSaveRefusal::BehindDisk) => anyhow::bail!(
                "{} changed on disk with the branch switch and the project kept its \
                 earlier content; close and reopen the project to read it before saving",
                project.path.display()
            ),
            Some(ProjectSaveRefusal::NewerFormat(refusal)) => {
                return Err(anyhow::Error::new(refusal));
            }
            None => {}
        }
        for spec in project.pending_libraries.values() {
            self.refuse_while_path_op(&spec.lib_path, "created")?;
        }
        Ok(())
    }

    /// What refuses every save of project `project_id`, passing reasons left
    /// out.
    fn lasting_project_refusal(&self, project_id: ProjectId) -> Option<ProjectSaveRefusal> {
        // A branch switch rewrote the file but the project could not reopen
        // from it (#3076): this content is the old branch's, so it is not
        // written over the new file.
        if self.projects_behind_disk.contains(&project_id) {
            return Some(ProjectSaveRefusal::BehindDisk);
        }
        // A project read from a newer minor is read-only.
        self.read_only_project_save(project_id)
            .map(ProjectSaveRefusal::NewerFormat)
    }

    /// What refuses every save of project `project_id`, as
    /// [`Self::refuse_project_save`] finds it.
    pub(crate) fn project_save_refusal(&self, project_id: ProjectId) -> Option<SaveRefusal> {
        let refusal = self.lasting_project_refusal(project_id)?;
        Some(match refusal {
            ProjectSaveRefusal::BehindDisk => SaveRefusal::StaleContent,
            ProjectSaveRefusal::NewerFormat(refusal) => newer_format(refusal.source),
        })
    }

    /// Refuse a save of `path` while a rename or delete of it, or of a
    /// directory above it, runs; with `queued_before`, only operations
    /// registered before that id refuse (a save queued then).
    pub(crate) fn refuse_save_while_path_op_before(
        &self,
        path: &Path,
        queued_before: Option<PathOpId>,
    ) -> Result<()> {
        let blocking = match queued_before {
            Some(next) => self.pending_path_ops.blocking_save_before(path, next),
            None => self.pending_path_ops.blocking_save(path),
        };
        match blocking {
            Some(conflict) => {
                anyhow::bail!(crate::app::path_ops::refusal(&conflict, path, "saved"))
            }
            None => Ok(()),
        }
    }

    /// Refuse to write `path` (`outcome` is "saved", "restored", ...) while a
    /// rename or delete of it, or of a directory above it, is in flight.
    pub(crate) fn refuse_while_path_op(&self, path: &Path, outcome: &str) -> Result<()> {
        match self.pending_path_ops.blocking_write(path) {
            Some(conflict) => {
                anyhow::bail!(crate::app::path_ops::refusal(&conflict, path, outcome))
            }
            None => Ok(()),
        }
    }

    /// Why the project at `project_id` cannot be saved or closed now, when a
    /// delete under its folder is pending: its entry is pruned when the delete
    /// finishes, and the project file would meanwhile still list the file.
    pub(crate) fn refuse_project_while_delete_pending(
        &self,
        project_id: ProjectId,
        outcome: &str,
    ) -> Result<()> {
        let Some(project) = self.projects.iter().find(|p| p.id == project_id) else {
            return Ok(());
        };
        match self.pending_path_ops.delete_under(project.dir()) {
            Some(path) => anyhow::bail!(
                "A delete of {} is still running, so the project {} was not {outcome}. \
                 Try again once it finishes.",
                crate::app::path_ops::leaf(&path),
                project.data.name
            ),
            None => Ok(()),
        }
    }

    /// Refuse a write of `path` while the branch switch of a repository that
    /// holds it runs: it would race the checkout. Compared under the identity
    /// rule, so another spelling of the repository's folder is refused too.
    pub(crate) fn refuse_during_branch_switch(&self, path: &Path) -> Result<()> {
        let under = |root: &Path| {
            let key = self.document_path_key(path);
            Path::new(&key).starts_with(Path::new(&self.document_path_key(root)))
        };
        match &self.branch_switch {
            Some(root) if path.starts_with(root) || under(root) => anyhow::bail!(
                "A branch switch of {} is still running, so {} was left alone",
                root.display(),
                path.display()
            ),
            _ => Ok(()),
        }
    }

    /// The refusal a save of project `project_id` meets when it is read-only;
    /// see [`ReadOnlyProjectSave`].
    pub(crate) fn read_only_project_save(
        &self,
        project_id: ProjectId,
    ) -> Option<ReadOnlyProjectSave> {
        let project = self.project_by_id(project_id)?;
        let source = project.data.refuse_save().err()?;
        Some(ReadOnlyProjectSave {
            project: project.data.name.clone(),
            path: project.path.clone(),
            source,
        })
    }

    /// What Ctrl+S writes on a tab with no save of its own that shows
    /// `board`, or no board; `sheet` is the one in view, which the caller
    /// names.
    pub(crate) fn plan_tab_save(
        &self,
        sheet: Option<&Path>,
        board: Option<PathBuf>,
    ) -> TabSavePlan {
        let sheet = sheet.filter(|path| self.engines.contains_key(*path));
        let naming = (board.as_deref())
            .and_then(|path| self.project_naming_board(path))
            .filter(|id| Some(*id) != self.active_project);
        TabSavePlan {
            sheet: sheet.map(Path::to_path_buf),
            board,
            projects: self.active_project.into_iter().chain(naming).collect(),
        }
    }

    /// The project whose `pcb_file` is the board at `path`.
    fn project_naming_board(&self, path: &Path) -> Option<ProjectId> {
        self.projects
            .iter()
            .find(|p| {
                (p.data.pcb_file.as_deref().map(str::trim))
                    .is_some_and(|file| !file.is_empty() && p.dir().join(file) == path)
            })
            .map(|p| p.id)
    }

    /// Refuse a save of `path` while a branch switch of its folder or a
    /// History restore of it runs.
    pub(crate) fn refuse_save_while_restoring(&self, path: &Path) -> Result<()> {
        self.refuse_during_branch_switch(path)?;
        if !self.pending_restores.contains(path) {
            return Ok(());
        }
        anyhow::bail!(
            "A History restore of {} is still running, so the save was refused",
            super::sheet_refs::file_label(path)
        )
    }
}

/// Whether a root the stamp may write holds `key`.
fn is_within_write_roots(admitted: &Admitted, key: &StoreKey) -> bool {
    let roots = admitted.scope().confine().write();
    roots.iter().any(|root| key.starts_with(root))
}

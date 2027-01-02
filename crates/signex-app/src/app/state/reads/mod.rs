//! The queries that may need files which are not open (ADR-0006, "One IO
//! path", note 2026-12-30). Each is planned and completed here and reads
//! nothing itself: `wants` names what is still to be read, `answer` makes the
//! answer from the open documents and what landed. The shell
//! (`command/queries/reading.rs`) runs the reads between the two, through the
//! document store and under the asker's own admission.

use std::path::{Path, PathBuf};

use signex_commands::admission::{ScopeTarget, Subject};
use signex_io::{BindRefusal, StoreKey};
use signex_types::lexical_path::lexically_normalize;
use signex_types::listed_files::{may_read_as_board, may_read_as_sheet};

use super::queries::{QueryAnswer, QueryRefusal};
use super::{DocumentState, LoadedProject, ProjectId};
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::OperandValues;
use crate::app::core::ports::admission::{Action, EffectTarget, NotAdmitted};
use crate::app::core::ports::effect::{Effect, Issued};
use crate::app::root_binding::folder_key;
use crate::app::unread_sheets::UnreadReason;

mod compare_variants;
mod diff_pairs;
mod edit;
mod power_tree;
mod rail_budget;
mod sheet_set;
mod sheets;
mod start_page;
mod variant_parts;
mod whole;

pub(crate) use sheet_set::{no_sheet_listed, refuse_over};
pub(crate) use sheets::{BoardUnread, BodiesAt, BodiesRead, SheetReads, bodies_at};
pub(crate) use start_page::StartPage;
pub(crate) use variant_parts::parts_of_reads;
pub(crate) use whole::{ProjectReads, ProjectTaken, ReadScope, WholeRead};

/// The queries of the core that may read files, as the app registers them.
pub(crate) const READING_QUERIES: &[(&str, ReadingQuery)] = &[
    ("compare_variants", compare_variants::COMPARE_VARIANTS),
    ("list_diff_pairs", diff_pairs::LIST_DIFF_PAIRS),
    ("query_power_tree", power_tree::QUERY_POWER_TREE),
    ("query_rail_budget", rail_budget::QUERY_RAIL_BUDGET),
];

/// One step of a reading query, over its project and what has landed so far.
type ReadStep<T> = fn(
    &DocumentState,
    &CallContext<()>,
    &OperandValues,
    &LoadedProject,
    &SheetReads,
) -> Result<T, QueryRefusal>;

/// A query that may need files which are not open.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ReadingQuery {
    /// Which open documents the answer joins with files: one of them that is
    /// behind a branch switch holds the query back.
    pub(crate) reads: ProjectReads,
    /// The open project the query is about.
    pub(crate) project:
        fn(&DocumentState, &CallContext<()>, &OperandValues) -> Result<ProjectId, QueryRefusal>,
    /// What is still to be read; empty when nothing is. Reads nothing. The
    /// project is the one `project` named: its path may have changed since,
    /// so the operands are not asked for it again.
    pub(crate) wants: ReadStep<Vec<Wanted>>,
    /// The completion half: the answer from memory and the landed reads, as
    /// an owned job a worker runs.
    pub(crate) answer: ReadStep<AnswerJob>,
}

/// The work of an answer, with everything it needs.
pub(crate) type AnswerJob = Box<dyn FnOnce() -> QueryAnswer + Send>;

/// A file a query still needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Wanted {
    Sheet(PathBuf),
    /// The project file a sheet names for its symbol bodies.
    Bodies(PathBuf),
    Board(PathBuf),
}

impl Wanted {
    pub(crate) fn path(&self) -> &Path {
        match self {
            Self::Sheet(path) | Self::Bodies(path) | Self::Board(path) => path,
        }
    }

    /// Whether the file has the name it is wanted under; a sheet or a board
    /// without the name of one is not read.
    pub(crate) fn has_its_name(&self) -> bool {
        self.misnamed().is_none()
    }

    /// The reason word of a file that is not read for its name, and the rule
    /// in words.
    pub(crate) fn misnamed(&self) -> Option<(UnreadReason, String)> {
        let (named, reason) = match self {
            Self::Sheet(path) => (may_read_as_sheet(path), UnreadReason::NotASheet),
            Self::Board(path) => (may_read_as_board(path), UnreadReason::NotABoard),
            Self::Bodies(_) => return None,
        };
        let why = named.err()?;
        let rule = why.strip_prefix("is not read: ").unwrap_or(&why);
        Some((reason, rule.to_string()))
    }
}

/// Whether the files of a project can be read through the store now.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReadPlace {
    /// Its folder is being bound or moved.
    Running,
    /// Its folder is bound where it is, under this root.
    Bound(StoreKey),
    /// It is not bound; why, when the store refused the bind.
    Unbound(Option<BindRefusal>),
}

/// Which state of the open documents and their files a query reads. It moves
/// when a document is opened, reloaded, saved or closed, when a file or a
/// folder is renamed, moved or deleted, when the reload of a document starts,
/// and when a branch switch starts or lands. An edit does not move it: an open
/// sheet is taken as it is held when the answer is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReadRevision {
    documents: u64,
    branch_switches: u64,
    reloads: u64,
    /// The sheet content count when a branch switch last changed files.
    files_changed_at: u64,
}

/// Whether a query may read a project now.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Settled {
    Yes,
    /// A branch switch over its folder has not finished, or one of its open
    /// documents is being read again.
    NotYet,
    /// Its files changed and it was kept open as it was: it has to be closed
    /// and opened again.
    BehindItsFiles,
    /// This open sheet or board holds the branch before a switch: it was not
    /// read again since.
    SheetBehindSwitch(PathBuf),
}

/// Whether `path`, its `.` and `..` resolved by text, lies under `folder`.
pub(crate) fn lies_under(folder: &Path, path: &Path) -> bool {
    lexically_normalize(path).starts_with(lexically_normalize(folder))
}

/// Why the store refused a bind, for the caller of a query. The words of the
/// platform may hold a path, so they are left to the bind's own message.
pub(crate) fn why_not_bound(refusal: &BindRefusal) -> String {
    match refusal {
        BindRefusal::PermissionNeeded(_) => "access to it is not permitted".to_string(),
        BindRefusal::Io(_) => "the system reported an error".to_string(),
        refusal => refusal.to_string(),
    }
}

impl DocumentState {
    pub(crate) fn read_revision(&self) -> ReadRevision {
        ReadRevision {
            documents: self.documents_epoch,
            branch_switches: self.disk_poll.branch_switches(),
            reloads: self.disk_poll.reloads(),
            files_changed_at: self.disk_poll.sheet_files_changed_at(),
        }
    }

    /// Whether a branch switch, of any repository, started after `revision`.
    pub(crate) fn switched_since(&self, revision: ReadRevision) -> bool {
        self.disk_poll.branch_switches() != revision.branch_switches
    }

    /// Whether a branch switch, of any repository, changed files after
    /// `revision`. One that failed and put them back did not.
    pub(crate) fn branch_changed_since(&self, revision: ReadRevision) -> bool {
        self.disk_poll.sheet_files_changed_at() != revision.files_changed_at
    }

    /// The project a query is about: `id`, or the one opened since from the
    /// same `file`, as a branch switch reopens one whose file changed.
    pub(crate) fn project_read(&self, id: ProjectId, file: &Path) -> Option<&LoadedProject> {
        self.project_by_id(id)
            .or_else(|| self.projects.iter().find(|project| project.path == file))
    }

    /// Whether the open documents of `project` that `reads` names and its
    /// files are of one state.
    pub(crate) fn settled(&self, project: &LoadedProject, reads: ProjectReads) -> Settled {
        self.settled_over(&project.path, Some(project.id), reads)
    }

    /// [`Self::settled`] for what `reads` joins with the files in the folder
    /// of `file`: the file of `project`, or a sheet of no project.
    fn settled_over(
        &self,
        file: &Path,
        project: Option<ProjectId>,
        reads: ProjectReads,
    ) -> Settled {
        let folder = file.parent().unwrap_or(file);
        let is_switching = self.refuse_during_branch_switch(file).is_err()
            || (self.branch_switch.as_ref()).is_some_and(|root| lies_under(folder, root));
        let is_read = |path: &Path| {
            let owner = self.document_project(path).map(|owner| owner.id);
            lies_under(folder, path) || (project.is_some() && owner == project)
        };
        if is_switching || self.disk_poll.reloading().any(is_read) {
            return Settled::NotYet;
        }
        if reads == ProjectReads::Files {
            return Settled::Yes;
        }
        if project.is_some_and(|project| self.projects_behind_disk.contains(&project)) {
            return Settled::BehindItsFiles;
        }
        let is_joined = |path: &Path| {
            self.engines.contains_key(path)
                || (reads == ProjectReads::SheetsAndBoards && self.pcb_board(path).is_some())
        };
        let behind = (self.document_saves.behind_switch())
            .filter(|path| is_joined(path) && is_read(path))
            .min();
        behind.map_or(Settled::Yes, |path| {
            Settled::SheetBehindSwitch(path.to_path_buf())
        })
    }

    /// Where the files of `project` are read. `is_binding`: a bind of it
    /// runs now. That is asked first: while a folder moves, the root it had
    /// is still recorded.
    pub(crate) fn read_place(&self, project: ProjectId, is_binding: bool) -> ReadPlace {
        if is_binding || self.project_folder_renames.contains(&project) {
            return ReadPlace::Running;
        }
        let folder = self.project_by_id(project).map(|project| project.dir());
        let current = folder.and_then(folder_key);
        match (self.admission.project_root(project), current) {
            (Some(root), Some(current)) if *root == current => ReadPlace::Bound(current),
            _ => ReadPlace::Unbound(self.admission.project_refusal(project).cloned()),
        }
    }

    /// The admitted read of `path` in `project`, for `subject`, under the
    /// query's own catalog row `action`. `Ok(None)`: `path` is not under
    /// `root`.
    pub(crate) fn admit_query_read(
        &self,
        subject: &Subject,
        action: &Action,
        project: ProjectId,
        root: &StoreKey,
        path: &Path,
    ) -> Result<Option<Issued>, NotAdmitted> {
        let key = folder_key(&lexically_normalize(path));
        let Some(key) = key.filter(|key| key.starts_with(root)) else {
            return Ok(None);
        };
        let target = ScopeTarget::ProjectReference;
        let on = EffectTarget::Exact(key.clone());
        let admitted = self.admit_document_command(subject, action, Some(project), target, on)?;
        Effect::ReadDocument(key)
            .issue(&admitted)
            .map(Some)
            .map_err(NotAdmitted::Issue)
    }
}

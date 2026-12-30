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

use super::queries::{QueryAnswer, QueryRefusal};
use super::{DocumentState, LoadedProject, ProjectId};
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::OperandValues;
use crate::app::core::ports::admission::{Action, EffectTarget, NotAdmitted};
use crate::app::core::ports::effect::{Effect, Issued};
use crate::app::root_binding::folder_key;

mod diff_pairs;
mod sheets;

pub(crate) use sheets::SheetReads;

/// The queries of the core that may read files, as the app registers them.
pub(crate) const READING_QUERIES: &[(&str, ReadingQuery)] =
    &[("list_diff_pairs", diff_pairs::LIST_DIFF_PAIRS)];

/// A query that may need files which are not open.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ReadingQuery {
    /// The open project the query is about.
    pub(crate) project:
        fn(&DocumentState, &CallContext<()>, &OperandValues) -> Result<ProjectId, QueryRefusal>,
    /// What is still to be read; empty when nothing is. Reads nothing. The
    /// project is the one `project` named: its path may have changed since,
    /// so the operands are not asked for it again.
    pub(crate) wants: fn(
        &DocumentState,
        &CallContext<()>,
        &OperandValues,
        &LoadedProject,
        &SheetReads,
    ) -> Result<Vec<Wanted>, QueryRefusal>,
    /// The completion half: the answer from memory and the landed reads, as
    /// an owned job a worker runs.
    pub(crate) answer: fn(
        &DocumentState,
        &CallContext<()>,
        &OperandValues,
        &LoadedProject,
        &SheetReads,
    ) -> Result<AnswerJob, QueryRefusal>,
}

/// The work of an answer, with everything it needs.
pub(crate) type AnswerJob = Box<dyn FnOnce() -> QueryAnswer + Send>;

/// A file a query still needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Wanted {
    Sheet(PathBuf),
    /// The project file a sheet names for its symbol bodies.
    Bodies(PathBuf),
}

impl Wanted {
    pub(crate) fn path(&self) -> &Path {
        match self {
            Self::Sheet(path) | Self::Bodies(path) => path,
        }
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
/// folder is renamed, moved or deleted, and when a branch switch starts or
/// lands. An edit does not move it: an open sheet is taken as it is held when
/// the answer is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReadRevision {
    documents: u64,
    branch_switches: u64,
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
    /// This open sheet holds the branch before a switch: the read the switch
    /// asked for did not land.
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
        }
    }

    /// The project a query is about: `id`, or the one opened since from the
    /// same `file`, as a branch switch reopens one whose file changed.
    pub(crate) fn project_read(&self, id: ProjectId, file: &Path) -> Option<&LoadedProject> {
        self.project_by_id(id)
            .or_else(|| self.projects.iter().find(|project| project.path == file))
    }

    /// Whether the open documents of `project` and its files are of one state.
    pub(crate) fn settled(&self, project: &LoadedProject) -> Settled {
        let folder = project.dir();
        let is_switching = self.refuse_during_branch_switch(&project.path).is_err()
            || (self.branch_switch.as_ref()).is_some_and(|root| lies_under(folder, root));
        let is_of_project = |path: &Path| {
            lies_under(folder, path)
                || self
                    .document_project(path)
                    .is_some_and(|owner| owner.id == project.id)
        };
        if is_switching || self.disk_poll.reloading().any(is_of_project) {
            return Settled::NotYet;
        }
        if self.projects_behind_disk.contains(&project.id) {
            return Settled::BehindItsFiles;
        }
        // No query here reads a board, so one that is behind holds none back.
        let behind = (self.document_saves.behind_switch())
            .filter(|path| self.engines.contains_key(*path) && is_of_project(path))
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

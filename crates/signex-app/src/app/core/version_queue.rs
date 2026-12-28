//! The project commits asked for and not finished yet, and the rules they
//! follow: one commit runs per repository, in the order asked for; a newer
//! write of a file merges into its queued commit, never into a running one;
//! a commit of an older write is dropped. The queue reads no clock and does
//! no IO: the shell takes out the commits whose turn it is and says when each
//! ended.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_commands::admission::Subject;

use super::ports::admission::{Admitted, NotAdmitted};
use super::project_id::ProjectId;

#[cfg(test)]
mod tests;

/// A file of a repository: the folder the repository is in, and the file's
/// path below it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RepoFile {
    pub root: PathBuf,
    pub path: PathBuf,
}

/// One commit waiting for its turn.
#[derive(Debug)]
pub struct QueuedCommit {
    pub project: ProjectId,
    pub file: RepoFile,
    /// A path below the root the same commit removes, so a move reads as a
    /// rename in the history (#1219).
    pub removed: Option<PathBuf>,
    pub message: String,
    /// The exact bytes to commit; `None` commits the working file as it is
    /// when the commit runs.
    pub content: Option<Arc<Vec<u8>>>,
    /// Whether the message lists the agent edits of the project's journal
    /// (#2253).
    pub with_summary: bool,
    /// Who asked for the write this commit records; `None`: the window's
    /// person.
    pub asked_by: Option<Subject>,
    /// Admission's answer when the project closed with this commit still
    /// queued: its folder is let go before a later admission could reach it.
    pub(crate) admitted_at_close: Option<Result<Admitted, NotAdmitted>>,
}

impl QueuedCommit {
    /// Whether the commit reads the working file when it runs: it holds no
    /// bytes, or it is a rename, which takes the file from disk whatever
    /// bytes it holds.
    pub fn reads_working_file(&self) -> bool {
        self.content.is_none() || self.removed.is_some()
    }

    /// Take over `newer`, a later write of the same file. Its message and
    /// whether that has a summary go together. A removed path stays: the
    /// move is not recorded yet.
    fn merge(&mut self, newer: Self, on_merge: OnMerge) {
        let Self {
            project,
            file: _,
            removed,
            message,
            content,
            with_summary,
            asked_by,
            admitted_at_close,
        } = newer;
        if on_merge == OnMerge::Relabel {
            self.message = message;
            self.with_summary = with_summary;
        }
        self.project = project;
        self.content = content;
        self.asked_by = asked_by;
        self.admitted_at_close = admitted_at_close;
        if removed.is_some() {
            self.removed = removed;
        }
    }
}

/// What a write that merges into a queued commit does to its message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnMerge {
    Relabel,
    /// The queued message is not this write's to replace (a History restore's
    /// "Restore X").
    KeepMessage,
}

/// What became of a commit asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub enum Enqueued {
    /// It waits for its turn, on its own or merged into a queued commit.
    Waits,
    /// A newer write of the file is recorded or queued already.
    Outdated,
}

/// A commit asked for while its project's folder moved; the paths are as
/// they were named then.
#[derive(Debug, Clone)]
pub struct DeferredCommit {
    pub project: ProjectId,
    pub file: PathBuf,
    pub removed: Option<PathBuf>,
    pub message: String,
    pub on_merge: OnMerge,
    /// Whether the message may carry the agent edit summary; a restore's
    /// never does.
    pub may_summarise: bool,
    pub asked_by: Option<Subject>,
}

/// A commit taken out to run.
#[derive(Debug)]
struct RunningCommit {
    project: ProjectId,
    file: RepoFile,
    reads_working_file: bool,
}

/// The project commits of the workspace; see the module docs for the rules.
#[derive(Debug, Default)]
pub struct VersionQueue {
    queued: Vec<QueuedCommit>,
    running: Vec<RunningCommit>,
    deferred: Vec<DeferredCommit>,
    /// The newest save asked to be committed, per file.
    newest: HashMap<RepoFile, u64>,
    /// Folders the guard refused to start a repository in (#1205), each said
    /// once until a commit succeeds or its project closes.
    paused: HashSet<PathBuf>,
}

impl VersionQueue {
    /// Queue `commit`. `sequence` is the position of its write in the
    /// document-save ledger, `0` for a write that has none.
    ///
    /// A restore (bytes without a sequence) does not merge into a commit that
    /// carries bytes: those are a save's, possibly the user's last, and would
    /// then be in neither the file nor the history.
    pub fn enqueue(&mut self, commit: QueuedCommit, sequence: u64, on_merge: OnMerge) -> Enqueued {
        if !self.is_newest_write(&commit.file, sequence) {
            return Enqueued::Outdated;
        }
        let is_restore = sequence == 0 && commit.content.is_some();
        let merges_into = self
            .queued
            .iter_mut()
            .rev()
            .find(|queued| queued.file == commit.file)
            .filter(|queued| !(is_restore && queued.content.is_some()));
        match merges_into {
            Some(queued) => queued.merge(commit, on_merge),
            None => self.queued.push(commit),
        }
        Enqueued::Waits
    }

    /// Note the write at `sequence` of `file`; `false` when a newer one was
    /// noted before.
    fn is_newest_write(&mut self, file: &RepoFile, sequence: u64) -> bool {
        if sequence == 0 {
            return true;
        }
        let newest = self.newest.entry(file.clone()).or_default();
        if sequence < *newest {
            return false;
        }
        *newest = sequence;
        true
    }

    /// Take out the commits whose turn it is, each with what `ready` gives
    /// it: the first queued of every repository with none running. `ready`
    /// answers `None` for a commit that must wait (its project's folder is
    /// being bound); the later ones of its repository then wait too. It may
    /// take the stamp a closing project left on the commit.
    pub(crate) fn start<T>(
        &mut self,
        mut ready: impl FnMut(&mut QueuedCommit) -> Option<T>,
    ) -> Vec<(QueuedCommit, T)> {
        let mut waiting = HashSet::new();
        let mut started = Vec::new();
        for mut commit in std::mem::take(&mut self.queued) {
            let root = &commit.file.root;
            let is_free = !waiting.contains(root) && !self.is_running_in(root);
            let with = if is_free { ready(&mut commit) } else { None };
            match with {
                Some(with) => {
                    self.running.push(RunningCommit {
                        project: commit.project,
                        file: commit.file.clone(),
                        reads_working_file: commit.reads_working_file(),
                    });
                    started.push((commit, with));
                }
                None => {
                    waiting.insert(commit.file.root.clone());
                    self.queued.push(commit);
                }
            }
        }
        started
    }

    /// A commit of `path` in the repository at `root` runs, for a test of
    /// what waits for it.
    #[cfg(test)]
    pub(crate) fn note_running(&mut self, project: ProjectId, root: &Path, path: &str) {
        self.running.push(RunningCommit {
            project,
            file: RepoFile {
                root: root.to_path_buf(),
                path: path.into(),
            },
            reads_working_file: false,
        });
    }

    fn is_running_in(&self, root: &Path) -> bool {
        self.running.iter().any(|running| running.file.root == root)
    }

    /// The commit running in the repository at `root` ended.
    pub(crate) fn finish(&mut self, root: &Path) {
        self.running.retain(|running| running.file.root != root);
    }

    /// Keep `commit` until its project's folder has moved.
    pub(crate) fn defer(&mut self, commit: DeferredCommit) {
        self.deferred.push(commit);
    }

    /// The commits kept while the folder of `project` moved, in the order
    /// asked for.
    pub(crate) fn take_deferred(&mut self, project: ProjectId) -> Vec<DeferredCommit> {
        let (taken, kept) = std::mem::take(&mut self.deferred)
            .into_iter()
            .partition(|commit| commit.project == project);
        self.deferred = kept;
        taken
    }

    pub(crate) fn has_deferred(&self, project: ProjectId) -> bool {
        self.deferred_of(project).next().is_some()
    }

    /// What [`Self::take_deferred`] would take.
    pub(crate) fn deferred_of(&self, project: ProjectId) -> impl Iterator<Item = &DeferredCommit> {
        (self.deferred.iter()).filter(move |commit| commit.project == project)
    }

    /// `project` closes and its folder is still bound: ask `admit` now for
    /// each of its queued commits.
    pub(crate) fn admit_closing(
        &mut self,
        project: ProjectId,
        mut admit: impl FnMut(&QueuedCommit) -> Result<Admitted, NotAdmitted>,
    ) {
        for commit in &mut self.queued {
            if commit.project == project {
                commit.admitted_at_close = Some(admit(commit));
            }
        }
    }

    /// Whether a commit of `project` is queued or running, which holds the
    /// release of its folder.
    pub(crate) fn has_commits_of(&self, project: ProjectId) -> bool {
        self.queued.iter().any(|commit| commit.project == project)
            || self.running.iter().any(|commit| commit.project == project)
    }

    /// The projects with a commit queued or running; one with several comes
    /// as often.
    pub(crate) fn projects(&self) -> impl Iterator<Item = ProjectId> {
        let running = self.running.iter().map(|commit| commit.project);
        running.chain(self.queued.iter().map(|commit| commit.project))
    }

    /// The app goes: drop the queued commits of `project`. Their files.
    pub(crate) fn take_queued(&mut self, project: ProjectId) -> Vec<RepoFile> {
        let (taken, kept): (Vec<_>, _) = std::mem::take(&mut self.queued)
            .into_iter()
            .partition(|commit| commit.project == project);
        self.queued = kept;
        taken.into_iter().map(|commit| commit.file).collect()
    }

    /// The file of `project` whose commit runs, if one does.
    pub(crate) fn running_of(&self, project: ProjectId) -> Option<&RepoFile> {
        (self.running.iter())
            .find(|commit| commit.project == project)
            .map(|commit| &commit.file)
    }

    /// The first queued commit of `project` that lists its agent edits.
    pub(crate) fn first_with_summary(&self, project: ProjectId) -> Option<&QueuedCommit> {
        self.queued
            .iter()
            .find(|commit| commit.project == project && commit.with_summary)
    }

    /// The queued commits, in order.
    pub fn queued(&self) -> &[QueuedCommit] {
        &self.queued
    }

    /// The files with a commit queued or running; one with both comes twice.
    pub fn files(&self) -> impl Iterator<Item = &RepoFile> {
        let running = self.running.iter().map(|commit| &commit.file);
        running.chain(self.queued.iter().map(|commit| &commit.file))
    }

    /// How many files have a commit queued or running in a repository
    /// `counts` names.
    pub fn files_committing(&self, counts: impl Fn(&Path) -> bool) -> usize {
        self.files()
            .filter(|file| counts(&file.root))
            .collect::<HashSet<_>>()
            .len()
    }

    /// The files a commit still has to read from disk. A History restore of
    /// one waits, or that commit would record the restored bytes as its own.
    pub fn files_read_from_disk(&self) -> impl Iterator<Item = &RepoFile> {
        let running = (self.running.iter())
            .filter(|commit| commit.reads_working_file)
            .map(|commit| &commit.file);
        let queued = (self.queued.iter())
            .filter(|commit| commit.reads_working_file())
            .map(|commit| &commit.file);
        running.chain(queued)
    }

    /// The guard refused a repository in `root`; whether that is news.
    pub(crate) fn pause(&mut self, root: &Path) -> bool {
        self.paused.insert(root.to_path_buf())
    }

    /// The next refusal in `root` is news again.
    pub(crate) fn forget_pause(&mut self, root: &Path) {
        self.paused.remove(root);
    }

    pub fn is_paused(&self, root: &Path) -> bool {
        self.paused.contains(root)
    }
}

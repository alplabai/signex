//! The commit summary's read of a project's edit journal, through the
//! `JournalReader` port (IO grant series S5a). Admission stamps the read
//! for the window's subject on the update thread, at the project's own
//! bind; the commit's job performs it. A project's close reads once for
//! the commits still waiting, before its folder is released, and they use
//! that answer. See `docs/AGENT_JOURNALS.md`, "Commit message summary".

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use signex_commands::admission::Subject;
use signex_io::{JournalKind, JournalRead, StoreKey};

use super::append::Journal;
use super::said::{UNREACHABLE, read_failure_words, unread};
use crate::app::core::ports::admission::{Admitted, NotAdmitted};
use crate::app::core::ports::effect::{
    Effect, EffectResult, InstalledPorts, IssueRefused, NotPerformed, Performer,
};
use crate::app::root_binding::folder_key;
use crate::app::{ProjectId, Signex};
use crate::ignore::IgnoreResult as _;

/// Why a commit made at quit has no summary: nothing is held then.
const QUIT_BEFORE_READ: &str = "the app quit before the journal could be read";

/// A journal's bytes (`None`: there is none), or why they could not be read.
pub(crate) type ReadAnswer = Result<Option<Vec<u8>>, String>;

/// The answer of the read a project's close makes for its commits, filled
/// once, before the folder is released.
#[derive(Clone)]
pub(crate) struct ClosingRead {
    folder: PathBuf,
    answer: Arc<OnceLock<ReadAnswer>>,
}

impl ClosingRead {
    fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_path_buf(),
            answer: Arc::default(),
        }
    }

    /// Whether a commit's job or a close's read holds it besides the state.
    fn is_held(&self) -> bool {
        Arc::strong_count(&self.answer) > 1
    }

    /// The first answer stands; a later one is dropped.
    fn fill(&self, answer: ReadAnswer) {
        (self.answer.set(answer)).ignore("an answer already there is the one the commits use");
    }

    /// Fill it as a read that failed for `why`, unless it is answered.
    pub(crate) fn fail(&self, why: &str) {
        self.fill(Err(unread(&self.folder, Journal::Edits, why)));
    }
}

/// A read of one of a project's journals, stamped, to be performed in a
/// job.
pub(crate) struct AdmittedRead {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    read: JournalRead,
    folder: PathBuf,
    journal: Journal,
}

impl AdmittedRead {
    /// The read of `journal` in `folder`, whose project's root is `root`,
    /// under the stamp `admitted`, through `ports`.
    pub(crate) fn new(
        ports: Arc<InstalledPorts>,
        admitted: Admitted,
        root: StoreKey,
        folder: &Path,
        journal: Journal,
    ) -> Self {
        Self {
            ports,
            admitted,
            read: JournalRead {
                project: root,
                kind: journal.kind(),
            },
            folder: folder.to_path_buf(),
            journal,
        }
    }

    /// The stamp it is performed under.
    #[cfg(test)]
    pub(crate) fn admitted(&self) -> &Admitted {
        &self.admitted
    }

    /// Perform the read and wait for its answer (bounded for an answer
    /// kept, as every performed effect is).
    pub(crate) fn run(self) -> ReadAnswer {
        let Self {
            ports,
            admitted,
            read,
            folder,
            journal,
        } = self;
        let unread = |why: &str| unread(&folder, journal, why);
        let done = Performer::within(&ports, admitted, |performer| {
            performer.perform(Effect::ReadJournal(read))
        });
        match done {
            Ok(EffectResult::JournalRead(Ok(bytes))) => Ok(bytes),
            Ok(EffectResult::JournalRead(Err(failure))) => {
                Err(unread(&read_failure_words(&failure)))
            }
            Ok(_) => Err(unread("the journal reader answered something else")),
            Err(NotPerformed::Refused(IssueRefused::OutsideTarget(_))) => Err(unread(UNREACHABLE)),
            Err(NotPerformed::Refused(refused)) => {
                Err(unread(&format!("it was not admitted: {refused}")))
            }
            Err(NotPerformed::Lost) => Err(unread("the journal reader dropped the read")),
            Err(NotPerformed::Overdue) => Err(unread("the journal reader did not answer in time")),
        }
    }
}

/// Where a commit's summary gets the journal from.
pub(crate) enum SummaryRead {
    /// Read in the commit's job. A read refused once the project's close
    /// read for it (the release follows that read) takes the close's answer.
    Now(Box<AdmittedRead>, ClosingRead),
    /// The close's answer.
    Closed(ClosingRead),
    /// Not read, and why.
    Unread(String),
}

impl SummaryRead {
    /// The journal's bytes, or why there are none to list.
    pub(crate) fn read(self) -> ReadAnswer {
        match self {
            Self::Now(read, slot) => read
                .run()
                .or_else(|why| slot.answer.get().cloned().unwrap_or(Err(why))),
            Self::Closed(slot) => slot.answer.get().cloned().unwrap_or_else(|| {
                Err(unread(
                    &slot.folder,
                    Journal::Edits,
                    "the read at its project's close did not answer",
                ))
            }),
            Self::Unread(why) => Err(why),
        }
    }
}

/// The read a project's close makes for its commits, run after its
/// journal flush and before its release.
pub(crate) struct ClosingJob {
    slot: ClosingRead,
    read: AdmittedRead,
}

impl ClosingJob {
    /// The folder read.
    pub(crate) fn folder(&self) -> &Path {
        &self.slot.folder
    }

    /// The slot this job fills, for whoever finds the job failed first.
    pub(crate) fn slot(&self) -> ClosingRead {
        self.slot.clone()
    }

    /// Read within `limit`, then fill the slot; a read still running then
    /// is left to end on its own (ADR-0008 D4) and counts as failed.
    pub(crate) fn run_within(self, limit: Duration) {
        use crate::io_ports::worker::{NoAnswer, run_detached_within};
        let Self { slot, read } = self;
        let why = match run_detached_within(limit, move || read.run()) {
            Ok(answer) => return slot.fill(answer),
            Err(NoAnswer::TimedOut) => "the read did not finish before the close's time ran out",
            Err(NoAnswer::Panicked) => "the read failed: it panicked",
            Err(NoAnswer::NotStarted) => "the read failed: it could not start",
        };
        let answer = Err(unread(&slot.folder, Journal::Edits, why));
        slot.fill(answer);
    }
}

impl Signex {
    /// How the queued commit of `project`'s repository in `folder` gets
    /// its summary; `None` while it waits (a bind or a closing read of the
    /// project runs). The journal is read as `asked_by`, the asker of the
    /// save the commit records; `None`: the window's person.
    pub(crate) fn summary_read(
        &mut self,
        project: ProjectId,
        folder: &Path,
        asked_by: Option<Subject>,
    ) -> Option<SummaryRead> {
        summary_read(self, project, folder, asked_by)
    }

    /// `project` is released: the read its close makes for the commits
    /// that want a summary, if any; stamped now, before its release.
    pub(crate) fn closing_summary_read(&mut self, project: ProjectId) -> Option<ClosingJob> {
        closing_summary_read(self, project)
    }

    /// Drop the closing reads no commit or close uses any more.
    pub(crate) fn forget_unused_closing_reads(&mut self) {
        forget_unused_closing_reads(self)
    }
}

fn forget_unused_closing_reads(app: &mut Signex) {
    let pending = &app.document_state.pending_git_commits;
    (app.agent.closing_reads).retain(|project, slot| {
        slot.is_held()
            || pending
                .iter()
                .any(|commit| commit.summary == Some(*project))
    });
}

fn summary_read(
    app: &mut Signex,
    project: ProjectId,
    folder: &Path,
    asked_by: Option<Subject>,
) -> Option<SummaryRead> {
    let quitting = app.agent.journal.quit_started();
    let at_quit = || SummaryRead::Unread(unread(folder, Journal::Edits, QUIT_BEFORE_READ));
    if app.agent.journal_binds_running.contains(&project) {
        return quitting.then(at_quit);
    }
    let is_open = (app.document_state.projects.iter()).any(|open| open.id == project);
    let root = app.document_state.admission.project_root(project);
    if is_open && root.is_some() && root == folder_key(folder).as_ref() {
        return Some(match admit_read(app, project, folder, asked_by) {
            Ok(read) => {
                let slot = (app.agent.closing_reads.entry(project))
                    .or_insert_with(|| ClosingRead::new(folder));
                slot.folder = folder.to_path_buf();
                SummaryRead::Now(Box::new(read), slot.clone())
            }
            Err(why) => SummaryRead::Unread(why),
        });
    }
    match app.agent.closing_reads.get(&project) {
        Some(slot) if slot.answer.get().is_none() => quitting.then(at_quit),
        Some(slot) => Some(SummaryRead::Closed(slot.clone())),
        None => Some(SummaryRead::Unread(unread(
            folder,
            Journal::Edits,
            UNREACHABLE,
        ))),
    }
}

fn closing_summary_read(app: &mut Signex, project: ProjectId) -> Option<ClosingJob> {
    let queued = (app.document_state.pending_git_commits.iter())
        .find(|commit| commit.summary == Some(project))
        .map(|commit| (commit.project_root.clone(), commit.asked_by.clone()));
    let (queued, asked_by) = queued.map_or((None, None), |(root, asked)| (Some(root), asked));
    let running = (app.agent.closing_reads.get(&project))
        .filter(|slot| slot.is_held())
        .map(|slot| slot.folder.clone());
    let folder = queued.or(running)?;
    let slot =
        (app.agent.closing_reads.entry(project)).or_insert_with(|| ClosingRead::new(&folder));
    slot.folder.clone_from(&folder);
    let slot = slot.clone();
    if slot.answer.get().is_some() {
        return None;
    }
    // The recorded root must be the folder's own: after a refused rebind it
    // is the old folder, which is not read (the refusal fills the slot).
    match admit_read(app, project, &folder, asked_by) {
        Ok(read) => Some(ClosingJob { slot, read }),
        Err(why) => {
            slot.fill(Err(why));
            None
        }
    }
}

/// Admission's stamp of the read of `project`'s edit journal in `folder`,
/// for `asked_by` (the window's subject when `None`), at the project's own
/// bind of that folder.
fn admit_read(
    app: &Signex,
    project: ProjectId,
    folder: &Path,
    asked_by: Option<Subject>,
) -> Result<AdmittedRead, String> {
    let subject = asked_by.unwrap_or_else(|| app.window_subject());
    let refused = |why: &str| unread(folder, Journal::Edits, why);
    let ports = app
        .effect_ports
        .clone()
        .ok_or_else(|| refused(UNREACHABLE))?;
    let admission = &app.document_state.admission;
    let root = (admission.project_root(project).cloned()).ok_or_else(|| refused(UNREACHABLE))?;
    if folder_key(folder).as_ref() != Some(&root) {
        return Err(refused(UNREACHABLE));
    }
    let admitted = admission
        .admit_journal_read(&subject, project, JournalKind::Edits)
        .map_err(|not| match not {
            // A scope refusal would name the bind state.
            NotAdmitted::Scope(_) => refused(UNREACHABLE),
            other => refused(&format!("it was not admitted: {other}")),
        })?;
    Ok(AdmittedRead::new(
        ports,
        admitted,
        root,
        folder,
        Journal::Edits,
    ))
}

//! One project commit from its turn in the queue to its answer: admitted on
//! the update thread for whoever asked for the write it records, then
//! performed on the blocking pool through the `VersionRecorder` port. The
//! job reads when the file was last recorded first, for the agent edit
//! summary (docs/AGENT_JOURNALS.md, "Commit message summary").

use std::path::Path;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use iced::Task;
use signex_commands::admission::{RootRole, ScopeRefusal, Subject};
use signex_io::StoreKey;
use signex_vcs::{NotRecorded, Recorded, RecordedContent, VersionRecord};

use crate::app::agent::journal::queue::JournalMark;
use crate::app::agent::journal::summary::message_with_agent_summary;
use crate::app::agent::journal::summary_read::SummaryRead;
use crate::app::core::ports::admission::{Admission, Admitted, NotAdmitted};
use crate::app::core::ports::effect::{
    Effect, EffectResult, InstalledPorts, IssueRefused, NotPerformed, Performer,
};
use crate::app::core::version_queue::{QueuedCommit, RepoFile};
use crate::app::root_binding::folder_key;
use crate::app::store_failure::no_version;
use crate::app::{GitCommitFailure, Message, ProjectMsg, Signex};
use crate::io_ports::worker::run_job;

/// What a commit's effects may reach, for a refused reference.
const REACH: &str = "the project folder";

/// Why a commit whose project has no bound folder is not made. It names no
/// bind (Hakan, 2026-12-21).
const UNREACHABLE: &str =
    "the project folder cannot be reached until the project is closed and opened again";

/// What a commit whose turn came does.
pub(super) enum Turn {
    Runs(Box<CommitRun>),
    /// It is not made, and why.
    Refused(String),
}

/// What an admitted commit runs under.
pub(super) struct CommitRun {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    summary: Option<Summary>,
}

/// Where the summary comes from, and the journal lines it waits for.
struct Summary {
    read: SummaryRead,
    journal: JournalMark,
}

/// Admit `commit` for whoever asked for its write: `window` when that is
/// the window's person. Its folder must be the one bound for the project
/// now, or a commit of a folder moved away would start a repository there.
pub(crate) fn admit_commit(
    admission: &Admission,
    window: &Subject,
    commit: &QueuedCommit,
) -> Result<Admitted, NotAdmitted> {
    let folder = folder_key(&commit.file.root);
    if folder.is_none() || admission.project_root(commit.project) != folder.as_ref() {
        return Err(NotAdmitted::Scope(ScopeRefusal::RootNotBound(
            RootRole::Project,
        )));
    }
    let subject = commit.asked_by.as_ref().unwrap_or(window);
    admission.admit_version_record(subject, commit.project)
}

/// Whether `commit` runs now, or is refused; `None` while it waits (its
/// project's folder is being bound, or its summary is being read).
pub(super) fn turn_of(app: &mut Signex, commit: &mut QueuedCommit) -> Option<Turn> {
    if app.commit_waits_for_bind(commit.project) {
        return None;
    }
    let root = &commit.file.root;
    let summary = if commit.with_summary {
        Some(Summary {
            read: app.summary_read(commit.project, root, commit.asked_by.clone())?,
            journal: app.agent.journal.mark(root),
        })
    } else {
        None
    };
    let admitted = commit.admitted_at_close.take().unwrap_or_else(|| {
        admit_commit(&app.document_state.admission, &app.window_subject(), commit)
    });
    Some(match (admitted, app.effect_ports.clone()) {
        (Ok(admitted), Some(ports)) => Turn::Runs(Box::new(CommitRun {
            ports,
            admitted,
            summary,
        })),
        (Err(NotAdmitted::Scope(_)), _) | (Ok(_), None) => Turn::Refused(UNREACHABLE.into()),
        (Err(refused), _) => Turn::Refused(refused.to_string()),
    })
}

/// Make `commit` off the update thread; its answer comes back as
/// `ProjectMsg::GitCommitDone`.
pub(super) fn commit_task(commit: QueuedCommit, run: CommitRun) -> Task<Message> {
    let RepoFile { root, path } = commit.file.clone();
    Task::perform(
        async move {
            run_job(move || make_commit(commit, run))
                .await
                .unwrap_or_else(|error| Err(GitCommitFailure::Failed(error)))
        },
        move |result| {
            Message::Project(ProjectMsg::GitCommitDone {
                project_root: root.clone(),
                rel_path: path.clone(),
                result,
            })
        },
    )
}

/// The commit's job: the new commit's id, `None` when the history holds the
/// same already.
fn make_commit(commit: QueuedCommit, run: CommitRun) -> Result<Option<String>, GitCommitFailure> {
    let CommitRun {
        ports,
        admitted,
        summary,
    } = run;
    let RepoFile { root, path } = &commit.file;
    let failed = |why: String| commit_failed(path, &why);
    let key = |path: &Path| {
        folder_key(&root.join(path)).ok_or_else(|| failed("this platform cannot name it".into()))
    };
    let document = key(path)?;
    let content = match (&commit.removed, &commit.content) {
        (Some(from), _) => RecordedContent::MovedFrom(key(from)?),
        (None, Some(bytes)) => RecordedContent::Bytes(Arc::clone(bytes)),
        (None, None) => RecordedContent::WorkingFile,
    };
    let done = Performer::within(&ports, admitted, |performer| {
        let message = match summary {
            Some(Summary { read, journal }) => message_with_agent_summary(
                root,
                path,
                &commit.message,
                last_commit(performer, &document),
                &journal,
                || read.read(),
            ),
            None => commit.message.clone(),
        };
        performer.perform(Effect::RecordVersion(VersionRecord {
            document,
            content,
            message,
        }))
    });
    match done {
        Ok(EffectResult::VersionRecorded(outcome)) => match outcome {
            Ok(Recorded::Version(id)) => Ok(Some(id)),
            Ok(Recorded::Unchanged) => Ok(None),
            Err(not) => Err(not_recorded(not, root, path)),
        },
        Ok(EffectResult::Unsupported(_)) => Err(failed("no version recorder is installed".into())),
        Ok(_) => Err(failed(
            "the version recorder answered something else".into(),
        )),
        Err(not) => Err(failed(not_performed(&not))),
    }
}

/// When the file at `document` was last committed, or why that could not
/// be read.
fn last_commit(
    performer: &Performer<'_>,
    document: &StoreKey,
) -> Result<Option<DateTime<Utc>>, String> {
    match performer.perform(Effect::ReadLastRecorded(document.clone())) {
        Ok(EffectResult::LastRecorded(Ok(at))) => Ok(at.map(DateTime::from)),
        Ok(EffectResult::LastRecorded(Err(failure))) => Err(no_version(&failure)),
        Ok(EffectResult::Unsupported(_)) => Err("no version history is installed".into()),
        Ok(_) => Err("the version history answered something else".into()),
        Err(not) => Err(not_performed(&not)),
    }
}

fn not_recorded(not: NotRecorded, root: &Path, path: &Path) -> GitCommitFailure {
    match not {
        NotRecorded::HistoryRefused(why) => GitCommitFailure::Refused(why),
        NotRecorded::NoHistory(why) => {
            GitCommitFailure::Failed(format!("open_or_init({}) failed: {why}", root.display()))
        }
        NotRecorded::Failed(why) => commit_failed(path, &why),
        NotRecorded::Store(failure) => {
            let unnamed = "the file could not be read";
            let why = crate::app::store_failure::failure_text(&failure, REACH, unnamed);
            commit_failed(path, &why)
        }
        _ => commit_failed(path, "the version recorder could not say why"),
    }
}

fn commit_failed(path: &Path, why: &str) -> GitCommitFailure {
    GitCommitFailure::Failed(format!("commit_path({}) failed: {why}", path.display()))
}

fn not_performed(not: &NotPerformed) -> String {
    match not {
        NotPerformed::Refused(IssueRefused::OutsideTarget(_)) => {
            format!("it lies outside {REACH}")
        }
        NotPerformed::Refused(refused) => format!("it was not admitted: {refused}"),
        NotPerformed::Lost => "its answer was dropped".into(),
        NotPerformed::Overdue => "it did not answer in time".into(),
    }
}

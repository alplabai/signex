//! Putting a journal line on its queue under the stamp it is written with
//! (IO grant series S4). Admission stamps each line for the project
//! instance it belongs to, at its project's own bind (`admit_journal`), on
//! the update thread; the queue only performs what was stamped. A line for
//! a project whose bind is still running waits for it; one for a project
//! with no bind (refused, never made, or closed before it landed) is not
//! written, and that is said in Messages, never worded as a record made.
//! A line is never stamped by a later open of the project. See
//! `docs/AGENT_JOURNALS.md`, "Writing".

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;
use signex_io::JournalAppend;

use super::append::Journal;
use super::flush::CloseSaid;
use super::queue::{BindHold, JournalMark, Lane, Queued};
use super::said::{UNCONFIRMED, UNREACHABLE, not_written};
use super::summary_read::ClosingJob;
use crate::app::agent::AgentMsg;
use crate::app::core::ports::admission::NotAdmitted;
use crate::app::core::ports::effect::Effect;
use crate::app::root_binding::folder_key;
use crate::app::{Message, ProjectId, Signex};
use crate::io_ports::TimeLimit;

/// What replaces a secret in a line before it is queued.
const REDACTED: &str = "[redacted]";

/// A line not stamped yet: it waits for its project's bind.
#[derive(Clone)]
pub(crate) struct Unstamped {
    pub(super) folder: PathBuf,
    pub(super) journal: Journal,
    pub(super) line: String,
    pub(super) max_lines: u32,
    pub(super) subject: Subject,
    /// Its id on the gate once counted, 0 before.
    pub(super) id: u64,
}

/// A project's lines waiting for its bind, in order, and the hold that
/// keeps the quit path waiting for them.
pub(crate) struct Waiting {
    lines: Vec<Unstamped>,
    hold: BindHold,
}

impl Waiting {
    /// The project's folder was renamed to `to`: the waiting lines are of
    /// `to` (they are stamped for the project's bind, not by folder).
    pub(crate) fn moved(&mut self, to: &Path) {
        for line in &mut self.lines {
            line.folder = to.to_path_buf();
        }
    }
}

/// Where a line went.
enum Placed {
    /// Stamped, for the project and its folder.
    Stamped(ProjectId, PathBuf, Box<Queued>),
    /// Waiting for its project's bind, or refused and said.
    Elsewhere,
}

impl Signex {
    /// Queue `line` about `subject` for the journal `journal` of the open
    /// project whose file is `project_file`: the task that writes it, or
    /// says why it is not written.
    pub(crate) fn enqueue_journal_line(
        &mut self,
        project_file: &Path,
        journal: Journal,
        line: String,
        subject: Subject,
    ) -> Task<Message> {
        enqueue_journal_line(self, project_file, journal, line, subject)
    }

    /// [`Self::enqueue_journal_line`] where no task can be returned: the
    /// line waits until `start_admission_lines` starts it.
    pub(crate) fn hold_journal_line(
        &mut self,
        project_file: &Path,
        journal: Journal,
        line: String,
        subject: Subject,
    ) {
        hold_journal_line(self, project_file, journal, line, subject)
    }

    /// The lines waiting for `project`'s bind, now that it finished:
    /// stamped and queued when it `bound`, else not written and said.
    pub(crate) fn journal_bind_finished(
        &mut self,
        project: ProjectId,
        bound: bool,
    ) -> Task<Message> {
        journal_bind_finished(self, project, bound)
    }

    /// `project` closes: the task that writes its lines that had not
    /// started, after its own writes in flight (bounded), in both queues,
    /// under the stamps they were queued with. Its folder is released only
    /// after this task (`release_project_root`). Lines still waiting for a
    /// bind are not written, and said. `closing`, the summary read the
    /// close makes, runs after the flush within what is left of its time.
    /// `None` when nothing is left.
    pub(crate) fn journal_close_flush(
        &mut self,
        project: ProjectId,
        closing: Option<ClosingJob>,
    ) -> Option<Task<Message>> {
        journal_close_flush(self, project, closing)
    }

    /// Say each line that was not written since this was last asked, as a
    /// drain's failure, so the admission journal's are said once per
    /// project as its write failures are.
    pub(crate) fn report_unwritten_journal_lines(&mut self) -> Task<Message> {
        report_unwritten_journal_lines(self)
    }

    /// `project`'s bind was issued and has not answered yet: its lines
    /// wait for it.
    pub(crate) fn journal_bind_started(&mut self, project: ProjectId) {
        journal_bind_started(self, project)
    }

    /// `project`'s folder rename begins: its lines wait until it ends, and
    /// the mark the move waits for first is that of its writes in flight.
    pub(crate) fn journal_rename_started(&mut self, project: ProjectId) -> JournalMark {
        journal_rename_started(self, project)
    }
}

fn enqueue_journal_line(
    app: &mut Signex,
    project_file: &Path,
    journal: Journal,
    line: String,
    subject: Subject,
) -> Task<Message> {
    match place(app, project_file, journal, line, subject) {
        Placed::Stamped(project, folder, item) => {
            let lane = Lane::of_journal(journal);
            app.agent.queue_of(lane).push(project, &folder, *item)
        }
        Placed::Elsewhere => report_unwritten_journal_lines(app),
    }
}

fn hold_journal_line(
    app: &mut Signex,
    project_file: &Path,
    journal: Journal,
    line: String,
    subject: Subject,
) {
    if let Placed::Stamped(project, folder, item) = place(app, project_file, journal, line, subject)
    {
        let lane = Lane::of_journal(journal);
        app.agent.queue_of(lane).hold(project, &folder, *item);
    }
}

fn journal_bind_finished(app: &mut Signex, project: ProjectId, bound: bool) -> Task<Message> {
    app.agent.journal_binds_running.remove(&project);
    let Some(Waiting { lines, hold }) = app.agent.journal_waiting.remove(&project) else {
        return Task::none();
    };
    for line in lines {
        let (journal, folder, id) = (line.journal, line.folder.clone(), line.id);
        // Said and ended by a quit that ended while it waited.
        if !hold.take_line(id) {
            continue;
        }
        let stamped = if bound {
            stamp(app, project, line)
        } else {
            Err(UNREACHABLE.to_string())
        };
        match stamped {
            // Counted when it began to wait.
            Ok(item) => {
                app.agent
                    .queue_of(Lane::of_journal(journal))
                    .hold_counted(project, &folder, item);
            }
            Err(why) => {
                hold.line_refused(id);
                refuse(app, &folder, Some(project), journal, &why);
            }
        }
    }
    let started = [
        app.agent.journal.start_idle(),
        app.agent.admission_journal.start_idle(),
    ];
    // Lines behind a write still running start when it ends: until then the
    // queue holds the quit in this hold's place.
    app.agent.journal.hold_until_started(project);
    app.agent.admission_journal.hold_until_started(project);
    // Released once its lines' writes are started (they count from here).
    drop(hold);
    Task::batch(
        started
            .into_iter()
            .chain([report_unwritten_journal_lines(app)]),
    )
}

/// The lines waiting for `project`'s bind or rename at its close (or at the
/// release after a refused rebind): stamped and added to `lines`, after
/// them, when the root recorded for the project is their folder's, so the
/// close writes them; else not written, and said. Their hold, kept until
/// the close's flush holds the quit.
fn stamp_waiting_at_close(
    app: &mut Signex,
    project: ProjectId,
    lines: &mut Vec<Queued>,
) -> Option<BindHold> {
    let Waiting {
        lines: waiting,
        hold,
    } = app.agent.journal_waiting.remove(&project)?;
    let root = app.document_state.admission.project_root(project).cloned();
    let is_open = (app.document_state.projects.iter()).any(|open| open.id == project);
    let why = if is_open {
        UNREACHABLE
    } else {
        "the project closed before the line was written"
    };
    for line in waiting {
        let (journal, folder, id) = (line.journal, line.folder.clone(), line.id);
        // Said and ended by a quit that ended while it waited.
        if !hold.take_line(id) {
            continue;
        }
        let stamped = if root.is_some() && root == folder_key(&folder) {
            stamp(app, project, line)
        } else {
            Err(why.to_string())
        };
        match stamped {
            // Counted when it began to wait; the flush counts it written.
            Ok(item) => lines.push(item),
            Err(why) => {
                hold.line_refused(id);
                refuse(app, &folder, Some(project), journal, &why);
            }
        }
    }
    Some(hold)
}

fn journal_close_flush(
    app: &mut Signex,
    project: ProjectId,
    closing: Option<ClosingJob>,
) -> Option<Task<Message>> {
    app.agent.journal_binds_running.remove(&project);
    let mut lines = app.agent.journal.take_project(project);
    lines.extend(app.agent.admission_journal.take_project(project));
    let hold = stamp_waiting_at_close(app, project, &mut lines);
    let flush = app.agent.journal.close_flush(project, lines);
    // The flush holds the quit from here.
    drop(hold);
    if flush.is_none() && closing.is_none() && app.agent.journal_refused.is_empty() {
        return None;
    }
    let report = report_unwritten_journal_lines(app);
    // A close after the folder moved, before the rename's answer, says
    // every line not written (Hakan 2026-12-22): no admission line is kept
    // to the once-per-run rule then.
    let renaming = app.document_state.project_folder_renames.contains(&project);
    let folder = (flush.as_ref().map(|flush| flush.folder().to_path_buf()))
        .or_else(|| closing.as_ref().map(|job| job.folder().to_path_buf()));
    let Some(folder) = folder else {
        return Some(report);
    };
    let limit = app.agent.close_journal_wait;
    let slot = closing.as_ref().map(ClosingJob::slot);
    // The flush, then the summary read in what is left of the time, in
    // one job: the release follows both. Its end is always a drain, so
    // commits waiting for the read start.
    let job = Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let deadline = TimeLimit::starting(limit);
                let said = flush.map_or_else(CloseSaid::default, |flush| {
                    flush.run_by_lane_within(limit, !renaming)
                });
                if let Some(closing) = closing {
                    closing.run_within(deadline.left());
                }
                said
            })
            .await
            .unwrap_or_else(|error| {
                if let Some(slot) = slot {
                    slot.fail("the close's journal task did not finish");
                }
                CloseSaid {
                    records: vec![format!(
                        "{UNCONFIRMED}: the journal flush at close did not finish: {error}"
                    )],
                    admission: Vec::new(),
                    kept: None,
                }
            })
        },
        std::convert::identity,
    )
    .then(move |said| close_said(folder.clone(), project, said));
    Some(Task::batch([report, job]))
}

/// What a close's flush of `project` in `folder` said, to Messages: the
/// edit and access lines each; the admission lines by the once-per-run
/// rule (#4224), unless the close came mid-rename (the flush then said
/// them with the others). Each answer claims its lines kept in the gate.
fn close_said(folder: PathBuf, project: ProjectId, said: CloseSaid) -> Task<Message> {
    let CloseSaid {
        records,
        admission,
        kept,
    } = said;
    let records = Task::done(Message::Agent(AgentMsg::JournalDrained {
        project: folder.clone(),
        queue: None,
        owner: Some(project),
        lane: Lane::Records,
        failures: records,
        kept,
    }));
    if admission.is_empty() {
        return records;
    }
    let admission = Task::done(Message::Agent(AgentMsg::AdmissionJournalFlushedAtClose {
        project: folder,
        owner: project,
        failures: admission,
        kept,
    }));
    records.chain(admission)
}

fn report_unwritten_journal_lines(app: &mut Signex) -> Task<Message> {
    let refused = std::mem::take(&mut app.agent.journal_refused);
    Task::batch(refused.into_iter().map(|(folder, owner, lane, failure)| {
        Task::done(Message::Agent(AgentMsg::JournalDrained {
            project: folder,
            queue: None,
            owner,
            lane,
            failures: vec![failure],
            kept: None,
        }))
    }))
}

fn journal_bind_started(app: &mut Signex, project: ProjectId) {
    app.agent.journal_binds_running.insert(project);
    take_back_pending(app, project);
}

fn journal_rename_started(app: &mut Signex, project: ProjectId) -> JournalMark {
    take_back_pending(app, project);
    let waiting: Vec<u64> = (app.agent.journal_waiting.get(&project))
        .map(|waiting| waiting.lines.iter().map(|line| line.id).collect())
        .unwrap_or_default();
    app.agent.journal.in_flight_mark(project, &waiting)
}

/// `project`'s lines stamped that no task has taken wait again, before the
/// ones made since, for admission to stamp them under the bind the project
/// has once its rename or rebind ends (or to refuse them, said). A line a
/// task already took is not taken back.
fn take_back_pending(app: &mut Signex, project: ProjectId) {
    let mut taken = app.agent.journal.take_pending(project);
    taken.extend(app.agent.admission_journal.take_pending(project));
    if taken.is_empty() {
        return;
    }
    let folder = (app.document_state.projects.iter())
        .find(|open| open.id == project)
        .and_then(|open| open.path.parent().map(Path::to_path_buf));
    let agent = &mut app.agent;
    let waiting = (agent.journal_waiting.entry(project)).or_insert_with(|| Waiting {
        lines: Vec::new(),
        hold: agent.journal.hold_for_bind(project),
    });
    // Counted when they were queued.
    let hold = &waiting.hold;
    let again = taken.into_iter().map(|queued| {
        let mut line = queued.into_unstamped();
        hold.wait_again(line.id, line.journal);
        if let Some(folder) = &folder {
            line.folder.clone_from(folder);
        }
        line
    });
    waiting.lines.splice(0..0, again);
    // The two queues share one id sequence: in id order, the bind's answer
    // offers the project's lines in the order they were made.
    waiting.lines.sort_by_key(|line| line.id);
}

fn place(
    app: &mut Signex,
    project_file: &Path,
    journal: Journal,
    line: String,
    subject: Subject,
) -> Placed {
    let folder = project_file.parent().unwrap_or(project_file).to_path_buf();
    let Some(open) = app
        .document_state
        .projects
        .iter()
        .find(|project| project.path == project_file)
    else {
        refuse(app, &folder, None, journal, "its project is not open");
        return Placed::Elsewhere;
    };
    let project = open.id;
    let max_lines = open.data.agent_journal.clamped().max_lines;
    let line = match app.agent.token_text() {
        Some(token) if !token.is_empty() => line.replace(token, REDACTED),
        _ => line,
    };
    let mut unstamped = Unstamped {
        folder: folder.clone(),
        journal,
        line,
        max_lines,
        subject,
        id: 0,
    };
    let waits = app.agent.journal_waiting.contains_key(&project);
    // A line behind waiting ones waits too, so the order stays the events'.
    // A rebind running waits as a first bind does: the root still recorded
    // is the old folder's, which never stamps a line made after the move.
    // A folder rename running too: the line waits until the move ends.
    let renaming = app.document_state.project_folder_renames.contains(&project);
    if waits || renaming || app.agent.journal_binds_running.contains(&project) {
        let agent = &mut app.agent;
        let waiting = (agent.journal_waiting.entry(project)).or_insert_with(|| Waiting {
            lines: Vec::new(),
            hold: agent.journal.hold_for_bind(project),
        });
        unstamped.id = waiting.hold.count_line(&folder, journal);
        waiting.lines.push(unstamped);
        return Placed::Elsewhere;
    }
    match stamp(app, project, unstamped) {
        Ok(item) => Placed::Stamped(project, folder, Box::new(item)),
        Err(why) => {
            refuse(app, &folder, Some(project), journal, &why);
            Placed::Elsewhere
        }
    }
}

/// Admission's stamp of `line` for `project`, as the append it issues.
fn stamp(app: &Signex, project: ProjectId, line: Unstamped) -> Result<Queued, String> {
    let unstamped = line.clone();
    let ports = app
        .effect_ports
        .clone()
        .ok_or_else(|| UNREACHABLE.to_string())?;
    let admission = &app.document_state.admission;
    let root = admission
        .project_root(project)
        .cloned()
        .ok_or_else(|| UNREACHABLE.to_string())?;
    let admitted =
        admission
            .admit_journal(&line.subject, project)
            .map_err(|refused| match refused {
                // A scope refusal would name the bind state.
                NotAdmitted::Scope(_) => UNREACHABLE.to_string(),
                other => format!("it was not admitted: {other}"),
            })?;
    let append = JournalAppend {
        project: root,
        kind: line.journal.kind(),
        line: line.line,
        max_lines: line.max_lines,
        // Both queues share the gate, so either one's cutoff is the project's.
        cutoff: app.agent.journal.cutoff(project),
    };
    let issued = Effect::AppendJournal(append)
        .issue(&admitted)
        .map_err(|refused| format!("it was not admitted: {refused}"))?;
    Ok(Queued::new(issued, ports, unstamped))
}

/// Note a line of `journal` of the project instance `owner` in `folder`
/// that is not written, and why.
fn refuse(app: &mut Signex, folder: &Path, owner: Option<ProjectId>, journal: Journal, why: &str) {
    app.agent.journal_refused.push((
        folder.to_path_buf(),
        owner,
        Lane::of_journal(journal),
        not_written(folder, journal, why),
    ));
}

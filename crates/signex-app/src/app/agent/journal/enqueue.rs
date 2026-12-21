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
use super::queue::{BindHold, Lane, Queued, not_written};
use crate::app::agent::AgentMsg;
use crate::app::core::ports::effect::Effect;
use crate::app::{Message, ProjectId, Signex};

/// What replaces a secret in a line before it is queued.
const REDACTED: &str = "[redacted]";

/// Why a line for a project with no bind is not written.
const NOT_BOUND: &str = "the project's folder is not bound as a store root, so no journal is \
                         written there; a line is never written later under another open";

/// A line not stamped yet: it waits for its project's bind.
pub(crate) struct Unstamped {
    folder: PathBuf,
    journal: Journal,
    line: String,
    max_lines: u32,
    subject: Subject,
}

/// A project's lines waiting for its bind, in order, and the hold that
/// keeps the quit path waiting for them.
pub(crate) struct Waiting {
    lines: Vec<Unstamped>,
    hold: BindHold,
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
        match place(self, project_file, journal, line, subject) {
            Placed::Stamped(project, folder, item) => {
                let lane = Lane::of_journal(journal);
                self.agent.queue_of(lane).push(project, &folder, *item)
            }
            Placed::Elsewhere => self.report_unwritten_journal_lines(),
        }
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
        if let Placed::Stamped(project, folder, item) =
            place(self, project_file, journal, line, subject)
        {
            let lane = Lane::of_journal(journal);
            self.agent.queue_of(lane).hold(project, &folder, *item);
        }
    }

    /// The lines waiting for `project`'s bind, now that it finished:
    /// stamped and queued when it `bound`, else not written and said.
    pub(crate) fn journal_bind_finished(
        &mut self,
        project: ProjectId,
        bound: bool,
    ) -> Task<Message> {
        self.agent.journal_binds_running.remove(&project);
        let Some(Waiting { lines, hold }) = self.agent.journal_waiting.remove(&project) else {
            return Task::none();
        };
        for line in lines {
            let (journal, folder) = (line.journal, line.folder.clone());
            let stamped = if bound {
                stamp(self, project, line)
            } else {
                Err(NOT_BOUND.to_string())
            };
            match stamped {
                Ok(item) => {
                    self.agent
                        .queue_of(Lane::of_journal(journal))
                        .hold(project, &folder, item);
                }
                Err(why) => refuse(self, &folder, journal, &why),
            }
        }
        let started = [
            self.agent.journal.start_idle(),
            self.agent.admission_journal.start_idle(),
        ];
        // Released once its lines' writes are started (they count from here).
        drop(hold);
        Task::batch(
            started
                .into_iter()
                .chain([self.report_unwritten_journal_lines()]),
        )
    }

    /// `project` closes: the task that writes its lines that had not
    /// started, after its own writes in flight (bounded), in both queues,
    /// under the stamps they were queued with. Its folder is released only
    /// after this task (`release_project_root`). Lines still waiting for a
    /// bind are not written, and said. `None` when nothing is left.
    pub(crate) fn journal_close_flush(&mut self, project: ProjectId) -> Option<Task<Message>> {
        self.agent.journal_binds_running.remove(&project);
        let waiting = self.agent.journal_waiting.remove(&project);
        for line in waiting.into_iter().flat_map(|waiting| waiting.lines) {
            refuse(
                self,
                &line.folder,
                line.journal,
                "the project closed before its folder was bound",
            );
        }
        let mut lines = self.agent.journal.take_project(project);
        lines.extend(self.agent.admission_journal.take_project(project));
        let flush = self.agent.journal.close_flush(project, lines);
        if flush.is_none() && self.agent.journal_refused.is_empty() {
            return None;
        }
        let report = self.report_unwritten_journal_lines();
        let flush = flush.map(|flush| {
            let folder = flush.folder().to_path_buf();
            Task::perform(
                async move {
                    crate::io_ports::worker::run_job(move || flush.run())
                        .await
                        .unwrap_or_else(|error| {
                            vec![format!(
                                "the journal flush at close did not finish: {error}"
                            )]
                        })
                },
                move |failures| {
                    Message::Agent(AgentMsg::JournalDrained {
                        project: folder.clone(),
                        queue: None,
                        lane: Lane::Records,
                        failures,
                    })
                },
            )
        });
        match flush {
            Some(flush) => Some(Task::batch([report, flush])),
            None => Some(report),
        }
    }

    /// Say each line that was not written since this was last asked, as a
    /// drain's failure, so the admission journal's are said once per
    /// project as its write failures are.
    pub(crate) fn report_unwritten_journal_lines(&mut self) -> Task<Message> {
        let refused = std::mem::take(&mut self.agent.journal_refused);
        Task::batch(refused.into_iter().map(|(folder, lane, failure)| {
            Task::done(Message::Agent(AgentMsg::JournalDrained {
                project: folder,
                queue: None,
                lane,
                failures: vec![failure],
            }))
        }))
    }

    /// `project`'s bind was issued and has not answered yet: its lines
    /// wait for it.
    pub(crate) fn journal_bind_started(&mut self, project: ProjectId) {
        self.agent.journal_binds_running.insert(project);
    }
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
        refuse(app, &folder, journal, "its project is not open");
        return Placed::Elsewhere;
    };
    let project = open.id;
    let max_lines = open.data.agent_journal.clamped().max_lines;
    let line = match app.agent.token_text() {
        Some(token) if !token.is_empty() => line.replace(token, REDACTED),
        _ => line,
    };
    let unstamped = Unstamped {
        folder: folder.clone(),
        journal,
        line,
        max_lines,
        subject,
    };
    let is_bound = app.document_state.admission.project_root(project).is_some();
    let waits = app.agent.journal_waiting.contains_key(&project);
    // A line behind waiting ones waits too, so the order stays the events'.
    if waits || (!is_bound && app.agent.journal_binds_running.contains(&project)) {
        let agent = &mut app.agent;
        (agent.journal_waiting.entry(project))
            .or_insert_with(|| Waiting {
                lines: Vec::new(),
                hold: agent.journal.hold_for_bind(project),
            })
            .lines
            .push(unstamped);
        return Placed::Elsewhere;
    }
    match stamp(app, project, unstamped) {
        Ok(item) => Placed::Stamped(project, folder, Box::new(item)),
        Err(why) => {
            refuse(app, &folder, journal, &why);
            Placed::Elsewhere
        }
    }
}

/// Admission's stamp of `line` for `project`, as the append it issues.
fn stamp(app: &Signex, project: ProjectId, line: Unstamped) -> Result<Queued, String> {
    let ports = app
        .effect_ports
        .clone()
        .ok_or_else(|| NOT_BOUND.to_string())?;
    let admission = &app.document_state.admission;
    let root = admission
        .project_root(project)
        .cloned()
        .ok_or_else(|| NOT_BOUND.to_string())?;
    let admitted = admission
        .admit_journal(&line.subject, project)
        .map_err(|refused| format!("it was not admitted: {refused}"))?;
    let append = JournalAppend {
        project: root,
        kind: line.journal.kind(),
        line: line.line,
        max_lines: line.max_lines,
    };
    let issued = Effect::AppendJournal(append)
        .issue(&admitted)
        .map_err(|refused| format!("it was not admitted: {refused}"))?;
    Ok(Queued::new(line.journal, issued, ports))
}

/// Note a line of `journal` for `folder` that is not written, and why.
fn refuse(app: &mut Signex, folder: &Path, journal: Journal, why: &str) {
    app.agent.journal_refused.push((
        folder.to_path_buf(),
        Lane::of_journal(journal),
        not_written(folder, journal, why),
    ));
}

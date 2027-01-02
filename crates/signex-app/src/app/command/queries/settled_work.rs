//! Exports of the window and Export Job runs, which read their project in one
//! go and then write files (#4445). They wait as the queries of `whole_read`
//! do, on the same timer and the same decision of the core, and start once no
//! branch switch and no reload of an open document runs. An export of a
//! command goes through `whole_read::export` instead, which answers its
//! caller.
//!
//! Work that writes in a later step than it read in keeps the [`ReadHold`] it
//! was started with and asks [`ReadHold::holds`] before the first file. When
//! it does not hold, the work starts again from nothing within the same limit
//! ([`Signex::start_again_settled`]).
//!
//! A dialog that changes documents by a list reads for that list the same way
//! and keeps the hold with it. A person chose from the list, so it is not made
//! again behind them: [`ReadHold::change_refusal`] refuses the change.

use std::path::Path;

use iced::Task;
use signex_i18n_ids::{Translatable, ids};

use super::read_wait::{ParkedQuery, Purpose, ReadWait, may_work, not_in_time, out_of_date};
use super::reading::wait_ended_message;
use crate::app::state::DocumentState;
use crate::app::state::reads::{ProjectTaken, WholeRead};
use crate::app::{LoadedProject, Message, Signex};
use crate::io_ports::TimeLimit;

/// Work that starts once its project is of one state. It starts as the window,
/// so what depends on the caller is taken with the request and carried in it.
pub(crate) trait SettledWork {
    /// Start. Whatever it reads is of the state `hold` stands for.
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message>;

    /// It does not start, and wrote nothing: say `why` where it was asked.
    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message>;

    /// What it does with what it reads, for the words of a refusal.
    fn purpose(&self) -> Purpose {
        Purpose::Export
    }
}

/// The state of the project that running work read, and what is left of its
/// time to wait.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadHold {
    taken: ProjectTaken,
    limit: Option<TimeLimit>,
}

impl ReadHold {
    /// The state `read` is in now, for a list that is not read through
    /// [`Signex::start_settled`]. One read while the project changes never
    /// counts, also not once that change landed.
    pub(crate) fn now(docs: &DocumentState, read: WholeRead) -> Self {
        Self {
            taken: docs.project_taken(read),
            limit: None,
        }
    }

    /// The same work reads `read` too: the state that is in now, with what is
    /// left of the time of this one.
    pub(crate) fn also_of(&self, docs: &DocumentState, read: WholeRead) -> Self {
        Self {
            limit: self.limit,
            ..Self::now(docs, read)
        }
    }

    /// Whether files made from what was read may still be written.
    pub(crate) fn holds(&self, docs: &DocumentState) -> bool {
        self.taken.still_holds(docs)
    }

    /// Why documents may not be changed by what was read; `None` while they
    /// may.
    pub(crate) fn change_refusal(&self, docs: &DocumentState) -> Option<Translatable> {
        if self.holds(docs) {
            return None;
        }
        let read_before = ids::COMMAND_NEEDS_CHANGE_READ_BEFORE;
        let taken = (&self.taken.read, self.taken.taken_at());
        Some(out_of_date(docs, taken, Purpose::Change, read_before))
    }

    /// The project file read, or the sheet of no project.
    pub(crate) fn file(&self) -> &Path {
        self.taken.read.file()
    }

    /// The project read, also when it was opened again since.
    pub(crate) fn project<'d>(&self, docs: &'d DocumentState) -> Option<&'d LoadedProject> {
        docs.project_of_read(&self.taken.read)
    }
}

/// Work that waits to start.
pub(crate) struct WaitingWork {
    ticket: u64,
    read: WholeRead,
    work: Box<dyn SettledWork>,
    pub(super) wait: ReadWait,
}

impl Signex {
    /// Start `work`, which reads what `read` says, now or once the project is
    /// of one state; refused when that is not within the time to wait.
    pub(crate) fn start_settled(
        &mut self,
        read: WholeRead,
        work: Box<dyn SettledWork>,
    ) -> Task<Message> {
        start_within(self, read, None, work)
    }

    /// Start `work` from nothing: what it read under `hold` no longer counts.
    /// The time it may wait goes on from the first wait.
    pub(crate) fn start_again_settled(
        &mut self,
        hold: ReadHold,
        work: Box<dyn SettledWork>,
    ) -> Task<Message> {
        start_again_settled(self, hold, work)
    }
}

fn start_within(
    app: &mut Signex,
    read: WholeRead,
    limit: Option<TimeLimit>,
    work: Box<dyn SettledWork>,
) -> Task<Message> {
    let waiting = WaitingWork {
        ticket: app.document_state.next_agent_ticket(),
        read,
        work,
        wait: ReadWait::within(limit),
    };
    go_on(app, Box::new(waiting))
}

fn start_again_settled(
    app: &mut Signex,
    hold: ReadHold,
    work: Box<dyn SettledWork>,
) -> Task<Message> {
    let mut wait = ReadWait::within(hold.limit);
    if wait.left(app.agent.read_wait).is_zero() {
        let why = match may_work(&app.document_state, &hold.taken.read, work.purpose()) {
            Err(why) => why,
            Ok(_) => not_in_time(&app.document_state, &hold.taken.read, work.purpose()),
        };
        return work.refused(app, why);
    }
    start_within(app, hold.taken.read, wait.limit(), work)
}

/// The timer of `waiting` ended, or what it waited for.
pub(super) fn wait_ended(app: &mut Signex, mut waiting: Box<WaitingWork>) -> Task<Message> {
    waiting.wait.end();
    go_on(app, waiting)
}

/// Start the work of `waiting` once it may read, or wait until then.
fn go_on(app: &mut Signex, mut waiting: Box<WaitingWork>) -> Task<Message> {
    let purpose = waiting.work.purpose();
    match may_work(&app.document_state, &waiting.read, purpose) {
        Ok(true) => {
            let WaitingWork {
                read, work, wait, ..
            } = *waiting;
            let hold = ReadHold {
                taken: app.document_state.project_taken(read),
                limit: wait.limit(),
            };
            work.start(app, hold)
        }
        Ok(false) => {
            if waiting.wait.limit().is_none() {
                crate::diagnostics::log_info(match purpose {
                    Purpose::Export => {
                        "Export: waiting until the project is read again after its files changed"
                    }
                    Purpose::Change | Purpose::Choice | Purpose::Place => {
                        "Change of a project: waiting until the project is read again after its files changed"
                    }
                });
            }
            let ended = wait_ended_message(waiting.ticket);
            let Some(timer) = waiting.wait.start(app.agent.read_wait, ended) else {
                let why = not_in_time(&app.document_state, &waiting.read, purpose);
                return waiting.work.refused(app, why);
            };
            let ticket = waiting.ticket;
            (app.agent.readings).insert(ticket, ParkedQuery::Work(waiting));
            timer
        }
        Err(why) => waiting.work.refused(app, why),
    }
}

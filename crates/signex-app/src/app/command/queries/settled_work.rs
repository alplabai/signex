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

use iced::Task;
use signex_i18n_ids::Translatable;

use super::read_wait::{ParkedQuery, ReadWait, may_export, not_exported_in_time};
use super::reading::wait_ended_message;
use crate::app::state::DocumentState;
use crate::app::state::reads::{ReadRevision, WholeRead};
use crate::app::{LoadedProject, Message, Signex};
use crate::io_ports::TimeLimit;

/// Work that starts once its project is of one state. It starts as the window,
/// so what depends on the caller is taken with the request and carried in it.
pub(crate) trait SettledWork {
    /// Start. Whatever it reads is of the state `hold` stands for.
    fn start(self: Box<Self>, app: &mut Signex, hold: ReadHold) -> Task<Message>;

    /// It does not start, and wrote nothing: say `why` where it was asked.
    fn refused(self: Box<Self>, app: &mut Signex, why: Translatable) -> Task<Message>;
}

/// The state of the project that running work read, and what is left of its
/// time to wait.
#[derive(Debug, Clone)]
pub struct ReadHold {
    read: WholeRead,
    taken_at: ReadRevision,
    limit: Option<TimeLimit>,
}

impl ReadHold {
    /// Whether files made from what was read may still be written.
    pub(crate) fn holds(&self, docs: &DocumentState) -> bool {
        docs.still_holds(&self.read, self.taken_at)
    }

    /// The project read, also when it was opened again since.
    pub(crate) fn project<'d>(&self, docs: &'d DocumentState) -> Option<&'d LoadedProject> {
        docs.project_of_read(&self.read)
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
        let why = match may_export(&app.document_state, &hold.read) {
            Err(why) => why,
            Ok(_) => not_exported_in_time(&app.document_state, &hold.read),
        };
        return work.refused(app, why);
    }
    start_within(app, hold.read, wait.limit(), work)
}

/// The timer of `waiting` ended, or what it waited for.
pub(super) fn wait_ended(app: &mut Signex, mut waiting: Box<WaitingWork>) -> Task<Message> {
    waiting.wait.end();
    go_on(app, waiting)
}

/// Start the work of `waiting` once it may read, or wait until then.
fn go_on(app: &mut Signex, mut waiting: Box<WaitingWork>) -> Task<Message> {
    match may_export(&app.document_state, &waiting.read) {
        Ok(true) => {
            let WaitingWork {
                read, work, wait, ..
            } = *waiting;
            let hold = ReadHold {
                read,
                taken_at: app.document_state.read_revision(),
                limit: wait.limit(),
            };
            work.start(app, hold)
        }
        Ok(false) => {
            if waiting.wait.limit().is_none() {
                crate::diagnostics::log_info(
                    "Export: waiting until the project is read again after its files changed",
                );
            }
            let ended = wait_ended_message(waiting.ticket);
            let Some(timer) = waiting.wait.start(app.agent.read_wait, ended) else {
                let why = not_exported_in_time(&app.document_state, &waiting.read);
                return waiting.work.refused(app, why);
            };
            let ticket = waiting.ticket;
            (app.agent.readings).insert(ticket, ParkedQuery::Work(waiting));
            timer
        }
        Err(why) => waiting.work.refused(app, why),
    }
}

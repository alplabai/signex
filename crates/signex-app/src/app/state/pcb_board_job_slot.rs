//! A board's job in flight (#3971) and the ticket its task holds. A task
//! dropped before it ran to the end (a driver past its time budget) drops
//! its ticket; its board's slot is then free for the next start, so no
//! board waits on a job that will never land. The slot is freed from
//! `update` (the next start or Repour), never from the dropped task.

use std::sync::{Arc, Weak};

/// Held by a job's task, then by its message, until the job lands.
#[derive(Debug, Clone, Default)]
pub struct JobTicket(Arc<()>);

/// One ticket equals only itself, as results compare by identity.
impl PartialEq for JobTicket {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// The job in flight for one board.
#[derive(Debug)]
pub(super) struct Slot {
    pub(super) revision: u64,
    pub(super) job: u64,
    /// Whether the job fills whole, for a Repour.
    pub(super) whole: bool,
    /// The ticket of the task running the job, once one holds it; a job
    /// with no task yet (a test that starts one) is never taken as dropped.
    watch: Option<Weak<()>>,
}

impl Slot {
    pub(super) fn new(revision: u64, job: u64, whole: bool) -> Self {
        Self {
            revision,
            job,
            whole,
            watch: None,
        }
    }

    /// A new ticket for the task that runs this job.
    pub(super) fn ticket(&mut self) -> JobTicket {
        let ticket = JobTicket::default();
        self.watch = Some(Arc::downgrade(&ticket.0));
        ticket
    }

    /// Whether the task of this job was dropped without landing it.
    pub(super) fn dropped(&self) -> bool {
        (self.watch.as_ref()).is_some_and(|watch| watch.strong_count() == 0)
    }
}

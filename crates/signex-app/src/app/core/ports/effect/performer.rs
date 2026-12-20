//! The `Performer`: one admitted command's effects, run inside the job that
//! carries them (ADR-0006, "The effect contract (N10)", temporary deviation
//! of the IO grant series S2). A job gets one only through
//! [`Performer::within`], which consumes the command's `Admitted`, for the
//! length of its closure: it cannot be kept or sent anywhere, and since a
//! stamp is not `Clone` no second performer comes from the same stamp. It
//! hands out no port, and each effect still goes `Effect::issue` →
//! `perform` → `Reply`, so only `perform` calls a port and every key an
//! effect names must lie within the stamp's target. A new independent
//! effect goes back through admission (ADR-0008 D9).

use std::sync::mpsc;
use std::time::Duration;

use signex_io::{Lost, Reply};

use super::{Effect, EffectResult, InstalledPorts, IssueRefused, perform};
use crate::app::core::ports::admission::Admitted;

/// How long a job waits for an answer the store keeps unanswered before it
/// gives up on it: the save's overdue time (write-ledger.md, Stage C), so no
/// store is given less time to read than to write. A store that blocks
/// inside its own call is not bounded by it (ADR-0006, the performer
/// deviation).
const ANSWER_DEADLINE: Duration = super::SAVE_OVERDUE_AFTER;

/// Why an effect a job asked for did not complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NotPerformed {
    /// `Effect::issue` refused it: it needs more than its command was
    /// admitted for, or names a key outside the stamped target.
    Refused(IssueRefused),
    /// The port dropped its reply unsent.
    Lost,
    /// The port kept its reply past the deadline without answering.
    Overdue,
}

/// Performs the effects of one admitted command, inside its job.
pub(crate) struct Performer<'a> {
    ports: &'a InstalledPorts,
    admitted: Admitted,
    deadline: Duration,
}

impl Performer<'_> {
    /// Run `job` with a performer over `ports` for the command `admitted`
    /// stamped, which it consumes. Called on the job's own thread (the
    /// shell's `run_job`).
    pub(crate) fn within<T>(
        ports: &InstalledPorts,
        admitted: Admitted,
        job: impl FnOnce(&Performer<'_>) -> T,
    ) -> T {
        job(&Performer {
            ports,
            admitted,
            deadline: ANSWER_DEADLINE,
        })
    }

    /// [`Self::within`], waiting up to `deadline` for each kept answer. Tests
    /// pass a short one, so a store that never answers is not waited on for
    /// the whole deadline.
    #[cfg(test)]
    pub(crate) fn within_deadline<T>(
        ports: &InstalledPorts,
        admitted: Admitted,
        deadline: Duration,
        job: impl FnOnce(&Performer<'_>) -> T,
    ) -> T {
        job(&Performer {
            ports,
            admitted,
            deadline,
        })
    }

    /// Issue `effect` under this command's stamp, perform it, and wait for
    /// its one completion. The store is called inline: a store that blocks in
    /// its call holds the job that long, and only an answer it keeps is
    /// bounded, by the deadline counted once the call returns. Blocks the
    /// job's thread, never the update thread.
    pub(crate) fn perform(&self, effect: Effect) -> Result<EffectResult, NotPerformed> {
        let issued = effect
            .issue(&self.admitted)
            .map_err(NotPerformed::Refused)?;
        let (answer, answered) = mpsc::channel();
        perform(
            self.ports,
            issued,
            Reply::new(move |done: Result<EffectResult, Lost>| {
                // The receiver is gone only once the job stopped waiting
                // (overdue, or unwound); then no one is left to tell.
                answer.send(done).ok();
            }),
        );
        match answered.recv_timeout(self.deadline) {
            Ok(Ok(result)) => Ok(result),
            Ok(Err(Lost)) | Err(mpsc::RecvTimeoutError::Disconnected) => Err(NotPerformed::Lost),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(NotPerformed::Overdue),
        }
    }
}

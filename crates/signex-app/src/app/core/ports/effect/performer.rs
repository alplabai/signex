//! The `Performer`: one admitted command's effects, run inside the job that
//! carries them (ADR-0006, "The effect contract (N10)", temporary deviation
//! of the IO grant series S2). A job gets one only through
//! [`Performer::within`], for the length of its closure, so it cannot be kept
//! or sent anywhere; it hands out no port, and each effect still goes
//! `Effect::issue` → `perform` → `Reply`, so only `perform` calls a port. It
//! issues under the one `Admitted` its command got: a new independent
//! effect goes back through admission (ADR-0008 D9).

use std::sync::mpsc;

use signex_commands::admission::RuleId;
use signex_io::{Lost, Reply};

use super::{Effect, EffectResult, InstalledPorts, perform};
use crate::app::core::ports::admission::Admitted;

/// Why an effect a job asked for did not complete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotPerformed {
    /// The effect needs more than its command was admitted for
    /// (`Effect::issue`).
    Refused(RuleId),
    /// The port dropped its reply unsent.
    Lost,
}

/// Performs the effects of one admitted command, inside its job.
pub(crate) struct Performer<'a> {
    ports: &'a InstalledPorts,
    admitted: &'a Admitted,
}

impl Performer<'_> {
    /// Run `job` with a performer over `ports` for the command `admitted`
    /// stamped. Called on the job's own thread (the shell's `run_job`).
    pub(crate) fn within<T>(
        ports: &InstalledPorts,
        admitted: &Admitted,
        job: impl FnOnce(&Performer<'_>) -> T,
    ) -> T {
        job(&Performer { ports, admitted })
    }

    /// Issue `effect` under this command's stamp, perform it, and wait for
    /// its one completion. Blocks the job's thread, never the update thread.
    pub(crate) fn perform(&self, effect: Effect) -> Result<EffectResult, NotPerformed> {
        let issued = effect.issue(self.admitted).map_err(NotPerformed::Refused)?;
        let (answer, answered) = mpsc::channel();
        perform(
            self.ports,
            issued,
            Reply::new(move |done: Result<EffectResult, Lost>| {
                // The job waits on `answered` until this arrives, so the
                // receiver is gone only if the job unwound; then no one is
                // left to tell.
                answer.send(done).ok();
            }),
        );
        match answered.recv() {
            Ok(Ok(result)) => Ok(result),
            Ok(Err(Lost)) | Err(_) => Err(NotPerformed::Lost),
        }
    }
}

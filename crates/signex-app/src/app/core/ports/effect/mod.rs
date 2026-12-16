//! The effect envelope and `perform`, the core's single dispatcher (ADR-0006,
//! "The effect contract (N10)"). Each 5a slice adds its effect, its result
//! and its port member; the first is the document write of write-ledger.md
//! Stage C, which no command issues yet.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "Stage C's save command gives perform its first caller"
    )
)]

use signex_commands::admission::RuleId;
use signex_commands::capability::Capability;
use std::time::{Duration, Instant};

use signex_io::{DocumentStore, DocumentWrite, EffectScope, Reply, Unsupported, WriteOutcome};

/// How long a document save may go unanswered before the runner posts
/// `Overdue` (write-ledger.md, Stage C; decided 2026-12-15, Hakan).
pub(crate) const SAVE_OVERDUE_AFTER: Duration = Duration::from_secs(30);

/// The deadline of a save issued at `issued_at`. The caller passes the time
/// in: the core never reads a clock (ADR-0006, S3).
pub(crate) fn save_deadline(issued_at: Instant) -> Instant {
    issued_at + SAVE_OVERDUE_AFTER
}

/// One IO request the core hands its caller's effect runner.
pub(crate) enum Effect {
    /// Write a whole document when its `Expect` holds.
    WriteDocument(DocumentWrite),
    #[cfg(test)]
    Probe(u32),
    /// The probe as a write, so the issuing check has a write to refuse.
    #[cfg(test)]
    ProbeWrite(u32),
}

/// What one effect completed with. `Lost` arrives as the reply's error.
pub(crate) enum EffectResult {
    /// The effect names an optional port the shell did not install.
    Unsupported(Unsupported),
    WriteDocument(WriteOutcome),
    #[cfg(test)]
    Probe(u32),
}

/// The ports the configurator installed; the runner passes them to each
/// `perform` call. Never a field of `AppCore`. An optional port is an
/// `Option` member, added by the slice that needs it.
#[derive(Default)]
pub(crate) struct InstalledPorts {
    document_store: Option<Box<dyn DocumentStore>>,
    #[cfg(test)]
    probe: Option<Box<dyn tests::ProbePort>>,
}

/// An effect issued within its row's capability: the only thing `perform`
/// takes, and only [`Effect::issue`] makes one (ADR-0008 D7).
pub(crate) struct Issued(Effect);

/// Effects and results cross to the runner's thread, and the installed ports
/// are shared by every runner thread, so a port trait needs `Send + Sync`.
const fn assert_send<T: Send>() {}
const fn assert_send_sync<T: Send + Sync>() {}
const _: () = {
    assert_send::<Effect>();
    assert_send::<Issued>();
    assert_send::<EffectResult>();
    assert_send_sync::<InstalledPorts>();
};

impl Effect {
    /// The capability group an effect of this kind needs (ADR-0008 D7).
    pub(crate) const fn needs(&self) -> Capability {
        match *self {
            Self::WriteDocument(_) => Capability::Save,
            #[cfg(test)]
            Self::Probe(_) => Capability::Read,
            #[cfg(test)]
            Self::ProbeWrite(_) => Capability::Save,
        }
    }

    /// Issues this effect for a command whose row needs `row`: an effect
    /// whose kind needs more is refused here, so it never reaches `perform`
    /// (`effect-exceeds-capability`, ADR-0008 D7).
    pub(crate) fn issue(self, row: Capability) -> Result<Issued, RuleId> {
        match super::admission::effect_refusal(row, self.needs()) {
            Some(rule) => Err(rule),
            None => Ok(Issued(self)),
        }
    }
}

/// Turns one issued effect into one port call, passing the `scope` admission
/// stamped, and hands the port a reply that completes `reply`. Takes no
/// `&AppCore` and touches no core state.
pub(crate) fn perform(
    ports: &InstalledPorts,
    scope: &EffectScope,
    effect: Issued,
    reply: Reply<EffectResult>,
) {
    match effect.0 {
        Effect::WriteDocument(write) => match &ports.document_store {
            Some(store) => store.write(scope, write, reply.map(EffectResult::WriteDocument)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
        #[cfg(test)]
        Effect::Probe(input) | Effect::ProbeWrite(input) => match &ports.probe {
            Some(port) => port.probe(scope, input, reply.map(EffectResult::Probe)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
    }
}

// `pub(crate)`: `app/effect_clock_tests.rs` runs the checks that need a time.
#[cfg(test)]
pub(crate) mod tests;

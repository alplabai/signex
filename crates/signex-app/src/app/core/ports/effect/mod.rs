//! The effect envelope and `perform`, the core's single dispatcher (ADR-0006,
//! "The effect contract (N10)"). IO-1 ships the skeleton: outside tests the
//! effect set and the installed ports are empty, and each 5a slice adds its
//! effect, its result and its port member.
#![cfg_attr(
    not(test),
    expect(
        dead_code,
        unused_variables,
        reason = "IO-1 skeleton: the first 5a effect gives perform a caller"
    )
)]

use signex_io::{Reply, Unsupported};

/// One IO request the core hands its caller's effect runner.
pub(crate) enum Effect {
    #[cfg(test)]
    Probe(u32),
}

/// What one effect completed with. `Lost` arrives as the reply's error.
pub(crate) enum EffectResult {
    /// The effect names an optional port the shell did not install.
    Unsupported(Unsupported),
    #[cfg(test)]
    Probe(u32),
}

/// The ports the configurator installed; the runner passes them to each
/// `perform` call. Never a field of `AppCore`. An optional port is an
/// `Option` member, added by the slice that needs it.
#[derive(Default)]
pub(crate) struct InstalledPorts {
    #[cfg(test)]
    probe: Option<Box<dyn tests::ProbePort>>,
}

/// Effects and results cross to the runner's thread, and the installed ports
/// are shared by every runner thread, so a port trait needs `Send + Sync`.
const fn assert_send<T: Send>() {}
const fn assert_send_sync<T: Send + Sync>() {}
const _: () = {
    assert_send::<Effect>();
    assert_send::<EffectResult>();
    assert_send_sync::<InstalledPorts>();
};

/// Turns one effect into one port call and hands the port a reply that
/// completes `reply`. Takes no `&AppCore` and touches no core state.
pub(crate) fn perform(ports: &InstalledPorts, effect: Effect, reply: Reply<EffectResult>) {
    match effect {
        #[cfg(test)]
        Effect::Probe(input) => match &ports.probe {
            Some(port) => port.probe(input, reply.map(EffectResult::Probe)),
            None => reply.send(EffectResult::Unsupported(Unsupported)),
        },
    }
}

#[cfg(test)]
mod tests;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use signex_commands::admission::RuleId;
use signex_commands::capability::Capability;
use signex_io::{Lost, Reply};

use super::{Effect, EffectResult, InstalledPorts, SAVE_OVERDUE_AFTER, perform, save_deadline};

/// The test-only optional port behind `Effect::Probe`.
pub(super) trait ProbePort: Send + Sync {
    fn probe(&self, input: u32, reply: Reply<u32>);
}

/// Answers with its input doubled.
struct Doubling;

impl ProbePort for Doubling {
    fn probe(&self, input: u32, reply: Reply<u32>) {
        reply.send(input * 2);
    }
}

/// Drops the reply unsent, as an adapter that lost its work would.
struct Dropping;

impl ProbePort for Dropping {
    fn probe(&self, _input: u32, reply: Reply<u32>) {
        drop(reply);
    }
}

/// Panics with the reply in flight, as an adapter with a bug would.
struct Panicking;

impl ProbePort for Panicking {
    fn probe(&self, _input: u32, _reply: Reply<u32>) {
        panic!("the port panicked");
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Seen {
    Unsupported,
    Probe(u32),
    Lost,
}

type SeenLog = Arc<Mutex<Vec<Seen>>>;

fn seen(log: &SeenLog) -> Vec<Seen> {
    log.lock().expect("seen lock").clone()
}

fn run(ports: &InstalledPorts, effect: Effect) -> Vec<Seen> {
    let log = SeenLog::default();
    run_into(ports, effect, &log);
    seen(&log)
}

fn run_into(ports: &InstalledPorts, effect: Effect, log: &SeenLog) {
    let sink = Arc::clone(log);
    let reply = Reply::new(move |completion: Result<EffectResult, Lost>| {
        let seen = match completion {
            Ok(EffectResult::Unsupported(_)) => Seen::Unsupported,
            Ok(EffectResult::Probe(value)) => Seen::Probe(value),
            Err(Lost) => Seen::Lost,
        };
        sink.lock().expect("seen lock").push(seen);
    });
    // The probe reads, so a `read` row issues it (ADR-0008 D7).
    let issued = effect.issue(Capability::Read).expect("a read is issued");
    perform(ports, issued, reply);
}

#[test]
fn an_absent_optional_port_completes_unsupported_once() {
    let ports = InstalledPorts::default();
    assert_eq!(run(&ports, Effect::Probe(3)), [Seen::Unsupported]);
}

#[test]
fn an_installed_port_completes_with_its_answer_once() {
    let ports = InstalledPorts {
        probe: Some(Box::new(Doubling)),
    };
    assert_eq!(run(&ports, Effect::Probe(3)), [Seen::Probe(6)]);
}

#[test]
fn a_port_that_drops_its_reply_completes_lost_once() {
    let ports = InstalledPorts {
        probe: Some(Box::new(Dropping)),
    };
    assert_eq!(run(&ports, Effect::Probe(3)), [Seen::Lost]);
}

#[test]
fn a_port_that_panics_completes_lost_once_and_the_panic_propagates() {
    let ports = InstalledPorts {
        probe: Some(Box::new(Panicking)),
    };
    let log = SeenLog::default();
    let unwound = catch_unwind(AssertUnwindSafe(|| {
        run_into(&ports, Effect::Probe(3), &log);
    }));
    let payload = unwound.expect_err("the port's panic propagates");
    assert_eq!(payload.downcast_ref::<&str>(), Some(&"the port panicked"));
    assert_eq!(seen(&log), [Seen::Lost]);
}

/// ADR-0008 D7: an effect is issued only within its row's capability; the
/// probe reads, so any row may issue it.
#[test]
fn an_effect_is_issued_within_its_rows_capability() {
    assert_eq!(Effect::Probe(1).needs(), Capability::Read);
    for row in Capability::ALL {
        assert!(Effect::Probe(1).issue(row).is_ok(), "{row}");
    }
}

/// ADR-0008 D7, exit check (6) of SS-0b: a write effect from a `read` row
/// is refused when issued, so it never reaches `perform`; a `save` row
/// issues it, and it runs.
#[test]
fn a_write_effect_from_a_read_row_is_refused_when_issued() {
    assert_eq!(Effect::ProbeWrite(3).needs(), Capability::Save);
    let refused = Effect::ProbeWrite(3).issue(Capability::Read).err();
    assert_eq!(refused, Some(RuleId::EffectExceedsCapability));
    let refused = Effect::ProbeWrite(3).issue(Capability::Edit).err();
    assert_eq!(refused, Some(RuleId::EffectExceedsCapability));

    let ports = InstalledPorts {
        probe: Some(Box::new(Doubling)),
    };
    let issued = Effect::ProbeWrite(3)
        .issue(Capability::Save)
        .expect("a save row writes");
    let log = SeenLog::default();
    let sink = Arc::clone(&log);
    perform(
        &ports,
        issued,
        Reply::new(move |completion: Result<EffectResult, Lost>| {
            let seen = match completion {
                Ok(EffectResult::Probe(value)) => Seen::Probe(value),
                Ok(EffectResult::Unsupported(_)) => Seen::Unsupported,
                Err(Lost) => Seen::Lost,
            };
            sink.lock().expect("seen lock").push(seen);
        }),
    );
    assert_eq!(seen(&log), [Seen::Probe(6)]);
}

/// write-ledger.md, Stage C: a save is `Overdue` 30 seconds after the time
/// the caller passed in.
#[test]
fn a_save_deadline_is_thirty_seconds_after_the_given_time() {
    let issued_at = std::time::Instant::now();
    assert_eq!(SAVE_OVERDUE_AFTER, std::time::Duration::from_secs(30));
    assert_eq!(
        save_deadline(issued_at).duration_since(issued_at),
        SAVE_OVERDUE_AFTER
    );
}

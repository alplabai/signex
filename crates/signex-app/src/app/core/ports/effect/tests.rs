use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use signex_commands::admission::RuleId;
use signex_commands::capability::Capability;
use signex_io::{
    ActorId, Confine, DocumentStore, DocumentWrite, EffectScope, Expect, Lost, OriginClass, Reply,
    StoreCapabilities, StoreKey, VersionToken, WriteOutcome,
};

use super::{Effect, EffectResult, InstalledPorts, SAVE_OVERDUE_AFTER, perform, save_deadline};

/// The test-only optional port behind `Effect::Probe`.
pub(super) trait ProbePort: Send + Sync {
    fn probe(&self, scope: &EffectScope, input: u32, reply: Reply<u32>);
}

/// Answers with its input doubled, once it saw the scope `perform` passed.
struct Doubling;

impl ProbePort for Doubling {
    fn probe(&self, scope: &EffectScope, input: u32, reply: Reply<u32>) {
        assert_eq!(scope, &test_scope(), "perform passes the stamped scope");
        reply.send(input * 2);
    }
}

/// Drops the reply unsent, as an adapter that lost its work would.
struct Dropping;

impl ProbePort for Dropping {
    fn probe(&self, _scope: &EffectScope, _input: u32, reply: Reply<u32>) {
        drop(reply);
    }
}

/// Panics with the reply in flight, as an adapter with a bug would.
struct Panicking;

impl ProbePort for Panicking {
    fn probe(&self, _scope: &EffectScope, _input: u32, _reply: Reply<u32>) {
        panic!("the port panicked");
    }
}

/// How a test store answers a document write.
enum StoreAnswer {
    /// Written, and the scope and the write it was handed are recorded.
    Written,
    Dropped,
    Panicked,
}

/// The scope and the write each call handed the test store.
type Handed = Arc<Mutex<Vec<(EffectScope, DocumentWrite)>>>;

struct TestStore {
    answer: StoreAnswer,
    handed: Handed,
}

impl TestStore {
    fn ports(answer: StoreAnswer) -> (InstalledPorts, Handed) {
        let handed = Arc::default();
        let store = Self {
            answer,
            handed: Arc::clone(&handed),
        };
        let ports = InstalledPorts {
            document_store: Some(Box::new(store)),
            ..InstalledPorts::default()
        };
        (ports, handed)
    }
}

impl DocumentStore for TestStore {
    fn capabilities(&self) -> StoreCapabilities {
        StoreCapabilities::default().with_version_tokens(true)
    }

    fn write(&self, scope: &EffectScope, write: DocumentWrite, reply: Reply<WriteOutcome>) {
        match self.answer {
            StoreAnswer::Written => {
                let version = VersionToken::new(write.bytes.clone());
                self.handed
                    .lock()
                    .expect("handed lock")
                    .push((scope.clone(), write));
                reply.send(WriteOutcome::Written { version });
            }
            StoreAnswer::Dropped => drop(reply),
            StoreAnswer::Panicked => panic!("the store panicked"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Seen {
    Unsupported,
    Probe(u32),
    Write(WriteOutcome),
    Lost,
}

type SeenLog = Arc<Mutex<Vec<Seen>>>;

fn seen(log: &SeenLog) -> Vec<Seen> {
    log.lock().expect("seen lock").clone()
}

fn test_scope() -> EffectScope {
    let root = StoreKey::root("/").expect("a root");
    let confine = Confine::new([root.clone()], [root]).expect("a confine");
    let actor = ActorId::opaque("effect-tests").expect("an actor id");
    EffectScope::new(OriginClass::Person, actor, confine)
}

/// A save issued at `now`, which the caller supplies: the core reads no
/// clock, not even in a test (scripts/check_core_guard.sh, rule `clock`).
fn document_write(now: Instant) -> DocumentWrite {
    let key = StoreKey::root("/")
        .and_then(|root| root.join("a.snxsch"))
        .expect("a key");
    DocumentWrite {
        key,
        bytes: b"sheet".to_vec(),
        expect: Expect::Version(VersionToken::new(*b"v1")),
        deadline: save_deadline(now),
    }
}

fn recording_reply(log: &SeenLog) -> Reply<EffectResult> {
    let sink = Arc::clone(log);
    Reply::new(move |completion: Result<EffectResult, Lost>| {
        let seen = match completion {
            Ok(EffectResult::Unsupported(_)) => Seen::Unsupported,
            Ok(EffectResult::Probe(value)) => Seen::Probe(value),
            Ok(EffectResult::WriteDocument(outcome)) => Seen::Write(outcome),
            Err(Lost) => Seen::Lost,
        };
        sink.lock().expect("seen lock").push(seen);
    })
}

fn run(ports: &InstalledPorts, effect: Effect, row: Capability) -> Vec<Seen> {
    let log = SeenLog::default();
    run_into(ports, effect, row, &log);
    seen(&log)
}

fn run_into(ports: &InstalledPorts, effect: Effect, row: Capability, log: &SeenLog) {
    let issued = effect.issue(row).expect("the row issues the effect");
    perform(ports, &test_scope(), issued, recording_reply(log));
}

#[test]
fn an_absent_optional_port_completes_unsupported_once() {
    let ports = InstalledPorts::default();
    // The probe reads, so a `read` row issues it (ADR-0008 D7).
    let seen = run(&ports, Effect::Probe(3), Capability::Read);
    assert_eq!(seen, [Seen::Unsupported]);
}

#[test]
fn an_installed_port_completes_with_its_answer_once() {
    let ports = InstalledPorts {
        probe: Some(Box::new(Doubling)),
        ..InstalledPorts::default()
    };
    let seen = run(&ports, Effect::Probe(3), Capability::Read);
    assert_eq!(seen, [Seen::Probe(6)]);
}

#[test]
fn a_port_that_drops_its_reply_completes_lost_once() {
    let ports = InstalledPorts {
        probe: Some(Box::new(Dropping)),
        ..InstalledPorts::default()
    };
    let seen = run(&ports, Effect::Probe(3), Capability::Read);
    assert_eq!(seen, [Seen::Lost]);
}

#[test]
fn a_port_that_panics_completes_lost_once_and_the_panic_propagates() {
    let ports = InstalledPorts {
        probe: Some(Box::new(Panicking)),
        ..InstalledPorts::default()
    };
    let log = SeenLog::default();
    let unwound = catch_unwind(AssertUnwindSafe(|| {
        run_into(&ports, Effect::Probe(3), Capability::Read, &log);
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
        ..InstalledPorts::default()
    };
    let seen = run(&ports, Effect::ProbeWrite(3), Capability::Save);
    assert_eq!(seen, [Seen::Probe(6)]);
}

// The checks below need the time a save was issued. The core reads no clock,
// so each takes it as `now` and `app/effect_clock_tests.rs`, outside the core,
// runs it with the time, as the effect runner will (write-ledger.md, B4).

/// write-ledger.md, Stage C: a save is `Overdue` 30 seconds after the time
/// the caller passed in.
pub(crate) fn a_save_deadline_is_thirty_seconds_after_the_given_time(issued_at: Instant) {
    assert_eq!(SAVE_OVERDUE_AFTER, std::time::Duration::from_secs(30));
    assert_eq!(
        save_deadline(issued_at).duration_since(issued_at),
        SAVE_OVERDUE_AFTER
    );
}

pub(crate) fn a_document_write_with_no_store_completes_unsupported_once(now: Instant) {
    let ports = InstalledPorts::default();
    let seen = run(
        &ports,
        Effect::WriteDocument(document_write(now)),
        Capability::Save,
    );
    assert_eq!(seen, [Seen::Unsupported]);
}

/// The store gets the stamped scope and the write as issued, and its answer
/// is the effect's one completion.
pub(crate) fn a_document_write_completes_with_the_stores_answer_once(now: Instant) {
    let (ports, handed) = TestStore::ports(StoreAnswer::Written);
    let write = document_write(now);
    let seen = run(
        &ports,
        Effect::WriteDocument(write.clone()),
        Capability::Save,
    );
    let version = VersionToken::new(*b"sheet");
    assert_eq!(seen, [Seen::Write(WriteOutcome::Written { version })]);
    let handed = handed.lock().expect("handed lock").clone();
    assert_eq!(handed, [(test_scope(), write)]);
}

pub(crate) fn a_store_that_drops_the_write_reply_completes_lost_once(now: Instant) {
    let (ports, _) = TestStore::ports(StoreAnswer::Dropped);
    let seen = run(
        &ports,
        Effect::WriteDocument(document_write(now)),
        Capability::Save,
    );
    assert_eq!(seen, [Seen::Lost]);
}

pub(crate) fn a_store_that_panics_completes_lost_once_and_the_panic_propagates(now: Instant) {
    let (ports, _) = TestStore::ports(StoreAnswer::Panicked);
    let log = SeenLog::default();
    let unwound = catch_unwind(AssertUnwindSafe(|| {
        run_into(
            &ports,
            Effect::WriteDocument(document_write(now)),
            Capability::Save,
            &log,
        );
    }));
    let payload = unwound.expect_err("the store's panic propagates");
    assert_eq!(payload.downcast_ref::<&str>(), Some(&"the store panicked"));
    assert_eq!(seen(&log), [Seen::Lost]);
}

/// ADR-0008 D7: a document write needs `save`; any other row is refused when
/// it issues, so the write never reaches a store.
pub(crate) fn a_document_write_is_issued_only_from_a_save_row(now: Instant) {
    assert_eq!(
        Effect::WriteDocument(document_write(now)).needs(),
        Capability::Save
    );
    for row in Capability::ALL {
        let issued = Effect::WriteDocument(document_write(now)).issue(row);
        if row == Capability::Save {
            assert!(issued.is_ok(), "{row}");
        } else {
            assert_eq!(issued.err(), Some(RuleId::EffectExceedsCapability), "{row}");
        }
    }
}

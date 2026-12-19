use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use signex_commands::admission::RuleId;
use signex_commands::capability::Capability;
use signex_io::{
    ActorId, BindEpoch, BindOutcome, Confine, DocumentStore, DocumentWrite, EffectScope, Expect,
    Lost, OriginClass, ReadOutcome, Reply, StoreCapabilities, StoreKey, StoreRoots, VersionToken,
    WriteOutcome,
};

use super::{
    Effect, EffectResult, InstalledPorts, MissingPort, NotPerformed, Performer, PortSet,
    RequiredPort, SAVE_OVERDUE_AFTER, perform, save_deadline,
};
use crate::app::core::ports::admission::{Admitted, BindCompletion, BindHolder};
use crate::app::core::project_id::ProjectId;

/// A root store that binds every root at epoch 1 and records nothing.
struct AnyRoots;

impl StoreRoots for AnyRoots {
    fn bind(&self, _scope: &EffectScope, _root: StoreKey, reply: Reply<BindOutcome>) {
        reply.send(BindOutcome::Bound {
            epoch: BindEpoch::new(1),
        });
    }

    fn release(&self, _scope: &EffectScope, _root: StoreKey, reply: Reply<bool>) {
        reply.send(true);
    }

    fn rebind(
        &self,
        _scope: &EffectScope,
        _from: StoreKey,
        _to: StoreKey,
        reply: Reply<BindOutcome>,
    ) {
        reply.send(BindOutcome::Bound {
            epoch: BindEpoch::new(2),
        });
    }
}

/// The installed ports with `document_store` and, when given, the probe.
fn ports_with(
    document_store: Box<dyn DocumentStore>,
    probe: Option<Box<dyn ProbePort>>,
) -> InstalledPorts {
    let mut ports = InstalledPorts::install(
        PortSet::default()
            .with_document_store(document_store)
            .with_store_roots(Box::new(AnyRoots)),
    )
    .expect("every required port is given");
    ports.probe = probe;
    ports
}

/// The installed ports with a store that answers `Written`, and the probe.
fn probe_ports(probe: Option<Box<dyn ProbePort>>) -> InstalledPorts {
    ports_with(Box::new(TestStore::new(StoreAnswer::Written).0), probe)
}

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
    fn new(answer: StoreAnswer) -> (Self, Handed) {
        let handed = Arc::default();
        let store = Self {
            answer,
            handed: Arc::clone(&handed),
        };
        (store, handed)
    }

    fn ports(answer: StoreAnswer) -> (InstalledPorts, Handed) {
        let (store, handed) = Self::new(answer);
        (ports_with(Box::new(store), None), handed)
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

    /// Answers the key's last name as the document's bytes, once it saw the
    /// scope `perform` passed.
    fn read(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ReadOutcome>) {
        match self.answer {
            StoreAnswer::Written => {
                assert_eq!(scope, &test_scope(), "perform passes the stamped scope");
                let name = key.names().last().map(<[u8]>::to_vec).unwrap_or_default();
                reply.send(Ok(name));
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
    Read(ReadOutcome),
    Bound(BindCompletion),
    Released(bool),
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
    EffectScope::new(OriginClass::Person, actor, confine, BindEpoch::new(1))
}

/// A command of a `row` capability, admitted with the test scope.
fn admitted(row: Capability) -> Admitted {
    Admitted::for_effect_tests(test_scope(), row)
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
            Ok(EffectResult::ReadDocument(outcome)) => Seen::Read(outcome),
            Ok(EffectResult::RootBound(outcome)) => Seen::Bound(outcome),
            Ok(EffectResult::RootReleased(held)) => Seen::Released(held),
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
    let issued = effect
        .issue(&admitted(row))
        .expect("the row issues the effect");
    perform(ports, issued, recording_reply(log));
}

#[test]
fn an_absent_optional_port_completes_unsupported_once() {
    let ports = probe_ports(None);
    // The probe reads, so a `read` row issues it (ADR-0008 D7).
    let seen = run(&ports, Effect::Probe(3), Capability::Read);
    assert_eq!(seen, [Seen::Unsupported]);
}

/// ADR-0006 port table: `DocumentStore` is required, so a set without it,
/// or without the root store, is refused at install and the shell does not
/// start (it replaces the `Unsupported` an absent store answered).
#[test]
fn a_set_without_a_required_port_is_refused_at_install() {
    let no_store = PortSet::default().with_store_roots(Box::new(AnyRoots));
    assert_eq!(
        InstalledPorts::install(no_store).err(),
        Some(MissingPort(RequiredPort::DocumentStore))
    );
    let (store, _) = TestStore::new(StoreAnswer::Written);
    let no_roots = PortSet::default().with_document_store(Box::new(store));
    assert_eq!(
        InstalledPorts::install(no_roots).err(),
        Some(MissingPort(RequiredPort::StoreRoots))
    );
    assert!(InstalledPorts::install(PortSet::default()).is_err());
}

/// Run `effect` under a person's root-lifecycle stamp.
fn run_root_effect(ports: &InstalledPorts, effect: Effect) -> Vec<Seen> {
    let log = SeenLog::default();
    let stamp = Admitted::root_lifecycle_for_tests(test_scope());
    let issued = effect.issue(&stamp).expect("a root grant issues it");
    perform(ports, issued, recording_reply(&log));
    seen(&log)
}

/// The root binds go to the installed root store with the stamped scope,
/// and the bind's answer comes back as `perform`'s completion for its root.
#[test]
fn a_root_bind_and_release_complete_with_the_root_stores_answer() {
    let ports = probe_ports(None);
    let root = StoreKey::root("/").expect("a root");
    let holder = BindHolder::Project(ProjectId::test_id(1));
    let bind = Effect::BindRoot {
        root: root.clone(),
        holder,
    };
    let bound = run_root_effect(&ports, bind);
    let completion = BindCompletion::for_tests(
        holder,
        root.clone(),
        BindOutcome::Bound {
            epoch: BindEpoch::new(1),
        },
    );
    assert_eq!(bound, [Seen::Bound(completion)]);
    let released = run_root_effect(&ports, Effect::ReleaseRoot(root));
    assert_eq!(released, [Seen::Released(true)]);
}

/// A command's stamp, of any row, an agent's included, never issues a
/// root's bind, release or rebind; a root grant never issues a command's
/// effect. Neither reaches `perform`.
#[test]
fn a_root_effect_issues_only_under_a_root_grant() {
    let root = StoreKey::root("/").expect("a root");
    let root_effects = || {
        [
            Effect::BindRoot {
                root: root.clone(),
                holder: BindHolder::Run,
            },
            Effect::ReleaseRoot(root.clone()),
            Effect::RebindRoot {
                from: root.clone(),
                to: root.clone(),
                project: ProjectId::test_id(1),
            },
        ]
    };
    for row in Capability::ALL {
        for effect in root_effects() {
            let refused = effect.issue(&admitted(row)).err();
            assert_eq!(refused, Some(RuleId::EffectExceedsCapability), "{row}");
        }
    }
    let grant = Admitted::root_lifecycle_for_tests(test_scope());
    assert_eq!(
        Effect::Probe(1).issue(&grant).err(),
        Some(RuleId::EffectExceedsCapability)
    );
    assert_eq!(
        Effect::ProbeWrite(1).issue(&grant).err(),
        Some(RuleId::EffectExceedsCapability)
    );
}

#[test]
fn an_installed_port_completes_with_its_answer_once() {
    let ports = probe_ports(Some(Box::new(Doubling)));
    let seen = run(&ports, Effect::Probe(3), Capability::Read);
    assert_eq!(seen, [Seen::Probe(6)]);
}

#[test]
fn a_port_that_drops_its_reply_completes_lost_once() {
    let ports = probe_ports(Some(Box::new(Dropping)));
    let seen = run(&ports, Effect::Probe(3), Capability::Read);
    assert_eq!(seen, [Seen::Lost]);
}

#[test]
fn a_port_that_panics_completes_lost_once_and_the_panic_propagates() {
    let ports = probe_ports(Some(Box::new(Panicking)));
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
        assert!(Effect::Probe(1).issue(&admitted(row)).is_ok(), "{row}");
    }
}

/// ADR-0008 D7, exit check (6) of SS-0b: a write effect from a `read` row
/// is refused when issued, so it never reaches `perform`; a `save` row
/// issues it, and it runs.
#[test]
fn a_write_effect_from_a_read_row_is_refused_when_issued() {
    assert_eq!(Effect::ProbeWrite(3).needs(), Capability::Save);
    let refused = Effect::ProbeWrite(3)
        .issue(&admitted(Capability::Read))
        .err();
    assert_eq!(refused, Some(RuleId::EffectExceedsCapability));
    let refused = Effect::ProbeWrite(3)
        .issue(&admitted(Capability::Edit))
        .err();
    assert_eq!(refused, Some(RuleId::EffectExceedsCapability));

    let ports = probe_ports(Some(Box::new(Doubling)));
    let seen = run(&ports, Effect::ProbeWrite(3), Capability::Save);
    assert_eq!(seen, [Seen::Probe(6)]);
}

/// The key of `name` under the store's root.
fn document_key(name: &str) -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join(name))
        .expect("a key")
}

/// What a performer for a command of `row` completes `effect` with, as a
/// `Seen` so it compares.
fn performed(
    ports: &InstalledPorts,
    row: Capability,
    effect: Effect,
) -> Result<Seen, NotPerformed> {
    Performer::within(ports, &admitted(row), |performer| performer.perform(effect)).map(|result| {
        match result {
            EffectResult::ReadDocument(outcome) => Seen::Read(outcome),
            EffectResult::Probe(value) => Seen::Probe(value),
            EffectResult::Unsupported(_) => Seen::Unsupported,
            _ => panic!("an answer no test effect gives"),
        }
    })
}

/// A job's performer issues its read under the command's stamp, the store
/// gets the stamped scope (`TestStore::read` checks it), and its answer is
/// what the job gets back.
#[test]
fn a_performer_reads_through_the_store_with_the_admitted_scope() {
    let (ports, _) = TestStore::ports(StoreAnswer::Written);
    let read = Effect::ReadDocument(document_key("a.snxsym"));
    assert_eq!(read.needs(), Capability::Read);
    let answer = performed(&ports, Capability::Read, read);
    assert_eq!(answer, Ok(Seen::Read(Ok(b"a.snxsym".to_vec()))));
}

/// A performer issues only what its one stamp allows: a write from a `read`
/// row and a root's release are refused before `perform`, so the probe port
/// (absent here, which would answer `Unsupported`) is never reached.
#[test]
fn a_performer_refuses_an_effect_beyond_its_stamp() {
    let ports = probe_ports(None);
    let refused = Err(NotPerformed::Refused(RuleId::EffectExceedsCapability));
    assert_eq!(
        performed(&ports, Capability::Read, Effect::ProbeWrite(1)),
        refused
    );
    let release = Effect::ReleaseRoot(document_key("p"));
    assert_eq!(performed(&ports, Capability::Save, release), refused);
    assert_eq!(
        performed(&ports, Capability::Read, Effect::Probe(1)),
        Ok(Seen::Unsupported)
    );
}

/// A store that drops a read's reply leaves the job with `Lost`, never a
/// wait that does not end.
#[test]
fn a_performer_reports_a_dropped_read_as_lost() {
    let (ports, _) = TestStore::ports(StoreAnswer::Dropped);
    let read = Effect::ReadDocument(document_key("a.snxsym"));
    assert_eq!(
        performed(&ports, Capability::Read, read),
        Err(NotPerformed::Lost)
    );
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
        let issued = Effect::WriteDocument(document_write(now)).issue(&admitted(row));
        if row == Capability::Save {
            assert!(issued.is_ok(), "{row}");
        } else {
            assert_eq!(issued.err(), Some(RuleId::EffectExceedsCapability), "{row}");
        }
    }
}

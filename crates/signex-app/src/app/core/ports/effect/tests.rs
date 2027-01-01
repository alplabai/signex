use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use signex_commands::admission::{RuleId, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_io::{
    ActorId, ArtifactOutcome, ArtifactSink, ArtifactWrite, BindEpoch, BindOutcome, Confine,
    DocumentStore, DocumentWrite, EffectScope, Expect, FileByPathOutcome, FileByPathWrite, Lost,
    OriginClass, PickedFileReader, PickedFileWrite, PickedFolderOutcome, PickedFolderWrite,
    PlaceKind, Placement, ProbeOutcome, ReadOutcome, Reply, StoreCapabilities, StoreKey,
    StoreRoots, VersionToken, WriteOutcome,
};

use super::recovery_tests::no_recovery;
use super::{
    Effect, EffectResult, InstalledPorts, IssueRefused, MissingPort, NotPerformed, Performer,
    PortSet, RequiredPort, SAVE_OVERDUE_AFTER, perform,
};
use crate::app::core::ports::admission::{
    Action, Admission, Admitted, BindCompletion, BindHolder, EffectTarget,
};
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

/// A journal sink for tests that journal nothing: it refuses every append
/// (`NotAppended::Refused` with an IO failure), so a test that did journal
/// sees it fail.
pub(crate) struct NoJournal;

impl signex_io::JournalReader for NoJournal {
    fn read(
        &self,
        _scope: &EffectScope,
        _read: signex_io::JournalRead,
        reply: Reply<signex_io::JournalReadOutcome>,
    ) {
        reply.send(Err(signex_io::Failure::Io(
            "no journal in this test".into(),
        )));
    }
}

impl signex_io::JournalSink for NoJournal {
    fn append(
        &self,
        _scope: &EffectScope,
        _append: signex_io::JournalAppend,
        reply: Reply<signex_io::JournalOutcome>,
    ) {
        reply.send(Err(signex_io::NotAppended::Refused(
            signex_io::Failure::Io("no journal in this test".into()),
        )));
    }
}

/// A personal store for tests that keep no personal record: it refuses
/// every read and write, so a test that did use one sees it fail.
pub(crate) struct NoPersonal;

impl signex_io::PersonalStore for NoPersonal {
    fn read(
        &self,
        _scope: &EffectScope,
        _at: signex_io::PersonalItem,
        reply: Reply<signex_io::PersonalReadOutcome>,
    ) {
        reply.send(Err(signex_io::Failure::Io(
            "no personal store in this test".into(),
        )));
    }

    fn write(
        &self,
        _scope: &EffectScope,
        _write: signex_io::PersonalWrite,
        reply: Reply<WriteOutcome>,
    ) {
        reply.send(WriteOutcome::Failed(signex_io::Failure::Io(
            "no personal store in this test".into(),
        )));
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
            .with_store_roots(Box::new(AnyRoots))
            .with_journal_sink(Box::new(NoJournal))
            .with_journal_reader(Box::new(NoJournal))
            .with_personal_store(Box::new(NoPersonal))
            .with_recovery_store(no_recovery()),
    )
    .expect("every required port is given");
    ports.probe = probe;
    ports
}

/// The installed ports with a store that answers `Written`, and the probe.
pub(super) fn probe_ports(probe: Option<Box<dyn ProbePort>>) -> InstalledPorts {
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
    Listed(signex_io::ListOutcome),
    GrantedListed(signex_io::FolderListOutcome),
    Changed(signex_io::ChangeOutcome),
    Bound(BindCompletion),
    Released(bool),
    Artifact(ArtifactOutcome),
    Placed(ProbeOutcome),
    Journaled(signex_io::JournalOutcome),
    JournalRead(signex_io::JournalReadOutcome),
    Version(signex_vcs::VersionReadOutcome),
    LastRecorded(signex_vcs::LastRecordedOutcome),
    HistoryViewed(signex_vcs::view::HistoryViewOutcome),
    Recorded(signex_vcs::RecordOutcome),
    RepositoryChanged(signex_vcs::change::RepositoryChangeOutcome),
    BranchSwitched(signex_vcs::change::SwitchOutcome),
    BranchRead(signex_vcs::change::BranchReadOutcome),
    PathOperation(signex_io::OperationOutcome),
    PersonalRead(signex_io::PersonalReadOutcome),
    /// An answer of a library slice port, as it prints (`tool_ports/tests.rs`
    /// checks them).
    Tool(String),
    Package(signex_io::PackageWritten),
    Cleared(signex_io::OutputsCleared),
    FileByPath(signex_io::FileByPathOutcome),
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

/// A command of a `row` capability, admitted with the test scope for every
/// key under the store's root.
fn admitted(row: Capability) -> Admitted {
    let root = StoreKey::root("/").expect("a root");
    admitted_on(row, EffectTarget::Under(root))
}

/// A command of a `row` capability, admitted with the test scope for `on`.
fn admitted_on(row: Capability, on: EffectTarget) -> Admitted {
    Admitted::for_effect_tests(test_scope(), row, on)
}

/// `effect-exceeds-capability`, as `Effect::issue` refuses it.
fn exceeds() -> IssueRefused {
    IssueRefused::Rule(RuleId::EffectExceedsCapability)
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
        deadline: now + SAVE_OVERDUE_AFTER,
    }
}

fn recording_reply(log: &SeenLog) -> Reply<EffectResult> {
    let sink = Arc::clone(log);
    Reply::new(move |completion: Result<EffectResult, Lost>| {
        let seen = match completion {
            Ok(EffectResult::Unsupported(_)) => Seen::Unsupported,
            Ok(EffectResult::Probe(value)) => Seen::Probe(value),
            Ok(EffectResult::PersonalRead(outcome)) => Seen::PersonalRead(outcome),
            Ok(EffectResult::WriteDocument(outcome) | EffectResult::PersonalWritten(outcome)) => {
                Seen::Write(outcome)
            }
            Ok(EffectResult::ReadDocument(outcome)) => Seen::Read(outcome),
            Ok(EffectResult::FolderListed(outcome)) => Seen::Listed(outcome),
            Ok(EffectResult::GrantedFolderListed(outcome)) => Seen::GrantedListed(outcome),
            Ok(EffectResult::DocumentsChanged(outcome)) => Seen::Changed(outcome),
            Ok(EffectResult::RootBound(outcome)) => Seen::Bound(outcome),
            Ok(EffectResult::RootReleased(held)) => Seen::Released(held),
            Ok(EffectResult::ArtifactWritten(outcome)) => Seen::Artifact(outcome),
            Ok(EffectResult::PickedFolderWritten(outcome)) => {
                Seen::Artifact(outcome.map_err(|stopped| stopped.failure))
            }
            Ok(EffectResult::ArtifactProbed(outcome)) => Seen::Placed(outcome),
            Ok(EffectResult::JournalAppended(outcome)) => Seen::Journaled(outcome),
            Ok(EffectResult::JournalRead(outcome)) => Seen::JournalRead(outcome),
            Ok(EffectResult::VersionRead(outcome)) => Seen::Version(outcome),
            Ok(EffectResult::LastRecorded(outcome)) => Seen::LastRecorded(outcome),
            Ok(EffectResult::HistoryViewed(outcome)) => Seen::HistoryViewed(outcome),
            Ok(EffectResult::VersionRecorded(outcome)) => Seen::Recorded(outcome),
            Ok(EffectResult::RepositoryChanged(outcome)) => Seen::RepositoryChanged(outcome),
            Ok(EffectResult::BranchSwitched(outcome)) => Seen::BranchSwitched(outcome),
            Ok(EffectResult::BranchRead(outcome)) => Seen::BranchRead(outcome),
            Ok(EffectResult::PathOperation(outcome)) => Seen::PathOperation(outcome),
            Ok(EffectResult::RecoveryAnswered(outcome)) => Seen::Tool(format!("{outcome:?}")),
            Ok(EffectResult::LibraryAnswered(outcome)) => Seen::Tool(format!("{outcome:?}")),
            Ok(EffectResult::DistributorAnswered(outcome)) => Seen::Tool(format!("{outcome:?}")),
            Ok(EffectResult::CredentialChanged(outcome)) => Seen::Tool(format!("{outcome:?}")),
            Ok(EffectResult::ConverterEnded(outcome)) => Seen::Tool(format!("{outcome:?}")),
            Ok(EffectResult::PackageWritten(done)) => Seen::Package(*done),
            Ok(EffectResult::OutputsCleared(done)) => Seen::Cleared(done),
            Ok(EffectResult::FileByPathWritten(outcome)) => Seen::FileByPath(outcome),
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
/// or without the root store or the journal sink, is refused at install
/// and the shell does not start (it replaces the `Unsupported` an absent
/// store answered).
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
    let (store, _) = TestStore::new(StoreAnswer::Written);
    let no_journal = PortSet::default()
        .with_document_store(Box::new(store))
        .with_store_roots(Box::new(AnyRoots));
    assert_eq!(
        InstalledPorts::install(no_journal).err(),
        Some(MissingPort(RequiredPort::JournalSink))
    );
    let (store, _) = TestStore::new(StoreAnswer::Written);
    let no_reader = PortSet::default()
        .with_document_store(Box::new(store))
        .with_store_roots(Box::new(AnyRoots))
        .with_journal_sink(Box::new(NoJournal));
    assert_eq!(
        InstalledPorts::install(no_reader).err(),
        Some(MissingPort(RequiredPort::JournalReader))
    );
    let (store, _) = TestStore::new(StoreAnswer::Written);
    let no_personal = PortSet::default()
        .with_document_store(Box::new(store))
        .with_store_roots(Box::new(AnyRoots))
        .with_journal_sink(Box::new(NoJournal))
        .with_journal_reader(Box::new(NoJournal));
    assert_eq!(
        InstalledPorts::install(no_personal).err(),
        Some(MissingPort(RequiredPort::PersonalStore))
    );
    let (store, _) = TestStore::new(StoreAnswer::Written);
    let no_recovery = PortSet::default()
        .with_document_store(Box::new(store))
        .with_store_roots(Box::new(AnyRoots))
        .with_journal_sink(Box::new(NoJournal))
        .with_journal_reader(Box::new(NoJournal))
        .with_personal_store(Box::new(NoPersonal));
    assert_eq!(
        InstalledPorts::install(no_recovery).err(),
        Some(MissingPort(RequiredPort::RecoveryStore))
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
            assert_eq!(refused, Some(exceeds()), "{row}");
        }
    }
    let grant = Admitted::root_lifecycle_for_tests(test_scope());
    assert_eq!(Effect::Probe(1).issue(&grant).err(), Some(exceeds()));
    assert_eq!(Effect::ProbeWrite(1).issue(&grant).err(), Some(exceeds()));
}

/// A root grant acts only on the roots its scope names: a release of
/// another root is refused when issued.
#[test]
fn a_root_grant_acts_only_on_its_own_roots() {
    let grant = Admitted::root_lifecycle_for_tests(test_scope());
    let other = document_key("p");
    assert_eq!(
        Effect::ReleaseRoot(other.clone()).issue(&grant).err(),
        Some(IssueRefused::OutsideTarget(other))
    );
    let own = StoreKey::root("/").expect("a root");
    assert!(Effect::ReleaseRoot(own).issue(&grant).is_ok());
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
    assert_eq!(refused, Some(exceeds()));
    let refused = Effect::ProbeWrite(3)
        .issue(&admitted(Capability::Edit))
        .err();
    assert_eq!(refused, Some(exceeds()));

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

/// A performer's completion as a `Seen`, so it compares.
fn seen_of(done: Result<EffectResult, NotPerformed>) -> Result<Seen, NotPerformed> {
    done.map(|result| match result {
        EffectResult::ReadDocument(outcome) => Seen::Read(outcome),
        EffectResult::Probe(value) => Seen::Probe(value),
        EffectResult::Unsupported(_) => Seen::Unsupported,
        _ => panic!("an answer no test effect gives"),
    })
}

/// What a performer for a command of `row` completes `effect` with.
fn performed(
    ports: &InstalledPorts,
    row: Capability,
    effect: Effect,
) -> Result<Seen, NotPerformed> {
    Performer::within(ports, admitted(row), |performer| {
        seen_of(performer.perform(effect))
    })
}

/// What one performer over the stamp `admitted` completes each of
/// `effects` with, in order.
fn performed_all(
    ports: &InstalledPorts,
    admitted: Admitted,
    effects: Vec<Effect>,
) -> Vec<Result<Seen, NotPerformed>> {
    Performer::within(ports, admitted, |performer| {
        effects
            .into_iter()
            .map(|effect| seen_of(performer.perform(effect)))
            .collect()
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
    let refused = Err(NotPerformed::Refused(exceeds()));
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

/// A stamp for one key reaches that key only: however many effects a job
/// asks for, one at another key is refused when issued, typed, and never
/// reaches the store.
#[test]
fn a_performer_refuses_an_effect_at_another_key_than_its_stamp() {
    let (ports, _) = TestStore::ports(StoreAnswer::Written);
    let (own, other) = (document_key("a.snxsym"), document_key("b.snxsym"));
    let stamp = admitted_on(Capability::Read, EffectTarget::Exact(own.clone()));

    let answers = performed_all(
        &ports,
        stamp,
        vec![
            Effect::ReadDocument(own.clone()),
            Effect::ReadDocument(other.clone()),
            Effect::ReadDocument(own),
        ],
    );

    let read = Ok(Seen::Read(Ok(b"a.snxsym".to_vec())));
    let outside = Err(NotPerformed::Refused(IssueRefused::OutsideTarget(other)));
    assert_eq!(answers, [read.clone(), outside, read]);
}

/// A stamp for a folder reaches every key under it, as many as the job
/// asks for, and none outside it.
#[test]
fn a_performer_refuses_an_effect_outside_its_folder() {
    let (ports, _) = TestStore::ports(StoreAnswer::Written);
    let folder = document_key("out");
    let inside = |name: &str| folder.join(name).expect("a key");
    let beside = document_key("outside.pdf");
    let stamp = admitted_on(Capability::Read, EffectTarget::Under(folder.clone()));

    let answers = performed_all(
        &ports,
        stamp,
        vec![
            Effect::ReadDocument(inside("a.pdf")),
            Effect::ReadDocument(inside("b.pdf")),
            Effect::ReadDocument(beside.clone()),
        ],
    );

    assert_eq!(
        answers,
        [
            Ok(Seen::Read(Ok(b"a.pdf".to_vec()))),
            Ok(Seen::Read(Ok(b"b.pdf".to_vec()))),
            Err(NotPerformed::Refused(IssueRefused::OutsideTarget(beside))),
        ]
    );
}

/// A store that keeps a read's reply and never answers holds no job
/// forever: past the deadline the job gets `Overdue`.
#[test]
fn a_performer_reports_a_kept_reply_as_overdue() {
    let ports = ports_with(Box::new(KeepingStore::default()), None);
    let key = document_key("a.snxsym");
    let stamp = admitted_on(Capability::Read, EffectTarget::Exact(key.clone()));

    let answer =
        Performer::within_deadline(&ports, stamp, Duration::from_millis(20), |performer| {
            seen_of(performer.perform(Effect::ReadDocument(key)))
        });

    assert_eq!(answer, Err(NotPerformed::Overdue));
}

/// A store that keeps every reply it gets, unanswered, until it is dropped.
#[derive(Default)]
struct KeepingStore {
    kept: Mutex<Vec<Reply<ReadOutcome>>>,
}

impl DocumentStore for KeepingStore {
    fn capabilities(&self) -> StoreCapabilities {
        StoreCapabilities::default()
    }

    fn write(&self, _scope: &EffectScope, _write: DocumentWrite, reply: Reply<WriteOutcome>) {
        drop(reply);
    }

    fn read(&self, _scope: &EffectScope, _key: StoreKey, reply: Reply<ReadOutcome>) {
        self.kept.lock().expect("kept lock").push(reply);
    }
}

// The checks below need the time a save was issued. The core reads no clock,
// so each takes it as `now` and `app/effect_clock_tests.rs`, outside the core,
// runs it with the time, as the effect runner will (write-ledger.md, B4).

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
            assert_eq!(issued.err(), Some(exceeds()), "{row}");
        }
    }
}

/// An artifact sink that writes nothing: it answers each write `Ok` and
/// each probe with a placement under the test root, once it saw the scope
/// `perform` passed.
struct TestSink;

impl ArtifactSink for TestSink {
    fn write(&self, scope: &EffectScope, _write: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        assert_eq!(scope, &test_scope(), "perform passes the stamped scope");
        reply.send(Ok(()));
    }

    fn write_picked(
        &self,
        _scope: &EffectScope,
        _write: PickedFileWrite,
        reply: Reply<ArtifactOutcome>,
    ) {
        reply.send(Ok(()));
    }

    fn write_picked_folder(
        &self,
        _: &EffectScope,
        _: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        reply.send(Ok(()));
    }

    fn write_folder_by_path(
        &self,
        _: &EffectScope,
        _: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        reply.send(Ok(()));
    }

    fn write_file_by_path(
        &self,
        _: &EffectScope,
        _: FileByPathWrite,
        reply: Reply<FileByPathOutcome>,
    ) {
        reply.send(Ok(()));
    }

    fn make_folder(&self, scope: &EffectScope, _folder: StoreKey, reply: Reply<ArtifactOutcome>) {
        assert_eq!(scope, &test_scope(), "perform passes the stamped scope");
        reply.send(Ok(()));
    }

    fn probe(&self, scope: &EffectScope, key: StoreKey, reply: Reply<ProbeOutcome>) {
        assert_eq!(scope, &test_scope(), "perform passes the stamped scope");
        reply.send(Ok(Placement {
            root: StoreKey::root("/").expect("a root"),
            below: key.names().map(<[u8]>::to_vec).collect(),
            kind: PlaceKind::Nothing,
            link: false,
        }));
    }
}

fn sink_ports() -> InstalledPorts {
    let (store, _) = TestStore::new(StoreAnswer::Written);
    InstalledPorts::install(
        PortSet::default()
            .with_document_store(Box::new(store))
            .with_store_roots(Box::new(AnyRoots))
            .with_artifact_sink(Box::new(TestSink))
            .with_journal_sink(Box::new(NoJournal))
            .with_journal_reader(Box::new(NoJournal))
            .with_personal_store(Box::new(NoPersonal))
            .with_recovery_store(no_recovery()),
    )
    .expect("every required port is given")
}

fn output_write() -> ArtifactWrite {
    ArtifactWrite {
        key: document_key("a.gbr"),
        bytes: b"G04*".to_vec(),
        replace: true,
    }
}

/// ADR-0008 D7: an output write or folder needs `export`; any other row is
/// refused when it issues. The probe only reads, so every row issues it.
#[test]
fn an_output_write_is_issued_only_from_an_export_row_and_a_probe_from_any() {
    for row in Capability::ALL {
        let write = Effect::WriteArtifact(output_write()).issue(&admitted(row));
        let folder = Effect::MakeArtifactFolder(document_key("out")).issue(&admitted(row));
        let probe = Effect::ProbeArtifact(document_key("out")).issue(&admitted(row));
        assert!(probe.is_ok(), "{row}");
        if row == Capability::Export {
            assert!(write.is_ok() && folder.is_ok(), "{row}");
        } else {
            assert_eq!(write.err(), Some(exceeds()), "{row}");
            assert_eq!(folder.err(), Some(exceeds()), "{row}");
        }
    }
}

/// A document's folder needs `save`, as its write does, at the stamp's own
/// key; a store without folders answers so.
#[test]
fn a_document_folder_is_issued_only_from_a_save_row_and_for_its_own_key() {
    let folder = || Effect::MakeDocumentFolder(document_key("notebook"));
    for row in Capability::ALL {
        let issued = folder().issue(&admitted(row));
        assert_eq!(issued.is_ok(), row == Capability::Save, "{row}");
    }
    let file = admitted_on(
        Capability::Save,
        EffectTarget::Exact(document_key("a.snxsch")),
    );
    let outside = IssueRefused::OutsideTarget(document_key("notebook"));
    assert_eq!(folder().issue(&file).err(), Some(outside));

    let (ports, _) = TestStore::ports(StoreAnswer::Written);
    let made = run(&ports, folder(), Capability::Save);
    assert!(matches!(made[..], [Seen::Changed(Err(_))]), "{made:?}");
}

/// A run stamped `Under` its output folder issues no output effect, probe
/// included, on a key outside that folder.
#[test]
fn output_effects_outside_the_runs_folder_are_refused_when_issued() {
    let out = document_key("out");
    let stamp = admitted_on(Capability::Export, EffectTarget::Under(out.clone()));
    let inside = out.join("a.gbr").expect("a key");
    let beside = document_key("a.gbr");
    let write = |key: &StoreKey| {
        Effect::WriteArtifact(ArtifactWrite {
            key: key.clone(),
            bytes: Vec::new(),
            replace: true,
        })
    };
    assert!(write(&inside).issue(&stamp).is_ok());
    assert!(Effect::ProbeArtifact(out.clone()).issue(&stamp).is_ok());
    let outside = Some(IssueRefused::OutsideTarget(beside.clone()));
    assert_eq!(write(&beside).issue(&stamp).err(), outside);
    let made = Effect::MakeArtifactFolder(beside.clone()).issue(&stamp);
    assert_eq!(made.err(), outside);
    let probed = Effect::ProbeArtifact(beside.clone()).issue(&stamp);
    assert_eq!(probed.err(), outside);
}

/// A stamp for a folder and one file beside it holds what lies under the
/// folder and that one name, and nothing else of the folder above.
#[test]
fn a_stamp_for_a_folder_and_one_file_holds_nothing_else_beside_them() {
    let (out, zip) = (document_key("out"), document_key("out.zip"));
    let target = EffectTarget::UnderAnd {
        folder: out.clone(),
        file: zip.clone(),
    };
    let stamp = admitted_on(Capability::Export, target);
    let probe = |key: StoreKey| Effect::ProbeArtifact(key).issue(&stamp).err();
    let below = |key: &StoreKey| key.join("a.gbr").expect("a key");

    assert_eq!(probe(out.clone()), None);
    assert_eq!(probe(below(&out)), None);
    assert_eq!(probe(zip.clone()), None);
    let above = StoreKey::root("/").expect("a root");
    for outside in [document_key("board.snxpcb"), below(&zip), above] {
        assert_eq!(
            probe(outside.clone()),
            Some(IssueRefused::OutsideTarget(outside))
        );
    }
}

/// Answers a picked read with the file's last name.
struct NamesPicked;

impl PickedFileReader for NamesPicked {
    fn read_picked(&self, scope: &EffectScope, file: StoreKey, reply: Reply<ReadOutcome>) {
        assert!(scope.confine().read().contains(&file), "the stamped scope");
        let name = file.names().last().map(<[u8]>::to_vec).unwrap_or_default();
        reply.send(Ok(name));
    }
}

/// A picked read and a listing by path reach their ports once each under
/// admission's own stamps (`TestSink` answers a listing with the port's own
/// default), and are `Unsupported` in a shell without them.
#[test]
fn a_picked_read_and_a_listing_by_path_reach_their_ports() {
    let (membership, user) = unrestricted();
    let admission = Admission::desktop(membership).0;
    let person = Subject::person(user);
    let (file, out) = (document_key("a.snxsch"), document_key("out"));
    let to_read = admission
        .admit_picked_read(&person, file.clone())
        .expect("admitted");
    let folder = admission
        .admit_picked_folder_listing(&person, out.clone())
        .expect("admitted");
    let both = |ports: &InstalledPorts| {
        let log = SeenLog::default();
        let read = Effect::ReadPickedFile(file.clone()).issue(&to_read);
        perform(ports, read.expect("issued"), recording_reply(&log));
        let list = Effect::ListFolderByPath(out.clone()).issue(&folder);
        perform(ports, list.expect("issued"), recording_reply(&log));
        seen(&log)
    };

    let mut ports = sink_ports();
    ports.picked_files = Some(Box::new(NamesPicked));
    let [read, listed] = both(&ports).try_into().expect("one answer each");
    assert_eq!(read, Seen::Read(Ok(b"a.snxsch".to_vec())));
    assert!(matches!(listed, Seen::Listed(Err(_))), "{listed:?}");
    let bare = both(&probe_ports(None));
    assert_eq!(bare, [Seen::Unsupported, Seen::Unsupported]);
}

/// Only a picked file's stamp may replace a link. The sink answers `Ok` to
/// every write that reaches it, so a refusal means that it was not asked.
#[test]
fn a_commands_file_write_that_replaces_a_link_never_reaches_the_sink() {
    let ports = sink_ports();
    let admission = Admission::desktop(unrestricted().0).0;
    let export = Action::Row {
        capability: Some(Capability::Export),
        session_wide: false,
    };
    let folder = document_key("out");
    let file = folder.join("a.pdf").expect("a key");
    let command = || {
        let agent = Subject::agent(unrestricted().1);
        admission
            .admit_command_folder(&agent, &export, folder.clone(), None)
            .expect("admitted")
    };
    let picked = || {
        let person = Subject::person(unrestricted().1);
        admission
            .admit_picked_file(&person, file.clone())
            .expect("admitted")
    };
    let write = |stamp: Admitted, replaces_link: bool| {
        let effect = Effect::WriteFileByPath(FileByPathWrite {
            file: ArtifactWrite {
                key: file.clone(),
                ..output_write()
            },
            replaces_link,
        });
        Performer::within(&ports, stamp, |performer| performer.perform(effect))
    };
    let landed = |done| matches!(done, Ok(EffectResult::FileByPathWritten(Ok(()))));

    let refused = write(command(), true).err();
    assert_eq!(refused, Some(NotPerformed::Refused(exceeds())));
    assert!(landed(write(command(), false)));
    assert!(landed(write(picked(), true)));
}

/// The sink gets the stamped scope and its answers come back once each; a
/// shell without the sink answers `Unsupported`.
#[test]
fn output_effects_reach_the_installed_sink_or_complete_unsupported() {
    let ports = sink_ports();
    let wrote = run(
        &ports,
        Effect::WriteArtifact(output_write()),
        Capability::Export,
    );
    assert_eq!(wrote, [Seen::Artifact(Ok(()))]);
    let made = run(
        &ports,
        Effect::MakeArtifactFolder(document_key("out")),
        Capability::Export,
    );
    assert_eq!(made, [Seen::Artifact(Ok(()))]);
    let placed = run(
        &ports,
        Effect::ProbeArtifact(document_key("out")),
        Capability::Read,
    );
    let placement = Placement {
        root: StoreKey::root("/").expect("a root"),
        below: vec![b"out".to_vec()],
        kind: PlaceKind::Nothing,
        link: false,
    };
    assert_eq!(placed, [Seen::Placed(Ok(placement))]);

    let bare = probe_ports(None);
    let unsupported = run(
        &bare,
        Effect::WriteArtifact(output_write()),
        Capability::Export,
    );
    assert_eq!(unsupported, [Seen::Unsupported]);
}

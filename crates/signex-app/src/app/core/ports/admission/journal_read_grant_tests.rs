//! The journal read grant (IO grant series S5a): what makes a journal read
//! read-only is the stamp, checked by `Effect::issue`, not the scope. These
//! tests run on recording ports only, with no adapter and no file system:
//! a read stamp issues a read of its one project's one journal and nothing
//! else, whatever its scope reaches, and no other stamp issues that read.
//! The checks that build a document write take the time from
//! `app/effect_clock_tests.rs`, since the core reads no clock.

use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use signex_commands::admission::{
    Ceiling, Decision, Membership, RuleId, ScopeRefusal, Subject, unrestricted,
};
use signex_commands::capability::Capability;
use signex_commands::permission::AgentPermissionMode;
use signex_io::{
    ActorId, AppendCutoff, ArtifactOutcome, ArtifactSink, ArtifactWrite, BindEpoch, BindOutcome,
    ClearOutputs, Confine, DocumentStore, DocumentWrite, EffectScope, Expect, FileByPathWrite,
    JOURNAL_FOLDER, JournalAppend, JournalKind, JournalOutcome, JournalRead, JournalReadOutcome,
    JournalReader, JournalSink, Made, OldFile, OriginClass, PackageWrite, PersonalItem,
    PersonalKind, PersonalReadOutcome, PersonalStore, PersonalWrite, PickedFileWrite,
    PickedFolderOutcome, PickedFolderWrite, ProbeOutcome, ReadOutcome, RecoveryNames, RemoveEntry,
    Reply, RetargetEntry, StoreCapabilities, StoreKey, StoreRoots, ToBin, VersionToken,
    WriteOutcome,
};
use signex_library::DistributorSource;
use signex_library::ports::{
    ConverterRun, CredentialChange, CredentialName, DistributorRequest, LibraryRequest,
};
use signex_vcs::change::{
    BranchQuery, BranchRead, BranchSwitch, BranchTarget, Change, RepositoryChange,
};
use signex_vcs::view::{HistoryQuery, HistoryRead};
use signex_vcs::{RecordedContent, VersionRead, VersionRecord};

use super::bound_roots::Recorded;
use super::stamp::NotAdmitted;
use super::{Admission, Admitted, BindHolder, EffectTarget};
use crate::app::core::ports::effect::recovery_tests::LostRecovery;
use crate::app::core::ports::effect::{
    Effect, EffectResult, InstalledPorts, IssueRefused, PortSet, RecoveryRequest, perform,
};
use crate::app::core::project_id::ProjectId;

const P: ProjectId = ProjectId::test_id(1);
const EPOCH: BindEpoch = BindEpoch::new(7);
const KIND: JournalKind = JournalKind::Edits;

fn root() -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join("p"))
        .expect("a key")
}

fn other_root() -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join("q"))
        .expect("a key")
}

fn bound() -> Admission {
    let mut admission = Admission::desktop(unrestricted().0).0;
    let recorded = admission.roots.project_bound(P, root(), EPOCH, true);
    assert_eq!(recorded, Recorded::Bound);
    admission
}

fn agent() -> Subject {
    Subject::agent(unrestricted().1)
}

fn granted() -> JournalRead {
    JournalRead {
        project: root(),
        kind: KIND,
    }
}

fn read_stamp() -> Admitted {
    bound()
        .admit_journal_read(&agent(), P, KIND)
        .expect("admitted")
}

/// A read stamp whose scope reads and writes the whole project: what the
/// stamp issues must not rest on its scope's write set.
fn wide_read_stamp() -> Admitted {
    let confine = Confine::new([root()], [root()]).expect("a confine");
    let scope = EffectScope::new(OriginClass::Agent, unrestricted().1, confine, EPOCH)
        .held_by(root(), EPOCH);
    Admitted::journal_read_for_tests(scope, granted())
}

fn exceeds() -> Option<IssueRefused> {
    Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
}

/// One effect of every kind, each at the granted project's own key, so no
/// refusal of them comes from a wrong key. `ReadJournal` is the granted
/// read itself.
pub(super) fn one_of_each(now: Instant) -> Vec<Effect> {
    let effects = vec![
        Effect::WriteDocument(DocumentWrite {
            key: root(),
            bytes: b"x".to_vec(),
            expect: Expect::Version(VersionToken::new(*b"v1")),
            deadline: now,
        }),
        Effect::ReadDocument(root()),
        Effect::ListFolder(root()),
        Effect::ListGrantedFolder(root()),
        Effect::WriteArtifact(ArtifactWrite {
            key: root(),
            bytes: b"x".to_vec(),
            replace: true,
        }),
        Effect::WritePickedFile(PickedFileWrite {
            file: ArtifactWrite {
                key: root(),
                bytes: b"x".to_vec(),
                replace: true,
            },
            makes_folder: true,
        }),
        Effect::WritePickedFolder(PickedFolderWrite {
            folder: root(),
            files: Vec::new(),
        }),
        Effect::WriteFolderByPath(PickedFolderWrite {
            folder: root(),
            files: Vec::new(),
        }),
        Effect::WriteFileByPath(FileByPathWrite {
            file: ArtifactWrite {
                key: root(),
                bytes: b"x".to_vec(),
                replace: true,
            },
            replaces_link: false,
        }),
        Effect::WritePackage(Box::new(package_into(root()))),
        Effect::ClearOutputs(ClearOutputs {
            files: vec![OldFile {
                key: root(),
                id: None,
            }],
        }),
        Effect::MakeArtifactFolder(root()),
        Effect::ProbeArtifact(root()),
        Effect::AppendJournal(JournalAppend {
            project: root(),
            kind: KIND,
            line: "{}".into(),
            max_lines: 100,
            cutoff: AppendCutoff::default(),
        }),
        Effect::ReadJournal(granted()),
        Effect::BindRoot {
            root: root(),
            holder: BindHolder::Project(P),
        },
        Effect::ReleaseRoot(root()),
        Effect::RebindRoot {
            from: root(),
            to: root(),
            project: P,
        },
        Effect::Probe(1),
        Effect::ProbeWrite(1),
        Effect::MakeDocumentFolder(root()),
        Effect::TakeBack(Made::Folder(root())),
        Effect::ReadVersion(VersionRead {
            document: root(),
            revision: "r1".into(),
            deadline: now,
        }),
        Effect::RetargetEntry(RetargetEntry {
            moving: None,
            entry: None,
            parents: Vec::new(),
            deadline: now,
        }),
        Effect::RemoveEntry(RemoveEntry {
            entry: None,
            to_bin: vec![ToBin::WholeFolder(root())],
            folders: Vec::new(),
            deadline: now,
        }),
        Effect::RecordVersion(VersionRecord {
            document: root(),
            content: RecordedContent::WorkingFile,
            message: "Save".into(),
        }),
        Effect::ReadLastRecorded(root()),
        Effect::ViewHistory(HistoryRead {
            document: root(),
            query: HistoryQuery::Versions,
        }),
        Effect::ChangeRepository(RepositoryChange {
            folder: root(),
            change: Change::SetAuthor(None),
        }),
        Effect::SwitchBranch(BranchSwitch {
            repository: root(),
            target: BranchTarget::Local("side".into()),
            held: Vec::new(),
        }),
        Effect::ReadBranch(BranchRead {
            repository: root(),
            target: BranchTarget::Local("side".into()),
            query: BranchQuery::ChangedPaths,
        }),
        Effect::ReadPickedFile(root()),
        Effect::ListFolderByPath(root()),
        Effect::ReadPersonal(results_item()),
        Effect::WritePersonal(PersonalWrite {
            at: results_item(),
            bytes: b"x".to_vec(),
            expect: Expect::Absent,
        }),
        Effect::UseLibrary(LibraryRequest::Read {
            library: root(),
            questions: Vec::new(),
        }),
        Effect::AskDistributor(DistributorRequest::SignIn {
            source: DistributorSource::DigiKey,
            cancel: Arc::default(),
        }),
        Effect::ChangeCredential(CredentialChange::Forget(CredentialName::MouserKey)),
        Effect::RunConverter(ConverterRun {
            output: root(),
            program: "converter".into(),
            args: Vec::new(),
            folder: "/".into(),
            silence: Duration::from_secs(1),
            stdout_cap: 1 << 10,
            cancel: Arc::default(),
            lines: channel().0,
        }),
        Effect::KeepRecovery(RecoveryRequest::Remove(recovery_names(root()))),
    ];
    let mut seen: Vec<usize> = effects.iter().map(variant).collect();
    seen.sort_unstable();
    assert_eq!(
        seen,
        (0..=VARIANTS_LAST).collect::<Vec<_>>(),
        "one of each kind"
    );
    effects
}

/// An empty package into `folder` of the project at [`root`].
pub(super) fn package_into(folder: StoreKey) -> PackageWrite {
    PackageWrite {
        project: root(),
        folder,
        release: Vec::new(),
        files: Vec::new(),
        zip: None,
        clear: None,
        is_check_only: false,
    }
}

fn results_item() -> PersonalItem {
    PersonalItem {
        kind: PersonalKind::NOTEBOOK_RESULTS,
        item: root(),
    }
}

/// Names for the recovery copy of `document`.
pub(super) fn recovery_names(document: StoreKey) -> RecoveryNames {
    let name = "p.recovery".to_string();
    RecoveryNames::new(document, name.clone(), name, []).expect("plain names")
}

/// The highest index [`variant`] gives.
const VARIANTS_LAST: usize = 39;

/// Each kind of effect, numbered. No wildcard: a new `Effect` does not
/// compile until it is numbered here, and [`one_of_each`] then fails until
/// it lists one.
fn variant(effect: &Effect) -> usize {
    match effect {
        Effect::WriteDocument(_) => 0,
        Effect::ReadDocument(_) => 1,
        Effect::WriteArtifact(_) => 2,
        Effect::MakeArtifactFolder(_) => 3,
        Effect::ProbeArtifact(_) => 4,
        Effect::AppendJournal(_) => 5,
        Effect::ReadJournal(_) => 6,
        Effect::BindRoot { .. } => 7,
        Effect::ReleaseRoot(_) => 8,
        Effect::RebindRoot { .. } => 9,
        Effect::Probe(_) => 10,
        Effect::ProbeWrite(_) => 11,
        Effect::WritePickedFile(_) => 12,
        Effect::WritePickedFolder(_) => 13,
        Effect::MakeDocumentFolder(_) => 14,
        Effect::TakeBack(_) => 15,
        Effect::ReadVersion(_) => 16,
        Effect::WriteFolderByPath(_) => 17,
        Effect::RetargetEntry(_) => 18,
        Effect::RemoveEntry(_) => 19,
        Effect::ListFolder(_) => 20,
        Effect::RecordVersion(_) => 21,
        Effect::ReadLastRecorded(_) => 22,
        Effect::ViewHistory(_) => 23,
        Effect::ChangeRepository(_) => 24,
        Effect::SwitchBranch(_) => 25,
        Effect::ReadBranch(_) => 26,
        Effect::ReadPickedFile(_) => 27,
        Effect::ListFolderByPath(_) => 28,
        Effect::ReadPersonal(_) => 29,
        Effect::WritePersonal(_) => 30,
        Effect::UseLibrary(_) => 31,
        Effect::AskDistributor(_) => 32,
        Effect::ChangeCredential(_) => 33,
        Effect::RunConverter(_) => 34,
        Effect::WritePackage(_) => 35,
        Effect::ClearOutputs(_) => 36,
        Effect::WriteFileByPath(_) => 37,
        Effect::KeepRecovery(_) => 38,
        Effect::ListGrantedFolder(_) => 39,
    }
}

fn is_the_read(effect: &Effect) -> bool {
    matches!(effect, Effect::ReadJournal(_))
}

/// Test 1: under a read stamp every other kind of effect is refused at its
/// own project's key.
pub(crate) fn a_read_stamp_issues_no_other_effect(now: Instant) {
    assert_eq!(not_refused_by(&read_stamp(), now), Vec::<usize>::new());
}

/// The kinds, by [`variant`], of the effects other than the read that
/// `stamp` does not refuse with `effect-exceeds-capability`.
fn not_refused_by(stamp: &Admitted, now: Instant) -> Vec<usize> {
    one_of_each(now)
        .into_iter()
        .filter(|effect| !is_the_read(effect))
        .map(|effect| (variant(&effect), effect.issue(stamp).err()))
        .filter(|(_, refused)| *refused != exceeds())
        .map(|(index, _)| index)
        .collect()
}

/// Test 2: the same with a scope that may write the whole project, so the
/// refusals do not rest on the scope's unbound write key.
pub(crate) fn a_read_stamp_over_a_writing_scope_still_issues_no_other_effect(now: Instant) {
    let stamp = wide_read_stamp();
    assert_eq!(not_refused_by(&stamp, now), Vec::<usize>::new());
    assert!(Effect::ReadJournal(granted()).issue(&stamp).is_ok());
}

/// Test 4: no command, root-lifecycle or append stamp issues a journal read.
pub(crate) fn no_other_stamp_issues_a_journal_read(now: Instant) {
    let admission = bound();
    let scope = admission
        .admit_journal(&agent(), P)
        .expect("admitted")
        .scope()
        .clone();
    let mut stamps: Vec<Admitted> = [Capability::Read, Capability::Save, Capability::Export]
        .into_iter()
        .map(|capability| {
            Admitted::for_effect_tests(scope.clone(), capability, EffectTarget::Under(root()))
        })
        .collect();
    stamps.push(Admitted::root_lifecycle_for_tests(scope));
    stamps.push(admission.admit_journal(&agent(), P).expect("admitted"));

    for stamp in &stamps {
        let read = one_of_each(now)
            .into_iter()
            .find(is_the_read)
            .expect("listed");
        assert_eq!(read.issue(stamp).err(), exceeds(), "{:?}", stamp.purpose());
    }
}

/// Test 3: a read of another kind or another project is refused; the
/// granted read reaches the reader exactly once and no other port.
#[test]
fn a_read_stamp_reads_only_its_own_journal_and_reaches_only_the_reader() {
    let stamp = read_stamp();
    let other_kind = JournalRead {
        kind: JournalKind::Access,
        ..granted()
    };
    let other_project = JournalRead {
        project: other_root(),
        ..granted()
    };
    assert_eq!(
        Effect::ReadJournal(other_kind).issue(&stamp).err(),
        exceeds()
    );
    assert_eq!(
        Effect::ReadJournal(other_project).issue(&stamp).err(),
        Some(IssueRefused::OutsideTarget(other_root()))
    );

    let seen = Seen::default();
    let ports = InstalledPorts::install(recording_ports(&seen)).expect("every port given");
    let issued = Effect::ReadJournal(granted())
        .issue(&stamp)
        .expect("issued");
    let answer = Arc::new(Mutex::new(None));
    let kept = Arc::clone(&answer);
    perform(
        &ports,
        issued,
        Reply::new(move |done| *kept.lock().expect("lock") = Some(done)),
    );

    assert_eq!(*seen.0.lock().expect("lock"), ["journal reader"]);
    let done = answer.lock().expect("lock").take().expect("answered");
    assert!(matches!(done, Ok(EffectResult::JournalRead(Ok(None)))));
}

#[test]
fn a_read_stamp_reads_its_project_root_tied_to_its_bind() {
    let stamp = read_stamp();
    let journal = root()
        .join(JOURNAL_FOLDER)
        .and_then(|folder| folder.join(KIND.file_name()))
        .expect("a key");

    assert_eq!(stamp.scope().holder(), Some((&root(), EPOCH)));
    assert_eq!(*stamp.scope().origin(), OriginClass::Agent);
    assert_eq!(stamp.capability(), Capability::Read);
    let reads: Vec<_> = stamp.scope().confine().read().iter().collect();
    let writes: Vec<_> = stamp.scope().confine().write().iter().collect();
    assert_eq!(reads, [&root()]);
    assert_eq!(writes, [&journal], "the second layer: a key no bind holds");
}

/// A subject without a ceiling of project read gets the same refusal with
/// a bound project and with an unbound one, before the project is asked.
#[test]
fn a_non_member_is_refused_alike_bound_or_not() {
    let stranger = Subject::agent(ActorId::opaque("stranger").expect("an id"));
    let admission = bound();

    let at_bound = admission.admit_journal_read(&stranger, P, KIND).err();
    let at_unbound = admission
        .admit_journal_read(&stranger, ProjectId::test_id(2), KIND)
        .err();

    assert_eq!(
        at_bound,
        Some(NotAdmitted::Decided(Decision::deny(RuleId::NotAMember)))
    );
    assert_eq!(at_bound, at_unbound);
}

#[test]
fn no_stamp_without_project_read_for_the_service_or_while_unbound() {
    let member = ActorId::opaque("member").expect("an id");
    let ceiling = Ceiling {
        project_read: false,
        capabilities: Capability::ALL.into(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide: true,
    };
    let membership = Membership::new([(member.clone(), ceiling)]).expect("a membership");
    let (mut no_read, _) = Admission::desktop(membership);
    let recorded = no_read.roots.project_bound(P, root(), EPOCH, true);
    assert_eq!(recorded, Recorded::Bound);
    assert_eq!(
        no_read
            .admit_journal_read(&Subject::agent(member), P, KIND)
            .err(),
        Some(NotAdmitted::Decided(Decision::deny(RuleId::NoProjectRead)))
    );

    let (mut admission, service) = Admission::desktop(unrestricted().0);
    let recorded = admission.roots.project_bound(P, root(), EPOCH, true);
    assert_eq!(recorded, Recorded::Bound);
    assert_eq!(
        admission
            .admit_journal_read(&Subject::service(&service), P, KIND)
            .err(),
        Some(NotAdmitted::Decided(Decision::deny(RuleId::DefaultDeny)))
    );
    assert!(matches!(
        admission.admit_journal_read(&agent(), ProjectId::test_id(2), KIND),
        Err(NotAdmitted::Scope(ScopeRefusal::RootNotBound(_)))
    ));
}

/// An agent that was given a read still binds, rebinds and releases
/// nothing: the root lifecycle stays the person's, before and after.
#[test]
fn the_agent_gets_no_root_lifecycle_before_or_after_a_read() {
    let admission = bound();
    let person_only = Some(NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly)));
    let lifecycle = |admission: &Admission| {
        let bind = admission
            .issue_bind(&agent(), other_root(), BindHolder::Run)
            .err();
        let rebind = admission.issue_rebind(&agent(), P, other_root()).err();
        let release = admission.lifecycle_stamp(&agent(), [root()], EPOCH).err();
        [bind, rebind, release]
    };

    assert_eq!(
        lifecycle(&admission),
        [
            person_only.clone(),
            person_only.clone(),
            person_only.clone()
        ]
    );
    let _read = admission
        .admit_journal_read(&agent(), P, KIND)
        .expect("admitted");
    assert_eq!(
        lifecycle(&admission),
        [person_only.clone(), person_only.clone(), person_only]
    );
}

/// Which ports were called, by name.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<&'static str>>>);

impl Seen {
    fn saw(&self, port: &'static str) {
        self.0.lock().expect("lock").push(port);
    }
}

fn recording_ports(seen: &Seen) -> PortSet {
    PortSet::default()
        .with_document_store(Box::new(seen.clone()))
        .with_store_roots(Box::new(seen.clone()))
        .with_artifact_sink(Box::new(seen.clone()))
        .with_journal_sink(Box::new(seen.clone()))
        .with_journal_reader(Box::new(seen.clone()))
        .with_personal_store(Box::new(seen.clone()))
        .with_recovery_store(Box::new(LostRecovery({
            let seen = seen.clone();
            move || seen.saw("recovery store")
        })))
}

impl PersonalStore for Seen {
    fn read(&self, _: &EffectScope, _: PersonalItem, reply: Reply<PersonalReadOutcome>) {
        self.saw("personal read");
        drop(reply);
    }
    fn write(&self, _: &EffectScope, _: PersonalWrite, reply: Reply<WriteOutcome>) {
        self.saw("personal write");
        drop(reply);
    }
}

impl DocumentStore for Seen {
    fn capabilities(&self) -> StoreCapabilities {
        StoreCapabilities::default()
    }
    fn write(&self, _: &EffectScope, _: DocumentWrite, reply: Reply<WriteOutcome>) {
        self.saw("document write");
        drop(reply);
    }
    fn read(&self, _: &EffectScope, _: StoreKey, reply: Reply<ReadOutcome>) {
        self.saw("document read");
        drop(reply);
    }
}

impl StoreRoots for Seen {
    fn bind(&self, _: &EffectScope, _: StoreKey, reply: Reply<BindOutcome>) {
        self.saw("bind");
        drop(reply);
    }
    fn release(&self, _: &EffectScope, _: StoreKey, reply: Reply<bool>) {
        self.saw("release");
        drop(reply);
    }
    fn rebind(&self, _: &EffectScope, _: StoreKey, _: StoreKey, reply: Reply<BindOutcome>) {
        self.saw("rebind");
        drop(reply);
    }
}

impl ArtifactSink for Seen {
    fn write(&self, _: &EffectScope, _: ArtifactWrite, reply: Reply<ArtifactOutcome>) {
        self.saw("artifact write");
        drop(reply);
    }
    fn write_picked(&self, _: &EffectScope, _: PickedFileWrite, reply: Reply<ArtifactOutcome>) {
        self.saw("picked file write");
        drop(reply);
    }
    fn write_picked_folder(
        &self,
        _: &EffectScope,
        _: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        self.saw("picked folder write");
        drop(reply);
    }
    fn write_folder_by_path(
        &self,
        _: &EffectScope,
        _: PickedFolderWrite,
        reply: Reply<PickedFolderOutcome>,
    ) {
        self.saw("folder write by path");
        drop(reply);
    }
    fn make_folder(&self, _: &EffectScope, _: StoreKey, reply: Reply<ArtifactOutcome>) {
        self.saw("artifact folder");
        drop(reply);
    }
    fn probe(&self, _: &EffectScope, _: StoreKey, reply: Reply<ProbeOutcome>) {
        self.saw("artifact probe");
        drop(reply);
    }
}

impl JournalSink for Seen {
    fn append(&self, _: &EffectScope, _: JournalAppend, reply: Reply<JournalOutcome>) {
        self.saw("journal sink");
        drop(reply);
    }
}

impl JournalReader for Seen {
    fn read(&self, _: &EffectScope, _: JournalRead, reply: Reply<JournalReadOutcome>) {
        self.saw("journal reader");
        reply.send(Ok(None));
    }
}

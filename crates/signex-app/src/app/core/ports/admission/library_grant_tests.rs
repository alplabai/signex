//! The library slice's grants: who gets each, that each issues its own
//! port's effects at its own key and nothing else, and that a read grant
//! writes nothing. The check over every kind of effect takes the time from
//! `app/effect_clock_tests.rs`.

use std::time::Instant;

use signex_commands::admission::{
    ConfineRule, Decision, RuleId, ScopeTarget, Subject, unrestricted,
};
use signex_commands::capability::Capability;
use signex_io::{ActorId, BindEpoch, StoreKey};
use signex_library::ports::{
    DistributorRequest, LibraryChange, LibraryRequest, LockAsk, RowAt, RowsToRefresh,
};
use signex_library::{DistributorSource, RowId};

use super::bound_roots::Recorded;
use super::journal_read_grant_tests::one_of_each;
use super::stamp::NotAdmitted;
use super::{Action, Admission, Admitted, EffectTarget, Purpose};
use crate::app::core::ports::effect::{Effect, IssueRefused};
use crate::app::core::project_id::ProjectId;

/// The key [`one_of_each`] names in every effect.
fn library() -> StoreKey {
    StoreKey::root("/")
        .and_then(|root| root.join("p"))
        .expect("a key")
}

fn desktop() -> Admission {
    Admission::desktop(unrestricted().0).0
}

fn person() -> Subject {
    Subject::person(unrestricted().1)
}

fn agent() -> Subject {
    Subject::agent(unrestricted().1)
}

fn exceeds() -> Option<IssueRefused> {
    Some(IssueRefused::Rule(RuleId::EffectExceedsCapability))
}

fn write_to(library: StoreKey) -> Effect {
    Effect::UseLibrary(LibraryRequest::Write {
        library,
        change: LibraryChange::CommitPending,
        message: "test".into(),
    })
}

fn refresh_of(library: StoreKey) -> Effect {
    Effect::AskDistributor(DistributorRequest::Refresh {
        library,
        rows: RowsToRefresh::All,
        enabled: vec![DistributorSource::Mouser],
        cancel: std::sync::Arc::default(),
    })
}

/// The keychain, the browser and a converter process are the person's: an
/// agent gets none of them, a person at a command line does.
#[test]
fn only_a_person_reaches_an_account_or_starts_a_converter() {
    let person_only = Some(NotAdmitted::Decided(Decision::deny(RuleId::PersonOnly)));
    let mut headless = desktop();
    headless.narrow_confine(&ConfineRule::project_only());
    for admission in [desktop(), headless] {
        let all = |subject: &Subject| {
            [
                admission.admit_distributor(subject).err(),
                admission.admit_credentials(subject).err(),
                admission.admit_converter(subject, library()).err(),
            ]
        };
        assert_eq!(all(&person()), [None, None, None]);
        assert!(all(&agent()).iter().all(|refused| *refused == person_only));
    }
}

/// The scope says who asked, and reaches the library alone.
#[test]
fn a_library_stamp_records_who_asked_and_reaches_only_its_library() {
    for subject in [person(), agent()] {
        let read = desktop()
            .admit_library_read(&subject, library())
            .expect("admitted");
        let save = desktop()
            .admit_library_save(&subject, library())
            .expect("admitted");
        for stamp in [&read, &save] {
            assert_eq!(stamp.purpose(), Purpose::Library);
            assert_eq!(*stamp.scope().origin(), subject.origin());
            let confine = stamp.scope().confine();
            assert_eq!(confine.read().iter().collect::<Vec<_>>(), [&library()]);
        }
        assert!(!read.scope().confine().write().contains(&library()));
        assert!(save.scope().confine().write().contains(&library()));
    }
}

#[test]
fn a_read_stamp_writes_nothing_and_a_save_stamp_writes_one_library() {
    let read = desktop()
        .admit_library_read(&person(), library())
        .expect("admitted");
    let save = desktop()
        .admit_library_save(&person(), library())
        .expect("admitted");
    let other = library().join("other").expect("a key");

    for effect in [write_to, refresh_of] {
        assert_eq!(effect(library()).issue(&read).err(), exceeds());
        assert!(effect(library()).issue(&save).is_ok());
        assert_eq!(
            effect(other.clone()).issue(&save).err(),
            Some(IssueRefused::OutsideTarget(other.clone()))
        );
    }
}

/// A library inside an open project is saved under its command's own stamp,
/// for that library alone.
#[test]
fn a_save_commands_stamp_writes_its_own_library() {
    let scope = desktop()
        .admit_library_save(&person(), library())
        .expect("admitted")
        .scope()
        .clone();
    let stamp = |row| {
        let own = EffectTarget::Exact(library());
        Admitted::for_effect_tests(scope.clone(), row, own)
    };
    let other = library().join("other").expect("a key");

    assert!(write_to(library()).issue(&stamp(Capability::Save)).is_ok());
    assert!(
        refresh_of(library())
            .issue(&stamp(Capability::Save))
            .is_ok()
    );
    assert_eq!(
        write_to(library()).issue(&stamp(Capability::Read)).err(),
        exceeds()
    );
    assert_eq!(
        write_to(other.clone())
            .issue(&stamp(Capability::Save))
            .err(),
        Some(IssueRefused::OutsideTarget(other))
    );
}

/// The stamp `path_op_files` gives a rename in the open project at
/// [`library`]'s key, here for an agent, whose scope is that project alone.
fn rename_stamp() -> Admitted {
    let mut admission = desktop();
    let project = ProjectId::test_id(1);
    let bound = (admission.roots).project_bound(project, library(), BindEpoch::new(1), true);
    assert_eq!(bound, Recorded::Bound);
    let save = Action::Row {
        capability: Some(Capability::Save),
        session_wide: false,
    };
    let folder = EffectTarget::Under(library());
    let place = ScopeTarget::ProjectReference;
    admission
        .admit(&agent(), &save, None, Some(project), place, folder)
        .expect("admitted")
}

/// A renamed library is followed under the rename's own stamp, which holds
/// both names; a stamp for one library holds one of them.
#[test]
fn a_library_is_followed_under_the_stamp_of_its_rename() {
    let named = |name: &str| library().join(name).expect("a key");
    let follow = |to: StoreKey| {
        Effect::UseLibrary(LibraryRequest::Relocate {
            from: named("L.snxlib"),
            to,
        })
    };
    let rename = rename_stamp();
    let new = named("M.snxlib");
    let elsewhere = StoreKey::root("/")
        .and_then(|root| root.join("q"))
        .expect("a key");

    assert_eq!(follow(new.clone()).issue(&rename).err(), None);
    let reached = rename.scope().confine().write();
    assert!(reached.iter().any(|root| new.starts_with(root)));
    assert_eq!(
        follow(elsewhere.clone()).issue(&rename).err(),
        Some(IssueRefused::OutsideTarget(elsewhere))
    );
    let one_library = desktop()
        .admit_library_save(&person(), named("L.snxlib"))
        .expect("admitted");
    assert_eq!(
        follow(new.clone()).issue(&one_library).err(),
        Some(IssueRefused::OutsideTarget(new))
    );
}

/// A row's edit lock is admitted as the write it is taken for.
#[test]
fn a_row_lock_goes_under_a_save_stamp_and_the_list_of_locks_is_a_read() {
    let read = desktop()
        .admit_library_read(&person(), library())
        .expect("admitted");
    let save = desktop()
        .admit_library_save(&person(), library())
        .expect("admitted");
    let at = RowAt {
        table: "R".into(),
        row: RowId::from_uuid(uuid::Uuid::nil()),
    };
    let lock = |ask| {
        Effect::UseLibrary(LibraryRequest::Lock {
            library: library(),
            ask,
        })
    };

    for ask in [
        LockAsk::Take(at.clone()),
        LockAsk::Renew(at.clone()),
        LockAsk::ReleaseWithNextWrite(at.clone()),
        LockAsk::Release(at),
    ] {
        assert_eq!(lock(ask.clone()).issue(&read).err(), exceeds(), "{ask:?}");
        assert_eq!(lock(ask).issue(&save).err(), None);
    }
    assert_eq!(lock(LockAsk::List).issue(&read).err(), None);
}

/// Opening a row locks it, so whoever may read a library may ask; the stamp
/// says who, and reaches that library alone.
#[test]
fn a_row_lock_stamp_is_decided_as_a_read() {
    for subject in [person(), agent()] {
        let stamp = desktop()
            .admit_row_lock(&subject, library())
            .expect("admitted");

        assert_eq!(stamp.purpose(), Purpose::RowLock);
        assert_eq!(*stamp.scope().origin(), subject.origin());
        let confine = stamp.scope().confine();
        for reached in [confine.read(), confine.write()] {
            assert_eq!(reached.iter().collect::<Vec<_>>(), [&library()]);
        }
    }
    let nobody = Subject::person(ActorId::opaque("nobody").expect("an id"));
    let refused = desktop().admit_row_lock(&nobody, library()).err();
    assert!(refused.is_some());
    assert_eq!(
        refused,
        desktop().admit_library_read(&nobody, library()).err()
    );
}

/// An editor's lock and nothing else: no write of the library, not even the
/// lock a write takes for itself.
#[test]
fn a_row_lock_stamp_issues_an_editors_lock_and_no_write() {
    let stamp = desktop()
        .admit_row_lock(&person(), library())
        .expect("admitted");
    let at = RowAt {
        table: "R".into(),
        row: RowId::from_uuid(uuid::Uuid::nil()),
    };
    let lock_in =
        |library: StoreKey, ask| Effect::UseLibrary(LibraryRequest::Lock { library, ask });

    for ask in [
        LockAsk::Take(at.clone()),
        LockAsk::Renew(at.clone()),
        LockAsk::ReleaseWithNextWrite(at.clone()),
        LockAsk::Release(at.clone()),
    ] {
        assert_eq!(lock_in(library(), ask).issue(&stamp).err(), None);
    }
    for ask in [
        LockAsk::TakeForWrite(at.clone()),
        LockAsk::ReleaseAfterWrite(at.clone()),
        LockAsk::List,
    ] {
        assert_eq!(lock_in(library(), ask).issue(&stamp).err(), exceeds());
    }
    for refused in [write_to(library()), refresh_of(library())] {
        assert_eq!(refused.issue(&stamp).err(), exceeds());
    }
    let read = LibraryRequest::Read {
        library: library(),
        questions: Vec::new(),
    };
    assert_eq!(Effect::UseLibrary(read).issue(&stamp).err(), exceeds());
    let other = library().join("other").expect("a key");
    assert_eq!(
        lock_in(other.clone(), LockAsk::Take(at))
            .issue(&stamp)
            .err(),
        Some(IssueRefused::OutsideTarget(other))
    );
}

/// The one grant whose stamps issue `effect`, of the library slice's.
fn grant_of(effect: &Effect) -> Option<Purpose> {
    match effect {
        Effect::UseLibrary(_) => Some(Purpose::Library),
        Effect::AskDistributor(_) => Some(Purpose::Distributor),
        Effect::ChangeCredential(_) => Some(Purpose::Credentials),
        Effect::RunConverter(_) => Some(Purpose::Converter),
        _ => None,
    }
}

pub(crate) fn each_stamp_issues_its_own_effects_and_no_other(now: Instant) {
    let admission = desktop();
    let stamps = [
        admission.admit_library_save(&person(), library()),
        admission.admit_distributor(&person()),
        admission.admit_credentials(&person()),
        admission.admit_converter(&person(), library()),
    ];
    for stamp in stamps.map(|stamp| stamp.expect("admitted")) {
        for effect in one_of_each(now) {
            let refused = if grant_of(&effect) == Some(stamp.purpose()) {
                None
            } else {
                exceeds()
            };
            assert_eq!(effect.issue(&stamp).err(), refused, "{:?}", stamp.purpose());
        }
    }
    let row_lock = admission
        .admit_row_lock(&person(), library())
        .expect("admitted");
    for effect in one_of_each(now) {
        assert_eq!(effect.issue(&row_lock).err(), exceeds());
    }
}

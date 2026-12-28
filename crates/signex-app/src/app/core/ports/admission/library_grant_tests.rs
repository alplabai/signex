//! The library slice's grants: who gets each, that each issues its own
//! port's effects at its own key and nothing else, and that a read grant
//! writes nothing. The check over every kind of effect takes the time from
//! `app/effect_clock_tests.rs`.

use std::time::Instant;

use signex_commands::admission::{ConfineRule, Decision, RuleId, Subject, unrestricted};
use signex_commands::capability::Capability;
use signex_io::StoreKey;
use signex_library::DistributorSource;
use signex_library::ports::{DistributorRequest, LibraryChange, LibraryRequest, RowsToRefresh};

use super::journal_read_grant_tests::one_of_each;
use super::stamp::NotAdmitted;
use super::{Admission, Admitted, EffectTarget, Purpose};
use crate::app::core::ports::effect::{Effect, IssueRefused};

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
}

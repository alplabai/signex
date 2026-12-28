//! What every `PersonalStore` does, run by each adapter's tests over an empty
//! store that answers inside the call (ADR-0006, "Crates of the IO path": a
//! conformance suite behind a test-support feature). A broken rule panics.

use crate::{
    ActorId, BindEpoch, Confine, EffectScope, Expect, Failure, Locality, OriginClass, PersonalItem,
    PersonalKind, PersonalReadOutcome, PersonalStore, PersonalWrite, StoreKey, VersionToken,
    WriteOutcome, answer_inline,
};

/// Every rule of the port, over the empty `store`. `project` and `other` are
/// the root keys of two folders this machine can name.
pub fn personal_store_keeps_its_contract(
    store: &dyn PersonalStore,
    project: &StoreKey,
    other: &StoreKey,
) {
    assert_eq!(
        PersonalKind::NOTEBOOK_RESULTS.locality(),
        Locality::Machine,
        "a record of this computer's own runs is never synced"
    );
    let first = a_record_is_written_once_and_read_back(store, project);
    a_stale_version_never_replaces(store, project, &first);
    one_project_never_reaches_another(store, project, other);
    a_record_too_long_is_refused(store, project);
}

/// A person's scope that names `project` alone, with no root bound.
pub fn scope_of(project: &StoreKey) -> EffectScope {
    let confine = Confine::new([project.clone()], [project.clone()]).expect("a confine");
    let actor = ActorId::opaque("conformance").expect("an actor");
    EffectScope::new(OriginClass::Person, actor, confine, BindEpoch::NONE)
}

/// The notebook result record of `project`.
pub fn results_of(project: &StoreKey) -> PersonalItem {
    PersonalItem {
        kind: PersonalKind::NOTEBOOK_RESULTS,
        item: project.clone(),
    }
}

/// Read the record of `project` under `scope`.
pub fn read(
    store: &dyn PersonalStore,
    scope: &EffectScope,
    project: &StoreKey,
) -> PersonalReadOutcome {
    answer_inline(|reply| store.read(scope, results_of(project), reply)).expect("answered inline")
}

/// Write the record of `project` under `scope`.
pub fn write(
    store: &dyn PersonalStore,
    scope: &EffectScope,
    project: &StoreKey,
    bytes: &[u8],
    expect: Expect,
) -> WriteOutcome {
    let write = PersonalWrite {
        at: results_of(project),
        bytes: bytes.to_vec(),
        expect,
    };
    answer_inline(|reply| store.write(scope, write, reply)).expect("answered inline")
}

/// The version `written` landed at.
fn landed(written: WriteOutcome) -> VersionToken {
    match written {
        WriteOutcome::Written { version } => version,
        other => panic!("the write lands: {other:?}"),
    }
}

/// The record of `project` holds `bytes`, at `version`.
fn holds(store: &dyn PersonalStore, project: &StoreKey, bytes: &[u8], version: &VersionToken) {
    let kept = read(store, &scope_of(project), project)
        .expect("the record reads")
        .expect("the record is there");
    assert_eq!(kept.bytes, bytes, "whole and unchanged");
    assert_eq!(&kept.version, version, "the version its write answered");
}

fn a_record_is_written_once_and_read_back(
    store: &dyn PersonalStore,
    project: &StoreKey,
) -> VersionToken {
    let scope = scope_of(project);
    assert_eq!(read(store, &scope, project), Ok(None), "the store is empty");
    let gone = Expect::Version(VersionToken::new(*b"never written"));
    assert_eq!(
        write(store, &scope, project, b"first", gone),
        WriteOutcome::ExpectationFailed { observed: None },
        "a version expected where nothing is"
    );
    assert_eq!(read(store, &scope, project), Ok(None), "nothing landed");
    let version = landed(write(store, &scope, project, b"first", Expect::Absent));
    holds(store, project, b"first", &version);
    assert_eq!(
        write(store, &scope, project, b"second", Expect::Absent),
        WriteOutcome::ExpectationFailed {
            observed: Some(version.clone())
        },
        "a new record never replaces one"
    );
    holds(store, project, b"first", &version);
    version
}

fn a_stale_version_never_replaces(
    store: &dyn PersonalStore,
    project: &StoreKey,
    first: &VersionToken,
) {
    let scope = scope_of(project);
    let read_first = Expect::Version(first.clone());
    let second = landed(write(store, &scope, project, b"second", read_first.clone()));
    assert_ne!(&second, first, "other bytes are another version");
    for stale in [read_first, Expect::VersionOrAbsent(first.clone())] {
        assert_eq!(
            write(store, &scope, project, b"third", stale),
            WriteOutcome::ExpectationFailed {
                observed: Some(second.clone())
            },
            "a stale version is told what is there"
        );
        holds(store, project, b"second", &second);
    }
}

fn one_project_never_reaches_another(
    store: &dyn PersonalStore,
    project: &StoreKey,
    other: &StoreKey,
) {
    let kept = read(store, &scope_of(project), project);
    assert_eq!(read(store, &scope_of(other), other), Ok(None), "its own");
    let refused = Failure::RefusedReference;
    assert_eq!(
        read(store, &scope_of(other), project),
        Err(refused.clone()),
        "a read outside the scope"
    );
    let any = Expect::Absent;
    assert_eq!(
        write(store, &scope_of(project), other, b"x", any.clone()),
        WriteOutcome::Failed(refused.clone()),
        "a write outside the scope"
    );
    let confine = Confine::new([project.clone(), other.clone()], [other.clone()]);
    let reads_both = EffectScope::new(
        OriginClass::Person,
        ActorId::opaque("conformance").expect("an actor"),
        confine.expect("a confine"),
        BindEpoch::NONE,
    );
    assert_eq!(read(store, &reads_both, project), kept, "it may read");
    assert_eq!(
        write(store, &reads_both, project, b"x", any),
        WriteOutcome::Failed(refused),
        "a right to read is none to write"
    );
    assert_eq!(read(store, &scope_of(other), other), Ok(None), "not made");
    assert_eq!(read(store, &scope_of(project), project), kept, "untouched");
}

fn a_record_too_long_is_refused(store: &dyn PersonalStore, project: &StoreKey) {
    let scope = scope_of(project);
    let kept = read(store, &scope, project);
    let version = match &kept {
        Ok(Some(record)) => record.version.clone(),
        other => panic!("a record is there: {other:?}"),
    };
    let max = usize::try_from(PersonalKind::NOTEBOOK_RESULTS.max_bytes()).expect("a small cap");
    let long = vec![b'x'; max + 1];
    let refused = write(
        store,
        &scope,
        project,
        &long,
        Expect::Version(version.clone()),
    );
    assert!(
        matches!(refused, WriteOutcome::Failed(Failure::Io(_))),
        "{refused:?}"
    );
    assert_eq!(read(store, &scope, project), kept, "untouched");
    let full = &long[..max];
    let at_cap = landed(write(
        store,
        &scope,
        project,
        full,
        Expect::Version(version),
    ));
    holds(store, project, full, &at_cap);
}

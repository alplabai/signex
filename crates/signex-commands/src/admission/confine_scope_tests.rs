use std::collections::BTreeSet;

use signex_io::{ActorId, Confine, StoreKey};

use super::{
    ConfineRoots, ConfineRule, RootRole, ScopeRefusal, ScopeTarget, ServiceCheck, Subject,
};

fn key(path: &str) -> StoreKey {
    StoreKey::root(path).expect("a root key")
}

fn person() -> Subject {
    Subject::person(ActorId::opaque("p").expect("an id"))
}

fn agent() -> Subject {
    Subject::agent(ActorId::opaque("p").expect("an id"))
}

/// Two projects and a loose document bound, one allowed folder, a run
/// folder.
fn roots() -> ConfineRoots {
    ConfineRoots {
        store: [key("/proj"), key("/other"), key("/loose"), key("/allowed")].into(),
        project: Some(key("/proj")),
        allow: [key("/allowed")].into(),
        run_folder: Some(key("/run")),
    }
}

fn reads(confine: &Confine) -> BTreeSet<StoreKey> {
    confine.read().clone()
}

fn set(paths: &[&str]) -> BTreeSet<StoreKey> {
    paths.iter().copied().map(key).collect()
}

const TARGETS: [ScopeTarget; 3] = [
    ScopeTarget::ProjectReference,
    ScopeTarget::ProjectlessDocument,
    ScopeTarget::ExportTarget,
];

/// ADR-0008 D5: a desktop person's whole store is every root bound.
#[test]
fn a_desktop_person_reaches_every_bound_store_root() {
    for target in TARGETS {
        let confine = ConfineRule::desktop()
            .confine(&person(), target, &roots())
            .expect("a scope");
        assert_eq!(reads(&confine), roots().store, "{target:?}");
    }
}

/// An agent is never widened to the store, on the desktop either.
#[test]
fn an_agent_reaches_the_project_and_the_allowed_roots_only() {
    for rule in [ConfineRule::desktop(), ConfineRule::project_only()] {
        let confine = rule
            .confine(&agent(), ScopeTarget::ProjectReference, &roots())
            .expect("a scope");
        assert_eq!(reads(&confine), set(&["/proj", "/allowed"]));
    }
}

/// A headless person is confined like an agent.
#[test]
fn a_headless_person_is_not_widened() {
    let rule = ConfineRule::project_only();
    let refs = rule
        .confine(&person(), ScopeTarget::ProjectReference, &roots())
        .expect("a scope");
    assert_eq!(reads(&refs), set(&["/proj", "/allowed"]));
}

/// The run folder never widens a project reference; a document in no
/// project reaches the run folder; an export target all three.
#[test]
fn each_target_reaches_its_own_roots() {
    let rule = ConfineRule::project_only();
    let refs = rule
        .confine(&agent(), ScopeTarget::ProjectReference, &roots())
        .expect("a scope");
    assert!(!refs.read().contains(&key("/run")));
    let loose = rule
        .confine(&agent(), ScopeTarget::ProjectlessDocument, &roots())
        .expect("a scope");
    assert_eq!(reads(&loose), set(&["/run", "/allowed"]));
    let export = rule
        .confine(&agent(), ScopeTarget::ExportTarget, &roots())
        .expect("a scope");
    assert_eq!(reads(&export), set(&["/proj", "/run", "/allowed"]));
}

/// For every subject and target, writes are the reads (ADR-0008 D5), so
/// write lies within read.
#[test]
fn every_confine_writes_within_its_reads() {
    for rule in [ConfineRule::desktop(), ConfineRule::project_only()] {
        for subject in [person(), agent()] {
            for target in TARGETS {
                let confine = rule.confine(&subject, target, &roots()).expect("a scope");
                assert_eq!(confine.write(), confine.read(), "{target:?}");
            }
        }
    }
}

/// A root not bound yet is a refusal, never a bind at command time.
#[test]
fn an_unbound_root_is_refused() {
    let none = ConfineRoots::default();
    assert_eq!(
        ConfineRule::desktop().confine(&person(), ScopeTarget::ProjectReference, &none),
        Err(ScopeRefusal::RootNotBound(RootRole::Store))
    );
    let rule = ConfineRule::project_only();
    assert_eq!(
        rule.confine(&agent(), ScopeTarget::ProjectReference, &none),
        Err(ScopeRefusal::RootNotBound(RootRole::Project))
    );
    assert_eq!(
        rule.confine(&agent(), ScopeTarget::ProjectlessDocument, &none),
        Err(ScopeRefusal::RootNotBound(RootRole::RunFolder))
    );
    assert_eq!(
        rule.confine(&agent(), ScopeTarget::ExportTarget, &none),
        Err(ScopeRefusal::RootNotBound(RootRole::Project))
    );
}

#[test]
fn the_service_gets_no_scope_until_its_places_are_bound() {
    let check = ServiceCheck::default();
    let service = Subject::service(&check.handle());
    assert_eq!(
        ConfineRule::desktop().confine(&service, ScopeTarget::ExportTarget, &roots()),
        Err(ScopeRefusal::ServiceRowsNotBound)
    );
}

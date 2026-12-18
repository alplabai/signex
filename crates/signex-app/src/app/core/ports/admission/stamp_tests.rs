//! Stamping the scope of an admitted command (ADR-0006 N12; ADR-0008 D5,
//! D7) and the bindings it is stamped over.

use signex_commands::admission::{
    ConfineRule, RootRole, RuleId, ScopeRefusal, ScopeTarget, Subject, unrestricted,
};
use signex_commands::capability::Capability;
use signex_commands::permission::PermissionVerdict;
use signex_io::{ActorId, BindEpoch, BindOutcome, BindRefusal, OriginClass, StoreKey};

use super::bound_roots::Recorded;
use super::stamp::NotAdmitted;
use super::{Action, Admission, BindCompletion, BindHolder, BindRecorded, Purpose};
use crate::app::core::ports::effect::Effect;
use crate::app::core::project_id::ProjectId;

fn key(path: &str) -> StoreKey {
    StoreKey::root(path).expect("a root key")
}

fn row(capability: Capability) -> Action {
    Action::Row {
        capability: Some(capability),
        session_wide: false,
    }
}

/// The desktop's core with project 1 bound at `/proj` (epoch 3) and a loose
/// document's folder at `/loose` (epoch 5).
fn desktop_with_roots() -> (Admission, ActorId) {
    let (membership, person) = unrestricted();
    let mut admission = Admission::desktop(membership).0;
    let roots = &mut admission.roots;
    let bound = roots.project_bound(ProjectId::test_id(1), key("/proj"), BindEpoch::new(3), true);
    assert_eq!(bound, Recorded::Bound);
    roots.loose_bound(key("/loose"), BindEpoch::new(5));
    (admission, person)
}

/// A desktop person's command is stamped over every bound root, at the
/// newest epoch, with its row's capability, which then bounds its effects.
#[test]
fn an_allowed_command_is_stamped_over_the_bound_roots() {
    let (admission, person) = desktop_with_roots();
    let subject = Subject::person(person.clone());
    let admitted = admission
        .admit(
            &subject,
            &row(Capability::Edit),
            None,
            Some(ProjectId::test_id(1)),
            ScopeTarget::ProjectReference,
        )
        .expect("admitted");

    let scope = admitted.scope();
    assert_eq!(scope.origin(), &OriginClass::Person);
    assert_eq!(scope.actor(), &person);
    assert_eq!(scope.epoch(), BindEpoch::new(5));
    assert_eq!(
        scope.confine().read(),
        &[key("/loose"), key("/proj")].into()
    );
    assert_eq!(admitted.capability(), Capability::Edit);
    // A command's stamp never acts on a root's lifecycle.
    let release = Effect::ReleaseRoot(key("/proj")).issue(&admitted).err();
    assert_eq!(release, Some(RuleId::EffectExceedsCapability));
}

/// An agent on the desktop reaches its project alone, never the store.
#[test]
fn an_agents_command_is_stamped_over_its_project_alone() {
    let (admission, person) = desktop_with_roots();
    let admitted = admission
        .admit(
            &Subject::agent(person),
            &row(Capability::Read),
            None,
            Some(ProjectId::test_id(1)),
            ScopeTarget::ProjectReference,
        )
        .expect("admitted");
    assert_eq!(admitted.scope().confine().read(), &[key("/proj")].into());
    assert_eq!(admitted.scope().origin(), &OriginClass::Agent);
}

/// A denied command is not stamped: no scope exists for it.
#[test]
fn a_denied_command_gets_no_stamp() {
    let (admission, person) = desktop_with_roots();
    let refused = admission.admit(
        &Subject::person(person),
        &Action::NoRow,
        None,
        None,
        ScopeTarget::ProjectReference,
    );
    let Err(NotAdmitted::Decided(decision)) = refused else {
        panic!("a command with no row is decided against: {refused:?}");
    };
    assert_eq!(decision.verdict, PermissionVerdict::Refuse);
    assert_eq!(decision.rule, RuleId::NoCatalogRow);
}

/// A root not bound yet refuses the stamp; admission never binds one.
#[test]
fn a_command_before_its_root_is_bound_is_refused() {
    let (membership, person) = unrestricted();
    let admission = Admission::desktop(membership).0;
    let refused = admission.admit(
        &Subject::person(person.clone()),
        &row(Capability::Read),
        None,
        Some(ProjectId::test_id(1)),
        ScopeTarget::ProjectReference,
    );
    assert_eq!(
        refused,
        Err(NotAdmitted::Scope(ScopeRefusal::RootNotBound(
            RootRole::Store
        )))
    );

    let mut headless = Admission::desktop(unrestricted().0).0;
    headless.narrow_confine(&ConfineRule::project_only());
    let refused = headless.admit(
        &Subject::agent(person),
        &row(Capability::Read),
        None,
        Some(ProjectId::test_id(1)),
        ScopeTarget::ProjectReference,
    );
    assert_eq!(
        refused,
        Err(NotAdmitted::Scope(ScopeRefusal::RootNotBound(
            RootRole::Project
        )))
    );
}

/// Only a person's trusted open binds a root, and the bind reaches that
/// root alone.
#[test]
fn only_a_person_binds_a_root_and_only_that_root() {
    let (admission, person) = desktop_with_roots();
    let person = Subject::person(person);
    let grant = admission
        .lifecycle_stamp(&person, [key("/new")], BindEpoch::new(5))
        .expect("a person binds");
    assert_eq!(grant.scope().confine().read(), &[key("/new")].into());
    assert_eq!(grant.capability(), Capability::Read);
    assert_eq!(grant.purpose(), Purpose::RootLifecycle);
    let holder = BindHolder::Project(ProjectId::test_id(3));
    assert!(admission.issue_bind(&person, key("/new"), holder).is_ok());

    let agent = Subject::agent(person.actor().expect("an actor").clone());
    let refused = admission.issue_bind(&agent, key("/new"), holder).err();
    let Some(NotAdmitted::Decided(decision)) = refused else {
        panic!("an agent never binds: {refused:?}");
    };
    assert_eq!(decision.rule, RuleId::PersonOnly);

    let stranger = ActorId::opaque("stranger").expect("an id");
    assert!(
        admission
            .issue_bind(&Subject::person(stranger), key("/new"), holder)
            .is_err()
    );
}

/// `project`'s bind of `root`, bound at `epoch`.
fn bound(project: ProjectId, root: &str, epoch: u64) -> BindCompletion {
    BindCompletion::for_tests(
        BindHolder::Project(project),
        key(root),
        BindOutcome::Bound {
            epoch: BindEpoch::new(epoch),
        },
    )
}

/// A bind that completes after its project closed, after its folder moved,
/// or behind a newer bind of it, is stale: the binding stays as it is, and
/// the result is the release of that bind.
#[test]
fn a_stale_bind_completion_changes_no_binding_and_releases_its_bind() {
    let (mut admission, person) = desktop_with_roots();
    let person = Subject::person(person);
    let project = ProjectId::test_id(1);
    let proj = key("/proj");

    let gone = ProjectId::test_id(9);
    let behind =
        admission.record_project_bind(&person, project, &bound(project, "/proj", 2), Some(&proj));
    let closed = admission.record_project_bind(&person, gone, &bound(gone, "/gone", 9), None);
    let moved =
        admission.record_project_bind(&person, project, &bound(project, "/old", 8), Some(&proj));

    for recorded in [behind, closed, moved] {
        assert!(
            matches!(&recorded, BindRecorded::Stale(release) if release.is_ok()),
            "a stale bind is released"
        );
    }
    assert_eq!(admission.roots.project_root(project), Some(&proj));
    assert_eq!(
        admission.roots.epoch(),
        BindEpoch::new(5),
        "a stale epoch is not learned"
    );
}

/// A refused bind records nothing; a bound one is recorded at its epoch.
#[test]
fn a_bind_completion_is_recorded_at_its_epoch() {
    let (mut admission, person) = desktop_with_roots();
    let person = Subject::person(person);
    let project = ProjectId::test_id(2);
    let other = key("/other");
    let refused = BindCompletion::for_tests(
        BindHolder::Project(project),
        other.clone(),
        BindOutcome::Refused(BindRefusal::NoStableIdentity),
    );

    let not = admission.record_project_bind(&person, project, &refused, Some(&other));
    assert!(matches!(not, BindRecorded::NotBound));
    assert_eq!(admission.roots.project_root(project), None);

    let ok =
        admission.record_project_bind(&person, project, &bound(project, "/other", 7), Some(&other));
    assert!(matches!(ok, BindRecorded::Bound));
    assert_eq!(
        admission.roots.project_binding(project),
        Some((&other, BindEpoch::new(7)))
    );
    assert_eq!(admission.roots.epoch(), BindEpoch::new(7));
}

/// Closing a project takes its root out of every confine at once. A release
/// the closer may not stamp (an agent's) stays owed, so the bind is never
/// left held with nothing naming it, and no scope reaches the root
/// meanwhile; the person's next retry stamps it, and a second close finds
/// nothing.
#[test]
fn closing_a_project_releases_its_bind() {
    let (mut admission, person) = desktop_with_roots();
    let project = ProjectId::test_id(1);
    let agent = Subject::agent(person.clone());
    let proj = key("/proj");

    let (root, release) = admission
        .close_project_root(&agent, project)
        .expect("a binding was recorded");
    assert_eq!(root, proj);
    assert!(release.is_err(), "an agent stamps no release");
    assert_eq!(admission.roots.project_root(project), None);
    assert!(
        !admission.roots.confine_roots(None).store.contains(&proj),
        "a closed project's root leaves every confine at once"
    );
    assert!(admission.is_release_owed(&proj), "its release stays owed");

    let retried = admission.retry_owed_releases(&Subject::person(person));
    assert!(matches!(retried.as_slice(), [(root, Ok(_))] if *root == proj));
    assert!(!admission.is_release_owed(&proj));
    assert!(admission.retry_owed_releases(&agent).is_empty());
    let again = admission.close_project_root(&agent, project);
    assert!(again.is_none(), "closed once");
}

/// A completion is recorded only for the holder it was issued for: one
/// project's bind, or a run's, is never recorded as another project's.
#[test]
fn a_completion_for_another_holder_is_not_recorded() {
    let (mut admission, person) = desktop_with_roots();
    let person = Subject::person(person);
    let (mine, theirs) = (ProjectId::test_id(4), ProjectId::test_id(5));
    let folder = key("/shared");
    let run = BindCompletion::for_tests(
        BindHolder::Run,
        folder.clone(),
        BindOutcome::Bound {
            epoch: BindEpoch::new(6),
        },
    );

    let other =
        admission.record_project_bind(&person, mine, &bound(theirs, "/shared", 6), Some(&folder));
    let runs = admission.record_project_bind(&person, mine, &run, Some(&folder));

    assert!(matches!(other, BindRecorded::NotThisProjects));
    assert!(matches!(runs, BindRecorded::NotThisProjects));
    assert_eq!(admission.roots.project_root(mine), None);
    let projects = [bound(mine, "/shared", 6)];
    assert!(admission.record_run_binds(&run, &projects).is_err());
}

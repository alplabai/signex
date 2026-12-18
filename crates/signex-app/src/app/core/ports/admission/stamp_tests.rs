//! Stamping the scope of an admitted command (ADR-0006 N12; ADR-0008 D5,
//! D7) and the bindings it is stamped over.

use signex_commands::admission::{
    ConfineRule, RootRole, RuleId, ScopeRefusal, ScopeTarget, Subject, unrestricted,
};
use signex_commands::capability::Capability;
use signex_commands::permission::PermissionVerdict;
use signex_io::{ActorId, BindEpoch, OriginClass, StoreKey};

use super::stamp::NotAdmitted;
use super::{Action, Admission, Recorded};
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
    let roots = admission.roots_mut();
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
    // An `edit` row's stamp issues no disk write (ADR-0008 D7).
    let write = Effect::ReleaseRoot(key("/proj")).issue(&admitted);
    assert!(write.is_ok(), "a read-class effect is within every row");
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
    let admitted = admission
        .admit_bind(&Subject::person(person.clone()), key("/new"))
        .expect("a person binds");
    assert_eq!(admitted.scope().confine().read(), &[key("/new")].into());
    assert_eq!(admitted.capability(), Capability::Read);

    let refused = admission.admit_bind(&Subject::agent(person), key("/new"));
    let Err(NotAdmitted::Decided(decision)) = refused else {
        panic!("an agent never binds: {refused:?}");
    };
    assert_eq!(decision.rule, RuleId::PersonOnly);

    let stranger = ActorId::opaque("stranger").expect("an id");
    assert!(
        admission
            .admit_bind(&Subject::person(stranger), key("/new"))
            .is_err()
    );
}

/// A bind that completes after its project closed, or after a newer bind of
/// it landed, is stale: the binding stays as it is and the caller releases
/// the root.
#[test]
fn a_stale_bind_completion_changes_no_binding() {
    let (mut admission, _) = desktop_with_roots();
    let project = ProjectId::test_id(1);
    let roots = admission.roots_mut();
    assert_eq!(
        roots.project_bound(project, key("/old"), BindEpoch::new(2), true),
        Recorded::Stale
    );
    assert_eq!(
        roots.project_bound(
            ProjectId::test_id(9),
            key("/gone"),
            BindEpoch::new(9),
            false
        ),
        Recorded::Stale
    );
    assert_eq!(roots.project_root(project), Some(&key("/proj")));
    assert_eq!(
        roots.epoch(),
        BindEpoch::new(5),
        "a stale epoch is not learned"
    );

    assert_eq!(roots.project_closed(project), Some(key("/proj")));
    assert_eq!(roots.project_root(project), None);
}

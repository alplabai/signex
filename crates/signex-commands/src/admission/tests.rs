use std::collections::BTreeSet;

use signex_io::{ActorId, OriginClass};

use super::{
    Ceiling, Membership, MembershipError, RuleId, SESSION_WIDE, ServiceCheck, Subject,
    is_session_wide, unrestricted,
};
use crate::capability::{Capability, capability_of};
use crate::catalog::metadata_for_str;
use crate::permission::AgentPermissionMode;

/// ADR-0008 D13: each session-wide id is a catalog command that changes
/// something (a write or an edit), so the list names no read by mistake.
#[test]
fn every_session_wide_id_is_a_catalog_command_that_changes_something() {
    for id in SESSION_WIDE {
        let meta = metadata_for_str(id).unwrap_or_else(|| panic!("`{id}` left the catalog"));
        let capability = capability_of(meta);
        assert!(
            matches!(capability, Some(Capability::Edit | Capability::Save)),
            "{id}: {capability:?}"
        );
        assert!(is_session_wide(id));
    }
    assert!(!is_session_wide("rules_list"));
    assert!(!is_session_wide("save_document"));
}

fn member(name: &str) -> ActorId {
    ActorId::opaque(name).expect("an opaque id")
}

fn reading() -> Ceiling {
    Ceiling {
        project_read: true,
        capabilities: BTreeSet::from([Capability::Read]),
        most_trusting_mode: AgentPermissionMode::Plan,
        session_wide: false,
    }
}

/// ADR-0008 D6: project read, every capability group, `full-auto` as the
/// most trusting mode and the session-wide flag, with the membership
/// `{default id}`.
#[test]
fn unrestricted_is_the_default_id_with_the_full_ceiling() {
    let (membership, person) = unrestricted();
    assert!(person.is_default());
    assert_eq!(membership.members().collect::<Vec<_>>(), [&person]);
    let full = Ceiling {
        project_read: true,
        capabilities: Capability::ALL.into(),
        most_trusting_mode: AgentPermissionMode::FullAuto,
        session_wide: true,
    };
    assert_eq!(membership.ceiling_of(&person), Some(&full));
}

/// ADR-0008 D4: the default id enters only through `unrestricted()`.
#[test]
fn a_membership_refuses_the_default_id() {
    let named = Membership::new([(ActorId::default_local(), reading())]);
    assert_eq!(named, Err(MembershipError::NamesTheDefaultId));
}

/// ADR-0008 D19: more than one member is refused until the gate opens.
#[test]
fn a_membership_of_two_is_refused_until_the_gate_opens() {
    let two = Membership::new([(member("a"), reading()), (member("b"), reading())]);
    assert_eq!(two, Err(MembershipError::MultiMemberNotReady));
    let why = MembershipError::MultiMemberNotReady.to_string();
    assert!(why.contains("multi-member-not-ready"), "{why}");
}

#[test]
fn a_membership_of_none_or_one_opaque_member_is_accepted() {
    let none = Membership::new([]).unwrap();
    assert_eq!(none.ceiling_of(&member("a")), None);
    let one = Membership::new([(member("a"), reading())]).unwrap();
    assert_eq!(one.ceiling_of(&member("a")), Some(&reading()));
    assert_eq!(one.ceiling_of(&member("b")), None);
}

/// ADR-0008 D3: a subject's origin class and acting user.
#[test]
fn a_subject_names_its_origin_class_and_acting_user() {
    let person = Subject::person(member("a"));
    assert_eq!(person.origin(), OriginClass::Person);
    assert_eq!(person.actor(), Some(&member("a")));
    let agent = Subject::agent(member("a"));
    assert_eq!(agent.origin(), OriginClass::Agent);
    assert_eq!(agent.actor(), Some(&member("a")));
    assert_ne!(person, agent);
}

/// ADR-0008 D3: `Service` is bound to the handle the core's own check
/// issued; another check's handle is not this core's service.
#[test]
fn only_the_checks_own_handle_makes_its_service() {
    let check = ServiceCheck::default();
    let service = Subject::service(&check.handle());
    assert_eq!(service.origin(), OriginClass::Service);
    assert_eq!(service.actor(), None);
    assert!(check.accepts(&service));
    assert!(check.accepts(&Subject::service(&check.handle())));
    let other = ServiceCheck::default();
    assert!(!check.accepts(&Subject::service(&other.handle())));
    assert_ne!(service, Subject::service(&other.handle()));
    assert!(!check.accepts(&Subject::person(member("a"))));
    assert!(!check.accepts(&Subject::agent(member("a"))));
}

#[test]
fn every_rule_id_has_its_own_kebab_case_name() {
    let names: Vec<_> = RuleId::ALL.iter().map(|rule| rule.name()).collect();
    assert_eq!(names.iter().collect::<BTreeSet<_>>().len(), names.len());
    for name in &names {
        assert!(
            name.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
            "{name}"
        );
    }
    assert_eq!(RuleId::NoCeiling.to_string(), "no-ceiling");
    assert_eq!(
        RuleId::MultiMemberNotReady.to_string(),
        "multi-member-not-ready"
    );
}

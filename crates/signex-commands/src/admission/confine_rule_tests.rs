use signex_io::ActorId;

use super::{ConfineReach, ConfineRule, ServiceCheck, Subject};

fn person() -> Subject {
    Subject::person(ActorId::opaque("p").expect("an id"))
}

fn agent() -> Subject {
    Subject::agent(ActorId::opaque("p").expect("an id"))
}

#[test]
fn the_desktop_gives_a_person_the_whole_store_and_an_agent_the_project() {
    let rule = ConfineRule::desktop();
    assert_eq!(rule.reach(&person()), ConfineReach::WholeStore);
    assert_eq!(rule.reach(&agent()), ConfineReach::ProjectRoot);
    assert!(!rule.confines_every_subject_to_project());
}

#[test]
fn a_project_only_rule_gives_person_and_agent_the_project() {
    let rule = ConfineRule::project_only();
    assert_eq!(rule.reach(&person()), ConfineReach::ProjectRoot);
    assert_eq!(rule.reach(&agent()), ConfineReach::ProjectRoot);
    assert!(rule.confines_every_subject_to_project());
}

#[test]
fn the_service_gets_its_rows_and_never_a_person_or_agent_reach() {
    let check = ServiceCheck::default();
    let service = Subject::service(&check.handle());
    assert_eq!(
        ConfineRule::desktop().reach(&service),
        ConfineReach::ServiceRows
    );
    assert_eq!(
        ConfineRule::project_only().reach(&service),
        ConfineReach::ServiceRows
    );
}

#[test]
fn narrowing_never_widens() {
    let mut desktop = ConfineRule::desktop();
    desktop.narrow_to(&ConfineRule::project_only());
    assert_eq!(desktop, ConfineRule::project_only());

    let mut run = ConfineRule::project_only();
    run.narrow_to(&ConfineRule::desktop());
    assert_eq!(run.reach(&person()), ConfineReach::ProjectRoot);
    assert!(
        run.confines_every_subject_to_project(),
        "the person stays in"
    );
}

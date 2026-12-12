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
    let rule = ConfineRule::<&str>::desktop();
    assert_eq!(rule.reach(&person()), ConfineReach::WholeStore);
    assert_eq!(rule.reach(&agent()), ConfineReach::ProjectRoots(&[]));
    assert!(!rule.confines_every_subject_to_project());
}

#[test]
fn a_project_only_rule_gives_person_and_agent_the_project_and_its_allow_roots() {
    let rule = ConfineRule::project_only(["/r", "/r", "/s"]);
    assert_eq!(
        rule.reach(&person()),
        ConfineReach::ProjectRoots(&["/r", "/s"])
    );
    assert_eq!(
        rule.reach(&agent()),
        ConfineReach::ProjectRoots(&["/r", "/s"])
    );
    assert!(rule.confines_every_subject_to_project());
}

#[test]
fn the_service_gets_its_rows_and_never_a_person_or_agent_reach() {
    let check = ServiceCheck::default();
    let service = Subject::service(&check.handle());
    assert_eq!(
        ConfineRule::<&str>::desktop().reach(&service),
        ConfineReach::ServiceRows
    );
    assert_eq!(
        ConfineRule::project_only(["/r"]).reach(&service),
        ConfineReach::ServiceRows
    );
}

#[test]
fn narrowing_never_widens() {
    let mut desktop = ConfineRule::desktop();
    desktop.narrow_to(&ConfineRule::project_only(["/r"]));
    assert_eq!(desktop, ConfineRule::project_only([]), "no root is gained");

    let mut run = ConfineRule::project_only(["/r", "/s"]);
    run.narrow_to(&ConfineRule::desktop());
    assert_eq!(run.reach(&person()), ConfineReach::ProjectRoots(&[]));
    assert!(
        run.confines_every_subject_to_project(),
        "the person stays in"
    );

    let mut kept = ConfineRule::project_only(["/r", "/s"]);
    kept.narrow_to(&ConfineRule::project_only(["/s", "/t"]));
    assert_eq!(kept, ConfineRule::project_only(["/s"]));
}

#[test]
fn narrowing_keeps_a_run_folder_only_when_both_rules_name_it() {
    let narrowed = |mine: Option<&'static str>, other: Option<&'static str>| {
        let with = |folder: Option<&'static str>| {
            let rule = ConfineRule::project_only(["/r"]);
            match folder {
                Some(folder) => rule.with_run_folder(folder),
                None => rule,
            }
        };
        let mut rule = with(mine);
        rule.narrow_to(&with(other));
        rule.run_folder().copied()
    };
    assert_eq!(narrowed(Some("/a"), None), None, "narrowed by none");
    assert_eq!(narrowed(None, Some("/a")), None, "none gains nothing");
    assert_eq!(narrowed(Some("/a"), Some("/b")), None, "two folders: none");
    assert_eq!(
        narrowed(Some("/a"), Some("/a")),
        Some("/a"),
        "the same: kept"
    );
}

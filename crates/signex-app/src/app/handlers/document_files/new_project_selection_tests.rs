//! #4200: what New Project takes when it starts. The profile name chosen and
//! the queued profile writes are captured together on the UI thread; a pick
//! made afterwards is for the next project, and a queued write that fails
//! stays shown after the project is made.

use iced::Task;
use signex_erc::Severity;

use crate::app::state::rule_profile_ui::QueuedWrite;
use crate::app::{FileMsg, Message, Signex};
use crate::persist::run_task::outputs;
use crate::rule_profiles::RuleEdit;
use crate::test_scope::TestScope;

fn app_with_profiles(names: &[&str]) -> Signex {
    let (app, _) = Signex::new();
    let lib = crate::rule_profiles::profiles_dir().expect("the test's config root");
    std::fs::create_dir_all(&lib).unwrap();
    for name in names {
        crate::rule_profiles::save_named_profile(&lib, name, "1", Default::default(), false)
            .unwrap();
    }
    app
}

fn cell_edit(name: &str) -> QueuedWrite {
    QueuedWrite::ProfileEdit {
        name: name.into(),
        edit: RuleEdit::PinCell(1, 1, Severity::Off),
    }
}

/// Run the New Project worker and give back its report.
fn report(create: Task<Message>) -> Message {
    outputs(create)
        .into_iter()
        .find(|message| matches!(message, Message::File(FileMsg::NewProjectWritten { .. })))
        .expect("the New Project worker reported")
}

fn profile_named_in(report: &Message) -> String {
    let Message::File(FileMsg::NewProjectWritten { result, .. }) = report else {
        panic!("not a New Project report: {report:?}");
    };
    let project = result.as_ref().expect("the project was made");
    signex_types::project::parse_project(project)
        .unwrap()
        .rules
        .expect("the new project stores rules")
        .profile
        .expect("provenance")
        .name
}

// The seed is taken by value and moves into the worker, so this pins the
// capture; no one-line change of production code retargets it afterwards.
#[test]
fn a_pick_made_after_new_project_started_does_not_retarget_it() {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_profiles(&["Alpha", "Beta"]);
    app.set_default_rule_profile(Some("Alpha".into()));

    let first = app
        .start_new_project(tmp.path().join("First.snxprj"), Default::default())
        .expect("started");
    app.set_default_rule_profile(Some("Beta".into()));
    let second = app
        .start_new_project(tmp.path().join("Second.snxprj"), Default::default())
        .expect("started");
    app.set_default_rule_profile(None);

    assert_eq!(profile_named_in(&report(first)), "Alpha");
    assert_eq!(profile_named_in(&report(second)), "Beta");
    assert_eq!(
        app.default_rule_profile(),
        None,
        "the live choice is the last"
    );
}

#[test]
fn the_name_and_the_queued_writes_are_taken_together() {
    let _scope = TestScope::begin();
    let mut app = app_with_profiles(&["Alpha", "Beta"]);
    app.set_default_rule_profile(Some("Alpha".into()));
    let _worker = app.submit_profile_write("Alpha", cell_edit("Alpha"));

    let seed = super::open::capture_rule_seed(&app);
    app.set_default_rule_profile(Some("Beta".into()));
    let _later = app.submit_profile_write("Beta", cell_edit("Beta"));

    assert_eq!(seed.selected.as_deref(), Some("Alpha"));
    let queued: Vec<_> = seed.pending.iter().map(|write| write.key.clone()).collect();
    assert_eq!(queued.len(), 1, "only the write queued before: {queued:?}");
    assert!(queued[0].eq_ignore_ascii_case("alpha"), "{queued:?}");
}

#[test]
fn a_queued_write_that_fails_stays_shown_after_a_pick_made_meanwhile() {
    let _scope = TestScope::begin();
    let tmp = tempfile::tempdir().unwrap();
    let mut app = app_with_profiles(&["Alpha", "Beta"]);
    app.set_default_rule_profile(Some("Alpha".into()));
    // A profile no library holds: its write fails when New Project runs it.
    let missing = format!("Missing {}", uuid::Uuid::now_v7());
    let _worker = app.submit_profile_write(&missing, cell_edit(&missing));

    let create = app
        .start_new_project(tmp.path().join("Failing.snxprj"), Default::default())
        .expect("started");
    // The pick the way Preferences makes it: through `update`.
    let _persist = app.update(Message::Preferences(crate::app::PreferencesMsg::Inner(
        crate::preferences::PrefMsg::Profiles(crate::preferences::ProfilesMsg::DefaultChosen(
            Some("Beta".into()),
        )),
    )));
    let written = report(create);
    assert_eq!(profile_named_in(&written), "Alpha", "the project is made");

    let _ = app.update(written);
    let manager = &app.ui_state.profile_manager;
    assert!(
        manager.failed_write.is_some(),
        "the profile is marked not saved"
    );
    let (is_error, why) = manager.status.clone().expect("the reason is shown");
    assert!(is_error && why.contains(&missing), "{why}");
    assert_eq!(app.default_rule_profile(), Some("Beta"));
}

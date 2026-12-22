//! #4200 pins: what the rule profile new projects start from becomes when
//! that profile is renamed or deleted in Preferences, and the line the screen
//! then shows. The choice is read through `ui_state` here; the PR that moves
//! it changes that read and nothing else.

use std::sync::Arc;

use crate::preferences::{ProfileAction, ProfilesMsg};

fn app_choosing(name: &str) -> crate::app::Signex {
    let (mut app, _) = crate::app::Signex::new();
    app.ui_state.default_rule_profile = Some(name.into());
    app
}

fn finished(app: &mut crate::app::Signex, action: ProfileAction) {
    let _ = app.handle_profiles_message(ProfilesMsg::ActionFinished(Arc::new(Ok(action))));
}

fn status(app: &crate::app::Signex) -> (bool, String) {
    app.ui_state.profile_manager.status.clone().expect("status")
}

#[test]
fn renaming_the_chosen_profile_moves_the_choice_and_says_projects_keep_their_rules() {
    let mut app = app_choosing("Company");
    finished(
        &mut app,
        ProfileAction::Renamed {
            old: "Company".into(),
            new: "Acme".into(),
        },
    );
    assert_eq!(app.ui_state.default_rule_profile.as_deref(), Some("Acme"));
    let (is_error, text) = status(&app);
    assert!(!is_error);
    assert_eq!(
        text,
        "Renamed \"Company\" to \"Acme\". Projects that recorded \"Company\" keep their rules \
         but can no longer find it for Update from profile."
    );
}

#[test]
fn deleting_the_chosen_profile_returns_to_automatic_and_says_so() {
    let mut app = app_choosing("Company");
    finished(&mut app, ProfileAction::Deleted("Company".into()));
    assert_eq!(app.ui_state.default_rule_profile, None);
    let (is_error, text) = status(&app);
    assert!(!is_error);
    assert_eq!(
        text,
        "Deleted profile \"Company\". Projects that recorded it keep their rules but can no \
         longer find it for Update from profile. New projects now use the automatic default."
    );
}

#[test]
fn deleting_another_profile_keeps_the_choice_and_does_not_mention_it() {
    let mut app = app_choosing("Company");
    finished(&mut app, ProfileAction::Deleted("Zed".into()));
    assert_eq!(
        app.ui_state.default_rule_profile.as_deref(),
        Some("Company")
    );
    let (_, text) = status(&app);
    assert!(!text.contains("automatic default"), "{text}");
}

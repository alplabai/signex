//! The Preferences Save operation on the core settings (#4201): it takes the
//! four values of its form and nothing else of `CoreSettings`, and it never
//! builds from defaults a dimension could not have.

use signex_types::paste_designators::PasteDesignators;
use signex_types::pcb_dimension_style::DimensionDefaults;
use signex_types::project::AnnotateUndo;

use super::editing_settings::{EditingSettings, UnsoundDimensionDefaults};
use crate::app::Signex;

fn other_defaults() -> DimensionDefaults {
    DimensionDefaults {
        line_width: 0.37,
        ..DimensionDefaults::default()
    }
}

fn changed_values() -> EditingSettings {
    EditingSettings::new(
        AnnotateUndo::PerSheet,
        false,
        other_defaults(),
        PasteDesignators::NextFree,
    )
    .expect("sound defaults")
}

#[test]
fn a_commit_sets_the_four_values_of_the_form() {
    let (mut app, _boot) = Signex::new();
    app.document_state.commit_editing_settings(changed_values());
    let settings = &app.document_state.settings;
    assert_eq!(settings.annotate_undo, AnnotateUndo::PerSheet);
    assert!(!settings.cross_out_not_fitted);
    assert_eq!(settings.pcb_dimension_defaults, other_defaults());
    assert_eq!(settings.paste_designators, PasteDesignators::NextFree);
}

#[test]
fn a_commit_keeps_the_depth_and_the_rule_profile_set_since_the_form_opened() {
    let (mut app, _boot) = Signex::new();
    // The form opened, then the person (or an agent) changed these two.
    assert!(app.set_undo_depth(7));
    app.set_default_rule_profile(Some("Company".into()));
    app.document_state.commit_editing_settings(changed_values());
    let settings = &app.document_state.settings;
    assert_eq!(settings.undo_depth, 7, "the undo depth is not the form's");
    assert_eq!(
        settings.default_rule_profile.as_deref(),
        Some("Company"),
        "the profile choice is not the form's"
    );
    assert_eq!(settings.annotate_undo, AnnotateUndo::PerSheet);
}

/// The chosen profile is renamed while Preferences is open (the rename acts
/// at once), then the form is saved: the default follows the rename and the
/// four values of the form commit.
#[test]
fn a_save_after_a_rename_of_the_chosen_profile_keeps_the_new_name_and_commits_the_form() {
    use crate::app::{Message, PreferencesMsg};
    use crate::preferences::{PrefMsg, ProfileAction, ProfilesMsg};

    let (mut app, _boot) = Signex::new();
    app.set_default_rule_profile(Some("Company".into()));
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(
        PrefMsg::DraftAnnotateUndo(AnnotateUndo::PerSheet),
    )));
    let renamed = ProfileAction::Renamed {
        old: "Company".into(),
        new: "Acme".into(),
    };
    let _ = app.handle_profiles_message(ProfilesMsg::ActionFinished(std::sync::Arc::new(Ok(
        renamed,
    ))));
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(PrefMsg::Save)));

    assert_eq!(
        app.default_rule_profile(),
        Some("Acme"),
        "follows the rename"
    );
    assert_eq!(
        app.document_state.settings.annotate_undo,
        AnnotateUndo::PerSheet,
        "the form committed"
    );
}

#[test]
fn defaults_a_dimension_could_not_have_are_refused_before_the_core_sees_them() {
    for bad in [
        DimensionDefaults {
            line_width: f64::NAN,
            ..DimensionDefaults::default()
        },
        DimensionDefaults {
            line_width: 0.0,
            ..DimensionDefaults::default()
        },
        DimensionDefaults {
            text_height: -1.0,
            ..DimensionDefaults::default()
        },
        DimensionDefaults {
            precision: u8::MAX,
            ..DimensionDefaults::default()
        },
    ] {
        assert_eq!(
            EditingSettings::new(
                AnnotateUndo::Project,
                true,
                bad.clone(),
                PasteDesignators::default(),
            ),
            Err(UnsoundDimensionDefaults),
            "{bad:?}"
        );
    }
}

#[test]
fn the_defaults_of_the_core_settings_are_sound_and_cross_out_is_on() {
    let settings = crate::app::core::settings::CoreSettings::default();
    assert!(settings.pcb_dimension_defaults.is_sound());
    assert!(settings.cross_out_not_fitted);
    assert_eq!(settings.annotate_undo, AnnotateUndo::Project);
    assert_eq!(settings.paste_designators, PasteDesignators::KeepIfFree);
}

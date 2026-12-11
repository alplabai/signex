//! #3689: the app, and `signex-cli` which runs it, says the rule-source
//! notes from the same catalog lines as `signex-batch` and the hermetic DRC,
//! in en-US (the check report's language).

use signex_erc::rule_source;
use signex_i18n::{I18n, RenderTranslatable};

use crate::app::core::checks::machine_rules::MachineRulesOrigin;

fn app_with(origin: MachineRulesOrigin) -> crate::app::Signex {
    let (mut app, _) = crate::app::Signex::new();
    app.document_state.set_machine_rules_origin(origin);
    app
}

#[test]
fn a_hermetic_run_says_what_the_batch_drc_says() {
    let app = app_with(MachineRulesOrigin::Hermetic);
    let drc = signex_drc_dsl::hermetic::hermetic_rule_set(None, true, &*I18n::en_us());
    assert_eq!(
        app.rule_source_note(false).as_deref(),
        drc.rule_set["rule_source_note"].as_str()
    );
    assert_eq!(vec![app.unreadable_rules_note()], drc.warnings);
}

#[test]
fn every_origin_says_its_catalog_line_in_en_us() {
    let named = MachineRulesOrigin::Named {
        name: "Strict".into(),
        is_user_default: false,
    };
    let built_in = rule_source::unreadable_rules_built_in;
    let cases = [
        (
            MachineRulesOrigin::NotRead,
            Some(rule_source::profile_not_read_yet()),
            built_in(),
        ),
        (
            MachineRulesOrigin::NoProfile,
            Some(rule_source::no_user_default()),
            built_in(),
        ),
        (
            MachineRulesOrigin::NoConfigFolder,
            Some(rule_source::no_config_folder()),
            built_in(),
        ),
        (
            MachineRulesOrigin::Unreadable("bad json".into()),
            Some(rule_source::profile_unreadable("bad json")),
            built_in(),
        ),
        (
            MachineRulesOrigin::UserDefault,
            None,
            rule_source::unreadable_rules_user_default(),
        ),
        (
            named.clone(),
            None,
            rule_source::unreadable_rules_named("Strict"),
        ),
    ];
    for (origin, note, unreadable) in cases {
        let app = app_with(origin.clone());
        let note = note.map(|n| n.render_en_us());
        assert_eq!(app.rule_source_note(false), note, "{origin:?}");
        assert_eq!(
            app.unreadable_rules_note(),
            unreadable.render_en_us(),
            "{origin:?}"
        );
    }
    let app = app_with(named);
    assert_eq!(
        app.rule_source_note(true),
        Some(rule_source::profile_not_used("Strict").render_en_us())
    );
}

/// #3640: unsaved edits of the machine's rules say their own catalog lines.
#[test]
fn edited_unsaved_rules_say_their_catalog_lines_in_en_us() {
    let app = app_with(MachineRulesOrigin::EditedUnsaved);
    assert_eq!(
        app.rule_source_note(false),
        Some(rule_source::edited_unsaved().render_en_us())
    );
    assert_eq!(
        app.unreadable_rules_note(),
        rule_source::unreadable_rules_edited_unsaved().render_en_us()
    );
    assert_eq!(app.rule_source_note(true), None);
}

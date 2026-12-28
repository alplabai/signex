//! #4201 pins: the Preferences Apply (Save) and Cancel (Discard & Close) of
//! the values the slice-4c issue classifies: the Annotate undo scope, "Keep
//! wires connected when moving", "Cross out not-fitted parts", and the two
//! placement defaults that reach saved text (Increment step, Designators on
//! paste). Each is checked with both of its values.
//!
//! The drafts stay with the Preferences dialog whatever the saved value's
//! home becomes: Cancel must never reach the saved value, Apply must commit
//! the draft. The assertions are the prep pins'; the annotate scope, the
//! cross-out, the PCB defaults and the paste designators default moved to
//! `CoreSettings` (#4201), so only their `get` and `set` closures and reads
//! changed, to the new home of the saved value.

use signex_app::annotate_undo::AnnotateUndo;
use signex_app::app::{Message, PreferencesMsg, Signex};
use signex_app::paste_prefs::PasteDesignators;
use signex_app::preferences::PrefMsg;

fn pref(msg: PrefMsg) -> Message {
    Message::Preferences(PreferencesMsg::Inner(msg))
}

/// An app whose saved value is `saved` (set through `set`), with Preferences
/// open and the draft changed to `other`.
fn open_with_draft<T: Copy>(
    set: &impl Fn(&mut Signex, T),
    draft: &impl Fn(T) -> PrefMsg,
    saved: T,
    other: T,
) -> Signex {
    let (mut app, _task) = Signex::new();
    set(&mut app, saved);
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(pref(draft(other)));
    app
}

/// For every ordered pair of different values: Cancel keeps the saved one and
/// restores the draft, Save commits the other.
fn apply_and_cancel<T: Copy + PartialEq + std::fmt::Debug>(
    values: &[T],
    get: impl Fn(&Signex) -> T,
    set: impl Fn(&mut Signex, T),
    draft: impl Fn(T) -> PrefMsg,
    draft_of: impl Fn(&Signex) -> T,
) {
    for &saved in values {
        for &other in values.iter().filter(|&&other| other != saved) {
            let mut app = open_with_draft(&set, &draft, saved, other);
            assert_eq!(draft_of(&app), other, "{saved:?} -> {other:?}: the draft");
            assert_eq!(get(&app), saved, "{saved:?} -> {other:?}: not before Save");
            let _ = app.update(pref(PrefMsg::DiscardAndClose));
            assert_eq!(get(&app), saved, "{saved:?} -> {other:?}: Cancel");
            assert_eq!(
                draft_of(&app),
                saved,
                "{saved:?} -> {other:?}: Cancel draft"
            );

            let mut app = open_with_draft(&set, &draft, saved, other);
            let _ = app.update(pref(PrefMsg::Save));
            assert_eq!(get(&app), other, "{saved:?} -> {other:?}: Save");
            assert_eq!(draft_of(&app), other, "{saved:?} -> {other:?}: Save draft");
        }
    }
}

#[test]
fn annotate_undo_save_commits_each_scope_and_cancel_keeps_the_saved_one() {
    apply_and_cancel(
        AnnotateUndo::ALL,
        |app| app.document_state.settings.annotate_undo,
        |app, value| app.document_state.settings.annotate_undo = value,
        PrefMsg::DraftAnnotateUndo,
        |app| app.ui_state.preferences_draft_annotate_undo,
    );
}

#[test]
fn move_keeps_wires_save_commits_each_value_and_cancel_keeps_the_saved_one() {
    apply_and_cancel(
        &[true, false],
        |app| app.ui_state.move_keeps_wires,
        |app, value| app.ui_state.move_keeps_wires = value,
        PrefMsg::DraftMoveKeepsWires,
        |app| app.ui_state.preferences_draft_move_keeps_wires,
    );
}

/// Save with both values is `app::runtime::not_fitted_tests`; Cancel was not
/// pinned.
#[test]
fn cross_out_not_fitted_save_commits_each_value_and_cancel_keeps_the_saved_one() {
    apply_and_cancel(
        &[true, false],
        |app| app.document_state.settings.cross_out_not_fitted,
        |app, value| app.document_state.settings.cross_out_not_fitted = value,
        PrefMsg::DraftCrossOutNotFitted,
        |app| app.ui_state.preferences_draft_cross_out_not_fitted,
    );
}

#[test]
fn increment_step_save_commits_each_value_and_cancel_keeps_the_saved_one() {
    apply_and_cancel(
        &[1, 5],
        |app| app.ui_state.increment_step,
        |app, value| app.ui_state.increment_step = value,
        PrefMsg::DraftIncrementStep,
        |app| app.ui_state.preferences_draft_increment_step,
    );
}

#[test]
fn paste_designators_save_commits_each_mode_and_cancel_keeps_the_saved_one() {
    apply_and_cancel(
        PasteDesignators::ALL,
        |app| app.document_state.settings.paste_designators,
        |app, value| app.document_state.settings.paste_designators = value,
        PrefMsg::DraftPasteDesignators,
        |app| app.ui_state.preferences_draft_paste_designators,
    );
}

/// The PCB Defaults draft is a struct of its own (values, typed texts,
/// refusals). Today Cancel reseeds it from the saved defaults and leaves the
/// saved value alone; Save commits the draft.
#[test]
fn pcb_dimension_defaults_save_commits_the_draft_and_cancel_reseeds_it_from_the_saved_value() {
    use signex_app::preferences::PcbDefaultsMsg;

    let (mut app, _task) = Signex::new();
    let saved = app.document_state.settings.pcb_dimension_defaults.clone();
    let other = if saved.precision == 4 { 3 } else { 4 };

    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(pref(PrefMsg::PcbDefaults(PcbDefaultsMsg::PrecisionPicked(
        other,
    ))));
    assert_eq!(
        app.ui_state.preferences_pcb_defaults.defaults.precision,
        other
    );
    assert!(
        app.ui_state.preferences_dirty,
        "a picked precision is unsaved"
    );
    assert_eq!(
        app.document_state.settings.pcb_dimension_defaults, saved,
        "not before Save"
    );

    let _ = app.update(pref(PrefMsg::DiscardAndClose));
    assert_eq!(
        app.document_state.settings.pcb_dimension_defaults, saved,
        "Cancel"
    );
    assert_eq!(app.ui_state.preferences_pcb_defaults.defaults, saved);
    assert!(app.ui_state.preferences_pcb_defaults.texts.is_empty());
    assert!(app.ui_state.preferences_pcb_defaults.refused.is_empty());
    assert!(!app.ui_state.preferences_dirty);

    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(pref(PrefMsg::PcbDefaults(PcbDefaultsMsg::PrecisionPicked(
        other,
    ))));
    let _ = app.update(pref(PrefMsg::Save));
    assert_eq!(
        app.document_state.settings.pcb_dimension_defaults.precision, other,
        "Save"
    );
}

/// One Save commits the five together, and one Cancel leaves the five.
#[test]
fn one_save_commits_every_candidate_and_one_cancel_leaves_every_candidate() {
    let (mut app, _task) = Signex::new();
    app.document_state.settings.annotate_undo = AnnotateUndo::Project;
    app.ui_state.move_keeps_wires = true;
    app.document_state.settings.cross_out_not_fitted = true;
    app.ui_state.increment_step = 1;
    app.document_state.settings.paste_designators = PasteDesignators::KeepIfFree;
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(pref(PrefMsg::DraftAnnotateUndo(AnnotateUndo::PerSheet)));
    let _ = app.update(pref(PrefMsg::DraftMoveKeepsWires(false)));
    let _ = app.update(pref(PrefMsg::DraftCrossOutNotFitted(false)));
    let _ = app.update(pref(PrefMsg::DraftIncrementStep(5)));
    let _ = app.update(pref(PrefMsg::DraftPasteDesignators(
        PasteDesignators::Reset,
    )));

    let _ = app.update(pref(PrefMsg::DiscardAndClose));
    let core = &app.document_state.settings;
    assert_eq!(core.annotate_undo, AnnotateUndo::Project);
    assert!(app.ui_state.move_keeps_wires);
    assert!(core.cross_out_not_fitted);
    assert_eq!(app.ui_state.increment_step, 1);
    assert_eq!(core.paste_designators, PasteDesignators::KeepIfFree);

    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(pref(PrefMsg::DraftAnnotateUndo(AnnotateUndo::PerSheet)));
    let _ = app.update(pref(PrefMsg::DraftMoveKeepsWires(false)));
    let _ = app.update(pref(PrefMsg::DraftCrossOutNotFitted(false)));
    let _ = app.update(pref(PrefMsg::DraftIncrementStep(5)));
    let _ = app.update(pref(PrefMsg::DraftPasteDesignators(
        PasteDesignators::Reset,
    )));
    let _ = app.update(pref(PrefMsg::Save));
    let core = &app.document_state.settings;
    assert_eq!(core.annotate_undo, AnnotateUndo::PerSheet);
    assert!(!app.ui_state.move_keeps_wires);
    assert!(!core.cross_out_not_fitted);
    assert_eq!(app.ui_state.increment_step, 5);
    assert_eq!(core.paste_designators, PasteDesignators::Reset);
}

/// A Save hands the core the values of its own form: the undo depth and the
/// chosen rule profile, changed while Preferences was open, are not
/// overwritten by the older values the form opened with (#4201).
#[test]
fn a_save_keeps_the_undo_depth_and_the_rule_profile_changed_while_preferences_was_open() {
    let (mut app, _task) = Signex::new();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(pref(PrefMsg::DraftAnnotateUndo(AnnotateUndo::PerSheet)));
    let _ = app.update(pref(PrefMsg::DraftCrossOutNotFitted(false)));

    assert!(app.set_undo_depth(7));
    app.set_default_rule_profile(Some("Company".into()));
    let _ = app.update(pref(PrefMsg::Save));

    let core = &app.document_state.settings;
    assert_eq!(core.annotate_undo, AnnotateUndo::PerSheet, "the form's");
    assert!(!core.cross_out_not_fitted, "the form's");
    assert_eq!(core.undo_depth, 7, "not the form's");
    assert_eq!(
        core.default_rule_profile.as_deref(),
        Some("Company"),
        "not the form's"
    );
}

/// Dimension defaults a dimension could not have stop the whole Save before
/// the core takes any value of the form: nothing of the form is committed and
/// the dialog stays unsaved.
#[test]
fn a_save_with_defaults_the_core_would_refuse_commits_nothing() {
    let (mut app, _task) = Signex::new();
    let before = app.document_state.settings.clone();
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(pref(PrefMsg::DraftAnnotateUndo(AnnotateUndo::PerSheet)));
    let _ = app.update(pref(PrefMsg::DraftCrossOutNotFitted(false)));
    app.ui_state.preferences_pcb_defaults.defaults.line_width = f64::NAN;

    let _ = app.update(pref(PrefMsg::Save));

    assert_eq!(
        app.document_state.settings, before,
        "no value of the form reached the core"
    );
    assert!(app.ui_state.preferences_dirty, "the dialog stays unsaved");
    assert!(
        app.ui_state.preferences_open,
        "the dialog stays open on the refusal"
    );
}

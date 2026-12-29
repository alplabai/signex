//! #2627: Restore defaults sets the open page's draft to the defaults and
//! marks the page changed. Other pages keep their drafts, nothing is saved
//! until Apply or OK, and Cancel keeps the saved values.

use signex_i18n::LanguagePref;
use signex_types::pcb_dimension_style::DimensionDefaults;
use signex_types::theme::ThemeId;

use crate::annotate_undo::AnnotateUndo;
use crate::app::core::settings::CoreSettings;
use crate::app::state::UiState;
use crate::app::{Message, PreferencesMsg, Signex};
use crate::fonts as f;
use crate::preferences::{PrefMsg, PrefNav};

fn send(app: &mut Signex, msg: PrefMsg) {
    let _ = app.update(Message::Preferences(PreferencesMsg::Inner(msg)));
}

/// Preferences opened on saved values that `save` moves off the defaults.
fn opened_with(save: impl FnOnce(&mut UiState)) -> Signex {
    opened_with_both(save, |_| {})
}

/// The same, for the saved values `CoreSettings` holds (#4201).
fn opened_with_core(save: impl FnOnce(&mut CoreSettings)) -> Signex {
    opened_with_both(|_| {}, save)
}

fn opened_with_both(
    save: impl FnOnce(&mut UiState),
    save_core: impl FnOnce(&mut CoreSettings),
) -> Signex {
    let (mut app, _boot) = Signex::new();
    save(&mut app.ui_state);
    save_core(&mut app.document_state.settings);
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    assert!(!app.ui_state.preferences_dirty, "opens clean");
    app
}

/// Open `page` and press its Restore defaults.
fn restore(app: &mut Signex, page: PrefNav) {
    send(app, PrefMsg::Nav(page));
    send(app, PrefMsg::RestoreDefaults(page));
}

/// The page is marked changed, and no other page is.
fn only_changed(app: &Signex, page: PrefNav) {
    assert_eq!(app.ui_state.preferences_pages.dirty_pages, [page]);
    assert!(app.ui_state.preferences_dirty);
}

fn other_theme() -> ThemeId {
    if ThemeId::DEFAULT == ThemeId::GraphiteDark {
        ThemeId::GraphiteLight
    } else {
        ThemeId::GraphiteDark
    }
}

#[test]
fn restore_defaults_resets_the_appearance_draft() {
    let mut app = opened_with(|ui| {
        ui.trackpad_pan = !f::read_trackpad_pan_pref_from(None);
        ui.remember_window_geometry = !f::read_remember_window_geometry_pref_from(None);
    });
    send(&mut app, PrefMsg::DraftTheme(other_theme()));
    send(&mut app, PrefMsg::DraftTextSizePx(15));

    restore(&mut app, PrefNav::Appearance);

    let ui = &app.ui_state;
    assert_eq!(ui.preferences_draft_theme, ThemeId::DEFAULT);
    // #4084: the text size goes back to 12 px, and so does its preview.
    assert_eq!(ui.preferences_draft_text_size_px, 12);
    assert_eq!(ui.text_scale, crate::styles::TextScale::DEFAULT);
    assert_eq!(
        ui.preferences_draft_trackpad_pan,
        f::read_trackpad_pan_pref_from(None)
    );
    assert_eq!(
        ui.preferences_draft_remember_window_geometry,
        f::read_remember_window_geometry_pref_from(None)
    );
    assert_eq!(ui.preferences_draft_font, f::read_ui_font_pref_from(None));
    assert_eq!(
        ui.preferences_draft_ui_scale_percent,
        crate::ui_scale::scale_to_percent(crate::ui_scale::UI_SCALE_DEFAULT)
    );
    only_changed(&app, PrefNav::Appearance);
}

#[test]
fn restore_defaults_resets_the_language_draft_to_follow_the_system() {
    let mut app = opened_with(|_| {});
    send(
        &mut app,
        PrefMsg::DraftLanguage(LanguagePref::Locale("en-XA".to_owned())),
    );

    restore(&mut app, PrefNav::Language);

    assert_eq!(
        app.ui_state.preferences_pages.draft_language,
        LanguagePref::System
    );
    // Changed only when the saved language does not follow the system.
    let saved_follows_system = *app.ui_state.i18n.pref() == LanguagePref::System;
    assert_eq!(
        app.ui_state
            .preferences_pages
            .dirty_pages
            .contains(&PrefNav::Language),
        !saved_follows_system
    );
}

#[test]
fn restore_defaults_resets_the_general_draft() {
    let mut app = opened_with(|ui| {
        ui.autosave_enabled = !f::read_autosave_enabled_pref_from(None);
        ui.agent_connections_enabled = !f::read_agent_connections_pref_from(None);
        ui.preferences_pages.check_cores.saved = Some(4);
    });
    assert_eq!(app.ui_state.preferences_pages.check_cores.draft, Some(4));

    restore(&mut app, PrefNav::General);

    let ui = &app.ui_state;
    assert_eq!(
        ui.preferences_draft_autosave_enabled,
        f::read_autosave_enabled_pref_from(None)
    );
    assert_eq!(
        ui.preferences_draft_agent_connections_enabled,
        f::read_agent_connections_pref_from(None)
    );
    assert_eq!(ui.preferences_pages.check_cores.draft, None, "Automatic");
    only_changed(&app, PrefNav::General);
}

#[test]
fn restore_defaults_resets_the_annotation_draft() {
    let default = f::read_annotate_undo_pref_from(None);
    let other = *AnnotateUndo::ALL
        .iter()
        .find(|&&scope| scope != default)
        .expect("a second undo scope");
    let mut app = opened_with_core(|core| core.annotate_undo = other);

    restore(&mut app, PrefNav::Annotation);

    assert_eq!(app.ui_state.preferences_draft_annotate_undo, default);
    only_changed(&app, PrefNav::Annotation);
}

#[test]
fn restore_defaults_resets_the_editing_draft_and_its_fast_grids() {
    let mut app = opened_with(|ui| {
        ui.move_keeps_wires = !f::read_move_keeps_wires_pref_from(None);
        ui.net_hover_enabled = !f::read_net_hover_pref_from(None);
    });
    send(&mut app, PrefMsg::DraftFastGrid(0, "7.5".to_owned()));

    restore(&mut app, PrefNav::Editing);

    let ui = &app.ui_state;
    assert_eq!(
        ui.preferences_draft_move_keeps_wires,
        f::read_move_keeps_wires_pref_from(None)
    );
    assert_eq!(
        ui.preferences_draft_net_hover_enabled,
        f::read_net_hover_pref_from(None)
    );
    assert_eq!(
        ui.preferences_draft_fast_grids,
        f::read_fast_grids_mm_pref_from(None).map(crate::canvas::grid::fast_grid_field_text)
    );
    only_changed(&app, PrefNav::Editing);
}

#[test]
fn restore_defaults_resets_the_schematic_display_draft() {
    let mut app = opened_with_core(|core| {
        core.cross_out_not_fitted = !f::read_cross_out_not_fitted_pref_from(None);
    });

    restore(&mut app, PrefNav::SchematicDisplay);

    let ui = &app.ui_state;
    assert_eq!(
        ui.preferences_draft_cross_out_not_fitted,
        f::read_cross_out_not_fitted_pref_from(None)
    );
    assert_eq!(
        ui.preferences_draft_symbol_body_fill,
        crate::symbol_fill_prefs::SymbolBodyFill::from_prefs(None)
    );
    only_changed(&app, PrefNav::SchematicDisplay);
}

#[test]
fn restore_defaults_resets_the_pcb_defaults_draft() {
    let mut app = opened_with_core(|core| {
        core.pcb_dimension_defaults.precision = DimensionDefaults::default().precision + 1;
    });

    restore(&mut app, PrefNav::PcbDefaults);

    let draft = &app.ui_state.preferences_pcb_defaults;
    assert_eq!(draft.defaults, DimensionDefaults::default());
    assert!(draft.refused.is_empty());
    only_changed(&app, PrefNav::PcbDefaults);
}

#[test]
fn restore_defaults_resets_the_pcb_display_draft() {
    let default = f::read_pcb_dim_others_pref_from(None);
    let mut app = opened_with(|ui| {
        ui.pcb_dim_others_percent = if default == 100 { 0 } else { 100 };
    });

    restore(&mut app, PrefNav::PcbDisplay);

    assert_eq!(
        app.ui_state.preferences_draft_pcb_dim_others_percent,
        default
    );
    only_changed(&app, PrefNav::PcbDisplay);
}

#[test]
fn restore_defaults_reseeds_the_component_classes_draft() {
    let mut app = opened_with(|ui| ui.component_classes.clear());

    restore(&mut app, PrefNav::ComponentClasses);

    assert_eq!(
        app.ui_state.preferences_draft_component_classes,
        f::default_component_classes()
    );
    only_changed(&app, PrefNav::ComponentClasses);
}

#[test]
fn restore_defaults_resets_the_notebook_draft() {
    let mut app = opened_with(|ui| {
        let prefs = &mut ui.notebook_tabs.cells.prefs;
        prefs.agents_may_run = !crate::app::notebook_cells::CellPrefs::default().agents_may_run;
    });

    restore(&mut app, PrefNav::Notebook);

    assert_eq!(
        app.ui_state.notebook_tabs.cells.draft,
        crate::app::notebook_cells::CellPrefsDraft::default()
    );
    only_changed(&app, PrefNav::Notebook);
}

/// Other pages keep their drafts: restoring Editing leaves an unsaved
/// General draft as it was.
#[test]
fn restore_defaults_leaves_the_other_pages_drafts() {
    let mut app = opened_with(|ui| {
        ui.move_keeps_wires = !f::read_move_keeps_wires_pref_from(None);
    });
    let autosave = !app.ui_state.autosave_enabled;
    send(&mut app, PrefMsg::DraftAutosaveEnabled(autosave));

    restore(&mut app, PrefNav::Editing);

    assert_eq!(app.ui_state.preferences_draft_autosave_enabled, autosave);
    assert_eq!(
        app.ui_state.preferences_pages.dirty_pages,
        [PrefNav::General, PrefNav::Editing]
    );
}

/// A page without the button is left alone if the message arrives anyway.
#[test]
fn restore_defaults_changes_nothing_on_a_page_without_it() {
    let mut app = opened_with(|_| {});
    let autosave = !app.ui_state.autosave_enabled;
    send(&mut app, PrefMsg::DraftAutosaveEnabled(autosave));
    for page in [
        PrefNav::Keyboard,
        PrefNav::RuleProfiles,
        PrefNav::LibraryDistributors,
    ] {
        send(&mut app, PrefMsg::RestoreDefaults(page));
    }
    assert_eq!(app.ui_state.preferences_draft_autosave_enabled, autosave);
    assert_eq!(
        app.ui_state.preferences_pages.dirty_pages,
        [PrefNav::General]
    );
}

/// Nothing is saved by the reset, and Cancel brings the saved values back.
#[test]
fn cancel_after_restore_defaults_keeps_the_saved_values() {
    let saved_wires = !f::read_move_keeps_wires_pref_from(None);
    let saved_theme = other_theme();
    let mut app = opened_with(|ui| {
        ui.move_keeps_wires = saved_wires;
        ui.theme_id = saved_theme;
    });
    restore(&mut app, PrefNav::Editing);
    restore(&mut app, PrefNav::Appearance);
    assert_eq!(
        app.ui_state.preferences_draft_move_keeps_wires,
        !saved_wires
    );
    assert_eq!(app.ui_state.preferences_draft_theme, ThemeId::DEFAULT);
    assert_eq!(app.ui_state.move_keeps_wires, saved_wires, "not saved yet");
    assert_eq!(app.ui_state.theme_id, saved_theme, "not saved yet");

    send(&mut app, PrefMsg::DiscardAndClose);

    let ui = &app.ui_state;
    assert!(!ui.preferences_open);
    assert!(!ui.preferences_dirty);
    assert_eq!(ui.move_keeps_wires, saved_wires);
    assert_eq!(ui.preferences_draft_move_keeps_wires, saved_wires);
    assert_eq!(ui.theme_id, saved_theme);
    assert_eq!(ui.preferences_draft_theme, saved_theme);
}

/// #4084: Restore defaults previews 12 px; Cancel brings the saved size
/// back, to the dialog and the panels.
#[test]
fn cancel_after_restore_defaults_keeps_the_saved_text_size() {
    let saved = crate::text_size::scale_for_px(14);
    let mut app = opened_with(|ui| ui.text_size_px = 14);
    assert_eq!(app.ui_state.text_scale, saved);
    restore(&mut app, PrefNav::Appearance);
    assert_eq!(app.ui_state.preferences_draft_text_size_px, 12);
    assert_eq!(app.ui_state.text_scale, crate::styles::TextScale::DEFAULT);
    assert_eq!(app.ui_state.text_size_px, 14, "not saved yet");

    send(&mut app, PrefMsg::DiscardAndClose);

    let ui = &app.ui_state;
    assert!(!ui.preferences_open);
    assert_eq!(ui.text_size_px, 14);
    assert_eq!(ui.preferences_draft_text_size_px, 14);
    assert_eq!(ui.text_scale, saved);
    assert_eq!(app.document_view.panel_ctx.text_scale, saved);
}

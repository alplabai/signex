//! #3137, mockup rows 208 and 209: on a sheet that is not repeated the In
//! variant flyout's Fitted and Not fitted set the selected part in the
//! active variant, one step of the General history, and are greyed with the
//! reason in Base. Not fitted is `set_part_not_fitted`: `Shift+N` in Signex
//! Standard, while Classic keeps `Shift+N` for `previous_grid`; the row
//! shows whatever key the active profile binds.

use signex_i18n::I18n;
use signex_types::project::{PlacedPart, VariantSettings};
use signex_types::schematic::{SchematicSheet, SelectedItem, SelectedKind, Symbol};
use signex_widgets::active_bar_dropdown::{DropdownEntry, DropdownItem};
use uuid::Uuid;

use super::menus::MenuContext;
use super::submenu::in_variant_entries;
use super::variant_fit::NOT_FITTED_COMMAND;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{Message, ProjectId, Signex, TabInfo, TabKind, UiMsg};
use crate::keymap::KeyStroke;

const R5: Uuid = Uuid::from_u128(0x3137_0005);

/// A project whose one sheet `a.snxsch`, not repeated, places R5 (selected)
/// in the active tab; Lite is defined and `active` is the active variant,
/// and `profile` is the active keymap. The folder lives as long as the
/// returned guard.
fn sheet_app(profile: &str, active: Option<&str>) -> (Signex, ProjectId, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    app.ui_state
        .keymap_profiles
        .set_active_profile(profile)
        .expect("a built-in profile");
    app.ui_state.active_keymap = app.ui_state.keymap_profiles.compile_active().into();
    let path = dir.path().join("a.snxsch");
    let sheet = SchematicSheet {
        symbols: vec![Symbol {
            uuid: R5,
            lib_id: "Device:R".to_string(),
            reference: "R5".to_string(),
            value: "31.6k".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    open_with(&mut app.document_state, &path, sheet);
    let id = app.document_state.projects[0].id;
    app.document_state.tabs.push(TabInfo {
        title: "a".to_string(),
        path: path.clone(),
        project_id: Some(id),
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(path);
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".to_string()];
    data.active_variant = active.map(str::to_string);
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(R5, SelectedKind::Symbol)];
    (app, id, dir)
}

/// The flyout as the main window's menu builds it.
fn flyout(app: &Signex) -> Vec<DropdownEntry<Message>> {
    let window = app.ui_state.main_window_id.expect("main window");
    let variant = app
        .canvas_menu_variant(window)
        .expect("the project has Lite");
    let part = match app.canvas_menu_context(window) {
        MenuContext::Selection {
            part: Some((reference, _)),
            ..
        } => Some(reference),
        _ => None,
    };
    assert!(
        app.canvas_menu_channel_copies(window).is_none(),
        "the sheet is not repeated"
    );
    let key = app.keymap_shortcut_label(NOT_FITTED_COMMAND);
    let i18n = I18n::en_us_ref();
    in_variant_entries(i18n, &variant, part.as_deref(), None, &key)
}

fn row<'a>(rows: &'a [DropdownEntry<Message>], label: &str) -> &'a DropdownItem<Message> {
    rows.iter()
        .find_map(|row| match row {
            DropdownEntry::Item(item) if item.label == label => Some(item),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no row {label:?}"))
}

fn press(app: &mut Signex, label: &str) {
    let rows = flyout(app);
    let press = row(&rows, label).on_press.clone().expect("a live row");
    let _ = app.update(press);
}

fn stroke(app: &mut Signex, text: &str) {
    let stroke = text.parse::<KeyStroke>().expect("a key stroke");
    let _ = app.update(Message::Ui(UiMsg::KeymapStroke {
        window: None,
        stroke,
    }));
}

fn settings(app: &Signex) -> &VariantSettings {
    &app.document_state.projects[0].data.variant_settings
}

/// R5's own fit in Lite; `None` when Lite sets none.
fn fit_in_lite(app: &Signex) -> Option<bool> {
    settings(app)
        .part(Some("Lite"), PlacedPart::from("R5"))
        .and_then(|own| own.fitted)
}

#[test]
fn not_fitted_leaves_the_part_out_of_the_variant_as_one_step() {
    let (mut app, id, _dir) = sheet_app("signex_standard", Some("Lite"));
    press(&mut app, "Not fitted");
    assert_eq!(fit_in_lite(&app), Some(false));
    assert_eq!(settings(&app).parts.len(), 1, "one part set");
    assert!(app.step_project_tab_history(id, true));
    assert!(settings(&app).is_empty(), "one undo step takes it back");
}

#[test]
fn fitted_fits_the_part_again_as_its_own_step() {
    let (mut app, id, _dir) = sheet_app("signex_standard", Some("Lite"));
    press(&mut app, "Not fitted");
    press(&mut app, "Fitted");
    assert_eq!(fit_in_lite(&app), Some(true));
    assert!(app.step_project_tab_history(id, true));
    assert_eq!(fit_in_lite(&app), Some(false), "undo steps back one pick");
}

#[test]
fn in_base_both_rows_are_greyed_and_say_why() {
    let (app, _id, _dir) = sheet_app("signex_standard", None);
    let rows = flyout(&app);
    for label in ["Fitted", "Not fitted"] {
        let item = row(&rows, label);
        assert!(item.disabled && item.on_press.is_none(), "{label}");
        assert_eq!(
            item.tooltip.as_deref(),
            Some("Base fits every part as the sheets say. Switch to a variant first."),
            "{label}"
        );
    }
}

#[test]
fn shift_n_in_signex_standard_leaves_the_selected_part_out() {
    let (mut app, id, _dir) = sheet_app("signex_standard", Some("Lite"));
    let grid = app.ui_state.grid_size_mm;
    stroke(&mut app, "Shift+N");
    assert_eq!(fit_in_lite(&app), Some(false));
    assert_eq!(app.ui_state.grid_size_mm, grid, "the grid stays");
    assert!(app.step_project_tab_history(id, true), "one undo step");
}

#[test]
fn shift_n_in_base_changes_nothing() {
    let (mut app, _id, _dir) = sheet_app("signex_standard", None);
    stroke(&mut app, "Shift+N");
    assert!(settings(&app).is_empty());
}

#[test]
fn shift_n_in_classic_still_steps_the_grid_back() {
    let (mut app, _id, _dir) = sheet_app("classic", Some("Lite"));
    let grid = app.ui_state.grid_size_mm;
    stroke(&mut app, "Shift+N");
    assert_ne!(app.ui_state.grid_size_mm, grid, "previous_grid ran");
    assert!(settings(&app).is_empty(), "the fit is untouched");
}

#[test]
fn the_not_fitted_row_shows_the_key_the_active_profile_binds() {
    // `Shift+N` as this platform writes it (`⇧N` on macOS).
    let shown = "Shift+N"
        .parse::<KeyStroke>()
        .expect("a key stroke")
        .to_string();
    let (app, _id, _dir) = sheet_app("signex_standard", Some("Lite"));
    let rows = flyout(&app);
    let not_fitted = row(&rows, "Not fitted");
    assert_eq!(not_fitted.command_id, Some(NOT_FITTED_COMMAND));
    assert_eq!(not_fitted.shortcut.as_deref(), Some(shown.as_str()));
    assert_eq!(row(&rows, "Fitted").shortcut, None, "Fitted has no key");

    let (app, _id, _dir) = sheet_app("classic", Some("Lite"));
    let rows = flyout(&app);
    assert_eq!(row(&rows, "Not fitted").shortcut, None, "Classic binds none");
    assert_eq!(row(&rows, "Fitted").shortcut, None);
}

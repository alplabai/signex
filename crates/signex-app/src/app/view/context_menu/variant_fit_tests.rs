//! #2662, mockup row 32: on a repeated sheet the In variant flyout's
//! Fitted and Not fitted offer "This channel only (CH2)" and "All
//! channels", each one undo step of the General history; Editor offers only
//! All channels; before a compile, or in Base, the rows are greyed.

use std::path::PathBuf;

use signex_i18n::{I18n, menu_ids};
use signex_types::pcb::SymbolLink;
use signex_types::project::PartRef;
use signex_types::schematic::{
    ChannelOccurrence, ChildSheet, FillType, InstancePath, Point, SchematicSheet, SelectedItem,
    SelectedKind, Symbol,
};
use signex_widgets::active_bar_dropdown::{DropdownEntry, DropdownItem};
use uuid::Uuid;

use super::menus::MenuVariant;
use super::submenu::in_variant_entries;
use super::variant_fit::channel_fit_rows;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::WindowKind;
use crate::app::{Message, ProjectId, Signex, TabInfo, TabKind};
use crate::panels::compiled_design::{
    ChannelCopies, ChannelPartFit, ChannelStripView, ChannelTabView,
};

const R5: Uuid = Uuid::from_u128(0x2662_0005);

/// Channel `i`'s copy of R5.
fn copy(i: u32) -> PartRef {
    let path = InstancePath::from_chain(vec![
        Uuid::from_u128(0x2662_0000),
        Uuid::from_u128(0x2662_0000 + u128::from(i)),
    ]);
    PartRef::new(format!("CH{i}_R5"), Some(SymbolLink::new(path, [R5])))
}

/// The strip of `sheet` repeated as CH1 to CH3, every copy fitted, with
/// `active` shown.
fn strip(sheet: PathBuf, active: Option<u32>) -> ChannelStripView {
    let tab = |i: u32| ChannelTabView {
        channel: ChannelOccurrence {
            name: format!("CH{i}"),
            index: i,
            number: i,
            of: 3,
        },
        parts: Some(1),
        nets: Some(0),
        designators: vec![format!("CH{i}_R5")],
        miniature: None,
        fits: vec![ChannelPartFit {
            part: copy(i),
            is_fitted: true,
        }],
    };
    ChannelStripView {
        sheet,
        file: "a.snxsch".into(),
        tabs: (1..=3).map(tab).collect(),
        active,
        designator_map: Vec::new(),
        variant: Some("Lite".into()),
        is_fit_locked: false,
    }
}

fn labels(rows: &[DropdownEntry<Message>]) -> Vec<String> {
    rows.iter()
        .filter_map(|row| match row {
            DropdownEntry::Item(item) => Some(item.label.clone()),
            _ => None,
        })
        .collect()
}

fn row<'a>(rows: &'a [DropdownEntry<Message>], label: &str) -> &'a DropdownItem<Message> {
    rows.iter()
        .find_map(|row| match row {
            DropdownEntry::Item(item) if item.label == label => Some(item),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no row {label:?} in {:?}", labels(rows)))
}

#[test]
fn a_channel_tab_offers_this_channel_and_all_channels() {
    let copies = strip(PathBuf::from("a.snxsch"), Some(2)).copies_of(R5);
    assert_eq!(copies.shown, Some(("CH2".to_string(), copy(2))));
    assert_eq!(copies.all, [copy(1), copy(2), copy(3)]);
    let rows = channel_fit_rows(I18n::en_us_ref(), &copies, false, "Shift+N");
    assert_eq!(
        labels(&rows),
        [
            "Fitted · This channel only (CH2)",
            "Fitted · All channels",
            "Not fitted · This channel only (CH2)",
            "Not fitted · All channels",
        ]
    );
    assert!(rows.iter().all(|entry| match entry {
        DropdownEntry::Item(item) => !item.disabled && item.on_press.is_some(),
        _ => true,
    }));
    // #3137: the Not fitted key sets the shown channel's copy, and only that
    // row shows it.
    assert_eq!(keys(&rows), [None, None, Some("Shift+N"), None]);
}

/// Each row's right-hand key.
fn keys(rows: &[DropdownEntry<Message>]) -> Vec<Option<&str>> {
    rows.iter()
        .filter_map(|row| match row {
            DropdownEntry::Item(item) => Some(item.shortcut.as_deref()),
            _ => None,
        })
        .collect()
}

#[test]
fn editor_offers_all_channels_only_and_base_or_no_compile_grey_the_rows() {
    let editor = strip(PathBuf::from("a.snxsch"), None).copies_of(R5);
    let rows = channel_fit_rows(I18n::en_us_ref(), &editor, false, "Shift+N");
    assert_eq!(
        labels(&rows),
        ["Fitted · All channels", "Not fitted · All channels"]
    );
    // On Editor the key sets every copy.
    assert_eq!(keys(&rows), [None, Some("Shift+N")]);

    let in_base = channel_fit_rows(I18n::en_us_ref(), &editor, true, "");
    let greyed = row(&in_base, "Not fitted · All channels");
    assert!(greyed.disabled && greyed.on_press.is_none());

    let uncompiled = ChannelCopies::default();
    let rows = channel_fit_rows(I18n::en_us_ref(), &uncompiled, false, "");
    let greyed = row(&rows, "Fitted · All channels");
    assert!(greyed.disabled && greyed.on_press.is_none());
}

/// A project with Lite active whose sheet `a.snxsch`, shown on its CH2
/// tab, places R5, selected; the channel strip lists its three copies.
fn app() -> (Signex, ProjectId, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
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
    app.document_state.active_path = Some(path.clone());
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".to_string()];
    data.active_variant = Some("Lite".to_string());
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(R5, SelectedKind::Symbol)];
    app.document_view.panel_ctx.compiled_design.strip = Some(strip(path, Some(2)));
    (app, id, dir)
}

/// The menu's rows, as the main window's flyout builds them.
fn flyout(app: &Signex, id: ProjectId) -> Vec<DropdownEntry<Message>> {
    let window = app.ui_state.main_window_id.expect("main window");
    let copies = app.canvas_menu_channel_copies(window);
    assert!(copies.is_some(), "the sheet is the repeated one");
    let variant = MenuVariant {
        project_id: id,
        name: "Lite".to_string(),
    };
    let i18n = I18n::en_us_ref();
    in_variant_entries(i18n, &variant, Some("R5"), copies.as_ref(), "")
}

#[test]
fn this_channel_only_sets_the_shown_channels_copy_as_one_step() {
    let (mut app, id, _dir) = app();
    let rows = flyout(&app, id);
    let press = row(&rows, "Not fitted · This channel only (CH2)")
        .on_press
        .clone()
        .expect("a live row");
    let _ = app.update(press);
    let settings = &app.document_state.projects[0].data.variant_settings;
    assert_eq!(settings.parts.len(), 1);
    let own = settings.part(Some("Lite"), copy(2).placed());
    assert_eq!(own.and_then(|own| own.fitted), Some(false));
    assert!(settings.part(Some("Lite"), copy(1).placed()).is_none());
    assert!(app.step_project_tab_history(id, true));
    assert!(
        app.document_state.projects[0]
            .data
            .variant_settings
            .is_empty()
    );
}

#[test]
fn all_channels_sets_every_copy_as_one_step() {
    let (mut app, id, _dir) = app();
    let rows = flyout(&app, id);
    let press = row(&rows, "Not fitted · All channels")
        .on_press
        .clone()
        .expect("a live row");
    let _ = app.update(press);
    let settings = &app.document_state.projects[0].data.variant_settings;
    assert_eq!(settings.parts.len(), 3);
    for i in 1..=3 {
        let own = settings.part(Some("Lite"), copy(i).placed());
        assert_eq!(own.and_then(|own| own.fitted), Some(false), "CH{i}");
    }
    assert!(app.step_project_tab_history(id, true));
    assert!(
        app.document_state.projects[0]
            .data
            .variant_settings
            .is_empty(),
        "one step takes every channel's copy back"
    );
}

/// The channel rows, which the channel's card sends too, are refused behind
/// a branch switch and say why in Messages.
#[test]
fn the_channel_rows_are_refused_behind_a_branch_switch() {
    for label in [
        "Not fitted · This channel only (CH2)",
        "Not fitted · All channels",
    ] {
        for is_sheet in [true, false] {
            let (mut app, id, dir) = app();
            let docs = &mut app.document_state;
            if is_sheet {
                docs.note_documents_behind_switch(dir.path(), &[PathBuf::from("a.snxsch")]);
            } else {
                docs.mark_projects_behind_disk([id]);
            }
            let press = row(&flyout(&app, id), label).on_press.clone();
            let caught = crate::test_scope::OwnLines::begin();
            let _ = app.update(press.expect("a live row"));

            let data = &app.document_state.projects[0].data;
            assert!(data.variant_settings.is_empty(), "{label}");
            assert_eq!(caught.count("Nothing was changed, because"), 1, "{label}");
        }
    }
}

/// #3137: `Shift+N` in Signex Standard on a channel tab toggles what the
/// first Not fitted row sets, the shown channel's copy, one step each way.
#[test]
fn shift_n_on_a_channel_tab_toggles_the_shown_channels_copy() {
    let (mut app, id, _dir) = app();
    app.ui_state.first_run_tour_open = false;
    app.ui_state
        .keymap_profiles
        .set_active_profile("signex_standard")
        .expect("signex_standard profile");
    app.ui_state.active_keymap = app.ui_state.keymap_profiles.compile_active().into();
    let shift_n = |app: &mut Signex| {
        let stroke = "Shift+N"
            .parse::<crate::keymap::KeyStroke>()
            .expect("a key stroke");
        let _ = app.update(Message::Ui(crate::app::UiMsg::KeymapStroke {
            window: None,
            stroke,
        }));
    };
    let fit_of = |app: &Signex, i: u32| {
        let settings = &app.document_state.projects[0].data.variant_settings;
        settings
            .part(Some("Lite"), copy(i).placed())
            .and_then(|own| own.fitted)
    };
    shift_n(&mut app);
    assert_eq!(fit_of(&app, 2), Some(false), "the shown copy goes out");
    assert_eq!(fit_of(&app, 1), None, "CH1 is untouched");
    // The fixture sets the channel strip by hand (no compile result and no
    // open parent sheet), so the update that ran the key rebuilt the panel
    // without it; set it again, as a compiled design would keep it.
    let path = app.document_state.active_path.clone().expect("the sheet");
    app.document_view.panel_ctx.compiled_design.strip = Some(strip(path, Some(2)));
    shift_n(&mut app);
    assert_eq!(fit_of(&app, 2), Some(true), "and comes back");
    assert!(app.step_project_tab_history(id, true), "one step each");
    assert_eq!(fit_of(&app, 2), Some(false));
}

/// A plain sheet has no channel rows: no strip names its sheet.
#[test]
fn a_plain_sheet_has_no_channel_rows() {
    let (mut app, _id, _dir) = app();
    app.document_view.panel_ctx.compiled_design.strip = None;
    let window = app.ui_state.main_window_id.expect("main window");
    assert_eq!(app.canvas_menu_channel_copies(window), None);
}

/// A project with Lite active whose `a.snxsch` (R5 selected) shows in an
/// undocked window with its own canvas, while the main window shows the top
/// sheet, so no channel strip describes `a.snxsch`. With `repeated` the top
/// sheet repeats `a.snxsch` as CH1 to CH3; without it nothing places it
/// more than once.
fn undocked_app(repeated: bool) -> (Signex, iced::window::Id, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["top.snxsch", "a.snxsch"]);
    let repeat = ChildSheet {
        uuid: Uuid::from_u128(0x2662_0000),
        name: "Repeat(CH, 1, 3)".to_string(),
        filename: "a.snxsch".to_string(),
        position: Point::new(20.0, 20.0),
        size: (40.64, 43.18),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    };
    let top = dir.path().join("top.snxsch");
    let top_sheet = SchematicSheet {
        child_sheets: if repeated { vec![repeat] } else { Vec::new() },
        ..Default::default()
    };
    open_with(&mut app.document_state, &top, top_sheet);
    let a = dir.path().join("a.snxsch");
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
    open_with(&mut app.document_state, &a, sheet);
    app.document_state.active_path = Some(top);
    let data = &mut app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".to_string()];
    data.active_variant = Some("Lite".to_string());
    let window = iced::window::Id::unique();
    let undocked = WindowKind::UndockedTab {
        path: a,
        title: "a".to_string(),
    };
    app.ui_state.windows.insert(window, undocked);
    // The window's own canvas: no fallback to the main window's.
    let mut slot = crate::canvas::CanvasSlot::new();
    slot.selected = vec![SelectedItem::new(R5, SelectedKind::Symbol)];
    app.interaction_state.canvases.insert(window, slot);
    app.document_view.panel_ctx.compiled_design.strip = None;
    (app, window, dir)
}

/// Review of #3137: a repeated sheet in an undocked window is still a
/// repeated sheet. The strip describes only the main window's sheet, so its
/// fit rows are greyed saying to open it there, and the key changes nothing
/// and says the same in Messages, rather than setting one placement as on a
/// plain sheet.
#[test]
fn an_undocked_repeated_sheet_greys_the_rows_and_the_key_changes_nothing() {
    let (mut app, window, _dir) = undocked_app(true);
    let i18n = I18n::en_us_ref();
    let reason = i18n.message_plain(menu_ids::CTX_IN_VARIANT_MAIN_WINDOW, &[]);
    let copies = app
        .canvas_menu_channel_copies(window)
        .expect("the sheet is repeated");
    assert!(copies.all.is_empty(), "no strip lists its copies");
    let variant = MenuVariant {
        project_id: app.document_state.projects[0].id,
        name: "Lite".to_string(),
    };
    let rows = in_variant_entries(i18n, &variant, Some("R5"), Some(&copies), "Shift+N");
    for label in ["Fitted · All channels", "Not fitted · All channels"] {
        let greyed = row(&rows, label);
        assert!(greyed.disabled && greyed.on_press.is_none(), "{label}");
        assert_eq!(greyed.tooltip.as_deref(), Some(reason.as_str()), "{label}");
    }
    // Both are direct calls, so each says why on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let _ = app.toggle_selected_parts_fit(Some(window));
    let _ = app.fit_selected_part(false, Some(window));
    assert!(
        app.document_state.projects[0]
            .data
            .variant_settings
            .is_empty(),
        "neither the key nor a plain row sets the part"
    );
    let said = caught.count(reason.as_str());
    assert_eq!(said, 2, "the key and the row each say why in Messages");
}

/// The control: the same undocked window on a sheet nothing repeats is a
/// plain sheet, and the key sets its part.
#[test]
fn an_undocked_plain_sheet_lets_the_key_set_its_part() {
    let (mut app, window, _dir) = undocked_app(false);
    assert_eq!(
        app.canvas_menu_channel_copies(window),
        None,
        "a plain sheet"
    );
    let _ = app.toggle_selected_parts_fit(Some(window));
    let settings = &app.document_state.projects[0].data.variant_settings;
    assert_eq!(settings.parts.len(), 1, "{settings:?}");
    assert_eq!(settings.parts[0].designator, "R5");
    assert_eq!(settings.parts[0].fitted, Some(false), "R5 leaves Lite");
}

/// #4221: while the last compile could not read a sheet, the strip may miss
/// channels' copies: All channels is greyed, saying why; This channel only
/// still sets the shown copy.
#[test]
fn all_channels_is_greyed_while_the_compile_could_not_read_a_sheet() {
    let (mut app, id, _dir) = app();
    crate::app::compiled_design::unread_fixture_tests::with_an_unread_compile(&mut app, id);
    let rows = flyout(&app, id);
    let greyed = row(&rows, "Not fitted · All channels");
    assert!(greyed.disabled && greyed.on_press.is_none());
    let press = row(&rows, "Not fitted · This channel only (CH2)")
        .on_press
        .clone()
        .expect("a live row");
    let _ = app.update(press);
    let settings = &app.document_state.projects[0].data.variant_settings;
    assert_eq!(settings.parts.len(), 1, "{settings:?}");
    assert!(settings.part(Some("Lite"), copy(2).placed()).is_some());
}

/// #4221: on Editor, Alternate… and Edit value set every channel's copy, so
/// they are greyed, saying why, while the last compile could not read a
/// sheet; on a channel tab they stay live for the shown copy.
#[test]
fn part_edit_rows_on_editor_are_greyed_while_the_compile_could_not_read_a_sheet() {
    let (mut app, id, _dir) = app();
    crate::app::compiled_design::unread_fixture_tests::with_an_unread_compile(&mut app, id);
    let rows = flyout(&app, id);
    for label in ["Alternate…", "Edit value for this variant…"] {
        let live = row(&rows, label);
        assert!(!live.disabled && live.on_press.is_some(), "{label} on CH2");
    }
    let path = app.document_state.active_path.clone().expect("the sheet");
    app.document_view.panel_ctx.compiled_design.strip = Some(strip(path, None));
    let rows = flyout(&app, id);
    for label in ["Alternate…", "Edit value for this variant…"] {
        let greyed = row(&rows, label);
        assert!(
            greyed.disabled && greyed.on_press.is_none(),
            "{label} on Editor"
        );
    }
}

/// #4221: on Editor the fit key sets every channel's copy, so it changes
/// nothing while the last compile could not read a sheet.
#[test]
fn the_fit_key_on_editor_changes_nothing_while_the_compile_could_not_read_a_sheet() {
    let (mut app, id, _dir) = app();
    crate::app::compiled_design::unread_fixture_tests::with_an_unread_compile(&mut app, id);
    let path = app.document_state.active_path.clone().expect("the sheet");
    app.document_view.panel_ctx.compiled_design.strip = Some(strip(path, None));
    let window = app.ui_state.main_window_id.expect("main window");
    let _ = app.toggle_selected_parts_fit(Some(window));
    assert!(
        app.document_state.projects[0]
            .data
            .variant_settings
            .is_empty()
    );
    assert!(!app.project_tab_history_available(id).0);
}

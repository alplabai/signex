//! #3371: `toggle_part_fit` on a board toggles the parts of the selected
//! footprints in the active variant, one step of the General history, by
//! the sheet's rule (mixed or all fitted leave the variant, all not fitted
//! come back). `Shift+N` runs it on a board in Signex Standard; Classic
//! keeps `Shift+N` for `previous_grid` there too.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use pcb_geom::{ClickMode, ItemRef, Selection};
use signex_types::pcb::{PcbBoard, SymbolLink};
use signex_types::project::{PlacedPart, VariantSettings};
use signex_types::schematic::{InstancePath, SchematicSheet, Symbol};
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::WindowKind;
use crate::app::{Message, ProjectId, Signex, TabInfo, TabKind, UiMsg};
use crate::keymap::KeyStroke;

/// The symbol of R`n` on the sheet.
fn part(n: u128) -> Uuid {
    Uuid::from_u128(0x3371_0000 + n)
}

/// The footprint of R`n` on the board.
fn footprint(n: u128) -> Uuid {
    Uuid::from_u128(0x3371_1000 + n)
}

/// A board with the footprints of R1, R2 and R3, each linked to its part
/// on the root sheet.
fn board() -> PcbBoard {
    let row = |n: u128| {
        let uuid = footprint(n);
        let x = n as f64 * 20.0;
        format!(
            r#"{{
              "uuid": "{uuid}", "reference": "R{n}", "value": "",
              "footprint_id": "", "position": {{"x": {x}, "y": 10.0}}, "rotation": 0.0,
              "layer": "TopCopper", "locked": false,
              "pads": [{{
                "uuid": "{uuid}", "number": "1", "pad_type": "smd", "shape": "rect",
                "position": {{"x": 0.0, "y": 0.0}}, "size": {{"x": 1.0, "y": 1.0}},
                "drill": null, "layers": ["TopCopper"], "net": null, "roundrect_ratio": 0.0
              }}],
              "graphics": [], "properties": []
            }}"#
        )
    };
    let mut board = crate::app::handlers::document_files::save_async_tests::empty_board();
    board.footprints = serde_json::from_str(&format!("[{}, {}, {}]", row(1), row(2), row(3)))
        .expect("three footprints");
    for (n, footprint) in (1..).zip(board.footprints.iter_mut()) {
        footprint.schematic_link = Some(SymbolLink::new(InstancePath::root(), [part(n)]));
    }
    board
}

/// A project whose sheet `a.snxsch` places R1, R2 and R3 and whose board
/// `board.snxpcb` is the main window's active tab; Lite is defined and
/// `active` is the active variant, and `profile` is the active keymap. The
/// folder lives as long as the returned guard.
fn board_app(
    profile: &str,
    active: Option<&str>,
) -> (Signex, ProjectId, PathBuf, tempfile::TempDir) {
    board_app_with(profile, active, board())
}

/// [`board_app`] with the board `board`.
fn board_app_with(
    profile: &str,
    active: Option<&str>,
    board: PcbBoard,
) -> (Signex, ProjectId, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    app.ui_state
        .keymap_profiles
        .set_active_profile(profile)
        .expect("a built-in profile");
    app.ui_state.active_keymap = app.ui_state.keymap_profiles.compile_active().into();
    let symbol = |n: u128| Symbol {
        uuid: part(n),
        lib_id: "Device:R".to_string(),
        reference: format!("R{n}"),
        value: "10k".to_string(),
        ..Default::default()
    };
    let sheet = SchematicSheet {
        symbols: vec![symbol(1), symbol(2), symbol(3)],
        ..Default::default()
    };
    open_with(&mut app.document_state, &dir.path().join("a.snxsch"), sheet);
    let id = app.document_state.projects[0].id;
    let data = &mut app.document_state.projects[0].data;
    data.pcb_file = Some("board.snxpcb".to_string());
    data.variant_definitions = vec!["Lite".to_string()];
    data.active_variant = active.map(str::to_string);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".to_string(), board);
    assert!(app.has_active_pcb(), "the board is in view");
    (app, id, path, dir)
}

/// A selection of the footprints of R`n` for each `n`.
fn footprints(parts: &[u128]) -> Selection {
    let items: Vec<ItemRef> = parts
        .iter()
        .map(|n| ItemRef::Footprint(footprint(*n)))
        .collect();
    let mut selection = Selection::default();
    selection.apply_marquee(&items, ClickMode::Replace);
    selection
}

/// Select the footprints of R`n` for each `n` on the main window's board.
fn select(app: &mut Signex, parts: &[u128]) {
    app.interaction_state
        .pcb_selection
        .put_selection(footprints(parts));
}

fn stroke_in(app: &mut Signex, window: Option<iced::window::Id>, text: &str) {
    let stroke = KeyStroke::from_str(text).expect("a key stroke");
    let _ = app.update(Message::Ui(UiMsg::KeymapStroke { window, stroke }));
}

fn stroke(app: &mut Signex, text: &str) {
    stroke_in(app, None, text);
}

fn settings(app: &Signex) -> &VariantSettings {
    &app.document_state.projects[0].data.variant_settings
}

/// R`n`'s own fit in Lite; `None` when Lite sets none.
fn fit_in_lite(app: &Signex, n: u128) -> Option<bool> {
    let designator = format!("R{n}");
    settings(app)
        .part(Some("Lite"), PlacedPart::from(designator.as_str()))
        .and_then(|own| own.fitted)
}

#[test]
fn shift_n_on_a_board_toggles_the_footprints_part_out_and_back_in() {
    let (mut app, id, _path, _dir) = board_app("signex_standard", Some("Lite"));
    select(&mut app, &[1]);
    stroke(&mut app, "Shift+N");
    assert_eq!(fit_in_lite(&app, 1), Some(false), "fitted goes out");
    stroke(&mut app, "Shift+N");
    assert_eq!(fit_in_lite(&app, 1), Some(true), "not fitted comes back");
    assert!(app.step_project_tab_history(id, true), "one step each");
    assert_eq!(fit_in_lite(&app, 1), Some(false));
}

/// The entry names the part the footprint is linked to, so the sheet reads
/// the same entry.
#[test]
fn the_entry_names_the_linked_part() {
    let (mut app, _id, _path, _dir) = board_app("signex_standard", Some("Lite"));
    select(&mut app, &[2]);
    stroke(&mut app, "Shift+N");
    let entry = &settings(&app).parts[0];
    assert_eq!(entry.designator, "R2");
    assert_eq!(
        entry.part,
        Some(SymbolLink::new(InstancePath::root(), [part(2)]))
    );
}

#[test]
fn shift_n_on_several_footprints_is_one_undo_step() {
    let (mut app, id, _path, _dir) = board_app("signex_standard", Some("Lite"));
    select(&mut app, &[1, 2, 3]);
    stroke(&mut app, "Shift+N");
    for n in [1, 2, 3] {
        assert_eq!(fit_in_lite(&app, n), Some(false), "R{n}");
    }
    assert!(app.step_project_tab_history(id, true));
    assert!(settings(&app).is_empty(), "one undo restores every part");
}

#[test]
fn shift_n_on_a_mixed_board_selection_leaves_every_part_out() {
    let (mut app, _id, _path, _dir) = board_app("signex_standard", Some("Lite"));
    select(&mut app, &[1]);
    stroke(&mut app, "Shift+N");
    assert_eq!(fit_in_lite(&app, 1), Some(false));
    select(&mut app, &[1, 2]);
    stroke(&mut app, "Shift+N");
    assert_eq!(fit_in_lite(&app, 1), Some(false), "R1 stays out");
    assert_eq!(fit_in_lite(&app, 2), Some(false), "R2 goes out");
}

#[test]
fn shift_n_on_footprints_all_not_fitted_fits_them_all() {
    let (mut app, _id, _path, _dir) = board_app("signex_standard", Some("Lite"));
    select(&mut app, &[1, 2]);
    stroke(&mut app, "Shift+N");
    stroke(&mut app, "Shift+N");
    assert_eq!(fit_in_lite(&app, 1), Some(true));
    assert_eq!(fit_in_lite(&app, 2), Some(true));
}

/// A footprint with no link to its part names it by its designator.
#[test]
fn a_footprint_without_a_link_toggles_its_designator() {
    let mut unlinked = board();
    unlinked.footprints[2].schematic_link = None;
    let (mut app, _id, _path, _dir) = board_app_with("signex_standard", Some("Lite"), unlinked);
    select(&mut app, &[3]);
    stroke(&mut app, "Shift+N");
    assert_eq!(fit_in_lite(&app, 3), Some(false));
    assert_eq!(settings(&app).parts[0].part, None);
}

#[test]
fn shift_n_on_a_board_in_base_changes_nothing() {
    let (mut app, _id, _path, _dir) = board_app("signex_standard", None);
    select(&mut app, &[1]);
    stroke(&mut app, "Shift+N");
    assert!(settings(&app).is_empty());
}

#[test]
fn shift_n_on_a_board_is_refused_behind_a_branch_switch() {
    let (mut app, id, _path, _dir) = board_app("signex_standard", Some("Lite"));
    select(&mut app, &[1]);
    app.document_state.mark_projects_behind_disk([id]);
    let caught = crate::test_scope::OwnLines::begin();
    stroke(&mut app, "Shift+N");

    assert!(settings(&app).is_empty());
    assert_eq!(caught.count("Nothing was changed, because"), 1);
}

/// The selection is the board's, so a board not read again after the switch
/// refuses it too, although every sheet is current.
#[test]
fn shift_n_on_a_board_left_behind_a_branch_switch_is_refused() {
    let (mut app, _id, _path, dir) = board_app("signex_standard", Some("Lite"));
    select(&mut app, &[1]);
    let board = PathBuf::from("board.snxpcb");
    (app.document_state).note_documents_behind_switch(dir.path(), &[board]);
    let caught = crate::test_scope::OwnLines::begin();
    stroke(&mut app, "Shift+N");

    assert!(settings(&app).is_empty());
    let why = "is open as it was before the branch switch";
    assert_eq!(caught.count(why), 1, "{:?}", caught.messages());
}

#[test]
fn shift_n_with_nothing_selected_on_the_board_changes_nothing() {
    let (mut app, _id, _path, _dir) = board_app("signex_standard", Some("Lite"));
    stroke(&mut app, "Shift+N");
    assert!(settings(&app).is_empty());
}

/// The sheet's selection is not the board's: with the board in view the
/// key reads the board's selection only.
#[test]
fn shift_n_on_a_board_ignores_the_sheet_selection() {
    let (mut app, _id, _path, _dir) = board_app("signex_standard", Some("Lite"));
    app.interaction_state.active_canvas_mut().selected =
        vec![signex_types::schematic::SelectedItem::new(
            part(1),
            signex_types::schematic::SelectedKind::Symbol,
        )];
    select(&mut app, &[2]);
    stroke(&mut app, "Shift+N");
    assert_eq!(fit_in_lite(&app, 1), None, "R1 untouched");
    assert_eq!(fit_in_lite(&app, 2), Some(false));
}

#[test]
fn shift_n_on_a_board_in_classic_leaves_the_fit_alone() {
    let (mut app, _id, _path, _dir) = board_app("classic", Some("Lite"));
    select(&mut app, &[1]);
    stroke(&mut app, "Shift+N");
    assert!(settings(&app).is_empty(), "the fit is untouched");
}

/// On a board Signex Standard binds `Shift+N` to `toggle_part_fit` and
/// Classic keeps it for `previous_grid`, on every platform.
#[test]
fn the_board_binds_shift_n_to_the_fit_toggle_in_signex_standard_only() {
    use crate::keymap::{CompiledKeymap, Platform, ShortcutContext, ShortcutProfileSet};

    let on_a_board = [ShortcutContext::Global, ShortcutContext::Pcb];
    let set = ShortcutProfileSet::built_ins().expect("built-in profiles");
    for profile in set.profiles() {
        let want = match profile.id.as_str() {
            "signex_standard" => "toggle_part_fit",
            "classic" => "previous_grid",
            _ => continue,
        };
        for platform in [Platform::Windows, Platform::Linux, Platform::MacOs] {
            let keymap = CompiledKeymap::compile_for(profile, platform);
            let shift_n = KeyStroke::from_str("Shift+N").expect("a key");
            let got = keymap.lookup(&[shift_n], &on_a_board).command;
            assert_eq!(
                got.as_ref().map(|id| id.as_str()),
                Some(want),
                "{} on {platform:?}",
                profile.id
            );
        }
    }
}

/// The main window shows the sheet; the board is in an undocked window.
fn undock(app: &mut Signex, board: &Path, dir: &Path) -> iced::window::Id {
    let sheet = dir.join("a.snxsch");
    let project_id = app.document_state.projects[0].id;
    app.document_state.tabs.push(TabInfo {
        title: "a".to_string(),
        path: sheet.clone(),
        project_id: Some(project_id),
        kind: TabKind::Schematic,
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    app.document_state.active_path = Some(sheet);
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(
        window,
        WindowKind::UndockedTab {
            path: board.to_path_buf(),
            title: "board".to_string(),
        },
    );
    app.interaction_state
        .canvases
        .insert(window, crate::canvas::CanvasSlot::new());
    let canvas = app.new_pcb_canvas_for(board).expect("a PCB canvas");
    app.interaction_state.pcb_canvases.insert(window, canvas);
    assert!(!app.has_active_pcb(), "the main window shows the sheet");
    window
}

/// In an undocked board window the key toggles that window's selection,
/// not the main window's.
#[test]
fn shift_n_in_an_undocked_board_window_toggles_that_windows_selection() {
    let (mut app, _id, path, dir) = board_app("signex_standard", Some("Lite"));
    let window = undock(&mut app, &path, dir.path());
    app.interaction_state
        .pcb_selections
        .entry(window)
        .or_default()
        .put_selection(footprints(&[3]));
    stroke_in(&mut app, Some(window), "Shift+N");
    assert_eq!(fit_in_lite(&app, 3), Some(false), "the window's footprint");
    assert_eq!(fit_in_lite(&app, 1), None);
}

//! #3152, laptop call Q6: the board follows the active variant. A footprint
//! whose part the active variant leaves out draws faint under a cross, as
//! the sheet greys and crosses the part out; Base crosses out only a part
//! marked DNP, and the preference off draws every footprint as before. A
//! board in its own window follows too (#3375).

use std::collections::BTreeMap;
use std::path::PathBuf;

use signex_types::pcb::{PcbBoard, SymbolLink};
use signex_types::project::{VariantPart, VariantSettings};
use signex_types::schematic::{InstancePath, SchematicSheet, Symbol};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};

/// A board with R1, linked to the part R1 of `a.snxsch`, and R2, linked to
/// nothing.
fn board(r1_unit: Uuid) -> PcbBoard {
    let footprint = |uuid: &str, reference: &str, x: f64| {
        format!(
            r#"{{
              "uuid": "{uuid}", "reference": "{reference}", "value": "",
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
    board.footprints = serde_json::from_str(&format!(
        "[{}, {}]",
        footprint("8e98ba95-1d0f-4d9f-84e0-27ddf90e10c1", "R1", 0.0),
        footprint("8e98ba95-1d0f-4d9f-84e0-27ddf90e10c2", "R2", 20.0),
    ))
    .expect("two footprints");
    board.footprints[0].schematic_link = Some(SymbolLink::new(InstancePath::root(), [r1_unit]));
    board
}

/// A project with the open sheet `a.snxsch` (R1) and the board
/// `board.snxpcb`; the variant Lite leaves R1 out. The folder lives as long
/// as the guard.
fn app() -> (Signex, PathBuf, PcbBoard, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("a folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["a.snxsch"]);
    let r1 = Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "Device:R".to_string(),
        reference: "R1".to_string(),
        value: "10k".to_string(),
        ..Default::default()
    };
    let unit = r1.uuid;
    let sheet = dir.path().join("a.snxsch");
    open_with(
        &mut app.document_state,
        &sheet,
        SchematicSheet {
            symbols: vec![r1],
            ..Default::default()
        },
    );
    app.document_state.active_path = Some(sheet);
    let data = &mut app.document_state.projects[0].data;
    data.pcb_file = Some("board.snxpcb".to_string());
    data.variant_definitions = vec!["Lite".to_string()];
    data.variant_settings = VariantSettings {
        parts: vec![VariantPart {
            variant: "Lite".into(),
            designator: "R1".into(),
            fitted: Some(false),
            parameters: BTreeMap::new(),
            ..VariantPart::default()
        }],
        ..VariantSettings::default()
    };
    app.document_state.settings.cross_out_not_fitted = true;
    let path = dir.path().join("board.snxpcb");
    (app, path, board(unit), dir)
}

fn set_active(app: &mut Signex, variant: Option<&str>) {
    app.document_state.projects[0].data.active_variant = variant.map(str::to_string);
}

#[test]
fn base_crosses_out_no_footprint() {
    let (app, path, board, _dir) = app();
    assert!(app.board_not_fitted(&path, &board).is_empty());
    assert!(app.pcb_snapshot_for(&path, &board).not_fitted.is_empty());
}

#[test]
fn the_active_variant_crosses_out_the_footprint_of_the_part_it_leaves_out() {
    let (mut app, path, board, _dir) = app();
    set_active(&mut app, Some("Lite"));
    let r1 = board.footprints[0].uuid;
    assert_eq!(
        app.board_not_fitted(&path, &board),
        std::collections::HashSet::from([r1])
    );
    let snapshot = app.pcb_snapshot_for(&path, &board);
    assert_eq!(snapshot.not_fitted.len(), 1, "one cross, over R1");
    assert_eq!(
        snapshot.pads.iter().filter(|pad| pad.dimmed).count(),
        1,
        "R1's pad draws faint, R2's does not"
    );
}

/// A footprint with no link to its part is found by its designator in the
/// project's variant settings.
#[test]
fn a_footprint_without_a_link_is_found_by_its_designator() {
    let (mut app, path, mut board, _dir) = app();
    set_active(&mut app, Some("Lite"));
    board.footprints[0].schematic_link = None;
    let r1 = board.footprints[0].uuid;
    assert!(app.board_not_fitted(&path, &board).contains(&r1));
}

/// "Cross out not-fitted parts" off draws every footprint as before, on the
/// board as on the sheet.
#[test]
fn the_preference_off_crosses_out_nothing() {
    let (mut app, path, board, _dir) = app();
    set_active(&mut app, Some("Lite"));
    app.document_state.settings.cross_out_not_fitted = false;
    assert!(app.board_not_fitted(&path, &board).is_empty());
}

/// A board in no project draws every footprint as before.
#[test]
fn a_board_in_no_project_crosses_out_nothing() {
    let (mut app, _path, board, _dir) = app();
    set_active(&mut app, Some("Lite"));
    let elsewhere = tempfile::tempdir().expect("a folder");
    let loose = elsewhere.path().join("loose.snxpcb");
    assert!(app.board_not_fitted(&loose, &board).is_empty());
}

/// Caner (2026-11-30): with Base active, a footprint linked to a part marked
/// DNP on its sheet is crossed out, as the sheet crosses the part out; the
/// footprint of an ordinary part is not.
#[test]
fn base_crosses_out_the_footprint_of_a_dnp_part_and_no_other() {
    let (mut app, path, mut board, dir) = app();
    let r1_unit = board.footprints[0]
        .schematic_link
        .as_ref()
        .and_then(|link| link.units.first().copied())
        .expect("R1's footprint is linked");
    let r2_unit = Uuid::now_v7();
    let part = |uuid: Uuid, reference: &str, dnp: bool| Symbol {
        uuid,
        lib_id: "Device:R".to_string(),
        reference: reference.to_string(),
        value: "10k".to_string(),
        dnp,
        ..Default::default()
    };
    open_with(
        &mut app.document_state,
        &dir.path().join("a.snxsch"),
        SchematicSheet {
            symbols: vec![part(r1_unit, "R1", true), part(r2_unit, "R2", false)],
            ..Default::default()
        },
    );
    board.footprints[1].schematic_link = Some(SymbolLink::new(InstancePath::root(), [r2_unit]));
    set_active(&mut app, None);
    let r1 = board.footprints[0].uuid;
    assert_eq!(
        app.board_not_fitted(&path, &board),
        std::collections::HashSet::from([r1])
    );
    let snapshot = app.pcb_snapshot_for(&path, &board);
    assert_eq!(snapshot.not_fitted.len(), 1, "one cross, over R1");
    assert_eq!(
        snapshot.pads.iter().filter(|pad| pad.dimmed).count(),
        1,
        "R1's pad draws faint, R2's does not"
    );
}

/// The board open in an undocked window while the main window shows the
/// sheet `a.snxsch`.
fn undocked(app: &mut Signex, path: &std::path::Path, board: PcbBoard) -> iced::window::Id {
    use crate::app::state::WindowKind;
    use crate::app::{TabInfo, TabKind};

    app.open_pcb_tab(path.to_path_buf(), "board".to_string(), board);
    let sheet = path.with_file_name("a.snxsch");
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
            path: path.to_path_buf(),
            title: "board".to_string(),
        },
    );
    app.interaction_state
        .canvases
        .insert(window, crate::canvas::CanvasSlot::new());
    let canvas = app.new_pcb_canvas_for(path).expect("a PCB canvas");
    app.interaction_state.pcb_canvases.insert(window, canvas);
    assert!(!app.has_active_pcb(), "the main window shows the sheet");
    window
}

/// The crosses the undocked window draws.
fn crosses_in(app: &Signex, window: iced::window::Id) -> usize {
    app.interaction_state.pcb_canvases[&window]
        .active_renderer_snapshot()
        .expect("a board snapshot")
        .not_fitted
        .len()
}

fn pick_variant(app: &mut Signex, name: Option<&str>) {
    use crate::app::{Message, ProjectMsg, ProjectTabMsg};

    let project_id = app.document_state.projects[0].id;
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::ActiveVariantPicked {
            project_id,
            name: name.map(str::to_string),
        },
    )));
}

/// #3375: a board in its own window follows a variant switch made while
/// the main window shows a sheet, both ways.
#[test]
fn an_undocked_board_follows_a_variant_switch() {
    let (mut app, path, board, _dir) = app();
    let window = undocked(&mut app, &path, board);
    assert_eq!(crosses_in(&app, window), 0, "Base");
    pick_variant(&mut app, Some("Lite"));
    assert_eq!(crosses_in(&app, window), 1, "Lite leaves R1 out");
    pick_variant(&mut app, None);
    assert_eq!(crosses_in(&app, window), 0, "back in Base");
}

/// #3375: turning "Cross out not-fitted parts" off reaches the undocked
/// board too.
#[test]
fn an_undocked_board_follows_the_cross_out_preference() {
    let (mut app, path, board, _dir) = app();
    set_active(&mut app, Some("Lite"));
    let window = undocked(&mut app, &path, board);
    assert_eq!(crosses_in(&app, window), 1, "Lite leaves R1 out");
    app.document_state.settings.cross_out_not_fitted = false;
    app.refresh_all_not_fitted();
    assert_eq!(crosses_in(&app, window), 0, "the preference is off");
    app.document_state.settings.cross_out_not_fitted = true;
    app.refresh_all_not_fitted();
    assert_eq!(crosses_in(&app, window), 1, "and on again");
}

fn project_tab(app: &mut Signex, msg: crate::app::ProjectTabMsg) {
    let message = crate::app::Message::Project(crate::app::ProjectMsg::Tab(msg));
    let _ = app.update(message);
}

/// The parts read lands as if it had read R2 on a sheet that is not open:
/// fitted in Base, left out of Lite.
fn parts_read_with_r2_left_out_of_lite(app: &mut Signex) {
    let project_id = app.document_state.projects[0].id;
    app.document_view
        .project_tabs
        .entry(project_id)
        .or_default();
    project_tab(
        app,
        crate::app::ProjectTabMsg::VariantPartsReadRequested { project_id },
    );
    let generation = app.document_view.project_tabs[&project_id].variant_parts_generation;
    let row = signex_output::VariantRow {
        designator: "R2".to_string(),
        link: None,
        value: "10k".to_string(),
        source_value: "10k".to_string(),
        footprint: String::new(),
        fitted: vec![true, false],
        parameters: Vec::new(),
        overridden: vec![false, false],
        channel: None,
        library_row: None,
    };
    let matrix = signex_output::VariantMatrix {
        variants: vec!["Lite".to_string()],
        rows: vec![row],
    };
    let epoch = app.document_state.sheet_content_epoch;
    project_tab(
        app,
        crate::app::ProjectTabMsg::VariantPartsRead {
            project_id,
            generation,
            epoch,
            parts: std::sync::Arc::new(Ok(matrix)),
            unread: Default::default(),
        },
    );
}

/// #3377: a part on a sheet that is not open is decided from that sheet
/// once the project's parts read has read it, so the board agrees with the
/// variant's counts; before the read only the variant settings decide it.
#[test]
fn a_part_on_a_closed_sheet_is_crossed_out_once_the_parts_read_lands() {
    let (mut app, path, board, _dir) = app();
    set_active(&mut app, Some("Lite"));
    let (r1, r2) = (board.footprints[0].uuid, board.footprints[1].uuid);
    assert_eq!(
        app.board_not_fitted(&path, &board),
        std::collections::HashSet::from([r1]),
        "R2's sheet is not open and the settings say nothing of it"
    );

    parts_read_with_r2_left_out_of_lite(&mut app);

    assert_eq!(
        app.board_not_fitted(&path, &board),
        std::collections::HashSet::from([r1, r2])
    );
}

/// #4445: a branch switch that changed files drops the kept parts read, also
/// when only sheets that are not open changed; one that changed none keeps it.
#[test]
fn a_switch_that_changed_files_drops_what_closed_sheets_said() {
    use crate::app::project_git::{SwitchDone, SwitchSurface};

    for changed in [Vec::new(), vec![PathBuf::from("closed.snxsch")]] {
        let (mut app, path, board, dir) = app();
        set_active(&mut app, Some("Lite"));
        parts_read_with_r2_left_out_of_lite(&mut app);
        let r2 = board.footprints[1].uuid;
        assert!(app.board_not_fitted(&path, &board).contains(&r2));
        let is_kept = changed.is_empty();
        let project = app.document_state.projects[0].id;
        app.document_state.branch_switch = Some(dir.path().to_path_buf());
        let done = SwitchDone {
            root: dir.path().to_path_buf(),
            branch: "other".into(),
            changed,
            reopen: Vec::new(),
            projects: Vec::new(),
        };

        let _ = app.finish_branch_switch(SwitchSurface::ProjectTab(project), Ok(done));

        assert_eq!(
            app.board_not_fitted(&path, &board).contains(&r2),
            is_kept,
            "decided by the read of before the switch"
        );
    }
}

/// #3377: the project's settings decide over what the closed sheet says,
/// as they do over an open sheet.
#[test]
fn the_variant_settings_decide_over_a_closed_sheet() {
    let (mut app, path, board, _dir) = app();
    set_active(&mut app, Some("Lite"));
    parts_read_with_r2_left_out_of_lite(&mut app);
    app.document_state.projects[0]
        .data
        .variant_settings
        .parts
        .push(VariantPart {
            variant: "Lite".into(),
            designator: "R2".into(),
            fitted: Some(true),
            ..VariantPart::default()
        });
    let r2 = board.footprints[1].uuid;
    assert!(!app.board_not_fitted(&path, &board).contains(&r2));
}

/// #3377: the board in view with a footprint whose part is on no open sheet
/// starts the project's parts read once; while it runs no other starts.
#[test]
fn the_board_in_view_starts_the_parts_read_for_its_closed_sheets() {
    let (mut app, path, board, _dir) = app();
    let project_id = app.document_state.projects[0].id;
    app.open_pcb_tab(path, "board".into(), board);
    app.refresh_board_not_fitted();
    let reading = |app: &Signex| {
        app.document_view
            .project_tabs
            .get(&project_id)
            .map(|tab| (tab.variant_parts_generation, tab.variant_parts_reading))
    };
    let before = reading(&app).map_or(0, |(generation, _)| generation);
    let _ = app.read_variant_parts_for_board();
    let (generation, under_way) = reading(&app).expect("a read started");
    assert!(under_way && generation > before);
    let _ = app.read_variant_parts_for_board();
    assert_eq!(
        reading(&app),
        Some((generation, true)),
        "one read at a time"
    );
}

/// #3377 with #3375: a board shown only in an undocked window takes the
/// closed-sheet decision too: it starts the project's parts read, and once
/// the read lands it crosses out the part its closed sheet leaves out.
#[test]
fn an_undocked_board_reads_and_follows_a_closed_sheet() {
    let (mut app, path, board, _dir) = app();
    let project_id = app.document_state.projects[0].id;
    set_active(&mut app, Some("Lite"));
    let window = undocked(&mut app, &path, board);
    app.refresh_board_not_fitted();
    assert_eq!(crosses_in(&app, window), 1, "R2's sheet is not read yet");

    let _ = app.read_variant_parts_for_board();
    assert!(
        app.document_view.project_tabs[&project_id].variant_parts_reading,
        "the undocked board started the parts read"
    );

    parts_read_with_r2_left_out_of_lite(&mut app);
    assert_eq!(crosses_in(&app, window), 2, "R1 and R2 are left out");
}

/// #3393: the board draws the footprint the active variant leaves out in
/// the project's not-fitted style: Outline leaves its pad out under a
/// dashed frame, Hidden draws nothing of it.
#[test]
fn the_board_draws_in_the_projects_not_fitted_style() {
    use signex_renderer::pcb::NotFittedMark;
    use signex_types::schematic::NotFittedStyle;
    let (mut app, path, board, _dir) = app();
    set_active(&mut app, Some("Lite"));
    let choose = |app: &mut Signex, style: NotFittedStyle| {
        app.document_state.projects[0]
            .data
            .set_not_fitted_style(style)
            .expect("readable settings");
    };
    choose(&mut app, NotFittedStyle::Outline);
    assert_eq!(app.board_not_fitted_style(&path), NotFittedStyle::Outline);
    let snapshot = app.pcb_snapshot_for(&path, &board);
    assert_eq!(snapshot.pads.len(), 1, "only R2's pad");
    assert!(snapshot.pads.iter().all(|pad| !pad.dimmed));
    assert_eq!(snapshot.not_fitted.len(), 1);
    assert_eq!(snapshot.not_fitted[0].mark, NotFittedMark::DashedBox);

    choose(&mut app, NotFittedStyle::Hidden);
    let snapshot = app.pcb_snapshot_for(&path, &board);
    assert_eq!(snapshot.pads.len(), 1);
    assert!(snapshot.not_fitted.is_empty(), "no mark");
}

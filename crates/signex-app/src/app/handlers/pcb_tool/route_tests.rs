//! #2373 — the Track tool through the app: a run on the active copper layer
//! with the wire corner rule, Space to flip the bend, a via on a layer
//! change, one undo step per click, and Esc to end the run and then the
//! tool.

use signex_types::pcb::Point;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};

use super::tests::{
    app_with_board, board_of, click, escape, grid_only, has_ghost, hover, live, run, undo,
};
use crate::app::{Message, PcbMsg, PcbViewMsg};

fn legs(app: &crate::app::Signex, path: &std::path::Path) -> Vec<(Point, Point)> {
    board_of(app, path)
        .segments
        .iter()
        .skip(1)
        .map(|s| (s.start, s.end))
        .collect()
}

#[test]
fn a_track_run_starts_on_the_net_under_it_and_adds_its_legs_per_click() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    grid_only(&mut app);
    let before = live(&app, &path);
    run(&mut app, "place_board_track");
    click(&mut app, 2.1, 0.2);
    assert_eq!(
        live(&app, &path),
        before,
        "the first click only starts the run"
    );
    hover(&mut app, 5.2, 4.1);
    assert!(has_ghost(&app), "the next legs follow the pointer");

    click(&mut app, 5.2, 4.1);
    // #3495 (Caner 2026-12-03): with no corner picked, a straight leg, then
    // a 45° leg to the point.
    assert_eq!(
        legs(&app, &path),
        [
            (Point::new(2.0, 0.0), Point::new(2.0, 1.0)),
            (Point::new(2.0, 1.0), Point::new(5.0, 4.0)),
        ],
        "a straight leg, then 45°, on the grid"
    );
    let added = &board_of(&app, &path).segments[1];
    assert_eq!(
        (added.layer.as_str(), added.width, added.net),
        ("TopCopper", 0.3, 3)
    );

    click(&mut app, 8.0, 4.0);
    assert_eq!(legs(&app, &path).len(), 3, "the run goes on from its end");
    undo(&mut app);
    assert_eq!(legs(&app, &path).len(), 2, "one undo per click");
    undo(&mut app);
    assert_eq!(live(&app, &path), before);
}

#[test]
fn space_flips_the_bend_of_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    run(&mut app, "place_board_track");
    click(&mut app, 2.0, 0.0);
    run(&mut app, "rotate_counterclockwise");
    click(&mut app, 5.0, 4.0);
    assert_eq!(
        legs(&app, &path),
        [
            (Point::new(2.0, 0.0), Point::new(5.0, 3.0)),
            (Point::new(5.0, 3.0), Point::new(5.0, 4.0)),
        ],
        "the 45° leg first after the flip (#3495)"
    );
}

/// #3495: a corner the user picked is kept: 90° picked on the Active Bar
/// draws the right-angle legs on a board.
#[test]
fn a_picked_90_degree_corner_is_kept_for_a_track_run() {
    use signex_types::corner::CornerMode;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    run(&mut app, "place_board_track");
    click(&mut app, 2.0, 0.0);
    // Picked mid-run: the board's corner, not the wires'.
    let picked = crate::active_bar::ActiveBarMsg::CornerModePicked(CornerMode::Ortho90);
    let _ = app.update(Message::ActiveBar(picked));
    click(&mut app, 5.0, 4.0);
    assert_eq!(
        legs(&app, &path),
        [
            (Point::new(2.0, 0.0), Point::new(5.0, 0.0)),
            (Point::new(5.0, 0.0), Point::new(5.0, 4.0)),
        ],
        "horizontal first, as picked"
    );
}

/// #3495: a corner picked on a board is saved by the update tail once, and
/// the next launch reads it from `prefs.json`; wires keep their own rule.
/// The save runs for real, into the test app's own store (a file of its
/// own), never the prefs file the whole test process shares.
#[test]
fn a_picked_board_corner_is_saved_and_read_at_the_next_launch() {
    use signex_types::corner::{CornerMode, CornerRule};
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _path) = app_with_board(dir.path());
    run(&mut app, "place_board_track");
    click(&mut app, 2.0, 0.0);
    let picked = crate::active_bar::ActiveBarMsg::CornerModePicked(CornerMode::Ortho90);
    let task = app.update(Message::ActiveBar(picked));
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the pick and its save settle");
    let rule = CornerRule {
        mode: CornerMode::Ortho90,
        is_flipped: false,
    };
    let interaction = &app.interaction_state;
    assert_eq!(interaction.board_corner, Some(rule));
    assert_eq!(interaction.board_corner_saved, Some(rule), "written once");
    assert_eq!(app.save_board_corner().units(), 0, "nothing more owed");

    // The app's own store holds the pick; the shared test prefs file does
    // not, so no other test's launch reads it.
    let store = app
        .interaction_state
        .board_corner_store
        .path()
        .to_path_buf();
    assert_ne!(store, crate::fonts::prefs_file_path(), "a store of its own");
    let shared = std::fs::read(crate::fonts::prefs_file_path()).ok();
    let shared = shared.and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok());
    assert_eq!(
        crate::fonts::read_board_corner_pref_from(shared.as_ref()),
        None
    );

    // A launch from that file starts with the picked corner.
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&store).unwrap()).unwrap();
    let (next, _boot) = crate::app::Signex::new_boxed_from(Some(&json));
    assert_eq!(next.interaction_state.board_corner_rule(), rule);
    assert_eq!(next.interaction_state.board_corner_saved, Some(rule));
    assert_eq!(
        next.interaction_state.corner_rule,
        CornerRule::default(),
        "wires keep their own 90° rule"
    );
}

/// #3495: a launch with no saved board corner, or one it cannot read,
/// routes 45° and leaves the value as it is.
#[test]
fn a_missing_or_garbage_board_corner_launches_at_45_degrees() {
    use signex_types::corner::CornerRule;
    for raw in [r#"{}"#, r#"{"board_corner_mode": "sideways"}"#] {
        let json: serde_json::Value = serde_json::from_str(raw).unwrap();
        let (mut app, _boot) = crate::app::Signex::new_boxed_from(Some(&json));
        let interaction = &app.interaction_state;
        assert_eq!(interaction.board_corner, None, "{raw}");
        assert_eq!(
            interaction.board_corner_rule(),
            CornerRule::BOARD_ROUTING_DEFAULT,
            "{raw}"
        );
        assert_eq!(app.save_board_corner().units(), 0, "{raw}: nothing written");
    }
}

#[test]
fn a_layer_change_mid_run_adds_a_via_with_the_next_legs_in_one_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let before = live(&app, &path);
    run(&mut app, "place_board_track");
    click(&mut app, 2.0, 0.0);
    let bottom = PcbLayer::Copper(CopperLayer::Bottom);
    let _ = app.update(Message::Pcb(PcbMsg::View(PcbViewMsg::ActiveLayerPicked(
        bottom,
    ))));
    click(&mut app, 2.0, 3.0);
    let board = board_of(&app, &path);
    assert_eq!(board.vias.len(), 1);
    assert_eq!(board.vias[0].position, Point::new(2.0, 0.0));
    assert_eq!(board.vias[0].net, 3, "the via carries the run's net");
    assert_eq!(board.segments[1].layer, "BottomCopper");
    assert_eq!(board.segments[1].net, 3);
    undo(&mut app);
    assert_eq!(live(&app, &path), before, "via and legs are one step");
}

#[test]
fn esc_ends_the_run_then_the_tool_and_a_click_on_the_end_ends_the_run() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    run(&mut app, "place_board_track");
    click(&mut app, 2.0, 0.0);
    click(&mut app, 2.0, 0.0);
    let session = app
        .interaction_state
        .pcb_tool
        .as_ref()
        .expect("still armed");
    assert!(
        session.points.is_empty(),
        "a click on the run's end ends it"
    );

    click(&mut app, 2.0, 0.0);
    escape(&mut app);
    let session = app
        .interaction_state
        .pcb_tool
        .as_ref()
        .expect("still armed");
    assert!(session.points.is_empty(), "the first Esc ends the run");
    escape(&mut app);
    assert!(
        app.interaction_state.pcb_tool.is_none(),
        "the second the tool"
    );
    assert_eq!(board_of(&app, &path).segments.len(), 1, "nothing was added");
}

/// #3981 (Caner 2026-12-16): a track started with a non-copper layer active
/// routes on copper, the top layer, instead of placing nothing.
#[test]
fn track_started_on_a_non_copper_layer_routes_on_copper() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let overlay = PcbLayer::Technical(signex_types::pcb_layer::TechnicalLayer::SilkscreenTop);
    let _ = app.update(Message::Pcb(PcbMsg::View(PcbViewMsg::ActiveLayerPicked(
        overlay,
    ))));
    run(&mut app, "place_board_track");
    click(&mut app, 2.0, 0.0);
    click(&mut app, 5.0, 0.0);
    let board = board_of(&app, &path);
    assert_eq!(board.segments.len(), 2, "the run is routed");
    assert_eq!(board.segments[1].layer, "TopCopper", "on L1 (Top)");
}

/// #2400: a class made in the board Net Classes panel, with a track width
/// typed in and GND picked into it, sizes the Track tool's run on GND.
#[test]
fn a_track_run_takes_the_width_of_its_net_class() {
    use crate::dock::DockMessage;
    use crate::panels::{BoardNetClassField, BoardNetClassMsg, PanelMsg};

    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let panel = |app: &mut crate::app::Signex, msg| {
        let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::BoardNetClass(
            msg,
        ))));
    };
    panel(&mut app, BoardNetClassMsg::AddRequested);
    panel(
        &mut app,
        BoardNetClassMsg::CellEdited {
            class: "Class 1".into(),
            field: BoardNetClassField::Width,
            text: "0.6".into(),
        },
    );
    panel(&mut app, BoardNetClassMsg::CellSubmitted);
    panel(
        &mut app,
        BoardNetClassMsg::NetPicked {
            class: "Class 1".into(),
            net: "GND".into(),
        },
    );
    let classes = app.board_net_classes(&path).to_vec();
    assert_eq!(classes.len(), 1, "{classes:?}");
    assert_eq!(
        (classes[0].trace_width, classes[0].nets.clone()),
        (0.6, vec!["GND".to_string()])
    );

    run(&mut app, "place_board_track");
    click(&mut app, 2.1, 0.2);
    click(&mut app, 5.2, 4.1);
    let added = &board_of(&app, &path).segments[1];
    assert_eq!((added.net, added.width), (3, 0.6), "the class width");
}

//! #2403, #2405, #2406 through the app: Measure, Find and Replace, Find
//! Similar, Select and Highlight Net and the Net Inspector on a board, the
//! board menu's rows, the read-only board, and the board keys. Each feature
//! is driven once through `Signex::update` and once through its agent query.

use std::path::{Path, PathBuf};
use std::str::FromStr;

use pcb_geom::{ClickMode, ItemRef};
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use crate::app::command::queries::tests::answer;
use crate::app::command::{CommandArgs, CommandOutcome, is_enabled};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::selection_request::SelectionRequest;
use crate::app::{ContextAction, ContextMenuMsg, Message, OverlayMsg, Signex, UiMsg};
use crate::find_replace::FindReplaceMsg;
use crate::find_similar::FindSimilarMsg;
use crate::keymap::{AppCommandId, KeyStroke, ShortcutBindingAction, ShortcutContext};
use crate::panels::{NetInspectorMsg, PanelKind, PanelMsg};
use crate::pcb_canvas::{PcbCanvasMsg, SnapScope};

mod locked_replace;

const R1: Uuid = Uuid::from_u128(0x10);
const R2: Uuid = Uuid::from_u128(0x20);
const C1: Uuid = Uuid::from_u128(0x30);
const GND_TRACK: Uuid = Uuid::from_u128(0x40);
const V1: Uuid = Uuid::from_u128(0x51);
const V2: Uuid = Uuid::from_u128(0x52);

/// R1 (10k) at (10, 10) and R2 (10k) at (20, 10), each with pad 1 on GND
/// one mm above its origin and pad 2 on VCC one mm below; C1 (100n) at
/// (30, 10). A 10 mm track joins the GND pads; VCC is not routed. Two vias
/// on no net, 0.6 mm across, sit 5 mm apart at y = 30.
fn board() -> PcbBoard {
    let pad = |n: u128, y: f64, net: u32, name: &str| {
        serde_json::json!({
            "uuid": Uuid::from_u128(n), "number": if y < 0.0 { "1" } else { "2" },
            "pad_type": "smd", "shape": "rect", "position": {"x": 0.0, "y": y},
            "size": {"x": 1.0, "y": 1.0}, "drill": null, "layers": ["TopCopper"],
            "net": {"number": net, "name": name}
        })
    };
    let fp = |id: Uuid, reference: &str, value: &str, x: f64, pads: serde_json::Value| {
        serde_json::json!({
            "uuid": id, "reference": reference, "value": value, "footprint_id": "R_0603",
            "position": {"x": x, "y": 10.0}, "rotation": 0.0, "layer": "TopCopper",
            "pads": pads
        })
    };
    let via = |id: Uuid, x: f64| {
        serde_json::json!({"uuid": id, "position": {"x": x, "y": 30.0},
                           "diameter": 0.6, "drill": 0.3, "net": 0})
    };
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 0, "name": ""}, {"number": 1, "name": "GND"},
                 {"number": 2, "name": "VCC"}],
        "footprints": [
            fp(R1, "R1", "10k", 10.0,
               serde_json::json!([pad(0x11, -1.0, 1, "GND"), pad(0x12, 1.0, 2, "VCC")])),
            fp(R2, "R2", "10k", 20.0,
               serde_json::json!([pad(0x21, -1.0, 1, "GND"), pad(0x22, 1.0, 2, "VCC")])),
            fp(C1, "C1", "100n", 30.0, serde_json::json!([]))
        ],
        "segments": [{"uuid": GND_TRACK, "start": {"x": 10.0, "y": 9.0},
                      "end": {"x": 20.0, "y": 9.0}, "width": 0.25,
                      "layer": "TopCopper", "net": 1}],
        "vias": [via(V1, 0.0), via(V2, 5.0)]
    }))
    .unwrap()
}

/// The board open in its own tab, nothing snapping, the Classic keys.
fn app_with(dir: &Path, board: PcbBoard) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state
        .keymap_profiles
        .set_active_profile("classic")
        .expect("classic profile");
    app.ui_state.active_keymap = app.ui_state.keymap_profiles.compile_active().into();
    app.ui_state.pcb_snap.to_grids = false;
    app.ui_state.pcb_snap.scope = SnapScope::Off;
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn command(id: &str) -> AppCommandId {
    AppCommandId::new(id).expect("a catalog id")
}

fn run(app: &mut Signex, id: &str) {
    let _ = app.dispatch_command(&command(id), CommandArgs::none(), None);
}

fn click(app: &mut Signex, x: f64, y: f64) {
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::Clicked {
        at: Point::new(x, y),
        tolerance_mm: 0.05,
        mode: ClickMode::Replace,
    }));
}

fn selected(app: &Signex) -> Vec<ItemRef> {
    app.interaction_state
        .pcb_selection
        .selection()
        .items()
        .collect()
}

fn footprint(app: &Signex, path: &Path, id: Uuid) -> signex_types::pcb::Footprint {
    let board = app.document_state.pcb_board(path).expect("board");
    board
        .footprints
        .iter()
        .find(|f| f.uuid == id)
        .unwrap()
        .clone()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn document(path: &Path) -> String {
    format!("document={}", path.display())
}

#[test]
fn measure_on_a_board_reads_point_to_point_and_edge_to_edge() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board());
    assert!(is_enabled(
        &command("measure_distance"),
        &app.command_context(None)
    ));
    run(&mut app, "measure_distance");
    assert!(app.interaction_state.pcb_query.measure.is_some(), "armed");
    // From via V1's centre to V2's: 5 mm apart, 4.4 mm between the rings.
    click(&mut app, 0.0, 30.0);
    click(&mut app, 5.0, 30.0);
    let measure = app.interaction_state.pcb_query.measure.as_ref().unwrap();
    let reading = measure.result.expect("a reading");
    assert!(close(reading.span.distance_mm, 5.0), "{reading:?}");
    let gap = reading.gap.expect("both clicks were on vias");
    assert!(close(gap.distance_mm, 4.4), "{gap:?}");
    // The ruler runs edge to edge.
    let (from, to) = app
        .interaction_state
        .pcb_canvas
        .highlight()
        .measure
        .expect("a ruler");
    assert!(close(from.x, 0.3) && close(to.x, 4.7), "{from:?} {to:?}");
    // What Esc runs on a board: the reading stays until Measure ends.
    app.clear_pcb_selection();
    assert!(app.interaction_state.pcb_query.measure.is_none(), "ended");
    assert!(
        app.interaction_state
            .pcb_canvas
            .highlight()
            .measure
            .is_none()
    );

    // The agent's form reads the same numbers.
    let points = answer(
        &mut app,
        "measure_board",
        &[document(&path).as_str(), "start=0,30", "end=3,34"],
    );
    assert_eq!(points["kind"], "point_to_point");
    assert!(close(points["distance_mm"].as_f64().unwrap(), 5.0));
    let ids = format!("ids={V1},{V2}");
    let edges = answer(
        &mut app,
        "measure_board",
        &[document(&path).as_str(), ids.as_str()],
    );
    assert_eq!(edges["kind"], "edge_to_edge");
    assert!(close(edges["distance_mm"].as_f64().unwrap(), 4.4));
}

fn pointer_moved(app: &mut Signex, x: f64, y: f64) {
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::PointerMoved {
        at: Point::new(x, y),
        zoom_pct: 100.0,
        tolerance_mm: 0.05,
    }));
}

/// #3946: the ruler follows the pointer only after the first click; before
/// it, and with Measure not armed, a move leaves Measure as it was.
#[test]
fn a_pointer_move_moves_the_ruler_only_after_the_first_click() {
    let dir = tempfile::tempdir().unwrap();
    // A 0.1 mm grid, so a move between its points snaps.
    let mut gridded = board();
    gridded.setup = Some(serde_json::from_value(serde_json::json!({"grid_size": 0.1})).unwrap());
    let (mut app, _path) = app_with(dir.path(), gridded);
    pointer_moved(&mut app, 5.0, 30.0);
    assert!(
        app.interaction_state.pcb_query.measure.is_none(),
        "not armed"
    );

    run(&mut app, "measure_distance");
    let armed = app.interaction_state.pcb_query.measure.clone();
    pointer_moved(&mut app, 5.0, 30.0);
    assert_eq!(
        app.interaction_state.pcb_query.measure, armed,
        "no first click yet"
    );

    click(&mut app, 0.0, 30.0);
    let ruler = |app: &Signex| app.interaction_state.pcb_canvas.highlight().measure;
    let before = ruler(&app);
    // Snapping to the grid on (`app_with` turns it off), and a point off
    // the grid, so the snapped point is not the raw one.
    app.ui_state.snap_enabled = true;
    app.ui_state.pcb_snap.to_grids = true;
    let raw = Point::new(5.07, 30.03);
    let board = app.active_pcb().expect("the board");
    let snapped = crate::pcb_canvas::snap_point(board, raw, app.pcb_snap_view());
    assert_ne!(snapped, raw, "the move has to snap");
    pointer_moved(&mut app, raw.x, raw.y);
    let measure = app.interaction_state.pcb_query.measure.as_ref().unwrap();
    assert_eq!(measure.cursor, Some(snapped), "the ruler's end is snapped");
    assert!(
        ruler(&app).is_some() && ruler(&app) != before,
        "the ruler follows"
    );
}

#[test]
fn measuring_upward_reads_a_positive_dy_from_the_board_origin() {
    let dir = tempfile::tempdir().unwrap();
    let mut with_origin = board();
    with_origin.options.origin = signex_types::pcb_options::BoardOrigin::new(Point::new(0.0, 80.0));
    let (mut app, path) = app_with(dir.path(), with_origin);
    run(&mut app, "measure_distance");
    // 5 mm up the screen: model y falls from 50 to 45.
    click(&mut app, 40.0, 50.0);
    click(&mut app, 40.0, 45.0);
    let measure = app.interaction_state.pcb_query.measure.as_ref().unwrap();
    let span = measure.result.expect("a reading").span;
    assert!(close(span.dy_mm, 5.0), "{span:?}");
    assert!(close(span.dx_mm, 0.0), "{span:?}");

    // The agent types and reads points from the origin, Y up.
    let points = answer(
        &mut app,
        "measure_board",
        &[document(&path).as_str(), "start=10,10", "end=10,15"],
    );
    assert!(close(points["dy_mm"].as_f64().unwrap(), 5.0), "{points}");
    assert!(close(points["dx_mm"].as_f64().unwrap(), 0.0), "{points}");
    assert_eq!(points["from"], serde_json::json!([10.0, 10.0]), "{points}");
    assert_eq!(points["to"], serde_json::json!([10.0, 15.0]), "{points}");
}

#[test]
fn find_on_a_board_lists_values_and_nets_and_replace_is_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board());
    let _ = app.update(Message::Overlay(OverlayMsg::OpenReplace));
    let _ = app.update(Message::FindReplaceMsg(FindReplaceMsg::QueryChanged(
        "gnd".into(),
    )));
    let find = &app.ui_state.find_replace;
    assert_eq!(find.result_count(), 1, "the net GND");
    let _ = app.update(Message::FindReplaceMsg(FindReplaceMsg::SelectResult(0)));
    // The net's track and its two pads.
    assert_eq!(selected(&app).len(), 3, "{:?}", selected(&app));

    let _ = app.update(Message::FindReplaceMsg(FindReplaceMsg::QueryChanged(
        "10K".into(),
    )));
    assert_eq!(app.ui_state.find_replace.result_count(), 2, "both values");
    let _ = app.update(Message::FindReplaceMsg(FindReplaceMsg::ReplacementChanged(
        "4k7".into(),
    )));
    let _ = app.update(Message::FindReplaceMsg(FindReplaceMsg::ReplaceAll));
    assert_eq!(footprint(&app, &path, R1).value, "4k7");
    assert_eq!(footprint(&app, &path, R2).value, "4k7");
    // One step takes both back.
    run(&mut app, "undo");
    assert_eq!(footprint(&app, &path, R1).value, "10k");
    assert_eq!(footprint(&app, &path, R2).value, "10k");

    // The agent finds footprints by value with `find_items`.
    let found = answer(
        &mut app,
        "find_items",
        &[document(&path).as_str(), "kind=footprint", "value=10k"],
    );
    assert_eq!(found["count"], 2);
}

#[test]
fn find_similar_on_a_board_selects_the_footprints_of_the_same_value() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board());
    app.select_pcb_items(&[ItemRef::Footprint(R1)]);
    run(&mut app, "find_similar_objects");
    let state = app
        .ui_state
        .find_similar
        .as_ref()
        .expect("the dialog opened");
    assert!(state.board);
    let en = signex_i18n::I18n::en_us();
    assert_eq!(
        crate::find_similar::shown_seed(&state.seed_label, &en),
        "Footprint R1"
    );
    let similar = |msg| Message::Selection(SelectionRequest::FindSimilar(msg));
    let _ = app.update(similar(FindSimilarMsg::PropertySet(
        signex_engine::SimilarProperty::Value,
        true,
    )));
    let _ = app.update(similar(FindSimilarMsg::ApplyPressed));
    assert!(app.ui_state.find_similar.is_none(), "OK closes it");
    let footprints = app.interaction_state.pcb_selection.selection().footprints();
    assert_eq!(footprints.into_iter().collect::<Vec<_>>(), [R1, R2]);

    let id = format!("id={R1}");
    let found = answer(
        &mut app,
        "find_similar_items",
        &[document(&path).as_str(), id.as_str(), "fields=kind,value"],
    );
    // The whole answer, so no key is added or dropped unseen (#2326).
    assert_eq!(
        found,
        serde_json::json!({
            "document": "board",
            "kind": "pcb",
            "seed": "Footprint R1",
            "criteria": [
                {"property": "kind", "value": "Footprint"},
                {"property": "value", "value": "10k"},
            ],
            "count": 2,
            "ids": [R1.to_string(), R2.to_string()],
        })
    );
}

#[test]
fn select_and_highlight_net_act_on_the_net_of_the_selection() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board());
    app.select_pcb_items(&[ItemRef::Track(GND_TRACK)]);
    run(&mut app, "select_board_net");
    assert_eq!(selected(&app).len(), 3, "the track and the two GND pads");

    run(&mut app, "highlight_board_net");
    let lit = app.interaction_state.pcb_query.net_highlight.clone();
    assert_eq!(lit.map(|h| (h.net, h.name)), Some((1, "GND".to_string())));
    assert_eq!(app.interaction_state.pcb_canvas.highlight().net.len(), 3);
    // Again on the same net: no longer bright.
    run(&mut app, "highlight_board_net");
    assert!(app.interaction_state.pcb_query.net_highlight.is_none());
    assert!(app.interaction_state.pcb_canvas.highlight().net.is_empty());
    assert_eq!(
        app.document_state.pcb_board(&path).unwrap().segments.len(),
        1
    );
}

/// The nets in focus the board scene is drawn with, and the dim amount.
fn drawn_focus(app: &Signex) -> Option<(Vec<u32>, u8)> {
    app.interaction_state
        .pcb_canvas
        .active_renderer_snapshot()
        .and_then(|snapshot| snapshot.paint.net_focus())
        .map(|focus| (focus.nets.clone(), focus.dim_percent))
}

/// #2514: a highlighted net redraws the board with every other net dimmed
/// by the Preferences amount; a saved new amount redraws it, and Esc
/// brings the other nets back.
#[test]
fn a_highlighted_net_dims_the_other_nets_by_the_preference() {
    use crate::app::PreferencesMsg;
    use crate::preferences::PrefMsg;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _path) = app_with(dir.path(), board());
    // The prefs file is shared by the tests of this process: pin the
    // default rather than read it.
    app.ui_state.pcb_dim_others_percent = 50;
    app.ui_state.preferences_draft_pcb_dim_others_percent = 50;
    assert_eq!(drawn_focus(&app), None);

    app.select_pcb_items(&[ItemRef::Track(GND_TRACK)]);
    run(&mut app, "highlight_board_net");
    assert_eq!(drawn_focus(&app), Some((vec![1], 50)));

    let prefs = |msg| Message::Preferences(PreferencesMsg::Inner(msg));
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(prefs(PrefMsg::DraftPcbDimOthersPercent(80)));
    assert_eq!(
        drawn_focus(&app),
        Some((vec![1], 50)),
        "a draft does not redraw"
    );
    let _ = app.update(prefs(PrefMsg::Save));
    assert_eq!(app.ui_state.pcb_dim_others_percent, 80);
    assert_eq!(drawn_focus(&app), Some((vec![1], 80)));

    app.clear_pcb_selection();
    assert!(app.interaction_state.pcb_query.net_highlight.is_none());
    assert_eq!(drawn_focus(&app), None);
}

const GND_ARC: Uuid = Uuid::from_u128(0x60);
const GND_FREE_PAD: Uuid = Uuid::from_u128(0x61);

/// The board with a copper arc on GND, a half turn of radius 5 about
/// (15, 20), and a free pad on GND at (40, 10).
fn board_with_free_copper() -> PcbBoard {
    let mut b = board();
    b.free.arcs.push(signex_types::pcb_arc::TrackArc {
        uuid: GND_ARC,
        start: Point::new(10.0, 20.0),
        mid: Point::new(15.0, 25.0),
        end: Point::new(20.0, 20.0),
        width: 0.25,
        layer: "TopCopper".into(),
        net: 1,
        locked: false,
        end_cap: Default::default(),
    });
    b.free.pads.push(
        serde_json::from_value(serde_json::json!({
            "uuid": GND_FREE_PAD, "number": "1", "pad_type": "smd", "shape": "rect",
            "position": {"x": 40.0, "y": 10.0}, "size": {"x": 1.0, "y": 1.0},
            "drill": null, "layers": ["TopCopper"], "net": {"number": 1, "name": "GND"}
        }))
        .unwrap(),
    );
    b
}

fn net_message(msg: crate::app::BoardNetMsg) -> Message {
    Message::Pcb(crate::app::PcbMsg::Net(msg))
}

/// #2440: Select Net takes the net's copper arc as one item and its free
/// pad, one selection Delete acts on.
#[test]
fn select_net_takes_the_copper_arcs_and_free_pads_of_the_net() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board_with_free_copper());
    let select = crate::app::BoardNetMsg::SelectRequested(Some("GND".into()));
    let _ = app.update(net_message(select));
    let picked = selected(&app);
    assert_eq!(
        picked.len(),
        5,
        "the track, two pads, the arc, the free pad"
    );
    assert!(picked.contains(&ItemRef::Arc(GND_ARC)));
    assert!(picked.contains(&ItemRef::FreePad(GND_FREE_PAD)));

    let _ = app.update(Message::Edit(crate::app::EditMsg::DeleteSelected));
    let board = app.document_state.pcb_board(&path).unwrap();
    assert!(board.free.arcs.is_empty(), "Delete took the arc");
    assert!(board.free.pads.is_empty(), "Delete took the free pad");
}

/// #2440: Highlight Net draws every chord of the net's copper arc and its
/// free pad bright.
#[test]
fn highlight_net_draws_the_copper_arcs_and_free_pads_of_the_net() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board_with_free_copper());
    let highlight = crate::app::BoardNetMsg::HighlightRequested(Some("GND".into()));
    let _ = app.update(net_message(highlight));
    let board = app.document_state.pcb_board(&path).unwrap();
    let chords = pcb_geom::arc_shapes(&board.free.arcs[0]).unwrap();
    let pad = pcb_geom::free_pad_shape(&board.free.pads[0]).unwrap();
    let lit = &app.interaction_state.pcb_canvas.highlight().net;
    assert_eq!(lit.len(), 3 + chords.len() + 1);
    assert!(chords.iter().all(|c| lit.contains(c)), "every chord");
    assert!(lit.contains(&pad));
}

#[test]
fn the_net_inspector_lists_the_board_nets_and_selects_one() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board());
    let _ = app.update(Message::Overlay(OverlayMsg::OpenPanel(
        PanelKind::NetInspector,
    )));
    let view = app.document_view.panel_ctx.net_inspector.board.clone();
    let view = view.expect("the board's nets");
    assert_eq!(view.total, 2);
    let gnd = &view.nets[0];
    assert_eq!((gnd.name.as_str(), gnd.pads, gnd.unrouted), ("GND", 2, 0));
    assert!(close(gnd.routed_length_mm, 10.0));
    let vcc = &view.nets[1];
    assert_eq!((vcc.name.as_str(), vcc.pads, vcc.unrouted), ("VCC", 2, 1));

    let inspector =
        |msg| Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::NetInspector(msg)));
    let _ = app.update(inspector(NetInspectorMsg::BoardNetSelected("VCC".into())));
    assert_eq!(selected(&app).len(), 2, "the two VCC pads");
    let _ = app.update(inspector(NetInspectorMsg::BoardNetHighlighted(
        "VCC".into(),
    )));
    assert_eq!(
        app.interaction_state
            .pcb_query
            .net_highlight
            .as_ref()
            .map(|h| h.net),
        Some(2)
    );

    let nets = answer(&mut app, "query_board_nets", &[document(&path).as_str()]);
    assert_eq!(nets["count"], 2);
    assert_eq!(nets["nets"][1]["name"], "VCC");
    assert_eq!(nets["nets"][1]["routed"], false);
    assert_eq!(nets["nets"][0]["routed"], true);
}

#[test]
fn a_board_menu_row_runs_its_command_on_the_footprint() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board());
    app.select_pcb_items(&[ItemRef::Footprint(R1)]);
    let row = |id: &str| {
        Message::ContextMenu(ContextMenuMsg::Action(ContextAction::Command {
            id: command(id),
            project: None,
        }))
    };
    let _ = app.update(row("flip_selection"));
    assert_eq!(footprint(&app, &path, R1).layer, "BottomCopper");
    let _ = app.update(row("undo"));
    assert_eq!(footprint(&app, &path, R1).layer, "TopCopper");
    let _ = app.update(row("find_similar_objects"));
    assert!(
        app.ui_state.find_similar.as_ref().is_some_and(|s| s.board),
        "Find Similar opened for the footprint"
    );
}

#[test]
fn a_read_only_board_greys_its_editing_commands() {
    let dir = tempfile::tempdir().unwrap();
    let mut read_only = board();
    read_only.unknown.newer_minor_source = Some("snxpcb/9.9".into());
    let (mut app, _path) = app_with(dir.path(), read_only);
    app.select_pcb_items(&[ItemRef::Footprint(R1)]);
    let ctx = app.command_context(None);
    assert!(ctx.pcb.read_only);
    for id in [
        "board_sketch",
        "place_board_via",
        "place_board_keepout",
        "flip_selection",
        "rotate_clockwise",
        "move_selection",
        "delete_selection",
        "cut",
        "change_footprint",
        // Layer colours are saved with the board.
        "set_layer_color",
        "edit_layer_color",
        "reset_layer_colors",
    ] {
        assert!(!is_enabled(&command(id), &ctx), "{id} on a read-only board");
    }
    for id in [
        "copy",
        "select_board_net",
        "measure_distance",
        "toggle_ratsnest",
        "set_layer_visible",
    ] {
        assert!(is_enabled(&command(id), &ctx), "{id} only reads the board");
    }
}

/// #2406: every binding a shipped profile gives the board context names a
/// command that is enabled on a board with an unlocked footprint selected.
/// Mockup row 175 (Caner, 2026-11-24): the 3D view's lighting and copy keys
/// are greyed on a flat board, as they need the 3D view; every board and
/// 3D view binding is enabled while the board is shown in 3D.
#[test]
fn every_board_context_binding_resolves_to_a_command_enabled_on_a_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board());
    app.select_pcb_items(&[ItemRef::Footprint(R1)]);
    let ctx = app.command_context(None);
    app.interaction_state.board_3d = Some(crate::app::state::Board3dSession::open(&path));
    let in_3d = app.command_context(None);
    let set = crate::keymap::ShortcutProfileSet::built_ins().expect("built-ins");
    let mut checked = 0;
    for profile in set.profiles() {
        for binding in &profile.bindings {
            if !matches!(
                binding.context,
                ShortcutContext::Pcb | ShortcutContext::Board3d
            ) {
                continue;
            }
            let ShortcutBindingAction::Command(id) = &binding.action else {
                continue;
            };
            let why = crate::app::command::disabled_reason(app.commands.catalog(), id, &ctx);
            let needs_the_3d_view = why == Some(signex_i18n::ids::COMMAND_NEEDS_BOARD_3D_VIEW);
            assert!(
                is_enabled(id, &ctx) || needs_the_3d_view,
                "{} binds {id} on a board, where it is greyed",
                profile.id
            );
            assert!(
                is_enabled(id, &in_3d),
                "{} binds {id} on a board, greyed in its 3D view",
                profile.id
            );
            checked += 1;
        }
    }
    assert!(checked >= 30, "only {checked} board bindings were checked");
}

/// #2406: in the Classic profile `L` flips the selection, `Q` toggles the
/// unit and `Ctrl+M` measures on a board.
#[test]
fn classic_l_q_and_ctrl_m_act_on_a_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board());
    let press = |app: &mut Signex, text: &str| {
        let stroke = KeyStroke::from_str(text).expect("a stroke");
        let _ = app.update(Message::Ui(UiMsg::KeymapStroke {
            window: None,
            stroke,
        }));
    };
    app.select_pcb_items(&[ItemRef::Footprint(R1)]);
    press(&mut app, "L");
    assert_eq!(footprint(&app, &path, R1).layer, "BottomCopper");
    let unit = app.ui_state.unit;
    press(&mut app, "Q");
    assert_ne!(app.ui_state.unit, unit, "Q toggled the unit");
    press(&mut app, "Ctrl+M");
    assert!(
        app.interaction_state.pcb_query.measure.is_some(),
        "Measure armed"
    );
}

/// #2403: a Move, a paste or a net pick started while Measure is armed
/// ends Measure, so its clicks reach it: the footprint moves.
#[test]
fn a_move_started_after_measure_takes_the_clicks() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board());
    app.select_pcb_items(&[ItemRef::Footprint(R1)]);
    run(&mut app, "measure_distance");
    assert!(app.interaction_state.pcb_query.measure.is_some(), "armed");
    run(&mut app, "move_selection");
    assert!(app.interaction_state.pcb_query.measure.is_none(), "ended");
    click(&mut app, 10.0, 10.0);
    click(&mut app, 15.0, 10.0);
    assert!(app.interaction_state.pcb_carry.is_none(), "dropped");
    let moved = footprint(&app, &path, R1).position;
    assert!(close(moved.x, 15.0) && close(moved.y, 10.0), "{moved:?}");

    // A paste on the cursor ends Measure too.
    run(&mut app, "copy");
    run(&mut app, "measure_distance");
    run(&mut app, "paste");
    assert!(app.interaction_state.pcb_carry.is_some(), "on the cursor");
    assert!(app.interaction_state.pcb_query.measure.is_none());
}

/// #2403: Select Net and Highlight Net take the net by name, from a typed
/// command line or an agent, and refuse a name the board does not have.
#[test]
fn select_and_highlight_net_take_a_net_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _path) = app_with(dir.path(), board());
    let args = |id: &str, net: &str| {
        let net = format!("net={net}");
        CommandArgs::parse_operands(&command(id), &[net.as_str()]).expect("operands parse")
    };
    // Nothing selected: the name alone picks the net.
    let _ = app.dispatch_command(
        &command("select_board_net"),
        args("select_board_net", "vcc"),
        None,
    );
    assert_eq!(selected(&app).len(), 2, "the two VCC pads");

    let (outcome, _task) = app.run_operands(
        &command("highlight_board_net"),
        &args("highlight_board_net", "GND"),
    );
    assert_eq!(outcome, CommandOutcome::Ran);
    let lit = app.interaction_state.pcb_query.net_highlight.clone();
    assert_eq!(lit.map(|h| (h.net, h.name)), Some((1, "GND".to_string())));

    let (outcome, _task) = app.run_operands(
        &command("select_board_net"),
        &args("select_board_net", "NOPE"),
    );
    assert_eq!(
        outcome,
        CommandOutcome::disabled("the board has no net named `NOPE`")
    );
    assert_eq!(selected(&app).len(), 2, "the selection is kept");
}

/// #2403: results left from a board no longer in view are not acted on:
/// Replace All searches the board now in view instead, and the next one
/// replaces there.
#[test]
fn find_results_of_a_board_out_of_view_are_searched_again() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, first) = app_with(dir.path(), board());
    let _ = app.update(Message::Overlay(OverlayMsg::OpenReplace));
    let find = Message::FindReplaceMsg;
    let _ = app.update(find(FindReplaceMsg::QueryChanged("10K".into())));
    let _ = app.update(find(FindReplaceMsg::ReplacementChanged("4k7".into())));
    let mut other = board();
    other.uuid = Uuid::from_u128(2);
    let second = dir.path().join("other.snxpcb");
    app.open_pcb_tab(second.clone(), "other".into(), other);

    let _ = app.update(find(FindReplaceMsg::ReplaceAll));
    assert_eq!(footprint(&app, &first, R1).value, "10k", "not in view");
    assert_eq!(footprint(&app, &second, R1).value, "10k", "not yet shown");
    let listed = app
        .ui_state
        .find_replace
        .board
        .as_ref()
        .map(|b| b.path.clone());
    assert_eq!(listed, Some(second.clone()), "the board in view's results");

    let _ = app.update(find(FindReplaceMsg::ReplaceAll));
    assert_eq!(footprint(&app, &second, R1).value, "4k7");
    assert_eq!(footprint(&app, &first, R1).value, "10k");
}

/// #2326: `ids` is a targets list, so an item named twice is one item, and
/// edge to edge needs two.
#[test]
fn measuring_one_item_named_twice_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board());
    let ids = format!("ids={V1},{V1}");
    let reason = crate::app::command::queries::tests::refusal(
        &mut app,
        "measure_board",
        &[document(&path).as_str(), ids.as_str()],
    );
    assert_eq!(reason, "`ids` names two items, comma separated");
}

/// The same with a designator; one uuid alone measures its item.
#[test]
fn a_designator_named_twice_is_refused_and_one_uuid_is_an_item() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board());
    let doc = document(&path);
    let refusal = crate::app::command::queries::tests::refusal;
    let twice = refusal(&mut app, "measure_board", &[doc.as_str(), "ids=R1,R1"]);
    assert_eq!(twice, "`ids` names two items, comma separated");
    let neither = refusal(&mut app, "measure_board", &[doc.as_str()]);
    assert_eq!(neither, "`measure_board` needs `start` and `end`, or `ids`");
    let one = format!("ids={V1}");
    let via = answer(&mut app, "measure_board", &[doc.as_str(), one.as_str()]);
    assert_eq!(via["kind"], "item", "{via}");
    assert_eq!(via["id"], V1.to_string(), "{via}");
}

/// #4107, bench B4: one `ids` part measures that item alone: where it is,
/// its box and its gap to the outline, in the edit frame. A part is a uuid,
/// a designator or a pad reference; two parts of those forms measure edge
/// to edge as before.
#[test]
fn one_item_measures_its_place_size_and_outline_gap() {
    let dir = tempfile::tempdir().unwrap();
    let mut outlined = board();
    outlined.outline = vec![
        Point::new(0.0, 0.0),
        Point::new(40.0, 0.0),
        Point::new(40.0, 40.0),
        Point::new(0.0, 40.0),
    ];
    let (mut app, path) = app_with(dir.path(), outlined);
    let doc = document(&path);
    let shown = |app: &Signex, x: f64, y: f64| {
        let board = app.document_state.pcb_board(&path).expect("board");
        let p = board.options.origin.to_user(Point::new(x, y));
        serde_json::json!([p.x, p.y])
    };

    // R1's pad 1: 1 mm square, centred one mm above R1's origin.
    let pad = answer(&mut app, "measure_board", &[doc.as_str(), "ids=R1.1"]);
    assert_eq!(pad["kind"], "item", "{pad}");
    assert_eq!(pad["pad"], "R1.1", "{pad}");
    assert_eq!(pad["id"], Uuid::from_u128(0x11).to_string(), "{pad}");
    assert_eq!(pad["at"], shown(&app, 10.0, 9.0), "{pad}");
    assert_eq!(pad["size_mm"], serde_json::json!([1.0, 1.0]), "{pad}");
    // Its top edge, y = 8.5, is the nearest to the outline's y = 0 edge.
    let gap = pad["to_outline"]["distance_mm"].as_f64().expect("a gap");
    assert!(close(gap, 8.5), "{pad}");

    // A footprint by designator sits at its origin; a via by uuid at its centre.
    let part = answer(&mut app, "measure_board", &[doc.as_str(), "ids=R2"]);
    assert_eq!(part["id"], R2.to_string(), "{part}");
    assert_eq!(part["at"], shown(&app, 20.0, 10.0), "{part}");
    let via = format!("ids={V1}");
    let via = answer(&mut app, "measure_board", &[doc.as_str(), via.as_str()]);
    assert_eq!(via["at"], shown(&app, 0.0, 30.0), "{via}");
    let gap = via["to_outline"]["distance_mm"].as_f64().expect("a gap");
    assert!(close(gap, 0.0), "the via straddles the left edge: {via}");

    // Two pad references measure edge to edge: 9 mm between the pads.
    let pair = answer(&mut app, "measure_board", &[doc.as_str(), "ids=R1.1,R2.1"]);
    assert_eq!(pair["kind"], "edge_to_edge", "{pair}");
    assert!(close(pair["distance_mm"].as_f64().unwrap(), 9.0), "{pair}");

    // No outline: no gap. A reference naming nothing is refused.
    let bare_dir = tempfile::tempdir().unwrap();
    let (mut bare, bare_path) = app_with(bare_dir.path(), board());
    let bare_doc = document(&bare_path);
    let pad = answer(&mut bare, "measure_board", &[bare_doc.as_str(), "ids=R1.1"]);
    assert_eq!(pad["to_outline"], serde_json::Value::Null, "{pad}");
    let refusal = crate::app::command::queries::tests::refusal;
    let why = refusal(&mut bare, "measure_board", &[bare_doc.as_str(), "ids=R1.7"]);
    assert_eq!(why, "`ids`: R1.7 names no pad on this board");
    let why = refusal(&mut bare, "measure_board", &[bare_doc.as_str(), "ids=Q9"]);
    assert!(
        why.contains("no component on the board is named Q9"),
        "{why}"
    );
}

fn drawn_ratsnest_px(app: &Signex) -> Option<f32> {
    let snapshot = app.interaction_state.pcb_canvas.active_renderer_snapshot();
    snapshot.map(|snapshot| snapshot.paint.ratsnest_width_px())
}

/// #3983: the board draws its ratsnest at the Preferences width; a draft
/// shows at once, Save keeps it and a discard puts the saved width back.
#[test]
fn the_ratsnest_width_follows_the_preference_live() {
    use crate::app::PreferencesMsg;
    use crate::preferences::PrefMsg;
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _path) = app_with(dir.path(), board());
    app.ui_state.pcb_ratsnest_tenth_px = 10;
    app.ui_state.preferences_draft_pcb_ratsnest_tenth_px = 10;
    app.sync_pcb_canvas_from_visible_board();
    assert_eq!(drawn_ratsnest_px(&app), Some(1.0), "1 px by default");

    let prefs = |msg| Message::Preferences(PreferencesMsg::Inner(msg));
    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(prefs(PrefMsg::DraftPcbRatsnestWidth(25)));
    assert_eq!(drawn_ratsnest_px(&app), Some(2.5), "previewed live");
    let _ = app.update(prefs(PrefMsg::DiscardAndClose));
    assert_eq!(drawn_ratsnest_px(&app), Some(1.0), "a discard puts it back");

    let _ = app.update(Message::Preferences(PreferencesMsg::Open));
    let _ = app.update(prefs(PrefMsg::DraftPcbRatsnestWidth(99)));
    assert_eq!(drawn_ratsnest_px(&app), Some(3.0), "kept within 3 px");
    let _ = app.update(prefs(PrefMsg::Save));
    assert_eq!(app.ui_state.pcb_ratsnest_tenth_px, 30);
    assert_eq!(drawn_ratsnest_px(&app), Some(3.0));
}

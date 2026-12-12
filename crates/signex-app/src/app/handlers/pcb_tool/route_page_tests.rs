//! #3497 — the Interactive Routing page through the app: the mode and the
//! corner set from the page route the next leg, terminate at a pad ends the
//! route, the rules list is the compiled rules', overrides last for the
//! route only and are never saved, the side view follows the via style and
//! the fields, one half of a pair is offered Route as pair, and the page's
//! settings survive a launch.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_engine::pcb::route::{RouteMode, lands_on_pad_of};
use signex_engine::pcb::via_types::ViaTypeDef;
use signex_types::corner::{CornerMode, CornerRule};
use signex_types::pcb::{PcbBoard, Point, ViaType};
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use uuid::Uuid;

use super::route_page::facts::section_facts;
use super::router::rule_width;
use super::tests::{board_of, click, hover, live, run};
use super::{RouteField, RouteToggle};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::{Message, Signex};
use crate::panels::PanelMsg;
use crate::panels::route_page::{CornerStyle, RoutePageFacts, RoutePageMsg, RuleKind};

/// A footprint holding one round 1 mm top pad at (`x`, `y`) on `net`.
fn pad(n: u128, x: f64, y: f64, (net, name): (u32, &str)) -> serde_json::Value {
    json!({
        "uuid": Uuid::from_u128(0x100 + n), "reference": format!("P{n}"), "value": "",
        "footprint_id": "Pad", "layer": "TopCopper", "rotation": 0.0,
        "position": {"x": x, "y": y},
        "pads": [{
            "uuid": Uuid::from_u128(0x200 + n), "number": "1", "pad_type": "smd",
            "shape": "circle", "position": {"x": 0.0, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
            "drill": null, "layers": ["TopCopper"], "net": {"number": net, "name": name}
        }]
    })
}

const A: (u32, &str) = (1, "A");
const B: (u32, &str) = (2, "B");

/// Net A's pads at (0, 0) and (10, 0), net B's pad between them at (5, 0),
/// the pair USB_P / USB_N far off; a 0.5 mm grid, 0.25 mm tracks, a 0.2 mm
/// clearance.
fn app_with(dir: &Path) -> (Signex, PathBuf) {
    let board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2,
                  "via_diameter": 0.6, "via_drill": 0.3},
        "nets": [{"number": 1, "name": "A"}, {"number": 2, "name": "B"},
                 {"number": 3, "name": "USB_P"}, {"number": 4, "name": "USB_N"}],
        "footprints": [
            pad(1, 0.0, 0.0, A), pad(2, 10.0, 0.0, A), pad(3, 5.0, 0.0, B),
            pad(4, 0.0, 20.0, (3, "USB_P")), pad(5, 0.0, 22.0, (4, "USB_N")),
        ],
    }))
    .unwrap();
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn page(app: &mut Signex, msg: RoutePageMsg) {
    let msg = Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::RoutePage(msg)));
    let _ = app.update(msg);
}

fn facts(app: &Signex, path: &Path) -> RoutePageFacts {
    app.route_page_facts(path, board_of(app, path))
        .expect("the routing page while the route tool is armed")
}

/// The tracks a route left on the board, of net A.
fn net_a_tracks(app: &Signex, path: &Path) -> Vec<(Point, Point, f64)> {
    (board_of(app, path).segments.iter())
        .filter(|s| s.net == 1)
        .map(|s| (s.start, s.end, s.width))
        .collect()
}

/// The page replaces the Track form while Interactive Routing or the
/// diff-pair tool is armed, and only then.
#[test]
fn the_page_shows_for_the_route_tools_only() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    run(&mut app, "place_board_track");
    assert!(app.route_page_facts(&path, board_of(&app, &path)).is_none());
    for command in ["place_board_route", "place_board_diff_pair"] {
        run(&mut app, command);
        let f = facts(&app, &path);
        assert_eq!(f.is_pair_tool, command == "place_board_diff_pair");
        assert_eq!(f.layer, CopperLayer::Top);
    }
}

/// #3495 on the page: a fresh board routes 45°, and the page says so.
#[test]
fn the_default_corner_is_45_degrees() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    run(&mut app, "place_board_route");
    assert_eq!(facts(&app, &path).corner, CornerStyle::Angle45);
    assert_eq!(
        app.interaction_state.board_corner_rule(),
        CornerRule::BOARD_ROUTING_DEFAULT
    );
}

/// A corner picked on the page bends the next leg; an arc style changes
/// nothing yet.
#[test]
fn a_corner_set_from_the_page_bends_the_next_leg() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    run(&mut app, "place_board_route");
    click(&mut app, 0.0, 0.0);
    page(&mut app, RoutePageMsg::CornerPicked(CornerStyle::Arc90));
    assert_eq!(app.interaction_state.board_corner, None, "arcs wait");
    page(&mut app, RoutePageMsg::CornerPicked(CornerStyle::Ortho90));
    assert_eq!(
        app.interaction_state.board_corner_rule().mode,
        CornerMode::Ortho90
    );
    assert_eq!(facts(&app, &path).corner, CornerStyle::Ortho90);
    click(&mut app, 4.0, 3.0);
    let draft = (app.interaction_state.pcb_tool.as_ref())
        .and_then(|s| s.router.as_ref())
        .map(|r| r.draft.tracks.clone())
        .expect("a route is drawn");
    let corners: Vec<(Point, Point)> = draft.iter().map(|t| (t.start, t.end)).collect();
    assert_eq!(
        corners,
        [
            (Point::new(0.0, 0.0), Point::new(4.0, 0.0)),
            (Point::new(4.0, 0.0), Point::new(4.0, 3.0)),
        ],
        "a right angle, horizontal first"
    );
}

/// Ignore obstacles from the page: the next leg goes straight through net
/// B's pad and lands; the design rule check reports the crossing.
#[test]
fn ignore_obstacles_from_the_page_routes_through() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    let picked = RoutePageMsg::ConflictModePicked(RouteMode::IgnoreObstacles);
    run(&mut app, "place_board_route");
    page(&mut app, picked);
    assert_eq!(app.interaction_state.route_mode, RouteMode::IgnoreObstacles);
    click(&mut app, 0.0, 0.0);
    click(&mut app, 10.0, 0.0);
    click(&mut app, 10.0, 0.0);
    let tracks = net_a_tracks(&app, &path);
    assert_eq!(
        tracks,
        [(Point::new(0.0, 0.0), Point::new(10.0, 0.0), 0.25)],
        "straight through"
    );
    let board = board_of(&app, &path);
    let (rules, _) = app.board_design_rules(&path, board).unwrap();
    let report = signex_drc::run(board, &rules);
    let crossed = report.count(signex_drc::ViolationKind::Clearance)
        + report.count(signex_drc::ViolationKind::Short);
    assert!(crossed > 0, "the check flags it");
}

/// Stop at first obstacle from the page: the leg stops short of net B's
/// pad, and the route goes on from where it stopped.
#[test]
fn stop_at_first_obstacle_from_the_page_stops_the_leg_short() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _path) = app_with(dir.path());
    run(&mut app, "place_board_route");
    page(
        &mut app,
        RoutePageMsg::ConflictModePicked(RouteMode::StopAtObstacle),
    );
    click(&mut app, 0.0, 0.0);
    click(&mut app, 10.0, 0.0);
    let session = app.interaction_state.pcb_tool.as_ref().expect("armed");
    let end = *session.points.last().expect("a point");
    assert!(end.x > 2.0 && end.x < 4.5, "stopped short: {end:?}");
    assert_eq!(end.y, 0.0);
}

/// Automatically terminate routing: on, a leg that reaches a pad of the
/// net ends the route, which lands; off, the route stays drawn.
#[test]
fn terminate_at_pad_ends_the_route_on_a_pad_of_its_net() {
    for on in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = app_with(dir.path());
        let before = live(&app, &path);
        run(&mut app, "place_board_route");
        let toggle = RouteToggle::TerminateAtPad;
        page(&mut app, RoutePageMsg::ToggleSet { toggle, on });
        click(&mut app, 0.0, 0.0);
        click(&mut app, 0.0, 6.0);
        click(&mut app, 10.0, 6.0);
        click(&mut app, 10.0, 0.0);
        assert!(lands_on_pad_of(
            board_of(&app, &path),
            Point::new(10.0, 0.0),
            1
        ));
        let session = app.interaction_state.pcb_tool.as_ref().expect("armed");
        assert_eq!(session.tool, BoardPlaceTool::InteractiveRouting);
        if on {
            assert!(session.points.is_empty(), "the route ended");
            assert_ne!(live(&app, &path), before, "and landed");
        } else {
            assert!(!session.points.is_empty(), "the route goes on");
            assert_eq!(live(&app, &path), before, "nothing landed yet");
        }
    }
}

/// The rules list is the compiled rules': the width the router gives the
/// net, the via, and the clearance to every other net.
#[test]
fn the_rules_list_matches_the_compiled_rules() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    run(&mut app, "place_board_route");
    click(&mut app, 0.0, 0.0);
    let f = facts(&app, &path);
    let board = board_of(&app, &path);
    let (rules, classes) = app.board_design_rules(&path, board).unwrap();
    let style = app
        .interaction_state
        .pcb_tool
        .as_ref()
        .and_then(|s| s.route)
        .unwrap();
    let kinds: Vec<RuleKind> = f.rules.iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [RuleKind::Width, RuleKind::Via, RuleKind::Clearance]);
    let width = rule_width(board, &classes, &rules, &style);
    assert_eq!(f.rules[0].value, format!("{width:.3}"));
    assert_eq!(f.rules[1].value, "0.600 / 0.300");
    let clearance = pcb_geom::nm_to_mm(rules.net_pair_clearance(1, 0));
    assert_eq!(f.rules[2].value, format!("{clearance:.3}"));
    assert_eq!(f.width.value_mm, width);
    assert!(f.rules.iter().all(|r| r.override_mm.is_none()));
}

/// A Width typed on the page routes this route only: the next route takes
/// the rule's again, and the width is never saved.
#[test]
fn an_override_lasts_for_the_route_only_and_is_never_saved() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    run(&mut app, "place_board_route");
    let field = RouteField::Width;
    let text = "0.4".to_string();
    page(&mut app, RoutePageMsg::FieldTyped { field, text });
    page(&mut app, RoutePageMsg::FieldSubmitted(field));
    let f = facts(&app, &path);
    assert!(f.width.overridden);
    assert_eq!(f.width.value_mm, 0.4);
    assert_eq!(f.width.rule_mm, 0.25);
    assert_eq!(f.rules[0].override_mm, Some(0.4));
    click(&mut app, 0.0, 0.0);
    click(&mut app, 0.0, 4.0);
    click(&mut app, 0.0, 4.0);
    let widths: Vec<f64> = net_a_tracks(&app, &path).iter().map(|t| t.2).collect();
    assert!(
        !widths.is_empty() && widths.iter().all(|w| *w == 0.4),
        "{widths:?}"
    );
    assert_eq!(
        app.interaction_state.route_page.overrides.width_mm, None,
        "gone"
    );
    assert!(!facts(&app, &path).width.overridden);
    // The next route takes the rule's width.
    click(&mut app, 10.0, 0.0);
    click(&mut app, 10.0, 4.0);
    let draft = (app.interaction_state.pcb_tool.as_ref())
        .and_then(|s| s.router.as_ref())
        .map(|r| r.draft.tracks.clone())
        .unwrap_or_default();
    assert!(draft.iter().all(|t| t.width == 0.25), "{draft:?}");
    // Nothing of the override is in what the page saves.
    let saved = app
        .interaction_state
        .route_page
        .prefs(app.interaction_state.route_mode)
        .to_json()
        .to_string();
    assert!(
        !saved.contains("width") && !saved.contains("0.4"),
        "{saved}"
    );
}

/// A refused Width stays typed, marked, and changes nothing.
#[test]
fn a_width_that_is_not_a_length_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    run(&mut app, "place_board_route");
    let field = RouteField::Width;
    let text = "wide".to_string();
    page(&mut app, RoutePageMsg::FieldTyped { field, text });
    page(&mut app, RoutePageMsg::FieldSubmitted(field));
    let f = facts(&app, &path);
    assert_eq!(f.width.draft, Some(("wide".to_string(), true)));
    assert!(!f.width.overridden);
}

/// The side view drills the via style's span on the board's stack, with a
/// pad on every spanned layer, and its sizes are the fields', an override
/// included.
#[test]
fn the_side_view_follows_the_via_style_and_the_fields() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    let i18n = app.ui_state.i18n.clone();
    let board = board_of(&app, &path).clone();
    // The derived two-layer stack, through by default.
    let through = section_facts(&i18n, &board, None);
    assert_eq!(through.copper.len(), 2);
    assert_eq!(through.span, (0, 1));
    // A blind style on a four-layer stack spans L1 to L2 only.
    let mut four = board.clone();
    four.layers = ["TopCopper", "Inner1Copper", "Inner2Copper", "BottomCopper"]
        .iter()
        .enumerate()
        .map(|(id, name)| signex_types::pcb::LayerDef {
            id: id as u8,
            name: (*name).to_string(),
            layer_type: "signal".into(),
            display_name: String::new(),
        })
        .collect();
    four.thickness = 1.6;
    let inner = CopperLayer::Inner(InnerCopper::new(1).expect("inner 1"));
    let blind = ViaTypeDef {
        kind: ViaType::Blind,
        top: CopperLayer::Top,
        bottom: inner,
        span: (1, 2),
        diameter: 0.45,
        drill: 0.2,
        protection: Default::default(),
        stored: None,
    };
    let side = section_facts(&i18n, &four, Some(&blind));
    assert_eq!(side.copper.len(), 4);
    assert_eq!(side.span, (0, 1));
    assert!(side.depth_mm > 0.0 && side.depth_mm < side.stack_mm);
    let full = section_facts(&i18n, &four, None);
    assert_eq!(full.span, (0, 3));
    assert!(
        (full.depth_mm - full.stack_mm).abs() < 0.2,
        "copper to copper"
    );

    // The fields: the rule's via, then an override, both drawn.
    run(&mut app, "place_board_route");
    assert_eq!(facts(&app, &path).via_diameter.value_mm, 0.6);
    let field = RouteField::ViaDiameter;
    page(
        &mut app,
        RoutePageMsg::FieldTyped {
            field,
            text: "0.7".into(),
        },
    );
    page(&mut app, RoutePageMsg::FieldSubmitted(field));
    let f = facts(&app, &path);
    assert_eq!(f.via_diameter.value_mm, 0.7);
    assert_eq!(f.via_diameter.rule_mm, 0.6);
    let side = crate::kit::section_geometry(&crate::kit::ViaSectionSpec {
        copper: Vec::new(),
        span: f.section.span,
        bare_rows: Vec::new(),
        bare_label: None,
        protection: None,
        diameter_mm: f.via_diameter.value_mm,
        row_diameters_mm: None,
        hole_mm: f.via_hole.value_mm,
        is_micro: f.section.is_micro,
        is_pair: f.is_pair_tool,
        read_only: false,
        diameter_label: signex_i18n::UserText::new("d").into(),
        hole_label: signex_i18n::UserText::new("h").into(),
        depth_label: signex_i18n::UserText::new("x").into(),
        caption: signex_i18n::UserText::new("c").into(),
        links: Default::default(),
    });
    let ratio = f64::from(side.pad_half / side.hole_half);
    assert!((ratio - 0.7 / 0.3).abs() < 1e-3, "{ratio}");
}

/// The single route tool on one half of a pair shows the notice; Route as
/// pair switches to the diff-pair tool and starts the pair route there.
#[test]
fn one_half_of_a_pair_offers_route_as_pair() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    run(&mut app, "place_board_route");
    click(&mut app, 0.0, 0.0);
    assert_eq!(facts(&app, &path).half_of_pair, None, "net A is no pair");
    run(&mut app, "place_board_route");
    hover(&mut app, 0.0, 20.0);
    click(&mut app, 0.0, 20.0);
    let f = facts(&app, &path);
    assert_eq!(f.half_of_pair.as_deref(), Some("USB"));
    assert!(
        f.rules
            .iter()
            .any(|r| r.kind == RuleKind::PairGap && r.is_context)
    );
    page(&mut app, RoutePageMsg::RouteAsPairPressed);
    let session = app.interaction_state.pcb_tool.as_ref().expect("armed");
    assert_eq!(session.tool, BoardPlaceTool::DiffPairRouting);
    let bus = session.router.as_ref().and_then(|r| r.bus.as_ref());
    let nets: Vec<u32> = bus
        .map(|b| b.members.iter().map(|m| m.net).collect())
        .unwrap_or_default();
    assert_eq!(nets, [3, 4], "the pair route started");
    let f = facts(&app, &path);
    assert!(f.is_pair_tool);
    assert_eq!(f.half_of_pair, None);
    assert!(f.gap.is_some(), "the pair has a Gap");
}

/// The switches and the mode go to the app's own prefs store once, and a
/// launch from that file starts with them; Hide is kept too.
#[test]
fn the_page_settings_survive_a_launch() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _path) = app_with(dir.path());
    run(&mut app, "place_board_route");
    let toggle = RouteToggle::TerminateAtPad;
    page(&mut app, RoutePageMsg::ToggleSet { toggle, on: false });
    page(&mut app, RoutePageMsg::PreviewHiddenToggled);
    let picked = RoutePageMsg::ConflictModePicked(RouteMode::StopAtObstacle);
    let msg = Message::Dock(crate::dock::DockMessage::Panel(PanelMsg::RoutePage(picked)));
    let task = app.update(msg);
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the pick and its save settle");
    // Shift+L flips the gauge through its command, saved the same way.
    let task = app.update(Message::Pcb(crate::app::PcbMsg::RouteToggleFlipped(
        RouteToggle::LengthGauge,
    )));
    crate::task_driver::TaskDriver::new()
        .settle(&mut app, task)
        .expect("the flip and its save settle");
    assert_eq!(app.save_board_corner().units(), 0, "nothing more owed");
    let store = app
        .interaction_state
        .board_corner_store
        .path()
        .to_path_buf();
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&store).unwrap()).unwrap();
    let (next, _boot) = crate::app::Signex::new_boxed_from(
        Some(&json),
        signex_commands::admission::ConfineRule::desktop(),
    );
    let interaction = &next.interaction_state;
    assert_eq!(interaction.route_mode, RouteMode::StopAtObstacle);
    assert!(
        !interaction.route_page.toggles.terminate_at_pad,
        "the saved OFF wins over the default"
    );
    assert!(!interaction.route_page.toggles.length_gauge, "flipped off");
    assert!(interaction.route_page.preview_hidden);
    assert_eq!(interaction.route_page.overrides, Default::default());
}

/// Caner's mockup approval (2026-12-03): a fresh profile ends a route on a
/// pad of its net without a second click; a saved OFF survives a relaunch,
/// and a launch with no saved choice terminates again.
#[test]
fn a_fresh_profile_terminates_at_a_pad_and_a_saved_off_survives_a_relaunch() {
    let (fresh, _boot) = crate::app::Signex::new_boxed_from(
        Some(&json!({})),
        signex_commands::admission::ConfineRule::desktop(),
    );
    assert!(fresh.interaction_state.route_page.toggles.terminate_at_pad);

    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path());
    assert!(app.interaction_state.route_page.toggles.terminate_at_pad);
    let before = live(&app, &path);
    run(&mut app, "place_board_route");
    click(&mut app, 0.0, 0.0);
    click(&mut app, 0.0, 6.0);
    click(&mut app, 10.0, 6.0);
    click(&mut app, 10.0, 0.0);
    let session = app.interaction_state.pcb_tool.as_ref().expect("armed");
    assert!(session.points.is_empty(), "the route ended at the pad");
    assert_ne!(live(&app, &path), before, "and landed");

    let saved_off = json!({"interactive_routing": {"terminate_at_pad": false}});
    let (next, _boot) = crate::app::Signex::new_boxed_from(
        Some(&saved_off),
        signex_commands::admission::ConfineRule::desktop(),
    );
    let toggles = next.interaction_state.route_page.toggles;
    assert!(!toggles.terminate_at_pad, "the saved OFF survives");
    assert!(
        toggles.length_gauge,
        "the other switches keep their default"
    );
}

//! #3498 — gloss while routing through the app: a clicked route's drawn
//! gloss is what lands, in the route's undo step; a board changed under a
//! drawn gloss lands the route unglossed and says so; the efforts are read
//! when the route lands and a saved Off wins; a route with no drawn copy
//! (Quick Route, the operand forms) is glossed when it lands; Track never
//! glosses; the operand forms read only their own operands, and
//! `route_options` does not set gloss.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::pcb::draw::place_via;
use signex_engine::pcb::route::GlossEffort;
use signex_i18n::RenderTranslatable as _;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::tests::{board_of, click, escape, grid_only, live, run, undo};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

/// A footprint holding one round 1 mm top pad at (`x`, `y`) on net A.
fn pad(n: u128, x: f64, y: f64) -> Value {
    json!({
        "uuid": Uuid::from_u128(0x100 + n), "reference": format!("P{n}"), "value": "",
        "footprint_id": "Pad", "layer": "TopCopper", "rotation": 0.0,
        "position": {"x": x, "y": y},
        "pads": [{
            "uuid": Uuid::from_u128(0x200 + n), "number": "1", "pad_type": "smd",
            "shape": "circle", "position": {"x": 0.0, "y": 0.0}, "size": {"x": 1.0, "y": 1.0},
            "drill": null, "layers": ["TopCopper"], "net": {"number": 1, "name": "A"}
        }]
    })
}

/// Net A's pads at (0, 0) and (5, 5) on a board file named `name`; the
/// routes here end with Esc.
fn app_with(dir: &Path, name: &str) -> (Signex, PathBuf) {
    app_with_nets(dir, name, json!([{"number": 1, "name": "A"}]))
}

/// [`app_with`] with the board's nets `nets`.
fn app_with_nets(dir: &Path, name: &str, nets: Value) -> (Signex, PathBuf) {
    let board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": nets,
        "footprints": [pad(1, 0.0, 0.0), pad(2, 5.0, 5.0)]
    }))
    .unwrap();
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some(name.into());
    let path = dir.join(name);
    app.open_pcb_tab(path.clone(), "board".into(), board);
    app.interaction_state.route_page.toggles.terminate_at_pad = false;
    (app, path)
}

/// Route pad 1 right to (5, 0), then up to pad 2, with `command`; not
/// ended yet.
fn route_bent(app: &mut Signex, command: &str) {
    run(app, command);
    click(app, 0.0, 0.0);
    click(app, 5.0, 0.0);
    click(app, 5.0, 5.0);
}

/// The board's tracks as (start, end).
fn tracks(app: &Signex, path: &Path) -> Vec<(Point, Point)> {
    (board_of(app, path).segments.iter())
        .map(|s| (s.start, s.end))
        .collect()
}

const DIAGONAL: (Point, Point) = (Point::new(0.0, 0.0), Point::new(5.0, 5.0));

/// The cached glossed copy of the route being drawn.
fn drawn(app: &Signex) -> Option<Vec<(Point, Point)>> {
    let session = app.interaction_state.pcb_tool.as_ref()?;
    let drawn = session.router.as_ref()?.gloss.drawn()?;
    Some(drawn.tracks.iter().map(|t| (t.start, t.end)).collect())
}

/// Review note 2: each track's rule is kept by its uuid, so a click that
/// lays several legs, or a leg split into pieces, records every track;
/// the rule a route started with stays frozen.
#[test]
fn each_track_records_the_rule_it_was_laid_with() {
    use signex_engine::pcb::route::RoutedLeg;
    use signex_types::corner::CornerMode;
    let piece = |n: u128| signex_types::pcb::Segment {
        uuid: Uuid::from_u128(n),
        start: Point::new(0.0, 0.0),
        end: Point::new(1.0, 0.0),
        width: 0.25,
        layer: "TopCopper".into(),
        net: 1,
        locked: false,
        attributes: Default::default(),
        unknown_columns: Default::default(),
    };
    let mut state = super::route_gloss::RouteGlossState::default();
    let first = RoutedLeg {
        tracks: vec![piece(1), piece(2), piece(3)],
        ..RoutedLeg::default()
    };
    state.record(&first, CornerMode::Angle45End);
    let second = RoutedLeg {
        tracks: vec![piece(4)],
        ..RoutedLeg::default()
    };
    state.record(&second, CornerMode::Ortho90);
    assert_eq!(state.frozen, Some(CornerMode::Angle45End));
    assert_eq!(state.laid.len(), 4);
    assert_eq!(
        state.laid.get(&Uuid::from_u128(4)),
        Some(&CornerMode::Ortho90)
    );
}

#[test]
fn the_drawn_gloss_is_what_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-a.snxpcb");
    assert_eq!(
        app.interaction_state.route_page.gloss.route,
        GlossEffort::Weak,
        "Weak by default"
    );
    route_bent(&mut app, "place_board_route");
    let drawn = drawn(&app).expect("the bend is drawn glossed");
    assert_eq!(drawn, [DIAGONAL]);
    escape(&mut app);
    assert_eq!(tracks(&app, &path), drawn);
}

#[test]
fn undo_restores_route_and_gloss_in_one_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-b.snxpcb");
    let before = live(&app, &path);
    route_bent(&mut app, "place_board_route");
    escape(&mut app);
    assert_eq!(tracks(&app, &path), [DIAGONAL]);
    undo(&mut app);
    assert_eq!(live(&app, &path), before);
}

/// Review note 3: the drawn copy is dropped only by a click or the end of
/// the route, never by a board change; then Decision 5 lands the route
/// unglossed and says so.
#[test]
fn a_board_changed_under_the_route_lands_unglossed_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let name = "gloss-3498-changed.snxpcb";
    let (mut app, path) = app_with(dir.path(), name);
    route_bent(&mut app, "place_board_route");
    let far = place_via(
        board_of(&app, &path),
        Uuid::from_u128(77),
        Point::new(30.0, 30.0),
    );
    app.execute_board_commands(&path, vec![far], None)
        .expect("an edit under the route");
    assert!(
        drawn(&app).is_some(),
        "the board change keeps the drawn copy"
    );
    let _ = crate::diagnostics::init_logging();
    let line = format!("{name}: the board changed under the route");
    let said = |needle: &str| {
        crate::diagnostics::recent_entries()
            .into_iter()
            .map(|e| e.message.replace(['\u{2068}', '\u{2069}'], ""))
            .filter(|m| m.contains(needle))
            .count()
    };
    let before = said(&line);
    escape(&mut app);
    assert_eq!(tracks(&app, &path).len(), 2, "unglossed");
    assert_eq!(said(&line), before + 1);
}

#[test]
fn a_saved_off_wins() {
    let saved = json!({"interactive_routing": {"gloss_route": "off"}});
    let (next, _boot) = Signex::new_boxed_from(Some(&saved));
    assert_eq!(
        next.interaction_state.route_page.gloss.route,
        GlossEffort::Off
    );

    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-c.snxpcb");
    app.interaction_state.route_page.gloss.route = GlossEffort::Off;
    route_bent(&mut app, "place_board_route");
    escape(&mut app);
    assert_eq!(tracks(&app, &path).len(), 2);
}

/// The efforts are read when the route lands: Off set after the clicks
/// lands the route unglossed, though a glossed copy was drawn.
#[test]
fn effort_is_read_at_land() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-d.snxpcb");
    route_bent(&mut app, "place_board_route");
    assert!(drawn(&app).is_some());
    app.interaction_state.route_page.gloss.route = GlossEffort::Off;
    escape(&mut app);
    assert_eq!(tracks(&app, &path).len(), 2);
}

/// Review B: Quick Route has no drawn copy; it is glossed when it lands,
/// with no "board changed" line. Its one click lays a straight leg then a
/// 45° one (the board's 45° end), whose joined chord is at neither angle:
/// only Strong cuts it (Weak rightly cannot), so Strong is asked. The
/// clicks land on the grid, not snapped to a pad's edge, so the bend is in
/// free space.
#[test]
fn a_glossed_quick_route_click_lands_glossed() {
    let dir = tempfile::tempdir().unwrap();
    let name = "gloss-3498-quick.snxpcb";
    let (mut app, path) = app_with(dir.path(), name);
    grid_only(&mut app);
    app.interaction_state.route_page.gloss.route = GlossEffort::Strong;
    let _ = crate::diagnostics::init_logging();
    let mark = crate::diagnostics::newest_entry_id();
    run(&mut app, "place_board_quick_route");
    click(&mut app, 0.0, 0.0);
    click(&mut app, 8.0, 5.0);
    let landed = tracks(&app, &path);
    assert_eq!(
        landed,
        [(Point::new(0.0, 0.0), Point::new(8.0, 5.0))],
        "the two legs glossed into one"
    );
    // Only this board's line: other tests in the process drop a gloss on purpose.
    let line = format!("{name}: the board changed under the route");
    let changed = crate::diagnostics::entries_since(mark)
        .entries
        .into_iter()
        .map(|e| e.message.replace(['\u{2068}', '\u{2069}'], ""))
        .filter(|m| m.contains(&line))
        .count();
    assert_eq!(changed, 0);
}

/// Review (extends Decision 4): a route of one net of a differential pair
/// is not glossed, even by single-track Interactive Routing.
#[test]
fn a_route_of_one_net_of_a_pair_is_not_glossed() {
    let dir = tempfile::tempdir().unwrap();
    let pair = json!([{"number": 1, "name": "USB_P"}, {"number": 2, "name": "USB_N"}]);
    let (mut app, path) = app_with_nets(dir.path(), "gloss-pair.snxpcb", pair);
    app.interaction_state.route_page.gloss.route = GlossEffort::Strong;
    route_bent(&mut app, "place_board_route");
    assert!(drawn(&app).is_none(), "no glossed copy is drawn");
    escape(&mut app);
    assert_eq!(tracks(&app, &path).len(), 2);
}

/// Pick `effort` for the route's own tracks on the routing page.
fn pick_route_effort(app: &mut Signex, effort: GlossEffort) {
    let picked = crate::panels::route_page::RoutePageMsg::GlossPicked {
        pushed: false,
        effort,
    };
    let _ = app.handle_route_page(&picked);
}

/// #3547 item 2: an effort picked mid-route draws the gloss again at once,
/// so the gloss drawn is the one that lands. Off picked after a drawn
/// gloss takes the drawn copy away and lands unglossed; Weak picked after
/// a route drawn with Off draws the diagonal, and it lands.
#[test]
fn an_effort_picked_mid_route_is_drawn_and_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-3547-off.snxpcb");
    route_bent(&mut app, "place_board_route");
    assert_eq!(drawn(&app), Some(vec![DIAGONAL]));
    pick_route_effort(&mut app, GlossEffort::Off);
    assert_eq!(drawn(&app), None, "Off draws no glossed copy");
    escape(&mut app);
    assert_eq!(tracks(&app, &path).len(), 2, "lands unglossed, as drawn");

    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-3547-weak.snxpcb");
    app.interaction_state.route_page.gloss.route = GlossEffort::Off;
    route_bent(&mut app, "place_board_route");
    assert_eq!(drawn(&app), None);
    pick_route_effort(&mut app, GlossEffort::Weak);
    assert_eq!(drawn(&app), Some(vec![DIAGONAL]), "Weak is drawn at once");
    escape(&mut app);
    assert_eq!(tracks(&app, &path), [DIAGONAL]);
}

/// #3547 review: an effort picked after the board changed under the route
/// does not make the gloss fresh. The route still lands unglossed and
/// Messages says why (Decision 5), also when Off came between.
#[test]
fn an_effort_picked_after_a_board_change_keeps_decision_5() {
    let _ = crate::diagnostics::init_logging();
    let said = |needle: &str| {
        crate::diagnostics::recent_entries()
            .into_iter()
            .map(|e| e.message.replace(['\u{2068}', '\u{2069}'], ""))
            .filter(|m| m.contains(needle))
            .count()
    };
    let orders: [&[GlossEffort]; 2] =
        [&[GlossEffort::Weak], &[GlossEffort::Off, GlossEffort::Weak]];
    for (n, picks) in orders.into_iter().enumerate() {
        let dir = tempfile::tempdir().unwrap();
        let name = format!("gloss-3547-stale-{n}.snxpcb");
        let (mut app, path) = app_with(dir.path(), &name);
        route_bent(&mut app, "place_board_route");
        let far = place_via(
            board_of(&app, &path),
            Uuid::from_u128(77),
            Point::new(30.0, 30.0),
        );
        app.execute_board_commands(&path, vec![far], None)
            .expect("an edit under the route");
        for effort in picks {
            pick_route_effort(&mut app, *effort);
        }
        let line = format!("{name}: the board changed under the route");
        let before = said(&line);
        escape(&mut app);
        assert_eq!(tracks(&app, &path).len(), 2, "{picks:?}: unglossed");
        assert_eq!(said(&line), before + 1, "{picks:?}: Messages says why");
    }
}

/// #3573 (#3547 nit 13): a straight route has no corner, so its Weak gloss
/// draws nothing. A board change under it lands the route as drawn, with
/// no "landed without gloss" line: nothing drawn was dropped.
#[test]
fn a_board_change_under_a_gloss_that_drew_nothing_says_nothing() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let name = "gloss-3573-nothing-drawn.snxpcb";
    let (mut app, path) = app_with(dir.path(), name);
    run(&mut app, "place_board_route");
    click(&mut app, 0.0, 0.0);
    click(&mut app, 5.0, 0.0);
    let session = app.interaction_state.pcb_tool.as_ref().unwrap();
    let cache = session.router.as_ref().unwrap().gloss.cache.as_ref();
    assert!(cache.is_some(), "the gloss ran after the click");
    assert_eq!(drawn(&app), None, "and drew nothing");
    let far = place_via(
        board_of(&app, &path),
        Uuid::from_u128(77),
        Point::new(30.0, 30.0),
    );
    app.execute_board_commands(&path, vec![far], None)
        .expect("an edit under the route");
    let line = format!("{name}: the board changed under the route");
    let said = || {
        crate::diagnostics::recent_entries()
            .into_iter()
            .map(|e| e.message.replace(['\u{2068}', '\u{2069}'], ""))
            .filter(|m| m.contains(&line))
            .count()
    };
    let before = said();
    escape(&mut app);
    assert_eq!(tracks(&app, &path).len(), 1, "landed as drawn");
    assert_eq!(said(), before, "no line for a gloss that drew nothing");
}

#[test]
fn a_clicked_track_never_glosses() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-e.snxpcb");
    app.interaction_state.route_page.gloss.route = GlossEffort::Strong;
    route_bent(&mut app, "place_board_track");
    escape(&mut app);
    assert_eq!(tracks(&app, &path).len(), 2);
}

fn headless(app: &mut Signex, id: &str, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new(id).unwrap();
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

/// The operands of the bent route from pad 1 to pad 2.
fn bent(path: &Path, extra: &[&str]) -> Vec<String> {
    let mut operands = vec![
        format!("document={}", path.display()),
        "start=P1.1".to_string(),
        "through=5,0".to_string(),
        "end=P2.1".to_string(),
    ];
    operands.extend(extra.iter().map(|s| s.to_string()));
    operands
}

/// Review B and D2: the operand form glosses only when asked (its default
/// is off, the person's Weak is never read), and then lands glossed with
/// no drawn copy and no "board changed" line.
#[test]
fn place_board_route_with_gloss_route_weak_lands_glossed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-f.snxpcb");
    let plain = answered(headless(&mut app, "place_board_route", &bent(&path, &[])));
    assert_eq!(plain["glossed"], json!([]));
    assert_eq!(
        tracks(&app, &path).len(),
        2,
        "the person's Weak is not read"
    );
    undo(&mut app);
    let asked = bent(&path, &["gloss_route=weak"]);
    let glossed = answered(headless(&mut app, "place_board_route", &asked));
    assert_eq!(glossed["glossed"].as_array().map(Vec::len), Some(1));
    assert_eq!(tracks(&app, &path), [DIAGONAL]);
}

/// #3547 decision 6: a route of one net of a pair asked to gloss answers
/// why nothing was glossed (`gloss_skipped: "pair"`); a route the gloss
/// ran on, or one not asked to gloss, has no such field.
#[test]
fn a_pair_route_answers_why_it_was_not_glossed() {
    let dir = tempfile::tempdir().unwrap();
    let pair = json!([{"number": 1, "name": "USB_P"}, {"number": 2, "name": "USB_N"}]);
    let (mut app, path) = app_with_nets(dir.path(), "gloss-3547-skip.snxpcb", pair);
    let asked = bent(&path, &["gloss_pushed=weak"]);
    let skipped = answered(headless(&mut app, "place_board_route", &asked));
    assert_eq!(skipped["gloss_skipped"], json!("pair"));
    assert_eq!(skipped["glossed"], json!([]));
    undo(&mut app);
    let plain = answered(headless(&mut app, "place_board_route", &bent(&path, &[])));
    assert!(plain.get("gloss_skipped").is_none(), "not asked to gloss");

    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-3547-ran.snxpcb");
    let asked = bent(&path, &["gloss_route=weak"]);
    let glossed = answered(headless(&mut app, "place_board_route", &asked));
    assert_eq!(glossed["glossed"].as_array().map(Vec::len), Some(1));
    assert!(glossed.get("gloss_skipped").is_none(), "the gloss ran");
}

/// Track's operand form refuses a gloss operand with the reason.
#[test]
fn place_board_track_refuses_gloss() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-g.snxpcb");
    match headless(
        &mut app,
        "place_board_track",
        &bent(&path, &["gloss_route=weak"]),
    ) {
        CommandOutcome::Disabled { reason } => {
            assert!(reason.render_en_us().contains("Track does not gloss"));
        }
        other => panic!("not refused: {other:?}"),
    }
    assert!(tracks(&app, &path).is_empty());
}

/// #3573 (#3547 nit 16): Track refuses `gloss_pushed` as it does
/// `gloss_route`, and a gloss token that is not off, weak or strong is
/// refused with the operand it came in, nothing placed either way.
#[test]
fn a_bad_gloss_token_or_gloss_pushed_on_track_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-3573-refused.snxpcb");
    let refusals = [
        (
            "place_board_track",
            "gloss_pushed=weak",
            "Track does not gloss",
        ),
        (
            "place_board_route",
            "gloss_route=sideways",
            "`gloss_route` is off, weak or strong",
        ),
        (
            "place_board_route",
            "gloss_pushed=sideways",
            "`gloss_pushed` is off, weak or strong",
        ),
    ];
    for (command, operand, why) in refusals {
        match headless(&mut app, command, &bent(&path, &[operand])) {
            CommandOutcome::Disabled { reason } => {
                let reason = reason.render_en_us().replace(['\u{2068}', '\u{2069}'], "");
                assert!(reason.contains(why), "{operand}: {reason}");
            }
            other => panic!("{operand} not refused: {other:?}"),
        }
        assert!(tracks(&app, &path).is_empty(), "{operand}");
    }
}

/// `route_options` cannot set gloss: refused with the reason; its answer
/// reports the person's efforts.
#[test]
fn route_options_refuses_gloss() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), "gloss-h.snxpcb");
    let document = format!("document={}", path.display());
    let refused = headless(
        &mut app,
        "route_options",
        &[document.clone(), "gloss_route=strong".into()],
    );
    match refused {
        CommandOutcome::Disabled { reason } => {
            assert!(reason.render_en_us().contains("Properties setting"));
        }
        other => panic!("not refused: {other:?}"),
    }
    assert_eq!(
        app.interaction_state.route_page.gloss.route,
        GlossEffort::Weak
    );
    let answer = answered(headless(&mut app, "route_options", &[document]));
    assert_eq!(answer["gloss"]["route"], json!("weak"));
}

fn net_a_track(n: u128, a: (f64, f64), b: (f64, f64)) -> Value {
    json!({"uuid": Uuid::from_u128(n), "start": {"x": a.0, "y": a.1},
           "end": {"x": b.0, "y": b.1}, "width": 0.25, "layer": "TopCopper", "net": 1})
}

/// Net A's pads at (0, 0) and (5, 5) on a board with a chamfered corner,
/// the edge x - y = 6.5 from (4.5, -2) to (9, 2.5). A net A pour strip
/// runs along it, 1.2 mm deep, so it reaches the corner at (5, 0), 1.06 mm
/// from the edge, but not the diagonal from pad to pad, 4.6 mm from it. A
/// stub inside the strip touches no track of the route.
fn chamfered_strip_board() -> PcbBoard {
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [{"number": 1, "name": "A"}],
        "outline": [{"x": -3.0, "y": -2.0}, {"x": 4.5, "y": -2.0},
                    {"x": 9.0, "y": 2.5}, {"x": 9.0, "y": 9.0},
                    {"x": -3.0, "y": 9.0}],
        "footprints": [pad(1, 0.0, 0.0), pad(2, 5.0, 5.0)],
        "segments": [net_a_track(20, (7.3, 1.5), (7.7, 1.9))],
        "zones": [{"uuid": Uuid::from_u128(40), "net": 1, "net_name": "A",
                   "layer": "TopCopper", "fill_type": "pour",
                   "outline": [{"x": 4.5, "y": -2.0}, {"x": 9.0, "y": 2.5},
                               {"x": 8.15, "y": 3.35}, {"x": 3.65, "y": -1.15}]}]
    }))
    .expect("a board")
}

/// #4382: route gloss reads the pours as the board fills them. The bend
/// from pad 1 right to (5, 0) and up to pad 2 is cut into one diagonal.
/// With no edge rule the strip joins the stub to the corner before the
/// gloss and not after, so the islands differ and the gloss is refused.
/// With a 1.5 mm edge rule the strip fills to nothing, the stub is loose
/// before and after, and the gloss lands.
#[test]
fn route_gloss_reads_the_pours_with_the_rules_edge_gap() {
    let board = chamfered_strip_board();
    let draft = signex_engine::pcb::route::RouteDraft {
        tracks: vec![
            serde_json::from_value(net_a_track(100, (0.0, 0.0), (5.0, 0.0))).unwrap(),
            serde_json::from_value(net_a_track(101, (5.0, 0.0), (5.0, 5.0))).unwrap(),
        ],
        ..Default::default()
    };
    let glossed = |rules: &signex_drc::DrcRules| {
        let laid = std::collections::BTreeMap::new();
        let inputs = super::route_gloss::GlossInputs {
            board: &board,
            rules,
            classes: &[],
            efforts: signex_engine::pcb::route::RouteGloss {
                route: GlossEffort::Weak,
                pushed: GlossEffort::Off,
            },
            frozen: signex_types::corner::CornerMode::Angle45End,
            laid: &laid,
            pinned: Vec::new(),
        };
        super::route_gloss::checked_route_gloss(&inputs, &draft)
    };
    let plain = signex_drc::DrcRules::for_board(&board, &[]).unwrap();
    assert!(
        glossed(&plain).is_none(),
        "no edge rule: the gloss would cut the stub off the strip"
    );
    let rule = signex_drc::UserRule {
        name: "edge".into(),
        severity: signex_types::violation::Severity::Error,
        message: None,
        nets: signex_drc::NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![signex_drc::Limit::MinEdgeClearance(1_500_000)],
    };
    let ruled = signex_drc::DrcRules::for_board(&board, &[])
        .unwrap()
        .with_user_rules(&board, &[], vec![rule]);
    assert!(
        glossed(&ruled).is_some(),
        "1.5 mm from the edge takes the strip: the stub is loose either way"
    );
}

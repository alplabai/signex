//! #3497 — the conflict modes the Interactive Routing page adds: Ignore
//! obstacles lays the corner rule's legs through other nets' copper and the
//! design rule check flags it; Stop at first obstacle lays them up to the
//! last clear point. Also the mode cycle and the pad a route terminates on.

use pcb_geom::CopperItem;
use signex_drc::{DrcRules, ViolationKind};
use signex_types::corner::CornerRule;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::tests::{A, B, board, pad, request};
use super::*;
use crate::pcb::BoardEngine;

/// Net A's pads at the ends, net B's pad in the middle of the straight way.
fn blocked_board() -> PcbBoard {
    board(
        vec![
            pad(1, 0.0, 0.0, A),
            pad(2, 10.0, 0.0, A),
            pad(3, 5.0, 0.0, B),
        ],
        Vec::new(),
    )
}

fn leg_in(
    board: &PcbBoard,
    mode: RouteMode,
    from: (f64, f64),
    to: (f64, f64),
) -> Result<RoutedLeg, RouteRefusal> {
    let rules = DrcRules::for_board(board, &[]).unwrap();
    let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
    let route = RouteRules {
        clearance: &clearance,
        reach: rules.widest_clearance(),
        corner: CornerRule::default(),
        mode,
        grid_mm: 0.5,
        budget: SEARCH_BUDGET,
    };
    route_leg(
        board,
        &RouteDraft::default(),
        request(from, to),
        &route,
        Uuid::now_v7,
    )
}

#[test]
fn ignore_obstacles_routes_straight_through_and_the_rule_check_flags_it() {
    let board = blocked_board();
    let leg =
        leg_in(&board, RouteMode::IgnoreObstacles, (0.0, 0.0), (10.0, 0.0)).expect("laid through");
    assert_eq!(leg.tracks.len(), 1, "one straight leg: {:?}", leg.tracks);
    assert_eq!(leg.tracks[0].start, Point::new(0.0, 0.0));
    assert_eq!(leg.tracks[0].end, Point::new(10.0, 0.0));
    assert!(leg.through_obstacles);
    assert_eq!(leg.stopped_at, None);

    let mut draft = RouteDraft::default();
    draft.add(leg);
    assert!(draft.through_obstacles);
    let rules = DrcRules::for_board(&board, &[]).unwrap();
    let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
    // It still lands: the crossing is the check's to report.
    assert_eq!(
        draft_fits(&board, &draft, &clearance, rules.widest_clearance()),
        Ok(())
    );
    let mut engine = BoardEngine::new(board.clone(), 1);
    engine.execute_batch(draft.commands()).expect("it lands");
    let report = signex_drc::run(engine.board(), &rules);
    let crossings = report.count(ViolationKind::Clearance) + report.count(ViolationKind::Short);
    assert!(crossings > 0, "the check flags it: {:?}", report.violations);
}

#[test]
fn stop_at_first_obstacle_stops_short_and_keeps_the_clearance() {
    let board = blocked_board();
    let leg = leg_in(&board, RouteMode::StopAtObstacle, (0.0, 0.0), (10.0, 0.0))
        .expect("a leg up to the obstacle");
    let end = leg.tracks.last().map(|t| t.end).expect("a track");
    assert_eq!(leg.stopped_at, Some(end));
    // Net B's pad edge is at 4.5; the track (0.125 half width) keeps 0.2.
    assert!(end.x > 3.0 && end.x <= 4.175 + 1e-9, "stopped at {end:?}");
    assert_eq!(end.y, 0.0);
    assert!(!leg.through_obstacles);
    let mut draft = RouteDraft::default();
    draft.add(leg);
    let rules = DrcRules::for_board(&board, &[]).unwrap();
    let clearance = |a: &CopperItem, b: &CopperItem| rules.clearance_between(a, b);
    assert_eq!(
        draft_fits(&board, &draft, &clearance, rules.widest_clearance()),
        Ok(())
    );
    // The net is left open where it stopped; nothing is crossed.
    let mut engine = BoardEngine::new(board.clone(), 1);
    engine.execute_batch(draft.commands()).expect("it lands");
    let report = signex_drc::run(engine.board(), &rules);
    assert_eq!(report.count(ViolationKind::Clearance), 0);
    assert_eq!(report.count(ViolationKind::Short), 0);
}

#[test]
fn a_clear_leg_lands_in_every_mode_as_it_would_walking_around() {
    let board = blocked_board();
    for mode in RouteMode::ALL {
        let leg = leg_in(&board, mode, (0.0, 0.0), (0.0, 6.0)).expect("clear");
        let mut draft = RouteDraft::default();
        draft.add(leg);
        let rules = DrcRules::for_board(&board, &[]).unwrap();
        let routed = land_and_check_open(&board, &draft, &rules);
        assert_eq!(routed.segments.len(), 1, "{mode:?}");
    }
}

/// Land `draft` and check it crosses nothing; the net may stay open.
fn land_and_check_open(board: &PcbBoard, draft: &RouteDraft, rules: &DrcRules) -> PcbBoard {
    let mut engine = BoardEngine::new(board.clone(), 1);
    engine.execute_batch(draft.commands()).expect("it lands");
    let report = signex_drc::run(engine.board(), rules);
    assert_eq!(report.count(ViolationKind::Clearance), 0);
    assert_eq!(report.count(ViolationKind::Short), 0);
    engine.board().clone()
}

#[test]
fn stop_at_first_obstacle_reaches_a_clear_point_and_refuses_a_blocked_start() {
    let board = blocked_board();
    let leg = leg_in(&board, RouteMode::StopAtObstacle, (0.0, 0.0), (0.0, 6.0))
        .expect("nothing in the way");
    assert_eq!(leg.stopped_at, None);
    assert_eq!(leg.tracks.last().map(|t| t.end), Some(Point::new(0.0, 6.0)));
    // Starting inside net B's clearance, not one step is clear.
    let refused = leg_in(&board, RouteMode::StopAtObstacle, (4.3, 0.0), (10.0, 0.0));
    assert_eq!(refused, Err(RouteRefusal::Blocked));
}

/// The cycle the Shift+W key steps runs through every mode once, in the
/// order Properties lists them, from Walk around to Push first (#2389).
#[test]
fn the_conflict_modes_cycle_in_list_order() {
    assert_eq!(RouteMode::default(), RouteMode::Walkaround);
    assert_eq!(RouteMode::Walkaround.next(), RouteMode::Shove);
    for (i, mode) in RouteMode::ALL.into_iter().enumerate() {
        assert_eq!(mode.next(), RouteMode::ALL[(i + 1) % RouteMode::ALL.len()]);
    }
    let mut mode = RouteMode::Walkaround;
    for _ in 0..RouteMode::ALL.len() {
        mode = mode.next();
    }
    assert_eq!(mode, RouteMode::Walkaround);
}

#[test]
fn a_route_lands_on_a_pad_of_its_net_only() {
    let board = blocked_board();
    assert!(lands_on_pad_of(&board, Point::new(10.0, 0.0), 1));
    assert!(lands_on_pad_of(&board, Point::new(10.3, 0.0), 1));
    assert!(!lands_on_pad_of(&board, Point::new(5.0, 0.0), 1), "net B's");
    assert!(
        !lands_on_pad_of(&board, Point::new(7.0, 0.0), 1),
        "bare board"
    );
    assert!(!lands_on_pad_of(&board, Point::new(10.0, 0.0), 0), "no net");
}

/// A leg reaches a pad of its net only when that pad is not the one it
/// left: a click snapped to the start pad's edge does not end the route.
#[test]
fn a_leg_reaches_a_pad_of_its_net_only_when_it_left_another() {
    let board = blocked_board();
    let at = |x: f64| Point::new(x, 0.0);
    assert!(
        reaches_pad_of(&board, at(0.0), at(10.0), 1),
        "the other pad of A"
    );
    assert!(
        reaches_pad_of(&board, at(7.0), at(10.3), 1),
        "from bare board"
    );
    assert!(
        !reaches_pad_of(&board, at(0.0), at(0.3), 1),
        "the pad it left"
    );
    assert!(!reaches_pad_of(&board, at(0.0), at(5.0), 1), "net B's");
    assert!(!reaches_pad_of(&board, at(0.0), at(10.0), 0), "no net");
}

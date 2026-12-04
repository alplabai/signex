//! The two conflict modes that lay the corner rule's legs as they are
//! (#3497): Ignore obstacles lays them whatever they cross, and Stop at
//! first obstacle lays them up to the last point that keeps the clearance.

use pcb_geom::PointNm;
use pcb_geom::route::{NewCopper, RouteWorld, Walk, rule_legs};
use signex_types::corner::CornerRule;

/// Halvings of a blocked leg while looking for its last clear point: a
/// 160 mm leg is then found to well under a micrometre.
const BISECTIONS: u32 = 28;

/// The rule's path from `a` to `b`, both included; one straight leg when
/// the rule's corner cannot be held.
pub(super) fn rule_path(rule: CornerRule, a: PointNm, b: PointNm) -> Vec<PointNm> {
    let mut path = vec![a];
    path.extend(rule_legs(rule, a, b).unwrap_or_else(|| vec![b]));
    path
}

/// The rule's path from `a` towards `b`, cut at the last point before the
/// first conflict, on a whole step of the walk's lattice from the leg's
/// start. `None` when not even one step is clear.
pub(super) fn stop_short(
    world: &RouteWorld,
    walk: &Walk,
    a: PointNm,
    b: PointNm,
) -> Option<Vec<PointNm>> {
    let full = rule_path(walk.rule, a, b);
    let mut path = vec![a];
    for leg in full.windows(2) {
        let (from, to) = (leg[0], leg[1]);
        if clear(world, walk, from, to) {
            path.push(to);
            continue;
        }
        if let Some(stop) = last_clear_point(world, walk, from, to) {
            path.push(stop);
        }
        break;
    }
    (path.len() > 1).then_some(path)
}

/// The farthest point from `from` towards `to` whose track from `from`
/// keeps the clearance, snapped back to a whole lattice step; `None` when
/// that is `from` itself.
fn last_clear_point(
    world: &RouteWorld,
    walk: &Walk,
    from: PointNm,
    to: PointNm,
) -> Option<PointNm> {
    let (dx, dy) = ((to.x - from.x) as f64, (to.y - from.y) as f64);
    let length = dx.hypot(dy);
    if length <= 0.0 {
        return None;
    }
    let at = |t: f64| {
        PointNm::new(
            from.x + (dx * t).round() as i64,
            from.y + (dy * t).round() as i64,
        )
    };
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..BISECTIONS {
        let mid = (lo + hi) / 2.0;
        if clear(world, walk, from, at(mid)) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let step = walk.step.max(1) as f64;
    let reached = ((lo * length) / step).floor() * step;
    (reached > 0.0).then(|| at(reached / length))
}

/// Whether a track of the walk's width from `a` to `b` keeps the clearance.
fn clear(world: &RouteWorld, walk: &Walk, a: PointNm, b: PointNm) -> bool {
    world.is_clear(&NewCopper::track(a, b, walk.radius, walk.net, walk.layers))
}

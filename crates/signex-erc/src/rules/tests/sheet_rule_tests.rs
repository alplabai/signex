//! #3666: the sheet rules on hand-built layouts. Two part bodies closer than
//! the sheet rule's least spacing, and a body in a keepout, are one finding
//! each naming the parts; a sheet with no rule, or no inner border for a
//! keepout, is not checked.

use signex_types::project::{Keepout, SheetRule, SheetRuleScope};
use signex_types::schematic::{Aabb, Point, SelectedKind};

use crate::context::ErcContext;
use crate::layout_fixtures::{framed, part};
use crate::{ErcConfig, RuleKind, Severity, Violation, engine, sel};

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn rule(min_spacing_mm: Option<f64>, keepouts: Vec<Keepout>) -> SheetRule {
    SheetRule {
        applies: SheetRuleScope::Other,
        min_spacing_mm,
        keepouts,
        unknown: Default::default(),
    }
}

/// `Legend`, 40 x 20 mm at the inner border's top-left corner.
fn legend() -> Keepout {
    Keepout {
        name: "Legend".into(),
        x: 0.0,
        y: 0.0,
        w: 40.0,
        h: 20.0,
        unknown: Default::default(),
    }
}

fn found(ctx: &ErcContext, sheet_rule: Option<SheetRule>, kind: RuleKind) -> Vec<Violation> {
    let config = ErcConfig::default().with_sheet_rule(sheet_rule);
    engine::run_all_with_config(ctx, &config)
        .into_iter()
        .map(Violation::from)
        .filter(|v| v.rule == kind)
        .collect()
}

fn spacing(ctx: &ErcContext) -> Vec<Violation> {
    found(
        ctx,
        Some(rule(Some(5.08), Vec::new())),
        RuleKind::SheetMinSpacing,
    )
}

/// U1's body (45, 45)-(55, 55) and U2's, `dx` right and `dy` down of it.
fn pair(dx: f64, dy: f64) -> ErcContext {
    let mut c = framed();
    part(
        &mut c,
        "U1",
        pt(50.0, 50.0),
        Aabb::new(45.0, 45.0, 55.0, 55.0),
    );
    part(
        &mut c,
        "U2",
        pt(60.0 + dx, 50.0 + dy),
        Aabb::new(45.0 + 10.0 + dx, 45.0 + dy, 55.0 + 10.0 + dx, 55.0 + dy),
    );
    c
}

#[test]
fn two_bodies_closer_than_the_rule_are_one_finding_naming_both_parts() {
    let ctx = pair(2.54, 0.0);
    let list = spacing(&ctx);
    assert_eq!(list.len(), 1, "{list:?}");
    let v = &list[0];
    assert_eq!(v.rule_id.as_str(), "builtin::sheet_min_spacing");
    assert_eq!(v.severity, Severity::Warning);
    assert_eq!(
        v.message,
        "Parts 'U1' and 'U2' are 2.54 mm apart; the sheet rule asks 5.08 mm"
    );
    let ids: Vec<_> = ctx.symbols.iter().map(|s| s.uuid).collect();
    assert_eq!(v.primary, Some(sel(ids[0], SelectedKind::Symbol)));
    assert_eq!(v.peer, Some(sel(ids[1], SelectedKind::Symbol)));
    // The middle of the gap between the two bodies.
    assert!((v.location.x - 56.27).abs() < 1e-9, "{:?}", v.location);
    assert!((v.location.y - 50.0).abs() < 1e-9, "{:?}", v.location);
}

#[test]
fn the_gap_is_the_shortest_distance_between_the_bodies() {
    let list = spacing(&pair(3.0, 13.0));
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(
        list[0].message,
        "Parts 'U1' and 'U2' are 4.24 mm apart; the sheet rule asks 5.08 mm"
    );
}

/// Touching is not overlapping (#3665), so touching bodies are 0 mm apart;
/// bodies the least spacing apart, or further, pass; overlapping bodies are
/// left to `part_overlap`.
#[test]
fn bodies_at_the_least_spacing_pass_and_touching_bodies_do_not() {
    assert!(spacing(&pair(5.08, 0.0)).is_empty());
    assert!(spacing(&pair(7.62, 0.0)).is_empty());
    let touching = spacing(&pair(0.0, 0.0));
    assert_eq!(touching.len(), 1);
    assert_eq!(
        touching[0].message,
        "Parts 'U1' and 'U2' are 0.00 mm apart; the sheet rule asks 5.08 mm"
    );
    assert!(spacing(&pair(-2.0, 0.0)).is_empty());
}

#[test]
fn a_power_port_is_not_a_part_for_the_spacing() {
    let mut ctx = pair(2.54, 0.0);
    ctx.symbols[1].is_power = true;
    assert!(spacing(&ctx).is_empty());
}

#[test]
fn a_sheet_with_no_rule_or_no_spacing_is_not_checked() {
    let ctx = pair(2.54, 0.0);
    assert!(found(&ctx, None, RuleKind::SheetMinSpacing).is_empty());
    let keepout_only = rule(None, vec![legend()]);
    assert!(found(&ctx, Some(keepout_only), RuleKind::SheetMinSpacing).is_empty());
}

fn keepout(ctx: &ErcContext) -> Vec<Violation> {
    found(
        ctx,
        Some(rule(None, vec![legend()])),
        RuleKind::SheetKeepout,
    )
}

/// The framed sheet's inner border starts at (10, 10), so `Legend` covers
/// (10, 10)-(50, 30).
fn body_at(body: Aabb) -> ErcContext {
    let mut c = framed();
    let at = pt(
        (body.min_x + body.max_x) / 2.0,
        (body.min_y + body.max_y) / 2.0,
    );
    part(&mut c, "U1", at, body);
    c
}

#[test]
fn a_body_in_a_keepout_is_one_finding_naming_the_part_and_the_keepout() {
    let ctx = body_at(Aabb::new(20.0, 15.0, 30.0, 25.0));
    let list = keepout(&ctx);
    assert_eq!(list.len(), 1, "{list:?}");
    let v = &list[0];
    assert_eq!(v.rule_id.as_str(), "builtin::sheet_keepout");
    assert_eq!(v.severity, Severity::Warning);
    assert_eq!(v.message, "Part 'U1' lies in keepout 'Legend'");
    assert_eq!(
        v.primary,
        Some(sel(ctx.symbols[0].uuid, SelectedKind::Symbol))
    );
    assert_eq!(v.location, pt(25.0, 20.0));
}

#[test]
fn a_body_touching_a_keepout_or_outside_it_passes() {
    assert!(keepout(&body_at(Aabb::new(50.0, 15.0, 60.0, 25.0))).is_empty());
    assert!(keepout(&body_at(Aabb::new(20.0, 30.0, 30.0, 40.0))).is_empty());
}

#[test]
fn a_keepout_is_placed_from_the_inner_border_and_needs_one() {
    let mut moved = body_at(Aabb::new(12.0, 12.0, 18.0, 18.0));
    moved.layout.inner_border = Some(Aabb::new(20.0, 20.0, 277.0, 190.0));
    assert!(keepout(&moved).is_empty());
    let mut inside = body_at(Aabb::new(25.0, 25.0, 30.0, 30.0));
    inside.layout.inner_border = Some(Aabb::new(20.0, 20.0, 277.0, 190.0));
    assert_eq!(keepout(&inside).len(), 1);

    let mut borderless = body_at(Aabb::new(20.0, 15.0, 30.0, 25.0));
    borderless.layout.inner_border = None;
    assert!(keepout(&borderless).is_empty());
}

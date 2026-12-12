//! #3665: the layout rules on hand-built layouts. Each fires once on its
//! seeded fixture, naming the rule and the objects; boxes that only touch
//! are not an overlap; the border and title-block rules skip a sheet that
//! has no frame to check against.

use signex_types::schematic::{Aabb, LabelType, Point, SelectedItem, SelectedKind};

use crate::context::ErcContext;
use crate::fixtures::{label, wire};
use crate::layout_fixtures::{boxed_label, context_for, framed, part};
use crate::{LayoutText, RuleKind, Severity, Violation, engine, sel};

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn found(ctx: &ErcContext, kind: RuleKind) -> Vec<Violation> {
    engine::run_all(ctx)
        .into_iter()
        .map(Violation::from)
        .filter(|v| v.rule == kind)
        .collect()
}

fn messages(ctx: &ErcContext, kind: RuleKind) -> Vec<String> {
    found(ctx, kind).into_iter().map(|v| v.message).collect()
}

/// The one finding of `kind` on its seeded fixture, checked to name the rule.
fn only_finding(kind: RuleKind, id: &str) -> (ErcContext, Violation) {
    let ctx = context_for(kind);
    let mut list = found(&ctx, kind);
    assert_eq!(list.len(), 1, "{kind:?}: {list:?}");
    let v = list.remove(0);
    assert_eq!(v.rule_id.as_str(), id);
    assert_eq!(v.severity, Severity::Warning);
    (ctx, v)
}

fn symbol_item(ctx: &ErcContext, reference: &str) -> SelectedItem {
    let s = ctx.symbols.iter().find(|s| s.reference == reference);
    sel(s.expect("the part").uuid, SelectedKind::Symbol)
}

// ---- part overlap -------------------------------------------------------

#[test]
fn two_overlapping_bodies_are_one_finding_naming_both_parts() {
    let (ctx, v) = only_finding(RuleKind::PartOverlap, "builtin::part_overlap");
    assert_eq!(v.message, "Parts 'U1' and 'U2' overlap");
    assert_eq!(v.primary, Some(symbol_item(&ctx, "U1")));
    assert_eq!(v.peer, Some(symbol_item(&ctx, "U2")));
    // The centre of the area the two bodies share.
    assert_eq!(v.location, pt(54.0, 50.0));
}

#[test]
fn bodies_that_only_touch_do_not_overlap() {
    let mut ctx = framed();
    part(
        &mut ctx,
        "U1",
        pt(50.0, 50.0),
        Aabb::new(45.0, 45.0, 55.0, 55.0),
    );
    part(
        &mut ctx,
        "U2",
        pt(60.0, 50.0),
        Aabb::new(55.0, 45.0, 65.0, 55.0),
    );
    // Float noise on a shared edge is still touching.
    part(
        &mut ctx,
        "U3",
        pt(50.0, 60.0),
        Aabb::new(45.0, 55.0 - 1e-7, 55.0, 65.0),
    );
    assert!(messages(&ctx, RuleKind::PartOverlap).is_empty());
}

#[test]
fn each_overlapping_pair_is_reported_once_in_a_stable_order() {
    let mut ctx = framed();
    part(
        &mut ctx,
        "U1",
        pt(50.0, 50.0),
        Aabb::new(45.0, 45.0, 55.0, 55.0),
    );
    part(
        &mut ctx,
        "U2",
        pt(52.0, 50.0),
        Aabb::new(47.0, 45.0, 57.0, 55.0),
    );
    part(
        &mut ctx,
        "U3",
        pt(54.0, 50.0),
        Aabb::new(49.0, 45.0, 59.0, 55.0),
    );
    let want = [
        "Parts 'U1' and 'U2' overlap",
        "Parts 'U1' and 'U3' overlap",
        "Parts 'U2' and 'U3' overlap",
    ];
    assert_eq!(messages(&ctx, RuleKind::PartOverlap), want);
    assert_eq!(messages(&ctx, RuleKind::PartOverlap), want, "and again");
}

// ---- text overlap -------------------------------------------------------

#[test]
fn a_label_over_a_body_is_one_finding_naming_both() {
    let (ctx, v) = only_finding(RuleKind::TextOverlap, "builtin::text_overlap");
    assert_eq!(v.message, "Label 'SDA' overlaps the body of 'U1'");
    assert_eq!(
        v.primary,
        Some(sel(ctx.labels[0].uuid, SelectedKind::Label))
    );
    assert_eq!(v.peer, Some(symbol_item(&ctx, "U1")));
    assert_eq!(v.location, ctx.labels[0].position);
}

#[test]
fn text_that_only_touches_a_body_or_a_label_does_not_overlap() {
    let mut ctx = framed();
    part(
        &mut ctx,
        "U1",
        pt(50.0, 50.0),
        Aabb::new(45.0, 45.0, 55.0, 55.0),
    );
    boxed_label(
        &mut ctx,
        "A",
        pt(40.0, 50.0),
        Aabb::new(40.0, 48.0, 45.0, 50.0),
    );
    boxed_label(
        &mut ctx,
        "B",
        pt(35.0, 50.0),
        Aabb::new(35.0, 48.0, 40.0, 50.0),
    );
    assert!(messages(&ctx, RuleKind::TextOverlap).is_empty());
}

#[test]
fn a_parts_own_fields_on_its_body_are_not_an_overlap_but_on_another_part_they_are() {
    let mut ctx = framed();
    let u1 = part(
        &mut ctx,
        "U1",
        pt(50.0, 50.0),
        Aabb::new(45.0, 45.0, 55.0, 55.0),
    );
    part(
        &mut ctx,
        "U2",
        pt(70.0, 50.0),
        Aabb::new(65.0, 45.0, 75.0, 55.0),
    );
    let own = Aabb::new(46.0, 46.0, 50.0, 48.0);
    ctx.layout
        .text_boxes
        .insert((u1, LayoutText::Reference), own);
    let over_u2 = Aabb::new(66.0, 46.0, 70.0, 48.0);
    ctx.layout
        .text_boxes
        .insert((u1, LayoutText::Value), over_u2);

    let list = found(&ctx, RuleKind::TextOverlap);
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].message, "Value of 'U1' overlaps the body of 'U2'");
    assert_eq!(list[0].primary, Some(sel(u1, SelectedKind::SymbolValField)));
}

#[test]
fn two_overlapping_labels_are_one_finding() {
    let mut ctx = framed();
    boxed_label(
        &mut ctx,
        "A",
        pt(40.0, 50.0),
        Aabb::new(40.0, 48.0, 45.0, 50.0),
    );
    boxed_label(
        &mut ctx,
        "B",
        pt(43.0, 50.0),
        Aabb::new(43.0, 48.0, 48.0, 50.0),
    );
    assert_eq!(
        messages(&ctx, RuleKind::TextOverlap),
        ["Label 'A' overlaps label 'B'"]
    );
}

// ---- outside the border ---------------------------------------------------

#[test]
fn a_part_across_the_border_is_one_finding_naming_it() {
    let (ctx, v) = only_finding(
        RuleKind::ObjectOutsideBorder,
        "builtin::object_outside_border",
    );
    assert_eq!(v.message, "Part 'U1' extends outside the sheet border");
    assert_eq!(v.primary, Some(symbol_item(&ctx, "U1")));
    assert_eq!(v.location, ctx.symbols[0].position);
}

/// A guard (#3859), not a rule change: among several wires, parts and
/// labels, each finding names its own object, a wire's at its own end
/// outside, bodies first, then wires in sheet order, then labels.
#[test]
fn each_wire_finding_names_its_own_wire_among_parts_and_labels() {
    let mut ctx = framed();
    let u1 = part(
        &mut ctx,
        "U1",
        pt(12.0, 100.0),
        Aabb::new(5.0, 95.0, 15.0, 105.0),
    );
    ctx.wires.push(wire(pt(40.0, 60.0), pt(60.0, 60.0)));
    ctx.wires.push(wire(pt(250.0, 80.0), pt(295.0, 80.0)));
    ctx.wires.push(wire(pt(40.0, 90.0), pt(60.0, 90.0)));
    ctx.wires.push(wire(pt(100.0, 5.0), pt(100.0, 30.0)));
    let scl = boxed_label(
        &mut ctx,
        "SCL",
        pt(12.0, 42.0),
        Aabb::new(8.0, 40.0, 14.0, 42.0),
    );
    let (right, top) = (ctx.wires[1].uuid, ctx.wires[3].uuid);

    let findings = found(&ctx, RuleKind::ObjectOutsideBorder);

    let named: Vec<_> = (findings.iter()).map(|v| (v.primary, v.location)).collect();
    assert_eq!(
        named,
        [
            (Some(sel(u1, SelectedKind::Symbol)), pt(12.0, 100.0)),
            (Some(sel(right, SelectedKind::Wire)), pt(295.0, 80.0)),
            (Some(sel(top, SelectedKind::Wire)), pt(100.0, 5.0)),
            (Some(sel(scl, SelectedKind::Label)), pt(12.0, 42.0)),
        ]
    );
}

#[test]
fn a_wire_end_or_a_label_outside_the_border_is_a_finding() {
    let mut ctx = framed();
    ctx.wires.push(wire(pt(5.0, 50.0), pt(30.0, 50.0)));
    boxed_label(
        &mut ctx,
        "SCL",
        pt(12.0, 42.0),
        Aabb::new(8.0, 40.0, 14.0, 42.0),
    );
    assert_eq!(
        messages(&ctx, RuleKind::ObjectOutsideBorder),
        [
            "Wire from (5.000, 50.000) to (30.000, 50.000) mm extends outside the sheet border",
            "Label 'SCL' extends outside the sheet border",
        ]
    );
}

#[test]
fn an_object_on_the_border_line_is_inside() {
    let mut ctx = framed();
    part(
        &mut ctx,
        "U1",
        pt(15.0, 55.0),
        Aabb::new(10.0, 50.0, 20.0, 60.0),
    );
    ctx.wires.push(wire(pt(10.0, 70.0), pt(30.0, 70.0)));
    boxed_label(
        &mut ctx,
        "SCL",
        pt(281.0, 42.0),
        Aabb::new(281.0, 40.0, 287.0, 42.0),
    );
    assert!(messages(&ctx, RuleKind::ObjectOutsideBorder).is_empty());
}

#[test]
fn a_sheet_with_no_inner_border_is_not_checked_against_one() {
    let mut ctx = context_for(RuleKind::ObjectOutsideBorder);
    ctx.layout.inner_border = None;
    assert!(messages(&ctx, RuleKind::ObjectOutsideBorder).is_empty());
}

// ---- title block --------------------------------------------------------

#[test]
fn a_part_on_the_title_block_is_one_finding_naming_it() {
    let (ctx, v) = only_finding(
        RuleKind::TitleBlockCollision,
        "builtin::title_block_collision",
    );
    assert_eq!(v.message, "Part 'U1' overlaps the title block");
    assert_eq!(v.primary, Some(symbol_item(&ctx, "U1")));
}

#[test]
fn a_wire_a_label_or_a_part_field_on_the_title_block_is_a_finding() {
    let mut ctx = framed();
    ctx.wires.push(wire(pt(200.0, 160.0), pt(200.0, 180.0)));
    boxed_label(
        &mut ctx,
        "RST",
        pt(178.0, 175.0),
        Aabb::new(178.0, 173.0, 184.0, 175.0),
    );
    let u1 = part(
        &mut ctx,
        "U1",
        pt(150.0, 150.0),
        Aabb::new(145.0, 145.0, 155.0, 155.0),
    );
    let reference = Aabb::new(180.0, 180.0, 184.0, 182.0);
    ctx.layout
        .text_boxes
        .insert((u1, LayoutText::Reference), reference);
    assert_eq!(
        messages(&ctx, RuleKind::TitleBlockCollision),
        [
            "Wire from (200.000, 160.000) to (200.000, 180.000) mm overlaps the title block",
            "Label 'RST' overlaps the title block",
            "Reference of 'U1' overlaps the title block",
        ]
    );
}

#[test]
fn an_object_that_only_touches_the_title_block_does_not_overlap_it() {
    let mut ctx = framed();
    part(
        &mut ctx,
        "U1",
        pt(172.0, 167.0),
        Aabb::new(167.0, 162.0, 177.0, 172.0),
    );
    // Along the block's top edge, and ending on it.
    ctx.wires.push(wire(pt(180.0, 172.0), pt(200.0, 172.0)));
    ctx.wires.push(wire(pt(210.0, 150.0), pt(210.0, 172.0)));
    boxed_label(
        &mut ctx,
        "RST",
        pt(171.0, 175.0),
        Aabb::new(171.0, 173.0, 177.0, 175.0),
    );
    assert!(messages(&ctx, RuleKind::TitleBlockCollision).is_empty());
}

#[test]
fn a_sheet_with_no_title_block_is_not_checked_against_one() {
    let mut ctx = context_for(RuleKind::TitleBlockCollision);
    ctx.layout.title_block = None;
    assert!(messages(&ctx, RuleKind::TitleBlockCollision).is_empty());
}

// ---- unnamed label --------------------------------------------------------

#[test]
fn a_whitespace_label_is_one_finding_naming_where_it_is() {
    let (ctx, v) = only_finding(RuleKind::UnnamedLabel, "builtin::unnamed_label");
    assert_eq!(v.message, "Net label at (30.000, 30.000) mm has blank text");
    assert_eq!(
        v.primary,
        Some(sel(ctx.labels[0].uuid, SelectedKind::Label))
    );
    assert_eq!(v.location, pt(30.0, 30.0));
}

#[test]
fn an_empty_label_is_unnamed_and_a_named_one_is_not() {
    let mut ctx = framed();
    ctx.labels
        .push(label("", pt(30.0, 30.0), LabelType::Global));
    ctx.labels
        .push(label("SDA", pt(40.0, 30.0), LabelType::Net));
    assert_eq!(
        messages(&ctx, RuleKind::UnnamedLabel),
        ["Global label at (30.000, 30.000) mm has blank text"]
    );
}

/// Two whitespace-only global labels are each flagged. The message says only
/// that the text is blank: the netlist still joins two `" "` global labels
/// (#3676), so it does not claim they name no net.
#[test]
fn two_whitespace_global_labels_are_each_flagged_as_blank() {
    let mut ctx = framed();
    ctx.labels
        .push(label(" ", pt(30.0, 30.0), LabelType::Global));
    ctx.labels
        .push(label(" ", pt(50.0, 30.0), LabelType::Global));
    assert_eq!(
        messages(&ctx, RuleKind::UnnamedLabel),
        [
            "Global label at (30.000, 30.000) mm has blank text",
            "Global label at (50.000, 30.000) mm has blank text",
        ]
    );
}

//! Rules: SheetMinSpacing and SheetKeepout (#3666). The project's sheet rule
//! for the sheet being checked (`ErcConfig::sheet_rule`, chosen by the
//! project run) against the bodies of the sheet's layout
//! (`ErcContext::layout`).
//!
//! Spacing: two part bodies whose shortest distance is under the rule's
//! `min_spacing_mm`, with the 1 µm slack of the overlap rules, so bodies at
//! exactly the spacing pass and touching bodies are 0 mm apart. Bodies that
//! overlap are left to `part_overlap`; power ports are not parts. One
//! finding per pair, in uuid order, in the middle of the gap.
//!
//! Keepout: a body (power ports too) that overlaps a keepout, placed at the
//! inner border's top-left corner plus its `x`, `y`. A sheet with no inner
//! border is not checked. One finding per body and keepout, at the part.

use std::collections::HashSet;

use signex_types::project::{Keepout, SheetRule};
use signex_types::schematic::{Aabb, Point, SelectedKind};
use uuid::Uuid;

use super::layout_objects::{Owners, TOUCH_MM, shared_area};
use crate::context::ErcContext;
use crate::diagnostic::Diagnostic;
use crate::{RuleKind, sel};

pub(crate) fn sheet_min_spacing(
    ctx: &ErcContext,
    rule: Option<&SheetRule>,
    out: &mut Vec<Diagnostic>,
) {
    let Some(min) = rule.and_then(|r| r.min_spacing_mm) else {
        return;
    };
    let power: HashSet<Uuid> = (ctx.symbols.iter())
        .filter(|s| s.is_power)
        .map(|s| s.uuid)
        .collect();
    let bodies: Vec<_> = (ctx.layout.symbol_bodies.iter())
        .filter(|(id, _)| !power.contains(*id))
        .collect();
    let owners = Owners::of(ctx);
    for (i, &(&a, a_body)) in bodies.iter().enumerate() {
        for &(&b, b_body) in &bodies[i + 1..] {
            if shared_area(a_body, b_body).is_some() {
                continue;
            }
            let gap = gap_mm(a_body, b_body);
            if gap >= min - TOUCH_MM {
                continue;
            }
            let message = format!(
                "Parts '{}' and '{}' are {gap:.2} mm apart; the sheet rule asks {min} mm",
                owners.part_name(a),
                owners.part_name(b)
            );
            out.push(
                Diagnostic::new(RuleKind::SheetMinSpacing, message, between(a_body, b_body))
                    .with_primary(sel(a, SelectedKind::Symbol))
                    .with_peer(sel(b, SelectedKind::Symbol)),
            );
        }
    }
}

pub(crate) fn sheet_keepout(ctx: &ErcContext, rule: Option<&SheetRule>, out: &mut Vec<Diagnostic>) {
    let (Some(rule), Some(border)) = (rule, ctx.layout.inner_border) else {
        return;
    };
    if rule.keepouts.is_empty() {
        return;
    }
    let owners = Owners::of(ctx);
    for (&id, body) in &ctx.layout.symbol_bodies {
        for keepout in &rule.keepouts {
            if shared_area(&area(&border, keepout), body).is_none() {
                continue;
            }
            let message = format!(
                "Part '{}' lies in keepout '{}'",
                owners.part_name(id),
                keepout.name
            );
            out.push(
                Diagnostic::new(
                    RuleKind::SheetKeepout,
                    message,
                    owners.part_anchor(id, body),
                )
                .with_primary(sel(id, SelectedKind::Symbol))
                .tagged(keepout.name.clone()),
            );
        }
    }
}

/// Where `keepout` lies on the sheet: from the inner border's top-left
/// corner, y down.
fn area(border: &Aabb, keepout: &Keepout) -> Aabb {
    let min_x = border.min_x + keepout.x;
    let min_y = border.min_y + keepout.y;
    Aabb {
        min_x,
        min_y,
        max_x: min_x + keepout.w,
        max_y: min_y + keepout.h,
    }
}

/// The shortest distance between two boxes; 0 when they touch or overlap.
fn gap_mm(a: &Aabb, b: &Aabb) -> f64 {
    let dx = (a.min_x.max(b.min_x) - a.max_x.min(b.max_x)).max(0.0);
    let dy = (a.min_y.max(b.min_y) - a.max_y.min(b.max_y)).max(0.0);
    dx.hypot(dy)
}

/// The middle of the gap between two boxes, each axis on its own.
fn between(a: &Aabb, b: &Aabb) -> Point {
    let mid = |lo_a: f64, hi_a: f64, lo_b: f64, hi_b: f64| (hi_a.min(hi_b) + lo_a.max(lo_b)) / 2.0;
    Point::new(
        mid(a.min_x, a.max_x, b.min_x, b.max_x),
        mid(a.min_y, a.max_y, b.min_y, b.max_y),
    )
}

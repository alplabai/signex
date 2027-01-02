//! Courtyard overlap (#2435): the courtyards of two parts on one side that
//! overlap, or come closer than a rule's minimum. A courtyard is measured
//! as the turned box of its drawings' outline; their line width is drawn
//! for display only and not measured (maintainer decision 2026-11-24). A
//! part without courtyard drawings is not checked. Board-wide rules only.
//! Every board is checked (#4116): with no rule the gap is 0, so only
//! courtyards that share area are found, not ones that just touch.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

use pcb_geom::{ItemRef, Polygon, Shape, Side, courtyard_outline, intersection};

use crate::findings::mm;
use crate::near::{CutShapes, near_pairs};
use crate::user_rules::LimitKind;
use crate::{DrcRules, Violation, ViolationKind};

pub(crate) fn violations(board: &PcbBoard, rules: &DrcRules) -> Vec<Violation> {
    let (limit, rule) = match rules.board_limit(LimitKind::MinCourtyardGap) {
        Some((limit, rule)) => (limit, Some(rule)),
        None => (0, None),
    };
    let parts: Vec<(&Footprint, Side, Shape)> = board
        .footprints
        .iter()
        .filter(|f| has_courtyard(f))
        .filter_map(|f| Some((f, Side::of_layer(&f.layer), courtyard_outline(f).ok()??)))
        .collect();
    let shapes: Vec<Shape> = parts.iter().map(|p| p.2.clone()).collect();
    let pairs = near_pairs(&shapes, limit, |i, j| parts[i].1 == parts[j].1);
    let mut found = Vec::new();
    let cut = CutShapes::new(&shapes);
    for (i, j) in pairs {
        let Some((gap, at)) = cut.gap_under(i, j, limit) else {
            continue;
        };
        // At a gap of 0 courtyards may touch; only shared area is a finding.
        if limit <= 0 && overlap_depth(&shapes[i], &shapes[j]) == 0 {
            continue;
        }
        let mut items = vec![
            ItemRef::Footprint(parts[i].0.uuid),
            ItemRef::Footprint(parts[j].0.uuid),
        ];
        items.sort_unstable();
        found.push(Violation {
            kind: LimitKind::MinCourtyardGap.violation(),
            items,
            nets: (0, 0),
            layers: 0,
            at,
            measured_nm: gap,
            required_nm: limit,
            keepout: None,
            rule: rule.clone(),
            length_group: None,
        });
    }
    found
}

/// How far two courtyards overlap: the narrower side of the box round the
/// area they share; 0 when they only touch or do not meet.
pub(crate) fn overlap_depth(a: &Shape, b: &Shape) -> i64 {
    let area = |s: &Shape| Polygon::new(s.outline(0), Vec::new());
    intersection(&[area(a)], &[area(b)])
        .iter()
        .filter(|piece| piece.twice_area() > 0)
        .filter_map(Polygon::bounds)
        .map(|r| r.width().min(r.height()))
        .max()
        .unwrap_or(0)
}

/// The parts of a courtyard finding and how far their courtyards overlap:
/// what `describe_on` and the DRC panel's row both word (#4116).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CourtyardPair {
    /// The parts' references, in the finding's item order.
    pub parts: Vec<String>,
    /// How far the courtyards overlap ([`overlap_depth`]); 0 when they only
    /// touch, and for a gap finding (measured above 0).
    pub overlap_nm: i64,
}

/// The [`CourtyardPair`] of courtyard finding `v` on `board`; `None` for any
/// other finding.
pub fn courtyard_pair(board: &PcbBoard, v: &Violation) -> Option<CourtyardPair> {
    if v.kind != ViolationKind::CourtyardOverlap {
        return None;
    }
    let parts: Vec<&Footprint> = (v.items.iter())
        .filter_map(|item| match *item {
            ItemRef::Footprint(id) => board.footprints.iter().find(|f| f.uuid == id),
            _ => None,
        })
        .collect();
    let outline = |f: &Footprint| courtyard_outline(f).ok().flatten();
    let overlap_nm = match parts.as_slice() {
        [a, b] if v.measured_nm <= 0 => outline(a)
            .zip(outline(b))
            .map_or(0, |(a, b)| overlap_depth(&a, &b)),
        _ => 0,
    };
    Some(CourtyardPair {
        parts: parts.iter().map(|f| f.reference.clone()).collect(),
        overlap_nm,
    })
}

/// `courtyards of U1 and U2 overlap by 0.5 mm` (or `courtyard gap 0.1 mm,
/// needs 0.25 mm, U1 / U2`) for a courtyard finding on `board`; `None` for
/// any other finding.
pub fn describe_on(board: &PcbBoard, v: &Violation) -> Option<String> {
    let pair = courtyard_pair(board, v)?;
    if v.measured_nm > 0 {
        return Some(format!(
            "courtyard gap {} mm, needs {} mm, {}",
            mm(v.measured_nm),
            mm(v.required_nm),
            pair.parts.join(" / ")
        ));
    }
    let names = match pair.parts.as_slice() {
        [a, b] => format!("{a} and {b}"),
        _ => pair.parts.join(" and "),
    };
    Some(if pair.overlap_nm > 0 {
        format!(
            "courtyards of {names} overlap by {} mm",
            mm(pair.overlap_nm)
        )
    } else {
        format!("courtyards of {names} touch")
    })
}

fn has_courtyard(footprint: &Footprint) -> bool {
    footprint.graphics.iter().any(|g| {
        matches!(
            parse_pcb_layer(&g.layer),
            Some(PcbLayer::Technical(
                TechnicalLayer::CourtyardTop | TechnicalLayer::CourtyardBottom
            ))
        )
    })
}

/// The parts with a courtyard, by id.
pub(crate) fn parts(board: &PcbBoard) -> impl Iterator<Item = uuid::Uuid> + '_ {
    board
        .footprints
        .iter()
        .filter(|f| has_courtyard(f))
        .map(|f| f.uuid)
}

#[cfg(test)]
#[path = "courtyard_tests.rs"]
mod tests;

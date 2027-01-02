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
use crate::{DrcRules, Violation};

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
        let overlap_nm = match gap {
            ..=0 => overlap_depth(&shapes[i], &shapes[j]),
            _ => 0,
        };
        // At a gap of 0 courtyards may touch; only shared area is a finding.
        if limit <= 0 && overlap_nm == 0 {
            continue;
        }
        let (mut first, mut second) = (parts[i].0, parts[j].0);
        if second.uuid < first.uuid {
            std::mem::swap(&mut first, &mut second);
        }
        let items = vec![
            ItemRef::Footprint(first.uuid),
            ItemRef::Footprint(second.uuid),
        ];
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
            courtyard: Some(CourtyardPair {
                parts: vec![first.reference.clone(), second.reference.clone()],
                overlap_nm,
            }),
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

/// The parts of a courtyard finding and how far their courtyards overlap,
/// as the check found them: what [`describe`] and the DRC panel's row both
/// word (#4116), so a row matches the report it belongs to.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CourtyardPair {
    /// The parts' references, in the finding's item order.
    pub parts: Vec<String>,
    /// How far the courtyards overlap ([`overlap_depth`]); 0 when they only
    /// touch, and for a gap finding (measured above 0).
    pub overlap_nm: i64,
}

/// `courtyards of U1 and U2 overlap by 0.5 mm` (or `courtyard gap 0.1 mm,
/// needs 0.25 mm, U1 / U2`) for a courtyard finding; `None` for any other
/// finding.
pub fn describe(v: &Violation) -> Option<String> {
    let pair = v.courtyard.as_ref()?;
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

//! Part outside the board (`builtin::part_outside_board`): a footprint
//! whose body (its courtyard outline, else the box of its pads) reaches
//! outside the board outline, one finding per footprint. The parts are
//! `pcb_geom::parts_off_board`'s, the same `board_status` counts as
//! `parts.off_board`. A board without an outline is not checked. See
//! `docs/DRC_RULES.md`.

use pcb_geom::{ItemRef, PointNm, Rejected, parts_off_board};
use signex_types::pcb::PcbBoard;

use crate::findings::mm;
use crate::{Violation, ViolationKind};

/// Every part outside the board, in board order, and the parts whose body
/// could not be measured.
pub(crate) fn violations(board: &PcbBoard) -> (Vec<Violation>, Vec<Rejected>) {
    let Some(found) = parts_off_board(board) else {
        return (Vec::new(), Vec::new());
    };
    // An outline that does not convert checks no part: each is listed as
    // not checked, so the rule is never read as passed.
    if let Some(error) = found.outline_error {
        let unchecked = (board.footprints.iter())
            .map(|fp| Rejected {
                item: ItemRef::Footprint(fp.uuid),
                error,
            })
            .collect();
        return (Vec::new(), unchecked);
    }
    let at = |id: uuid::Uuid| {
        (board.footprints.iter())
            .find(|fp| fp.uuid == id)
            .and_then(|fp| PointNm::from_mm(fp.position, "footprint.position").ok())
            .unwrap_or(PointNm::new(0, 0))
    };
    let violations = (found.parts.iter())
        .map(|part| Violation {
            kind: ViolationKind::PartOutsideBoard,
            items: vec![ItemRef::Footprint(part.footprint)],
            nets: (0, 0),
            layers: 0,
            at: at(part.footprint),
            measured_nm: part.overhang_nm,
            required_nm: 0,
            keepout: None,
            rule: None,
            length_group: None,
            courtyard: None,
        })
        .collect();
    let unmeasured = (found.unmeasured.into_iter())
        .map(|(id, error)| Rejected {
            item: ItemRef::Footprint(id),
            error,
        })
        .collect();
    (violations, unmeasured)
}

/// `R2 is 1.2 mm outside the board outline` (or `R2 crosses the board
/// outline` when only an edge does) for a part outside the board on
/// `board`; `None` for any other finding.
pub fn describe_on(board: &PcbBoard, v: &Violation) -> Option<String> {
    if v.kind != ViolationKind::PartOutsideBoard {
        return None;
    }
    let part = (v.items.iter()).find_map(|item| match *item {
        ItemRef::Footprint(id) => board.footprints.iter().find(|f| f.uuid == id),
        _ => None,
    });
    let name = part.map_or("a part", |f| f.reference.as_str());
    Some(if v.measured_nm == 0 {
        format!("{name} crosses the board outline")
    } else {
        format!(
            "{name} is {} mm outside the board outline",
            mm(v.measured_nm)
        )
    })
}

#[cfg(test)]
#[path = "outside_board_tests.rs"]
mod tests;

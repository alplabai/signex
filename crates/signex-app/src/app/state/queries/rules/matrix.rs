//! What a cell of the class-to-class clearance matrix (#2398) falls back
//! to without its own rule, resolved by `signex-drc`. Behaviour:
//! `docs/DRC_RULES.md`, "Class matrix".

use std::collections::BTreeMap;

use signex_drc::{CopperObject, DrcRules};
use signex_drc_dsl::table::matrix::{CellKey, OBJECT_PAIRS};
use signex_types::net_class::{NetClass, first_matching_class};
use signex_types::pcb::PcbBoard;

use crate::app::state::{DocumentState, ProjectId};

/// Where a fallback is kept: the two classes in name order, and the index
/// of the object pair in [`OBJECT_PAIRS`] (`None` for the whole cell).
pub(crate) type DefaultKey = (String, String, Option<usize>);

/// What each cell falls back to without its rule, in nm.
pub(crate) type MatrixDefaults = BTreeMap<DefaultKey, i64>;

/// `key`'s place among the fallbacks.
pub(crate) fn default_key(key: &CellKey) -> DefaultKey {
    let (a, b) = if key.a <= key.b {
        (key.a.clone(), key.b.clone())
    } else {
        (key.b.clone(), key.a.clone())
    };
    let pair = key.pair.as_ref().and_then(|[x, y]| {
        OBJECT_PAIRS.iter().position(|[p, q]| {
            (x.as_str() == *p && y.as_str() == *q) || (x.as_str() == *q && y.as_str() == *p)
        })
    });
    (a, b, pair)
}

fn copper(word: &str) -> Option<CopperObject> {
    match word {
        "track" => Some(CopperObject::Track),
        "pad" => Some(CopperObject::Pad),
        "via" => Some(CopperObject::Via),
        _ => None,
    }
}

/// Each cell's fallback on the open board: what a net of one class and a
/// net of the other need with no class-pair rule, for the whole cell and
/// each object pair. A class with no net on the board has none.
pub(crate) fn board_defaults(
    rules: &DrcRules,
    board: &PcbBoard,
    classes: &[NetClass],
) -> MatrixDefaults {
    let sample = |class: &NetClass| {
        board
            .nets
            .iter()
            .find(|n| first_matching_class(classes, &n.name).is_some_and(|c| c.name == class.name))
            .map(|n| n.number)
    };
    let nets: Vec<(&str, Option<u32>)> = classes
        .iter()
        .map(|c| (c.name.as_str(), sample(c)))
        .collect();
    let mut out = MatrixDefaults::new();
    for (i, &(a, net_a)) in nets.iter().enumerate() {
        for &(b, net_b) in &nets[i..] {
            let (Some(net_a), Some(net_b)) = (net_a, net_b) else {
                continue;
            };
            let (x, y) = if a <= b { (a, b) } else { (b, a) };
            let whole = rules.pair_default(net_a, net_b, [None, None]);
            out.insert((x.to_string(), y.to_string(), None), whole);
            for (at, [p, q]) in OBJECT_PAIRS.iter().enumerate() {
                let objects = [copper(p), copper(q)];
                let value = rules.pair_default(net_a, net_b, objects);
                out.insert((x.to_string(), y.to_string(), Some(at)), value);
            }
        }
    }
    out
}

/// Each cell's fallback with no board open: the larger of the two
/// classes' clearances, where either sets one.
pub(crate) fn class_defaults(classes: &[NetClass]) -> MatrixDefaults {
    let mut out = MatrixDefaults::new();
    for (i, a) in classes.iter().enumerate() {
        for b in &classes[i..] {
            let most = a.clearance.max(b.clearance);
            let Ok(nm) = pcb_geom::mm_to_nm(most, "class clearance") else {
                continue;
            };
            if nm <= 0 {
                continue;
            }
            let (x, y) = if a.name <= b.name {
                (&a.name, &b.name)
            } else {
                (&b.name, &a.name)
            };
            out.insert((x.clone(), y.clone(), None), nm);
        }
    }
    out
}

impl DocumentState {
    /// The fallback of every cell of `id`'s matrix: resolved on the open
    /// board, else from the classes alone.
    pub(crate) fn rules_matrix_defaults(&self, id: ProjectId) -> MatrixDefaults {
        let classes = self.rules_net_classes(id);
        match (self.rules_resolved(id), self.rules_board(id)) {
            (Ok(rules), Some((_, board))) => board_defaults(&rules, board, classes),
            _ => class_defaults(classes),
        }
    }
}

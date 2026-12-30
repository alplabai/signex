//! What the pours of a board hold once filled, as a pour command and Repour
//! answer it.

use std::collections::BTreeSet;

use pcb_geom::ZoneFills;
use serde_json::{Value, json};
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

/// What each pour of `board` (each in `only`, when given) holds under
/// `fills`, in board order: its identity, net, layer and priority, whether
/// it is shelved (#2523) or unfilled (#2506; either way not filled), the
/// pieces and area of its copper, and the islands its rules dropped.
pub(crate) fn pour_report(
    board: &PcbBoard,
    fills: &ZoneFills,
    only: Option<&BTreeSet<Uuid>>,
) -> Vec<Value> {
    board
        .zones
        .iter()
        .enumerate()
        .filter(|(_, zone)| zone.is_pour())
        .filter(|(_, zone)| only.is_none_or(|wanted| wanted.contains(&zone.uuid)))
        .map(|(index, zone)| {
            let fill = fills.of(index).filter(|f| f.zone == zone.uuid);
            json!({
                "zone": zone.uuid.to_string(),
                "net": zone.net,
                "net_name": zone.net_name,
                "layer": zone.layer,
                "priority": zone.priority,
                "shelved": zone.shelved,
                "unfilled": zone.is_unfilled_pour(),
                "filled": fill.is_some(),
                "pieces": fill.map_or(0, |f| f.pieces.len()),
                "area_mm2": fill.map_or(0.0, |f| f.area_mm2()),
                "islands_removed": fill.map_or(0, |f| f.islands.len()),
            })
        })
        .collect()
}

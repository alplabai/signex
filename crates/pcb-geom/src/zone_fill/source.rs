//! Pours that fill with the copper their source file stored (#4540,
//! `Zone::source_fill`): the stored copper is their fill as it is, in every
//! output and check, until the pour fills here. [`source_fills_touched`]
//! names the marked pours an edit reaches, whose mark the engine drops in
//! that edit's step so they fill as usual. The rules: `docs/PCB_TOOLS.md`,
//! "Polygon Pour", "Fill from the source file".

use std::collections::{BTreeSet, HashSet};

use signex_types::pcb::{PcbBoard, Zone};
use signex_types::zone_source_fill::SourceFillPiece;
use uuid::Uuid;

use super::affected::{by_net, by_overlap, close_over_fill_order};
use super::changes::{Touch, changed_by, copper_changes};
use super::{Unfilled, ZoneFill, ring_nm, zone_area};
use crate::copper::layer_mask;
use crate::region::{Polygon, drawn_or_normalised, twice_signed_area};

/// The fill of the pour at `index` of `PcbBoard::zones`: the copper of
/// `pieces`, its stored fill, as it is. A piece with fewer than three
/// corners holds no copper and is left out, as is a hole with fewer; a
/// self-crossing ring is read as all it encloses, as a drawn outline is.
/// No island is dropped.
///
/// # Errors
///
/// [`Unfilled::NoCopperLayer`] for a pour on no copper layer, and
/// [`Unfilled::Outline`] for a point the geometry cannot hold: the stored
/// copper is then in no output and no check, as for any failed fill.
pub(super) fn stored_fill(
    index: usize,
    zone: &Zone,
    pieces: &[SourceFillPiece],
) -> Result<ZoneFill, Unfilled> {
    let layers = layer_mask(std::iter::once(zone.layer.as_str()));
    if layers == 0 {
        return Err(Unfilled::NoCopperLayer);
    }
    let mut copper = Vec::with_capacity(pieces.len());
    for piece in pieces.iter().filter(|piece| piece.outline.len() >= 3) {
        let outer = ring_nm(&piece.outline).ok_or(Unfilled::Outline)?;
        let holes = (piece.holes.iter())
            .filter(|hole| hole.len() >= 3)
            .map(|hole| ring_nm(hole))
            .collect::<Option<Vec<_>>>()
            .ok_or(Unfilled::Outline)?;
        let drawn = drawn_or_normalised(Polygon::new(outer, holes));
        copper.extend(drawn.into_iter().map(wound));
    }
    Ok(ZoneFill {
        zone: zone.uuid,
        index,
        net: zone.net,
        layers,
        pieces: copper,
        islands: Vec::new(),
        joined: Vec::new(),
    })
}

/// `polygon` wound as a computed fill is: the outer ring counter-clockwise
/// and the holes clockwise, every corner kept.
fn wound(mut polygon: Polygon) -> Polygon {
    if twice_signed_area(&polygon.outer) < 0 {
        polygon.outer.reverse();
    }
    for hole in &mut polygon.holes {
        if twice_signed_area(hole) > 0 {
            hole.reverse();
        }
    }
    polygon
}

/// The pours of `after` that still hold their source file's fill
/// (`Zone::has_source_fill`) and whose fill the change from `before` can
/// reach, in board order: they fill here from now on. Copper that changed
/// reaches them as it reaches a computed pour (`zones_affected_by`); a zone
/// that changed reaches the pours its old and its new outline meet, itself
/// among them. A change to a zone's lock or stored fill reaches nothing. A
/// change the fill reads across the board (the outline, a rule, the stack,
/// the board sketch, a zone order the boards cannot compare) reaches every
/// one; what it does not read (the dimensions, the rooms, the board
/// options) reaches none (#4575).
pub fn source_fills_touched(before: &PcbBoard, after: &PcbBoard) -> Vec<Uuid> {
    let marked = (after.zones.iter().enumerate()).filter(|(_, zone)| zone.has_source_fill());
    let marked: Vec<(usize, Uuid)> = marked.map(|(index, zone)| (index, zone.uuid)).collect();
    if marked.is_empty() {
        return Vec::new();
    }
    let reached = reached_pours(before, after);
    (marked.into_iter())
        .filter(|(index, _)| reached.as_ref().is_none_or(|set| set.contains(index)))
        .map(|(_, uuid)| uuid)
        .collect()
}

/// The pours of `after` (indices of `PcbBoard::zones`) whose fill the change
/// from `before` can reach; `None` when it reaches every pour.
fn reached_pours(before: &PcbBoard, after: &PcbBoard) -> Option<BTreeSet<usize>> {
    let mut changes = copper_changes(before, after)?;
    let zones = changed_by(&before.zones, &after.zones, |z| z.uuid, same_fill_inputs)?;
    let mut changed_ids = HashSet::with_capacity(zones.len());
    for zone in zones {
        changed_ids.insert(zone.uuid);
        let bounds = zone_area(zone).and_then(|area| area.bounds())?;
        let layers = match layer_mask(std::iter::once(zone.layer.as_str())) {
            // A rule area on no copper layer of its own can keep copper off
            // any of them.
            0 => u32::MAX,
            layers => layers,
        };
        changes.touches.push(Touch { layers, bounds });
    }
    let mut set = by_overlap(after, &changes);
    set.extend(by_net(after, &changes));
    set.extend(
        (after.zones.iter().enumerate())
            .filter(|(_, zone)| changed_ids.contains(&zone.uuid))
            .map(|(index, _)| index),
    );
    close_over_fill_order(after, &mut set);
    Some(set)
}

/// Whether two versions of a zone fill alike: every field the fill reads is
/// the same. The lock, the stored fill, the Net Blanket link and the keys
/// this build does not know are left out. Every field is named, so a new
/// one is a compile error until it is sorted.
fn same_fill_inputs(a: &Zone, b: &Zone) -> bool {
    let Zone {
        uuid,
        net,
        net_name,
        layer,
        outline,
        holes,
        priority,
        fill_type,
        thermal_relief,
        thermal_gap,
        thermal_width,
        clearance,
        edge_clearance,
        min_thickness,
        min_island_area,
        neck_width,
        remove_dead_islands,
        shelved,
        unfilled,
        source_fill: _,
        corners,
        corner_size,
        fill_mode,
        hatch_width,
        hatch_gap,
        blanket: _,
        keepout_forbids,
        locked: _,
        unknown: _,
    } = a;
    *uuid == b.uuid
        && *net == b.net
        && *net_name == b.net_name
        && *layer == b.layer
        && *outline == b.outline
        && *holes == b.holes
        && *priority == b.priority
        && *fill_type == b.fill_type
        && *thermal_relief == b.thermal_relief
        && *thermal_gap == b.thermal_gap
        && *thermal_width == b.thermal_width
        && *clearance == b.clearance
        && *edge_clearance == b.edge_clearance
        && *min_thickness == b.min_thickness
        && *min_island_area == b.min_island_area
        && *neck_width == b.neck_width
        && *remove_dead_islands == b.remove_dead_islands
        && *shelved == b.shelved
        && *unfilled == b.unfilled
        && *corners == b.corners
        && *corner_size == b.corner_size
        && *fill_mode == b.fill_mode
        && *hatch_width == b.hatch_width
        && *hatch_gap == b.hatch_gap
        && *keepout_forbids == b.keepout_forbids
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;

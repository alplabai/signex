//! Teardrops (#2408): add them where tracks of the chosen nets enter a pad
//! or via of their net, or remove them. A teardrop is a zone with the
//! teardrop fill (`signex_types::zone_teardrop`) on the track's net and
//! layer. Adding first removes the chosen nets' old teardrops, so running
//! it twice gives the same board. One undo step each. A locked teardrop
//! (#2582) is never removed or replaced: both tools leave it and count it
//! as skipped, and adding plans no new teardrop where a locked one sits.

use std::collections::BTreeSet;

use pcb_geom::teardrops;
use signex_types::pcb::{PcbBoard, Zone};
use signex_types::zone_teardrop::TEARDROP_FILL;
use uuid::Uuid;

use super::{ToolEdit, ToolRefusal, ToolReport};
use crate::pcb::command::BoardCommand;
use crate::pcb::items::{BoardItem, BoardItemId};
use crate::pcb::lock::locked_names;
use crate::pcb::placement::PlacementRefusal;

/// The teardrops of `nets` (`None`: every net) on `board`, built fresh, as
/// one edit that also removes the old ones of those nets. `ids` names each
/// new teardrop.
pub fn add_teardrops<F: Fn(u32, u32) -> i64>(
    board: &PcbBoard,
    nets: Option<&BTreeSet<u32>>,
    clearance: F,
    mut ids: impl FnMut() -> Uuid,
) -> Result<ToolEdit, ToolRefusal> {
    // The old teardrops are not obstacles of their own net; plan on the
    // board without them so a rerun lands on the same shapes.
    let old = old_teardrops(board, nets);
    let mut bare = board.clone();
    bare.zones.retain(|z| !old.contains(&z.uuid));
    let plan = teardrops(&bare, nets, clearance);
    let locked = locked_teardrops(board, nets);
    let (kept, planned): (Vec<_>, Vec<_>) = plan
        .drops
        .into_iter()
        .partition(|drop| locked.iter().any(|zone| sits_on(zone, drop)));
    let zones: Vec<Zone> = planned
        .into_iter()
        .map(|drop| teardrop_zone(board, ids(), drop))
        .collect();
    let mut commands = Vec::new();
    if !old.is_empty() {
        commands.push(BoardCommand::DeleteItems {
            items: old.iter().copied().map(BoardItemId::Zone).collect(),
        });
    }
    let report = ToolReport {
        added: zones.iter().map(|z| z.uuid).collect(),
        removed: old,
        skipped: plan.skipped + kept.len(),
        ..ToolReport::default()
    };
    if zones.is_empty() && report.skipped == 0 {
        return Err(ToolRefusal::NoTeardropPlace);
    }
    if !zones.is_empty() {
        commands.push(BoardCommand::AddItems {
            items: zones.into_iter().map(BoardItem::Zone).collect(),
        });
    }
    Ok(ToolEdit { commands, report })
}

/// Remove the teardrops of `nets` (`None`: every net), one undo step.
pub fn remove_teardrops(
    board: &PcbBoard,
    nets: Option<&BTreeSet<u32>>,
) -> Result<ToolEdit, ToolRefusal> {
    let old = old_teardrops(board, nets);
    let locked = locked_teardrops(board, nets);
    if old.is_empty() && !locked.is_empty() {
        let ids = locked.iter().map(|z| BoardItemId::Zone(z.uuid));
        return Err(PlacementRefusal::Locked(locked_names(board, ids)).into());
    }
    if old.is_empty() {
        return Err(ToolRefusal::NoTeardrops);
    }
    let skipped = locked.len();
    Ok(ToolEdit {
        commands: vec![BoardCommand::DeleteItems {
            items: old.iter().copied().map(BoardItemId::Zone).collect(),
        }],
        report: ToolReport {
            removed: old,
            skipped,
            ..ToolReport::default()
        },
    })
}

/// The teardrops of `nets` a tool may replace or remove: every one but the
/// locked ones.
fn old_teardrops(board: &PcbBoard, nets: Option<&BTreeSet<u32>>) -> Vec<Uuid> {
    teardrops_of(board, nets)
        .filter(|z| !z.locked)
        .map(|z| z.uuid)
        .collect()
}

/// The locked teardrops of `nets` (#2582), which both tools leave.
fn locked_teardrops<'a>(board: &'a PcbBoard, nets: Option<&BTreeSet<u32>>) -> Vec<&'a Zone> {
    teardrops_of(board, nets).filter(|z| z.locked).collect()
}

fn teardrops_of<'a>(
    board: &'a PcbBoard,
    nets: Option<&BTreeSet<u32>>,
) -> impl Iterator<Item = &'a Zone> {
    board
        .zones
        .iter()
        .filter(move |z| z.is_teardrop() && nets.is_none_or(|nets| nets.contains(&z.net)))
}

/// Whether the locked teardrop `zone` already widens the track end `drop`
/// would: same net and layer, and the same two corners at the pad, to
/// 1 µm.
fn sits_on(zone: &Zone, drop: &pcb_geom::Teardrop) -> bool {
    const SAME_MM: f64 = 1e-3;
    let near = |a: &signex_types::pcb::Point, b: &signex_types::pcb::Point| {
        (a.x - b.x).abs() < SAME_MM && (a.y - b.y).abs() < SAME_MM
    };
    zone.net == drop.net
        && zone.layer == drop.layer
        && zone.outline.len() >= 2
        && drop.outline.len() >= 2
        && drop.outline[..2]
            .iter()
            .zip(&zone.outline[..2])
            .all(|(d, z)| near(&d.to_mm(), z))
}

fn teardrop_zone(board: &PcbBoard, id: Uuid, drop: pcb_geom::Teardrop) -> Zone {
    let net_name = board
        .nets
        .iter()
        .find(|n| n.number == drop.net)
        .map(|n| n.name.clone())
        .unwrap_or_default();
    Zone {
        uuid: id,
        net: drop.net,
        net_name,
        layer: drop.layer,
        outline: drop.outline.into_iter().map(|p| p.to_mm()).collect(),
        holes: Vec::new(),
        priority: 0,
        fill_type: TEARDROP_FILL.into(),
        thermal_relief: false,
        thermal_gap: 0.0,
        thermal_width: 0.0,
        clearance: 0.0,
        min_thickness: 0.0,
        min_island_area: 0.0,
        neck_width: 0.0,
        remove_dead_islands: false,
        edge_clearance: None,
        shelved: false,
        unfilled: false,
        corners: Default::default(),
        corner_size: 0.0,
        fill_mode: Default::default(),
        hatch_width: 0.0,
        hatch_gap: 0.0,
        blanket: None,
        keepout_forbids: None,
        source_fill: None,
        unknown: Default::default(),
        locked: false,
    }
}

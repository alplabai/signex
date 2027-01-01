//! Area fields (#2393): the layer and net of a fill, solid region, polygon
//! pour, keepout or pour cutout, and a pour's clearance, minimum width, priority and
//! island rules (#2216), whether it is shelved (#2523) or unfilled
//! (#2506), its corners (#2578), its fill mode and hatch (#2579), and its
//! thermal relief (#2580).

use signex_types::format::{parse_pcb_layer, pcb_layer_token};
use signex_types::pad_thermal::is_thermal_length;
use signex_types::pcb::{PCB_THERMAL_BRIDGE_MM, PCB_THERMAL_GAP_MM, PcbBoard, Zone};
use signex_types::pcb_layer::PcbLayer;
use signex_types::zone_keepout::{KEEPOUT_FILL, keepout_copper, keepout_kind_flag};
use signex_types::zone_pour_shape::{PourCorners, PourFillMode};
use uuid::Uuid;

use super::{PrimitiveEditRefusal, finite};
use crate::pcb::{BoardCommand, BoardItem};

/// One field of the selected areas, set to an absolute value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ZoneEdit {
    /// A copper area or a pour cutout takes a copper layer; a keepout a
    /// copper or keep-out layer.
    Layer(PcbLayer),
    /// 0 is no net. A keepout or a pour cutout (#2871) has no net and is
    /// left as it is.
    Net(u32),
    /// A pour's clearance in mm; 0 follows the board's. Other areas are
    /// left as they are.
    Clearance(f64),
    /// A pour's own board-edge clearance in mm, from 0 (#4380), which takes
    /// the place of the board's edge rule for it; `None` clears it, so the
    /// pour follows the rule again. Other areas are left as they are.
    EdgeClearance(Option<f64>),
    /// A pour's minimum copper width in mm. Other areas are left as they
    /// are.
    MinThickness(f64),
    /// A pour's priority (#2216): a higher one fills first. A whole number
    /// from 0. Other areas are left as they are.
    Priority(f64),
    /// The smallest island, in mm², a pour keeps; 0 keeps every island.
    /// Other areas are left as they are.
    MinIslandArea(f64),
    /// The width, in mm, under which a pour cuts away the copper of its
    /// fill before islands go (#4371); 0 cuts nothing. Other areas are
    /// left as they are.
    NeckWidth(f64),
    /// Whether a pour drops islands touching no copper of its net. Other
    /// areas are left as they are.
    RemoveDeadIslands(bool),
    /// Whether a pour is shelved (#2523): it keeps its outline and settings
    /// but holds no copper. Other areas are left as they are.
    Shelved(bool),
    /// Whether a pour is unfilled (#2506): it keeps its outline and settings
    /// but holds no copper until the next Repour. Other areas are left as
    /// they are.
    Unfilled(bool),
    /// How a pour's fill shapes the convex corners of its outline (#2578).
    /// Other areas are left as they are.
    Corners(PourCorners),
    /// A pour's corner radius or chamfer, in mm, from 0. Other areas are
    /// left as they are.
    CornerSize(f64),
    /// Solid or hatched copper (#2579). Other areas are left as they are.
    FillMode(PourFillMode),
    /// A hatched pour's line width and the gap between lines, in mm, from
    /// 0 (0 uses the default). Other areas are left as they are.
    HatchWidth(f64),
    HatchGap(f64),
    /// Whether a pour joins the pads of its net through thermal relief
    /// spokes (#2580). Switching it on sets a stored gap or spoke width that
    /// is no length above 0 to the default, so the panel shows what the
    /// fill uses. Other areas are left as they are.
    ThermalRelief(bool),
    /// A pour's spoke width in mm, above 0. Other areas are left as they
    /// are.
    ThermalSpokeWidth(f64),
    /// What a keepout keeps out (#4355); a set with no kind is refused.
    /// Other areas are left as they are.
    KeepoutKinds(signex_types::sketch::attr::KeepoutKinds),
    /// One kind a keepout keeps out, by its name (`keepout_kind_flag`),
    /// switched on or off on each keepout's own set (#4357), so keepouts
    /// of differing sets change only in that kind. A set left with no kind
    /// is refused; an unknown name and other areas are left as they are.
    KeepoutKind {
        name: &'static str,
        on: bool,
    },
    /// A pour's thermal air gap in mm, above 0. Other areas are left as
    /// they are.
    ThermalAirGap(f64),
}

/// Whether `layer` can hold `zone`: copper for a copper area, a layer that
/// keeps copper clear for a keepout.
pub fn zone_layer_allowed(zone: &Zone, layer: PcbLayer) -> bool {
    if zone.fill_type == KEEPOUT_FILL {
        keepout_copper(layer).is_some()
    } else {
        layer.is_copper()
    }
}

/// The command setting `edit` on every area in `zones`.
pub fn zone_edit_command(
    board: &PcbBoard,
    zones: &[Uuid],
    edit: ZoneEdit,
) -> Result<Option<BoardCommand>, PrimitiveEditRefusal> {
    zone_edits_command(board, zones, &[edit])
}

/// The command setting every edit of `edits`, in order, on every area in
/// `zones`: one replace, so one undo step. A refused edit refuses all, and
/// so does a locked area (#2582), unless every edit is Unfill: whether a
/// pour holds copper is its fill state, not a setting the lock keeps.
pub fn zone_edits_command(
    board: &PcbBoard,
    zones: &[Uuid],
    edits: &[ZoneEdit],
) -> Result<Option<BoardCommand>, PrimitiveEditRefusal> {
    if zones.is_empty() {
        return Err(PrimitiveEditRefusal::Empty);
    }
    let fill_state_only = edits.iter().all(|e| matches!(e, ZoneEdit::Unfilled(_)));
    let mut changed = Vec::new();
    for id in zones {
        let old = board
            .zones
            .iter()
            .find(|z| z.uuid == *id)
            .ok_or(PrimitiveEditRefusal::Gone)?;
        if old.locked && !fill_state_only {
            return Err(PrimitiveEditRefusal::ItemLocked);
        }
        let mut new = old.clone();
        for &edit in edits {
            apply_zone_edit(board, &mut new, edit)?;
        }
        if new != *old {
            changed.push(BoardItem::Zone(new));
        }
    }
    Ok((!changed.is_empty()).then_some(BoardCommand::ReplaceItems { items: changed }))
}

/// Set `edit` on `zone`, as [`zone_edit_command`] does on each area. The
/// placement tools use it for the area about to be placed.
pub fn apply_zone_edit(
    board: &PcbBoard,
    zone: &mut Zone,
    edit: ZoneEdit,
) -> Result<(), PrimitiveEditRefusal> {
    let has_no_net = zone.fill_type == KEEPOUT_FILL || zone.is_pour_cutout();
    if let ZoneEdit::Clearance(v)
    | ZoneEdit::MinThickness(v)
    | ZoneEdit::MinIslandArea(v)
    | ZoneEdit::NeckWidth(v)
    | ZoneEdit::Priority(v)
    | ZoneEdit::CornerSize(v)
    | ZoneEdit::HatchWidth(v)
    | ZoneEdit::HatchGap(v)
    | ZoneEdit::EdgeClearance(Some(v)) = edit
        && finite(v)? < 0.0
    {
        return Err(PrimitiveEditRefusal::Negative);
    }
    // The fill and the check could not hold it and would read 0 (#4380).
    if let ZoneEdit::EdgeClearance(Some(v)) = edit
        && pcb_geom::mm_to_nm(v, "zone.edge_clearance").is_err()
    {
        return Err(PrimitiveEditRefusal::TooLarge);
    }
    if let ZoneEdit::Priority(v) = edit
        && (v.fract() != 0.0 || v > f64::from(u32::MAX))
    {
        return Err(PrimitiveEditRefusal::NotWhole);
    }
    if let ZoneEdit::ThermalSpokeWidth(v) | ZoneEdit::ThermalAirGap(v) = edit
        && !is_thermal_length(finite(v)?)
    {
        return Err(PrimitiveEditRefusal::NotPositive);
    }
    if let ZoneEdit::KeepoutKinds(kinds) = edit
        && kinds.is_empty()
    {
        return Err(PrimitiveEditRefusal::NoKeepoutKind);
    }
    match edit {
        ZoneEdit::Layer(layer) => {
            if !zone_layer_allowed(zone, layer) {
                return Err(PrimitiveEditRefusal::LayerNotAllowed);
            }
            if parse_pcb_layer(&zone.layer) != Some(layer) {
                zone.layer = pcb_layer_token(layer);
            }
        }
        ZoneEdit::Net(_) if has_no_net => {}
        ZoneEdit::Net(net) => {
            zone.net = net;
            zone.net_name = board
                .nets
                .iter()
                .find(|n| n.number == net && net != 0)
                .map(|n| n.name.clone())
                .unwrap_or_default();
        }
        ZoneEdit::Clearance(_)
        | ZoneEdit::EdgeClearance(_)
        | ZoneEdit::MinThickness(_)
        | ZoneEdit::Priority(_)
        | ZoneEdit::MinIslandArea(_)
        | ZoneEdit::NeckWidth(_)
        | ZoneEdit::RemoveDeadIslands(_)
        | ZoneEdit::Shelved(_)
        | ZoneEdit::Unfilled(_)
        | ZoneEdit::Corners(_)
        | ZoneEdit::CornerSize(_)
        | ZoneEdit::FillMode(_)
        | ZoneEdit::HatchWidth(_)
        | ZoneEdit::HatchGap(_)
        | ZoneEdit::ThermalRelief(_)
        | ZoneEdit::ThermalSpokeWidth(_)
        | ZoneEdit::ThermalAirGap(_)
            if !zone.is_pour() => {}
        ZoneEdit::Clearance(v) => zone.clearance = v,
        ZoneEdit::EdgeClearance(v) => zone.edge_clearance = v,
        ZoneEdit::MinThickness(v) => zone.min_thickness = v,
        // Checked above: a whole number from 0 within `u32`.
        ZoneEdit::Priority(v) => zone.priority = v as u32,
        ZoneEdit::MinIslandArea(v) => zone.min_island_area = v,
        ZoneEdit::NeckWidth(v) => zone.neck_width = v,
        ZoneEdit::RemoveDeadIslands(on) => zone.remove_dead_islands = on,
        ZoneEdit::Shelved(on) => zone.shelved = on,
        // A shelved pour holds no copper already; Unshelve brings it back
        // as it was.
        ZoneEdit::Unfilled(_) if zone.shelved => {}
        ZoneEdit::Unfilled(on) => zone.unfilled = on,
        ZoneEdit::Corners(corners) => zone.corners = corners,
        ZoneEdit::CornerSize(v) => zone.corner_size = v,
        ZoneEdit::FillMode(mode) => zone.fill_mode = mode,
        ZoneEdit::HatchWidth(v) => zone.hatch_width = v,
        ZoneEdit::HatchGap(v) => zone.hatch_gap = v,
        ZoneEdit::ThermalRelief(on) => {
            zone.thermal_relief = on;
            if on && !is_thermal_length(zone.thermal_gap) {
                zone.thermal_gap = PCB_THERMAL_GAP_MM;
            }
            if on && !is_thermal_length(zone.thermal_width) {
                zone.thermal_width = PCB_THERMAL_BRIDGE_MM;
            }
        }
        ZoneEdit::ThermalSpokeWidth(v) => zone.thermal_width = v,
        ZoneEdit::ThermalAirGap(v) => zone.thermal_gap = v,
        ZoneEdit::KeepoutKinds(_) if zone.fill_type != KEEPOUT_FILL => {}
        ZoneEdit::KeepoutKinds(kinds) => zone.set_keepout_kinds(kinds),
        ZoneEdit::KeepoutKind { .. } if zone.fill_type != KEEPOUT_FILL => {}
        ZoneEdit::KeepoutKind { name, on } => {
            let mut kinds = zone.keepout_kinds();
            if let Some(flag) = keepout_kind_flag(&mut kinds, name) {
                *flag = on;
            }
            if kinds.is_empty() {
                return Err(PrimitiveEditRefusal::NoKeepoutKind);
            }
            zone.set_keepout_kinds(kinds);
        }
    }
    Ok(())
}

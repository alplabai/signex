//! The optional `[free]` section of a `.snxpcb` (#2373): the board's free
//! arcs, pads and dimensions (`pcb_free::FreePrimitives`).
//!
//! Written only when the board has any, so a board without them re-saves
//! byte-identical and a file from before the section loads unchanged.
//! Lengths are integer nm like every other on-disk geometry; a pad's turn
//! and corner ratio are plain numbers, as in the `pads` rows.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::FormatError;
use super::board_dimension::{self, DIMENSIONS, DimensionRaw};
use super::finite_toml;
use super::pad_ring_cells::{read_removed_rings, removed_rings_cell};
use super::pad_shape_cells::{
    check_pad_side, check_shape, delta_cell, outline_cell, read_delta, read_outline,
    refuse_negative_pad_size, refuse_unreadable_shape,
};
use super::pad_slot_cells::{drill_slot_cell, read_drill_slot};
use super::pcb_cells::{LAYER_SIZES_COLUMN, layer_sizes_cell, read_layer_sizes};
use super::row_field_error;
use super::units::{NonFiniteField, checked_nm_point, checked_nm_to_mm, mm_to_nm};
use crate::pcb::{DrillDef, Pad, PadNet, PadShape, PadType, PcbBoard};
use crate::pcb_arc::TrackArc;
use crate::pcb_end_cap::EndCap;
use crate::pcb_free::FreePrimitives;

const ARCS: &str = "free.arcs";
const PADS: &str = "free.pads";

/// `[free]` as stored.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(in crate::format) struct FreeRaw {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    arcs: Vec<ArcRaw>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pads: Vec<PadRaw>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dimensions: Vec<DimensionRaw>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ArcRaw {
    uuid: Uuid,
    start_x: i64,
    start_y: i64,
    mid_x: i64,
    mid_y: i64,
    end_x: i64,
    end_y: i64,
    width: i64,
    layer: String,
    #[serde(default)]
    net: u32,
    // The `snxpcb/1.15` keys are written in this order: `locked`, then
    // `end_cap`.
    /// The lock (#2582); absent when off.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    locked: bool,
    /// The arc's end cap (#2575, `snxpcb/1.15`); absent for Round.
    #[serde(default, skip_serializing_if = "EndCap::is_round")]
    end_cap: EndCap,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PadRaw {
    uuid: Uuid,
    #[serde(default)]
    number: String,
    pad_type: PadType,
    shape: PadShape,
    x: i64,
    y: i64,
    size_x: i64,
    size_y: i64,
    /// The hole's diameter; absent for a pad with none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drill: Option<i64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    drill_shape: String,
    #[serde(default)]
    layers: Vec<String>,
    #[serde(default)]
    net: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    net_name: String,
    #[serde(default)]
    roundrect_ratio: f64,
    #[serde(default)]
    rotation: f64,
    #[serde(default)]
    net_locked: bool,
    /// Per-layer copper sizes (#2401), in the `pads` rows' `layer_sizes`
    /// cell form; absent for one size on every layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layer_sizes: Option<String>,
    /// A trapezoid's delta and a custom pad's outline (#2242), in the
    /// `pads` rows' cell forms; absent when the pad has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    trapezoid_delta: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    custom_outline: Option<String>,
    /// A slotted drill's length and turn (#3128), in the `pads` rows'
    /// `drill_slot` cell form; absent for a pad without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drill_slot: Option<String>,
    /// The removed rings (#3499), in the `pads` rows' `removed_rings` cell
    /// form; absent for a pad with every ring.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    removed_rings: Option<String>,
}

/// The free primitives of the file; none when it has no section.
pub(in crate::format) fn read(raw: Option<FreeRaw>) -> Result<FreePrimitives, FormatError> {
    let Some(raw) = raw else {
        return Ok(FreePrimitives::default());
    };
    let arcs = raw
        .arcs
        .into_iter()
        .enumerate()
        .map(|(row, a)| {
            let point = |x, y| checked_nm_point(ARCS, row, x, y);
            Ok(TrackArc {
                uuid: a.uuid,
                start: point((a.start_x, "start_x"), (a.start_y, "start_y"))?,
                mid: point((a.mid_x, "mid_x"), (a.mid_y, "mid_y"))?,
                end: point((a.end_x, "end_x"), (a.end_y, "end_y"))?,
                width: checked_nm_to_mm(a.width, ARCS, row, "width")?,
                layer: a.layer,
                net: a.net,
                locked: a.locked,
                end_cap: a.end_cap,
            })
        })
        .collect::<Result<_, FormatError>>()?;
    let pads = raw
        .pads
        .into_iter()
        .enumerate()
        .map(|(row, pad)| read_pad(row, pad))
        .collect::<Result<_, _>>()?;
    let dimensions = raw
        .dimensions
        .into_iter()
        .enumerate()
        .map(|(row, d)| board_dimension::read(row, d))
        .collect::<Result<_, _>>()?;
    Ok(FreePrimitives {
        arcs,
        pads,
        dimensions,
    })
}

/// A malformed `layer_sizes` is a load error, as in the `pads` rows: read as
/// no sizes, it would draw and check copper that is not there.
fn read_pad(row: usize, p: PadRaw) -> Result<Pad, FormatError> {
    let layer_sizes = match p.layer_sizes.as_deref() {
        None | Some("") => None,
        Some(cell) => Some(read_layer_sizes(cell).ok_or_else(|| {
            row_field_error(
                PADS,
                row,
                LAYER_SIZES_COLUMN,
                cell,
                "per-layer sizes must be top=..;middle=..;bottom=.. or <copper layer>=..;.. \
                 with positive whole-nm sizes",
            )
        })?),
    };
    let width = p
        .drill
        .map(|d| checked_nm_to_mm(d, PADS, row, "drill"))
        .transpose()?;
    let slot = read_drill_slot(p.drill_slot.as_deref(), width, PADS, row)?;
    let removed_rings = p.removed_rings;
    check_pad_side(p.size_x, PADS, row, "size_x")?;
    check_pad_side(p.size_y, PADS, row, "size_y")?;
    let point = |x, y| checked_nm_point(PADS, row, x, y);
    let mut pad = Pad {
        uuid: p.uuid,
        number: p.number,
        pad_type: p.pad_type,
        shape: p.shape,
        position: point((p.x, "x"), (p.y, "y"))?,
        size: point((p.size_x, "size_x"), (p.size_y, "size_y"))?,
        drill: width.map(|diameter| DrillDef {
            diameter,
            shape: p.drill_shape,
            slot,
        }),
        layers: p.layers,
        net: (p.net != 0).then_some(PadNet {
            number: p.net,
            name: p.net_name,
        }),
        roundrect_ratio: p.roundrect_ratio,
        rotation: p.rotation,
        trapezoid_delta: read_delta(p.trapezoid_delta.as_deref(), PADS, row)?,
        custom_outline: read_outline(p.custom_outline.as_deref(), PADS, row)?,
        net_locked: p.net_locked,
        thermal: Default::default(),
        mask: Default::default(),
        layer_sizes,
        removed_rings: Vec::new(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    };
    pad.removed_rings = read_removed_rings(removed_rings.as_deref(), PADS, row)?;
    check_shape(&pad, PADS, row)?;
    Ok(pad)
}

/// Whether a dimension of `free` has a kind this build does not know
/// (#2906): the board opens read-only.
pub(in crate::format) fn has_unknown_dimension_kind(free: &FreePrimitives) -> bool {
    free.dimensions.iter().any(|d| d.unknown_kind.is_some())
}

/// Append `[free]` to `out`; nothing for a board without free primitives.
/// A dimension of a kind this build does not know is refused: this build
/// cannot tell which of its keys it would drop.
pub(in crate::format) fn write(out: &mut String, board: &PcbBoard) -> Result<(), FormatError> {
    let free = &board.free;
    if free.is_empty() {
        return Ok(());
    }
    if let Some((row, kind)) = (free.dimensions.iter().enumerate())
        .find_map(|(row, d)| d.unknown_kind.as_ref().map(|kind| (row, kind)))
    {
        return Err(FormatError::UnwritableField {
            block: DIMENSIONS.to_string(),
            row,
            field: "kind".to_string(),
            value: kind.clone(),
            why: "this build does not know the dimension kind; the board is read-only".to_string(),
        });
    }
    let refuse = super::non_finite_error;
    let arcs = free
        .arcs
        .iter()
        .enumerate()
        .map(|(row, a)| write_arc(a).map_err(|e| refuse(ARCS, row, e)))
        .collect::<Result<_, _>>()?;
    let pads = free
        .pads
        .iter()
        .enumerate()
        .map(|(row, p)| {
            refuse_negative_pad_size(p, PADS, row)?;
            write_pad(p).map_err(|e| refuse(PADS, row, e))
        })
        .collect::<Result<_, _>>()?;
    let dimensions = free
        .dimensions
        .iter()
        .enumerate()
        .map(|(row, d)| board_dimension::write(d).map_err(|e| refuse(DIMENSIONS, row, e)))
        .collect::<Result<_, _>>()?;
    #[derive(Serialize)]
    struct Wrapper {
        free: FreeRaw,
    }
    let wrapper = Wrapper {
        free: FreeRaw {
            arcs,
            pads,
            dimensions,
        },
    };
    // The pads' turn and corner ratio are the only floats left.
    finite_toml::ensure_finite(&wrapper)?;
    out.push('\n');
    out.push_str(&toml::to_string_pretty(&wrapper)?);
    Ok(())
}

fn write_arc(a: &TrackArc) -> Result<ArcRaw, NonFiniteField> {
    Ok(ArcRaw {
        uuid: a.uuid,
        start_x: mm_to_nm(a.start.x, "start_x")?,
        start_y: mm_to_nm(a.start.y, "start_y")?,
        mid_x: mm_to_nm(a.mid.x, "mid_x")?,
        mid_y: mm_to_nm(a.mid.y, "mid_y")?,
        end_x: mm_to_nm(a.end.x, "end_x")?,
        end_y: mm_to_nm(a.end.y, "end_y")?,
        width: mm_to_nm(a.width, "width")?,
        layer: a.layer.clone(),
        net: a.net,
        locked: a.locked,
        end_cap: a.end_cap,
    })
}

fn write_pad(p: &Pad) -> Result<PadRaw, NonFiniteField> {
    refuse_unreadable_shape(p)?;
    // A free pad has no thermal key yet (#2593 sets footprint pads only): its
    // own values would be lost, so the save is refused instead. No edit or
    // load gives a free pad values (`set_pad_thermal_relief` takes footprint
    // pads, the reader none), so this guard is unreachable today and keeps
    // the generic error; `pcb_pad_thermal_tests` pins it.
    if !p.thermal.is_rule() {
        return Err(NonFiniteField("thermal"));
    }
    // Likewise a free pad has no mask expansion key (#3228 sets placed pads
    // only), and no edit gives it one.
    if !p.mask.is_rule() {
        return Err(NonFiniteField("mask_expansion"));
    }
    let drill = p
        .drill
        .as_ref()
        .map(|d| mm_to_nm(d.diameter, "drill"))
        .transpose()?;
    Ok(PadRaw {
        uuid: p.uuid,
        number: p.number.clone(),
        pad_type: p.pad_type,
        shape: p.shape,
        x: mm_to_nm(p.position.x, "x")?,
        y: mm_to_nm(p.position.y, "y")?,
        size_x: mm_to_nm(p.size.x, "size_x")?,
        size_y: mm_to_nm(p.size.y, "size_y")?,
        drill,
        drill_shape: p
            .drill
            .as_ref()
            .map(|d| d.shape.clone())
            .unwrap_or_default(),
        layers: p.layers.clone(),
        net: p.net.as_ref().map_or(0, |n| n.number),
        net_name: p.net.as_ref().map(|n| n.name.clone()).unwrap_or_default(),
        roundrect_ratio: p.roundrect_ratio,
        rotation: p.rotation,
        net_locked: p.net_locked,
        layer_sizes: p.layer_sizes.as_ref().map(layer_sizes_cell).transpose()?,
        trapezoid_delta: delta_cell(p)?,
        custom_outline: outline_cell(p)?,
        drill_slot: drill_slot_cell(p.drill.as_ref())?,
        removed_rings: removed_rings_cell(&p.removed_rings)?,
    })
}

//! PCB bulk-row DTOs (`[footprints]` / `[pads]` / `[tracks]` /
//! `[vias]` TSV blocks) and their model translation.
//!
//! Holds the flat row schemas — [`PcbFootprintRow`], [`PcbPadRow`],
//! [`PcbTrackRow`], [`PcbViaRow`] — plus their [`SnxTable`] impls, the
//! PCB-side enum string codecs, and the `Footprint` / `Pad` /
//! `Segment` / `Via` ↔ row translation. Pure code motion out of
//! `mod.rs`; the row types stay `pub` (public surface via the `format`
//! re-exports), the translation helpers are `pub(in crate::format)` so
//! the container `SnxPcb` can reach them.

use super::extras::{FootprintExtras, PadExtras};
use super::pad_mask_cells::{take_mask_cell, with_mask_cell};
use super::pad_ring_cells::{take_removed_rings_cell, with_removed_rings_cell};
use super::pad_shape_cells::{
    check_shape, refuse_unreadable_shape, take_shape_cells, with_shape_cells,
};
use super::pad_slot_cells::{take_drill_slot_cell, with_drill_slot_cell};
use super::pad_thermal_cells::{take_thermal_cell, with_thermal_cell};
use super::pcb_cells::{
    take_layer_sizes_cell, take_locked_cell, take_net_locked_cell, take_rotation_cell,
    with_layer_sizes_cell, with_locked_cell, with_net_locked_cell, with_rotation_cell,
};
use super::pcb_row_columns::{take_track_cells, take_via_cells, with_track_cells, with_via_cells};
use super::tsv::{format_f64, parse_f64, parse_nm, parse_uuid};
use super::units::{NonFiniteField, mm_to_nm, nm_to_mm};
use super::unknown_columns::impl_unknown_columns_accessors;
use super::*;
use crate::part::FootprintSourceRef;
use crate::pcb::{
    DrillDef, Footprint, Pad, PadNet, PadShape, PadType, Point as PcbPoint, Segment, SymbolLink,
    Via, ViaType,
};
use crate::pcb_layer::{CopperLayer, InnerCopper, MechanicalLayer, PcbLayer, TechnicalLayer};
use crate::schematic::InstancePath;
use uuid::Uuid;

/// Bulk row for one [`Footprint`] in the `[footprints]` block.
#[derive(Debug, Clone, PartialEq)]
pub struct PcbFootprintRow {
    pub uuid: Uuid,
    pub ref_des: String,
    pub library: String,
    pub pos_x: i64,
    pub pos_y: i64,
    pub rotation: f64,
    pub layer: String,
    pub value: String,
    pub unknown_columns: UnknownColumns,
}

impl SnxTable for PcbFootprintRow {
    fn columns() -> &'static [&'static str] {
        &[
            "uuid", "ref", "library", "pos_x", "pos_y", "rotation", "layer", "value",
        ]
    }

    fn to_row(&self) -> Result<Vec<String>, NonFiniteField> {
        Ok(vec![
            self.uuid.to_string(),
            self.ref_des.clone(),
            self.library.clone(),
            self.pos_x.to_string(),
            self.pos_y.to_string(),
            format_f64(self.rotation, "rotation")?,
            self.layer.clone(),
            self.value.clone(),
        ])
    }

    impl_unknown_columns_accessors!();

    fn from_row(values: &[&str], block: &str, row: usize) -> Result<Self, FormatError> {
        Ok(PcbFootprintRow {
            uuid: parse_uuid(values[0], block, row, "uuid")?,
            ref_des: values[1].to_string(),
            library: values[2].to_string(),
            pos_x: parse_nm(values[3], block, row, "pos_x")?,
            pos_y: parse_nm(values[4], block, row, "pos_y")?,
            rotation: parse_f64(values[5], block, row, "rotation")?,
            layer: values[6].to_string(),
            value: values[7].to_string(),
            unknown_columns: UnknownColumns::default(),
        })
    }
}

/// Bulk row for one [`Pad`] in the `[pads]` block. The row is keyed
/// to its parent footprint by `footprint_ref`: the footprint's uuid in
/// format 1.1 (designators are not unique), or its reference designator in
/// 1.0 files, which the reader still accepts.
#[derive(Debug, Clone, PartialEq)]
pub struct PcbPadRow {
    pub uuid: Uuid,
    pub footprint_ref: String,
    pub pin: String,
    pub pos_x: i64,
    pub pos_y: i64,
    pub size_x: i64,
    pub size_y: i64,
    pub pad_type: String,
    pub shape: String,
    pub layers: String,
    pub drill: i64,
    pub net_number: u32,
    pub net_name: String,
    pub roundrect_ratio: f64,
    pub unknown_columns: UnknownColumns,
}

impl SnxTable for PcbPadRow {
    fn columns() -> &'static [&'static str] {
        &[
            "uuid",
            "footprint_ref",
            "pin",
            "pos_x",
            "pos_y",
            "size_x",
            "size_y",
            "pad_type",
            "shape",
            "layers",
            "drill",
            "net_number",
            "net_name",
            "roundrect_ratio",
        ]
    }

    fn to_row(&self) -> Result<Vec<String>, NonFiniteField> {
        Ok(vec![
            self.uuid.to_string(),
            self.footprint_ref.clone(),
            self.pin.clone(),
            self.pos_x.to_string(),
            self.pos_y.to_string(),
            self.size_x.to_string(),
            self.size_y.to_string(),
            self.pad_type.clone(),
            self.shape.clone(),
            self.layers.clone(),
            self.drill.to_string(),
            self.net_number.to_string(),
            self.net_name.clone(),
            format_f64(self.roundrect_ratio, "roundrect_ratio")?,
        ])
    }

    impl_unknown_columns_accessors!();

    fn from_row(values: &[&str], block: &str, row: usize) -> Result<Self, FormatError> {
        Ok(PcbPadRow {
            uuid: parse_uuid(values[0], block, row, "uuid")?,
            footprint_ref: values[1].to_string(),
            pin: values[2].to_string(),
            pos_x: parse_nm(values[3], block, row, "pos_x")?,
            pos_y: parse_nm(values[4], block, row, "pos_y")?,
            size_x: parse_nm(values[5], block, row, "size_x")?,
            size_y: parse_nm(values[6], block, row, "size_y")?,
            pad_type: values[7].to_string(),
            shape: values[8].to_string(),
            layers: values[9].to_string(),
            drill: parse_nm(values[10], block, row, "drill")?,
            net_number: values[11].parse().map_err(|e: std::num::ParseIntError| {
                FormatError::TsvFieldParse {
                    block: block.to_string(),
                    row,
                    field: "net_number".to_string(),
                    message: e.to_string(),
                }
            })?,
            net_name: values[12].to_string(),
            roundrect_ratio: parse_f64(values[13], block, row, "roundrect_ratio")?,
            unknown_columns: UnknownColumns::default(),
        })
    }
}

/// Bulk row for one [`Segment`] in the `[tracks]` block.
#[derive(Debug, Clone, PartialEq)]
pub struct PcbTrackRow {
    pub uuid: Uuid,
    pub net: u32,
    pub layer: String,
    pub width: i64,
    pub start_x: i64,
    pub start_y: i64,
    pub end_x: i64,
    pub end_y: i64,
    pub unknown_columns: UnknownColumns,
}

impl SnxTable for PcbTrackRow {
    fn columns() -> &'static [&'static str] {
        &[
            "uuid", "net", "layer", "width", "start_x", "start_y", "end_x", "end_y",
        ]
    }

    fn to_row(&self) -> Result<Vec<String>, NonFiniteField> {
        Ok(vec![
            self.uuid.to_string(),
            self.net.to_string(),
            self.layer.clone(),
            self.width.to_string(),
            self.start_x.to_string(),
            self.start_y.to_string(),
            self.end_x.to_string(),
            self.end_y.to_string(),
        ])
    }

    impl_unknown_columns_accessors!();

    fn from_row(values: &[&str], block: &str, row: usize) -> Result<Self, FormatError> {
        Ok(PcbTrackRow {
            uuid: parse_uuid(values[0], block, row, "uuid")?,
            net: values[1].parse().map_err(|e: std::num::ParseIntError| {
                FormatError::TsvFieldParse {
                    block: block.to_string(),
                    row,
                    field: "net".to_string(),
                    message: e.to_string(),
                }
            })?,
            layer: values[2].to_string(),
            width: parse_nm(values[3], block, row, "width")?,
            start_x: parse_nm(values[4], block, row, "start_x")?,
            start_y: parse_nm(values[5], block, row, "start_y")?,
            end_x: parse_nm(values[6], block, row, "end_x")?,
            end_y: parse_nm(values[7], block, row, "end_y")?,
            unknown_columns: UnknownColumns::default(),
        })
    }
}

/// Bulk row for one [`Via`] in the `[vias]` block.
#[derive(Debug, Clone, PartialEq)]
pub struct PcbViaRow {
    pub uuid: Uuid,
    pub net: u32,
    pub pos_x: i64,
    pub pos_y: i64,
    pub drill: i64,
    pub diameter: i64,
    pub layers: String,
    pub via_type: String,
    pub unknown_columns: UnknownColumns,
}

impl SnxTable for PcbViaRow {
    fn columns() -> &'static [&'static str] {
        &[
            "uuid", "net", "pos_x", "pos_y", "drill", "diameter", "layers", "via_type",
        ]
    }

    fn to_row(&self) -> Result<Vec<String>, NonFiniteField> {
        Ok(vec![
            self.uuid.to_string(),
            self.net.to_string(),
            self.pos_x.to_string(),
            self.pos_y.to_string(),
            self.drill.to_string(),
            self.diameter.to_string(),
            self.layers.clone(),
            self.via_type.clone(),
        ])
    }

    impl_unknown_columns_accessors!();

    fn from_row(values: &[&str], block: &str, row: usize) -> Result<Self, FormatError> {
        Ok(PcbViaRow {
            uuid: parse_uuid(values[0], block, row, "uuid")?,
            net: values[1].parse().map_err(|e: std::num::ParseIntError| {
                FormatError::TsvFieldParse {
                    block: block.to_string(),
                    row,
                    field: "net".to_string(),
                    message: e.to_string(),
                }
            })?,
            pos_x: parse_nm(values[2], block, row, "pos_x")?,
            pos_y: parse_nm(values[3], block, row, "pos_y")?,
            drill: parse_nm(values[4], block, row, "drill")?,
            diameter: parse_nm(values[5], block, row, "diameter")?,
            layers: values[6].to_string(),
            via_type: values[7].to_string(),
            unknown_columns: UnknownColumns::default(),
        })
    }
}

// ---------------------------------------------------------------------------
// Enum string codecs
// ---------------------------------------------------------------------------

// Strict, as the pad shape: an unknown type read as `thru` would drill a
// hole the file never had.
crate::token_enum! {
    fn pad_type_str / parse_pad_type for PadType, strict {
        Thru => "thru",
        Smd => "smd",
        Connect => "connect",
        NpThru => "np_thru",
    }
}

fn pad_shape_str(shape: PadShape) -> &'static str {
    match shape {
        PadShape::Circle => "circle",
        PadShape::Rect => "rect",
        PadShape::Oval => "oval",
        PadShape::RoundRect => "roundrect",
        PadShape::Trapezoid => "trapezoid",
        PadShape::Custom => "custom",
    }
}

/// An unknown shape token is a load error naming the field and the value:
/// reading it as some other shape would draw and hit-test the wrong copper.
fn parse_pad_shape(text: &str, block: &str, row: usize) -> Result<PadShape, FormatError> {
    Ok(match text {
        "circle" => PadShape::Circle,
        "rect" => PadShape::Rect,
        "oval" => PadShape::Oval,
        "roundrect" => PadShape::RoundRect,
        "trapezoid" => PadShape::Trapezoid,
        "custom" => PadShape::Custom,
        other => {
            return Err(row_field_error(
                block,
                row,
                "shape",
                other,
                "not a pad shape (circle, rect, oval, roundrect, trapezoid, custom)",
            ));
        }
    })
}

pub(in crate::format) fn row_field_error(
    block: &str,
    row: usize,
    field: &str,
    value: &str,
    why: &str,
) -> FormatError {
    FormatError::TsvFieldParse {
        block: block.to_string(),
        row,
        field: field.to_string(),
        message: format!("value {value:?}: {why}"),
    }
}

// Strict: a buried via read as `through` would connect every layer.
crate::token_enum! {
    fn via_type_str / parse_via_type for ViaType, strict {
        Through => "through",
        Blind => "blind",
        Micro => "micro",
    }
}

// The fallback is a placeholder: `parse_pcb_layer` re-checks the token, so
// an unknown name is never read as `Margin`.
crate::token_enum! {
    fn technical_layer_str / parse_technical_layer_or_margin for TechnicalLayer, fallback Margin {
        EdgeCuts => "EdgeCuts",
        Margin => "Margin",
        SilkscreenTop => "TopSilkscreen",
        SilkscreenBottom => "BottomSilkscreen",
        SolderMaskTop => "TopSolderMask",
        SolderMaskBottom => "BottomSolderMask",
        PasteTop => "TopPaste",
        PasteBottom => "BottomPaste",
        AdhesiveTop => "TopAdhesive",
        AdhesiveBottom => "BottomAdhesive",
        FabTop => "TopFab",
        FabBottom => "BottomFab",
        AssemblyTop => "TopAssembly",
        AssemblyBottom => "BottomAssembly",
        CourtyardTop => "TopCourtyard",
        CourtyardBottom => "BottomCourtyard",
        Body3dTop => "Top3DBody",
        Body3dBottom => "Bottom3DBody",
        KeepoutTop => "TopKeepout",
        KeepoutBottom => "BottomKeepout",
        FiducialTop => "TopFiducial",
        FiducialBottom => "BottomFiducial",
        DesignatorTop => "TopDesignator",
        DesignatorBottom => "BottomDesignator",
        Dimensions => "Dimensions",
        Notes => "Notes",
        DrillDrawing => "DrillDrawing",
        Eco1 => "Eco1",
        Eco2 => "Eco2",
    }
}

/// The on-disk name of `layer`: `TopCopper`, `Inner<n>Copper`,
/// `BottomCopper`, a technical name such as `TopSilkscreen`, or `Mechanical<n>`.
pub fn pcb_layer_token(layer: PcbLayer) -> String {
    match layer {
        PcbLayer::Copper(CopperLayer::Top) => "TopCopper".to_string(),
        PcbLayer::Copper(CopperLayer::Inner(n)) => format!("Inner{}Copper", n.index()),
        PcbLayer::Copper(CopperLayer::Bottom) => "BottomCopper".to_string(),
        PcbLayer::Technical(t) => technical_layer_str(t).to_string(),
        PcbLayer::Mechanical(n) => format!("Mechanical{}", n.index()),
    }
}

/// The layer `token` names, or `None` for a name this build does not know.
/// Exact match only, so `pcb_layer_token` of the result is `token` again;
/// the caller keeps an unknown name as its string.
pub fn parse_pcb_layer(token: &str) -> Option<PcbLayer> {
    match token {
        "TopCopper" => return Some(PcbLayer::Copper(CopperLayer::Top)),
        "BottomCopper" => return Some(PcbLayer::Copper(CopperLayer::Bottom)),
        _ => {}
    }
    if let Some(n) = token
        .strip_prefix("Inner")
        .and_then(|rest| rest.strip_suffix("Copper"))
    {
        return canonical_index(n)
            .and_then(InnerCopper::new)
            .map(|n| PcbLayer::Copper(CopperLayer::Inner(n)));
    }
    if let Some(n) = token.strip_prefix("Mechanical") {
        return canonical_index(n)
            .and_then(MechanicalLayer::new)
            .map(PcbLayer::Mechanical);
    }
    let technical = parse_technical_layer_or_margin(token);
    (technical_layer_str(technical) == token).then_some(PcbLayer::Technical(technical))
}

/// A decimal index written without sign or leading zero.
fn canonical_index(digits: &str) -> Option<u8> {
    let canonical = !digits.is_empty()
        && !digits.starts_with('0')
        && digits.bytes().all(|b| b.is_ascii_digit());
    if !canonical {
        return None;
    }
    digits.parse().ok()
}

fn join_layers(layers: &[String]) -> String {
    if layers.is_empty() {
        return String::new();
    }
    layers.join(",")
}

fn split_layers(s: &str) -> Vec<String> {
    if s.is_empty() {
        return Vec::new();
    }
    s.split(',').map(str::to_string).collect()
}

// ---------------------------------------------------------------------------
// Footprint / Pad / Segment / Via translation
// ---------------------------------------------------------------------------

/// Why a footprint row cannot be written.
#[derive(Debug)]
pub(in crate::format) enum FootprintRowError {
    NonFinite(NonFiniteField),
    /// The `lib_ref` cell would not read back; it holds the cell.
    UnreadableLibRef(String),
}

impl From<NonFiniteField> for FootprintRowError {
    fn from(e: NonFiniteField) -> Self {
        Self::NonFinite(e)
    }
}

impl FootprintRowError {
    pub(in crate::format) fn at(self, block: &str, row: usize) -> FormatError {
        match self {
            Self::NonFinite(e) => super::non_finite_error(block, row, e),
            Self::UnreadableLibRef(value) => FormatError::UnwritableField {
                block: block.to_string(),
                row,
                field: LIB_REF_COLUMN.to_string(),
                value,
                why: "a library footprint must be <library uuid>:<footprint uuid>@<version> with a version".to_string(),
            },
        }
    }
}

pub(in crate::format) fn footprint_to_row(
    fp: &Footprint,
) -> Result<PcbFootprintRow, FootprintRowError> {
    let unknown_columns = with_lib_ref_cell(
        with_link_cell(fp.unknown_columns.clone(), fp.schematic_link.as_ref()),
        fp.library_ref.as_ref(),
    )?;
    Ok(PcbFootprintRow {
        uuid: fp.uuid,
        ref_des: fp.reference.clone(),
        library: fp.footprint_id.clone(),
        pos_x: mm_to_nm(fp.position.x, "pos_x")?,
        pos_y: mm_to_nm(fp.position.y, "pos_y")?,
        rotation: fp.rotation,
        layer: fp.layer.clone(),
        value: fp.value.clone(),
        unknown_columns,
    })
}

pub(in crate::format) fn row_to_footprint(
    mut row: PcbFootprintRow,
    extras: FootprintExtras,
    block: &str,
    index: usize,
) -> Result<Footprint, FormatError> {
    let schematic_link = take_link_cell(&mut row.unknown_columns);
    let library_ref = take_lib_ref_cell(&mut row.unknown_columns, block, index)?;
    Ok(Footprint {
        uuid: row.uuid,
        reference: row.ref_des,
        value: row.value,
        footprint_id: if !extras.footprint_id.is_empty() {
            extras.footprint_id
        } else {
            row.library
        },
        position: PcbPoint {
            x: nm_to_mm(row.pos_x),
            y: nm_to_mm(row.pos_y),
        },
        rotation: row.rotation,
        layer: row.layer,
        locked: extras.locked,
        pads: Vec::new(),
        graphics: extras.graphics,
        cutouts: extras.cutouts,
        properties: extras.properties,
        schematic_link,
        library_ref,
        component: Box::new(extras.component),
        unknown: extras.unknown,
        unknown_columns: row.unknown_columns,
    })
}

/// Header of the optional `sch_link` footprint column: the footprint's
/// schematic part as `<unit uuid>[+<unit uuid>...]@<sheet path>`, units in
/// ascending order, e.g. `0190...@/` for a one-unit part on a root page or
/// `0190...a+0190...b@/<sheet uuid>` for a two-unit part on a child sheet
/// occurrence. A foreign column like `net_locked`: absent when no footprint
/// is linked, an empty cell for an unlinked footprint of a block that has
/// linked ones.
pub(in crate::format) const SCH_LINK_COLUMN: &str = "sch_link";

fn link_cell(link: &SymbolLink) -> String {
    let units: Vec<String> = link.units.iter().map(Uuid::to_string).collect();
    format!("{}@{}", units.join("+"), link.sheet)
}

fn with_link_cell(mut columns: UnknownColumns, link: Option<&SymbolLink>) -> UnknownColumns {
    if let Some(link) = link {
        columns.set(SCH_LINK_COLUMN, link_cell(link));
    }
    columns
}

/// An empty cell is "no link"; a cell this build cannot parse is not ours
/// to read, so it stays a foreign cell and round-trips untouched.
fn take_link_cell(columns: &mut UnknownColumns) -> Option<SymbolLink> {
    let cell = columns.get(SCH_LINK_COLUMN)?;
    if cell.is_empty() {
        columns.take(SCH_LINK_COLUMN);
        return None;
    }
    let (units, sheet) = cell.split_once('@')?;
    let units = units
        .split('+')
        .map(|u| Uuid::parse_str(u).ok())
        .collect::<Option<Vec<_>>>()?;
    let link = SymbolLink::new(InstancePath::parse(sheet)?, units);
    // Only a cell that writes back identically is ours.
    if link_cell(&link) != cell {
        return None;
    }
    columns.take(SCH_LINK_COLUMN);
    Some(link)
}

/// Header of the optional `lib_ref` footprint column: the library footprint
/// the board footprint was built from, as `<library uuid>:<footprint
/// uuid>@<version>` (ADR-0005 section 13). Like `sch_link` it is absent when
/// no footprint carries one, and an empty cell for a footprint without one in
/// a block that has some.
pub(in crate::format) const LIB_REF_COLUMN: &str = "lib_ref";

/// The reader refuses a cell that does not parse back to the same value (an
/// empty version, say), so writing one would save a board that cannot
/// reopen: the save is refused instead.
fn with_lib_ref_cell(
    mut columns: UnknownColumns,
    library_ref: Option<&FootprintSourceRef>,
) -> Result<UnknownColumns, FootprintRowError> {
    if let Some(library_ref) = library_ref {
        let cell = library_ref.to_string();
        if FootprintSourceRef::parse(&cell).as_ref() != Some(library_ref) {
            return Err(FootprintRowError::UnreadableLibRef(cell));
        }
        columns.set(LIB_REF_COLUMN, cell);
    }
    Ok(columns)
}

/// An empty cell is "no library footprint". Any other cell must read back
/// exactly; a malformed one is a load error naming the field and value, as
/// a wrong library identity would update the footprint from the wrong part.
fn take_lib_ref_cell(
    columns: &mut UnknownColumns,
    block: &str,
    row: usize,
) -> Result<Option<FootprintSourceRef>, FormatError> {
    match columns.take(LIB_REF_COLUMN) {
        None => Ok(None),
        Some(cell) if cell.is_empty() => Ok(None),
        Some(cell) => FootprintSourceRef::parse(&cell).map(Some).ok_or_else(|| {
            row_field_error(
                block,
                row,
                LIB_REF_COLUMN,
                &cell,
                "a library footprint must be <library uuid>:<footprint uuid>@<version>",
            )
        }),
    }
}

/// A round-rect corner ratio must be within 0..=0.5; other shapes ignore it.
/// The reader and the writer share this rule.
fn roundrect_ratio_fits(shape: PadShape, ratio: f64) -> bool {
    shape != PadShape::RoundRect || (0.0..=0.5).contains(&ratio)
}

pub(in crate::format) fn pad_to_row(
    pad: &Pad,
    footprint_ref: &str,
) -> Result<PcbPadRow, NonFiniteField> {
    let drill_nm = pad
        .drill
        .as_ref()
        .map(|d| mm_to_nm(d.diameter, "drill"))
        .transpose()?
        .unwrap_or(0);
    let (net_number, net_name) = pad
        .net
        .as_ref()
        .map(|n| (n.number, n.name.clone()))
        .unwrap_or((0, String::new()));
    // The reader refuses this ratio, so writing it would save a board
    // that cannot reopen.
    if !roundrect_ratio_fits(pad.shape, pad.roundrect_ratio) {
        return Err(NonFiniteField("roundrect_ratio"));
    }
    refuse_unreadable_shape(pad)?;
    Ok(PcbPadRow {
        uuid: pad.uuid,
        footprint_ref: footprint_ref.to_string(),
        pin: pad.number.clone(),
        pos_x: mm_to_nm(pad.position.x, "pos_x")?,
        pos_y: mm_to_nm(pad.position.y, "pos_y")?,
        size_x: mm_to_nm(pad.size.x, "size_x")?,
        size_y: mm_to_nm(pad.size.y, "size_y")?,
        pad_type: pad_type_str(pad.pad_type).to_string(),
        shape: pad_shape_str(pad.shape).to_string(),
        layers: join_layers(&pad.layers),
        drill: drill_nm,
        net_number,
        net_name,
        roundrect_ratio: pad.roundrect_ratio,
        unknown_columns: with_removed_rings_cell(
            with_mask_cell(
                with_drill_slot_cell(
                    with_thermal_cell(
                        with_shape_cells(
                            with_layer_sizes_cell(
                                with_rotation_cell(
                                    with_net_locked_cell(
                                        pad.unknown_columns.clone(),
                                        pad.net_locked,
                                    ),
                                    pad.rotation,
                                )?,
                                pad.layer_sizes.as_ref(),
                            )?,
                            pad,
                        )?,
                        &pad.thermal,
                    )?,
                    pad.drill.as_ref(),
                )?,
                &pad.mask,
            )?,
            &pad.removed_rings,
        )?,
    })
}

pub(in crate::format) fn row_to_pad(
    mut row: PcbPadRow,
    extras: PadExtras,
    block: &str,
    index: usize,
) -> Result<Pad, FormatError> {
    let shape = parse_pad_shape(&row.shape, block, index)?;
    let ratio = row.roundrect_ratio;
    if !roundrect_ratio_fits(shape, ratio) {
        return Err(row_field_error(
            block,
            index,
            "roundrect_ratio",
            &ratio.to_string(),
            "a roundrect corner ratio must be within 0..=0.5",
        ));
    }
    let rotation = take_rotation_cell(&mut row.unknown_columns, block, index)?;
    let net_locked = take_net_locked_cell(&mut row.unknown_columns);
    let layer_sizes = take_layer_sizes_cell(&mut row.unknown_columns, block, index)?;
    let (trapezoid_delta, custom_outline) =
        take_shape_cells(&mut row.unknown_columns, block, index)?;
    let thermal = take_thermal_cell(&mut row.unknown_columns, block, index)?;
    let mask = take_mask_cell(&mut row.unknown_columns, block, index)?;
    let width = (row.drill > 0).then(|| nm_to_mm(row.drill));
    let slot = take_drill_slot_cell(&mut row.unknown_columns, width, block, index)?;
    let drill = width.map(|diameter| DrillDef {
        diameter,
        shape: extras.drill_shape,
        slot,
    });
    let net = if row.net_number != 0 || !row.net_name.is_empty() {
        Some(PadNet {
            number: row.net_number,
            name: row.net_name,
        })
    } else {
        None
    };
    let mut pad = Pad {
        uuid: row.uuid,
        number: row.pin,
        pad_type: parse_pad_type(&row.pad_type).ok_or_else(|| {
            row_field_error(
                block,
                index,
                "pad_type",
                &row.pad_type,
                "not a pad type (thru, smd, connect, np_thru)",
            )
        })?,
        shape,
        position: PcbPoint {
            x: nm_to_mm(row.pos_x),
            y: nm_to_mm(row.pos_y),
        },
        size: PcbPoint {
            x: nm_to_mm(row.size_x),
            y: nm_to_mm(row.size_y),
        },
        drill,
        layers: split_layers(&row.layers),
        net,
        roundrect_ratio: row.roundrect_ratio,
        rotation,
        trapezoid_delta,
        custom_outline,
        net_locked,
        layer_sizes,
        removed_rings: Vec::new(),
        thermal,
        mask,
        unknown: extras.unknown,
        unknown_columns: row.unknown_columns,
    };
    pad.removed_rings = take_removed_rings_cell(&mut pad.unknown_columns, block, index)?;
    check_shape(&pad, block, index)?;
    Ok(pad)
}

pub(in crate::format) fn track_to_row(s: &Segment) -> Result<PcbTrackRow, NonFiniteField> {
    Ok(PcbTrackRow {
        uuid: s.uuid,
        net: s.net,
        layer: s.layer.clone(),
        width: mm_to_nm(s.width, "width")?,
        start_x: mm_to_nm(s.start.x, "start_x")?,
        start_y: mm_to_nm(s.start.y, "start_y")?,
        end_x: mm_to_nm(s.end.x, "end_x")?,
        end_y: mm_to_nm(s.end.y, "end_y")?,
        unknown_columns: with_track_cells(
            with_locked_cell(s.unknown_columns.clone(), s.locked),
            &s.attributes,
        )?,
    })
}

fn row_to_track(mut row: PcbTrackRow, block: &str, index: usize) -> Result<Segment, FormatError> {
    let locked = take_locked_cell(&mut row.unknown_columns);
    let attributes = take_track_cells(&mut row.unknown_columns, block, index)?;
    Ok(Segment {
        uuid: row.uuid,
        start: PcbPoint {
            x: nm_to_mm(row.start_x),
            y: nm_to_mm(row.start_y),
        },
        end: PcbPoint {
            x: nm_to_mm(row.end_x),
            y: nm_to_mm(row.end_y),
        },
        width: nm_to_mm(row.width),
        layer: row.layer,
        net: row.net,
        locked,
        attributes,
        unknown_columns: row.unknown_columns,
    })
}

pub(in crate::format) fn via_to_row(v: &Via) -> Result<PcbViaRow, NonFiniteField> {
    Ok(PcbViaRow {
        uuid: v.uuid,
        net: v.net,
        pos_x: mm_to_nm(v.position.x, "pos_x")?,
        pos_y: mm_to_nm(v.position.y, "pos_y")?,
        drill: mm_to_nm(v.drill, "drill")?,
        diameter: mm_to_nm(v.diameter, "diameter")?,
        layers: join_layers(&v.layers),
        via_type: via_type_str(v.via_type).to_string(),
        unknown_columns: with_removed_rings_cell(
            with_via_cells(
                with_layer_sizes_cell(
                    with_locked_cell(v.unknown_columns.clone(), v.locked),
                    v.layer_sizes.as_ref(),
                )?,
                &v.attributes,
            )?,
            &v.removed_rings,
        )?,
    })
}

fn row_to_via(mut row: PcbViaRow, block: &str, index: usize) -> Result<Via, FormatError> {
    let via_type = parse_via_type(&row.via_type).ok_or_else(|| {
        row_field_error(
            block,
            index,
            "via_type",
            &row.via_type,
            "not a via type (through, blind, micro)",
        )
    })?;
    let locked = take_locked_cell(&mut row.unknown_columns);
    let layer_sizes = take_layer_sizes_cell(&mut row.unknown_columns, block, index)?;
    let attributes = take_via_cells(&mut row.unknown_columns, block, index)?;
    let mut via = Via {
        uuid: row.uuid,
        position: PcbPoint {
            x: nm_to_mm(row.pos_x),
            y: nm_to_mm(row.pos_y),
        },
        diameter: nm_to_mm(row.diameter),
        drill: nm_to_mm(row.drill),
        layers: split_layers(&row.layers),
        net: row.net,
        via_type,
        locked,
        layer_sizes,
        removed_rings: Vec::new(),
        attributes,
        unknown_columns: row.unknown_columns,
    };
    via.removed_rings = take_removed_rings_cell(&mut via.unknown_columns, block, index)?;
    Ok(via)
}

/// The `[tracks]` rows as tracks, refusing a row with an unreadable cell.
pub(in crate::format) fn rows_to_tracks(
    rows: Vec<PcbTrackRow>,
) -> Result<Vec<Segment>, FormatError> {
    rows.into_iter()
        .enumerate()
        .map(|(i, row)| row_to_track(row, "tracks", i))
        .collect()
}

/// The `[vias]` rows as vias, refusing a row with an unreadable cell.
pub(in crate::format) fn rows_to_vias(rows: Vec<PcbViaRow>) -> Result<Vec<Via>, FormatError> {
    rows.into_iter()
        .enumerate()
        .map(|(i, row)| row_to_via(row, "vias", i))
        .collect()
}

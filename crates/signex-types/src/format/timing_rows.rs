//! The `[[extras.sheet.timing_diagrams]]` rows (#3522): one per placed
//! timing diagram. Kept out of the `drawings` array as images are
//! (`image_rows.rs`): a build that reads up to 1.11 keeps the rows as an
//! unknown key of `[extras.sheet]` instead of refusing an unknown drawing
//! `type`, and the `snxsch/1.12` token opens the sheet read-only there. A
//! diagram is always drawn above the circuit, so a row carries no placement.
//! In memory a diagram is a drawing (`SchDrawing::TimingDiagram`). Format:
//! `docs/architecture/snxsch-timing-diagram.md`.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::UnknownFields;
use super::load_repair::{RepairedObject, SheetLoadRepair, kind};
use crate::schematic::{
    LaneBinding, Point, SchDrawing, SchTimingDiagram, SchematicSheet, TIMING_SCALE_FULL_PERCENT,
    TIMING_SCALE_MAX_PERCENT, TIMING_SCALE_MIN_PERCENT,
};

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_upright(value: &i64) -> bool {
    *value == 0
}

fn full_scale() -> i64 {
    i64::from(TIMING_SCALE_FULL_PERCENT)
}

fn is_full_scale(value: &i64) -> bool {
    *value == full_scale()
}

/// One diagram row. The turn and the scale are read as any integer, so a
/// value out of range is repaired on load instead of refusing the sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(in crate::format) struct TimingRow {
    uuid: Uuid,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    name: String,
    position: Point,
    #[serde(default, skip_serializing_if = "is_upright")]
    rotation: i64,
    #[serde(default = "full_scale", skip_serializing_if = "is_full_scale")]
    scale_percent: i64,
    #[serde(default)]
    size_mm: [f64; 2],
    #[serde(default, skip_serializing_if = "is_false")]
    locked: bool,
    source: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    bindings: Vec<LaneBinding>,
    #[serde(flatten)]
    unknown: UnknownFields,
}

/// The rows a save writes, in drawing order.
pub(in crate::format) fn rows_of(sheet: &SchematicSheet) -> Vec<TimingRow> {
    sheet
        .drawings
        .iter()
        .filter_map(|d| match d {
            SchDrawing::TimingDiagram(t) => Some(row_of(t)),
            _ => None,
        })
        .collect()
}

fn row_of(t: &SchTimingDiagram) -> TimingRow {
    TimingRow {
        uuid: t.uuid,
        name: t.name.clone(),
        position: t.position,
        rotation: i64::from(t.rotation),
        scale_percent: i64::from(t.scale_percent),
        size_mm: t.size_mm,
        locked: t.locked,
        source: t.source.clone(),
        bindings: t.bindings.clone(),
        unknown: t.unknown.clone(),
    }
}

/// The diagrams of `rows` as drawings, painted after the other drawings, and
/// one repair for each turn or scale brought back into range.
pub(in crate::format) fn drawings(
    rows: Vec<TimingRow>,
) -> (Vec<SchDrawing>, Vec<SheetLoadRepair>) {
    let mut repairs = Vec::new();
    let drawings = rows
        .into_iter()
        .enumerate()
        .map(|(index, row)| SchDrawing::TimingDiagram(diagram_of(row, index + 1, &mut repairs)))
        .collect();
    (drawings, repairs)
}

/// The diagram of `row`, the `position`-th of the sheet (from 1).
fn diagram_of(
    row: TimingRow,
    position: usize,
    repairs: &mut Vec<SheetLoadRepair>,
) -> SchTimingDiagram {
    let mut repaired = |field: &'static str, old: i64, new: i64| {
        if old != new {
            repairs.push(SheetLoadRepair::TimingValueRepaired {
                object: RepairedObject {
                    kind: kind::TIMING_DIAGRAM,
                    name: String::new(),
                    position,
                },
                field,
                old,
                new,
            });
        }
    };
    let rotation = row.rotation.rem_euclid(4);
    repaired("rotation", row.rotation, rotation);
    let scale = row.scale_percent.clamp(
        i64::from(TIMING_SCALE_MIN_PERCENT),
        i64::from(TIMING_SCALE_MAX_PERCENT),
    );
    repaired("scale_percent", row.scale_percent, scale);
    SchTimingDiagram {
        uuid: row.uuid,
        name: row.name,
        position: row.position,
        rotation: u8::try_from(rotation).unwrap_or(0),
        scale_percent: u16::try_from(scale).unwrap_or(TIMING_SCALE_FULL_PERCENT),
        source: row.source,
        bindings: row.bindings,
        size_mm: row.size_mm,
        locked: row.locked,
        unknown: row.unknown,
    }
}

#[cfg(test)]
#[path = "timing_rows_tests.rs"]
mod tests;

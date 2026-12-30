//! `footprint_move_pads` and `footprint_align_pads` (#3013): the edits Move
//! Selection By and Align Selection make on the selection, planned on the
//! pads a caller names by number on the footprint `document` names. The
//! selection is not touched. The answer is the named pads after the edit
//! ([`pads_answer`]).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{CommandCall, CommandPlan, FootprintEdit, FootprintPlan, PlanRefusal, named};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document::DocumentKey;
use crate::app::document_ids::DocumentEntry;
use crate::app::footprint_pad::EditorPad;
use crate::app::pad_align::{AlignOp, pads_needed};
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

impl DocumentState {
    /// `footprint_move_pads document=<footprint> pad_numbers=<numbers>
    /// by=dx,dy`: move the pads by (dx, dy) mm, as Move Selection By moves
    /// the selection.
    pub(super) fn plan_footprint_move_pads(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (footprint, pads) = footprint_and_pads(self, call, operands)?;
        let Some(OperandValue::Point(dx, dy)) = operands.get("by") else {
            return Err(PlanRefusal::Text(
                "`by` is the offset dx,dy in mm".to_string(),
            ));
        };
        Ok(CommandPlan::Footprint(FootprintPlan {
            footprint,
            pads,
            edit: FootprintEdit::Move { dx: *dx, dy: *dy },
        }))
    }

    /// `footprint_align_pads document=<footprint> pad_numbers=<numbers>
    /// [horizontal=..] [vertical=..]`: align the pads on each axis, as Align
    /// Selection aligns the selection, both axes in one undo step. An axis
    /// the pads are too few for (two to align, three to space) is skipped
    /// and named in `skipped`; with no axis left it is refused.
    pub(super) fn plan_footprint_align_pads(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (footprint, pads) = footprint_and_pads(self, call, operands)?;
        let horizontal = axis_op(operands, "horizontal")?;
        let vertical = axis_op(operands, "vertical")?;
        if horizontal.is_none() && vertical.is_none() {
            return Err(PlanRefusal::Text(
                "give `horizontal` or `vertical` an alignment other than `none`".to_string(),
            ));
        }
        let asked: Vec<(&'static str, AlignOp)> =
            [("horizontal", horizontal), ("vertical", vertical)]
                .into_iter()
                .filter_map(|(axis, op)| Some((axis, op?)))
                .collect();
        let skipped: Vec<&'static str> = asked
            .iter()
            .filter(|(_, op)| pads.len() < pads_needed(*op))
            .map(|(axis, _)| *axis)
            .collect();
        if skipped.len() == asked.len() {
            return Err(PlanRefusal::Text(format!(
                "`pad_numbers` names {} pad(s); aligning needs 2 and spacing needs 3",
                pads.len()
            )));
        }
        Ok(CommandPlan::Footprint(FootprintPlan {
            footprint,
            pads,
            edit: FootprintEdit::Align {
                horizontal,
                vertical,
                skipped,
            },
        }))
    }
}

/// The path of the footprint `entry` is.
pub(crate) fn footprint_of(entry: &DocumentEntry) -> Result<PathBuf, String> {
    match &entry.key {
        Some(DocumentKey::Footprint(path)) => Ok(path.clone()),
        Some(_) => Err(format!(
            "the command acts on a footprint, and {} is a {}",
            entry.name,
            entry.kind.as_str()
        )),
        None => Err(format!(
            "{} is referenced by a project but not loaded; open it first",
            entry.name
        )),
    }
}

/// The open footprint `document` names and the pads `pad_numbers` names on it.
fn footprint_and_pads(
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
) -> Result<(PathBuf, Vec<usize>), String> {
    let path = footprint_of(named(call)?)?;
    let editor = (docs.footprint_editors.get(&path)).ok_or("the footprint is not open")?;
    let numbers = text(operands, "pad_numbers").ok_or("the operand `pad_numbers` is needed")?;
    let indices = pad_indices(&editor.draft.content.pads, numbers)?;
    Ok((path, indices))
}

/// The indices of the pads `text` names by number, comma separated, in the
/// order given and each once. A number no pad has, or that more than one
/// pad has, is refused: the caller could not tell which pad moves.
fn pad_indices(pads: &[EditorPad], text: &str) -> Result<Vec<usize>, String> {
    let mut indices = Vec::new();
    for number in text.split(',').map(str::trim) {
        if number.is_empty() {
            return Err("`pad_numbers` is pad numbers, comma separated".to_string());
        }
        let found: Vec<usize> = pads
            .iter()
            .enumerate()
            .filter(|(_, pad)| pad.number == number)
            .map(|(i, _)| i)
            .collect();
        match found.as_slice() {
            [] => return Err(format!("the footprint has no pad `{number}`")),
            [i] if !indices.contains(i) => indices.push(*i),
            [_] => {}
            more => {
                return Err(format!(
                    "{} pads are numbered `{number}`; give them their own numbers to name one",
                    more.len()
                ));
            }
        }
    }
    Ok(indices)
}

/// The op the operand `axis` names, `None` for `none` or no value.
fn axis_op(operands: &OperandValues, axis: &str) -> Result<Option<AlignOp>, String> {
    let Some(value) = text(operands, axis) else {
        return Ok(None);
    };
    let ops: &[(&str, Option<AlignOp>)] = if axis == "horizontal" {
        &[
            ("left", Some(AlignOp::Left)),
            ("center", Some(AlignOp::CenterH)),
            ("right", Some(AlignOp::Right)),
            ("space", Some(AlignOp::DistributeH)),
            ("none", None),
        ]
    } else {
        &[
            ("top", Some(AlignOp::Top)),
            ("center", Some(AlignOp::CenterV)),
            ("bottom", Some(AlignOp::Bottom)),
            ("space", Some(AlignOp::DistributeV)),
            ("none", None),
        ]
    };
    let value = value.trim();
    ops.iter()
        .find(|(name, _)| *name == value)
        .map(|(_, op)| *op)
        .ok_or_else(|| {
            let names: Vec<&str> = ops.iter().map(|(name, _)| *name).collect();
            format!("`{axis}` is one of {}", names.join(", "))
        })
}

/// The pads at `indices` of the open footprint at `path`; none when it is
/// not open.
fn pads_at<'a>(docs: &'a DocumentState, path: &Path, indices: &[usize]) -> Vec<&'a EditorPad> {
    let Some(editor) = docs.footprint_editors.get(path) else {
        return Vec::new();
    };
    let pads = &editor.draft.content.pads;
    indices.iter().filter_map(|&i| pads.get(i)).collect()
}

/// The centres of the pads at `indices`, to tell after a run whether it
/// moved any.
pub(crate) fn pad_centres(docs: &DocumentState, path: &Path, indices: &[usize]) -> Vec<(f64, f64)> {
    let pads = pads_at(docs, path, indices);
    pads.into_iter().map(|pad| pad.position_mm).collect()
}

/// The answer: the named pads as they are after the edit, and whether any
/// of them left the centre it had in `before`.
pub(crate) fn pads_answer(
    docs: &DocumentState,
    path: &Path,
    indices: &[usize],
    before: &[(f64, f64)],
) -> Value {
    let pads: Vec<Value> = pads_at(docs, path, indices)
        .into_iter()
        .map(|pad| {
            let (x, y) = pad.position_mm;
            json!({"number": pad.number, "x": x, "y": y})
        })
        .collect();
    json!({
        "document": path.display().to_string(),
        "pads": pads,
        "changed": pad_centres(docs, path, indices) != before,
    })
}

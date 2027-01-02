//! `symbol_draw_elliptical_arc`, `symbol_draw_bezier`,
//! `symbol_draw_round_rectangle` and `symbol_draw_pie` (#2838): the symbol
//! editor's curve tools on the open symbol `document` names. Points are the
//! symbol's own mm, as the editor's status bar reads them; angles are
//! degrees, counter-clockwise from the start to the end. The graphic is the
//! one the tool's last click makes ([`curve_graphic`]), on the part and body
//! the draft has active, and the answer is that graphic as JSON.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_library::{SymbolGraphic, SymbolGraphicKind};

use super::{
    CommandCall, CommandPlan, PlanRefusal, SymbolEdit, SymbolPlan, named, refuse_repaired,
};
use crate::app::SymbolDraft;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document_ids::DocumentKind;
use crate::app::state::DocumentState;
use crate::app::symbol_edit::curve_graphic;

impl DocumentState {
    /// `symbol_draw_elliptical_arc document=.. center=x,y radius_x=..
    /// radius_y=.. start_angle=.. end_angle=..`.
    pub(super) fn plan_symbol_draw_elliptical_arc(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_shape(self, call, || {
            Ok(SymbolGraphicKind::EllipticalArc {
                center: point(operands, "center")?,
                radius_x: length(operands, "radius_x")?,
                radius_y: length(operands, "radius_y")?,
                start_deg: angle(operands, "start_angle")?,
                end_deg: angle(operands, "end_angle")?,
            })
        })
    }

    /// `symbol_draw_bezier document=.. start=x,y control_1=x,y control_2=x,y
    /// end=x,y`.
    pub(super) fn plan_symbol_draw_bezier(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_shape(self, call, || {
            Ok(SymbolGraphicKind::Bezier {
                points: [
                    point(operands, "start")?,
                    point(operands, "control_1")?,
                    point(operands, "control_2")?,
                    point(operands, "end")?,
                ],
            })
        })
    }

    /// `symbol_draw_round_rectangle document=.. start=x,y end=x,y
    /// [corner_radius=..]`: without a radius, the tool's default.
    pub(super) fn plan_symbol_draw_round_rectangle(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_shape(self, call, || {
            let mut kind = SymbolGraphicKind::round_rectangle(
                point(operands, "start")?,
                point(operands, "end")?,
            );
            if let (
                Some(OperandValue::Length(asked)),
                SymbolGraphicKind::RoundRectangle { corner_radius, .. },
            ) = (operands.get("corner_radius"), &mut kind)
            {
                *corner_radius = *asked;
            }
            Ok(kind)
        })
    }

    /// `symbol_draw_pie document=.. center=x,y radius=.. start_angle=..
    /// end_angle=..`.
    pub(super) fn plan_symbol_draw_pie(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_shape(self, call, || {
            Ok(SymbolGraphicKind::Pie {
                center: point(operands, "center")?,
                radius: length(operands, "radius")?,
                start_deg: angle(operands, "start_angle")?,
                end_deg: angle(operands, "end_angle")?,
            })
        })
    }
}

/// Place the shape `shape` reads on the named symbol. The symbol is asked
/// for before the shape's operands are read.
fn plan_shape(
    docs: &DocumentState,
    call: &CommandCall,
    shape: impl FnOnce() -> Result<SymbolGraphicKind, String>,
) -> Result<CommandPlan, PlanRefusal> {
    let (symbol, draft) = named_symbol(docs, call)?;
    refuse_repaired(draft)?;
    let graphic = curve_graphic(draft, shape()?)
        .map_err(|refusal| PlanRefusal::Text(refusal.reason().to_string()))?;
    let answer = shape_answer(&symbol, draft.primitive().graphics.len(), &graphic);
    Ok(CommandPlan::Symbol(SymbolPlan {
        symbol,
        edit: SymbolEdit::Graphic(Box::new(graphic)),
        answer,
    }))
}

/// The open symbol `document` names. Refused when it names none, names
/// another kind, or the symbol is not open in an editor.
fn named_symbol<'a>(
    docs: &'a DocumentState,
    call: &CommandCall,
) -> Result<(PathBuf, &'a SymbolDraft), String> {
    let entry = named(call)?;
    if entry.kind != DocumentKind::Symbol {
        return Err(format!(
            "{} is a {}, not a symbol",
            entry.name,
            entry.kind.as_str()
        ));
    }
    let path = (entry.path.clone()).ok_or_else(|| format!("{} has no file", entry.name))?;
    let editor = (docs.symbol_editors.get(&path))
        .ok_or_else(|| format!("{} is not open: open the symbol first", entry.name))?;
    Ok((path, &editor.draft))
}

/// A point operand in the symbol's mm. A pin reference names a pin of a
/// placed part on a sheet, which a symbol body has none of.
fn point(operands: &OperandValues, name: &str) -> Result<[f64; 2], String> {
    match operands.get(name) {
        Some(OperandValue::Point(x, y)) => Ok([*x, *y]),
        Some(OperandValue::PinRef { .. }) => Err(format!(
            "`{name}` is a point `x,y` in the symbol's mm, not a pin reference"
        )),
        _ => Err(needs(name)),
    }
}

fn length(operands: &OperandValues, name: &str) -> Result<f64, String> {
    match operands.get(name) {
        Some(OperandValue::Length(mm)) => Ok(*mm),
        _ => Err(needs(name)),
    }
}

fn angle(operands: &OperandValues, name: &str) -> Result<f64, String> {
    match operands.get(name) {
        Some(OperandValue::Angle(deg)) => Ok(*deg),
        _ => Err(needs(name)),
    }
}

fn needs(name: &str) -> String {
    format!("needs the operand `{name}`")
}

/// The id a shape's kind answers with.
fn kind_id(kind: &SymbolGraphicKind) -> &'static str {
    match kind {
        SymbolGraphicKind::Bezier { .. } => "bezier",
        SymbolGraphicKind::EllipticalArc { .. } => "elliptical_arc",
        SymbolGraphicKind::RoundRectangle { .. } => "round_rectangle",
        SymbolGraphicKind::Pie { .. } => "pie",
        _ => "other",
    }
}

/// `graphic` as the answer carries it; `index` is the place it lands at.
fn shape_answer(symbol: &Path, index: usize, graphic: &SymbolGraphic) -> Value {
    json!({
        "document": symbol.display().to_string(),
        "index": index,
        "kind": kind_id(&graphic.kind),
        "part": graphic.part_number,
        "body_style": graphic.body_style,
        "stroke_width": graphic.stroke_width,
        "shape": serde_json::to_value(&graphic.kind).unwrap_or(Value::Null),
    })
}

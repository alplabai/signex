//! `query_block_diagram document=`: every block, port, connection and group
//! of an open diagram as JSON, with whether it is saved, dirty or
//! read-only.

use serde_json::{Value, json};

use super::{CallContext, DocumentState, OperandValue, OperandValues, QueryAnswer, QueryRefusal};
use crate::app::core::block_diagram_refusal::Refusal;

impl From<Refusal> for QueryRefusal {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::NotOpen { .. } => Self::DiagramNotOpen(refusal.translatable()),
            _ => Self::Named(refusal.translatable()),
        }
    }
}

pub(super) fn query_block_diagram(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let Some(OperandValue::Document(target)) = operands.get("document") else {
        return Err(Refusal::NoDocument.into());
    };
    let entry = docs.resolve_document_target(call, target).ok();
    let path = docs.diagram_named(target, entry.as_ref())?;
    let editor = (docs.block_diagrams.editors.get(&path)).ok_or_else(|| Refusal::NotOpen {
        file: target.to_string(),
    })?;
    let diagram = serde_json::to_value(&editor.diagram).unwrap_or(Value::Null);
    Ok(json!({
        "id": editor.diagram.id.to_string(),
        "path": path.display().to_string(),
        "dirty": editor.is_dirty(),
        "saved": !editor.is_new(),
        "read_only": editor.is_read_only(),
        "diagram": diagram,
    })
    .into())
}

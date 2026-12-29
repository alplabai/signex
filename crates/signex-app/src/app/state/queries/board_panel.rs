//! `board_panel document=<board>` (#2410): the board's panel as JSON, the
//! same JSON the panel commands answer with after an edit.

use std::path::Path;

use serde_json::{Map, Value, json};
use signex_engine::pcb::BoardEngine;
use signex_types::pcb_panel::{BoardPanel, PanelField, PanelFieldKind};

use super::{CallContext, DocumentState, OperandValues, QueryAnswer};

pub(super) fn board_panel(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    let path = docs.named_output_board(call, operands.get("document"))?;
    panel_answer(docs, &path)
}

/// Every setting of `panel` by its operand name.
fn settings(panel: &BoardPanel) -> Value {
    let mut out = Map::new();
    for field in PanelField::ALL {
        let value = match field.kind() {
            PanelFieldKind::Count => json!(field.count(panel)),
            PanelFieldKind::Length => json!(field.length_mm(panel)),
            PanelFieldKind::Separation => json!(panel.separation.token()),
        };
        out.insert(field.id().to_string(), value);
    }
    Value::Object(out)
}

/// The board at `path`, its revision, its panel's settings (`null`
/// without one) and what the panel comes to, or why it does not lay out.
pub(crate) fn panel_answer(docs: &DocumentState, path: &Path) -> QueryAnswer {
    let engine = docs
        .board_engine(path)
        .ok_or_else(|| format!("no PCB is open at {}", path.display()))?;
    Ok(panel_state(path, engine))
}

/// [`panel_answer`] for the board of `engine`, held at `path`.
pub(crate) fn panel_state(path: &Path, engine: &BoardEngine) -> Value {
    let board = engine.board();
    let mut answer = json!({
        "document": path.display().to_string(),
        "revision": engine.revision(),
        "panel": Value::Null,
    });
    let Some(panel) = board.options.panel.as_ref() else {
        return answer;
    };
    answer["panel"] = settings(panel);
    answer["layout"] = match pcb_geom::panel::layout(&board.outline, panel) {
        Ok(laid) => json!({
            "width_mm": laid.width_mm(),
            "height_mm": laid.height_mm(),
            "copies": laid.copies.len(),
            "tabs": laid.tabs,
            "bite_holes": laid.bite_holes.len(),
            "v_scores": laid.v_scores.len(),
            "fiducials": laid.fiducials.len(),
            "tooling_holes": laid.tooling_holes.len(),
            "rectangular": laid.rectangular,
        }),
        Err(error) => json!({ "error": error.to_string() }),
    };
    answer
}

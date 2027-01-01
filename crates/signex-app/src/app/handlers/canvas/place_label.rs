//! The Label tool's commit as a plain-value method (#1930). A command from
//! operands plans the same label in the core (`state/commands/placements.rs`).

use signex_types::schematic::{LabelType, Point, TextStyle};

use super::super::super::*;
use crate::app::command::RunShown;
use crate::app::engine_ids::next_app_id;
use crate::app::handlers::dock::row_edit::row_edit;
use crate::app::state::commands::placements::{LabelSpec, label_command};

impl Signex {
    /// What a Label-tool click places now: the pending port kind (a net
    /// label when none is pending) with the pre-placement form's text and
    /// look, and the project's default text size and font (#2026).
    pub(crate) fn label_spec_from_form(&self) -> LabelSpec {
        label_spec_from_form(self)
    }

    /// Place the label `spec` at `at`, already snapped. Whether it was placed.
    pub(crate) fn place_label_at(&mut self, at: Point, spec: LabelSpec) -> bool {
        place_label_at(self, at, spec)
    }
}

fn label_spec_from_form(app: &Signex) -> LabelSpec {
    let (label_type, shape, default_text) = match app.interaction_state.pending_port.clone() {
        Some((kind, shape)) => {
            let default = match kind {
                LabelType::Global => "PORT",
                LabelType::Hierarchical => "SHEET",
                _ => "NET",
            };
            (kind, shape, default)
        }
        None => (LabelType::Net, String::new(), "NET"),
    };
    let pre = app.document_view.panel_ctx.pre_placement.as_ref();
    let text = pre
        .map(|pp| pp.label_text.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default_text.to_string());
    let docs = &app.document_state;
    let spec = docs.label_spec_from_defaults(docs.edit_path(), label_type, shape, text);
    match pre {
        Some(pp) => LabelSpec {
            rotation: pp.rotation,
            font_size_mm: pp.font_size_pt as f64 * signex_types::schematic::SCHEMATIC_PT_TO_MM,
            justify_h: pp.justify_h,
            justify_v: pp.justify_v,
            font_family: app.document_state.placed_font_family_from_form(&pp.font),
            style: ghost_style(app),
            ..spec
        },
        None => LabelSpec {
            style: ghost_style(app),
            ..spec
        },
    }
}

/// Copy Attributes leaves the copied label's bold and italic on the cursor
/// ghost, as its look; the Label tool's own ghost is plain (decision of
/// 2026-11-16, #1667: armed "with its text, shape and text style").
fn ghost_style(app: &Signex) -> TextStyle {
    let ghost = app.interaction_state.active_canvas().ghost_label.as_ref();
    ghost.map(|label| label.style).unwrap_or_default()
}

fn place_label_at(app: &mut Signex, at: Point, spec: LabelSpec) -> bool {
    let command = label_command(next_app_id(), at, spec);
    row_edit(app, RunShown::PLACED, vec![command])
}

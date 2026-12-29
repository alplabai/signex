//! `block_remove document= id=` (#2796): the block, its ports and its
//! connections. The tab builds the same [`DiagramEdit`].

use std::path::PathBuf;

use signex_commands::DocumentTarget;
use uuid::Uuid;

use super::{CommandCall, CommandPlan, DiagramPlan, PlanRefusal};
use crate::app::core::block_diagram_edit::DiagramEdit;
use crate::app::core::block_diagram_refusal::Refusal;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document_ids::{DocumentEntry, DocumentKind};
use crate::app::state::DocumentState;

impl From<Refusal> for PlanRefusal {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::NotOpen { .. } => Self::DiagramNotOpen(refusal.translatable()),
            _ => Self::Named(refusal.translatable()),
        }
    }
}

impl DocumentState {
    pub(super) fn plan_block_remove(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let Some(OperandValue::Document(target)) = operands.get("document") else {
            return Err(Refusal::NoDocument.into());
        };
        let diagram = self.diagram_named(target, call.target.as_ref().ok())?;
        let block = match operands.get("id") {
            Some(OperandValue::Text(id)) => parse_id(id, "id")?,
            _ => return Err(Refusal::Needs { operand: "id" }.into()),
        };
        Ok(CommandPlan::Diagram(DiagramPlan {
            diagram,
            edit: Box::new(DiagramEdit::RemoveBlock(block)),
        }))
    }

    /// The path of the open diagram `target` names; `entry` is what it
    /// resolved to, if anything.
    pub(crate) fn diagram_named(
        &self,
        target: &DocumentTarget,
        entry: Option<&DocumentEntry>,
    ) -> Result<PathBuf, Refusal> {
        let entry = entry.ok_or_else(|| Refusal::NotOpen {
            file: target.to_string(),
        })?;
        if entry.kind != DocumentKind::BlockDiagram {
            return Err(Refusal::NotADiagram {
                name: entry.name.clone(),
                kind: entry.kind.as_str(),
            });
        }
        (entry.path.clone())
            .filter(|path| self.block_diagrams.editors.contains_key(path))
            .ok_or_else(|| Refusal::NotOpen {
                file: entry.name.clone(),
            })
    }
}

/// The text of the operand `operand` as the id of an object.
pub(crate) fn parse_id(text: &str, operand: &'static str) -> Result<Uuid, Refusal> {
    Uuid::parse_str(text.trim()).map_err(|_| Refusal::BadId {
        operand,
        text: text.to_string(),
    })
}

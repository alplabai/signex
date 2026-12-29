//! The queries that moved into the core (ADR-0006, "Commands, queries and
//! operands"). Each reads the core and answers with data or with why not; it
//! changes nothing and reads no file. The router asks here first and falls
//! back to its own `match` for the queries that have not moved
//! (`command/queries/mod.rs`).

use std::path::PathBuf;

use serde_json::Value;

use super::DocumentState;
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document_ids::{DocumentEntry, DocumentKind};

mod board_nets;
mod board_panel;
mod describe;
mod documents;
mod elements;
mod find;
mod layout_plan;
mod length_groups;
mod net_ties;
pub(crate) mod pins;
pub(crate) mod sheet_view;
mod similar_items;

pub(crate) use board_nets::{item_by_uuid, item_id, named_board};
pub(crate) use board_panel::panel_state;
pub(crate) use elements::placements_of;
pub(crate) use layout_plan::{plan_answer_of, plan_input, plan_net_classes, requirement_ids};
pub(crate) use length_groups::{groups_answer, length_matching};

/// What a query answers: its data, or why it has none. The reason is English
/// without a catalog id yet (#2644).
pub(crate) type QueryAnswer = Result<Value, String>;

/// Answers one query from its operands.
pub(crate) type CoreQuery = fn(&DocumentState, &CallContext<()>, &OperandValues) -> QueryAnswer;

/// The queries of the core, by id.
pub(crate) const CORE_QUERIES: &[(&str, CoreQuery)] = &[
    ("describe", describe::describe),
    ("list_documents", documents::list_documents),
    ("resolve", find::resolve_id),
    ("find_items", find::find_items),
    ("query_pins", pins::query_pins),
    ("query_net_ties", net_ties::query_net_ties),
    ("query_board_nets", board_nets::query_board_nets),
    ("find_similar_items", similar_items::find_similar_items),
    ("board_panel", board_panel::board_panel),
    ("layout_plan_get", layout_plan::layout_plan_get),
];

impl DocumentState {
    /// The answer of the query `id`; `None` when the core has no such query.
    /// Who may ask was settled before the call (`command/request`).
    pub(crate) fn query(
        &self,
        id: &str,
        call: &CallContext<()>,
        operands: &OperandValues,
    ) -> Option<QueryAnswer> {
        let (_, answer) = CORE_QUERIES.iter().find(|(query, _)| *query == id)?;
        Some(answer(self, call, operands))
    }

    /// The document the required `document` operand names.
    pub(crate) fn document_operand(
        &self,
        call: &CallContext<()>,
        operands: &OperandValues,
    ) -> Result<DocumentEntry, String> {
        match operands.get("document") {
            Some(OperandValue::Document(target)) => self.resolve_document_target(call, target),
            _ => Err("`document` is needed".to_string()),
        }
    }

    /// The open board the operand `document` names. Refused with the reason
    /// when it names none, names another kind, or the board is not open.
    pub(crate) fn named_output_board(
        &self,
        call: &CallContext<()>,
        document: Option<&OperandValue>,
    ) -> Result<PathBuf, String> {
        let Some(OperandValue::Document(named)) = document else {
            return Err("needs the operand `document`".to_string());
        };
        self.output_board_of(&self.resolve_document_target(call, named)?)
    }

    /// The open board `entry` is, or why it is none.
    pub(super) fn output_board_of(&self, entry: &DocumentEntry) -> Result<PathBuf, String> {
        if entry.kind != DocumentKind::Pcb {
            return Err(format!(
                "{} is a {}, not a board",
                entry.name,
                entry.kind.as_str()
            ));
        }
        let path = (entry.path.clone()).ok_or_else(|| format!("{} has no file", entry.name))?;
        if self.pcb_board(&path).is_none() {
            return Err(format!("{} is not open: open the board first", entry.name));
        }
        Ok(path)
    }
}

/// The text of operand `name`, if it was given.
pub(super) fn text<'a>(operands: &'a OperandValues, name: &str) -> Option<&'a str> {
    match operands.get(name) {
        Some(OperandValue::Text(text)) => Some(text),
        _ => None,
    }
}

/// The `bool` operand `name`, if it was given.
pub(crate) fn flag(operands: &OperandValues, name: &str) -> Option<bool> {
    match operands.get(name) {
        Some(OperandValue::Bool(value)) => Some(*value),
        _ => None,
    }
}

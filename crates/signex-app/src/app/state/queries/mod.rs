//! The queries that moved into the core (ADR-0006, "Commands, queries and
//! operands"). Each reads the core and answers with data or with why not; it
//! changes nothing and reads no file. They are registered while the app is
//! made (`state/command_registry/`), beside the queries that have not moved
//! (`command/queries/shell_queries.rs`), and the router (`command/queries`)
//! asks that registry alone.

use std::path::PathBuf;

use pcb_geom::ConnectionCounts;
use serde_json::Value;
use signex_i18n_ids::Translatable;

use super::DocumentState;
use super::commands::RuleRefusal;
use crate::app::core::call_context::CallContext;
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::document_ids::{DocumentEntry, DocumentKind};

mod block_diagram;
mod board_measure;
mod board_nets;
mod board_panel;
mod board_reports;
pub(crate) mod checklist;
mod describe;
mod documents;
mod drc_run;
mod elements;
mod find;
mod layout_plan;
mod length_groups;
mod net_ties;
pub(crate) mod pins;
pub(crate) mod project_reads;
#[cfg(test)]
mod project_reads_tests;
mod provenance;
pub(crate) mod rules;
pub(crate) mod sheet_view;
mod similar_items;
pub(crate) mod timing;
mod unrouted;

pub(crate) use board_nets::{item_by_uuid, item_id, named_board};
pub(crate) use board_panel::panel_state;
pub(crate) use drc_run::DrcRun;
pub(crate) use elements::placements_of;
pub(crate) use layout_plan::{plan_answer_of, plan_net_classes, requirement_ids};
pub(crate) use length_groups::groups_answer;

/// What a query answers: its data, or why it has none.
pub(crate) type QueryAnswer = Result<QueryData, QueryRefusal>;

/// The data of an answer.
#[derive(Debug, PartialEq)]
pub(crate) struct QueryData {
    pub(crate) data: Value,
    /// The catalog texts inside `data`, each with the JSON pointer of the
    /// slot it goes to, which `data` holds as `null` or empty. The router
    /// writes them.
    pub(crate) texts: Vec<(String, Translatable)>,
}

impl From<Value> for QueryData {
    fn from(data: Value) -> Self {
        Self {
            data,
            texts: Vec::new(),
        }
    }
}

/// Why a query has no answer.
#[derive(Debug, PartialEq)]
pub(crate) enum QueryRefusal {
    /// English without a catalog id yet (#2644).
    Text(String),
    Named(Translatable),
    /// The block diagram named is not open. The router reads it first where
    /// it can, and the query is asked again.
    DiagramNotOpen(Translatable),
    /// A preset of the DRC rules cannot be worked out; said as the command
    /// that applies it says it.
    Rules(RuleRefusal),
}

impl From<RuleRefusal> for QueryRefusal {
    fn from(refusal: RuleRefusal) -> Self {
        Self::Rules(refusal)
    }
}

impl From<String> for QueryRefusal {
    fn from(reason: String) -> Self {
        Self::Text(reason)
    }
}

impl From<&str> for QueryRefusal {
    fn from(reason: &str) -> Self {
        Self::Text(reason.to_string())
    }
}

/// Answers one query from its operands. Who may ask was settled before the
/// call (`command/request`).
type QueryHandler = fn(&DocumentState, &CallContext<()>, &OperandValues) -> QueryAnswer;

/// One query of the core.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CoreQuery {
    pub(crate) answer: QueryHandler,
    /// Whether the router reads the heads of referenced files that were never
    /// read once it answered, so the next answer names them.
    pub(crate) reads_heads: bool,
    /// Whether the router puts the steps of the board sketch being drawn in
    /// the call (`CallContext`, field `sketch_steps`).
    pub(crate) lists_sketch_steps: bool,
    /// Whether the router tells it which held documents their library takes
    /// no save of (`CallContext::library_refusals`).
    pub(crate) asks_libraries: bool,
    /// Whether the router puts the rule profiles of this machine in the call
    /// (`CallContext`, field `rule_profiles`).
    pub(crate) takes_rule_profiles: bool,
}

impl CoreQuery {
    /// A query that starts no work.
    pub(crate) const fn new(answer: QueryHandler) -> Self {
        Self {
            answer,
            reads_heads: false,
            lists_sketch_steps: false,
            asks_libraries: false,
            takes_rule_profiles: false,
        }
    }

    /// A query whose answer is followed by the read of missing heads.
    pub(crate) const fn reading_heads(answer: QueryHandler) -> Self {
        Self {
            reads_heads: true,
            ..Self::new(answer)
        }
    }

    /// This query, told what the open libraries refuse.
    const fn asking_libraries(self) -> Self {
        Self {
            asks_libraries: true,
            ..self
        }
    }

    /// This query, told the steps of the board sketch being drawn.
    pub(crate) const fn told_sketch_steps(self) -> Self {
        Self {
            lists_sketch_steps: true,
            ..self
        }
    }

    /// This query, told the rule profiles of this machine.
    pub(crate) const fn told_rule_profiles(self) -> Self {
        Self {
            takes_rule_profiles: true,
            ..self
        }
    }
}

/// A query that answers from the connection counts of a board. The app keeps
/// them worked out beside the board (`PcbRatsnest`); while none are kept for
/// what the board is now, the router has them worked out first.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CountingQuery {
    /// The open board the query is about. Every refusal that needs no counts
    /// is made here.
    pub(crate) board:
        fn(&DocumentState, &CallContext<()>, &OperandValues) -> Result<PathBuf, QueryRefusal>,
    /// The answer from the counts of that board.
    pub(crate) answer:
        fn(&DocumentState, &CallContext<()>, &OperandValues, &ConnectionCounts) -> QueryAnswer,
}

/// The queries of the core over connection counts, by id.
pub(crate) const COUNTING_QUERIES: &[(&str, CountingQuery)] = &[(
    "query_unrouted_connections",
    unrouted::QUERY_UNROUTED_CONNECTIONS,
)];

/// The queries of the core as the app registers them, by id.
pub(crate) const CORE_QUERIES: &[(&str, CoreQuery)] = &[
    ("describe", CoreQuery::reading_heads(describe::describe)),
    (
        "list_documents",
        CoreQuery::reading_heads(documents::list_documents).asking_libraries(),
    ),
    ("resolve", CoreQuery::reading_heads(find::resolve_id)),
    ("find_items", CoreQuery::reading_heads(find::find_items)),
    ("query_pins", CoreQuery::reading_heads(pins::query_pins)),
    (
        "query_net_ties",
        CoreQuery::reading_heads(net_ties::query_net_ties),
    ),
    (
        "measure_board",
        CoreQuery::reading_heads(board_measure::measure_board),
    ),
    (
        "query_board_nets",
        CoreQuery::reading_heads(board_nets::query_board_nets),
    ),
    (
        "find_similar_items",
        CoreQuery::reading_heads(similar_items::find_similar_items),
    ),
    (
        "board_panel",
        CoreQuery::reading_heads(board_panel::board_panel),
    ),
    (
        "layout_plan_get",
        CoreQuery::reading_heads(layout_plan::layout_plan_get),
    ),
    (
        "layout_plan_status",
        CoreQuery::reading_heads(layout_plan::layout_plan_status),
    ),
    (
        "query_timing_diagrams",
        CoreQuery::reading_heads(timing::query_timing_diagrams),
    ),
    ("rules_list", CoreQuery::new(rules::rules_list)),
    ("rules_get", CoreQuery::new(rules::rules_get)),
    ("rules_effective", CoreQuery::new(rules::rules_effective)),
    ("rules_explain", CoreQuery::new(rules::rules_explain)),
    ("rules_conflicts", CoreQuery::new(rules::rules_conflicts)),
    ("rules_matrix_get", CoreQuery::new(rules::rules_matrix_get)),
    (
        "rules_preset_diff",
        CoreQuery::new(rules::rules_preset_diff).told_rule_profiles(),
    ),
    (
        "get_schematic_layout_rules",
        CoreQuery::new(project_reads::get_schematic_layout_rules),
    ),
    ("list_modules", CoreQuery::new(project_reads::list_modules)),
    (
        "project_checklist",
        CoreQuery::new(checklist::project_checklist),
    ),
    (
        "project_checklist_link_choices",
        CoreQuery::new(project_reads::project_checklist_link_choices),
    ),
    (
        "query_block_diagram",
        CoreQuery::new(block_diagram::query_block_diagram),
    ),
    (
        "query_provenance",
        CoreQuery::reading_heads(provenance::query_provenance).told_sketch_steps(),
    ),
];

/// The reads of the core that answer as commands, not as queries, by id.
pub(crate) const CORE_REPORTS: &[(&str, CoreQuery)] = &[
    (
        "board_report_bom",
        CoreQuery::new(board_reports::board_report_bom),
    ),
    (
        "board_report_netlist",
        CoreQuery::new(board_reports::board_report_netlist),
    ),
    (
        "board_report_net_length",
        CoreQuery::new(board_reports::board_report_net_length),
    ),
    (
        "board_report_components",
        CoreQuery::new(board_reports::board_report_components),
    ),
    (
        "length_matching",
        CoreQuery::new(length_groups::length_matching),
    ),
];

impl DocumentState {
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

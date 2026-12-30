//! `board_report_<kind> document=<board>` (#2404): the board's BOM, netlist,
//! net lengths or components as JSON, the same table the Board Reports dialog
//! shows. See `docs/BOARD_OUTPUT.md`.

use std::path::Path;

use serde_json::{Value, json};
use signex_output::{BoardReport, BoardReportKind, board_report};

use super::{CallContext, DocumentState, OperandValues, QueryAnswer};

impl DocumentState {
    /// Report `kind` of the open board at `board`; `None` when it is not
    /// open.
    pub(crate) fn board_report_of(
        &self,
        board: &Path,
        kind: BoardReportKind,
    ) -> Option<BoardReport> {
        self.pcb_board_shown(board)
            .map(|shown| board_report(&shown, kind))
    }
}

fn report_answer(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
    kind: BoardReportKind,
) -> QueryAnswer {
    let board = docs.named_output_board(call, operands.get("document"))?;
    let report = docs
        .board_report_of(&board, kind)
        .ok_or("the board is not open")?;
    let mut answer = serde_json::to_value(&report).unwrap_or(Value::Null);
    answer["document"] = json!(board.display().to_string());
    Ok(answer.into())
}

pub(super) fn board_report_bom(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    report_answer(docs, call, operands, BoardReportKind::Bom)
}

pub(super) fn board_report_netlist(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    report_answer(docs, call, operands, BoardReportKind::Netlist)
}

pub(super) fn board_report_net_length(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    report_answer(docs, call, operands, BoardReportKind::NetLength)
}

pub(super) fn board_report_components(
    docs: &DocumentState,
    call: &CallContext<()>,
    operands: &OperandValues,
) -> QueryAnswer {
    report_answer(docs, call, operands, BoardReportKind::Components)
}

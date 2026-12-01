//! The catalog command `compare_gerber_with_board [on=..] [board=<path>]`
//! (mockup row 193d): the toolbar's Compare with board by id. `on=true`
//! starts, `on=false` stops, without `on` it turns over, as the toolbar's
//! button does; `board` names the board file instead of finding it. It
//! answers at once with what the compare shows then (reading the board is
//! a task; the answer says `running`). It needs an open package, and it
//! writes no file. Rules: `docs/GERBER_VIEWER.md`, "Compare with board".

use iced::Task;
use serde_json::{Value, json};
use signex_gerber::DifferenceKind;
use signex_i18n::{Translatable, ids};

use super::filter::KindFilter;
use super::state::{CompareState, NeedBoard, Phase};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::{Message, Signex};

type Ran = (CommandOutcome, Task<Message>);

pub(crate) fn compare_gerber_with_board(app: &mut Signex, args: &CommandArgs) -> Ran {
    if app.document_view.gerber_viewer.open.is_none() {
        let reason = Translatable::new(ids::GERBER_VIEWER_COMMAND_NO_PACKAGE);
        return (CommandOutcome::Disabled { reason }, Task::none());
    }
    let on = match args.operand("on") {
        Some(OperandValue::Bool(on)) => Some(*on),
        _ => None,
    };
    let board = match args.operand("board") {
        Some(OperandValue::Path(path)) => Some(std::path::PathBuf::from(path)),
        _ => None,
    };
    let task = match (on, board) {
        (Some(false), _) => app.stop_gerber_compare(),
        (_, Some(path)) => app.start_gerber_compare(Some(path)),
        (Some(true), None) => app.start_gerber_compare(None),
        (None, None) if app.gerber_compare_is_on() => app.stop_gerber_compare(),
        (None, None) => app.start_gerber_compare(None),
    };
    (
        CommandOutcome::Answered(app.gerber_viewer_answer()),
        task,
    )
}

/// The compare as `gerber_viewer_answer` states it under `view.compare`:
/// its phase, the board, the tolerance in mm, the filters and each
/// difference with its layer file; `null` when nothing is being compared.
pub fn answer(open: &crate::app::gerber_viewer::OpenPackage) -> Value {
    let Some(compare) = open.compare.as_ref() else {
        return Value::Null;
    };
    let files = |layer: usize| {
        open.package
            .layers
            .get(layer)
            .map(|layer| layer.image.file.clone())
    };
    let listed = compare.listed();
    let differences: Vec<Value> = compare
        .differences()
        .iter()
        .enumerate()
        .map(|(place, d)| {
            json!({
                "kind": kind_name(d.kind),
                "layer": files(d.layer),
                "net": d.net,
                "listed": listed.contains(&place),
                "selected": compare.selected == Some(place),
            })
        })
        .collect();
    let filter = match compare.kind {
        KindFilter::All => "all",
        KindFilter::Copper => "copper",
        KindFilter::Drill => "drill",
        KindFilter::Layers => "layers",
        KindFilter::NotReadable => "not_readable",
    };
    json!({
        "phase": phase_name(compare),
        "board": compare.board.as_ref().map(|b| b.path.display().to_string()),
        "tolerance_mm": compare.tolerance_nm as f64 / 1.0e6,
        "kind_filter": filter,
        "mask_and_paste": compare.mask_paste,
        "board_overlay": compare.overlay,
        "differences_only": compare.differences_only,
        "differences": differences,
    })
}

fn phase_name(compare: &CompareState) -> &'static str {
    match &compare.phase {
        Phase::Running => "running",
        Phase::NeedsBoard(NeedBoard::Unknown) => "needs_board",
        Phase::NeedsBoard(NeedBoard::NotFound(_)) => "board_not_found",
        Phase::Ready => "ready",
        Phase::Failed(_) => "failed",
    }
}

fn kind_name(kind: DifferenceKind) -> &'static str {
    match kind {
        DifferenceKind::MissingCopper => "missing_copper",
        DifferenceKind::ExtraCopper => "extra_copper",
        DifferenceKind::DrillSizeMismatch => "drill_size_mismatch",
        DifferenceKind::UnmatchedLayer => "unmatched_layer",
        DifferenceKind::NotReadable => "not_readable",
    }
}

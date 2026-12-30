//! `set_board_outline` (#4092): the board outline from typed corners, or
//! from the two opposite corners of a rectangle, as one undo step. The
//! corners are mm from the board origin, Y up, as every board operand.
//! Behaviour: `docs/CLI.md`, "Board outline".

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::BoardEngine;
use signex_engine::pcb::board_tools::{
    OutlineCornersRefusal, check_outline_corners, outline_from_corners,
};
use signex_types::pcb::{PcbBoard, Point};

use super::board::{BoardAnswer, BoardPlan};
use super::{CommandCall, CommandPlan, PlanRefusal, named};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::core::typed_mm::{mm_points, parse_typed_number, storable_point};
use crate::app::document::DocumentKey;
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

impl DocumentState {
    /// `set_board_outline document=.. (corners=x,y;x,y;x,y.. | start=x,y end=x,y)`.
    pub(super) fn plan_set_board_outline(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = tools_board(self, call)?;
        let typed = typed_corners(operands)?;
        check_outline_corners(&typed).map_err(|why| why.to_string())?;
        // Range-checked as stored, past the board origin, as the route points.
        let origin = board.options.origin;
        let corners = typed
            .iter()
            .map(|p| storable_point(origin.from_user(*p)))
            .collect::<Result<Vec<Point>, _>>()
            .map_err(PlanRefusal::Named)?;
        let edit = outline_from_corners(board, corners).map_err(|refusal| refusal.to_string())?;
        let replaced = !board.outline.is_empty();
        Ok(CommandPlan::Board(BoardPlan {
            board: path.to_path_buf(),
            commands: edit.commands,
            label: None,
            refused_as: None,
            logs_refusal: false,
            notices: Vec::new(),
            answer: BoardAnswer::read(move |path, engine, _| {
                outline_answer(path, engine, replaced)
            }),
        }))
    }
}

/// The loaded board the call names and its path, in the words of the board
/// Tools commands.
pub(super) fn tools_board<'a>(
    docs: &'a DocumentState,
    call: &'a CommandCall,
) -> Result<(&'a Path, &'a PcbBoard), String> {
    let entry = named(call)?;
    let path = match &entry.key {
        Some(DocumentKey::Pcb(path)) => path.as_path(),
        Some(_) => {
            return Err(format!(
                "this acts on a board, and {} is a {}",
                entry.name,
                entry.kind.as_str()
            ));
        }
        None => {
            return Err(format!(
                "{} is referenced by a project but not loaded; open it first",
                entry.name
            ));
        }
    };
    let board =
        (docs.pcb_board(path)).ok_or_else(|| format!("no board is open at {}", path.display()))?;
    Ok((path, board))
}

/// The corners `corners`, or `start` and `end`, give, in the user's frame.
/// A rectangle's corners go round from `start`.
fn typed_corners(operands: &OperandValues) -> Result<Vec<Point>, String> {
    let corners = text(operands, "corners");
    let (start, end) = (point(operands, "start")?, point(operands, "end")?);
    match (corners, start, end) {
        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => {
            Err("give `corners`, or `start` and `end`, not both".into())
        }
        (Some(raw), None, None) => corner_list(raw),
        (None, Some(a), Some(b)) if a.x == b.x || a.y == b.y => {
            Err(OutlineCornersRefusal::NoArea.to_string())
        }
        (None, Some(a), Some(b)) => Ok(vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)]),
        (None, Some(_), None) | (None, None, Some(_)) => {
            Err("`start` and `end` come together".into())
        }
        (None, None, None) => {
            Err("`set_board_outline` needs `corners`, or `start` and `end`".into())
        }
    }
}

/// The board point the operand `name` gives, if any.
pub(super) fn point(operands: &OperandValues, name: &str) -> Result<Option<Point>, String> {
    match operands.get(name) {
        None => Ok(None),
        Some(OperandValue::Point(x, y)) => Ok(Some(Point::new(*x, *y))),
        Some(_) => Err(format!("`{name}` takes a board coordinate x,y in mm")),
    }
}

/// `corners` as typed: `<x>,<y>` entries split by `;`, each finite.
fn corner_list(raw: &str) -> Result<Vec<Point>, String> {
    let mut corners = Vec::new();
    for entry in raw.split(';').map(str::trim).filter(|e| !e.is_empty()) {
        // `mm_points` drops a number that is not finite, so `inf` or `NaN`
        // (with or without its `mm`) is caught here first, to be refused as
        // what it is.
        let halves: Vec<Option<f64>> = entry.split(',').map(parse_typed_number).collect();
        if let [Some(x), Some(y)] = halves[..]
            && (!x.is_finite() || !y.is_finite())
        {
            return Err(format!(
                "`corners` has a corner that is not a finite number: {entry}"
            ));
        }
        let corner = mm_points(entry)
            .ok_or_else(|| format!("`corners` must be <x>,<y>;<x>,<y>;.. in mm, not `{raw}`"))?;
        corners.extend(corner);
    }
    Ok(corners)
}

/// The outline of the board of `engine`, in the user's frame.
fn outline_answer(path: &Path, engine: &BoardEngine, replaced: bool) -> Value {
    let board = engine.board();
    let outline: Vec<Point> = (board.outline.iter())
        .map(|p| board.options.origin.to_user(*p))
        .collect();
    json!({
        "document": path,
        "revision": engine.revision(),
        "outline": outline.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(),
        "corners": outline.len(),
        "size_mm": size_mm(&outline),
        "replaced": replaced,
    })
}

/// The width and height of the bounding box of `outline`.
fn size_mm(outline: &[Point]) -> [f64; 2] {
    let span = |of: fn(&Point) -> f64| {
        let values = outline.iter().map(of);
        let (lo, hi) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
        if lo.is_finite() { hi - lo } else { 0.0 }
    };
    [span(|p| p.x), span(|p| p.y)]
}

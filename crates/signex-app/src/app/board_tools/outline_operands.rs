//! `set_board_outline` (#4092): the board outline from typed corners, or
//! from the two opposite corners of a rectangle, as one undo step. The
//! corners are mm from the board origin, Y up, as every board operand.
//! Behaviour: `docs/CLI.md`, "Board outline".

use iced::Task;
use serde_json::json;
use signex_engine::pcb::board_tools::{
    OutlineCornersRefusal, check_outline_corners, outline_from_corners,
};
use signex_i18n::RenderTranslatable;
use signex_types::pcb::Point;

use super::operands::{Ran, named_board, point, refused};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue, storable_point};
use crate::panels::pcb_primitive_properties::parse_typed_number;

/// `set_board_outline document=.. (corners=x,y;x,y;x,y.. | start=x,y end=x,y)`.
pub(crate) fn set_board_outline_by_operands(app: &mut Signex, args: &CommandArgs) -> Ran {
    let path = match named_board(app, args) {
        Ok(path) => path,
        Err(reason) => return refused(reason),
    };
    let Some(board) = app.document_state.pcb_board(&path) else {
        return refused(format!("no board is open at {}", path.display()));
    };
    let typed = match typed_corners(args) {
        Ok(corners) => corners,
        Err(reason) => return refused(reason),
    };
    if let Err(why) = check_outline_corners(&typed) {
        return refused(why.to_string());
    }
    let origin = board.options.origin;
    let replaced = !board.outline.is_empty();
    // Range-checked as stored, past the board origin, as the route points.
    let stored: Result<Vec<Point>, _> = (typed.iter())
        .map(|p| storable_point(origin.from_user(*p)))
        .collect();
    let corners = match stored {
        Ok(corners) => corners,
        Err(why) => return refused(why.render_en_us()),
    };
    let built = outline_from_corners(board, corners);
    if let Err(reason) = app.run_board_tool(&path, built) {
        return refused(reason);
    }
    let Some(engine) = app.document_state.board_engine(&path) else {
        return refused("the board is no longer open");
    };
    let board = engine.board();
    let outline: Vec<Point> = (board.outline.iter())
        .map(|p| board.options.origin.to_user(*p))
        .collect();
    let answer = json!({
        "document": path,
        "revision": engine.revision(),
        "outline": outline.iter().map(|p| [p.x, p.y]).collect::<Vec<_>>(),
        "corners": outline.len(),
        "size_mm": size_mm(&outline),
        "replaced": replaced,
    });
    (CommandOutcome::Answered(answer), Task::none())
}

/// The corners `corners`, or `start` and `end`, give, in the user's frame.
/// A rectangle's corners go round from `start`.
fn typed_corners(args: &CommandArgs) -> Result<Vec<Point>, String> {
    let corners = match args.operand("corners") {
        Some(OperandValue::Text(raw)) => Some(raw.as_str()),
        _ => None,
    };
    let (start, end) = (point(args, "start")?, point(args, "end")?);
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
        let corner = crate::app::command::mm_points(entry)
            .and_then(|points| points.first().copied())
            .ok_or_else(|| format!("`corners` must be <x>,<y>;<x>,<y>;.. in mm, not `{raw}`"))?;
        corners.push(corner);
    }
    Ok(corners)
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

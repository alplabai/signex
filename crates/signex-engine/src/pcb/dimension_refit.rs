//! Dimensions follow what they measure (#2507, #2906). The circles of a
//! board a radial, diameter or centre-mark dimension can measure, and the
//! refit: after the commands of a new edit, the board engine puts each
//! dimension that is off what it measures back on it (a circle, or where
//! an angular dimension's two edges cross, `dimension_edges`) and moves a
//! leader, baseline or datum dimension with its object
//! (`dimension_follow`), in the same undo step, so undo and redo take both
//! back together. A locked dimension stays where it is.

use signex_types::pcb::PcbBoard;
use signex_types::pcb_dimension::LinearDimension;
use signex_types::pcb_dimension_kind::{DimensionKind, MeasuredCircle};
use signex_types::pcb_graphic::BoardGraphicKind;
use uuid::Uuid;

use super::command::{BoardCommand, BoardPatch};
use super::dimension_edges::{line_by_id, refit_angular};
use super::dimension_follow::{FollowMark, follow_object};
use super::error::BoardCommandError;
use super::items::BoardItem;

/// Every arc and circle on `board` a radial dimension can measure: the
/// free arcs (copper or not), and the board drawings that are arcs or
/// circles, with the radius the view and the outputs draw
/// (`pcb_geom::circle_radius`: the distance to the rim point).
pub fn board_circles(board: &PcbBoard) -> impl Iterator<Item = MeasuredCircle> + '_ {
    let arcs = board.free.arcs.iter().filter_map(|arc| {
        let sweep = arc.sweep()?;
        Some(MeasuredCircle {
            uuid: arc.uuid,
            centre: sweep.center,
            radius: sweep.radius,
        })
    });
    let drawings = board.graphics.iter().filter_map(|graphic| {
        // An arc's rim is its start; a circle's its end, else its start.
        let rim_end = match graphic.kind()? {
            BoardGraphicKind::Arc => None,
            BoardGraphicKind::Circle => graphic.end,
            _ => return None,
        };
        let centre = graphic.center?;
        let nm = pcb_geom::circle_radius(centre, graphic.radius, graphic.start, rim_end).ok()?;
        let radius = pcb_geom::nm_to_mm(nm);
        (radius > 0.0).then_some(MeasuredCircle {
            uuid: graphic.uuid,
            centre,
            radius,
        })
    });
    arcs.chain(drawings)
}

/// The arc or circle `uuid` names on `board`.
pub fn circle_by_id(board: &PcbBoard, uuid: Uuid) -> Option<MeasuredCircle> {
    board_circles(board).find(|circle| circle.uuid == uuid)
}

/// The arc or circle of `board` whose edge is nearest `at`, when it is
/// within `reach` mm of it.
pub fn circle_near(
    board: &PcbBoard,
    at: signex_types::pcb::Point,
    reach: f64,
) -> Option<MeasuredCircle> {
    board_circles(board)
        .map(|circle| (circle.edge_distance(at), circle))
        .filter(|(distance, _)| *distance <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, circle)| circle)
}

/// `dimension` put back on what it measures on `board`: a radial, diameter
/// or centre-mark one on its circle, an angular one where its two edges
/// cross (#2906). `None` for another kind, when what it measures is not on
/// `board`, it already sits on it, or it is locked (#2582: a locked
/// dimension does not move). A leader, baseline or datum dimension follows
/// its object by the object's move instead (`dimension_follow`).
pub fn refit_on(dimension: &LinearDimension, board: &PcbBoard) -> Option<LinearDimension> {
    refit_in(dimension, &[board])
}

/// [`refit_on`] finding what `dimension` measures on the first of `boards`
/// that holds it: a drag preview holds the carried items alone, so an
/// angular dimension with one edge carried finds the other on the board.
pub fn refit_in(dimension: &LinearDimension, boards: &[&PcbBoard]) -> Option<LinearDimension> {
    // A kind this build does not know follows nothing.
    let kind = dimension.effective_kind()?;
    if dimension.locked {
        return None;
    }
    if kind.measures_circle() {
        let id = dimension.measures?;
        let circle = boards.iter().find_map(|board| circle_by_id(board, id))?;
        return dimension.refit_to(&circle);
    }
    if kind == DimensionKind::Angular {
        let line = |id| boards.iter().find_map(|board| line_by_id(board, id));
        let first = line(dimension.measures?)?;
        let second = line(dimension.measures_2?)?;
        return refit_angular(dimension, &first, &second);
    }
    None
}

/// The dimensions of `board` that are off what they measure, each put
/// back on it, and those whose object moved since `marks` were taken (the
/// board before the edit), each moved with it. A dimension whose object is
/// gone stays where it is.
pub fn refit_dimensions(board: &PcbBoard, marks: &[FollowMark]) -> Vec<LinearDimension> {
    board
        .free
        .dimensions
        .iter()
        .filter_map(|dimension| {
            refit_on(dimension, board).or_else(|| {
                let mark = marks.iter().find(|m| m.dimension == dimension.uuid)?;
                follow_object(dimension, mark, board)
            })
        })
        .collect()
}

/// The replace that puts every dimension of `board` back on what it
/// measures ([`refit_dimensions`]); `None` when each is on it.
pub(super) fn refit_command(board: &PcbBoard, marks: &[FollowMark]) -> Option<BoardCommand> {
    let items: Vec<BoardItem> = refit_dimensions(board, marks)
        .into_iter()
        .map(BoardItem::Dimension)
        .collect();
    (!items.is_empty()).then_some(BoardCommand::ReplaceItems { items })
}

/// The inverses and patches of a run, with the refit of its dimensions
/// applied after it when one is owed; `marks` are the
/// [`follow_marks`](super::dimension_follow::follow_marks) of the board
/// before the run. All or nothing: a refused refit puts back
/// what the run did.
pub(super) fn refit_after(
    board: &mut PcbBoard,
    marks: &[FollowMark],
    inverses: Vec<BoardCommand>,
    patches: Vec<BoardPatch>,
) -> Result<(Vec<BoardCommand>, Vec<BoardPatch>), BoardCommandError> {
    match refit_command(board, marks) {
        Some(refit) => follow_up(board, inverses, patches, refit),
        None => Ok((inverses, patches)),
    }
}

/// `command`, owed by a run, applied after it in the same step: its inverse
/// and patch join the run's. All or nothing: a refused command puts back
/// what the run did. The radial refit and the live ring restore (#3499)
/// use it.
pub(super) fn follow_up(
    board: &mut PcbBoard,
    mut inverses: Vec<BoardCommand>,
    mut patches: Vec<BoardPatch>,
    command: BoardCommand,
) -> Result<(Vec<BoardCommand>, Vec<BoardPatch>), BoardCommandError> {
    match command.apply(board) {
        Ok(applied) => {
            inverses.push(applied.inverse);
            patches.push(applied.patch);
            Ok((inverses, patches))
        }
        Err(error) => {
            for inverse in inverses.into_iter().rev() {
                inverse
                    .apply(board)
                    .map_err(|e| BoardCommandError::RollbackFailed(e.to_string()))?;
            }
            Err(error)
        }
    }
}

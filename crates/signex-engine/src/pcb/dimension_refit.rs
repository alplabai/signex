//! Dimensions follow what they measure (#2507, #2906). The circles of a
//! board a radial, diameter or centre-mark dimension can measure (round
//! pads and drill holes too, #3611), and the
//! refit: after the commands of a new edit, the board engine puts each
//! dimension that is off what it measures back on it (a circle, or where
//! an angular dimension's two edges cross, `dimension_edges`) and moves a
//! leader, baseline or datum dimension with its object
//! (`dimension_follow`), in the same undo step, so undo and redo take both
//! back together. A locked dimension stays where it is.

use std::cell::OnceCell;
use std::collections::HashMap;

use pcb_geom::Shape;
use signex_types::pcb::{Footprint, Pad, PcbBoard};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::{DimensionKind, MeasuredCircle};
use signex_types::pcb_free::free_pad_frame;
use signex_types::pcb_graphic::BoardGraphicKind;
use uuid::Uuid;

use super::command::{BoardCommand, BoardPatch};
use super::dimension_edges::{MeasuredLine, line_by_id, refit_angular};
use super::dimension_follow::{FollowMark, follow_object};
use super::eco::stable_uuid;
use super::error::BoardCommandError;
use super::items::BoardItem;

/// Every arc and circle on `board` a radial dimension can measure: the
/// free arcs (copper or not), the board drawings that are arcs or circles,
/// with the radius the view and the outputs draw
/// (`pcb_geom::circle_radius`: the distance to the rim point), and the
/// round pads and round drill holes of the parts and the free pads (#3611,
/// `pad_circles`).
pub fn board_circles(board: &PcbBoard) -> impl Iterator<Item = MeasuredCircle> + '_ {
    ranked_circles(board).map(|(circle, _)| circle)
}

/// Which of two circles whose edges are as near a click wins: the drill
/// hole before any other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PickRank {
    Hole,
    Other,
}

/// [`board_circles`], each with its [`PickRank`].
fn ranked_circles(board: &PcbBoard) -> impl Iterator<Item = (MeasuredCircle, PickRank)> + '_ {
    let drawn = drawn_circles(board).map(|circle| (circle, PickRank::Other));
    let placed = board.footprints.iter().flat_map(|footprint| {
        (footprint.pads.iter())
            .flat_map(move |pad| pad_circles(footprint, pad).into_iter().flatten())
    });
    let frame = free_pad_frame();
    let free = (board.free.pads.iter())
        .flat_map(move |pad| pad_circles(&frame, pad).into_iter().flatten());
    drawn.chain(placed).chain(free)
}

/// The id a dimension on `pad`'s drill hole names in `measures`: derived
/// from the pad's uuid, as the pad's own uuid names its rim (#3611). Pad
/// uuids are unique on a board, so this id is too; a reader recomputes it,
/// it is never stored on the pad.
pub fn pad_hole_id(pad: Uuid) -> Uuid {
    stable_uuid(&[b"pad-hole", pad.as_bytes()])
}

/// The circles of `pad` in the frame of `footprint` (a free pad's is
/// `free_pad_frame`): its drill hole when the hole is round (a slot is
/// not), then its rim when the copper is a disc (a rectangle, an oval
/// longer than it is wide or any other shape is not), each with the size
/// the view and the outputs draw (`pcb_geom::pad_hole_shape`,
/// `pcb_geom::pad_shape`).
fn pad_circles(footprint: &Footprint, pad: &Pad) -> [Option<(MeasuredCircle, PickRank)>; 2] {
    [
        pad_hole_circle(footprint, pad).map(|circle| (circle, PickRank::Hole)),
        pad_rim_circle(footprint, pad).map(|circle| (circle, PickRank::Other)),
    ]
}

fn pad_hole_circle(footprint: &Footprint, pad: &Pad) -> Option<MeasuredCircle> {
    let hole = pcb_geom::pad_hole_shape(footprint, pad).ok()??;
    disc_circle(pad_hole_id(pad.uuid), &hole)
}

fn pad_rim_circle(footprint: &Footprint, pad: &Pad) -> Option<MeasuredCircle> {
    let copper = pcb_geom::pad_shape(footprint, pad).ok()?;
    disc_circle(pad.uuid, &copper)
}

/// `shape` as the circle `uuid` names, when it is a disc of some size.
fn disc_circle(uuid: Uuid, shape: &Shape) -> Option<MeasuredCircle> {
    let Shape::Disc { center, radius } = *shape else {
        return None;
    };
    let radius = pcb_geom::nm_to_mm(radius);
    (radius > 0.0).then_some(MeasuredCircle {
        uuid,
        centre: center.to_mm(),
        radius,
    })
}

/// The free arcs and the board drawings that are arcs or circles.
fn drawn_circles(board: &PcbBoard) -> impl Iterator<Item = MeasuredCircle> + '_ {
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

/// The arc or circle `uuid` names on `board`: a free arc's, a drawing's, a
/// pad's rim by the pad's uuid or its drill hole by [`pad_hole_id`]. A pad
/// is found by comparing ids, so every edit's refit works out the shape of
/// the one pad it measures only.
pub fn circle_by_id(board: &PcbBoard, uuid: Uuid) -> Option<MeasuredCircle> {
    drawn_circles(board)
        .find(|circle| circle.uuid == uuid)
        .or_else(|| pad_circle_by_id(board, uuid))
}

fn pad_circle_by_id(board: &PcbBoard, uuid: Uuid) -> Option<MeasuredCircle> {
    let frame = free_pad_frame();
    let placed = (board.footprints.iter())
        .flat_map(|footprint| footprint.pads.iter().map(move |pad| (footprint, pad)));
    let free = board.free.pads.iter().map(|pad| (&frame, pad));
    placed.chain(free).find_map(|(footprint, pad)| {
        if pad.uuid == uuid {
            pad_rim_circle(footprint, pad)
        } else if pad_hole_id(pad.uuid) == uuid {
            pad_hole_circle(footprint, pad)
        } else {
            None
        }
    })
}

/// Which pad circle an id names: the pad's footprint (`None` for a free
/// pad), its index there, and whether it is the drill hole or the rim.
#[derive(Debug, Clone, Copy)]
struct PadCircleAt {
    footprint: Option<usize>,
    pad: usize,
    hole: bool,
}

/// Every pad rim and drill hole id of a board, mapped to where its pad
/// is: one pass over the pads for a refit that resolves many dimensions,
/// so a dimension whose pad is gone costs a lookup, not a scan (#3611).
struct PadCircles<'a> {
    board: &'a PcbBoard,
    frame: Footprint,
    /// In pad order: ids are unique on a board, but a duplicate is tried
    /// in turn, as `pad_circle_by_id` tries it.
    by_id: HashMap<Uuid, Vec<PadCircleAt>>,
}

impl<'a> PadCircles<'a> {
    fn of(board: &'a PcbBoard) -> Self {
        let placed = (board.footprints.iter().enumerate()).flat_map(|(index, footprint)| {
            (footprint.pads.iter().enumerate()).map(move |(pad, p)| (Some(index), pad, p.uuid))
        });
        let free = (board.free.pads.iter().enumerate()).map(|(pad, p)| (None, pad, p.uuid));
        let mut by_id: HashMap<Uuid, Vec<PadCircleAt>> = HashMap::new();
        for (footprint, pad, uuid) in placed.chain(free) {
            let at = |hole| PadCircleAt {
                footprint,
                pad,
                hole,
            };
            by_id.entry(uuid).or_default().push(at(false));
            by_id.entry(pad_hole_id(uuid)).or_default().push(at(true));
        }
        Self {
            board,
            frame: free_pad_frame(),
            by_id,
        }
    }

    /// The circle `uuid` names: a pad's rim or its drill hole.
    fn circle(&self, uuid: Uuid) -> Option<MeasuredCircle> {
        let named = self.by_id.get(&uuid)?;
        named.iter().find_map(|at| self.circle_at(*at))
    }

    fn circle_at(&self, at: PadCircleAt) -> Option<MeasuredCircle> {
        let (footprint, pad) = match at.footprint {
            Some(index) => {
                let footprint = self.board.footprints.get(index)?;
                (footprint, footprint.pads.get(at.pad)?)
            }
            None => (&self.frame, self.board.free.pads.get(at.pad)?),
        };
        if at.hole {
            pad_hole_circle(footprint, pad)
        } else {
            pad_rim_circle(footprint, pad)
        }
    }
}

/// The arc or circle of `board` whose edge is nearest `at`, when it is
/// within `reach` mm of it. Two edges as near, to the nm: a drill hole
/// wins (#3611: a round pad's rim and its hole compete for every click
/// inside the pad).
pub fn circle_near(
    board: &PcbBoard,
    at: signex_types::pcb::Point,
    reach: f64,
) -> Option<MeasuredCircle> {
    ranked_circles(board)
        .map(|(circle, rank)| (circle.edge_distance(at), rank, circle))
        .filter(|(distance, _, _)| *distance <= reach)
        .min_by_key(|(distance, rank, _)| (whole_nm(*distance), *rank))
        .map(|(_, _, circle)| circle)
}

/// `mm` rounded to whole nm, the storage unit: distances that round alike
/// are a tie. An integer key keeps the order total, as `min_by` needs.
fn whole_nm(mm: f64) -> i64 {
    (mm * 1e6).round() as i64
}

/// `dimension` put back on what it measures on `board`: a radial, diameter
/// or centre-mark one on its circle, an angular one where its two edges
/// cross (#2906). `None` for another kind, when what it measures is not on
/// `board`, it already sits on it, or it is locked (#2582: a locked
/// dimension does not move). A leader, baseline or datum dimension follows
/// its object by the object's move instead (`dimension_follow`).
pub fn refit_on(dimension: &BoardDimension, board: &PcbBoard) -> Option<BoardDimension> {
    refit_in(dimension, &[board])
}

/// [`refit_on`] finding what `dimension` measures on the first of `boards`
/// that holds it: a drag preview holds the carried items alone, so an
/// angular dimension with one edge carried finds the other on the board.
pub fn refit_in(dimension: &BoardDimension, boards: &[&PcbBoard]) -> Option<BoardDimension> {
    refit_by(
        dimension,
        |id| boards.iter().find_map(|board| circle_by_id(board, id)),
        |id| boards.iter().find_map(|board| line_by_id(board, id)),
    )
}

/// [`refit_in`] with what `dimension` measures found by `circle` (a
/// radial, diameter or centre mark) or `line` (an angular one's edges).
fn refit_by(
    dimension: &BoardDimension,
    circle: impl Fn(Uuid) -> Option<MeasuredCircle>,
    line: impl Fn(Uuid) -> Option<MeasuredLine>,
) -> Option<BoardDimension> {
    // A kind this build does not know follows nothing.
    let kind = dimension.effective_kind()?;
    if dimension.locked {
        return None;
    }
    if kind.measures_circle() {
        let circle = circle(dimension.measures?)?;
        return dimension.refit_to(&circle);
    }
    if kind == DimensionKind::Angular {
        let first = line(dimension.measures?)?;
        let second = line(dimension.measures_2?)?;
        return refit_angular(dimension, &first, &second);
    }
    None
}

/// The dimensions of `board` that are off what they measure, each put
/// back on it, and those whose object moved since `marks` were taken (the
/// board before the edit), each moved with it. A dimension whose object is
/// gone stays where it is. The pads' circles are looked up by id from one
/// map, built the first time a dimension needs a pad (#3611).
pub fn refit_dimensions(board: &PcbBoard, marks: &[FollowMark]) -> Vec<BoardDimension> {
    let pads = OnceCell::new();
    let circle = |id: Uuid| {
        drawn_circles(board)
            .find(|circle| circle.uuid == id)
            .or_else(|| pads.get_or_init(|| PadCircles::of(board)).circle(id))
    };
    let line = |id: Uuid| line_by_id(board, id);
    board
        .free
        .dimensions
        .iter()
        .filter_map(|dimension| {
            refit_by(dimension, &circle, &line).or_else(|| {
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

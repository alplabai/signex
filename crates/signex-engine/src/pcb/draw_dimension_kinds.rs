//! The dimensions of the #2906 kinds the placement tools draw, re-exported
//! from `draw`. Pure: each builds the dimension the last click of its tool
//! places, on the layer it is given. Diameter and centre mark sit on an
//! arc or circle, angular on two straight edges; baseline, datum and leader
//! take a list of clicks. See docs/PCB_TOOLS.md, "Dimension kinds".

use signex_types::format::pcb_layer_token;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::{DimensionKind, MeasuredCircle};
use signex_types::pcb_layer::PcbLayer;
use uuid::Uuid;

use super::dimension_edges::{MeasuredLine, angular_points, crossing, line_near};
use super::dimension_follow::object_under;
use super::dimension_refit::circle_near;
use super::draw_free::RADIAL_PICK_REACH_MM;

/// How near a track or a drawn line, in mm, an Angular Dimension click
/// must land to pick it as an edge.
pub const EDGE_PICK_REACH_MM: f64 = 1.0;

/// How near an object, in mm, a leader's tip must land to point at it and
/// follow it.
pub const LEADER_PICK_REACH_MM: f64 = 0.5;

/// Why an Angular Dimension click picks nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AngularRefusal {
    /// No track or drawn line under the click: an arc, a pad or bare board.
    NotStraight,
    /// The second edge is the first or runs parallel to it: no vertex.
    Parallel,
    /// The arc's click is on the vertex: no radius.
    NoArc,
}

/// A dimension of `kind` (radial, diameter or centre mark) on the arc or
/// circle of `board` whose edge is nearest `at`, within
/// [`RADIAL_PICK_REACH_MM`], from its centre toward `at`, on `layer`;
/// `None` for another kind or with no arc or circle there.
pub fn new_circle_dimension(
    kind: DimensionKind,
    board: &PcbBoard,
    id: Uuid,
    at: Point,
    layer: PcbLayer,
) -> Option<BoardDimension> {
    if !kind.measures_circle() {
        return None;
    }
    let circle = circle_near(board, at, RADIAL_PICK_REACH_MM)?;
    circle_dimension_on(kind, id, &circle, at, layer)
}

/// A dimension of `kind` (radial, diameter or centre mark) on `circle`, from
/// its centre toward `toward`, on `layer`; `None` for another kind.
pub fn circle_dimension_on(
    kind: DimensionKind,
    id: Uuid,
    circle: &MeasuredCircle,
    toward: Point,
    layer: PcbLayer,
) -> Option<BoardDimension> {
    if !kind.measures_circle() {
        return None;
    }
    let mut dimension = BoardDimension::on_circle(kind, id, circle, toward);
    dimension.layer = pcb_layer_token(layer);
    Some(dimension)
}

/// The track or drawn line of `board` an Angular Dimension click at `at`
/// picks, within [`EDGE_PICK_REACH_MM`].
pub fn angular_edge(board: &PcbBoard, at: Point) -> Result<MeasuredLine, AngularRefusal> {
    line_near(board, at, EDGE_PICK_REACH_MM).ok_or(AngularRefusal::NotStraight)
}

/// The two edges the first two Angular Dimension clicks pick; refused when
/// either picks nothing straight or the second is the first or parallel
/// to it.
pub fn angular_edges(
    board: &PcbBoard,
    first_at: Point,
    second_at: Point,
) -> Result<(MeasuredLine, MeasuredLine), AngularRefusal> {
    let first = angular_edge(board, first_at)?;
    let second = angular_edge(board, second_at)?;
    check_edges(&first, &second)?;
    Ok((first, second))
}

fn check_edges(first: &MeasuredLine, second: &MeasuredLine) -> Result<(), AngularRefusal> {
    if first.uuid == second.uuid || crossing(first, second).is_none() {
        return Err(AngularRefusal::Parallel);
    }
    Ok(())
}

/// The angular dimension on the edges the clicks at `first_at` and
/// `second_at` pick, its arc as far from the vertex as `toward` and in the
/// angle that holds it, on `layer`.
pub fn new_angular_dimension(
    board: &PcbBoard,
    id: Uuid,
    (first_at, second_at, toward): (Point, Point, Point),
    layer: PcbLayer,
) -> Result<BoardDimension, AngularRefusal> {
    let (first, second) = angular_edges(board, first_at, second_at)?;
    angular_dimension_between(id, (&first, &second), toward, layer)
}

/// The angular dimension between two edges, its arc as far from the vertex
/// as `toward` and in the angle that holds it, on `layer`.
pub fn angular_dimension_between(
    id: Uuid,
    (first, second): (&MeasuredLine, &MeasuredLine),
    toward: Point,
    layer: PcbLayer,
) -> Result<BoardDimension, AngularRefusal> {
    check_edges(first, second)?;
    let (vertex, start, end) =
        angular_points(first, second, toward).ok_or(AngularRefusal::NoArc)?;
    // The arc's radius is the offset (the drawing reads `|offset|`): the
    // arc click's distance from the vertex, which `start` and `end` lie at.
    let radius = distance(vertex, toward);
    let mut dimension = BoardDimension::new(id, start, end, radius);
    dimension.set_kind(DimensionKind::Angular);
    dimension.measures = Some(first.uuid);
    dimension.measures_2 = Some(second.uuid);
    dimension.vertex = Some(vertex);
    dimension.layer = pcb_layer_token(layer);
    Ok(dimension)
}

/// The distance in mm from `a` to `b`.
fn distance(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

/// A baseline, datum or leader dimension from its tool's `clicks`, on
/// `layer`; `None` for another kind or too few clicks:
/// - baseline: the base, the first measured point, then the further ones;
///   the base and the first point apart;
/// - datum: the origin, then one feature or more, measured along X; `end`
///   is the feature farthest from the origin, which must not be on it (an
///   edit refuses a dimension whose two points are one);
/// - leader: the tip, the elbows, then where the text goes, apart from the
///   tip. It points at no object ([`with_leader_object`] finds it).
pub fn new_listed_dimension(
    kind: DimensionKind,
    id: Uuid,
    clicks: &[Point],
    layer: PcbLayer,
) -> Option<BoardDimension> {
    let (&first, rest) = clicks.split_first()?;
    let mut dimension = match kind {
        DimensionKind::Baseline => {
            let (&end, further) = rest.split_first()?;
            DimensionKind::Aligned.measure(first, end)?;
            let mut dimension = BoardDimension::new(id, first, end, 0.0);
            dimension.points = further.to_vec();
            dimension
        }
        DimensionKind::Datum => {
            let far = rest
                .iter()
                .copied()
                .max_by(|a, b| distance(first, *a).total_cmp(&distance(first, *b)))?;
            if distance(first, far) <= 0.0 {
                return None;
            }
            let mut dimension = BoardDimension::new(id, first, far, 0.0);
            dimension.origin = Some(first);
            dimension.points = rest.to_vec();
            dimension
        }
        DimensionKind::Leader => {
            let (&spot, elbows) = rest.split_last()?;
            if distance(first, spot) <= 0.0 {
                return None;
            }
            let mut dimension = BoardDimension::new(id, first, spot, 0.0);
            dimension.points = elbows.to_vec();
            dimension
        }
        DimensionKind::Aligned
        | DimensionKind::Horizontal
        | DimensionKind::Vertical
        | DimensionKind::Radial
        | DimensionKind::Diameter
        | DimensionKind::Angular
        | DimensionKind::CenterMark => return None,
    };
    dimension.set_kind(kind);
    dimension.layer = pcb_layer_token(layer);
    Some(dimension)
}

/// `dimension` (a leader) pointing at the object of `board` under its tip,
/// within [`LEADER_PICK_REACH_MM`], which it then follows; at none when
/// nothing is there.
pub fn with_leader_object(board: &PcbBoard, mut dimension: BoardDimension) -> BoardDimension {
    if dimension.effective_kind() == Some(DimensionKind::Leader) {
        dimension.measures = object_under(board, dimension.start, LEADER_PICK_REACH_MM);
    }
    dimension
}

//! Board outline from a selection (#2409): selected lines that close one
//! loop become the board outline, one undo step. The lines stay where they
//! are. Refused while the board sketch owns the outline, and for lines that
//! are open, branch or make several loops (`pcb_geom::closed_path`). The
//! outline from typed corners (`set_board_outline`, #4092) is checked and
//! built here too.

use std::collections::BTreeSet;

use pcb_geom::closed_path;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_sketch::BoardSketch;
use uuid::Uuid;

use super::{ToolEdit, ToolRefusal, ToolReport};
use crate::pcb::command::BoardCommand;

/// The outline the lines `tracks` names close, as an edit.
pub fn outline_from_tracks(
    board: &PcbBoard,
    tracks: &BTreeSet<Uuid>,
) -> Result<ToolEdit, ToolRefusal> {
    if board.sketch.as_ref().is_some_and(BoardSketch::owns_outline) {
        return Err(ToolRefusal::OutlineOwnedBySketch);
    }
    let outline = closed_lines(board, tracks)?;
    Ok(ToolEdit {
        report: ToolReport {
            outline_points: outline.len(),
            ..ToolReport::default()
        },
        commands: vec![BoardCommand::SetBoardOutline { outline }],
    })
}

/// Why corners typed for a board outline (#4092) make none. The points
/// are said as they were typed.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum OutlineCornersRefusal {
    #[error("`corners` takes three or more corners x,y;x,y;x,y")]
    TooFew,
    #[error("`corners` repeats the corner {x},{y}")]
    Repeated { x: f64, y: f64 },
    #[error("the outline crosses itself near {x},{y} mm")]
    Crosses { x: f64, y: f64 },
    #[error("the outline encloses no area")]
    NoArea,
}

/// Whether `corners`, in order and closed implicitly, make a board outline:
/// three or more, none repeated next to the one before it (the last joins
/// the first), edges that do not cross or fold back, and an area. Either
/// winding. Pure geometry, so it reads the corners in any one frame.
pub fn check_outline_corners(corners: &[Point]) -> Result<(), OutlineCornersRefusal> {
    let n = corners.len();
    if n < 3 {
        return Err(OutlineCornersRefusal::TooFew);
    }
    for i in 0..n {
        let (a, b) = (corners[i], corners[(i + 1) % n]);
        if a == b {
            return Err(OutlineCornersRefusal::Repeated { x: b.x, y: b.y });
        }
    }
    let twice_area: f64 = (0..n)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    // Corners all on one line enclose nothing, whatever their order.
    let flat = twice_area.abs() <= AREA_EPS_MM2;
    if flat && on_one_line(corners) {
        return Err(OutlineCornersRefusal::NoArea);
    }
    for i in 0..n {
        for j in i + 1..n {
            let edge = |k: usize| (corners[k], corners[(k + 1) % n]);
            let adjacent = j == i + 1 || (i == 0 && j == n - 1);
            if let Some(at) = edges_meet(edge(i), edge(j), adjacent) {
                return Err(OutlineCornersRefusal::Crosses { x: at.x, y: at.y });
            }
        }
    }
    if flat {
        return Err(OutlineCornersRefusal::NoArea);
    }
    Ok(())
}

/// Whether every corner lies on the line through the first two.
fn on_one_line(corners: &[Point]) -> bool {
    let (a, b) = (corners[0], corners[1]);
    (corners.iter())
        .all(|c| ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() <= AREA_EPS_MM2)
}

/// Below this twice-area (mm²) the corners lie on one line.
const AREA_EPS_MM2: f64 = 1e-9;

/// Where edges `p` and `q` meet beyond what an outline allows: anywhere for
/// two edges apart; for `adjacent` ones (sharing a corner), only where one
/// folds back along the other.
fn edges_meet(p: (Point, Point), q: (Point, Point), adjacent: bool) -> Option<Point> {
    let cross =
        |o: Point, a: Point, b: Point| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let on = |a: Point, b: Point, c: Point| {
        c.x >= a.x.min(b.x) && c.x <= a.x.max(b.x) && c.y >= a.y.min(b.y) && c.y <= a.y.max(b.y)
    };
    let (d1, d2) = (cross(q.0, q.1, p.0), cross(q.0, q.1, p.1));
    let (d3, d4) = (cross(p.0, p.1, q.0), cross(p.0, p.1, q.1));
    if adjacent {
        // Collinear and pointing back: the far end of one lies on the other.
        let collinear = d1 == 0.0 && d2 == 0.0;
        let far = [p.0, p.1, q.0, q.1]
            .into_iter()
            .find(|c| (on(p.0, p.1, *c) && on(q.0, q.1, *c)) && !shared(p, q, *c));
        return far.filter(|_| collinear);
    }
    if ((d1 > 0.0) != (d2 > 0.0)) && ((d3 > 0.0) != (d4 > 0.0)) && d1 != 0.0 && d2 != 0.0 {
        let t = d3 / (d3 - d4);
        return Some(Point::new(
            q.0.x + t * (q.1.x - q.0.x),
            q.0.y + t * (q.1.y - q.0.y),
        ));
    }
    [(d1, p.0, q), (d2, p.1, q), (d3, q.0, p), (d4, q.1, p)]
        .into_iter()
        .find(|(d, c, (a, b))| *d == 0.0 && on(*a, *b, *c))
        .map(|(_, c, _)| c)
}

/// Whether `c` is the corner edges `p` and `q` share.
fn shared(p: (Point, Point), q: (Point, Point), c: Point) -> bool {
    (c == p.0 || c == p.1) && (c == q.0 || c == q.1)
}

/// `corners` (board points, checked by [`check_outline_corners`]) as the
/// board outline, one edit; refused while the board sketch owns the
/// outline, as Board Shape from Selection is.
pub fn outline_from_corners(
    board: &PcbBoard,
    corners: Vec<Point>,
) -> Result<ToolEdit, ToolRefusal> {
    if board.sketch.as_ref().is_some_and(BoardSketch::owns_outline) {
        return Err(ToolRefusal::OutlineOwnedBySketch);
    }
    Ok(ToolEdit {
        report: ToolReport {
            outline_points: corners.len(),
            ..ToolReport::default()
        },
        commands: vec![BoardCommand::SetBoardOutline { outline: corners }],
    })
}

/// The corners of the loop the tracks `tracks` names close.
pub(super) fn closed_lines(
    board: &PcbBoard,
    tracks: &BTreeSet<Uuid>,
) -> Result<Vec<Point>, ToolRefusal> {
    let lines: Vec<(Point, Point)> = board
        .segments
        .iter()
        .filter(|s| tracks.contains(&s.uuid))
        .map(|s| (s.start, s.end))
        .collect();
    if lines.is_empty() {
        return Err(ToolRefusal::NothingSelected);
    }
    closed_path(&lines).map_err(|why| ToolRefusal::Path(why.to_string()))
}

#[cfg(test)]
mod corner_tests {
    use super::*;

    fn corners(list: &[(f64, f64)]) -> Vec<Point> {
        list.iter().map(|&(x, y)| Point::new(x, y)).collect()
    }

    /// #4092: a rectangle, a five-corner polygon and its reverse winding
    /// make an outline.
    #[test]
    fn simple_polygons_in_either_winding_make_an_outline() {
        let five = corners(&[
            (0.0, 0.0),
            (30.0, 0.0),
            (30.0, 20.0),
            (15.0, 30.0),
            (0.0, 20.0),
        ]);
        let mut reversed = five.clone();
        reversed.reverse();
        for outline in [
            corners(&[(0.0, 0.0), (30.0, 0.0), (30.0, 20.0), (0.0, 20.0)]),
            five,
            reversed,
        ] {
            assert_eq!(check_outline_corners(&outline), Ok(()), "{outline:?}");
        }
    }

    /// #4092: too few corners, a repeated corner, a crossing, a fold back and
    /// corners on one line are each refused with their reason.
    #[test]
    fn bad_corners_are_refused_with_their_reason() {
        use OutlineCornersRefusal as R;
        let cases = [
            (corners(&[(0.0, 0.0), (1.0, 0.0)]), R::TooFew),
            (
                corners(&[(0.0, 0.0), (10.0, 0.0), (10.0, 0.0), (0.0, 5.0)]),
                R::Repeated { x: 10.0, y: 0.0 },
            ),
            (
                corners(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 0.0)]),
                R::Repeated { x: 0.0, y: 0.0 },
            ),
            (
                corners(&[(0.0, 0.0), (10.0, 10.0), (10.0, 0.0), (0.0, 10.0)]),
                R::Crosses { x: 5.0, y: 5.0 },
            ),
            (
                corners(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (10.0, 2.0)]),
                R::Crosses { x: 10.0, y: 2.0 },
            ),
            (corners(&[(0.0, 0.0), (10.0, 0.0), (5.0, 0.0)]), R::NoArea),
        ];
        for (outline, why) in cases {
            assert_eq!(check_outline_corners(&outline), Err(why), "{outline:?}");
        }
    }

    /// #4092: the corners become the one outline command, as given.
    #[test]
    fn corners_become_one_outline_command() {
        let board: PcbBoard = serde_json::from_value(serde_json::json!({
            "uuid": Uuid::from_u128(1),
            "setup": {"clearance": 0.2}
        }))
        .expect("a board");
        let triangle = corners(&[(0.0, 0.0), (5.0, 0.0), (5.0, 5.0)]);
        let edit = outline_from_corners(&board, triangle.clone()).expect("no sketch");
        assert_eq!(
            edit.commands,
            vec![BoardCommand::SetBoardOutline { outline: triangle }]
        );
        assert_eq!(edit.report.outline_points, 3);
    }
}

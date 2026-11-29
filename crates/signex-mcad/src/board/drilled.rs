//! Round holes drilled in the profile (#2498). A round hole that stays
//! clear of the outline and of every other hole is not cut with a boolean:
//! its circle joins the outline in the profile that is extruded, so the
//! body comes out of one sweep with its holes in it. A boolean per hole
//! costs time in proportion to the faces the body already has, so cutting
//! holes one by one grows with the square of their number; the sweep does
//! not. Holes that overlap, touch, sit at the outline or meet a cut-out are
//! still cut one by one. Rules: docs/BOARD_OUTPUT.md, "STEP export".

use std::collections::HashMap;

use solidcore::curve::curve::Curve;
use solidcore::primitive::api_curves::create_analytic_circle;
use solidcore::{Kernel, Point3};

use super::Hole;
use super::profile::{distance_to_ring, inside_ring};
use crate::error::{McadError, kernel_call};

/// A drilled hole keeps at least this much board (mm) to the outline and
/// to every other hole; a closer one is cut with a boolean.
const CLEARANCE_MM: f64 = 1e-3;

/// A corner within this distance (mm) of a hole's circle lies on its wall.
const ON_WALL_MM: f64 = 1e-5;

/// Side of the square cells the holes are filed in, mm: about one via
/// pitch, so a cell holds a few vias.
const CELL_MM: f64 = 1.0;

/// A hole spanning more cells than this is checked against every corner
/// rather than filed cell by cell.
const MAX_CELLS: usize = 4096;

/// A round hole: its position in the hole list, its centre and radius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Round {
    pub(super) index: usize,
    pub(super) center: [f64; 2],
    pub(super) radius: f64,
}

impl Round {
    /// The corners of the box round the hole, grown by `margin`.
    fn bounds(&self, margin: f64) -> ([f64; 2], [f64; 2]) {
        let reach = self.radius + margin;
        (
            [self.center[0] - reach, self.center[1] - reach],
            [self.center[0] + reach, self.center[1] + reach],
        )
    }
}

/// Round holes filed by where they are, so a lookup reads a few of them
/// instead of all.
#[derive(Debug, Default)]
pub(super) struct RoundIndex {
    rounds: Vec<Round>,
    cells: HashMap<(i64, i64), Vec<usize>>,
    /// Holes too large to file cell by cell.
    big: Vec<usize>,
}

impl RoundIndex {
    /// `rounds` filed in the cells their box, grown by `margin`, covers.
    fn new(rounds: Vec<Round>, margin: f64) -> Self {
        let mut index = Self {
            rounds,
            ..Self::default()
        };
        let boxes: Vec<_> = index.rounds.iter().map(|r| r.bounds(margin)).collect();
        for (slot, (lo, hi)) in boxes.into_iter().enumerate() {
            match cells(lo, hi) {
                Some(cells) => {
                    for cell in cells {
                        index.cells.entry(cell).or_default().push(slot);
                    }
                }
                None => index.big.push(slot),
            }
        }
        index
    }

    /// `drilled` filed to find their walls by: each box grown a little, so
    /// a corner rounded just off its circle's box is still found.
    pub(super) fn walls(drilled: &[Round]) -> Self {
        Self::new(drilled.to_vec(), CLEARANCE_MM)
    }

    /// The holes filed in a cell the box `lo`..`hi` covers, each once;
    /// every hole when the box covers too many cells.
    fn near(&self, lo: [f64; 2], hi: [f64; 2]) -> Vec<Round> {
        let Some(cells) = cells(lo, hi) else {
            return self.rounds.clone();
        };
        let mut slots: Vec<usize> = cells
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .chain(&self.big)
            .copied()
            .collect();
        slots.sort_unstable();
        slots.dedup();
        slots.into_iter().map(|slot| self.rounds[slot]).collect()
    }

    /// The position in the hole list of the hole whose wall every one of
    /// `corners` lies on.
    pub(super) fn wall_of(&self, corners: &[[f64; 3]]) -> Option<usize> {
        let first = corners.first()?;
        let p = [first[0], first[1]];
        self.near(p, p)
            .into_iter()
            .find(|round| {
                corners.iter().all(|c| {
                    let d = (c[0] - round.center[0]).hypot(c[1] - round.center[1]);
                    (d - round.radius).abs() <= ON_WALL_MM
                })
            })
            .map(|round| round.index)
    }
}

/// The cells the box `lo`..`hi` covers; `None` for more than
/// [`MAX_CELLS`] or a box that is not finite.
fn cells(lo: [f64; 2], hi: [f64; 2]) -> Option<impl Iterator<Item = (i64, i64)>> {
    if !lo.iter().chain(&hi).all(|c| c.is_finite()) {
        return None;
    }
    let cell = |x: f64| (x / CELL_MM).floor() as i64;
    let (x0, x1, y0, y1) = (cell(lo[0]), cell(hi[0]), cell(lo[1]), cell(hi[1]));
    let width = usize::try_from(x1.checked_sub(x0)?.checked_add(1)?).ok()?;
    let height = usize::try_from(y1.checked_sub(y0)?.checked_add(1)?).ok()?;
    if width.checked_mul(height)? > MAX_CELLS {
        return None;
    }
    Some((x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y))))
}

/// The round holes of `rounds` that are drilled in the profile: inside the
/// outline `ring` and clear of it, of every other round hole and of the box
/// round every cut-out and pocket of `holes`, by [`CLEARANCE_MM`]. In hole
/// order.
pub(super) fn profile_holes(ring: &[[f64; 2]], holes: &[Hole], rounds: &[Round]) -> Vec<Round> {
    let index = RoundIndex::new(rounds.to_vec(), 0.0);
    let cut_boxes: Vec<([f64; 2], [f64; 2])> = holes
        .iter()
        .filter_map(|hole| match hole {
            Hole::Round { .. } => None,
            Hole::Polygon(points) | Hole::Pocket {
                outline: points, ..
            } => Some(bounds_of(points)),
        })
        .collect();
    rounds
        .iter()
        .filter(|round| {
            let clear_of_outline = inside_ring(ring, round.center)
                && distance_to_ring(ring, round.center) >= round.radius + CLEARANCE_MM;
            let (lo, hi) = round.bounds(CLEARANCE_MM);
            let clear_of_rounds = index.near(lo, hi).iter().all(|other| {
                other.index == round.index
                    || (other.center[0] - round.center[0]).hypot(other.center[1] - round.center[1])
                        >= round.radius + other.radius + CLEARANCE_MM
            });
            let clear_of_cuts = cut_boxes
                .iter()
                .all(|(a, b)| hi[0] < a[0] || b[0] < lo[0] || hi[1] < a[1] || b[1] < lo[1]);
            clear_of_outline && clear_of_rounds && clear_of_cuts
        })
        .copied()
        .collect()
}

/// The box round `points`; non-finite coordinates are skipped (the cut-out
/// is refused later).
fn bounds_of(points: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    points.iter().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            )
        },
    )
}

/// The circles of `drilled` at z = 0, to join the outline's profile.
pub(super) fn hole_profiles(kernel: &Kernel, drilled: &[Round]) -> Result<Vec<Curve>, McadError> {
    drilled
        .iter()
        .map(|round| {
            let center = Point3::new(round.center[0], round.center[1], 0.0);
            kernel_call("hole profile", || {
                create_analytic_circle(kernel, center, round.radius).map(Curve::from)
            })
        })
        .collect()
}

/// Fails with a kernel error unless every drilled hole got a wall face, so
/// the caller cuts the holes one by one instead.
pub(super) fn check_walls(drilled: &[Round], walled: &[usize]) -> Result<(), McadError> {
    let mut walled = walled.to_vec();
    walled.sort_unstable();
    walled.dedup();
    let every = drilled
        .iter()
        .all(|round| walled.binary_search(&round.index).is_ok());
    if every {
        Ok(())
    } else {
        Err(McadError::Kernel {
            operation: "drill holes",
            message: "a drilled hole has no wall face".to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(index: usize, x: f64, y: f64, radius: f64) -> Round {
        Round {
            index,
            center: [x, y],
            radius,
        }
    }

    const SQUARE: [[f64; 2]; 4] = [[0.0, 0.0], [20.0, 0.0], [20.0, 20.0], [0.0, 20.0]];

    #[test]
    fn clear_round_holes_are_drilled_in_order() {
        let rounds = [round(0, 5.0, 5.0, 0.5), round(1, 15.0, 15.0, 0.5)];
        let holes = [
            Hole::Round {
                center: [5.0, 5.0],
                diameter: 1.0,
            },
            Hole::Round {
                center: [15.0, 15.0],
                diameter: 1.0,
            },
        ];
        assert_eq!(profile_holes(&SQUARE, &holes, &rounds), rounds.to_vec());
    }

    #[test]
    fn overlapping_touching_and_edge_holes_are_cut_instead() {
        let rounds = [
            // Overlapping pair.
            round(0, 5.0, 5.0, 1.0),
            round(1, 6.0, 5.0, 1.0),
            // Touching pair.
            round(2, 10.0, 10.0, 1.0),
            round(3, 12.0, 10.0, 1.0),
            // At the outline.
            round(4, 0.5, 15.0, 1.0),
            // Clear of everything.
            round(5, 15.0, 15.0, 1.0),
            // Inside the cut-out's box.
            round(6, 15.0, 4.0, 0.2),
        ];
        let cutout = Hole::Polygon(vec![[14.0, 3.0], [17.0, 3.0], [17.0, 6.0], [14.0, 6.0]]);
        let holes = [cutout];
        let drilled = profile_holes(&SQUARE, &holes, &rounds);
        assert_eq!(drilled, vec![rounds[5]]);
    }

    #[test]
    fn a_wall_is_found_by_its_corners() {
        let index = RoundIndex::new(
            vec![round(3, 5.0, 5.0, 0.5), round(7, 300.0, 5.0, 200.0)],
            0.0,
        );
        assert_eq!(index.wall_of(&[[5.5, 5.0, 0.0], [5.5, 5.0, 1.6]]), Some(3));
        assert_eq!(index.wall_of(&[[500.0, 5.0, 0.0]]), Some(7), "a big hole");
        assert_eq!(index.wall_of(&[[5.6, 5.0, 0.0]]), None);
        assert_eq!(index.wall_of(&[]), None);
    }

    #[test]
    fn a_hole_without_a_wall_fails_like_the_kernel() {
        let drilled = [round(2, 5.0, 5.0, 0.5), round(4, 9.0, 5.0, 0.5)];
        assert!(check_walls(&drilled, &[4, 2, 2]).is_ok());
        assert!(
            check_walls(&drilled, &[4])
                .is_err_and(|e| e.is_kernel_failure())
        );
    }
}

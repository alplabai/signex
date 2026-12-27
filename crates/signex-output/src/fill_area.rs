//! One reading of a filled outline in the drawn outputs (#4266): the board
//! PDF and SVG fill what `pcb_geom::drawn_or_normalised` says an outline
//! holds, the copper the design rule check and the Gerber writer read. A
//! plain outline is drawn as given, byte for byte; only one that crosses
//! itself (all it encloses) or holds no area (nothing) is drawn otherwise.

use pcb_geom::{PointNm, Polygon, drawn_or_normalised};

/// A filled area as drawn: an outer ring, then its holes.
pub(crate) type Rings = Vec<Vec<(f64, f64)>>;

/// `rings` (an outer ring, then its holes), with `per_unit` integer steps
/// to one unit of their coordinates, as pcb-geom reads the area they hold:
/// `None` when that is the rings as given, so the caller draws them
/// unchanged; else each piece's rings, outer first (none for no area). A
/// coordinate that is not finite leaves the rings as given.
pub(crate) fn area_rings(rings: &[Vec<(f64, f64)>], per_unit: f64) -> Option<Vec<Rings>> {
    let to_steps = |ring: &Vec<(f64, f64)>| -> Option<Vec<PointNm>> {
        (ring.iter())
            .map(|&(x, y)| {
                let (x, y) = (x * per_unit, y * per_unit);
                (x.is_finite() && y.is_finite())
                    .then(|| PointNm::new(x.round() as i64, y.round() as i64))
            })
            .collect()
    };
    let mut steps: Vec<Vec<PointNm>> = (rings.iter())
        .filter(|ring| ring.len() >= 3)
        .map(to_steps)
        .collect::<Option<_>>()?;
    if steps.is_empty() {
        return None;
    }
    let outer = steps.remove(0);
    let drawn = Polygon::new(outer, steps);
    let pieces = drawn_or_normalised(drawn.clone());
    if pieces.as_slice() == std::slice::from_ref(&drawn) {
        return None;
    }
    let back = |ring: &[PointNm]| -> Vec<(f64, f64)> {
        (ring.iter())
            .map(|p| (p.x as f64 / per_unit, p.y as f64 / per_unit))
            .collect()
    };
    let rings = (pieces.iter())
        .map(|piece| {
            std::iter::once(back(&piece.outer))
                .chain(piece.holes.iter().map(|hole| back(hole)))
                .collect()
        })
        .collect();
    Some(rings)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A five-pointed star of radius 10 drawn as one ring, each corner
    /// joined to the second one on: its centre is enclosed twice, so an
    /// even-odd fill leaves it bare.
    fn star() -> Vec<(f64, f64)> {
        (0..5)
            .map(|k| {
                let angle = (90.0 + 144.0 * f64::from(k)).to_radians();
                (10.0 * angle.cos(), 10.0 * angle.sin())
            })
            .collect()
    }

    #[test]
    fn a_plain_outline_is_drawn_as_given() {
        let square = vec![(0.0, 0.0), (5.0, 0.0), (5.0, 5.0), (0.0, 5.0)];
        let hole = vec![(1.0, 1.0), (1.0, 2.0), (2.0, 2.0), (2.0, 1.0)];
        assert_eq!(area_rings(&[square, hole], 1000.0), None);
    }

    #[test]
    fn an_outline_with_no_area_draws_nothing() {
        let line = vec![(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)];
        assert_eq!(area_rings(&[line], 1000.0), Some(Vec::new()));
    }

    /// A crossing outline is drawn as all it encloses: the star comes back
    /// as its ten-cornered outline with no hole, so an even-odd fill of it
    /// covers the centre.
    #[test]
    fn a_crossing_outline_is_drawn_as_all_it_encloses() {
        let pieces = area_rings(&[star()], 1000.0).expect("read otherwise");
        assert_eq!(pieces.len(), 1, "{pieces:?}");
        assert_eq!(pieces[0].len(), 1, "no hole: {pieces:?}");
        assert_eq!(pieces[0][0].len(), 10, "{pieces:?}");
    }
}

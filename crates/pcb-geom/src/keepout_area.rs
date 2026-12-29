//! What each keepout of a board keeps copper out of (#4345, #4349), one
//! reading for the design rule check, the router, the obstacle checks and
//! the package comparison: a board-sketch keepout its boundary as drawn; a
//! keepout drawn on the board the area its zone holds as picking reads it
//! ([`zone_area_pieces`]), a self-crossing outline as all it encloses and
//! its holes open ("a hole is a hole", Caner, 2026-12-27).

use signex_types::pcb::PcbBoard;
use signex_types::pcb_sketch::PcbKeepout;

use crate::region::Polygon;
use crate::units::{GeomError, PointNm};
use crate::zone_fill::zone_area_pieces;

/// Every keepout of `board`, the board sketch's then those drawn as zones,
/// with the polygons it keeps copper out of. An error for a boundary corner
/// the geometry cannot hold: the keepout keeps nothing out where it is read,
/// and the check says so.
pub fn board_keepouts(board: &PcbBoard) -> Vec<(PcbKeepout, Result<Vec<Polygon>, GeomError>)> {
    let sketch = (board.sketch.iter())
        .flat_map(|stored| stored.keepouts.iter())
        .map(|keepout| (keepout.clone(), boundary_area(keepout)));
    let drawn = board.zones.iter().filter_map(|zone| {
        let keepout = zone.as_keepout()?;
        let area = zone_area_pieces(zone).map_or_else(|| boundary_area(&keepout), Ok);
        Some((keepout, area))
    });
    sketch.chain(drawn).collect()
}

/// `keepout`'s boundary as drawn, one polygon with no hole.
fn boundary_area(keepout: &PcbKeepout) -> Result<Vec<Polygon>, GeomError> {
    let ring = (keepout.boundary.iter())
        .map(|&p| PointNm::from_mm(p, "keepout.boundary"))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(vec![Polygon::new(ring, Vec::new())])
}

//! The board drawn over the package: its outline, cut-outs and copper
//! keep-outs, placed by the exporter's frame rule (`FabFrame`).

use pcb_geom::{PointNm, Polygon};
use signex_output::fab::FabFrame;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_layer::CopperLayer;

use crate::FileFunction;

/// One keep-out of the board in the file frame, with the copper layers it
/// keeps clear.
pub(super) struct Keepout {
    pub layers: Vec<CopperLayer>,
    /// The outline drawn over the package, as the person drew it.
    pub ring: Vec<PointNm>,
    /// What it keeps copper out of (`pcb_geom::board_keepouts`): a keep-out
    /// zone's area with its holes open (#4349).
    pub areas: Vec<Polygon>,
}

/// The board outline then each cut-out, the board sketch's and the placed
/// parts' (#3201), in the file frame. A ring with a point the geometry
/// cannot hold is left out, as the exporter leaves it.
pub(super) fn outline(board: &PcbBoard) -> Vec<Vec<PointNm>> {
    let frame = FabFrame::of(board);
    let every = board.cutouts();
    let cutouts = every.iter().map(|cutout| cutout.boundary.as_slice());
    std::iter::once(board.outline.as_slice())
        .chain(cutouts)
        .filter_map(|ring| ring_in_frame(ring, frame))
        .collect()
}

/// Every keep-out of the board that keeps copper out: the keep-outs drawn
/// on the board (#2373) and those the board sketch baked, as the design
/// rule check reads them (`pcb_geom::board_keepouts`).
pub(super) fn keepouts(board: &PcbBoard) -> Vec<Keepout> {
    let frame = FabFrame::of(board);
    (pcb_geom::board_keepouts(board).into_iter())
        .filter_map(|(keepout, areas)| {
            let layers: Vec<CopperLayer> = keepout
                .layers
                .iter()
                .filter_map(|layer| layer.copper())
                .collect();
            if layers.is_empty() {
                return None;
            }
            let ring = ring_in_frame(&keepout.boundary, frame)?;
            let in_frame = |points: &[PointNm]| points.iter().map(|&p| frame.point(p)).collect();
            let areas = (areas.ok()?.iter())
                .map(|area| {
                    Polygon::new(
                        in_frame(&area.outer),
                        area.holes.iter().map(|h| in_frame(h)).collect(),
                    )
                })
                .collect();
            Some(Keepout {
                layers,
                ring,
                areas,
            })
        })
        .collect()
}

/// The keep-out areas that apply to `board_layer` on a board of `copper`
/// copper layers: Top is L1, Bottom is Ln, an inner keep-out applies to
/// every inner layer (the file numbers inner layers by position, the board
/// by name).
pub(super) fn keepouts_on(
    keepouts: &[Keepout],
    board_layer: &FileFunction,
    copper: u32,
) -> Vec<Polygon> {
    let FileFunction::Copper { number, .. } = *board_layer else {
        return Vec::new();
    };
    keepouts
        .iter()
        .filter(|keepout| {
            keepout.layers.iter().any(|layer| match layer {
                CopperLayer::Top => number == 1,
                CopperLayer::Bottom => number == copper,
                CopperLayer::Inner(_) => number > 1 && number < copper,
            })
        })
        .flat_map(|keepout| keepout.areas.iter().cloned())
        .collect()
}

/// `ring` in the file frame; `None` for fewer than three points or a
/// point the geometry cannot hold.
fn ring_in_frame(ring: &[Point], frame: FabFrame) -> Option<Vec<PointNm>> {
    if ring.len() < 3 {
        return None;
    }
    ring.iter()
        .map(|point| frame.of_mm(*point, "board overlay").ok())
        .collect()
}

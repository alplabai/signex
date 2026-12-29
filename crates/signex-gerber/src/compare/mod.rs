//! Compare with board (#2539, mockup row 193d): a package read back against the
//! board it should come from. The board side is the Signex exporter's own
//! output for the board, read through the same reader, so the frame, the
//! shapes and the layer functions are decided once (`FabFrame`, the
//! exporter) and never re-derived here. Rules: `docs/GERBER_VIEWER.md`,
//! "Compare with board".

mod figure;
mod matching;
mod objects;
mod overlay;
mod reference;

use pcb_geom::{EdgeGaps, FailedFill, PointNm, Shape};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::CopperLayer;

pub use figure::Figure;

use crate::package::Package;
use crate::{FileFunction, SourceLine};

/// How far two objects may differ and still be the same object.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompareOptions {
    /// Per axis, in nm, for positions, extents and hole sizes.
    pub tolerance_nm: i64,
}

/// Why a board cannot be compared at all.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompareRefusal {
    /// Pours whose fill could not be computed (#4012), in board order: the
    /// board's images would miss their copper.
    #[error("the fill of {} pour(s) could not be computed", .0.len())]
    PourFillsFailed(Vec<FailedFill>),
    /// Solid zones whose outline the geometry cannot hold (#4211), in board
    /// order: the board's images would miss their copper too.
    #[error("the outline of {} copper zone(s) could not be converted", .0.len())]
    ZoneOutlinesFailed(Vec<signex_output::fab::FailedZone>),
    /// Pads whose shape cannot be built (#4288): the board's images would
    /// miss them.
    #[error("the shape of {} pad(s) cannot be built", .0.len())]
    PadsUnbuildable(Vec<signex_output::fab::UnbuildablePad>),
    /// Mask or paste openings that cannot be built (#4328): the board's
    /// images would miss them.
    #[error("{} mask or paste opening(s) cannot be built", .0.len())]
    OpeningsUnbuildable(Vec<signex_output::fab::UnbuildableOpening>),
    /// Copper on a layer name this build does not know (#4216): the board's
    /// images might miss it.
    #[error("{} copper item(s) are on a layer name this build does not know", .0.len())]
    UnknownLayers(Vec<signex_output::fab::UnknownLayerItem>),
}

/// The default tolerance: 0.010 mm.
pub const DEFAULT_TOLERANCE_NM: i64 = 10_000;

impl Default for CompareOptions {
    fn default() -> Self {
        CompareOptions {
            tolerance_nm: DEFAULT_TOLERANCE_NM,
        }
    }
}

/// What kind of difference a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DifferenceKind {
    /// On the board, not in the package's file. On a mask, paste or legend
    /// layer it is that layer's material; the viewer filters by layer.
    MissingCopper,
    /// In the package's file, not on the board.
    ExtraCopper,
    /// A hole at the same place with another size.
    DrillSizeMismatch,
    /// A file with no board layer: drawn, not compared.
    UnmatchedLayer,
    /// An object the reader could not build. Never counted as missing.
    NotReadable,
}

/// One difference between the package and the board.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub kind: DifferenceKind,
    /// The package layer, an index into [`Package::layers`].
    pub layer: usize,
    /// The board layer it was compared with; `None` for an unmatched one.
    pub board_layer: Option<FileFunction>,
    /// Where to zoom to, in the file frame.
    pub at: PointNm,
    /// The box of the object (min, max); `None` when it has no shape.
    pub extent: Option<(PointNm, PointNm)>,
    /// The X2 net and pin of the object that carries them.
    pub net: Option<String>,
    pub pin: Option<(String, String)>,
    pub size_in_file_nm: Option<i64>,
    pub size_on_board_nm: Option<i64>,
    /// Extra copper that meets a board keep-out of its layer.
    pub inside_keepout: bool,
    /// The package line the object was read from; `None` for what only the
    /// board has.
    pub source: Option<SourceLine>,
    /// The object's own shapes, so the viewer draws the copper itself (a
    /// missing track along its path); empty for an unmatched layer.
    pub shapes: Vec<Shape>,
    /// What the object is and its size; `None` for an unmatched layer.
    pub figure: Option<Figure>,
    /// The board pins a track or arc starts and ends on, where a pad is
    /// there; both `None` for any other object.
    pub ends: [Option<(String, String)>; 2],
}

/// Which board layer a package layer is compared with.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerMatch {
    pub layer: usize,
    /// `None`: drawn, not compared.
    pub board: Option<FileFunction>,
    /// Chosen by the user rather than by the layer's function.
    pub by_hand: bool,
}

/// The board drawn over the package, in the file frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BoardOverlay {
    /// The board outline, then each cut-out.
    pub outline: Vec<Vec<PointNm>>,
    /// Every keep-out that keeps copper out, drawn and baked from the
    /// board sketch.
    pub keepouts: Vec<OverlayKeepout>,
    /// The board's copper as the exporter draws it, per copper layer.
    pub copper: Vec<(FileFunction, Vec<Shape>)>,
}

/// One board keep-out over the package: its ring in the file frame and the
/// copper layers it keeps clear.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayKeepout {
    pub ring: Vec<PointNm>,
    pub layers: Vec<CopperLayer>,
}

/// The result of one comparison.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Comparison {
    /// One per package layer, in layer order.
    pub matching: Vec<LayerMatch>,
    /// By layer, kind, then position.
    pub differences: Vec<Difference>,
    pub overlay: BoardOverlay,
}

/// The board layers a package layer may be compared with, as the exporter
/// names them (copper L1..Ln, mask, paste, legend, the profile, each drill
/// file), in the order of [`FileFunction`]; empty for a board the exporter
/// refuses (no outline, or a pour whose fill could not be computed, which
/// [`compare_with_board`] refuses to compare). The viewer's picker for a
/// file with no match offers these.
pub fn board_layers(board: &PcbBoard) -> Vec<FileFunction> {
    // The layers do not depend on how far a pour keeps from the edge.
    let none = EdgeGaps::none();
    let mut layers: Vec<FileFunction> = (reference::of_board(board, &none).ok().flatten())
        .map(|reference| {
            reference
                .layers
                .into_iter()
                .filter_map(|layer| layer.function)
                .collect()
        })
        .unwrap_or_default();
    layers.sort();
    layers.dedup();
    layers
}

/// Compare `package` with `board`. `by_hand` overrides the match of a
/// package layer: `Some` compares it with that board layer, `None` leaves
/// it as a drawing; the last entry for a layer wins. A board with no
/// outline gives every layer unmatched and no other difference. A board
/// with a pour whose fill could not be computed is refused (#4012): its
/// images would miss that copper, so every difference there would be false.
/// `edge_gaps` is the board-edge gap each pour keeps, from the board's
/// design rules (`signex_drc::DrcRules::pour_edge_gaps`), so the board
/// side is the copper the export writes (#4299).
pub fn compare_with_board(
    package: &Package,
    board: &PcbBoard,
    edge_gaps: &EdgeGaps,
    options: &CompareOptions,
    by_hand: &[(usize, Option<FileFunction>)],
) -> Result<Comparison, CompareRefusal> {
    let tolerance = options.tolerance_nm.max(0);
    let keepouts = overlay::keepouts(board);
    let mut overlay = BoardOverlay {
        outline: overlay::outline(board),
        keepouts: keepouts
            .iter()
            .map(|k| OverlayKeepout {
                ring: k.ring.clone(),
                layers: k.layers.clone(),
            })
            .collect(),
        copper: Vec::new(),
    };
    let Some(reference) = reference::of_board(board, edge_gaps)? else {
        let matching: Vec<LayerMatch> = (0..package.layers.len())
            .map(|layer| LayerMatch {
                layer,
                board: None,
                by_hand: false,
            })
            .collect();
        let differences = matching
            .iter()
            .map(|m| objects::unmatched(m.layer, &package.layers[m.layer].image))
            .collect();
        return Ok(Comparison {
            matching,
            differences,
            overlay,
        });
    };
    let copper_count = reference::copper_count(&reference);
    let matching = matching::match_layers(package, &reference, copper_count, by_hand);
    let pins = objects::pins_of(&reference, tolerance);
    let mut differences = Vec::new();
    for found in &matching {
        let image = &package.layers[found.layer].image;
        let Some(board_layer) = &found.board else {
            differences.push(objects::unmatched(found.layer, image));
            continue;
        };
        let layer_keepouts = overlay::keepouts_on(&keepouts, board_layer, copper_count);
        let input = objects::LayerInput {
            layer: found.layer,
            board: board_layer,
            package: image,
            reference: matching::reference_image(&reference, board_layer, copper_count),
            tolerance,
            keepouts: &layer_keepouts,
            pins: &pins,
        };
        objects::compare_layer(&input, &mut differences);
    }
    differences.sort_by_key(|d| (d.layer, d.kind, d.at));
    overlay.copper = reference::copper_shapes(&reference);
    Ok(Comparison {
        matching,
        differences,
        overlay,
    })
}

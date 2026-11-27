//! A sketch tool click that changed nothing, and why (#2571). Each refusal
//! is worded from `sketch_warnings.ftl`.

use signex_bake::TraceError;
use signex_i18n::{Translatable, ids};
use signex_sketch::SplitError;
use signex_sketch::sketch::PatternCycle;

use crate::library::messages::SketchConstraintTag;

/// The tool whose typed dimension was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionTool {
    Fillet,
    Chamfer,
    Offset,
    LinearPattern,
    Slot,
}

impl DimensionTool {
    pub const ALL: [DimensionTool; 5] = [
        DimensionTool::Fillet,
        DimensionTool::Chamfer,
        DimensionTool::Offset,
        DimensionTool::LinearPattern,
        DimensionTool::Slot,
    ];
}

/// A refused tool click or constraint. `value` is what was typed.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolRefusal {
    ConstraintBadDimension {
        constraint: SketchConstraintTag,
        value: String,
    },
    ConstraintSelectionMismatch {
        constraint: SketchConstraintTag,
    },
    MakePadNoLines,
    MakePadNoSolve,
    MakePadTooFewVertices,
    MakePadWalkFailed(TraceError),
    Dimension {
        tool: DimensionTool,
        value: String,
    },
    SlotNoWidth,
    SlotSameCentres,
    PolygonBadSides {
        value: String,
        min: u32,
        max: u32,
    },
    PolygonNoSize,
    FilletMissed,
    FilletSecondMissed,
    FilletNoSharedEndpoint,
    FilletColinear,
    FilletRadiusTooLarge,
    TrimMissed,
    ChamferMissed,
    ChamferSecondMissed,
    ChamferLineGone,
    ChamferNoSharedEndpoint,
    ChamferEndpointMissing,
    ChamferColinear,
    ChamferTooLong,
    ExtendMissed,
    ExtendLineGone,
    ExtendEndpointMissing,
    ExtendEndNotFree,
    ExtendNothingAhead,
    MirrorDegenerateLine,
    MirrorCycle(PatternCycle),
    PatternCycle(PatternCycle),
    EdgeArcCollinear,
    TangentArcPlaceholder,
    BreakMissed,
    BreakMidpointDropped,
    BreakFailed(SplitError),
    OffsetNoSelection,
    OffsetSelectionGone,
    OffsetPointSelected,
    OffsetDegenerateLine,
}

impl ToolRefusal {
    /// The refusal as a catalog message.
    pub fn message(&self) -> Translatable {
        use ToolRefusal as R;
        let id = match self {
            R::ConstraintBadDimension { constraint, value } => {
                return Translatable::new(ids::SKETCH_WARNING_CONSTRAINT_BAD_DIMENSION)
                    .arg("constraint", format!("{constraint:?}"))
                    .arg("value", value.as_str());
            }
            R::ConstraintSelectionMismatch { constraint } => {
                return Translatable::new(ids::SKETCH_WARNING_CONSTRAINT_SELECTION_MISMATCH)
                    .arg("constraint", format!("{constraint:?}"));
            }
            R::MakePadWalkFailed(error) => {
                return Translatable::new(ids::SKETCH_WARNING_MAKE_PAD_WALK_FAILED)
                    .arg("error", format!("{error:?}"));
            }
            R::Dimension { tool, value } => {
                return Translatable::new(dimension_id(*tool)).arg("value", value.as_str());
            }
            R::PolygonBadSides { value, min, max } => {
                return Translatable::new(ids::SKETCH_WARNING_POLYGON_BAD_SIDES)
                    .arg("value", value.as_str())
                    .arg("min", min.to_string())
                    .arg("max", max.to_string());
            }
            R::MirrorCycle(cycle) => return cycle_message(ids::SKETCH_WARNING_MIRROR_CYCLE, cycle),
            R::PatternCycle(cycle) => {
                return cycle_message(ids::SKETCH_WARNING_PATTERN_CYCLE, cycle);
            }
            R::BreakFailed(error) => {
                return Translatable::new(ids::SKETCH_WARNING_BREAK_FAILED)
                    .arg("error", error.to_string());
            }
            R::MakePadNoLines => ids::SKETCH_WARNING_MAKE_PAD_NO_LINES,
            R::MakePadNoSolve => ids::SKETCH_WARNING_MAKE_PAD_NO_SOLVE,
            R::MakePadTooFewVertices => ids::SKETCH_WARNING_MAKE_PAD_TOO_FEW_VERTICES,
            R::SlotNoWidth => ids::SKETCH_WARNING_SLOT_NO_WIDTH,
            R::SlotSameCentres => ids::SKETCH_WARNING_SLOT_SAME_CENTRES,
            R::PolygonNoSize => ids::SKETCH_WARNING_POLYGON_NO_SIZE,
            R::FilletMissed => ids::SKETCH_WARNING_FILLET_MISSED,
            R::FilletSecondMissed => ids::SKETCH_WARNING_FILLET_SECOND_MISSED,
            R::FilletNoSharedEndpoint => ids::SKETCH_WARNING_FILLET_NO_SHARED_ENDPOINT,
            R::FilletColinear => ids::SKETCH_WARNING_FILLET_COLINEAR,
            R::FilletRadiusTooLarge => ids::SKETCH_WARNING_FILLET_RADIUS_TOO_LARGE,
            R::TrimMissed => ids::SKETCH_WARNING_TRIM_MISSED,
            R::ChamferMissed => ids::SKETCH_WARNING_CHAMFER_MISSED,
            R::ChamferSecondMissed => ids::SKETCH_WARNING_CHAMFER_SECOND_MISSED,
            R::ChamferLineGone => ids::SKETCH_WARNING_CHAMFER_LINE_GONE,
            R::ChamferNoSharedEndpoint => ids::SKETCH_WARNING_CHAMFER_NO_SHARED_ENDPOINT,
            R::ChamferEndpointMissing => ids::SKETCH_WARNING_CHAMFER_ENDPOINT_MISSING,
            R::ChamferColinear => ids::SKETCH_WARNING_CHAMFER_COLINEAR,
            R::ChamferTooLong => ids::SKETCH_WARNING_CHAMFER_TOO_LONG,
            R::ExtendMissed => ids::SKETCH_WARNING_EXTEND_MISSED,
            R::ExtendLineGone => ids::SKETCH_WARNING_EXTEND_LINE_GONE,
            R::ExtendEndpointMissing => ids::SKETCH_WARNING_EXTEND_ENDPOINT_MISSING,
            R::ExtendEndNotFree => ids::SKETCH_WARNING_EXTEND_END_NOT_FREE,
            R::ExtendNothingAhead => ids::SKETCH_WARNING_EXTEND_NOTHING_AHEAD,
            R::MirrorDegenerateLine => ids::SKETCH_WARNING_MIRROR_DEGENERATE_LINE,
            R::EdgeArcCollinear => ids::SKETCH_WARNING_EDGE_ARC_COLLINEAR,
            R::TangentArcPlaceholder => ids::SKETCH_WARNING_TANGENT_ARC_PLACEHOLDER,
            R::BreakMissed => ids::SKETCH_WARNING_BREAK_MISSED,
            R::BreakMidpointDropped => ids::SKETCH_WARNING_BREAK_MIDPOINT_DROPPED,
            R::OffsetNoSelection => ids::SKETCH_WARNING_OFFSET_NO_SELECTION,
            R::OffsetSelectionGone => ids::SKETCH_WARNING_OFFSET_SELECTION_GONE,
            R::OffsetPointSelected => ids::SKETCH_WARNING_OFFSET_POINT_SELECTED,
            R::OffsetDegenerateLine => ids::SKETCH_WARNING_OFFSET_DEGENERATE_LINE,
        };
        Translatable::new(id)
    }
}

fn dimension_id(tool: DimensionTool) -> signex_i18n::MessageId {
    match tool {
        DimensionTool::Fillet => ids::SKETCH_WARNING_DIMENSION_FILLET,
        DimensionTool::Chamfer => ids::SKETCH_WARNING_DIMENSION_CHAMFER,
        DimensionTool::Offset => ids::SKETCH_WARNING_DIMENSION_OFFSET,
        DimensionTool::LinearPattern => ids::SKETCH_WARNING_DIMENSION_PATTERN,
        DimensionTool::Slot => ids::SKETCH_WARNING_DIMENSION_SLOT,
    }
}

fn cycle_message(id: signex_i18n::MessageId, cycle: &PatternCycle) -> Translatable {
    Translatable::new(id)
        .arg("pattern", cycle.pattern.0.to_string())
        .arg("through", cycle.through.0.to_string())
}

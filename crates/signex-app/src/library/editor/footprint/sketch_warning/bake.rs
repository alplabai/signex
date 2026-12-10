//! The bake's typed warnings worded from `sketch_warnings.ftl` (#2571).
//! Each argument is formatted as the bake's English text formatted it, so
//! the en-US text is unchanged.

use signex_bake::warning::{
    ArrayLabel, MaskSlot, NumberingFault, NumberingField, PatternLabel, ProfileAttr, SourceKind,
    SourceName,
};
use signex_bake::{BakeWarning, TraceError};
use signex_i18n::{MessageId, Translatable, ids};
use signex_types::pcb::Point;
use signex_types::pcb_pad_shape::PadShapeFault;

fn msg(id: MessageId) -> Translatable {
    Translatable::new(id)
}

/// An entity warning: `id` with the entity's id.
fn on_entity(id: MessageId, entity: impl ToString) -> Translatable {
    msg(id).arg("entity", entity.to_string())
}

fn on_pad(id: MessageId, pad: &str) -> Translatable {
    msg(id).arg("pad", pad)
}

fn on_source(id: MessageId, source: impl ToString) -> Translatable {
    msg(id).arg("source", source.to_string())
}

fn on_kind(id: MessageId, label: ArrayLabel, source: impl ToString) -> Translatable {
    on_source(id, source).arg("kind", array_label(label))
}

/// The profile object an open-profile warning names.
fn profile_object(attr: ProfileAttr) -> Translatable {
    msg(match attr {
        ProfileAttr::Courtyard => ids::SKETCH_WARNING_PROFILE_COURTYARD,
        ProfileAttr::Keepout => ids::SKETCH_WARNING_PROFILE_KEEPOUT,
        ProfileAttr::Cutout => ids::SKETCH_WARNING_PROFILE_CUTOUT,
        ProfileAttr::Pour => ids::SKETCH_WARNING_PROFILE_POUR,
        ProfileAttr::MaskOpening => ids::SKETCH_WARNING_PROFILE_MASK_OPENING,
        ProfileAttr::MaskExclude => ids::SKETCH_WARNING_PROFILE_MASK_EXCLUDE,
        ProfileAttr::PasteAperture => ids::SKETCH_WARNING_PROFILE_PASTE_APERTURE,
        ProfileAttr::Pad => ids::SKETCH_WARNING_PROFILE_PAD,
    })
}

fn array_label(label: ArrayLabel) -> Translatable {
    msg(match label {
        ArrayLabel::Linear => ids::SKETCH_WARNING_ARRAY_LINEAR,
        ArrayLabel::Grid => ids::SKETCH_WARNING_ARRAY_GRID,
        ArrayLabel::Polar => ids::SKETCH_WARNING_ARRAY_POLAR,
        ArrayLabel::Linked => ids::SKETCH_WARNING_ARRAY_LINKED,
    })
}

fn shape(kind: SourceKind) -> Translatable {
    msg(match kind {
        SourceKind::Point => ids::SKETCH_WARNING_SHAPE_POINT,
        SourceKind::Line => ids::SKETCH_WARNING_SHAPE_LINE,
        SourceKind::Arc => ids::SKETCH_WARNING_SHAPE_ARC,
        SourceKind::Circle => ids::SKETCH_WARNING_SHAPE_CIRCLE,
    })
}

fn source_name(name: &SourceName) -> Translatable {
    match *name {
        SourceName::Missing(id) => {
            msg(ids::SKETCH_WARNING_SOURCE_MISSING).arg("id", id.to_string())
        }
        SourceName::At { kind, at } => msg(ids::SKETCH_WARNING_SOURCE_AT)
            .arg("shape", shape(kind))
            .arg("x", format!("{:.3}", at.x))
            .arg("y", format!("{:.3}", at.y)),
        SourceName::Unplaced(kind) => {
            msg(ids::SKETCH_WARNING_SOURCE_UNPLACED).arg("shape", shape(kind))
        }
    }
}

fn numbering_fault(fault: &NumberingFault) -> Translatable {
    let id = if fault.parse {
        ids::SKETCH_WARNING_NUMBERING_PARSE
    } else {
        ids::SKETCH_WARNING_NUMBERING_EVAL
    };
    let field = msg(match fault.field {
        NumberingField::Start => ids::SKETCH_WARNING_NUMBERING_START,
        NumberingField::Step => ids::SKETCH_WARNING_NUMBERING_STEP,
    });
    msg(id)
        .arg("field", field)
        .arg("expr", fault.expr.as_str())
        .arg("error", fault.error.to_string())
}

fn pad_shape_fault(fault: PadShapeFault) -> Translatable {
    msg(match fault {
        PadShapeFault::DeltaNotStorable => ids::SKETCH_WARNING_FAULT_DELTA_NOT_STORABLE,
        PadShapeFault::DeltaMissing => ids::SKETCH_WARNING_FAULT_DELTA_MISSING,
        PadShapeFault::DeltaOnBothAxes => ids::SKETCH_WARNING_FAULT_DELTA_ON_BOTH_AXES,
        PadShapeFault::DeltaTooWide => ids::SKETCH_WARNING_FAULT_DELTA_TOO_WIDE,
        PadShapeFault::OutlineNotStorable => ids::SKETCH_WARNING_FAULT_OUTLINE_NOT_STORABLE,
        PadShapeFault::OutlineTooFewCorners => ids::SKETCH_WARNING_FAULT_OUTLINE_TOO_FEW_CORNERS,
        PadShapeFault::OutlineCrossesItself => ids::SKETCH_WARNING_FAULT_OUTLINE_CROSSES_ITSELF,
        PadShapeFault::OutlineHasNoArea => ids::SKETCH_WARNING_FAULT_OUTLINE_HAS_NO_AREA,
    })
}

/// The place of an open profile, as the warning shows it: to 0.01 mm.
fn at(message: Translatable, at: Point) -> Translatable {
    message
        .arg("x", format!("{:.2}", at.x))
        .arg("y", format!("{:.2}", at.y))
}

/// `warning` as a catalog message.
pub(super) fn bake_message(warning: &BakeWarning) -> Translatable {
    use BakeWarning as W;
    match warning {
        W::SeedNotAnEdge { entity, attr } => {
            on_entity(ids::SKETCH_WARNING_SEED_NOT_AN_EDGE, entity).arg("attr", attr.type_name())
        }
        W::ProfileBranches { entity, attr } => {
            on_entity(ids::SKETCH_WARNING_PROFILE_BRANCHES, entity).arg("attr", attr.type_name())
        }
        W::TraceFailed {
            entity,
            attr,
            error,
        } => on_entity(ids::SKETCH_WARNING_TRACE_FAILED, entity)
            .arg("attr", attr.type_name())
            .arg("error", format!("{error:?}")),
        W::ProfileOpen {
            attr,
            gap_mm,
            at: place,
        } => {
            let object = profile_object(*attr);
            match (gap_mm, place) {
                (Some(gap), Some(place)) => at(
                    msg(ids::SKETCH_WARNING_PROFILE_OPEN_GAP)
                        .arg("object", object)
                        .arg("gap", format!("{gap:.3}")),
                    *place,
                ),
                (None, Some(place)) => at(
                    msg(ids::SKETCH_WARNING_PROFILE_OPEN_AT).arg("object", object),
                    *place,
                ),
                (_, None) => msg(ids::SKETCH_WARNING_PROFILE_OPEN).arg("object", object),
            }
        }
        W::CourtyardExtra { entity } => on_entity(ids::SKETCH_WARNING_COURTYARD_EXTRA, entity),
        W::CourtyardCircle { entity } => on_entity(ids::SKETCH_WARNING_COURTYARD_CIRCLE, entity),
        W::CutoutRadiusFailed { entity, detail } => {
            on_entity(ids::SKETCH_WARNING_CUTOUT_RADIUS_FAILED, entity)
                .arg("detail", detail.as_str())
        }
        W::CutoutDepthFailed { entity, detail } => {
            on_entity(ids::SKETCH_WARNING_CUTOUT_DEPTH_FAILED, entity)
                .arg("detail", detail.as_str())
        }
        W::PourClearanceFailed { entity, detail } => {
            on_entity(ids::SKETCH_WARNING_POUR_CLEARANCE_FAILED, entity)
                .arg("detail", detail.as_str())
        }
        W::PourMinThicknessFailed { entity, detail } => {
            on_entity(ids::SKETCH_WARNING_POUR_MIN_THICKNESS_FAILED, entity)
                .arg("detail", detail.as_str())
        }
        W::PourCornersUnshapeable { entity } => {
            on_entity(ids::SKETCH_WARNING_POUR_CORNERS_UNSHAPEABLE, entity)
        }

        W::VScoreNotALine { entity } => on_entity(ids::SKETCH_WARNING_VSCORE_NOT_A_LINE, entity),
        W::VScoreStartMissing { entity } => {
            on_entity(ids::SKETCH_WARNING_VSCORE_START_MISSING, entity)
        }
        W::VScoreEndMissing { entity } => on_entity(ids::SKETCH_WARNING_VSCORE_END_MISSING, entity),
        W::VScoreDepthFailed { entity, detail } => {
            on_entity(ids::SKETCH_WARNING_VSCORE_DEPTH_FAILED, entity)
                .arg("detail", detail.as_str())
        }
        W::VScoreMinWebFailed { entity, detail } => {
            on_entity(ids::SKETCH_WARNING_VSCORE_MIN_WEB_FAILED, entity)
                .arg("detail", detail.as_str())
        }
        W::SilkNotASilkLayer { entity, layer } => {
            on_entity(ids::SKETCH_WARNING_SILK_NOT_A_SILK_LAYER, entity)
                .arg("layer", signex_types::format::pcb_layer_token(*layer))
        }
        W::SilkOnAPoint { entity } => on_entity(ids::SKETCH_WARNING_SILK_ON_A_POINT, entity),
        W::SilkEndpointMissing { entity, point } => {
            on_entity(ids::SKETCH_WARNING_SILK_ENDPOINT_MISSING, entity)
                .arg("point", point.to_string())
        }
        W::BodyTopPlanes { count } => {
            msg(ids::SKETCH_WARNING_BODY_TOP_PLANES).arg("count", count.to_string())
        }
        W::BodyOffsetNotFinite { expr, value, kept } => {
            msg(ids::SKETCH_WARNING_BODY_OFFSET_NOT_FINITE)
                .arg("expr", expr.as_str())
                .arg("value", value.to_string())
                .arg("kept", kept.to_string())
        }
        W::BodyOffsetOutOfRange { expr, value, kept } => {
            msg(ids::SKETCH_WARNING_BODY_OFFSET_OUT_OF_RANGE)
                .arg("expr", expr.as_str())
                .arg("value", value.to_string())
                .arg("kept", kept.to_string())
        }
        W::BodyOffsetFailed { expr, detail, kept } => msg(ids::SKETCH_WARNING_BODY_OFFSET_FAILED)
            .arg("expr", expr.as_str())
            .arg("detail", detail.as_str())
            .arg("kept", kept.to_string()),
        W::BodyProfileOpen => msg(ids::SKETCH_WARNING_BODY_PROFILE_OPEN),
        W::BodyProfileBranches => msg(ids::SKETCH_WARNING_BODY_PROFILE_BRANCHES),
        W::BodyTraceFailed { error } => {
            msg(ids::SKETCH_WARNING_BODY_TRACE_FAILED).arg("error", format!("{error:?}"))
        }
        W::BodyProfileExtra { count } => {
            msg(ids::SKETCH_WARNING_BODY_PROFILE_EXTRA).arg("count", count.to_string())
        }
        W::BodyChainIgnored { error } => match error {
            TraceError::OpenChain => msg(ids::SKETCH_WARNING_BODY_OPEN_CHAIN_IGNORED),
            TraceError::Branching => msg(ids::SKETCH_WARNING_BODY_BRANCHING_CHAIN_IGNORED),
            error => msg(ids::SKETCH_WARNING_BODY_CHAIN_IGNORED).arg("error", format!("{error:?}")),
        },

        W::FiducialPasteIgnored { pad } => on_pad(ids::SKETCH_WARNING_FIDUCIAL_PASTE_IGNORED, pad),
        W::FiducialDrillIgnored { pad } => on_pad(ids::SKETCH_WARNING_FIDUCIAL_DRILL_IGNORED, pad),
        W::FiducialShapeForced { pad } => on_pad(ids::SKETCH_WARNING_FIDUCIAL_SHAPE_FORCED, pad),
        W::PasteGridIgnored { pad } => on_pad(ids::SKETCH_WARNING_PASTE_GRID_IGNORED, pad),
        W::PasteCustomIgnored { pad } => on_pad(ids::SKETCH_WARNING_PASTE_CUSTOM_IGNORED, pad),
        W::TrapezoidNoCopper { pad, fault } => {
            on_pad(ids::SKETCH_WARNING_PAD_SHAPE_FAULT, pad).arg("fault", pad_shape_fault(*fault))
        }
        W::CustomProfileEmpty { pad } => on_pad(ids::SKETCH_WARNING_CUSTOM_PROFILE_EMPTY, pad),
        W::CustomProfileTraceFailed { pad, error } => {
            on_pad(ids::SKETCH_WARNING_CUSTOM_PROFILE_TRACE_FAILED, pad)
                .arg("error", format!("{error:?}"))
        }
        W::CustomProfileOpen { pad } => on_pad(ids::SKETCH_WARNING_CUSTOM_PROFILE_OPEN, pad),
        W::CustomProfileRefused { pad, fault } => {
            on_pad(ids::SKETCH_WARNING_PAD_SHAPE_FAULT, pad).arg("fault", pad_shape_fault(*fault))
        }

        W::ArrayOverCap {
            label,
            source,
            instances,
            limit,
        } => on_kind(ids::SKETCH_WARNING_ARRAY_OVER_CAP, *label, source)
            .arg("instances", instances.to_string())
            .arg("limit", limit.to_string()),
        W::ArrayCountOverflows {
            label,
            source,
            limit,
        } => on_kind(ids::SKETCH_WARNING_ARRAY_COUNT_OVERFLOWS, *label, source)
            .arg("limit", limit.to_string()),
        W::ArrayCountNotANumber {
            label,
            source,
            field,
        } => on_kind(ids::SKETCH_WARNING_ARRAY_COUNT_NOT_A_NUMBER, *label, source)
            .arg("field", field.field_name()),
        W::LinearCountRefused { source, count } => {
            on_source(ids::SKETCH_WARNING_LINEAR_COUNT_REFUSED, source)
                .arg("count", count.to_string())
        }
        W::GridSizeRefused { source, nx, ny } => {
            on_source(ids::SKETCH_WARNING_GRID_SIZE_REFUSED, source)
                .arg("nx", nx.to_string())
                .arg("ny", ny.to_string())
        }
        W::PolarCountRefused { source, count } => {
            on_source(ids::SKETCH_WARNING_POLAR_COUNT_REFUSED, source)
                .arg("count", count.to_string())
        }
        W::PolarSweepNotAnAngle { source } => {
            on_source(ids::SKETCH_WARNING_POLAR_SWEEP_NOT_AN_ANGLE, source)
        }
        W::PolarCenterUnplaced { center } => {
            msg(ids::SKETCH_WARNING_POLAR_CENTER_UNPLACED).arg("center", center.to_string())
        }
        W::PolarSourceUnplaced { source } => {
            on_source(ids::SKETCH_WARNING_POLAR_SOURCE_UNPLACED, source)
        }
        W::PatternSourceUnplaced { source } => {
            on_source(ids::SKETCH_WARNING_PATTERN_SOURCE_UNPLACED, source)
        }
        W::ArraySourceMissing { label, source } => {
            on_kind(ids::SKETCH_WARNING_ARRAY_SOURCE_MISSING, *label, source)
        }
        W::SourceNotPadOrSilk { pattern, name } => match pattern {
            PatternLabel::Array(label) => msg(ids::SKETCH_WARNING_ARRAY_NOT_PAD_OR_SILK)
                .arg("kind", array_label(*label))
                .arg("name", source_name(name)),
            PatternLabel::Pattern => {
                msg(ids::SKETCH_WARNING_PATTERN_NOT_PAD_OR_SILK).arg("name", source_name(name))
            }
        },
        W::PatternLoops { pattern } => {
            msg(ids::SKETCH_WARNING_PATTERN_LOOPS).arg("pattern", pattern.0.to_string())
        }
        W::PatternMissing { pattern } => {
            msg(ids::SKETCH_WARNING_PATTERN_MISSING).arg("pattern", pattern.0.to_string())
        }
        W::PatternChainBroken { pattern } => {
            msg(ids::SKETCH_WARNING_PATTERN_CHAIN_BROKEN).arg("pattern", pattern.0.to_string())
        }
        W::MirrorLineMissing { mirror } => {
            msg(ids::SKETCH_WARNING_MIRROR_LINE_MISSING).arg("mirror", mirror.0.to_string())
        }
        W::DepopulationFailed {
            label,
            source,
            slot,
            error,
        } => {
            let (id, i, j) = match *slot {
                MaskSlot::Cell(i, j) => (ids::SKETCH_WARNING_DEPOPULATION_CELL, i, Some(j)),
                MaskSlot::Index(i) => (ids::SKETCH_WARNING_DEPOPULATION_INDEX, i, None),
            };
            let message = on_kind(id, *label, source)
                .arg("i", i.to_string())
                .arg("error", format!("{error:?}"));
            match j {
                Some(j) => message.arg("j", j.to_string()),
                None => message,
            }
        }
        W::LinearNumberingFailed { source, fault } => {
            on_source(ids::SKETCH_WARNING_LINEAR_NUMBERING_FAILED, source)
                .arg("fault", numbering_fault(fault))
        }
        W::GridNumberingFailed { source, fault } => {
            on_source(ids::SKETCH_WARNING_GRID_NUMBERING_FAILED, source)
                .arg("fault", numbering_fault(fault))
        }
        W::BgaOnLinear { source } => on_source(ids::SKETCH_WARNING_BGA_ON_LINEAR, source),
        W::BgaStartRowInvalid { source, start_row } => {
            on_source(ids::SKETCH_WARNING_BGA_START_ROW, source).arg("row", start_row.to_string())
        }
        W::LinearNamesRanOut { source, index } => {
            on_source(ids::SKETCH_WARNING_LINEAR_NAMES_RAN_OUT, source)
                .arg("index", index.to_string())
        }
        W::GridNamesRanOut {
            source,
            i,
            j,
            index,
        } => on_source(ids::SKETCH_WARNING_GRID_NAMES_RAN_OUT, source)
            .arg("i", i.to_string())
            .arg("j", j.to_string())
            .arg("index", index.to_string()),
    }
}

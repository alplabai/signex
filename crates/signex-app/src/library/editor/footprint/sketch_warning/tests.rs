//! #2571: every sketch warning renders from the catalog, keeps the English
//! the code built before, and follows a language switch.

use signex_bake::TraceError;
use signex_bake::warning::{
    ArrayLabel, CountField, MaskSlot, NumberingFault, NumberingField, PatternLabel, ProfileAttr,
    SourceKind, SourceName,
};
use signex_expr::ExprError;
use signex_i18n::{I18n, LanguagePref};
use signex_sketch::SplitError;
use signex_sketch::array::ArrayId;
use signex_sketch::baked_kinds::BakedKind;
use signex_sketch::id::SketchEntityId;
use signex_sketch::sketch::PatternCycle;
use signex_types::pcb::Point;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_pad_shape::PadShapeFault;
use uuid::Uuid;

use super::*;
use crate::library::messages::SketchConstraintTag;

fn entity(n: u128) -> SketchEntityId {
    SketchEntityId(Uuid::from_u128(n))
}

fn pattern(n: u128) -> ArrayId {
    ArrayId(Uuid::from_u128(n))
}

/// An expression error whose Debug form has no braces, so the render
/// check below can look for unfilled arguments.
fn expr_error() -> ExprError {
    ExprError::Unknown("w".into())
}

fn fault() -> NumberingFault {
    NumberingFault {
        field: NumberingField::Start,
        expr: "1 +".into(),
        parse: true,
        error: expr_error(),
    }
}

/// One of every bake warning, with every value of the enums it names.
fn bake_samples() -> Vec<BakeWarning> {
    use BakeWarning as W;
    let (e, p) = (entity(1), pattern(2));
    let at = Point { x: 1.0, y: -2.5 };
    let mut out = Vec::new();
    for attr in ProfileAttr::ALL {
        out.extend([
            W::SeedNotAnEdge { entity: e, attr },
            W::ProfileBranches { entity: e, attr },
            W::TraceFailed {
                entity: e,
                attr,
                error: TraceError::OpenChain,
            },
            W::ProfileOpen {
                attr,
                gap_mm: Some(0.02),
                at: Some(at),
            },
            W::ProfileOpen {
                attr,
                gap_mm: None,
                at: Some(at),
            },
            W::ProfileOpen {
                attr,
                gap_mm: None,
                at: None,
            },
        ]);
    }
    for label in ArrayLabel::ALL {
        out.extend([
            W::ArrayOverCap {
                label,
                source: e,
                instances: 20_000,
                limit: 10_000,
            },
            W::ArrayCountOverflows {
                label,
                source: e,
                limit: 10_000,
            },
            W::ArraySourceMissing { label, source: e },
            W::DepopulationFailed {
                label,
                source: e,
                slot: MaskSlot::Cell(1, 2),
                error: expr_error(),
            },
            W::DepopulationFailed {
                label,
                source: e,
                slot: MaskSlot::Index(3),
                error: expr_error(),
            },
            W::SourceNotPadOrSilk {
                pattern: PatternLabel::Array(label),
                name: SourceName::Missing(e),
            },
        ]);
        for field in CountField::ALL {
            out.push(W::ArrayCountNotANumber {
                label,
                source: e,
                field,
            });
        }
    }
    for kind in SourceKind::ALL {
        out.extend([
            W::SourceNotPadOrSilk {
                pattern: PatternLabel::Pattern,
                name: SourceName::At { kind, at },
            },
            W::SourceNotPadOrSilk {
                pattern: PatternLabel::Pattern,
                name: SourceName::Unplaced(kind),
            },
        ]);
    }
    for fault in [
        PadShapeFault::DeltaNotStorable,
        PadShapeFault::DeltaMissing,
        PadShapeFault::DeltaOnBothAxes,
        PadShapeFault::DeltaTooWide,
        PadShapeFault::OutlineNotStorable,
        PadShapeFault::OutlineTooFewCorners,
        PadShapeFault::OutlineCrossesItself,
        PadShapeFault::OutlineHasNoArea,
    ] {
        out.push(W::TrapezoidNoCopper {
            pad: "1".into(),
            fault,
        });
    }
    let pad = || "A1".to_string();
    let detail = || "unknown parameter `w`".to_string();
    out.extend([
        W::CourtyardExtra { entity: e },
        W::CourtyardCircle { entity: e },
        W::CutoutRadiusFailed {
            entity: e,
            detail: detail(),
        },
        W::CutoutDepthFailed {
            entity: e,
            detail: detail(),
        },
        W::PourClearanceFailed {
            entity: e,
            detail: detail(),
        },
        W::PourMinThicknessFailed {
            entity: e,
            detail: detail(),
        },
        W::PourCornersUnshapeable { entity: e },
        W::VScoreNotALine { entity: e },
        W::VScoreStartMissing { entity: e },
        W::VScoreEndMissing { entity: e },
        W::VScoreDepthFailed {
            entity: e,
            detail: detail(),
        },
        W::VScoreMinWebFailed {
            entity: e,
            detail: detail(),
        },
        W::SilkNotASilkLayer {
            entity: e,
            layer: PcbLayer::Copper(CopperLayer::Top),
        },
        W::SilkOnAPoint { entity: e },
        W::SilkEndpointMissing {
            entity: e,
            point: entity(3),
        },
        W::BodyTopPlanes { count: 2 },
        W::BodyOffsetNotFinite {
            expr: "=1e400mm".into(),
            value: f64::INFINITY,
            kept: 0.5,
        },
        W::BodyOffsetOutOfRange {
            expr: "=1e39mm".into(),
            value: 1e39,
            kept: 0.5,
        },
        W::BodyOffsetFailed {
            expr: "(((".into(),
            detail: detail(),
            kept: 7.5,
        },
        W::BodyProfileOpen,
        W::BodyProfileBranches,
        W::BodyTraceFailed {
            error: TraceError::CircleInProfile,
        },
        W::BodyProfileExtra { count: 2 },
        W::BodyChainIgnored {
            error: TraceError::OpenChain,
        },
        W::BodyChainIgnored {
            error: TraceError::Branching,
        },
        W::BodyChainIgnored {
            error: TraceError::Runaway,
        },
        W::FiducialPasteIgnored { pad: pad() },
        W::FiducialDrillIgnored { pad: pad() },
        W::FiducialShapeForced { pad: pad() },
        W::PasteGridIgnored { pad: pad() },
        W::PasteCustomIgnored { pad: pad() },
        W::CustomProfileEmpty { pad: pad() },
        W::CustomProfileTraceFailed {
            pad: pad(),
            error: TraceError::Branching,
        },
        W::CustomProfileRefused {
            pad: pad(),
            fault: PadShapeFault::OutlineCrossesItself,
        },
        W::CustomProfileOpen { pad: pad() },
        W::LinearCountRefused {
            source: e,
            count: 0,
        },
        W::GridSizeRefused {
            source: e,
            nx: 0,
            ny: 3,
        },
        W::PolarCountRefused {
            source: e,
            count: -1,
        },
        W::PolarSweepNotAnAngle { source: e },
        W::PolarCenterUnplaced { center: e },
        W::PolarSourceUnplaced { source: e },
        W::PatternSourceUnplaced { source: e },
        W::PatternLoops { pattern: p },
        W::PatternMissing { pattern: p },
        W::PatternChainBroken { pattern: p },
        W::MirrorLineMissing { mirror: p },
        W::LinearNumberingFailed {
            source: e,
            fault: fault(),
        },
        W::GridNumberingFailed {
            source: e,
            fault: NumberingFault {
                field: NumberingField::Step,
                parse: false,
                ..fault()
            },
        },
        W::BgaOnLinear { source: e },
        W::BgaStartRowInvalid {
            source: e,
            start_row: 'I',
        },
        W::LinearNamesRanOut {
            source: e,
            index: 4,
        },
        W::GridNamesRanOut {
            source: e,
            i: 1,
            j: 2,
            index: 7,
        },
    ]);
    out
}

/// Every baked kind, for the "cleared" warning.
const KINDS: [BakedKind; 17] = [
    BakedKind::Pads,
    BakedKind::SilkF,
    BakedKind::SilkB,
    BakedKind::Courtyard,
    BakedKind::MaskOpenings,
    BakedKind::MaskExcludes,
    BakedKind::PasteApertures,
    BakedKind::Pours,
    BakedKind::Keepouts,
    BakedKind::Cutouts,
    BakedKind::VScores,
    BakedKind::BoardOutline,
    BakedKind::MountingHoles,
    BakedKind::BoardPours,
    BakedKind::Mechanical,
    BakedKind::ComponentAnchors,
    BakedKind::BodyOutline,
];

/// One of every tool refusal.
fn tool_samples() -> Vec<ToolRefusal> {
    use ToolRefusal as R;
    let cycle = PatternCycle {
        pattern: pattern(4),
        through: pattern(5),
    };
    let mut out: Vec<ToolRefusal> = DimensionTool::ALL
        .into_iter()
        .map(|tool| R::Dimension {
            tool,
            value: "1,5".into(),
        })
        .collect();
    out.extend([
        R::ConstraintBadDimension {
            constraint: SketchConstraintTag::Angle,
            value: "45deg".into(),
        },
        R::ConstraintSelectionMismatch {
            constraint: SketchConstraintTag::Parallel,
        },
        R::MakePadNoLines,
        R::MakePadNoSolve,
        R::MakePadTooFewVertices,
        R::MakePadWalkFailed(TraceError::Branching),
        R::SlotNoWidth,
        R::SlotSameCentres,
        R::PolygonBadSides {
            value: "two".into(),
            min: 3,
            max: 64,
        },
        R::PolygonNoSize,
        R::FilletMissed,
        R::FilletSecondMissed,
        R::FilletNoSharedEndpoint,
        R::FilletColinear,
        R::FilletRadiusTooLarge,
        R::TrimMissed,
        R::ChamferMissed,
        R::ChamferSecondMissed,
        R::ChamferLineGone,
        R::ChamferNoSharedEndpoint,
        R::ChamferEndpointMissing,
        R::ChamferColinear,
        R::ChamferTooLong,
        R::ExtendMissed,
        R::ExtendLineGone,
        R::ExtendEndpointMissing,
        R::ExtendEndNotFree,
        R::ExtendNothingAhead,
        R::MirrorDegenerateLine,
        R::MirrorCycle(cycle),
        R::PatternCycle(cycle),
        R::EdgeArcCollinear,
        R::TangentArcPlaceholder,
        R::BreakMissed,
        R::BreakMidpointDropped,
        R::BreakFailed(SplitError::TooCloseToEndpoint),
        R::OffsetNoSelection,
        R::OffsetSelectionGone,
        R::OffsetPointSelected,
        R::OffsetDegenerateLine,
    ]);
    out
}

/// Every sketch warning: every solve note, bake warning, cleared kind,
/// tool refusal and a failed edit.
fn every_warning() -> Vec<SketchWarning> {
    let mut out: Vec<SketchWarning> = SolveWarning::ALL.into_iter().map(Into::into).collect();
    out.extend(bake_samples().into_iter().map(SketchWarning::Bake));
    out.extend(KINDS.into_iter().map(SketchWarning::Cleared));
    out.extend(tool_samples().into_iter().map(SketchWarning::Tool));
    out.push(SketchWarning::EditFailed(
        "the solve did not converge".into(),
    ));
    out
}

/// The variant of `w`, numbered. No wildcard: a new variant does not
/// compile until it is numbered here, and then the coverage test fails
/// until [`bake_samples`] holds one.
fn bake_variant(w: &BakeWarning) -> usize {
    use BakeWarning as W;
    match w {
        W::SeedNotAnEdge { .. } => 0,
        W::ProfileBranches { .. } => 1,
        W::TraceFailed { .. } => 2,
        W::ProfileOpen { .. } => 3,
        W::CourtyardExtra { .. } => 4,
        W::CourtyardCircle { .. } => 5,
        W::CutoutRadiusFailed { .. } => 6,
        W::PourClearanceFailed { .. } => 7,
        W::PourMinThicknessFailed { .. } => 8,
        W::PourCornersUnshapeable { .. } => 9,
        W::VScoreNotALine { .. } => 10,
        W::VScoreStartMissing { .. } => 11,
        W::VScoreEndMissing { .. } => 12,
        W::VScoreDepthFailed { .. } => 13,
        W::VScoreMinWebFailed { .. } => 14,
        W::SilkNotASilkLayer { .. } => 15,
        W::SilkOnAPoint { .. } => 16,
        W::SilkEndpointMissing { .. } => 17,
        W::BodyTopPlanes { .. } => 18,
        W::BodyOffsetNotFinite { .. } => 19,
        W::BodyOffsetOutOfRange { .. } => 20,
        W::BodyOffsetFailed { .. } => 21,
        W::BodyProfileOpen => 22,
        W::BodyProfileBranches => 23,
        W::BodyTraceFailed { .. } => 24,
        W::FiducialPasteIgnored { .. } => 25,
        W::FiducialDrillIgnored { .. } => 26,
        W::FiducialShapeForced { .. } => 27,
        W::PasteGridIgnored { .. } => 28,
        W::PasteCustomIgnored { .. } => 29,
        W::TrapezoidNoCopper { .. } => 30,
        W::CustomProfileEmpty { .. } => 31,
        W::CustomProfileTraceFailed { .. } => 32,
        W::CustomProfileRefused { .. } => 56,
        W::CustomProfileOpen { .. } => 57,
        W::ArrayOverCap { .. } => 33,
        W::ArrayCountOverflows { .. } => 34,
        W::ArrayCountNotANumber { .. } => 35,
        W::LinearCountRefused { .. } => 36,
        W::GridSizeRefused { .. } => 37,
        W::PolarCountRefused { .. } => 38,
        W::PolarSweepNotAnAngle { .. } => 39,
        W::PolarCenterUnplaced { .. } => 40,
        W::PolarSourceUnplaced { .. } => 41,
        W::PatternSourceUnplaced { .. } => 42,
        W::ArraySourceMissing { .. } => 43,
        W::SourceNotPadOrSilk { .. } => 44,
        W::PatternLoops { .. } => 45,
        W::PatternMissing { .. } => 46,
        W::PatternChainBroken { .. } => 47,
        W::MirrorLineMissing { .. } => 48,
        W::DepopulationFailed { .. } => 49,
        W::LinearNumberingFailed { .. } => 50,
        W::GridNumberingFailed { .. } => 51,
        W::BgaOnLinear { .. } => 52,
        W::BgaStartRowInvalid { .. } => 53,
        W::LinearNamesRanOut { .. } => 54,
        W::GridNamesRanOut { .. } => 55,
        W::CutoutDepthFailed { .. } => 58,
        W::BodyProfileExtra { .. } => 59,
        W::BodyChainIgnored { .. } => 60,
    }
}
const BAKE_VARIANTS: usize = 61;

/// [`bake_variant`] for the tool refusals.
fn tool_variant(r: &ToolRefusal) -> usize {
    use ToolRefusal as R;
    match r {
        R::ConstraintBadDimension { .. } => 0,
        R::ConstraintSelectionMismatch { .. } => 1,
        R::MakePadNoLines => 2,
        R::MakePadNoSolve => 3,
        R::MakePadTooFewVertices => 4,
        R::MakePadWalkFailed(_) => 5,
        R::Dimension { .. } => 6,
        R::SlotNoWidth => 7,
        R::SlotSameCentres => 8,
        R::PolygonBadSides { .. } => 9,
        R::PolygonNoSize => 10,
        R::FilletMissed => 11,
        R::FilletSecondMissed => 12,
        R::FilletNoSharedEndpoint => 13,
        R::FilletColinear => 14,
        R::FilletRadiusTooLarge => 15,
        R::TrimMissed => 16,
        R::ChamferMissed => 17,
        R::ChamferSecondMissed => 18,
        R::ChamferLineGone => 19,
        R::ChamferNoSharedEndpoint => 20,
        R::ChamferEndpointMissing => 21,
        R::ChamferColinear => 22,
        R::ChamferTooLong => 23,
        R::ExtendMissed => 24,
        R::ExtendLineGone => 25,
        R::ExtendEndpointMissing => 26,
        R::ExtendEndNotFree => 27,
        R::ExtendNothingAhead => 28,
        R::MirrorDegenerateLine => 29,
        R::MirrorCycle(_) => 30,
        R::PatternCycle(_) => 31,
        R::EdgeArcCollinear => 32,
        R::TangentArcPlaceholder => 33,
        R::BreakMissed => 34,
        R::BreakMidpointDropped => 35,
        R::BreakFailed(_) => 36,
        R::OffsetNoSelection => 37,
        R::OffsetSelectionGone => 38,
        R::OffsetPointSelected => 39,
        R::OffsetDegenerateLine => 40,
    }
}
const TOOL_VARIANTS: usize = 41;

fn pseudo() -> I18n {
    I18n::new(&LanguagePref::Locale("en-XA".to_owned()))
}

#[test]
fn the_samples_hold_every_variant() {
    let mut bake: Vec<usize> = bake_samples().iter().map(bake_variant).collect();
    bake.sort_unstable();
    bake.dedup();
    assert_eq!(bake, (0..BAKE_VARIANTS).collect::<Vec<_>>());
    let mut tool: Vec<usize> = tool_samples().iter().map(tool_variant).collect();
    tool.sort_unstable();
    tool.dedup();
    assert_eq!(tool, (0..TOOL_VARIANTS).collect::<Vec<_>>());
}

/// Every warning renders from the catalog: a message that exists, every
/// argument filled, every nested name found.
#[test]
fn every_warning_renders_from_the_catalog() {
    let en = I18n::en_us();
    for warning in every_warning() {
        let message = warning.message();
        let id = message.id().expect("a catalog message");
        assert!(en.has_message(id), "{warning:?}: no {}", id.as_str());
        let text = message.render(&en);
        assert!(!text.trim().is_empty(), "{warning:?} renders empty");
        assert!(
            !text.contains('{') && !text.contains("sketch-warning-"),
            "{warning:?} left an argument or a nested name unrendered: {text}"
        );
        assert_eq!(warning.render_en_us(), text);
    }
}

/// #2571: switching the UI language changes a warning's words; the
/// Messages line stays in en-US.
#[test]
fn a_warning_follows_the_language() {
    let (en, xa) = (I18n::en_us(), pseudo());
    for warning in every_warning() {
        let english = warning.localized(&en).into_string();
        let switched = warning.localized(&xa).into_string();
        assert_ne!(english, switched, "{warning:?} did not change language");
        assert!(
            warning.log_line().ends_with(&warning.render_en_us()),
            "{warning:?}: the Messages line is en-US"
        );
    }
}

/// The en-US text is the English the solver, the bake and the tools built
/// before the catalog (#2571).
#[test]
fn the_english_text_is_unchanged() {
    let e = entity(0xab);
    let cases: Vec<(SketchWarning, String)> = vec![
        (
            SolveWarning::RedundancySkipped.into(),
            "redundancy check skipped (budget)".into(),
        ),
        (
            BakeWarning::ProfileOpen {
                attr: ProfileAttr::Courtyard,
                gap_mm: Some(0.02),
                at: Some(Point { x: 0.0, y: 0.01 }),
            }
            .into(),
            "Courtyard profile is not closed: 0.020 mm gap at (0.00, 0.01)".into(),
        ),
        (
            BakeWarning::ProfileOpen {
                attr: ProfileAttr::MaskOpening,
                gap_mm: None,
                at: None,
            }
            .into(),
            "Mask opening profile is not closed".into(),
        ),
        (
            BakeWarning::SeedNotAnEdge {
                entity: e,
                attr: ProfileAttr::Keepout,
            }
            .into(),
            format!(
                "entity {e}: KeepoutAttr requires a Line or Arc seed (Circle seeds are not supported); skipping"
            ),
        ),
        (
            BakeWarning::TraceFailed {
                entity: e,
                attr: ProfileAttr::Cutout,
                error: TraceError::OpenChain,
            }
            .into(),
            format!("entity {e}: BoardCutoutAttr trace failed (OpenChain); skipping"),
        ),
        (
            BakeWarning::SourceNotPadOrSilk {
                pattern: PatternLabel::Array(ArrayLabel::Linear),
                name: SourceName::At {
                    kind: SourceKind::Line,
                    at: Point { x: 5.0, y: -1.0 },
                },
            }
            .into(),
            "linear array of the line at (5.000, -1.000) mm: the source is neither a pad nor silk — array skipped"
                .into(),
        ),
        (
            BakeWarning::SourceNotPadOrSilk {
                pattern: PatternLabel::Pattern,
                name: SourceName::Unplaced(SourceKind::Circle),
            }
            .into(),
            "pattern of a circle: the source is neither a pad nor silk — pattern skipped".into(),
        ),
        (
            BakeWarning::ArrayOverCap {
                label: ArrayLabel::Linked,
                source: e,
                instances: 20000,
                limit: 10000,
            }
            .into(),
            format!(
                "linked array source {e}: 20000 instances exceeds the limit of 10000 — array skipped"
            ),
        ),
        (
            BakeWarning::LinearNumberingFailed {
                source: e,
                fault: fault(),
            }
            .into(),
            format!(
                "linear array source {e}: start expression \"1 +\" did not parse: {}; members are numbered 0, 1, 2, … instead of the authored scheme",
                expr_error()
            ),
        ),
        (
            BakeWarning::DepopulationFailed {
                label: ArrayLabel::Grid,
                source: e,
                slot: MaskSlot::Cell(1, 2),
                error: expr_error(),
            }
            .into(),
            format!(
                "grid array source {e}: depopulation eval failed at (1, 2): {:?} — keeping cell",
                expr_error()
            ),
        ),
        (
            BakeWarning::BgaStartRowInvalid {
                source: e,
                start_row: 'I',
            }
            .into(),
            format!(
                "grid array source {e}: BGA start_row 'I' is not in the row alphabet; rows start at 'A' instead"
            ),
        ),
        (
            BakeWarning::TrapezoidNoCopper {
                pad: "1".into(),
                fault: PadShapeFault::DeltaTooWide,
            }
            .into(),
            format!("pad 1: {}", PadShapeFault::DeltaTooWide),
        ),
        (
            BakeWarning::SilkNotASilkLayer {
                entity: e,
                layer: PcbLayer::Copper(CopperLayer::Top),
            }
            .into(),
            format!(
                "entity {e}: SilkAttr.layer = {} is not a silk layer; skipping bake (use TopSilkscreen or BottomSilkscreen)",
                signex_types::format::pcb_layer_token(PcbLayer::Copper(CopperLayer::Top))
            ),
        ),
        (
            BakeWarning::BodyOffsetFailed {
                expr: "(((".into(),
                detail: "parse: x".into(),
                kept: 7.5,
            }
            .into(),
            "BodyTop plane offset_z_expr `(((` failed to evaluate (parse: x); keeping prior offset_z_mm = 7.5".into(),
        ),
        (
            SketchWarning::Cleared(BakedKind::VScores),
            "cleared the footprint's V-scores: the sketch bakes none".into(),
        ),
        (
            ToolRefusal::Dimension {
                tool: DimensionTool::LinearPattern,
                value: "2,5".into(),
            }
            .into(),
            "Linear Pattern: \"2,5\" is not a valid pattern spacing in mm — nothing was created. Enter a positive number using \".\" as the decimal separator.".into(),
        ),
        (
            ToolRefusal::ConstraintBadDimension {
                constraint: SketchConstraintTag::Angle,
                value: "45deg".into(),
            }
            .into(),
            "Angle: \"45deg\" is not a valid dimension — no constraint was added. Enter a finite number using \".\" as the decimal separator (degrees for Angle).".into(),
        ),
        (
            ToolRefusal::PolygonBadSides {
                value: "two".into(),
                min: 3,
                max: 64,
            }
            .into(),
            "Polygon: \"two\" is not a side count from 3 to 64; nothing was created.".into(),
        ),
        (
            ToolRefusal::MirrorCycle(PatternCycle {
                pattern: pattern(4),
                through: pattern(5),
            })
            .into(),
            format!(
                "Mirror: {} — no mirror was added",
                PatternCycle {
                    pattern: pattern(4),
                    through: pattern(5),
                }
            ),
        ),
        (
            ToolRefusal::BreakFailed(SplitError::TooCloseToEndpoint).into(),
            format!("Break Track: {}", SplitError::TooCloseToEndpoint),
        ),
        (
            ToolRefusal::MakePadWalkFailed(TraceError::Branching).into(),
            "Make Pad from Profile: loop walk failed (Branching) — the loop must be closed and non-branching".into(),
        ),
    ];
    for (warning, english) in cases {
        assert_eq!(warning.render_en_us(), english, "{warning:?}");
    }
}

/// Every kind an empty bake clears is named as the kind's label names it.
#[test]
fn a_cleared_kind_keeps_its_english_name() {
    for kind in KINDS {
        assert_eq!(
            SketchWarning::Cleared(kind).render_en_us(),
            format!(
                "cleared the footprint's {}: the sketch bakes none",
                kind.label()
            )
        );
    }
}

#[test]
fn the_messages_line_names_the_bake() {
    let warning: SketchWarning = BakeWarning::BodyProfileOpen.into();
    assert_eq!(
        warning.log_line(),
        "Sketch bake: Body3D extrude: profile on BodyTop plane is not closed (open chain); keeping prior outline"
    );
}

/// "N more closed profiles" agrees with N.
#[test]
fn the_extra_body_profile_count_takes_its_plural() {
    let render =
        |count| SketchWarning::from(BakeWarning::BodyProfileExtra { count }).render_en_us();
    assert_eq!(
        render(1),
        "Body3D extrude: 1 more closed profile on the BodyTop plane is ignored; only the first sets the outline"
    );
    assert_eq!(
        render(2),
        "Body3D extrude: 2 more closed profiles on the BodyTop plane are ignored; only the first sets the outline"
    );
}

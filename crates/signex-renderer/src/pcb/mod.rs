//! PCB 2D scene translator for the first Milestone B vertical slice.
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: IPC-2612-1, IEEE 315, IEC 60617, wgpu/WGSL public docs.

use crate::schematic::ViewRenderer;
use crate::theme::ResolvedTheme;
use signex_gfx::primitive::circle::Circle;
use signex_gfx::primitive::line::LineSegment;
use signex_gfx::primitive::polygon::GpuPolygon;
use signex_gfx::scene::{DirtyFlags, Scene};
use signex_gfx::style::ColorSlot;
use signex_types::pcb::{
    Footprint, PCB_DEFAULT_PAD_SIZE_MM, PCB_DEFAULT_TRACE_WIDTH_MM, PCB_DEFAULT_VIA_DIAMETER_MM,
    PCB_DEFAULT_VIA_DRILL_MM, PCB_TRACK_MIN_MM, PCB_VIA_MIN_DIAMETER_MM, PCB_VIA_MIN_DRILL_MM, Pad,
    PadType, PcbBoard, Segment, Via, Zone,
};
use signex_types::pcb_layer::CopperLayer;
use signex_types::schematic::Point;
use signex_types::violation::{DrcViolationType, Severity};
use std::collections::HashMap;

/// Points per quarter turn of a round pad part.
const PAD_ARC_STEPS: usize = 5;
const MARKER_POLYGON_SEGMENTS: usize = 14;
/// Points around a pad's drill opening.
const DRILL_SEGMENTS: usize = 4 * PAD_ARC_STEPS;
const RATSNEST_STYLE_DASHED: u32 = 1;

#[derive(Clone, Debug)]
pub struct TraceInput {
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub width_mm: f32,
    pub net: u32,
    /// Copper off the active layer, drawn faint.
    pub dimmed: bool,
    /// Whose colour it is drawn in.
    pub ink: CopperInk,
    /// The View Options row it belongs to, Tracks or Arcs: its
    /// transparency (#2363).
    pub object: BoardObject,
    /// Cut square at `p0` and `p1` instead of round past them: a piece of a
    /// Square or Flat track or arc (#2575), its square reach already in the
    /// points.
    pub flat_ends: bool,
}

#[derive(Clone, Debug)]
pub struct ViaInput {
    pub center: [f32; 2],
    pub diameter_mm: f32,
    pub drill_mm: f32,
    pub net: u32,
    /// Copper off the active layer, drawn faint.
    pub dimmed: bool,
    pub ink: CopperInk,
    /// The active copper layer when the via has copper there: its ring is
    /// painted in that layer's colour. View-time only; `ink` stays the
    /// via's own (the draw order and the 3D view read it).
    pub shown_on: Option<CopperLayer>,
}

#[derive(Clone, Debug)]
pub struct PadInput {
    pub center: [f32; 2],
    pub size_mm: [f32; 2],
    /// The copper outline in board mm, counter-clockwise, from `pcb-geom`.
    pub outline: Vec<[f32; 2]>,
    pub pad_type: PadType,
    /// The drilled hole's diameter, drawn as an opening at `center`; 0 for
    /// a pad with no hole.
    pub drill_mm: f32,
    /// An exact slot's outline in board mm (#3128), drawn instead of the
    /// round opening; empty for a round drill.
    pub drill_outline: Vec<[f32; 2]>,
    /// The pad's net, 0 for none: a net in focus dims the others (#2514).
    pub net: u32,
    /// Copper off the active layer, drawn faint.
    pub dimmed: bool,
    pub ink: CopperInk,
    /// The active copper layer for a plated through-hole pad: its copper is
    /// painted in that layer's colour. View-time only, as on [`ViaInput`].
    pub shown_on: Option<CopperLayer>,
}

#[derive(Clone, Debug)]
pub struct ZonePolygonInput {
    pub vertices: Vec<[f32; 2]>,
    /// Cut-outs inside `vertices`; each has at least 3 vertices.
    pub holes: Vec<Vec<[f32; 2]>>,
    pub rule_area: bool,
    pub net: u32,
    pub priority: u32,
    pub layer_rank: u16,
    pub layer_name: String,
    pub source_order: usize,
    /// Copper off the active layer, drawn faint.
    pub dimmed: bool,
    pub ink: CopperInk,
    /// A pour's computed copper, drawn instead of filling the outline
    /// (which is then only stroked); `None` for a zone whose copper is its
    /// outline. Set by [`PcbSnapshot::with_zone_fills`].
    pub fill: Option<Vec<ZoneFillPiece>>,
    /// A shelved pour (#2523): drawn as its dashed outline alone.
    pub shelved: bool,
    /// The View Options row it belongs to: its transparency (#2363).
    pub object: BoardObject,
}

/// Whose colour copper is drawn in: the colour the Layers panel lists that
/// row with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CopperInk {
    /// Copper on one copper layer (its topmost, for a blind item).
    Layer(CopperLayer),
    /// A via or a through-hole pad: the Multi-Layer row.
    MultiLayer,
    /// On no copper layer this build knows; it keeps its kind's slot.
    #[default]
    Unknown,
}

impl CopperInk {
    /// The slot this ink draws in, `fallback` for [`CopperInk::Unknown`].
    pub fn slot(self, fallback: ColorSlot) -> ColorSlot {
        match self {
            Self::Layer(layer) => copper_slot(layer),
            Self::MultiLayer => ColorSlot::MultiLayer,
            Self::Unknown => fallback,
        }
    }

    /// The ink to paint with: the copper of `shown_on`, else this one.
    pub fn painted(self, shown_on: Option<CopperLayer>) -> Self {
        shown_on.map_or(self, Self::Layer)
    }
}

/// The slot copper on `layer` is drawn in: the colour the Layers panel
/// lists the layer with.
pub fn copper_slot(layer: CopperLayer) -> ColorSlot {
    match layer {
        CopperLayer::Top => ColorSlot::TopCopper,
        CopperLayer::Bottom => ColorSlot::BottomCopper,
        CopperLayer::Inner(n) => {
            ColorSlot::LAYER_CYCLE[usize::from(n.index()) % ColorSlot::LAYER_CYCLE.len()]
        }
    }
}

#[derive(Clone, Debug)]
pub struct RatsnestInput {
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub net: u32,
}

#[derive(Clone, Debug)]
pub struct DrcMarkerInput {
    pub center: [f32; 2],
    pub radius_mm: f32,
    pub severity: Severity,
    pub violation_type: Option<DrcViolationType>,
}

#[derive(Clone, Debug, Default)]
pub struct PcbSnapshot {
    pub traces: Vec<TraceInput>,
    pub vias: Vec<ViaInput>,
    pub pads: Vec<PadInput>,
    pub zones: Vec<ZonePolygonInput>,
    pub rule_areas: Vec<ZonePolygonInput>,
    pub ratsnest_lines: Vec<RatsnestInput>,
    pub drc_markers: Vec<DrcMarkerInput>,
    /// The outline, cutouts, mounting holes and keepouts (#2234).
    pub board_features: BoardFeaturesInput,
    /// Footprint and board texts (#2368, #2387). Not in the `Scene`:
    /// the app draws them on a canvas layer of their own on both mounts.
    pub texts: Vec<FootprintTextInput>,
    /// Footprint silkscreen, fab, assembly and courtyard drawings and the
    /// board's own drawings (#2387), drawn in the overlay buckets.
    pub graphics: Vec<GraphicInput>,
    /// The crosses over the footprints not fitted in the shown variant
    /// (#3152), drawn in the overlay buckets.
    pub not_fitted: Vec<NotFittedInput>,
    /// The view's own layer colours and transparencies (#2363); the board
    /// text layer reads its colours too.
    pub paint: BoardPaint,
}

impl PcbSnapshot {
    pub fn from_board(board: &PcbBoard) -> Self {
        Self::from_board_filtered(
            board,
            None,
            &std::collections::HashSet::new(),
            Default::default(),
        )
    }

    pub fn with_ratsnest_lines(mut self, ratsnest_lines: Vec<RatsnestInput>) -> Self {
        self.ratsnest_lines = ratsnest_lines;
        self
    }

    pub fn with_drc_markers(mut self, drc_markers: Vec<DrcMarkerInput>) -> Self {
        self.drc_markers = drc_markers;
        self
    }
}

mod board_features;
mod board_paint;
mod emit;
mod footprint_text;
mod graphics;
mod layer_colour;
mod layer_pairs;
mod layer_rows;
mod layer_sets;
mod layer_view;
mod not_fitted;
mod only_unrouted;
mod ratsnest;
mod still;
mod used_layers;
mod zone_fill;
pub use board_features::{BoardFeaturesInput, HoleInput, PocketInput};
pub use board_paint::{BoardObject, BoardPaint, NetFocus};
use emit::*;
pub use footprint_text::{FootprintTextInput, TextFace};
pub(crate) use graphics::arc_points;
pub use graphics::{GraphicInput, GraphicShapeInput};
pub use layer_pairs::{LayerPair, SINGLE_TECHNICAL_LAYERS, panel_order_layers};
pub use layer_rows::{
    LayerGroup, LayerRow, board_copper_layers, board_layers, group_layers, layer_rows,
    plane_layers, signal_layers,
};
pub use layer_sets::{
    BuiltinLayerSet, LayerKind, LayerSetId, ShownLayerSet, builtin_set_layers, kind_layers,
    listed_layers,
};
pub use layer_view::{
    BOARD_OUTLINE, DIMMED_ALPHA, Emphasis, PcbLayerView, board_paint, pad_layer_names, zone_object,
};
pub use not_fitted::{NotFittedInput, NotFittedMark};
pub use ratsnest::ratsnest_inputs;
pub use still::still_scene;
pub use used_layers::used_layers;
pub use zone_fill::ZoneFillPiece;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcbSliceFamily {
    Traces,
    Vias,
    Pads,
    Zones,
    RuleAreas,
    Ratsnest,
    Drc,
    /// Footprint and board drawings (#2387).
    Graphics,
    Theme,
    Camera,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PcbAppEvent {
    TraceEdited,
    ViaEdited,
    PadEdited,
    FootprintMoved,
    ZoneRefilled,
    RuleAreaUpdated,
    RatsnestRebuilt,
    DrcResultsUpdated,
    ThemeChanged,
    CameraMoved,
}

const FAMILIES_TRACE_EDITED: &[PcbSliceFamily] =
    &[PcbSliceFamily::Traces, PcbSliceFamily::Ratsnest];
const FAMILIES_VIA_EDITED: &[PcbSliceFamily] = &[PcbSliceFamily::Vias, PcbSliceFamily::Traces];
// Traces stay in the set on purpose: a pad edit (size, shape, net) changes
// where attached trace ends terminate and how they are net-coloured, and
// the table feeds real `DirtyFlags` (Traces -> LINES), not just an
// is-empty check. Pads alone would leave stale trace lines on screen.
const FAMILIES_PAD_EDITED: &[PcbSliceFamily] = &[PcbSliceFamily::Pads, PcbSliceFamily::Traces];
const FAMILIES_FOOTPRINT_MOVED: &[PcbSliceFamily] = &[
    PcbSliceFamily::Pads,
    PcbSliceFamily::Traces,
    PcbSliceFamily::Graphics,
];
const FAMILIES_ZONE_REFILLED: &[PcbSliceFamily] = &[PcbSliceFamily::Zones];
const FAMILIES_RULE_AREA_UPDATED: &[PcbSliceFamily] =
    &[PcbSliceFamily::RuleAreas, PcbSliceFamily::Drc];
const FAMILIES_RATSNEST_REBUILT: &[PcbSliceFamily] = &[PcbSliceFamily::Ratsnest];
const FAMILIES_DRC_RESULTS_UPDATED: &[PcbSliceFamily] = &[PcbSliceFamily::Drc];
const FAMILIES_THEME_CHANGED: &[PcbSliceFamily] = &[PcbSliceFamily::Theme];
const FAMILIES_CAMERA_MOVED: &[PcbSliceFamily] = &[PcbSliceFamily::Camera];

pub fn families_for_event(event: PcbAppEvent) -> &'static [PcbSliceFamily] {
    match event {
        PcbAppEvent::TraceEdited => FAMILIES_TRACE_EDITED,
        PcbAppEvent::ViaEdited => FAMILIES_VIA_EDITED,
        PcbAppEvent::PadEdited => FAMILIES_PAD_EDITED,
        PcbAppEvent::FootprintMoved => FAMILIES_FOOTPRINT_MOVED,
        PcbAppEvent::ZoneRefilled => FAMILIES_ZONE_REFILLED,
        PcbAppEvent::RuleAreaUpdated => FAMILIES_RULE_AREA_UPDATED,
        PcbAppEvent::RatsnestRebuilt => FAMILIES_RATSNEST_REBUILT,
        PcbAppEvent::DrcResultsUpdated => FAMILIES_DRC_RESULTS_UPDATED,
        PcbAppEvent::ThemeChanged => FAMILIES_THEME_CHANGED,
        PcbAppEvent::CameraMoved => FAMILIES_CAMERA_MOVED,
    }
}

pub fn dirty_flags_for_families(families: &[PcbSliceFamily]) -> DirtyFlags {
    let mut dirty = DirtyFlags::empty();

    for family in families {
        dirty |= match family {
            PcbSliceFamily::Traces => DirtyFlags::LINES,
            PcbSliceFamily::Vias => DirtyFlags::CIRCLES,
            PcbSliceFamily::Pads | PcbSliceFamily::Zones | PcbSliceFamily::RuleAreas => {
                DirtyFlags::POLYGONS
            }
            PcbSliceFamily::Ratsnest | PcbSliceFamily::Drc | PcbSliceFamily::Graphics => {
                DirtyFlags::OVERLAY
            }
            PcbSliceFamily::Theme => DirtyFlags::THEME,
            PcbSliceFamily::Camera => DirtyFlags::empty(),
        };
    }

    dirty
}

pub fn dirty_flags_for_event(event: PcbAppEvent) -> DirtyFlags {
    dirty_flags_for_families(families_for_event(event))
}

pub fn dirty_flags_for_events(events: &[PcbAppEvent]) -> DirtyFlags {
    let mut dirty = DirtyFlags::empty();

    for event in events {
        dirty |= dirty_flags_for_event(*event);
    }

    dirty
}

pub struct PcbRenderer;

impl ViewRenderer for PcbRenderer {
    type Snapshot = PcbSnapshot;

    fn build_scene(
        snapshot: &Self::Snapshot,
        theme: &ResolvedTheme,
        dirty: DirtyFlags,
        scene: &mut Scene,
    ) {
        // The view's own colours and transparencies over the palette.
        let painted;
        let theme = if snapshot.paint.is_default() {
            theme
        } else {
            painted = theme.clone().with_paint(snapshot.paint.clone());
            &painted
        };
        if dirty.contains(DirtyFlags::LINES) {
            emit_traces(snapshot, theme, scene);
        }

        if dirty.contains(DirtyFlags::CIRCLES) {
            emit_vias(snapshot, theme, scene);
        }

        if dirty.contains(DirtyFlags::POLYGONS) {
            emit_static_polygons(snapshot, theme, scene);
        }

        if dirty.contains(DirtyFlags::OVERLAY) {
            emit_overlays(snapshot, theme, scene);
        }

        if snapshot.paint.is_board_dimmed() {
            only_unrouted::dim_board(theme, dirty, scene);
        }

        scene.dirty |= dirty;
    }
}

#[cfg(test)]
mod holes_tests;

#[cfg(test)]
mod copper_ink_tests;

#[cfg(test)]
mod net_focus_tests;

#[cfg(test)]
mod tests {
    use super::{
        CopperInk, DrcMarkerInput, PcbAppEvent, PcbRenderer, PcbSliceFamily, PcbSnapshot,
        RatsnestInput, TraceInput, ViaInput, ZonePolygonInput, dirty_flags_for_event,
        dirty_flags_for_events, dirty_flags_for_families, sort_zone_stack,
    };
    use crate::schematic::ViewRenderer;
    use crate::theme::ResolvedTheme;
    use signex_gfx::scene::{DirtyFlags, Scene};
    use signex_types::pcb::PcbBoard;
    use signex_types::violation::{DrcViolationType, Severity};

    fn sample_board() -> PcbBoard {
        serde_json::from_str(
            r#"
            {
              "uuid": "8d15b2f9-8f86-41d7-9ec4-0f54a4f3a651",
              "version": 1,
              "generator": "test",
              "thickness": 1.6,
              "outline": [],
                            "layers": [
                                { "id": 0, "name": "F.Cu", "layer_type": "signal" },
                                { "id": 31, "name": "B.Cu", "layer_type": "signal" }
                            ],
              "setup": null,
              "nets": [
                { "number": 1, "name": "VCC" },
                { "number": 2, "name": "GND" }
              ],
              "footprints": [
                {
                  "uuid": "8e98ba95-1d0f-4d9f-84e0-27ddf90e10b5",
                  "reference": "U1",
                  "value": "MCU",
                  "footprint_id": "QFN-16",
                  "position": { "x": 10.0, "y": 20.0 },
                  "rotation": 90.0,
                  "layer": "F.Cu",
                  "locked": false,
                  "pads": [
                    {
                      "uuid": "47ceef20-d496-4e62-b8d8-7c34195c6818",
                      "number": "1",
                      "pad_type": "smd",
                      "shape": "rect",
                      "position": { "x": 2.0, "y": 0.0 },
                      "size": { "x": 1.5, "y": 0.8 },
                      "drill": null,
                      "layers": ["F.Cu"],
                      "net": { "number": 1, "name": "VCC" },
                      "roundrect_ratio": 0.0
                    }
                  ],
                  "graphics": [],
                  "properties": []
                }
              ],
              "segments": [
                {
                  "uuid": "f5ea9948-4c2f-4501-b647-4047f6eefca9",
                  "start": { "x": 0.0, "y": 0.0 },
                  "end": { "x": 5.0, "y": 0.0 },
                  "width": 0.25,
                  "layer": "F.Cu",
                  "net": 1
                }
              ],
              "vias": [
                {
                  "uuid": "7f2eb13d-a3d6-47e6-84f7-3b27240a95f3",
                  "position": { "x": 2.5, "y": 1.0 },
                  "diameter": 0.8,
                  "drill": 0.4,
                  "layers": ["F.Cu", "B.Cu"],
                  "net": 2
                }
              ],
                            "zones": [
                                {
                                    "uuid": "d26f3069-2d89-4f44-ab9a-24a583fde0d7",
                                    "net": 1,
                                    "net_name": "VCC",
                                    "layer": "F.Cu",
                                    "outline": [
                                        { "x": 0.0, "y": 0.0 },
                                        { "x": 4.0, "y": 0.0 },
                                        { "x": 4.0, "y": 2.0 },
                                        { "x": 0.0, "y": 2.0 }
                                    ],
                                    "priority": 7,
                                    "fill_type": "solid"
                                },
                                {
                                    "uuid": "4cec6cfd-a5d8-450d-bf31-c8f2fd8f5b39",
                                    "net": 2,
                                    "net_name": "GND",
                                    "layer": "F.Cu",
                                    "outline": [
                                        { "x": 0.5, "y": 0.5 },
                                        { "x": 2.0, "y": 0.5 },
                                        { "x": 2.0, "y": 1.5 },
                                        { "x": 0.5, "y": 1.5 }
                                    ],
                                    "priority": 2,
                                    "fill_type": "solid"
                                },
                                {
                                    "uuid": "9d40ec94-a20d-4a89-9a6c-a3124ccf4c40",
                                    "net": 0,
                                    "net_name": "",
                                    "layer": "Cmts.User",
                                    "outline": [
                                        { "x": 6.0, "y": 1.0 },
                                        { "x": 9.0, "y": 1.0 },
                                        { "x": 9.0, "y": 3.0 },
                                        { "x": 6.0, "y": 3.0 }
                                    ],
                                    "priority": 2,
                                    "fill_type": "rule_area"
                                }
                            ],
              "graphics": [],
              "texts": []
            }
            "#,
        )
        .expect("valid sample pcb board")
    }

    #[test]
    fn pcb_snapshot_collects_trace_via_pad_and_zone_inputs() {
        let board = sample_board();
        let snapshot = PcbSnapshot::from_board(&board);

        assert_eq!(snapshot.traces.len(), 1);
        assert_eq!(snapshot.vias.len(), 1);
        assert_eq!(snapshot.pads.len(), 1);
        assert_eq!(snapshot.zones.len(), 2);
        assert_eq!(snapshot.rule_areas.len(), 1);

        assert_eq!(snapshot.traces[0].width_mm, 0.25);
        assert_eq!(snapshot.vias[0].diameter_mm, 0.8);
        assert_eq!(snapshot.pads[0].center[0], 10.0);
        assert_eq!(snapshot.pads[0].center[1], 22.0);
        assert_eq!(snapshot.zones[0].vertices.len(), 4);
        assert_eq!(snapshot.rule_areas[0].vertices.len(), 4);
        assert_eq!(snapshot.zones[0].priority, 2);
        assert_eq!(snapshot.zones[1].priority, 7);
        assert!(snapshot.rule_areas[0].rule_area);
    }

    #[test]
    fn drc_markers_resolve_through_drc_slots() {
        use signex_gfx::style::ColorSlot;
        assert_eq!(super::emit::drc_slot(Severity::Error), ColorSlot::DrcError);
        assert_eq!(
            super::emit::drc_slot(Severity::Warning),
            ColorSlot::DrcWarning
        );
    }

    #[test]
    fn generic_drc_markers_share_the_erc_marker_shapes() {
        let at = |severity| DrcMarkerInput {
            center: [3.0, 4.0],
            radius_mm: 0.5,
            severity,
            violation_type: None,
        };
        assert_eq!(
            super::emit::drc_marker_vertices(&at(Severity::Error)),
            crate::marker_shape::error_triangle([3.0, 4.0], 0.5)
        );
        assert_eq!(
            super::emit::drc_marker_vertices(&at(Severity::Warning)),
            crate::marker_shape::warning_diamond([3.0, 4.0], 0.5)
        );
    }

    #[test]
    fn pcb_renderer_updates_each_family_with_matching_dirty_flag() {
        let board = sample_board();
        let snapshot = PcbSnapshot::from_board(&board);
        let theme = ResolvedTheme::builtin_default();
        let mut scene = Scene::default();

        PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::LINES, &mut scene);
        assert_eq!(scene.lines.len(), 1);
        assert_eq!(scene.circles.len(), 0);
        assert_eq!(scene.polygons.len(), 0);

        PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::CIRCLES, &mut scene);
        assert_eq!(scene.lines.len(), 1);
        assert_eq!(scene.circles.len(), 2, "the via ring and its drill");
        assert_eq!(scene.polygons.len(), 0);

        PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::POLYGONS, &mut scene);
        assert_eq!(scene.lines.len(), 1);
        assert_eq!(scene.circles.len(), 2);
        assert_eq!(scene.polygons.len() + scene.top_polygons.len(), 4);
    }

    /// #679: a trace's net number must not leak into the line's dash bit.
    #[test]
    fn traces_draw_solid_on_every_net() {
        let snapshot = PcbSnapshot {
            traces: (0..4)
                .map(|net| TraceInput {
                    p0: [0.0, net as f32],
                    p1: [5.0, net as f32],
                    width_mm: 0.25,
                    net,
                    dimmed: false,
                    ink: CopperInk::Unknown,
                    object: super::BoardObject::Tracks,
                    flat_ends: false,
                })
                .collect(),
            ..PcbSnapshot::default()
        };
        let theme = ResolvedTheme::builtin_default();
        let mut scene = Scene::default();

        PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::LINES, &mut scene);

        assert_eq!(scene.lines.len(), 4);
        assert!(scene.lines.iter().all(|line| !line.is_dashed()));
    }

    /// #681: both renderers centre a ring's stroke on its radius, so the via's
    /// copper must span exactly drill/2 ..= diameter/2.
    #[test]
    fn via_ring_spans_hole_edge_to_outer_edge() {
        let theme = ResolvedTheme::builtin_default();
        for (drill_mm, hole_edge) in [(0.3, 0.15), (0.0, 0.0)] {
            let snapshot = PcbSnapshot {
                vias: vec![ViaInput {
                    center: [0.0, 0.0],
                    diameter_mm: 0.6,
                    drill_mm,
                    net: 1,
                    dimmed: false,
                    ink: CopperInk::Unknown,
                    shown_on: None,
                }],
                ..PcbSnapshot::default()
            };
            let mut scene = Scene::default();

            PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::CIRCLES, &mut scene);

            let ring = scene.circles[0];
            assert!(!ring.is_filled(), "drill {drill_mm}");
            let half_stroke = ring.stroke_width * 0.5;
            assert!(
                (ring.radius + half_stroke - 0.3).abs() < 1e-6,
                "outer edge, drill {drill_mm}"
            );
            assert!(
                (ring.radius - half_stroke - hole_edge).abs() < 1e-6,
                "hole edge, drill {drill_mm}"
            );
        }
    }

    /// A drill at or above the via diameter leaves no copper: the via draws
    /// as one opening disc of its diameter, no copper under it.
    #[test]
    fn via_without_annulus_draws_only_its_opening() {
        let theme = ResolvedTheme::builtin_default();
        for drill_mm in [0.6, 0.8] {
            let snapshot = PcbSnapshot {
                vias: vec![ViaInput {
                    center: [0.0, 0.0],
                    diameter_mm: 0.6,
                    drill_mm,
                    net: 1,
                    dimmed: false,
                    ink: CopperInk::Unknown,
                    shown_on: None,
                }],
                ..PcbSnapshot::default()
            };
            let mut scene = Scene::default();

            PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::CIRCLES, &mut scene);

            assert_eq!(scene.circles.len(), 1, "drill {drill_mm}");
            let disc = scene.circles[0];
            assert!(disc.is_filled(), "drill {drill_mm}");
            assert!((disc.radius - 0.3).abs() < 1e-6, "drill {drill_mm}");
            assert_eq!(
                disc.color,
                theme.color(signex_gfx::style::ColorSlot::BoardOpening),
                "drill {drill_mm}"
            );
        }
    }

    /// Pads composite above traces, zones and rule areas below them, so they
    /// must land in different buckets.
    #[test]
    fn pads_land_in_the_top_polygon_bucket_and_zones_do_not() {
        let board = sample_board();
        let snapshot = PcbSnapshot::from_board(&board);
        let theme = ResolvedTheme::builtin_default();
        let mut scene = Scene::default();

        PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::POLYGONS, &mut scene);

        assert!(!snapshot.pads.is_empty() && !snapshot.zones.is_empty());
        assert_eq!(scene.top_polygons.len(), snapshot.pads.len());
        assert_eq!(
            scene.polygons.len(),
            snapshot.zones.len() + snapshot.rule_areas.len(),
            "zones and rule areas stay under the traces"
        );

        // A second pass replaces both buckets rather than appending.
        PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::POLYGONS, &mut scene);
        assert_eq!(scene.top_polygons.len(), snapshot.pads.len());
    }

    #[test]
    fn pcb_overlay_slice_emits_ratsnest_and_drc_primitives() {
        let board = sample_board();
        let snapshot = PcbSnapshot::from_board(&board)
            .with_ratsnest_lines(vec![RatsnestInput {
                p0: [0.0, 0.0],
                p1: [3.0, 2.0],
                net: 1,
            }])
            .with_drc_markers(vec![DrcMarkerInput {
                center: [2.0, 2.0],
                radius_mm: 0.35,
                severity: Severity::Error,
                violation_type: None,
            }]);

        let theme = ResolvedTheme::builtin_default();
        let mut scene = Scene::default();

        PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::OVERLAY, &mut scene);

        assert_eq!(scene.overlay_lines.len(), 2);
        assert_eq!(scene.overlay_circles.len(), 1);
        assert_eq!(scene.overlay_polygons.len(), 1);
        assert_eq!(scene.overlay_lines[0].style & 1, 1);
    }

    #[test]
    fn pcb_drc_violation_type_expands_overlay_line_patterns() {
        let board = sample_board();
        let snapshot = PcbSnapshot::from_board(&board).with_drc_markers(vec![
            DrcMarkerInput {
                center: [2.0, 2.0],
                radius_mm: 0.35,
                severity: Severity::Error,
                violation_type: Some(DrcViolationType::ShortCircuit),
            },
            DrcMarkerInput {
                center: [3.5, 2.0],
                radius_mm: 0.3,
                severity: Severity::Warning,
                violation_type: Some(DrcViolationType::MinTrackWidth),
            },
        ]);

        let theme = ResolvedTheme::builtin_default();
        let mut scene = Scene::default();
        PcbRenderer::build_scene(&snapshot, &theme, DirtyFlags::OVERLAY, &mut scene);

        assert_eq!(scene.overlay_polygons.len(), 2);
        assert_eq!(scene.overlay_circles.len(), 2);
        assert_eq!(scene.overlay_lines.len(), 3);
    }

    #[test]
    fn pcb_zone_sort_prefers_priority_then_connected_net_for_layer_top() {
        let mut zones = vec![
            ZonePolygonInput {
                holes: Vec::new(),
                vertices: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
                rule_area: false,
                net: 3,
                priority: 2,
                layer_rank: 0,
                layer_name: "f.cu".to_string(),
                source_order: 2,
                dimmed: false,
                ink: CopperInk::Unknown,
                fill: None,
                shelved: false,
                object: super::BoardObject::Polygons,
            },
            ZonePolygonInput {
                holes: Vec::new(),
                vertices: vec![[2.0, 0.0], [3.0, 0.0], [3.0, 1.0]],
                rule_area: false,
                net: 0,
                priority: 2,
                layer_rank: 0,
                layer_name: "f.cu".to_string(),
                source_order: 1,
                dimmed: false,
                ink: CopperInk::Unknown,
                fill: None,
                shelved: false,
                object: super::BoardObject::Polygons,
            },
            ZonePolygonInput {
                holes: Vec::new(),
                vertices: vec![[4.0, 0.0], [5.0, 0.0], [5.0, 1.0]],
                rule_area: false,
                net: 5,
                priority: 1,
                layer_rank: 0,
                layer_name: "f.cu".to_string(),
                source_order: 0,
                dimmed: false,
                ink: CopperInk::Unknown,
                fill: None,
                shelved: false,
                object: super::BoardObject::Polygons,
            },
        ];

        sort_zone_stack(&mut zones);

        let ordered: Vec<(u32, u32)> = zones.iter().map(|zone| (zone.priority, zone.net)).collect();
        assert_eq!(ordered, vec![(1, 5), (2, 0), (2, 3)]);
    }

    #[test]
    fn pcb_slice_dirty_mapping_resolves_expected_flags() {
        let dirty = dirty_flags_for_families(&[
            PcbSliceFamily::Traces,
            PcbSliceFamily::Zones,
            PcbSliceFamily::Ratsnest,
            PcbSliceFamily::Theme,
        ]);

        assert!(dirty.contains(DirtyFlags::LINES));
        assert!(dirty.contains(DirtyFlags::POLYGONS));
        assert!(dirty.contains(DirtyFlags::OVERLAY));
        assert!(dirty.contains(DirtyFlags::THEME));
        assert!(!dirty.contains(DirtyFlags::CIRCLES));
    }

    #[test]
    fn pcb_event_mapping_routes_to_expected_dirty_flags() {
        let trace_dirty = dirty_flags_for_event(PcbAppEvent::TraceEdited);
        assert!(trace_dirty.contains(DirtyFlags::LINES));
        assert!(trace_dirty.contains(DirtyFlags::OVERLAY));

        let zone_dirty = dirty_flags_for_event(PcbAppEvent::ZoneRefilled);
        assert!(zone_dirty.contains(DirtyFlags::POLYGONS));
        assert!(!zone_dirty.contains(DirtyFlags::LINES));

        let camera_dirty = dirty_flags_for_event(PcbAppEvent::CameraMoved);
        assert_eq!(camera_dirty, DirtyFlags::empty());

        let combined = dirty_flags_for_events(&[
            PcbAppEvent::ViaEdited,
            PcbAppEvent::DrcResultsUpdated,
            PcbAppEvent::ThemeChanged,
        ]);

        assert!(combined.contains(DirtyFlags::LINES));
        assert!(combined.contains(DirtyFlags::CIRCLES));
        assert!(combined.contains(DirtyFlags::OVERLAY));
        assert!(combined.contains(DirtyFlags::THEME));
    }
}

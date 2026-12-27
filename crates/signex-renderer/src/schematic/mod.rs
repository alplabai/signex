//! Schematic renderer interfaces.
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: IPC-2612-1, IEEE 315, IEC 60617, wgpu/WGSL public docs.

use crate::theme::ResolvedTheme;
use signex_gfx::scene::{DirtyFlags, Scene};
use signex_types::net_class::NetLineStyle;
use std::collections::HashMap;

use signex_gfx::primitive::arc::Arc;
use signex_gfx::primitive::circle::Circle;
use signex_gfx::primitive::line::LineSegment;
use signex_gfx::primitive::ordered::OrderedItem;
use signex_gfx::primitive::polygon::GpuPolygon;
use signex_gfx::primitive::text::{TextHAlign, TextItem, TextVAlign};
use signex_gfx::style::ColorSlot;
use signex_types::schematic::{HAlign, VAlign};
use signex_types::violation::Severity;

/// Common view renderer contract used by scene translators.
pub trait ViewRenderer {
    type Snapshot;

    fn build_scene(
        snapshot: &Self::Snapshot,
        theme: &ResolvedTheme,
        dirty: DirtyFlags,
        scene: &mut Scene,
    );
}

#[derive(Clone, Debug)]
pub struct WireInput {
    pub id: u64,
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub width_mm: f32,
    pub explicit_color: Option<[f32; 4]>,
}

#[derive(Clone, Debug)]
pub struct JunctionInput {
    pub center: [f32; 2],
    pub radius_mm: f32,
    pub color: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct ArcInput {
    pub center: [f32; 2],
    pub radius_mm: f32,
    pub start_angle_rad: f32,
    pub end_angle_rad: f32,
    pub width_mm: f32,
    pub color: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct PolygonInput {
    pub vertices: Vec<[f32; 2]>,
    pub fill_color: [f32; 4],
    pub stroke_color: Option<[f32; 4]>,
    pub stroke_width_mm: f32,
}

#[derive(Clone, Debug)]
pub struct TextInput {
    pub content: String,
    pub position: [f32; 2],
    pub size_mm: f32,
    pub color: [f32; 4],
    pub bold: bool,
    pub italic: bool,
    /// Font family, already checked against the installed fonts; `None`
    /// draws in the canvas default.
    pub family: Option<std::sync::Arc<str>>,
    pub rotation_rad: f32,
    pub h_align: HAlign,
    pub v_align: VAlign,
}

#[derive(Clone, Debug)]
pub struct OverlayLineInput {
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub width_mm: f32,
    pub color: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct OverlayCircleInput {
    pub center: [f32; 2],
    pub radius_mm: f32,
    pub stroke_width_mm: f32,
    pub color: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct OverlayPolygonInput {
    pub vertices: Vec<[f32; 2]>,
    pub fill_color: [f32; 4],
    pub stroke_color: Option<[f32; 4]>,
    pub stroke_width_mm: f32,
}

#[derive(Clone, Debug, Default)]
pub struct OverlayInputs {
    pub preview_lines: Vec<OverlayLineInput>,
    pub ghost_polygons: Vec<OverlayPolygonInput>,
    pub lasso_lines: Vec<OverlayLineInput>,
    pub snap_circles: Vec<OverlayCircleInput>,
    /// Selection halos: padded rounded fill with a dashed outline.
    pub halos: Vec<OverlayHaloInput>,
}

#[derive(Clone, Debug)]
pub struct ErcMarkerInput {
    pub center: [f32; 2],
    pub radius_mm: f32,
    pub severity: Severity,
}

#[derive(Clone, Debug, Default)]
pub struct SchematicSnapshot {
    pub wires: Vec<WireInput>,
    pub junctions: Vec<JunctionInput>,
    pub arcs: Vec<ArcInput>,
    pub polygons: Vec<PolygonInput>,
    /// Polygons drawn over the wires (`Scene::top_polygons`): a directive's
    /// paper-filled Tag pill or Glyph-only square covers the wire it sits on
    /// (#3397).
    pub top_polygons: Vec<PolygonInput>,
    /// Sheet drawings, already lowered to scene primitives, in file paint
    /// order (#1579).
    pub drawings: Vec<OrderedItem>,
    /// Drawings placed above the circuit, in file paint order (#1583).
    pub drawings_front: Vec<OrderedItem>,
    pub labels: Vec<TextInput>,
    pub pin_texts: Vec<TextInput>,
    pub reference_value_texts: Vec<TextInput>,
    pub parameter_texts: Vec<TextInput>,
    pub overlays: OverlayInputs,
    pub erc_markers: Vec<ErcMarkerInput>,
    pub wire_color_overrides: HashMap<u64, [f32; 4]>,
    /// Stroke pattern per wire id. A wire absent from the map draws solid.
    pub wire_line_styles: HashMap<u64, NetLineStyle>,
}

mod emit;
use emit::*;
pub mod halo;
pub use halo::OverlayHaloInput;
pub mod annotation_flags;
pub use annotation_flags::{AnnotationFlagInput, AnnotationFlagMetrics};
pub mod annotation_glyphs;
pub use annotation_glyphs::{FlagGlyph, FlagGlyphInput};

/// Schematic renderer: builds a GPU `Scene` from a [`SchematicSnapshot`].
pub struct SchematicRenderer;

impl ViewRenderer for SchematicRenderer {
    type Snapshot = SchematicSnapshot;

    fn build_scene(
        snapshot: &Self::Snapshot,
        theme: &ResolvedTheme,
        dirty: DirtyFlags,
        scene: &mut Scene,
    ) {
        if dirty.contains(DirtyFlags::LINES) {
            emit_wires(snapshot, theme, scene);
        }

        if dirty.contains(DirtyFlags::CIRCLES) {
            emit_junctions(snapshot, scene);
        }

        if dirty.contains(DirtyFlags::ARCS) {
            emit_arcs(snapshot, scene);
        }

        if dirty.contains(DirtyFlags::POLYGONS) {
            emit_polygons(snapshot, scene);
        }

        if dirty.contains(DirtyFlags::DRAWINGS) {
            emit_drawings(snapshot, scene);
        }

        if dirty.contains(DirtyFlags::TEXT) {
            emit_texts(snapshot, scene);
        }

        if dirty.contains(DirtyFlags::OVERLAY) {
            emit_overlays(snapshot, scene);
            emit_erc_markers(snapshot, theme, scene);
        }

        scene.dirty |= dirty;
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ArcInput, ErcMarkerInput, OverlayCircleInput, OverlayInputs, OverlayLineInput,
        OverlayPolygonInput, PolygonInput, SchematicRenderer, SchematicSnapshot, TextInput,
        ViewRenderer, WireInput,
    };
    use signex_gfx::primitive::text::{TextHAlign, TextVAlign};
    use signex_gfx::scene::{DirtyFlags, Scene};
    use signex_gfx::style::ColorSlot;
    use signex_types::net_class::NetLineStyle;
    use signex_types::schematic::{HAlign, VAlign};
    use signex_types::violation::Severity;
    use std::collections::HashMap;

    use crate::theme::ResolvedTheme;

    fn make_wire(id: u64, explicit_color: Option<[f32; 4]>) -> WireInput {
        WireInput {
            id,
            p0: [0.0, 0.0],
            p1: [5.0, 0.0],
            width_mm: 0.15,
            explicit_color,
        }
    }

    fn make_arc(radius_mm: f32, start_angle_rad: f32, end_angle_rad: f32) -> ArcInput {
        ArcInput {
            center: [3.0, 2.0],
            radius_mm,
            start_angle_rad,
            end_angle_rad,
            width_mm: 0.18,
            color: [0.9, 0.5, 0.2, 1.0],
        }
    }

    fn make_polygon() -> PolygonInput {
        PolygonInput {
            vertices: vec![[0.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]],
            fill_color: [0.2, 0.6, 0.9, 1.0],
            stroke_color: Some([0.1, 0.1, 0.1, 1.0]),
            stroke_width_mm: 0.15,
        }
    }

    fn make_text(content: &str, rotation_rad: f32) -> TextInput {
        TextInput {
            content: content.to_string(),
            position: [3.0, 3.0],
            size_mm: 1.1,
            color: [0.95, 0.95, 0.95, 1.0],
            bold: true,
            italic: false,
            rotation_rad,
            h_align: HAlign::Left,
            v_align: VAlign::Top,
            family: None,
        }
    }

    fn make_overlay_line(p0: [f32; 2], p1: [f32; 2], color: [f32; 4]) -> OverlayLineInput {
        OverlayLineInput {
            p0,
            p1,
            width_mm: 0.12,
            color,
        }
    }

    fn make_overlay_polygon(color: [f32; 4]) -> OverlayPolygonInput {
        OverlayPolygonInput {
            vertices: vec![[1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0]],
            fill_color: color,
            stroke_color: Some([color[0], color[1], color[2], 1.0]),
            stroke_width_mm: 0.1,
        }
    }

    fn make_overlay_circle(center: [f32; 2], color: [f32; 4]) -> OverlayCircleInput {
        OverlayCircleInput {
            center,
            radius_mm: 0.2,
            stroke_width_mm: 0.08,
            color,
        }
    }

    fn default_theme() -> ResolvedTheme {
        ResolvedTheme::builtin_default()
    }

    fn build_scene_with_default_theme(
        snapshot: &SchematicSnapshot,
        dirty: DirtyFlags,
        scene: &mut Scene,
    ) {
        let theme = default_theme();
        SchematicRenderer::build_scene(snapshot, &theme, dirty, scene);
    }

    fn empty_snapshot() -> SchematicSnapshot {
        SchematicSnapshot::default()
    }

    fn make_erc_marker(center: [f32; 2], radius_mm: f32, severity: Severity) -> ErcMarkerInput {
        ErcMarkerInput {
            center,
            radius_mm,
            severity,
        }
    }

    #[test]
    fn wire_line_style_sets_the_scene_pattern_bits() {
        let mut styles = HashMap::new();
        styles.insert(1, NetLineStyle::Dashed);
        styles.insert(2, NetLineStyle::Dotted);
        let snapshot = SchematicSnapshot {
            wires: vec![
                make_wire(1, None),
                make_wire(2, None),
                make_wire(3, None),
                make_wire(4, None),
            ],
            wire_line_styles: styles,
            ..empty_snapshot()
        };

        let mut scene = Scene::default();
        SchematicRenderer::build_scene(&snapshot, &default_theme(), DirtyFlags::LINES, &mut scene);

        assert!(scene.lines[0].is_dashed());
        assert!(scene.lines[1].is_dotted());
        assert_eq!(scene.lines[2].style, 0);
        assert_eq!(scene.lines[3].style, 0);
    }

    #[test]
    fn wire_color_order_prefers_override_then_explicit_then_theme() {
        let mut overrides = HashMap::new();
        overrides.insert(1, [0.8, 0.1, 0.1, 1.0]);

        let snapshot = SchematicSnapshot {
            wires: vec![
                make_wire(1, Some([0.1, 0.8, 0.1, 1.0])),
                make_wire(2, Some([0.1, 0.8, 0.1, 1.0])),
                make_wire(3, None),
            ],
            junctions: Vec::new(),
            arcs: Vec::new(),
            polygons: Vec::new(),
            top_polygons: Vec::new(),
            labels: Vec::new(),
            pin_texts: Vec::new(),
            reference_value_texts: Vec::new(),
            parameter_texts: Vec::new(),
            overlays: OverlayInputs::default(),
            erc_markers: Vec::new(),
            drawings: Vec::new(),
            drawings_front: Vec::new(),
            wire_color_overrides: overrides,
            wire_line_styles: HashMap::new(),
        };

        let theme = default_theme().with_slot(ColorSlot::Wire, [0.2, 0.2, 0.9, 1.0]);
        let mut scene = Scene::default();
        SchematicRenderer::build_scene(&snapshot, &theme, DirtyFlags::LINES, &mut scene);

        assert_eq!(scene.lines.len(), 3);
        assert_eq!(scene.lines[0].color, [0.8, 0.1, 0.1, 1.0]);
        assert_eq!(scene.lines[1].color, [0.1, 0.8, 0.1, 1.0]);
        assert_eq!(scene.lines[2].color, [0.2, 0.2, 0.9, 1.0]);
    }

    #[test]
    fn build_scene_updates_requested_primitive_groups_only() {
        let snapshot = SchematicSnapshot {
            wires: vec![make_wire(7, Some([0.7, 0.7, 0.7, 1.0]))],
            junctions: vec![super::JunctionInput {
                center: [1.0, 1.0],
                radius_mm: 0.3,
                color: [0.9, 0.9, 0.2, 1.0],
            }],
            arcs: vec![make_arc(1.2, 0.0, 1.5707964)],
            polygons: vec![make_polygon()],
            top_polygons: Vec::new(),
            labels: vec![make_text("R1", 0.0)],
            pin_texts: Vec::new(),
            reference_value_texts: Vec::new(),
            parameter_texts: Vec::new(),
            overlays: OverlayInputs {
                preview_lines: vec![make_overlay_line(
                    [0.0, 5.0],
                    [4.0, 5.0],
                    [0.7, 0.7, 1.0, 0.7],
                )],
                ghost_polygons: vec![make_overlay_polygon([0.4, 0.6, 1.0, 0.3])],
                lasso_lines: vec![make_overlay_line(
                    [1.0, 1.0],
                    [1.0, 4.0],
                    [0.9, 0.9, 0.3, 1.0],
                )],
                snap_circles: vec![make_overlay_circle([2.0, 2.0], [0.2, 0.9, 0.9, 1.0])],
                halos: Vec::new(),
            },
            erc_markers: vec![make_erc_marker([2.8, 2.8], 0.25, Severity::Warning)],
            drawings: Vec::new(),
            drawings_front: Vec::new(),
            wire_color_overrides: HashMap::new(),
            wire_line_styles: HashMap::new(),
        };

        let mut scene = Scene::default();
        build_scene_with_default_theme(&snapshot, DirtyFlags::LINES, &mut scene);
        assert_eq!(scene.lines.len(), 1);
        assert_eq!(scene.circles.len(), 0);
        assert_eq!(scene.arcs.len(), 0);
        assert_eq!(scene.polygons.len(), 0);
        assert_eq!(scene.texts.len(), 0);
        assert_eq!(scene.overlay_lines.len(), 0);
        assert_eq!(scene.overlay_circles.len(), 0);
        assert_eq!(scene.overlay_polygons.len(), 0);
        assert_eq!(scene.erc_marker_lines.len(), 0);
        assert_eq!(scene.erc_marker_circles.len(), 0);
        assert_eq!(scene.erc_marker_polygons.len(), 0);

        build_scene_with_default_theme(&snapshot, DirtyFlags::CIRCLES, &mut scene);
        assert_eq!(scene.lines.len(), 1);
        assert_eq!(scene.circles.len(), 1);
        assert_eq!(scene.arcs.len(), 0);
        assert_eq!(scene.polygons.len(), 0);
        assert_eq!(scene.texts.len(), 0);
        assert_eq!(scene.overlay_lines.len(), 0);
        assert_eq!(scene.overlay_circles.len(), 0);
        assert_eq!(scene.overlay_polygons.len(), 0);
        assert_eq!(scene.erc_marker_lines.len(), 0);
        assert_eq!(scene.erc_marker_circles.len(), 0);
        assert_eq!(scene.erc_marker_polygons.len(), 0);

        build_scene_with_default_theme(&snapshot, DirtyFlags::ARCS, &mut scene);
        assert_eq!(scene.lines.len(), 1);
        assert_eq!(scene.circles.len(), 1);
        assert_eq!(scene.arcs.len(), 1);
        assert_eq!(scene.polygons.len(), 0);
        assert_eq!(scene.texts.len(), 0);
        assert_eq!(scene.overlay_lines.len(), 0);
        assert_eq!(scene.overlay_circles.len(), 0);
        assert_eq!(scene.overlay_polygons.len(), 0);
        assert_eq!(scene.erc_marker_lines.len(), 0);
        assert_eq!(scene.erc_marker_circles.len(), 0);
        assert_eq!(scene.erc_marker_polygons.len(), 0);

        build_scene_with_default_theme(&snapshot, DirtyFlags::POLYGONS, &mut scene);
        assert_eq!(scene.polygons.len(), 1);
        assert_eq!(scene.texts.len(), 0);

        build_scene_with_default_theme(&snapshot, DirtyFlags::TEXT, &mut scene);
        assert_eq!(scene.polygons.len(), 1);
        assert_eq!(scene.texts.len(), 1);
        assert_eq!(scene.overlay_lines.len(), 0);
        assert_eq!(scene.overlay_circles.len(), 0);
        assert_eq!(scene.overlay_polygons.len(), 0);
        assert_eq!(scene.erc_marker_lines.len(), 0);
        assert_eq!(scene.erc_marker_circles.len(), 0);
        assert_eq!(scene.erc_marker_polygons.len(), 0);

        build_scene_with_default_theme(&snapshot, DirtyFlags::OVERLAY, &mut scene);
        assert_eq!(scene.overlay_lines.len(), 2);
        assert_eq!(scene.overlay_circles.len(), 1);
        assert_eq!(scene.overlay_polygons.len(), 1);
        assert_eq!(scene.erc_marker_lines.len(), 1);
        assert_eq!(scene.erc_marker_circles.len(), 1);
        assert_eq!(scene.erc_marker_polygons.len(), 1);
        assert!(scene.dirty.contains(DirtyFlags::LINES));
        assert!(scene.dirty.contains(DirtyFlags::CIRCLES));
        assert!(scene.dirty.contains(DirtyFlags::ARCS));
        assert!(scene.dirty.contains(DirtyFlags::POLYGONS));
        assert!(scene.dirty.contains(DirtyFlags::TEXT));
        assert!(scene.dirty.contains(DirtyFlags::OVERLAY));
    }

    #[test]
    fn arc_emitter_preserves_wraparound_and_tiny_radius_inputs() {
        let wrap_start = 2.0 * std::f32::consts::PI - std::f32::consts::FRAC_PI_6;
        let wrap_end = std::f32::consts::FRAC_PI_6;

        let snapshot = SchematicSnapshot {
            wires: Vec::new(),
            junctions: Vec::new(),
            arcs: vec![
                make_arc(2.0, wrap_start, wrap_end),
                make_arc(0.01, 0.0, 1.5707964),
            ],
            polygons: Vec::new(),
            top_polygons: Vec::new(),
            labels: Vec::new(),
            pin_texts: Vec::new(),
            reference_value_texts: Vec::new(),
            parameter_texts: Vec::new(),
            overlays: OverlayInputs::default(),
            erc_markers: Vec::new(),
            drawings: Vec::new(),
            drawings_front: Vec::new(),
            wire_color_overrides: HashMap::new(),
            wire_line_styles: HashMap::new(),
        };

        let mut scene = Scene::default();
        build_scene_with_default_theme(&snapshot, DirtyFlags::ARCS, &mut scene);

        assert_eq!(scene.lines.len(), 0);
        assert_eq!(scene.circles.len(), 0);
        assert_eq!(scene.arcs.len(), 2);
        assert_eq!(scene.arcs[0].start_angle, wrap_start);
        assert_eq!(scene.arcs[0].end_angle, wrap_end);
        assert_eq!(scene.arcs[1].radius, 0.01);
    }

    #[test]
    fn polygon_text_emitters_preserve_mapped_fields() {
        let snapshot = SchematicSnapshot {
            wires: Vec::new(),
            junctions: Vec::new(),
            arcs: Vec::new(),
            polygons: vec![make_polygon()],
            top_polygons: Vec::new(),
            labels: vec![make_text("VIN", -std::f32::consts::FRAC_PI_2)],
            pin_texts: Vec::new(),
            reference_value_texts: Vec::new(),
            parameter_texts: Vec::new(),
            overlays: OverlayInputs::default(),
            erc_markers: Vec::new(),
            drawings: Vec::new(),
            drawings_front: Vec::new(),
            wire_color_overrides: HashMap::new(),
            wire_line_styles: HashMap::new(),
        };

        let mut scene = Scene::default();
        build_scene_with_default_theme(
            &snapshot,
            DirtyFlags::POLYGONS | DirtyFlags::TEXT,
            &mut scene,
        );

        assert_eq!(scene.polygons.len(), 1);
        assert_eq!(scene.polygons[0].vertices.len(), 4);
        assert_eq!(scene.polygons[0].fill_color, [0.2, 0.6, 0.9, 1.0]);
        assert_eq!(scene.polygons[0].stroke_width, 0.15);
        assert_eq!(scene.texts.len(), 1);
        assert_eq!(scene.texts[0].content, "VIN");
        assert_eq!(scene.texts[0].position, [3.0, 3.0]);
        assert_eq!(scene.texts[0].size_mm, 1.1);
        assert_eq!(scene.texts[0].rotation, -std::f32::consts::FRAC_PI_2);
        assert_eq!(scene.texts[0].h_align, TextHAlign::Left);
        assert_eq!(scene.texts[0].v_align, TextVAlign::Top);
    }

    #[test]
    fn text_emitter_covers_all_text_categories() {
        let snapshot = SchematicSnapshot {
            wires: Vec::new(),
            junctions: Vec::new(),
            arcs: Vec::new(),
            polygons: Vec::new(),
            top_polygons: Vec::new(),
            labels: vec![make_text("NET_A", 0.0)],
            pin_texts: vec![make_text("PA0", 0.0)],
            reference_value_texts: vec![make_text("R3", 0.0), make_text("10k", 0.0)],
            parameter_texts: vec![make_text("Tolerance=1%", 0.0)],
            overlays: OverlayInputs::default(),
            erc_markers: Vec::new(),
            drawings: Vec::new(),
            drawings_front: Vec::new(),
            wire_color_overrides: HashMap::new(),
            wire_line_styles: HashMap::new(),
        };

        let mut scene = Scene::default();
        build_scene_with_default_theme(&snapshot, DirtyFlags::TEXT, &mut scene);

        assert_eq!(scene.texts.len(), 5);
        assert_eq!(scene.texts[0].content, "NET_A");
        assert_eq!(scene.texts[1].content, "PA0");
        assert_eq!(scene.texts[2].content, "R3");
        assert_eq!(scene.texts[3].content, "10k");
        assert_eq!(scene.texts[4].content, "Tolerance=1%");
        assert!(scene.dirty.contains(DirtyFlags::TEXT));
    }

    #[test]
    fn text_emitter_maps_alignment_variants() {
        let mut centered = make_text("CENTERED", 0.0);
        centered.h_align = HAlign::Center;
        centered.v_align = VAlign::Center;

        let mut right_bottom = make_text("RB", std::f32::consts::FRAC_PI_2);
        right_bottom.h_align = HAlign::Right;
        right_bottom.v_align = VAlign::Bottom;

        let snapshot = SchematicSnapshot {
            wires: Vec::new(),
            junctions: Vec::new(),
            arcs: Vec::new(),
            polygons: Vec::new(),
            top_polygons: Vec::new(),
            labels: vec![centered],
            pin_texts: vec![right_bottom],
            reference_value_texts: Vec::new(),
            parameter_texts: Vec::new(),
            overlays: OverlayInputs::default(),
            erc_markers: Vec::new(),
            drawings: Vec::new(),
            drawings_front: Vec::new(),
            wire_color_overrides: HashMap::new(),
            wire_line_styles: HashMap::new(),
        };

        let mut scene = Scene::default();
        build_scene_with_default_theme(&snapshot, DirtyFlags::TEXT, &mut scene);

        assert_eq!(scene.texts.len(), 2);
        assert_eq!(scene.texts[0].h_align, TextHAlign::Center);
        assert_eq!(scene.texts[0].v_align, TextVAlign::Center);
        assert_eq!(scene.texts[1].h_align, TextHAlign::Right);
        assert_eq!(scene.texts[1].v_align, TextVAlign::Bottom);
        assert_eq!(scene.texts[1].rotation, std::f32::consts::FRAC_PI_2);
    }

    #[test]
    fn overlay_emitter_maps_preview_ghost_lasso_snap() {
        let snapshot = SchematicSnapshot {
            wires: Vec::new(),
            junctions: Vec::new(),
            arcs: Vec::new(),
            polygons: Vec::new(),
            top_polygons: Vec::new(),
            labels: Vec::new(),
            pin_texts: Vec::new(),
            reference_value_texts: Vec::new(),
            parameter_texts: Vec::new(),
            overlays: OverlayInputs {
                preview_lines: vec![make_overlay_line(
                    [0.0, 0.0],
                    [2.0, 0.0],
                    [0.6, 0.6, 1.0, 0.8],
                )],
                ghost_polygons: vec![make_overlay_polygon([0.5, 0.8, 1.0, 0.3])],
                lasso_lines: vec![
                    make_overlay_line([1.0, 1.0], [3.0, 1.0], [0.9, 0.9, 0.4, 1.0]),
                    make_overlay_line([3.0, 1.0], [3.0, 3.0], [0.9, 0.9, 0.4, 1.0]),
                ],
                snap_circles: vec![make_overlay_circle([2.0, 2.0], [0.2, 1.0, 0.9, 1.0])],
                halos: Vec::new(),
            },
            erc_markers: Vec::new(),
            drawings: Vec::new(),
            drawings_front: Vec::new(),
            wire_color_overrides: HashMap::new(),
            wire_line_styles: HashMap::new(),
        };

        let mut scene = Scene::default();
        build_scene_with_default_theme(&snapshot, DirtyFlags::OVERLAY, &mut scene);

        assert_eq!(scene.overlay_lines.len(), 3);
        assert_eq!(scene.overlay_polygons.len(), 1);
        assert_eq!(scene.overlay_circles.len(), 1);
        assert_eq!(scene.overlay_lines[0].color, [0.6, 0.6, 1.0, 0.8]);
        assert_eq!(scene.overlay_lines[1].color, [0.9, 0.9, 0.4, 1.0]);
        assert_eq!(scene.overlay_polygons[0].fill_color, [0.5, 0.8, 1.0, 0.3]);
        assert_eq!(scene.overlay_circles[0].center, [2.0, 2.0]);
        assert_eq!(scene.erc_marker_lines.len(), 0);
        assert_eq!(scene.erc_marker_circles.len(), 0);
        assert_eq!(scene.erc_marker_polygons.len(), 0);
        assert!(scene.dirty.contains(DirtyFlags::OVERLAY));
    }

    #[test]
    fn erc_marker_emitter_maps_severity_slots_to_palette_colors() {
        let theme = default_theme()
            .with_slot(ColorSlot::ErcError, [0.91, 0.2, 0.2, 1.0])
            .with_slot(ColorSlot::ErcWarning, [0.96, 0.72, 0.2, 1.0])
            .with_slot(ColorSlot::ErcInfo, [0.26, 0.67, 0.94, 1.0]);

        let snapshot = SchematicSnapshot {
            wires: Vec::new(),
            junctions: Vec::new(),
            arcs: Vec::new(),
            polygons: Vec::new(),
            top_polygons: Vec::new(),
            drawings: Vec::new(),
            drawings_front: Vec::new(),
            labels: Vec::new(),
            pin_texts: Vec::new(),
            reference_value_texts: Vec::new(),
            parameter_texts: Vec::new(),
            overlays: OverlayInputs::default(),
            erc_markers: vec![
                make_erc_marker([1.0, 1.0], 0.25, Severity::Error),
                make_erc_marker([2.0, 1.0], 0.25, Severity::Warning),
                make_erc_marker([3.0, 1.0], 0.25, Severity::Info),
            ],
            wire_color_overrides: HashMap::new(),
            wire_line_styles: HashMap::new(),
        };

        let mut scene = Scene::default();
        SchematicRenderer::build_scene(&snapshot, &theme, DirtyFlags::OVERLAY, &mut scene);

        assert_eq!(scene.erc_marker_lines.len(), 3);
        assert_eq!(scene.erc_marker_circles.len(), 3);
        assert_eq!(scene.erc_marker_polygons.len(), 3);

        assert_eq!(scene.erc_marker_lines[0].color, [0.91, 0.2, 0.2, 1.0]);
        assert_eq!(scene.erc_marker_lines[1].color, [0.96, 0.72, 0.2, 1.0]);
        assert_eq!(scene.erc_marker_lines[2].color, [0.26, 0.67, 0.94, 1.0]);
        assert_eq!(scene.erc_marker_polygons[0].vertices.len(), 3);
        assert_eq!(scene.erc_marker_polygons[1].vertices.len(), 4);
        assert_eq!(scene.erc_marker_polygons[2].vertices.len(), 4);
        assert!(scene.dirty.contains(DirtyFlags::OVERLAY));
    }

    #[test]
    fn erc_markers_resolve_through_erc_slots() {
        use super::emit::erc_slot;
        assert_eq!(erc_slot(Severity::Error), ColorSlot::ErcError);
        assert_eq!(erc_slot(Severity::Warning), ColorSlot::ErcWarning);
        assert_eq!(erc_slot(Severity::Info), ColorSlot::ErcInfo);
    }

    #[test]
    fn erc_markers_use_the_shared_marker_shapes() {
        use super::emit::erc_marker_vertices;
        use crate::marker_shape;
        let c = [3.0, 4.0];
        assert_eq!(
            erc_marker_vertices(Severity::Error, c, 0.5),
            marker_shape::error_triangle(c, 0.5)
        );
        assert_eq!(
            erc_marker_vertices(Severity::Warning, c, 0.5),
            marker_shape::warning_diamond(c, 0.5)
        );
        // Every triangle corner sits on the marker's circle.
        for [x, y] in marker_shape::error_triangle(c, 0.5) {
            assert!(((x - c[0]).hypot(y - c[1]) - 0.5).abs() < 1e-5);
        }
    }

    #[test]
    fn erc_marker_emitter_handles_dense_marker_cluster() {
        let markers = vec![
            make_erc_marker([4.0, 4.0], 0.2, Severity::Error),
            make_erc_marker([4.1, 4.0], 0.2, Severity::Warning),
            make_erc_marker([4.2, 4.0], 0.2, Severity::Info),
            make_erc_marker([4.0, 4.1], 0.2, Severity::Error),
            make_erc_marker([4.1, 4.1], 0.2, Severity::Warning),
            make_erc_marker([4.2, 4.1], 0.2, Severity::Info),
        ];

        let snapshot = SchematicSnapshot {
            wires: Vec::new(),
            junctions: Vec::new(),
            arcs: Vec::new(),
            polygons: Vec::new(),
            top_polygons: Vec::new(),
            labels: Vec::new(),
            pin_texts: Vec::new(),
            reference_value_texts: Vec::new(),
            parameter_texts: Vec::new(),
            overlays: OverlayInputs::default(),
            erc_markers: markers,
            drawings: Vec::new(),
            drawings_front: Vec::new(),
            wire_color_overrides: HashMap::new(),
            wire_line_styles: HashMap::new(),
        };

        let mut scene = Scene::default();
        build_scene_with_default_theme(&snapshot, DirtyFlags::OVERLAY, &mut scene);

        assert_eq!(scene.erc_marker_lines.len(), 6);
        assert_eq!(scene.erc_marker_circles.len(), 6);
        assert_eq!(scene.erc_marker_polygons.len(), 6);
        assert!(scene.erc_marker_lines.iter().all(|line| line.width > 0.0));
        assert!(
            scene
                .erc_marker_circles
                .iter()
                .all(|circle| circle.radius > 0.0)
        );
        assert!(
            scene
                .erc_marker_polygons
                .iter()
                .all(|polygon| polygon.vertices.len() >= 3)
        );
        assert!(scene.dirty.contains(DirtyFlags::OVERLAY));
    }

    #[test]
    fn theme_resolved_flow_updates_wire_and_erc_colors() {
        let theme = default_theme()
            .with_slot(ColorSlot::Wire, [0.12, 0.34, 0.56, 1.0])
            .with_slot(ColorSlot::ErcError, [0.91, 0.11, 0.21, 1.0]);

        let snapshot = SchematicSnapshot {
            wires: vec![make_wire(42, None)],
            junctions: Vec::new(),
            arcs: Vec::new(),
            polygons: Vec::new(),
            top_polygons: Vec::new(),
            labels: Vec::new(),
            pin_texts: Vec::new(),
            reference_value_texts: Vec::new(),
            parameter_texts: Vec::new(),
            overlays: OverlayInputs::default(),
            erc_markers: vec![make_erc_marker([1.0, 1.0], 0.25, Severity::Error)],
            drawings: Vec::new(),
            drawings_front: Vec::new(),
            wire_color_overrides: HashMap::new(),
            wire_line_styles: HashMap::new(),
        };

        let mut scene = Scene::default();
        SchematicRenderer::build_scene(
            &snapshot,
            &theme,
            DirtyFlags::LINES | DirtyFlags::OVERLAY,
            &mut scene,
        );

        assert_eq!(scene.lines.len(), 1);
        assert_eq!(scene.lines[0].color, [0.12, 0.34, 0.56, 1.0]);
        assert_eq!(scene.erc_marker_lines.len(), 1);
        assert_eq!(scene.erc_marker_lines[0].color, [0.91, 0.11, 0.21, 1.0]);
    }

    /// #3397: a top polygon lands in the bucket drawn after the wires, a
    /// plain polygon stays in the one drawn before them.
    #[test]
    fn top_polygons_go_to_the_bucket_drawn_over_the_wires() {
        let mut top = make_polygon();
        top.fill_color = [1.0, 1.0, 1.0, 1.0];
        let snapshot = SchematicSnapshot {
            polygons: vec![make_polygon()],
            top_polygons: vec![top],
            ..empty_snapshot()
        };
        let mut scene = Scene::default();
        build_scene_with_default_theme(&snapshot, DirtyFlags::POLYGONS, &mut scene);
        assert_eq!(scene.polygons.len(), 1);
        assert_eq!(scene.top_polygons.len(), 1);
        assert_eq!(scene.top_polygons[0].fill_color, [1.0, 1.0, 1.0, 1.0]);
    }

    /// #4317: a pin name in overbar markup is drawn as its letters with one
    /// overbar over both; plain text is emitted as written.
    #[test]
    fn an_overbar_pin_name_is_emitted_as_its_letters_with_one_bar() {
        let snapshot = SchematicSnapshot {
            pin_texts: vec![make_text("_~EN~_", 0.0), make_text("VCC_IN", 0.0)],
            ..empty_snapshot()
        };
        let mut scene = Scene::default();
        build_scene_with_default_theme(&snapshot, DirtyFlags::TEXT, &mut scene);
        assert_eq!(scene.texts[0].content, "EN");
        assert_eq!(scene.texts[0].overbars, vec![0..2]);
        assert_eq!(scene.texts[1].content, "VCC_IN");
        assert!(scene.texts[1].overbars.is_empty());
    }

    /// #4317: an escaped overbar is drawn as its sigils, with no bar.
    #[test]
    fn an_escaped_overbar_is_emitted_as_written_without_a_bar() {
        let snapshot = SchematicSnapshot {
            pin_texts: vec![make_text("\\_~EN~_", 0.0)],
            ..empty_snapshot()
        };
        let mut scene = Scene::default();
        build_scene_with_default_theme(&snapshot, DirtyFlags::TEXT, &mut scene);
        assert_eq!(scene.texts[0].content, "_~EN~_");
        assert!(scene.texts[0].overbars.is_empty());
    }

    /// #4317: the canvas lowers only the overbar; every other sigil keeps the
    /// content it had before.
    #[test]
    fn other_markup_keeps_its_content_on_the_canvas() {
        let written = ["A*B*C", "x^2^", "[a](b)", "**B**", "\\*"];
        let snapshot = SchematicSnapshot {
            labels: written.iter().map(|text| make_text(text, 0.0)).collect(),
            ..empty_snapshot()
        };
        let mut scene = Scene::default();
        build_scene_with_default_theme(&snapshot, DirtyFlags::TEXT, &mut scene);
        let drawn: Vec<&str> = scene.texts.iter().map(|t| t.content.as_str()).collect();
        assert_eq!(drawn, written);
        assert!(scene.texts.iter().all(|t| t.overbars.is_empty()));
    }
}

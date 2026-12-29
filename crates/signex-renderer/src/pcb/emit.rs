//! PCB scene emitters + snapshot geometry helpers.

use super::*;
use crate::marker_shape;

/// A track as drawn: one trace, round-ended, or for a Square or Flat end
/// (#2575) its square-ended piece (none for a Flat track of no length).
pub(super) fn segment_traces(segment: &Segment) -> Vec<TraceInput> {
    let width_mm = mm_with_floor(segment.width, PCB_DEFAULT_TRACE_WIDTH_MM, PCB_TRACK_MIN_MM);
    let points = [segment.start, segment.end];
    let cap = segment.attributes.end_cap;
    traces_of(&points, width_mm, cap, segment.net, BoardObject::Tracks)
}

/// A copper arc as traces along its chords, within the error the copper
/// list reads it with (#2373), ending in its cap (#2575).
pub(super) fn arc_traces(arc: &signex_types::pcb_arc::TrackArc) -> Vec<TraceInput> {
    let width_mm = mm_with_floor(arc.width, PCB_DEFAULT_TRACE_WIDTH_MM, PCB_TRACK_MIN_MM);
    let points = arc.points(pcb_geom::ARC_CHORD_ERROR_MM);
    traces_of(&points, width_mm, arc.end_cap, arc.net, BoardObject::Arcs)
}

/// The traces of a stroke along `points`: its pieces
/// (`signex_types::pcb_end_cap::stroke_pieces`) at the drawn width.
fn traces_of(
    points: &[Point],
    width_mm: f32,
    cap: signex_types::pcb_end_cap::EndCap,
    net: u32,
    object: BoardObject,
) -> Vec<TraceInput> {
    signex_types::pcb_end_cap::stroke_pieces(points, f64::from(width_mm), cap)
        .into_iter()
        .map(|piece| TraceInput {
            p0: point_to_xy(piece.a),
            p1: point_to_xy(piece.b),
            width_mm,
            net,
            dimmed: false,
            ink: CopperInk::Unknown,
            object,
            flat_ends: !piece.is_round,
        })
        .collect()
}

/// A via as drawn: its ring on `layer` when it has per-layer sizes (#2401),
/// else its one diameter. Where its ring was removed (#3499) it is only
/// the barrel: as wide as the drill, drawn as the hole.
pub(super) fn via_from_board_via(
    via: &Via,
    layer: Option<signex_types::pcb_layer::CopperLayer>,
) -> ViaInput {
    let drill_mm = mm_with_floor(via.drill, PCB_DEFAULT_VIA_DRILL_MM, PCB_VIA_MIN_DRILL_MM);
    let bare = layer.is_some_and(|layer| via.ring_removed_on(layer));
    ViaInput {
        center: point_to_xy(via.position),
        diameter_mm: if bare {
            drill_mm
        } else {
            mm_with_floor(
                layer.map_or(via.diameter, |layer| via.diameter_on(layer)),
                PCB_DEFAULT_VIA_DIAMETER_MM,
                PCB_VIA_MIN_DIAMETER_MM,
            )
        },
        drill_mm,
        net: via.net,
        dimmed: false,
        ink: CopperInk::Unknown,
        shown_on: None,
    }
}

/// A pad as drawn. The outline is `pcb-geom`'s own pad shape (shape,
/// parameters, footprint turn and the pad's own turn composed; a bottom-side
/// footprint is mirrored there, ADR-0005 §7), so a hit-test and a ratsnest end
/// land on what is drawn. A pad `pcb-geom` refuses (non-finite or beyond
/// 1 km) is not drawn; `BoardIndex::rejected` reports it.
/// `layer` is the active copper layer: a pad with per-layer sizes (#2401)
/// shows its size there.
pub(super) fn pad_from_footprint(
    footprint: &Footprint,
    pad: &Pad,
    layer: Option<signex_types::pcb_layer::CopperLayer>,
) -> Option<PadInput> {
    let center = pcb_geom::pad_world_center(footprint, pad).ok()?.to_mm();
    let size = layer.map_or(pad.size, |layer| pad.size_on(layer));

    // Size floor is a renderer rule, not geometry (ADR-0005, "Drawn size").
    let size_mm = [
        mm_with_floor(size.x, PCB_DEFAULT_PAD_SIZE_MM, 0.05),
        mm_with_floor(size.y, PCB_DEFAULT_PAD_SIZE_MM, 0.05),
    ];
    let mut drawn = pad.clone();
    drawn.size = signex_types::pcb::Point::new(f64::from(size_mm[0]), f64::from(size_mm[1]));
    // Where its ring was removed (#3499) the pad is only its barrel, the
    // piece the copper list holds there; it draws as the hole.
    let shape = match layer.filter(|&layer| pad.ring_removed_on(layer)) {
        Some(layer) => {
            let pieces = pcb_geom::pad_pieces(footprint, pad).ok()?;
            pcb_geom::pieces_on(pieces, 1 << pcb_geom::layer_bit(layer)).next()?
        }
        None => pcb_geom::pad_shape(footprint, &drawn).ok()?,
    };
    let outline = shape.ring(PAD_ARC_STEPS);
    Some(PadInput {
        center: point_to_xy(center),
        size_mm,
        outline: outline
            .into_iter()
            .map(|p| point_to_xy(p.to_mm()))
            .collect(),
        pad_type: pad.pad_type,
        drill_mm: pad_drill_mm(pad),
        drill_outline: pad_slot_outline(footprint, pad),
        net: pad.net.as_ref().map_or(0, |net| net.number),
        dimmed: false,
        ink: CopperInk::Unknown,
        shown_on: None,
    })
}

pub(super) fn zone_from_board_zone(
    zone: &Zone,
    source_order: usize,
    layer_ranks: &HashMap<String, u16>,
) -> Option<ZonePolygonInput> {
    if zone.outline.len() < 3 {
        return None;
    }

    let vertices = zone
        .outline
        .iter()
        .map(|point| point_to_xy(*point))
        .collect();
    // Only holes that keep the `Zone.holes` invariant reach either render
    // path, so the GPU fill and the CPU even-odd fill draw the same zone;
    // the app reports the rest when the board is opened (#897).
    let holes = zone
        .usable_holes()
        .into_iter()
        .map(|i| {
            zone.holes[i]
                .iter()
                .map(|point| point_to_xy(*point))
                .collect()
        })
        .collect();
    let layer_name = zone.layer.to_ascii_lowercase();
    let layer_rank = layer_ranks.get(&layer_name).copied().unwrap_or(u16::MAX);

    Some(ZonePolygonInput {
        vertices,
        holes,
        rule_area: zone.is_rule_area(),
        net: zone.net,
        priority: zone.priority,
        layer_rank,
        layer_name,
        source_order,
        dimmed: false,
        ink: CopperInk::Unknown,
        fill: zone.is_pour().then(Vec::new),
        pieces: area_pieces(zone),
        shelved: zone.is_shelved_pour(),
        object: super::layer_view::zone_object(zone),
    })
}

/// The area a zone's outline holds as the checks, the Gerber writer and
/// picking read it (`pcb_geom::changed_area`), when that is not the outline
/// as drawn: each piece, and none for an outline with no area. A solid
/// zone's copper (#4339) and a rule area's area (#4343) alike. `None` for a
/// plain outline, a pour (its computed fill is drawn), or one the geometry
/// cannot hold. Run when the snapshot is built, not per frame.
pub(super) fn area_pieces(zone: &Zone) -> Option<Vec<ZoneFillPiece>> {
    if zone.is_pour() {
        return None;
    }
    let pieces = pcb_geom::changed_area(&pcb_geom::zone_area(zone)?)?;
    Some(pieces.iter().map(ZoneFillPiece::of).collect())
}

pub(super) fn layer_rank_index(board: &PcbBoard) -> HashMap<String, u16> {
    let mut index = HashMap::with_capacity(board.layers.len());

    for layer in &board.layers {
        index.insert(layer.name.to_ascii_lowercase(), u16::from(layer.id));
    }

    index
}

pub(super) fn sort_zone_stack(zones: &mut [ZonePolygonInput]) {
    zones.sort_by(|a, b| {
        a.layer_rank
            .cmp(&b.layer_rank)
            .then_with(|| a.layer_name.cmp(&b.layer_name))
            .then_with(|| zone_layer_top_composite_key(a).cmp(&zone_layer_top_composite_key(b)))
            .then_with(|| a.source_order.cmp(&b.source_order))
    });
}

pub(super) fn zone_layer_top_composite_key(zone: &ZonePolygonInput) -> (u32, u8, u32) {
    // Ascending order is intentional: lower priority and net bucket are painted first,
    // so higher-priority connected zones land on top in the same layer stack.
    (zone.priority, zone_connected_bucket(zone.net), zone.net)
}

pub(super) fn zone_connected_bucket(net: u32) -> u8 {
    if net == 0 { 0 } else { 1 }
}

pub(super) fn point_to_xy(point: Point) -> [f32; 2] {
    [point.x as f32, point.y as f32]
}

pub(super) fn mm_with_floor(value: f64, fallback: f64, floor: f64) -> f32 {
    let candidate = if value > 0.0 { value } else { fallback };
    candidate.max(floor) as f32
}

pub(super) fn ellipse_vertices(
    center: [f32; 2],
    radius_xy: [f32; 2],
    segments: usize,
) -> Vec<[f32; 2]> {
    let count = segments.max(8);
    let mut vertices = Vec::with_capacity(count);

    for i in 0..count {
        let t = (i as f32 / count as f32) * std::f32::consts::TAU;
        vertices.push([
            center[0] + radius_xy[0] * t.cos(),
            center[1] + radius_xy[1] * t.sin(),
        ]);
    }

    vertices
}

pub(super) fn pad_alpha_mul(pad_type: PadType) -> f32 {
    match pad_type {
        PadType::Connect => 0.8,
        PadType::NpThru | PadType::Thru | PadType::Smd => 1.0,
    }
}

/// `color` faint when `dimmed`: copper off the active layer.
pub(super) fn dim_if(color: [f32; 4], dimmed: bool) -> [f32; 4] {
    if dimmed {
        with_alpha_mul(color, DIMMED_ALPHA)
    } else {
        color
    }
}

pub(super) fn with_alpha_mul(mut color: [f32; 4], alpha_mul: f32) -> [f32; 4] {
    color[3] = (color[3] * alpha_mul.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    color
}

/// A pad drilled through the board: drawn on the Multi-Layer, with its
/// drill as an opening.
pub(super) fn is_through_pad(pad: &Pad) -> bool {
    matches!(pad.pad_type, PadType::Thru | PadType::NpThru)
}

/// The diameter of a through-hole pad's drill, 0 when it has none.
fn pad_drill_mm(pad: &Pad) -> f32 {
    let through = is_through_pad(pad);
    match &pad.drill {
        Some(drill) if through && drill.diameter.is_finite() && drill.diameter > 0.0 => {
            drill.diameter as f32
        }
        _ => 0.0,
    }
}

/// The outline of a through-hole pad's slot in board mm, the hole the drill
/// file cuts (`pcb_geom::pad_hole_shape`): an exact slot (#3128) or an
/// older oval drill's; empty for a round drill or a slot that cannot be cut.
fn pad_slot_outline(footprint: &Footprint, pad: &Pad) -> Vec<[f32; 2]> {
    if pad_drill_mm(pad) <= 0.0 {
        return Vec::new();
    }
    match pcb_geom::pad_hole_shape(footprint, pad) {
        Ok(Some(slot @ pcb_geom::Shape::Capsule { .. })) => slot
            .ring(PAD_ARC_STEPS)
            .into_iter()
            .map(|p| point_to_xy(p.to_mm()))
            .collect(),
        _ => Vec::new(),
    }
}

/// The drilled opening of `pad` in board mm: its exact slot, or a circle of
/// its drill about its centre.
fn drill_opening(pad: &PadInput) -> Vec<[f32; 2]> {
    if pad.drill_outline.is_empty() {
        let radius = pad.drill_mm * 0.5;
        ellipse_vertices(pad.center, [radius, radius], DRILL_SEGMENTS)
    } else {
        pad.drill_outline.clone()
    }
}

/// The colour of copper drawn in `ink`; `fallback` for copper on no layer
/// this build knows.
pub(super) fn copper_color(theme: &ResolvedTheme, ink: CopperInk, fallback: ColorSlot) -> [f32; 4] {
    theme.copper_ink_color(ink, fallback)
}

/// `color` faded by the view's transparency of `kind` (#2363).
fn faded(theme: &ResolvedTheme, kind: BoardObject, color: [f32; 4]) -> [f32; 4] {
    with_alpha_mul(color, theme.paint().opacity(kind))
}

/// Copper `color` on `net`, faded by the view's transparency of `kind` and
/// dimmed when another net is in focus (#2514).
fn net_faded(theme: &ResolvedTheme, kind: BoardObject, net: u32, color: [f32; 4]) -> [f32; 4] {
    with_alpha_mul(faded(theme, kind, color), theme.paint().net_opacity(net))
}

pub(super) fn emit_traces(snapshot: &PcbSnapshot, theme: &ResolvedTheme, scene: &mut Scene) {
    scene.lines.clear();
    scene.lines.reserve(snapshot.traces.len());

    for trace in &snapshot.traces {
        let color = net_faded(
            theme,
            trace.object,
            trace.net,
            copper_color(theme, trace.ink, ColorSlot::Wire),
        );
        scene.lines.push(LineSegment {
            p0: trace.p0,
            p1: trace.p1,
            width: trace.width_mm,
            color: dim_if(color, trace.dimmed),
            // Bit 0 of `style` is the dash flag. A trace's net, if it is ever
            // encoded here, goes above bit 8 like the ratsnest's.
            style: if trace.flat_ends {
                LineSegment::STYLE_FLAT_ENDS
            } else {
                0
            },
            _pad: 0,
        });
    }
}

pub(super) fn emit_vias(snapshot: &PcbSnapshot, theme: &ResolvedTheme, scene: &mut Scene) {
    scene.circles.clear();
    scene.circles.reserve(snapshot.vias.len() * 2);

    let opening = theme.color(ColorSlot::BoardOpening);

    for via in &snapshot.vias {
        let outer = (via.diameter_mm * 0.5).max(0.01);
        let hole = (via.drill_mm * 0.5).clamp(0.0, outer);
        let color = net_faded(
            theme,
            BoardObject::Vias,
            via.net,
            copper_color(theme, via.ink.painted(via.shown_on), ColorSlot::Junction),
        );

        // A drill as wide as the via leaves no copper: all of it is hole.
        if hole > 0.0 && hole >= outer {
            scene.circles.push(Circle {
                center: via.center,
                radius: outer,
                stroke_width: 0.0,
                color: opening,
            });
            continue;
        }
        // Both renderers centre a ring's stroke on its radius, so stroke the
        // annulus at the midpoint between the hole edge and the outer edge.
        scene.circles.push(Circle {
            center: via.center,
            radius: (outer + hole) * 0.5,
            stroke_width: outer - hole,
            color: dim_if(color, via.dimmed),
        });
        // The drill shows as an opening, not the trace under it.
        if hole > 0.0 {
            scene.circles.push(Circle {
                center: via.center,
                radius: hole,
                stroke_width: 0.0,
                color: opening,
            });
        }
    }
}

pub(super) fn emit_static_polygons(
    snapshot: &PcbSnapshot,
    theme: &ResolvedTheme,
    scene: &mut Scene,
) {
    // Zones and rule areas stay in `polygons` (under the traces); pads go to
    // `top_polygons`, which composites above traces and vias.
    scene.polygons.clear();
    scene
        .polygons
        .reserve(snapshot.zones.len() + snapshot.rule_areas.len());
    scene.top_polygons.clear();
    scene.top_polygons.reserve(snapshot.pads.len());

    // The board area first, under every zone and all copper. Cutouts and
    // mounting holes stay open: the overlay draws them over it.
    let outline = &snapshot.board_features.outline;
    if outline.len() >= 3 {
        scene.polygons.push(GpuPolygon {
            vertices: outline.clone(),
            holes: Vec::new(),
            fill_color: theme.color(ColorSlot::BoardArea),
            stroke_color: None,
            stroke_width: 0.0,
        });
    }

    let opening = theme.color(ColorSlot::BoardOpening);
    let rule_area_fill = with_alpha_mul(theme.color(ColorSlot::LassoFill), 0.32);
    let rule_area_stroke = theme.color(ColorSlot::LassoStroke);

    // A pad is its copper outline alone: `pcb-geom` gives the exact shape,
    // and an outline stroke would widen it.
    for pad in &snapshot.pads {
        // A non-plated hole has no copper: only its opening is drawn, the
        // drill, or the pad's own shape when it gives no drill.
        if pad.pad_type == PadType::NpThru {
            let vertices = if pad.drill_mm > 0.0 {
                drill_opening(pad)
            } else {
                pad.outline.clone()
            };
            scene.top_polygons.push(GpuPolygon {
                holes: Vec::new(),
                vertices,
                fill_color: opening,
                stroke_color: None,
                stroke_width: 0.0,
            });
            continue;
        }
        let copper = net_faded(
            theme,
            BoardObject::Pads,
            pad.net,
            copper_color(theme, pad.ink.painted(pad.shown_on), ColorSlot::Pin),
        );
        let fill_color = dim_if(
            with_alpha_mul(copper, pad_alpha_mul(pad.pad_type)),
            pad.dimmed,
        );
        scene.top_polygons.push(GpuPolygon {
            holes: Vec::new(),
            vertices: pad.outline.clone(),
            fill_color,
            stroke_color: None,
            stroke_width: 0.0,
        });
        // The drill right after its pad, so it draws over the copper.
        if pad.drill_mm > 0.0 {
            scene.top_polygons.push(GpuPolygon {
                holes: Vec::new(),
                vertices: drill_opening(pad),
                fill_color: opening,
                stroke_color: None,
                stroke_width: 0.0,
            });
        }
    }

    for zone in &snapshot.zones {
        let fill = dim_if(
            net_faded(
                theme,
                zone.object,
                zone.net,
                with_alpha_mul(copper_color(theme, zone.ink, ColorSlot::Ghost), 0.38),
            ),
            zone.dimmed,
        );
        let edge = dim_if(
            net_faded(
                theme,
                zone.object,
                zone.net,
                copper_color(theme, zone.ink, ColorSlot::Bus),
            ),
            zone.dimmed,
        );
        // A shelved pour (#2523): its outline dashed, nothing filled.
        if zone.shelved {
            scene
                .polygons
                .extend(dashed_outline(&zone.vertices, ZONE_EDGE_MM, edge));
            continue;
        }
        let stroke = Some(edge);
        // A pour: its fill pieces as copper, then its outline stroked only.
        // A solid zone the check reads otherwise than drawn (#4339) alike:
        // its copper filled, the outline the person drew stroked.
        fill_pieces(scene, zone.fill.iter().chain(&zone.pieces).flatten(), fill);
        let (fill_color, holes) = match (&zone.fill, &zone.pieces) {
            (Some(_), _) => (with_alpha_mul(fill, 0.0), Vec::new()),
            (None, Some(_)) => (with_alpha_mul(fill, 0.0), zone.holes.clone()),
            (None, None) => (fill, zone.holes.clone()),
        };
        scene.polygons.push(GpuPolygon {
            vertices: zone.vertices.clone(),
            holes,
            fill_color,
            stroke_color: stroke,
            stroke_width: ZONE_EDGE_MM,
        });
    }

    for rule_area in &snapshot.rule_areas {
        // A rule area picking reads otherwise than drawn (#4343): its area
        // tinted, the outline the person drew stroked, as a solid zone.
        fill_pieces(scene, rule_area.pieces.iter().flatten(), rule_area_fill);
        let fill_color = match rule_area.pieces {
            Some(_) => with_alpha_mul(rule_area_fill, 0.0),
            None => rule_area_fill,
        };
        scene.polygons.push(GpuPolygon {
            vertices: rule_area.vertices.clone(),
            holes: rule_area.holes.clone(),
            fill_color,
            stroke_color: Some(rule_area_stroke),
            stroke_width: 0.08,
        });
    }
}

/// Each of `pieces` filled in `fill`, with no edge: a pour's copper, or the
/// area of a zone or rule area read otherwise than drawn (#4339, #4343).
fn fill_pieces<'a>(
    scene: &mut Scene,
    pieces: impl IntoIterator<Item = &'a ZoneFillPiece>,
    fill: [f32; 4],
) {
    scene
        .polygons
        .extend(pieces.into_iter().map(|piece| GpuPolygon {
            vertices: piece.vertices.clone(),
            holes: piece.holes.clone(),
            fill_color: fill,
            stroke_color: None,
            stroke_width: 0.0,
        }));
}

/// Width of a zone's outline stroke, in board mm.
const ZONE_EDGE_MM: f32 = 0.06;
/// Dash and gap of a shelved pour's outline, in board mm.
const SHELVED_DASH_MM: f32 = 0.6;
const SHELVED_GAP_MM: f32 = 0.4;
/// The most dashes one outline draws; a longer outline spaces them wider.
const SHELVED_MAX_DASHES: f32 = 2000.0;

/// The closed ring `vertices` as dashes `width` wide in `color`: one thin
/// quad per dash, so both render paths draw it from `polygons` like any
/// fill. Each edge starts with a dash, so every corner shows.
pub(super) fn dashed_outline(
    vertices: &[[f32; 2]],
    width: f32,
    color: [f32; 4],
) -> Vec<GpuPolygon> {
    let n = vertices.len();
    if n < 2 {
        return Vec::new();
    }
    let edges = || (0..n).map(|i| (vertices[i], vertices[(i + 1) % n]));
    let perimeter: f32 = edges().map(|(a, b)| (b[0] - a[0]).hypot(b[1] - a[1])).sum();
    if !perimeter.is_finite() {
        return Vec::new();
    }
    let pitch = (SHELVED_DASH_MM + SHELVED_GAP_MM).max(perimeter / SHELVED_MAX_DASHES);
    let dash = pitch * SHELVED_DASH_MM / (SHELVED_DASH_MM + SHELVED_GAP_MM);
    let half = width * 0.5;
    let mut dashes = Vec::new();
    for (a, b) in edges() {
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        if len <= 0.0 {
            continue;
        }
        let (ux, uy) = ((b[0] - a[0]) / len, (b[1] - a[1]) / len);
        let (nx, ny) = (-uy * half, ux * half);
        let mut from = 0.0;
        while from < len {
            let to = (from + dash).min(len);
            let p = [a[0] + ux * from, a[1] + uy * from];
            let q = [a[0] + ux * to, a[1] + uy * to];
            dashes.push(GpuPolygon {
                vertices: vec![
                    [p[0] + nx, p[1] + ny],
                    [q[0] + nx, q[1] + ny],
                    [q[0] - nx, q[1] - ny],
                    [p[0] - nx, p[1] - ny],
                ],
                holes: Vec::new(),
                fill_color: color,
                stroke_color: None,
                stroke_width: 0.0,
            });
            from += pitch;
        }
    }
    dashes
}

pub(super) fn drc_slot(severity: Severity) -> ColorSlot {
    match severity {
        Severity::Error => ColorSlot::DrcError,
        Severity::Warning => ColorSlot::DrcWarning,
        Severity::Info => ColorSlot::ErcInfo,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DrcMarkerKind {
    Generic,
    Clearance,
    ShortCircuit,
    Unrouted,
    Dimensional,
}

pub(super) fn drc_marker_kind(marker: &DrcMarkerInput) -> DrcMarkerKind {
    match marker.violation_type {
        Some(DrcViolationType::ShortCircuit) => DrcMarkerKind::ShortCircuit,
        Some(DrcViolationType::UnroutedNet) => DrcMarkerKind::Unrouted,
        Some(
            DrcViolationType::MinTrackWidth
            | DrcViolationType::MinViaDiameter
            | DrcViolationType::MinViaDrill
            | DrcViolationType::MinHoleToHole
            | DrcViolationType::MinAnnularRing
            | DrcViolationType::MinDrill,
        ) => DrcMarkerKind::Dimensional,
        Some(
            DrcViolationType::Clearance
            | DrcViolationType::BoardOutlineClearance
            | DrcViolationType::SilkToMask
            | DrcViolationType::SilkToSilk,
        ) => DrcMarkerKind::Clearance,
        Some(
            DrcViolationType::AcuteAngle
            | DrcViolationType::AcidTrap
            | DrcViolationType::CopperSliver,
        )
        | None => DrcMarkerKind::Generic,
    }
}

pub(super) fn drc_marker_vertices(marker: &DrcMarkerInput) -> Vec<[f32; 2]> {
    let severity = marker.severity;
    let center = marker.center;
    let radius_mm = marker.radius_mm;
    let radius = marker_shape::radius(radius_mm);
    let cx = center[0];
    let cy = center[1];

    match drc_marker_kind(marker) {
        DrcMarkerKind::ShortCircuit => marker_shape::warning_diamond(center, radius),
        DrcMarkerKind::Unrouted => {
            ellipse_vertices(center, [radius, radius], MARKER_POLYGON_SEGMENTS)
        }
        DrcMarkerKind::Dimensional => marker_shape::info_square(center, radius),
        DrcMarkerKind::Clearance => {
            let tri_half_width = radius * 0.92;
            vec![
                [cx, cy - radius],
                [cx + tri_half_width, cy + radius * 0.5],
                [cx - tri_half_width, cy + radius * 0.5],
            ]
        }
        DrcMarkerKind::Generic => match severity {
            Severity::Error => marker_shape::error_triangle(center, radius),
            Severity::Warning => marker_shape::warning_diamond(center, radius),
            Severity::Info => ellipse_vertices(center, [radius, radius], MARKER_POLYGON_SEGMENTS),
        },
    }
}

pub(super) fn drc_marker_lines(marker: &DrcMarkerInput) -> Vec<([f32; 2], [f32; 2])> {
    let radius = marker_shape::radius(marker.radius_mm);
    let half = radius * 0.5;
    let cx = marker.center[0];
    let cy = marker.center[1];

    match drc_marker_kind(marker) {
        DrcMarkerKind::ShortCircuit => vec![
            ([cx - half, cy - half], [cx + half, cy + half]),
            ([cx - half, cy + half], [cx + half, cy - half]),
        ],
        DrcMarkerKind::Clearance => vec![([cx, cy - half], [cx, cy + half])],
        DrcMarkerKind::Unrouted => vec![([cx - half, cy], [cx + half, cy])],
        DrcMarkerKind::Dimensional => vec![([cx - half, cy], [cx + half, cy])],
        DrcMarkerKind::Generic => match marker.severity {
            Severity::Error => vec![([cx - half, cy - half], [cx + half, cy + half])],
            Severity::Warning => vec![([cx - half, cy + half * 0.2], [cx + half, cy + half * 0.2])],
            Severity::Info => vec![([cx - half, cy], [cx + half, cy])],
        },
    }
}

pub(super) fn emit_overlays(snapshot: &PcbSnapshot, theme: &ResolvedTheme, scene: &mut Scene) {
    scene.overlay_lines.clear();
    scene.overlay_circles.clear();
    scene.overlay_polygons.clear();

    scene
        .overlay_lines
        .reserve(snapshot.ratsnest_lines.len() + snapshot.drc_markers.len());
    scene.overlay_circles.reserve(snapshot.drc_markers.len());
    scene.overlay_polygons.reserve(snapshot.drc_markers.len());

    // The board's openings and keepouts first, so the ratsnest and DRC
    // markers stay readable on top (#2234).
    super::board_features::emit(&snapshot.board_features, theme, scene);
    // Footprint and board drawings over the copper, under the ratsnest.
    super::graphics::emit(&snapshot.graphics, theme, scene);
    // The crosses over not-fitted footprints, over their drawings (#3152).
    super::not_fitted::emit(&snapshot.not_fitted, theme, scene);

    let ratsnest_color = with_alpha_mul(theme.color(ColorSlot::Ratsnest), 0.72);

    // A fixed width on screen, not on the board (#3983).
    let ratsnest_px = snapshot.paint.ratsnest_width_px();
    for ratsnest in &snapshot.ratsnest_lines {
        scene.overlay_lines.push(LineSegment {
            p0: ratsnest.p0,
            p1: ratsnest.p1,
            width: ratsnest_px,
            color: ratsnest_color,
            style: RATSNEST_STYLE_DASHED | LineSegment::STYLE_SCREEN_WIDTH | (ratsnest.net << 8),
            _pad: 0,
        });
    }

    for marker in &snapshot.drc_markers {
        let stroke_color = theme.color(drc_slot(marker.severity));
        let fill_color = with_alpha_mul(stroke_color, marker_shape::FILL_ALPHA_MUL);

        scene.overlay_polygons.push(GpuPolygon {
            holes: Vec::new(),
            vertices: drc_marker_vertices(marker),
            fill_color,
            stroke_color: Some(stroke_color),
            stroke_width: (marker.radius_mm * marker_shape::SHAPE_STROKE_RATIO)
                .max(marker_shape::SHAPE_STROKE_MIN_MM),
        });

        scene.overlay_circles.push(Circle {
            center: marker.center,
            radius: marker_shape::radius(marker.radius_mm),
            stroke_width: (marker.radius_mm * marker_shape::RING_STROKE_RATIO)
                .max(marker_shape::RING_STROKE_MIN_MM),
            color: stroke_color,
        });

        for (p0, p1) in drc_marker_lines(marker) {
            scene.overlay_lines.push(LineSegment {
                p0,
                p1,
                width: (marker.radius_mm * 0.14).max(0.04),
                color: stroke_color,
                style: 0,
                _pad: 0,
            });
        }
    }
}

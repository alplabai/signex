//! The net-tie mark (mockup row 215, #3145): a small bridge, an arc between
//! two dots, right of the designator of every net-tie part, so a tie reads
//! apart from an ordinary 0 Ω part. A part whose designator is hidden
//! carries it above its body's top-left corner. Drawn in the selection
//! layer in the selection colour, like the padlock: it follows the camera,
//! keeps its screen size, and never reaches a print or an export.

use super::*;

/// The bridge's size in screen px: the span between the dots, the arc's
/// rise, the dot radius, the stroke and the gap from the designator.
const SPAN_PX: f32 = 12.0;
const RISE_PX: f32 = 4.5;
const DOT_PX: f32 = 1.4;
const STROKE_PX: f32 = 1.2;
const GAP_PX: f32 = 3.0;
/// Straight pieces the arc is drawn with.
const ARC_STEPS: usize = 8;
/// Sides of a dot.
const DOT_SIDES: usize = 8;

/// Whether any part of `snapshot` is a net tie: the layer then draws.
pub fn has_net_tie(snapshot: &SchematicRenderSnapshot) -> bool {
    // Runs on every draw: look, don't collect.
    snapshot.symbols.iter().any(is_tie)
}

fn is_tie(symbol: &Symbol) -> bool {
    symbol.net_tie && !symbol.is_power
}

/// Where each tie's bridge starts, world mm: its left dot. Right of the
/// drawn designator, level with its middle; above the body without one.
pub(crate) fn net_tie_anchors(
    snapshot: &SchematicRenderSnapshot,
    designators: &Designators,
    widths: WireWidths<'_>,
    scale: f32,
) -> Vec<[f32; 2]> {
    let px = |n: f32| screen_px_to_world_mm(n, scale) as f32;
    let items: Vec<SelectedItem> = snapshot
        .symbols
        .iter()
        .filter(|s| is_tie(s))
        .flat_map(|s| {
            [
                SelectedItem::new(s.uuid, SelectedKind::SymbolRefField),
                SelectedItem::new(s.uuid, SelectedKind::Symbol),
            ]
        })
        .collect();
    let boxes = selected_aabbs(snapshot, &items, designators, widths);
    boxes
        .chunks(2)
        .filter_map(|pair| match pair {
            [Some(field), _] => {
                let middle = (field.min_y + field.max_y) as f32 * 0.5;
                Some([field.max_x as f32 + px(GAP_PX), middle + px(RISE_PX) * 0.5])
            }
            [None, Some(body)] => Some([body.min_x as f32, body.min_y as f32 - px(GAP_PX)]),
            _ => None,
        })
        .collect()
}

/// The bridge whose left dot is at `left`, at `scale` screen px per mm: the
/// arc's pieces and the two dots. World y grows downward, so the arc rises
/// toward smaller y.
pub(crate) fn bridge(left: [f32; 2], scale: f32, color: [f32; 4]) -> OverlayInputs {
    let px = |n: f32| screen_px_to_world_mm(n, scale) as f32;
    let (span, rise) = (px(SPAN_PX), px(RISE_PX));
    let right = [left[0] + span, left[1]];
    // A cubic whose two controls sit `4/3 · rise` up peaks `rise` above
    // its ends.
    let lift = rise * 4.0 / 3.0;
    let c1 = [left[0] + span * 0.2, left[1] - lift];
    let c2 = [left[0] + span * 0.8, left[1] - lift];
    let at = |t: f32| {
        let u = 1.0 - t;
        let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
        [
            a * left[0] + b * c1[0] + c * c2[0] + d * right[0],
            a * left[1] + b * c1[1] + c * c2[1] + d * right[1],
        ]
    };
    let mut overlays = OverlayInputs::default();
    for step in 0..ARC_STEPS {
        let t0 = step as f32 / ARC_STEPS as f32;
        let t1 = (step + 1) as f32 / ARC_STEPS as f32;
        overlays.preview_lines.push(OverlayLineInput {
            p0: at(t0),
            p1: at(t1),
            width_mm: px(STROKE_PX),
            color,
        });
    }
    let radius = px(DOT_PX);
    for centre in [left, right] {
        let vertices = (0..DOT_SIDES)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / DOT_SIDES as f32;
                [centre[0] + radius * a.cos(), centre[1] + radius * a.sin()]
            })
            .collect();
        overlays.ghost_polygons.push(OverlayPolygonInput {
            vertices,
            fill_color: color,
            stroke_color: None,
            stroke_width_mm: 0.0,
        });
    }
    overlays
}

/// Draw the bridge of every net-tie part of `snapshot`.
pub fn draw_net_tie_marks(
    frame: &mut canvas::Frame,
    snapshot: &SchematicRenderSnapshot,
    transform: &ScreenTransform,
    colors: &CanvasColors,
    designators: &Designators,
    widths: WireWidths<'_>,
) {
    if !has_net_tie(snapshot) {
        return;
    }
    let color = to_rgba(to_iced(&colors.selection));
    let mut overlays = OverlayInputs::default();
    for left in net_tie_anchors(snapshot, designators, widths, transform.scale) {
        let one = bridge(left, transform.scale, color);
        overlays.preview_lines.extend(one.preview_lines);
        overlays.ghost_polygons.extend(one.ghost_polygons);
    }
    let snapshot = RendererSnapshot {
        overlays,
        ..Default::default()
    };
    draw_renderer_snapshot(
        frame,
        &snapshot,
        &ResolvedTheme::from_canvas_colors(*colors),
        DirtyFlags::OVERLAY,
        transform,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(id: u128, reference: &str, x: f64) -> Symbol {
        Symbol {
            uuid: uuid::Uuid::from_u128(id),
            lib_id: "Device:R".into(),
            reference: reference.into(),
            position: Point::new(x, 0.0),
            ..Symbol::default()
        }
    }

    fn sheet() -> SchematicRenderSnapshot {
        let mut tie = part(1, "R1", 0.0);
        tie.net_tie = true;
        let mut port = part(3, "#PWR1", 40.0);
        port.is_power = true;
        port.net_tie = true;
        SchematicSheet {
            symbols: vec![tie, part(2, "R2", 20.0), port],
            ..SchematicSheet::default()
        }
    }

    #[test]
    fn only_a_net_tie_part_draws_the_layer() {
        assert!(has_net_tie(&sheet()));
        let mut plain = sheet();
        plain.symbols.retain(|s| s.reference != "R1");
        assert!(!has_net_tie(&plain), "a power port is never a tie");
    }

    #[test]
    fn one_bridge_per_tie_part() {
        let anchors = net_tie_anchors(&sheet(), &Designators::new(), Default::default(), 4.0);
        assert_eq!(anchors.len(), 1, "R1 only: R2 is ordinary, #PWR1 a port");
    }

    #[test]
    fn a_tie_without_a_drawn_designator_carries_it_above_its_body() {
        let snapshot = sheet();
        let anchors = net_tie_anchors(&snapshot, &Designators::new(), Default::default(), 4.0);
        let body = symbol_bounds(&snapshot, &snapshot.symbols[0]);
        let gap = screen_px_to_world_mm(GAP_PX, 4.0) as f32;
        assert_eq!(anchors, [[body.min_x as f32, body.min_y as f32 - gap]]);
    }

    #[test]
    fn the_bridge_is_an_arc_between_two_dots_rising_above_them() {
        let scale = 4.0;
        let colour = [0.1, 0.2, 0.9, 1.0];
        let marks = bridge([10.0, 20.0], scale, colour);
        assert_eq!(marks.preview_lines.len(), ARC_STEPS);
        assert_eq!(marks.ghost_polygons.len(), 2, "the two dots");
        let first = &marks.preview_lines[0];
        let last = &marks.preview_lines[ARC_STEPS - 1];
        let span = screen_px_to_world_mm(SPAN_PX, scale) as f32;
        assert!((first.p0[0] - 10.0).abs() < 1e-4 && (first.p0[1] - 20.0).abs() < 1e-4);
        assert!((last.p1[0] - (10.0 + span)).abs() < 1e-4);
        let top = marks
            .preview_lines
            .iter()
            .map(|l| l.p0[1])
            .fold(f32::MAX, f32::min);
        let rise = screen_px_to_world_mm(RISE_PX, scale) as f32;
        assert!(
            (20.0 - top - rise).abs() < rise * 0.05,
            "peaks `rise` above"
        );
        assert!(marks.preview_lines.iter().all(|l| l.color == colour));
    }

    #[test]
    fn the_bridge_keeps_its_screen_size_at_any_zoom() {
        let span = |scale: f32| {
            let marks = bridge([0.0, 0.0], scale, [1.0; 4]);
            marks.preview_lines[ARC_STEPS - 1].p1[0] * scale
        };
        assert!((span(8.0) - SPAN_PX).abs() < 1e-3);
        assert!((span(2.0) - SPAN_PX).abs() < 1e-3);
    }
}

//! The net-tie mark (mockup row 215, #3145): a small bridge, an arc between
//! two dots, right of the designator of every net-tie part, so a tie reads
//! apart from an ordinary 0 Ω part. A part whose designator is hidden
//! carries it above its body's top-left corner. Drawn in the selection
//! layer in the accent, like the padlock it never reaches a print or an
//! export; it is drawn whether or not the part is selected, and sized by the
//! designator's text height, so it zooms with the sheet (#3460).

use super::*;

/// The bridge's size in designator text heights (em), from the mockup's
/// 11 px designator: the span between the dots, the arc's rise, the dot
/// radius, the stroke and the gap from the designator.
const SPAN_EM: f32 = 1.45;
const RISE_EM: f32 = 0.55;
const DOT_EM: f32 = 0.16;
const STROKE_EM: f32 = 0.12;
const GAP_EM: f32 = 0.4;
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

/// One tie's bridge, world mm: its left dot and the designator text height
/// it is sized by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TieMark {
    pub left: [f32; 2],
    pub em: f32,
}

/// The designator text height of `symbol`, world mm: its own, else the
/// sheet's default text height.
fn designator_em(symbol: &Symbol) -> f32 {
    symbol
        .ref_text
        .as_ref()
        .map(|t| t.font_size)
        .filter(|size| size.is_finite() && *size > 0.0)
        .unwrap_or(signex_types::schematic::SCHEMATIC_TEXT_MM) as f32
}

/// `net_tie_anchors_in` with boxes of its own, for the tests.
#[cfg(test)]
pub(crate) fn net_tie_anchors(
    snapshot: &SchematicRenderSnapshot,
    designators: &Designators,
    widths: WireWidths<'_>,
) -> Vec<TieMark> {
    net_tie_anchors_in(&ItemBoxes::new(snapshot, designators, widths))
}

/// Where each tie's bridge goes. Right of the drawn designator, level with
/// its middle; above the body without one.
fn net_tie_anchors_in(items: &ItemBoxes<'_>) -> Vec<TieMark> {
    let snapshot = items.snapshot();
    let ties: Vec<&Symbol> = snapshot.symbols.iter().filter(|s| is_tie(s)).collect();
    let tie_items: Vec<SelectedItem> = ties
        .iter()
        .flat_map(|s| {
            [
                SelectedItem::new(s.uuid, SelectedKind::SymbolRefField),
                SelectedItem::new(s.uuid, SelectedKind::Symbol),
            ]
        })
        .collect();
    let boxes = items.boxes(&tie_items);
    boxes
        .chunks(2)
        .zip(ties)
        .filter_map(|(pair, symbol)| {
            let em = designator_em(symbol);
            let left = match pair {
                [Some(field), _] => {
                    let middle = (field.min_y + field.max_y) as f32 * 0.5;
                    [
                        field.max_x as f32 + GAP_EM * em,
                        middle + RISE_EM * em * 0.5,
                    ]
                }
                [None, Some(body)] => [body.min_x as f32, body.min_y as f32 - GAP_EM * em],
                _ => return None,
            };
            Some(TieMark { left, em })
        })
        .collect()
}

/// The bridge of `mark`: the arc's pieces and the two dots, sized by its
/// designator's text height. World y grows downward, so the arc rises
/// toward smaller y.
pub(crate) fn bridge(mark: TieMark, color: [f32; 4]) -> OverlayInputs {
    let TieMark { left, em } = mark;
    let (span, rise) = (SPAN_EM * em, RISE_EM * em);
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
            width_mm: STROKE_EM * em,
            color,
        });
    }
    let radius = DOT_EM * em;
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

/// Draw the bridge of every net-tie part of `snapshot` in `accent`.
pub fn draw_net_tie_marks(
    frame: &mut canvas::Frame,
    items: &ItemBoxes<'_>,
    transform: &ScreenTransform,
    colors: &CanvasColors,
    accent: iced::Color,
) {
    if !has_net_tie(items.snapshot()) {
        return;
    }
    let color = to_rgba(accent);
    let mut overlays = OverlayInputs::default();
    for mark in net_tie_anchors_in(items) {
        let one = bridge(mark, color);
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
        let anchors = net_tie_anchors(&sheet(), &Designators::new(), Default::default());
        assert_eq!(anchors.len(), 1, "R1 only: R2 is ordinary, #PWR1 a port");
    }

    #[test]
    fn a_tie_without_a_drawn_designator_carries_it_above_its_body() {
        let snapshot = sheet();
        let anchors = net_tie_anchors(&snapshot, &Designators::new(), Default::default());
        let body = symbol_bounds(&snapshot, &snapshot.symbols[0]);
        let em = signex_types::schematic::SCHEMATIC_TEXT_MM as f32;
        let left = [body.min_x as f32, body.min_y as f32 - GAP_EM * em];
        assert_eq!(anchors, [TieMark { left, em }]);
    }

    #[test]
    fn the_bridge_is_an_arc_between_two_dots_rising_above_them() {
        let em = 1.27;
        let colour = [0.1, 0.2, 0.9, 1.0];
        let marks = bridge(
            TieMark {
                left: [10.0, 20.0],
                em,
            },
            colour,
        );
        assert_eq!(marks.preview_lines.len(), ARC_STEPS);
        assert_eq!(marks.ghost_polygons.len(), 2, "the two dots");
        let first = &marks.preview_lines[0];
        let last = &marks.preview_lines[ARC_STEPS - 1];
        let span = SPAN_EM * em;
        assert!((first.p0[0] - 10.0).abs() < 1e-4 && (first.p0[1] - 20.0).abs() < 1e-4);
        assert!((last.p1[0] - (10.0 + span)).abs() < 1e-4);
        let top = marks
            .preview_lines
            .iter()
            .map(|l| l.p0[1])
            .fold(f32::MAX, f32::min);
        let rise = RISE_EM * em;
        assert!(
            (20.0 - top - rise).abs() < rise * 0.05,
            "peaks `rise` above"
        );
        assert!(marks.preview_lines.iter().all(|l| l.color == colour));
        assert!(marks.ghost_polygons.iter().all(|p| p.fill_color == colour));
    }

    /// #3460: the bridge is sized by the designator's text height, not the
    /// screen, so it zooms with the sheet and follows a larger designator.
    #[test]
    fn the_bridge_scales_with_the_designator_text() {
        let span = |em: f32| {
            let marks = bridge(
                TieMark {
                    left: [0.0, 0.0],
                    em,
                },
                [1.0; 4],
            );
            marks.preview_lines[ARC_STEPS - 1].p1[0]
        };
        assert!((span(1.27) - SPAN_EM * 1.27).abs() < 1e-4);
        assert!((span(2.54) - 2.0 * span(1.27)).abs() < 1e-4);

        let mut snapshot = sheet();
        snapshot.symbols[0].ref_text = Some(signex_types::schematic::TextProp {
            position: Point::new(0.0, -2.54),
            rotation: 0.0,
            font_size: 2.54,
            font_family: None,
            style: Default::default(),
            justify_h: Default::default(),
            justify_v: Default::default(),
            hidden: true,
        });
        let anchors = net_tie_anchors(&snapshot, &Designators::new(), Default::default());
        assert_eq!(anchors.iter().map(|m| m.em).collect::<Vec<_>>(), [2.54]);
    }

    /// #3460: the end dots are wider than the arc's stroke, so they show
    /// past it.
    #[test]
    fn the_dots_show_past_the_stroke() {
        let marks = bridge(
            TieMark {
                left: [0.0, 0.0],
                em: 1.27,
            },
            [1.0; 4],
        );
        let stroke = marks.preview_lines[0].width_mm;
        for dot in &marks.ghost_polygons {
            let xs = dot.vertices.iter().map(|v| v[0]);
            let width = xs.clone().fold(f32::MIN, f32::max) - xs.fold(f32::MAX, f32::min);
            assert!(width > 2.0 * stroke, "dot {width} vs stroke {stroke}");
        }
    }
}

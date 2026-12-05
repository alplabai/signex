//! Editor-side wrappers for the shared content layers (see
//! [`super::layers`]) plus the Array source-pad "+N" badges. Drawn above
//! the backdrop and below the interaction ghosts / overlays.

use iced::widget::canvas::{self, Path, Stroke};
use iced::{Color, Point};

use super::super::{FootprintCanvas, FootprintCanvasState};
use super::graphite::board_ink;
use super::layers::{
    LayerGraphicsView, LayerInput, draw_courtyard, draw_layer_graphics, draw_pads, draw_silk,
};
use super::pad::PadLabels;
use super::silk::draw_silk_graphics;
use crate::library::editor::footprint::layers::FpLayer;

impl FootprintCanvas<'_> {
    /// The read-only view of the model the shared content layers draw.
    fn layer_input(&self) -> LayerInput<'_> {
        LayerInput {
            pads: &self.content.pads,
            silk_f: self.silk_f,
            silk_b: self.silk_b,
            visibility: self.state.layer_visibility,
            courtyard_outline: self.state.courtyard_outline(self.content),
            courtyard_rect: self.content.courtyard_mm,
            selected_pad: self.state.selected_pad,
            selected_pads_extra: &self.state.selected_pads_extra,
            selected_silk_f: self.state.selected_silk_f,
            pad_labels: PadLabels::Editor,
            palette: super::super::super::layers::LayerPalette::Editor,
        }
    }

    /// The graphics on other board layers (#3133), then silk-front +
    /// silk-back graphics.
    pub(in crate::library::editor::footprint::canvas) fn draw_silk_layers(
        &self,
        frame: &mut canvas::Frame,
        cstate: &FootprintCanvasState,
    ) {
        let input = self.layer_input();
        let view = LayerGraphicsView {
            hidden: &self.state.hidden_layer_ids,
            selected: &self.state.selected_layer_graphics,
        };
        draw_layer_graphics(frame, cstate, self.layer_graphics, view, input.palette);
        draw_silk(frame, cstate, &input);
        if input.visibility.get(FpLayer::FSilks) {
            draw_silk_graphics(
                frame,
                cstate,
                self.generated_silk,
                FpLayer::FSilks,
                None,
                input.palette,
            );
        }
    }

    /// Courtyard outline (or bbox fallback).
    pub(in crate::library::editor::footprint::canvas) fn draw_courtyard(
        &self,
        frame: &mut canvas::Frame,
        cstate: &FootprintCanvasState,
    ) {
        draw_courtyard(frame, cstate, &self.layer_input());
    }

    /// Pads, on top of the other content layers.
    pub(in crate::library::editor::footprint::canvas) fn draw_pads_layer(
        &self,
        frame: &mut canvas::Frame,
        cstate: &FootprintCanvasState,
    ) {
        draw_pads(frame, cstate, &self.layer_input());
    }

    /// A small dot at the top-right corner of each pad whose pattern instance
    /// holds an override of its pattern (mockup row 221), whatever pattern
    /// places it (#3279): see [`override_dot_places`].
    pub(in crate::library::editor::footprint::canvas) fn draw_override_dots(
        &self,
        frame: &mut canvas::Frame,
        cstate: &FootprintCanvasState,
    ) {
        let (Some(sketch), Some(solve)) = (self.sketch, self.content.last_solve.as_ref()) else {
            return;
        };
        if sketch.pad_overrides.is_empty() || cstate.scale < 12.0 {
            return;
        }
        let ink = board_ink();
        for at in override_dot_places(sketch, solve) {
            let Some(pad) = self.content.pads.iter().find(|p| {
                (p.position_mm.0 - at.0).abs() < 1e-6 && (p.position_mm.1 - at.1).abs() < 1e-6
            }) else {
                continue;
            };
            if !self.state.layer_visibility.get(pad.primary_layer()) {
                continue;
            }
            let (_, _, x1, y1) = pad.rotated_aabb_mm();
            let corner = cstate.world_to_screen((x1, y1));
            let dot = Path::circle(Point::new(corner.x + 3.0, corner.y - 3.0), 3.5);
            frame.fill(&dot, ink.pad_marker_fill);
            frame.stroke(
                &dot,
                Stroke::default()
                    .with_width(1.0)
                    .with_color(ink.pad_marker_edge),
            );
        }
    }

    /// v0.25 — Array source-pad indicator: a "+N" badge at the
    /// top-right of a pad that is the `source` of an Array, showing the
    /// replica count.
    pub(in crate::library::editor::footprint::canvas) fn draw_array_badges(
        &self,
        frame: &mut canvas::Frame,
        cstate: &FootprintCanvasState,
    ) {
        if let Some(sketch) = self.sketch {
            let array_source_counts: std::collections::HashMap<
                signex_sketch::id::SketchEntityId,
                usize,
            > = sketch
                .arrays
                .iter()
                .filter_map(|a| {
                    use signex_sketch::array::ArrayKind;
                    let (source, count) = match &a.kind {
                        ArrayKind::Linear {
                            source, count_expr, ..
                        } => (*source, count_expr.trim().parse::<usize>().unwrap_or(0)),
                        ArrayKind::Grid {
                            source,
                            nx_expr,
                            ny_expr,
                            ..
                        } => {
                            let nx = nx_expr.trim().parse::<usize>().unwrap_or(0);
                            let ny = ny_expr.trim().parse::<usize>().unwrap_or(0);
                            (*source, nx * ny)
                        }
                        ArrayKind::Polar {
                            source, count_expr, ..
                        } => (*source, count_expr.trim().parse::<usize>().unwrap_or(0)),
                    };
                    if count > 0 {
                        Some((source, count))
                    } else {
                        None
                    }
                })
                .fold(std::collections::HashMap::new(), |mut acc, (id, count)| {
                    *acc.entry(id).or_insert(0) += count;
                    acc
                });

            if !array_source_counts.is_empty() && cstate.scale >= 12.0 {
                let ink = board_ink();
                for pad in self.content.pads.iter() {
                    let Some(entity_id) = pad.sketch_entity_id else {
                        continue;
                    };
                    let Some(replica_count) = array_source_counts.get(&entity_id) else {
                        continue;
                    };
                    if !self.state.layer_visibility.get(pad.primary_layer()) {
                        continue;
                    }
                    let (_, _, x1, y1) = pad.rotated_aabb_mm();
                    let p1 = cstate.world_to_screen((x1, y1));
                    // Badge: 22×12 px rounded rect, accent fill, white
                    // "+N" text, positioned above + right of the bbox.
                    let badge_w: f32 = 22.0;
                    let badge_h: f32 = 12.0;
                    let bx = p1.x + 4.0;
                    let by = p1.y - 6.0 - badge_h;
                    let badge_rect =
                        Path::rectangle(Point::new(bx, by), iced::Size::new(badge_w, badge_h));
                    // Altium-orange accent fill.
                    frame.fill(&badge_rect, ink.replica_badge_fill);
                    frame.stroke(
                        &badge_rect,
                        Stroke::default()
                            .with_width(0.8)
                            .with_color(ink.replica_badge_edge),
                    );
                    frame.fill_text(canvas::Text {
                        content: format!("+{replica_count}"),
                        position: Point::new(bx + badge_w / 2.0, by + 1.0),
                        color: Color::WHITE,
                        size: 9.5.into(),
                        align_x: iced::alignment::Horizontal::Center.into(),
                        align_y: iced::alignment::Vertical::Top,
                        ..canvas::Text::default()
                    });
                }
            }
        }
    }
}

/// Where (mm) each pad whose pattern instance holds an override bakes, so
/// it carries the override dot: a plain array's instance, a pattern of a
/// pattern's and a mirror's alike (#3279). An override whose instance no
/// longer bakes (its pattern shrank or went) has no place. Each pattern
/// that holds an override is walked once per redraw.
pub(super) fn override_dot_places(
    sketch: &signex_sketch::sketch::SketchData,
    solve: &signex_sketch::solver::FullSolveOutput,
) -> Vec<(f64, f64)> {
    let keys: Vec<_> = sketch
        .pad_overrides
        .iter()
        .map(|held| (held.array, held.i, held.j))
        .collect();
    signex_bake::instance_positions(sketch, solve, &keys)
}

//! The cross-probe marks on a timing diagram's lanes (#3522 W6, mockup
//! #m231 states "Hover the SCK lane" and "SCK net selected"): a lane whose
//! net is highlighted or selected gets an accent halo and the diagram's
//! other named lanes are dimmed with the paper; the lane under the pointer
//! gets a lighter wash. Drawn over the drawing the canvas already has, on
//! the bands the drawing laid out: a mark never draws the diagram again.

use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;
use signex_output::timing::{TimingDrawing, TimingLaneBand, TimingPlacement};

use super::super::*;
use super::timing::{rgba, to_screen};
use crate::app::timing::SheetTimings;

/// The halo's line, screen px.
const HALO_LINE_PX: f32 = 2.0;
/// How strongly a lit or hovered lane is washed with the accent.
const WASH_ALPHA: f32 = 0.14;
/// How strongly the lanes that are not lit are dimmed with the paper.
const DIM_ALPHA: f32 = 0.6;

/// Where a mark lands: the camera, the canvas bounds, the diagram's map.
pub(super) type At<'a> = (&'a Camera, Rectangle, &'a TimingPlacement);

/// The marks of the diagram `id` of this canvas' sheet, drawn as `drawn`.
pub(super) fn paint_lane_marks<R: GeometryRenderer>(
    frame: &mut canvas::Frame<R>,
    at: At<'_>,
    drawn: &TimingDrawing,
    timings: SheetTimings<'_>,
    id: uuid::Uuid,
) {
    let Some(palette) = timings.palette() else {
        return;
    };
    let lit = timings.lit(id);
    let hovered = timings.hovered(id);
    if lit.is_empty() && hovered.is_none() {
        return;
    }
    let accent = rgba(palette.accent);
    let wash = Color {
        a: WASH_ALPHA,
        // The lane cross-probe is the schematic canvas net highlight (#3245
        // ruling 2 keeps that copper), not a selected row or chip.
        // ast-grep-ignore: no-copper-wash
        ..accent
    };
    let dim = Color {
        a: DIM_ALPHA,
        ..rgba(palette.paper)
    };
    for lane in drawn.lanes.iter().filter(|l| !l.name.trim().is_empty()) {
        let band = band_path(at, lane);
        if lit.contains(&lane.index) {
            frame.fill(&band, wash);
            let halo = canvas::Stroke::default()
                .with_color(accent)
                .with_width(HALO_LINE_PX);
            frame.stroke(&band, halo);
        } else if hovered == Some(lane.index) {
            frame.fill(&band, wash);
        } else if !lit.is_empty() {
            frame.fill(&band, dim);
        }
    }
}

/// The band of `lane` on screen, turned with its diagram.
fn band_path(at: At<'_>, lane: &TimingLaneBand) -> canvas::Path {
    let (cam, bounds, placement) = at;
    let [x, y, w, h] = lane.band;
    let corners = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
        .map(|p| to_screen(cam, bounds, placement, p));
    canvas::Path::new(|b| {
        b.move_to(corners[0]);
        for corner in &corners[1..] {
            b.line_to(*corner);
        }
        b.close();
    })
}

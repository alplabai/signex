//! The refused outline's gap on the canvas (mockup row 110): a dashed ring
//! in the error colour around the place the profile is open, while the
//! refusal toast shows and the gap is still there.

use iced::widget::canvas::{self, LineDash, Path, Stroke};
use iced::{Color, Point};

use super::super::super::FootprintCanvasState;
use crate::library::editor::footprint::state::sketch_overlay::RefusalGapMarker;
use crate::library::editor::footprint::state::{FootprintContent, FootprintEditorState};
use crate::styles::TypeScale;

const TS: TypeScale = TypeScale::DEFAULT;
/// Least ring radius, against the caption size.
const MIN_RING_EM: f32 = 1.5;
/// Room between the gap's ends and the ring, px.
const RING_PAD_PX: f32 = 6.0;
const STROKE_EM: f32 = 0.15;
const DASHES: &[f32] = &[4.0, 3.0];
/// How far a still-open end may sit from the gap's place and count as it, mm.
const SAME_PLACE_MM: f64 = 0.05;

/// The ring's radius in px: wide enough to take both ends of a gap `gap_px`
/// across, never under the least.
pub(super) fn ring_radius_px(gap_px: Option<f32>) -> f32 {
    let least = TS.caption * MIN_RING_EM;
    gap_px.map_or(least, |gap| (gap / 2.0 + RING_PAD_PX).max(least))
}

/// Whether `open_ends` (mm) still has an end at the marker's place: once
/// the gap is closed the marker goes.
pub(super) fn gap_is_open(
    marker: &RefusalGapMarker,
    open_ends: impl IntoIterator<Item = (f64, f64)>,
) -> bool {
    open_ends.into_iter().any(|(x, y)| {
        (x - marker.at.0).abs() <= SAME_PLACE_MM && (y - marker.at.1).abs() <= SAME_PLACE_MM
    })
}

pub(in crate::library::editor::footprint::canvas::draw) fn draw_refusal_gap(
    frame: &mut canvas::Frame,
    cstate: &FootprintCanvasState,
    sketch: &signex_sketch::SketchData,
    state: &FootprintEditorState,
    content: &FootprintContent,
    colour: Color,
) {
    let Some(marker) = state.sketch_overlay.refusal_gap.as_ref() else {
        return;
    };
    let open = state
        .failure_marks(content, sketch)
        .into_iter()
        .map(|mark| mark.at);
    if !gap_is_open(marker, open) {
        return;
    }
    let gap_px = marker.gap_mm.map(|gap| gap as f32 * cstate.scale);
    let at: Point = cstate.world_to_screen(marker.at);
    let stroke = Stroke {
        line_dash: LineDash {
            segments: DASHES,
            offset: 0,
        },
        ..Stroke::default()
            .with_width(TS.caption * STROKE_EM)
            .with_color(colour)
    };
    frame.stroke(&Path::circle(at, ring_radius_px(gap_px)), stroke);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marker(at: (f64, f64)) -> RefusalGapMarker {
        RefusalGapMarker { at, gap_mm: None }
    }

    #[test]
    fn the_ring_takes_a_wide_gap_and_never_shrinks_under_the_least() {
        let least = ring_radius_px(None);
        assert_eq!(ring_radius_px(Some(2.0)), least, "a small gap");
        let wide = ring_radius_px(Some(200.0));
        assert_eq!(wide, 100.0 + RING_PAD_PX);
        assert!(wide > least);
    }

    #[test]
    fn the_marker_goes_once_no_open_end_is_at_its_place() {
        let marker = marker((5.0, 5.0));
        assert!(gap_is_open(&marker, [(0.0, 0.0), (5.01, 4.99)]));
        assert!(!gap_is_open(&marker, [(0.0, 0.0), (6.0, 5.0)]));
        assert!(!gap_is_open(&marker, []));
    }
}

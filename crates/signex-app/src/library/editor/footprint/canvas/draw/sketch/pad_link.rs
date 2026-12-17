//! The driving-profile highlight of the pad link (mockup row 192): after an
//! Edit in Sketch, or with a pad's entity selected, the entity, its profile
//! and the outline of the pad it drives in the selection colour, with a
//! soft halo so it reads over the selection stroke itself; the pattern
//! instance the focus came from is outlined dashed. The source pad also
//! gets four corner dots (visual only) and a "drives pad N" label at its
//! upper left.

use crate::library::editor::footprint::state::FootprintContent;
use iced::widget::canvas::{self, Path, Stroke};
use iced::{Color, Point};
use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;

use crate::library::editor::footprint::canvas::FootprintCanvasState;
use crate::library::editor::footprint::state::pad_link::driving_profile;
use crate::library::editor::footprint::state::{FootprintEditorState, PadLinkOutline};

use super::selection;

/// The wide soft stroke under a highlighted path.
fn halo() -> Color {
    Color {
        a: 0.30,
        ..selection()
    }
}
const STROKE_PX: f32 = 2.5;
const HALO_PX: f32 = 7.0;
const POINT_RING_PX: f32 = 6.0;
/// Dash of the outlined pattern instance, in px.
const INSTANCE_DASH: [f32; 2] = [5.0, 3.0];
/// Radius of a corner dot of the source pad, in px.
const HANDLE_RADIUS_PX: f32 = 2.6;
const LABEL_TEXT_PX: f32 = 11.0;
/// Gap between the label and the pad's upper-left corner, in px.
const LABEL_GAP_PX: f32 = 6.0;

/// The corner dots of the pad link (mockup row 192, visual only): the four
/// corners of the source outline; the instance has none.
fn handle_points(outlines: &[PadLinkOutline]) -> Vec<(f64, f64)> {
    outlines
        .iter()
        .filter(|outline| !outline.is_instance)
        .flat_map(|outline| outline.corners)
        .collect()
}

/// Where the label sits: left-aligned, just above the upper-left of the
/// source outline's screen bounds, clear of the pad and the entity in it.
fn label_anchor(screen_corners: [Point; 4]) -> Point {
    let left = screen_corners.iter().map(|p| p.x).fold(f32::MAX, f32::min);
    let top = screen_corners.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    Point::new(left, top - LABEL_GAP_PX)
}

pub(in crate::library::editor::footprint::canvas::draw) fn draw_pad_link_profile(
    frame: &mut canvas::Frame,
    cstate: &FootprintCanvasState,
    sketch: &signex_sketch::SketchData,
    state: &FootprintEditorState,
    content: &FootprintContent,
) {
    let Some((entity, outlines)) = state.pad_link_highlight(content) else {
        return;
    };
    // The profile is the source's, also when the focus is one of its instances.
    let corners = state
        .pad_driven_by(content, entity)
        .and_then(|idx| content.pads.get(idx))
        .and_then(|pad| pad.corner_entity_ids);
    for outline in &outlines {
        let path = outline_path(cstate, outline.corners);
        if outline.is_instance {
            stroke_instance(frame, &path);
        } else {
            paint(frame, &path);
        }
    }
    let pos = |id: SketchEntityId| point_xy(content, sketch, id);
    for id in driving_profile(sketch, entity, corners) {
        let path = sketch
            .entities
            .iter()
            .find(|e| e.id == id)
            .and_then(|e| entity_path(cstate, &e.kind, id, pos));
        if let Some(path) = path {
            paint(frame, &path);
        }
    }
    for corner in handle_points(&outlines) {
        let dot = Path::circle(cstate.world_to_screen(corner), HANDLE_RADIUS_PX);
        frame.fill(&dot, selection());
    }
    let label = state.canvas_text.pad_link_label.as_str();
    if let Some(source) = outlines.iter().find(|o| !o.is_instance)
        && !label.is_empty()
    {
        frame.fill_text(canvas::Text {
            content: label.to_string(),
            position: label_anchor(source.corners.map(|c| cstate.world_to_screen(c))),
            color: selection(),
            size: LABEL_TEXT_PX.into(),
            align_y: iced::alignment::Vertical::Bottom,
            ..canvas::Text::default()
        });
    }
}

/// The halo and selection stroke of a highlighted path.
fn paint(frame: &mut canvas::Frame, path: &Path) {
    frame.stroke(
        path,
        Stroke::default().with_width(HALO_PX).with_color(halo()),
    );
    frame.stroke(
        path,
        Stroke::default()
            .with_width(STROKE_PX)
            .with_color(selection()),
    );
}

/// Where point `id` lies: from the last solve, else its stored place.
fn point_xy(
    content: &FootprintContent,
    sketch: &signex_sketch::SketchData,
    id: SketchEntityId,
) -> Option<(f64, f64)> {
    if let Some(solve) = content.last_solve.as_ref()
        && let Some(p) = signex_sketch::solver::state::point_xy(
            id,
            &solve.result.state,
            &solve.result.index,
            sketch,
        )
    {
        return Some(p);
    }
    sketch
        .entities
        .iter()
        .find(|e| e.id == id)
        .and_then(|e| match e.kind {
            EntityKind::Point { x, y } => Some((x, y)),
            _ => None,
        })
}

/// The screen path of profile entity `id` of `kind`; `None` while one of
/// its points has no place.
fn entity_path(
    cstate: &FootprintCanvasState,
    kind: &EntityKind,
    id: SketchEntityId,
    pos: impl Fn(SketchEntityId) -> Option<(f64, f64)>,
) -> Option<Path> {
    let screen = |id| pos(id).map(|p| cstate.world_to_screen(p));
    match *kind {
        EntityKind::Point { .. } => Some(Path::circle(screen(id)?, POINT_RING_PX)),
        EntityKind::Line { start, end } => Some(Path::line(screen(start)?, screen(end)?)),
        EntityKind::Circle { center, radius } => {
            Some(Path::circle(screen(center)?, radius as f32 * cstate.scale))
        }
        EntityKind::Arc {
            center,
            start,
            end,
            sweep_ccw,
        } => Some(arc_path(
            cstate,
            pos(center)?,
            pos(start)?,
            pos(end)?,
            sweep_ccw,
        )),
    }
}

/// A pad outline through its four corners, in screen space.
fn outline_path(cstate: &FootprintCanvasState, corners: [(f64, f64); 4]) -> Path {
    Path::new(|builder| {
        builder.move_to(cstate.world_to_screen(corners[0]));
        for corner in &corners[1..] {
            builder.line_to(cstate.world_to_screen(*corner));
        }
        builder.close();
    })
}

/// The pattern instance the focus came from, outlined dashed (mockup row 192).
fn stroke_instance(frame: &mut canvas::Frame, outline: &Path) {
    frame.stroke(
        outline,
        Stroke {
            line_dash: canvas::LineDash {
                segments: &INSTANCE_DASH,
                offset: 0,
            },
            ..Stroke::default()
                .with_width(STROKE_PX)
                .with_color(selection())
        },
    );
}

/// An arc from `s` to `e` about `c` as a 16-segment polyline, the way the
/// entity overlay draws arcs.
fn arc_path(
    cstate: &FootprintCanvasState,
    c: (f64, f64),
    s: (f64, f64),
    e: (f64, f64),
    sweep_ccw: bool,
) -> Path {
    use std::f64::consts::TAU;
    let r = ((s.0 - c.0).powi(2) + (s.1 - c.1).powi(2)).sqrt();
    let a0 = (s.1 - c.1).atan2(s.0 - c.0);
    let mut delta = (e.1 - c.1).atan2(e.0 - c.0) - a0;
    if sweep_ccw {
        delta = delta.rem_euclid(TAU);
    } else {
        delta = -(-delta).rem_euclid(TAU);
    }
    const SEGMENTS: u32 = 16;
    Path::new(|builder| {
        builder.move_to(cstate.world_to_screen(s));
        for i in 1..=SEGMENTS {
            let a = a0 + delta * f64::from(i) / f64::from(SEGMENTS);
            builder.line_to(cstate.world_to_screen((c.0 + r * a.cos(), c.1 + r * a.sin())));
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline(is_instance: bool) -> PadLinkOutline {
        PadLinkOutline {
            corners: [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
            is_instance,
        }
    }

    /// Mockup row 192: the source pad gets its four corner dots and the
    /// pattern instance none.
    #[test]
    fn the_source_gets_four_handles_and_an_instance_none() {
        assert_eq!(handle_points(&[outline(false)]), outline(false).corners);
        assert!(handle_points(&[outline(true)]).is_empty());
        assert_eq!(handle_points(&[outline(false), outline(true)]).len(), 4);
    }

    #[test]
    fn the_label_sits_above_the_upper_left_of_the_pad() {
        let corners = [
            Point::new(40.0, 30.0),
            Point::new(80.0, 30.0),
            Point::new(80.0, 50.0),
            Point::new(40.0, 50.0),
        ];
        let at = label_anchor(corners);
        assert_eq!((at.x, at.y), (40.0, 30.0 - LABEL_GAP_PX));
    }
}

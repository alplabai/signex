//! A board as a command client reads it: every board point in the edit
//! frame, mm from the board origin with Y up ([`BoardOrigin::to_user`]),
//! the frame `set_footprint_position`, the route commands and
//! `measure_board` take (#4098). Only answers use it; the file and the
//! model keep their stored points. Not moved: a footprint's own pads and
//! drawings, every angle, `options` (`origin.at`, `guides[].at`,
//! `grids[].origin`), a dimension's `offset` side and `text_at`, and the
//! parametric `sketch.sketch`. The full list: `docs/CLI.md`, "Board
//! coordinates".

use crate::pcb::{PcbBoard, Point, RoomOutline};
use crate::pcb_free::FreePrimitives;
use crate::pcb_origin::BoardOrigin;
use crate::pcb_sketch::BoardSketch;

/// A copy of `board` with every board point in the edit frame, but what
/// the module notes leave as stored.
pub fn board_in_edit_frame(board: &PcbBoard) -> PcbBoard {
    // Every field by name, with no `..`: a new field does not compile until
    // its points are moved below or it is listed with those that have none.
    let PcbBoard {
        // Moved to the edit frame below.
        outline: _,
        footprints: _,
        segments: _,
        vias: _,
        zones: _,
        graphics: _,
        texts: _,
        free: _,
        sketch: _,
        rooms: _,
        // No board points, or left as stored (`options`, see the module notes).
        uuid: _,
        version: _,
        generator: _,
        thickness: _,
        layers: _,
        setup: _,
        nets: _,
        options: _,
        stackup: _,
        unknown: _,
    } = board;
    let origin = board.options.origin;
    let to = |p: &mut Point| *p = origin.to_user(*p);
    let mut out = board.clone();
    out.outline.iter_mut().for_each(to);
    for fp in &mut out.footprints {
        to(&mut fp.position);
    }
    for track in &mut out.segments {
        to(&mut track.start);
        to(&mut track.end);
    }
    for via in &mut out.vias {
        to(&mut via.position);
    }
    for zone in &mut out.zones {
        zone.outline.iter_mut().for_each(to);
        zone.holes.iter_mut().flatten().for_each(to);
        zone.source_fill_points_mut().for_each(to);
    }
    for graphic in &mut out.graphics {
        for p in [&mut graphic.start, &mut graphic.end, &mut graphic.center] {
            p.iter_mut().for_each(to);
        }
        graphic.points.iter_mut().for_each(to);
    }
    for text in &mut out.texts {
        to(&mut text.position);
    }
    free_in_edit_frame(&mut out, origin);
    sketch_in_edit_frame(&mut out, origin);
    for room in &mut out.rooms {
        room.outline = room_outline_in_edit_frame(&room.outline, origin);
    }
    out
}

/// The free arcs, pads and dimensions of `board` moved to the edit frame.
fn free_in_edit_frame(board: &mut PcbBoard, origin: BoardOrigin) {
    // Every field by name, as in `board_in_edit_frame`.
    let FreePrimitives {
        arcs: _,
        pads: _,
        dimensions: _,
    } = &board.free;
    let to = |p: &mut Point| *p = origin.to_user(*p);
    for arc in &mut board.free.arcs {
        to(&mut arc.start);
        to(&mut arc.mid);
        to(&mut arc.end);
    }
    for pad in &mut board.free.pads {
        to(&mut pad.position);
    }
    for dimension in &mut board.free.dimensions {
        dimension.map_points(|p| origin.to_user(p));
    }
}

/// What the board sketch baked (keepouts, cutouts, holes, V-scores) moved
/// to the edit frame; the sketch itself is left as stored.
fn sketch_in_edit_frame(board: &mut PcbBoard, origin: BoardOrigin) {
    let Some(sketch) = board.sketch.as_mut() else {
        return;
    };
    // Every field by name, as in `board_in_edit_frame`; `sketch` (the
    // parametric sketch) stays as stored.
    let BoardSketch {
        sketch: _,
        keepouts: _,
        cutouts: _,
        holes: _,
        v_scores: _,
    } = &*sketch;
    let to = |p: &mut Point| *p = origin.to_user(*p);
    for keepout in &mut sketch.keepouts {
        keepout.boundary.iter_mut().for_each(to);
    }
    for cutout in &mut sketch.cutouts {
        cutout.boundary.iter_mut().for_each(to);
    }
    for hole in &mut sketch.holes {
        to(&mut hole.position);
    }
    for score in &mut sketch.v_scores {
        to(&mut score.from);
        to(&mut score.to);
    }
}

/// A room outline in the edit frame: a rectangle keeps its least corner
/// and size, which in a Y-up frame is its stored lower edge.
fn room_outline_in_edit_frame(outline: &RoomOutline, origin: BoardOrigin) -> RoomOutline {
    match outline {
        RoomOutline::Rect {
            x_mm,
            y_mm,
            w_mm,
            h_mm,
        } => {
            let least = origin.to_user(Point::new(*x_mm, y_mm + h_mm));
            RoomOutline::Rect {
                x_mm: least.x,
                y_mm: least.y,
                w_mm: *w_mm,
                h_mm: *h_mm,
            }
        }
        RoomOutline::Polygon(corners) => {
            RoomOutline::Polygon(corners.iter().map(|p| origin.to_user(*p)).collect())
        }
    }
}

#[cfg(test)]
#[path = "pcb_edit_frame_tests.rs"]
mod tests;

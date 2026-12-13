//! #2932, mockup row 188: the footprint sketch canvas as the headless
//! capture draws it ([`crate::layout_probe::Capture`]), with the camera its
//! first event places and the pointer where a move leaves it. Constraint
//! glyphs show on a sketch that has constraints with no tool armed, and the
//! cyan snap glyph shows at the cursor while a placement tool is armed.

use std::path::PathBuf;

use iced::{Point, Rectangle, Size};
use signex_library::{Footprint, FootprintFile};
use signex_sketch::SketchData;
use signex_sketch::constraint::{Constraint, ConstraintKind};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::{ConstraintId, SketchEntityId};
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};

use super::footprint::view_footprint_canvas;
use crate::app::FootprintDocument;
use crate::layout_probe::Capture;
use crate::library::editor::footprint::canvas::{GlyphFace, sketch_glyphs};
use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit;
use crate::library::editor::footprint::sketch_mode::SketchEdit;
use crate::library::editor::footprint::state::SketchTool;
use crate::library::editor::footprint::{
    EditorMode, FootprintCanvasState, apply_footprint_primitive_edit, graphite_look_for,
};
use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};

const WINDOW: Size = Size::new(800.0, 600.0);

/// A footprint tab's editor in sketch mode on `sketch`, solved, with
/// `tool` armed through the update the Active Bar sends.
fn sketching(sketch: SketchData, tool: SketchTool) -> FootprintDocument {
    let mut fp = Footprint::empty("CAPTURE");
    fp.sketch = Some(sketch);
    let path = PathBuf::from("sketch-capture.snxfpt");
    let mut editor = FootprintDocument::new(path, FootprintFile::from_footprint(fp));
    editor.gui.state.mode = EditorMode::Sketch;
    editor.with_parts(|state, content, primitive| {
        apply_sketch_edit(state, content, primitive, SketchEdit::ForceRebuild).expect("solvable");
    });
    apply_footprint_primitive_edit(&mut editor, FootprintEditorMsg::SketchSetTool(tool));
    assert_eq!(editor.gui.state.active_tool, tool);
    editor
}

/// The canvas as the footprint tab and the board sketch draw it, laid out
/// in [`WINDOW`] with its camera placed by the first redraw; that camera.
fn capture<'a>(
    editor: &'a FootprintDocument,
    tokens: &'a ThemeTokens,
) -> (Capture<'a, LibraryMessage>, FootprintCanvasState) {
    let look = graphite_look_for(tokens);
    let canvas = view_footprint_canvas(editor, tokens, (look.bg, look.dot), None, true);
    let mut capture = Capture::new(canvas, WINDOW);
    let published = capture.redraw();
    let camera = published
        .iter()
        .find_map(|message| match message {
            LibraryMessage::PrimitiveEditorEvent {
                msg:
                    PrimitiveEdit::Footprint(FootprintEditorMsg::ViewScaleChanged {
                        px_per_mm,
                        offset_px,
                    }),
                ..
            } => Some(FootprintCanvasState::with_view(
                *px_per_mm,
                Point::new(offset_px[0], offset_px[1]),
            )),
            _ => None,
        })
        .expect("the first event places the camera");
    (capture, camera)
}

/// The RGBA pixel at `(x, y)` of a [`WINDOW`] capture, if inside it.
fn pixel(pixels: &[u8], x: i64, y: i64) -> Option<[u8; 4]> {
    let (w, h) = (WINDOW.width as i64, WINDOW.height as i64);
    if !(0..w).contains(&x) || !(0..h).contains(&y) {
        return None;
    }
    let at = usize::try_from((y * w + x) * 4).ok()?;
    pixels.get(at..at + 4).map(|p| [p[0], p[1], p[2], p[3]])
}

/// The pixel places inside `rect`, clipped to [`WINDOW`].
fn places(rect: Rectangle) -> Vec<(i64, i64)> {
    let x0 = rect.x.floor() as i64;
    let y0 = rect.y.floor() as i64;
    let x1 = (rect.x + rect.width).ceil() as i64;
    let y1 = (rect.y + rect.height).ceil() as i64;
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| x >= 0 && y >= 0)
        .filter(|&(x, y)| x < WINDOW.width as i64 && y < WINDOW.height as i64)
        .collect()
}

fn point(data: &mut SketchData, plane: PlaneId, x: f64, y: f64) -> SketchEntityId {
    let id = SketchEntityId::new();
    data.entities
        .push(Entity::new(id, plane, EntityKind::Point { x, y }));
    id
}

/// A free 10 mm line and a point above it; with `horizontal`, the line
/// held horizontal. Every entity is under-constrained either way, so the
/// two draw the geometry in the same ink.
fn line_sketch(horizontal: bool) -> SketchData {
    let plane = PlaneId::new();
    let mut data = SketchData::default();
    data.planes.push(Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    });
    let start = point(&mut data, plane, -5.0, 0.0);
    let end = point(&mut data, plane, 5.0, 0.0);
    point(&mut data, plane, 0.0, 4.0);
    let line = SketchEntityId::new();
    data.entities
        .push(Entity::new(line, plane, EntityKind::Line { start, end }));
    if horizontal {
        data.constraints.push(Constraint {
            id: ConstraintId::new(),
            kind: ConstraintKind::Horizontal { line },
            suppressed: false,
        });
    }
    data
}

/// Mockup row 188: with Select armed, the H glyph of a horizontal line is
/// drawn where the glyph layout places it, over what the same sketch
/// without the constraint draws.
#[test]
fn constraint_glyphs_are_drawn_with_no_tool_armed() {
    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let held = sketching(line_sketch(true), SketchTool::Select);
    let free = sketching(line_sketch(false), SketchTool::Select);
    let (mut held_capture, camera) = capture(&held, &tokens);
    let (mut free_capture, free_camera) = capture(&free, &tokens);
    assert_eq!(
        (camera.scale, camera.offset),
        (free_camera.scale, free_camera.offset),
        "the same entities, the same fit"
    );

    let sketch = held.primitive().sketch.as_ref().expect("a sketch");
    let glyphs = sketch_glyphs(sketch, &held.gui.state, &held.draft.content, &camera);
    let mark = glyphs
        .iter()
        .find(|g| matches!(g.face, GlyphFace::Mark { text: "H", .. }))
        .unwrap_or_else(|| panic!("the H mark is laid out: {glyphs:?}"));

    let held_pixels = held_capture.pixels();
    let free_pixels = free_capture.pixels();
    let inside = places(mark.rect);
    assert!(!inside.is_empty(), "the mark is on screen: {:?}", mark.rect);
    let changed = inside
        .iter()
        .filter(|&&(x, y)| pixel(&held_pixels, x, y) != pixel(&free_pixels, x, y))
        .count();
    // The light H alone covers more than this on the dark ground, whatever
    // the pill's fill.
    assert!(
        changed >= 10,
        "the mark is drawn: {changed} of {} pixels in {:?}",
        inside.len(),
        mark.rect
    );
}

/// The snap glyph's cyan (`draw::sketch::snap`), with room for the edge
/// of its 1.5 px stroke over the dark ground.
fn is_snap_cyan([r, g, b, _]: [u8; 4]) -> bool {
    b >= 140 && i32::from(b) > i32::from(r) + 80 && i32::from(g) > i32::from(r) + 40
}

/// Mockup row 188: with the Line tool armed, the cursor over a sketch point
/// draws the cyan snap glyph there; with Select armed the same move draws
/// none.
#[test]
fn an_armed_placement_tool_draws_the_snap_glyph_at_the_cursor() {
    let plane = PlaneId::new();
    let mut data = SketchData::default();
    data.planes.push(Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    });
    point(&mut data, plane, 0.0, 0.0);
    point(&mut data, plane, 6.0, 4.0);

    let tokens = theme_tokens(ThemeId::GraphiteDark);
    let armed = sketching(data.clone(), SketchTool::Line);
    let idle = sketching(data, SketchTool::Select);
    let (mut armed_capture, camera) = capture(&armed, &tokens);
    let (mut idle_capture, _) = capture(&idle, &tokens);
    let at = camera.world_to_screen((0.0, 0.0));
    assert!(
        Rectangle::with_size(WINDOW).contains(at),
        "the point is on screen: {at:?}"
    );
    let _hover = armed_capture.move_to(at);
    let _hover = idle_capture.move_to(at);
    let armed_pixels = armed_capture.pixels();
    let idle_pixels = idle_capture.pixels();

    let around = Rectangle::new(Point::new(at.x - 12.0, at.y - 12.0), Size::new(24.0, 24.0));
    let glyph = places(around)
        .into_iter()
        .filter_map(|(x, y)| Some((pixel(&armed_pixels, x, y)?, pixel(&idle_pixels, x, y)?)))
        .filter(|&(armed, idle)| armed != idle && is_snap_cyan(armed))
        .count();
    assert!(glyph > 0, "no snap glyph drawn around {at:?}");
}

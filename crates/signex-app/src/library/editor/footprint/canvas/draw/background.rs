//! Backdrop layers: background fill + fine/coarse grid, guide lines and
//! the origin crosshair. Drawn first (bottom of the z-stack). The fill,
//! grid and origin are free functions so the Components-panel preview
//! paints the same backdrop as the editor.

use iced::widget::canvas::{self, Path, Stroke};
use iced::{Color, Point, Rectangle};

use super::super::{FootprintCanvas, FootprintCanvasState};
use super::graphite::{board_ink, board_look, dot_step_px, look_from_bg};
use super::grid::{draw_grid, draw_grid_dots};
use super::grid_marks::{GridPaint, board_grid_paints, grid_paints};
use crate::library::editor::footprint::state::{
    EditorMode, GridDef, GridDisplay as Gd, GuideAxis, SnapOptions,
};
use crate::pcb_canvas::{layer_style, stroke_origin_marker};
use signex_types::pcb_options::BoardGrid;

/// Footprint canvas background: Altium-PCB black regardless of app theme.
pub(crate) const BACKDROP_BG: Color = Color::BLACK;
/// Footprint canvas grid colour (dark navy).
pub(crate) fn backdrop_grid() -> Color {
    board_ink().board_grid
}

/// What the backdrop needs: colours, sketch-mode look and grid options.
#[derive(Clone, Copy)]
pub(crate) struct BackdropLook<'a> {
    pub bg: Color,
    pub grid: Color,
    /// Sketch mode paints the board ground on every theme (decision 7,
    /// Caner 2026-11-20).
    pub sketch: bool,
    pub snap: &'a SnapOptions,
    /// The Grid Manager's grids, first the highest priority; empty paints
    /// the snap options' one grid (the Components-panel preview).
    pub grids: &'a [GridDef],
    /// The model point a board sketch's grids step from; `None` is (0, 0).
    pub grid_origin: Option<(f64, f64)>,
    /// A board sketch's board grids (#2727), drawn over the sketch's own;
    /// empty elsewhere.
    pub board_grids: &'a [BoardGrid],
    /// Whether the grid shows: off when View ▸ Toggle Grid or the status
    /// bar's Grid read-out hid it, so the canvas agrees with "Grid OFF".
    pub grid_shown: bool,
}

/// The grids `look` paints; none while the grid is hidden.
fn shown_grid_paints(look: &BackdropLook<'_>) -> Vec<GridPaint> {
    if !look.grid_shown {
        return Vec::new();
    }
    let mut paints = grid_paints(look.grids, look.snap, look.grid_origin);
    paints.extend(board_grid_paints(look.board_grids));
    paints
}

/// The canvas pixel a grid's lattice is laid from.
fn grid_screen_origin(cam: &FootprintCanvasState, at: (f64, f64)) -> Point {
    if at == (0.0, 0.0) {
        cam.offset
    } else {
        cam.world_to_screen(at)
    }
}

/// Background fill + every grid, lowest priority first.
pub(crate) fn draw_backdrop(
    frame: &mut canvas::Frame,
    cam: &FootprintCanvasState,
    bounds: Rectangle,
    look: BackdropLook<'_>,
) {
    let paints = shown_grid_paints(&look);
    if let Some(g) = look_from_bg(look.bg).or_else(|| look.sketch.then(board_look)) {
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), g.bg);
        for paint in &paints {
            draw_graphite_grid(frame, cam, bounds, paint, g.dot);
        }
        return;
    }
    frame.fill_rectangle(Point::ORIGIN, bounds.size(), look.bg);
    for paint in &paints {
        draw_plain_grid(frame, cam, bounds, paint, look.grid);
    }
}

/// One grid as dots on the Graphite ground, hidden when the user hides both
/// of its grids; in its own colour when it has one.
fn draw_graphite_grid(
    frame: &mut canvas::Frame,
    cam: &FootprintCanvasState,
    bounds: Rectangle,
    paint: &GridPaint,
    dot: Color,
) {
    if matches!(paint.fine, Gd::Hidden) && matches!(paint.coarse, Gd::Hidden) {
        return;
    }
    if let Some(step) = dot_step_px((paint.step_mm as f32) * cam.scale) {
        let color = paint.color.map_or(dot, |own| Color {
            a: dot.a.max(0.5),
            ..own
        });
        let origin = grid_screen_origin(cam, paint.origin);
        draw_grid_dots(frame, bounds, origin, step, color);
    }
}

/// One grid as fine and coarse passes on the plain ground.
fn draw_plain_grid(
    frame: &mut canvas::Frame,
    cam: &FootprintCanvasState,
    bounds: Rectangle,
    paint: &GridPaint,
    theme_grid: Color,
) {
    let origin = grid_screen_origin(cam, paint.origin);
    let fine_step = (paint.step_mm as f32) * cam.scale;
    let coarse_step = fine_step * paint.multiplier.max(1) as f32;
    // A grid with its own colour reads stronger, as the board's marks do.
    let (grid, fine_alpha, coarse_alpha) = match paint.color {
        Some(own) => (own, 0.35, 0.60),
        None => (theme_grid, 0.10, 0.30),
    };
    // Fine pass only when each cell is at least 6 px wide.
    if fine_step >= 6.0 {
        let color = Color {
            a: fine_alpha,
            ..grid
        };
        paint_grid(frame, bounds, origin, fine_step, color, paint.fine);
    }
    if coarse_step >= 8.0 {
        let color = Color {
            a: coarse_alpha,
            ..grid
        };
        paint_grid(frame, bounds, origin, coarse_step, color, paint.coarse);
    }
}

fn paint_grid(
    frame: &mut canvas::Frame,
    bounds: Rectangle,
    offset: Point,
    step: f32,
    color: Color,
    style: Gd,
) {
    match style {
        Gd::Lines => draw_grid(frame, bounds, offset, step, color),
        Gd::Dots => draw_grid_dots(frame, bounds, offset, step, color),
        Gd::Hidden => {}
    }
}

/// Origin crosshair: yellow on the black pads canvas.
pub(crate) fn draw_origin(frame: &mut canvas::Frame, cam: &FootprintCanvasState) {
    draw_origin_in(frame, cam, board_ink().origin_cross);
}

/// Origin crosshair in an explicit colour.
fn draw_origin_in(frame: &mut canvas::Frame, cam: &FootprintCanvasState, color: Color) {
    let origin = cam.world_to_screen((0.0, 0.0));
    let arms = [
        (
            Point::new(origin.x - 8.0, origin.y),
            Point::new(origin.x + 8.0, origin.y),
        ),
        (
            Point::new(origin.x, origin.y - 8.0),
            Point::new(origin.x, origin.y + 8.0),
        ),
    ];
    for (a, b) in arms {
        frame.stroke(
            &Path::line(a, b),
            Stroke::default().with_width(1.5).with_color(color),
        );
    }
}

impl FootprintCanvas<'_> {
    /// Background fill + grid for the editor's current mode and options.
    pub(in crate::library::editor::footprint::canvas) fn draw_background_and_grid(
        &self,
        frame: &mut canvas::Frame,
        cstate: &FootprintCanvasState,
        bounds: Rectangle,
    ) {
        let look = BackdropLook {
            bg: self.bg_color,
            grid: self.grid_color,
            sketch: matches!(self.state.mode, EditorMode::Sketch),
            snap: &self.state.snap_options,
            grids: &self.state.grids,
            grid_origin: self.state.grid_origin_mm(),
            board_grids: self
                .state
                .board_backdrop
                .as_deref()
                .map(|board| board.grids.as_slice())
                .unwrap_or_default(),
            grid_shown: self.grid_visible,
        };
        draw_backdrop(frame, cstate, bounds, look);
    }

    /// Altium-style guide lines: each enabled guide is a full-bleed
    /// dashed cyan line at its world coordinate.
    pub(in crate::library::editor::footprint::canvas) fn draw_guides(
        &self,
        frame: &mut canvas::Frame,
        cstate: &FootprintCanvasState,
        bounds: Rectangle,
    ) {
        let guide_color = board_ink().guide_line;
        let dash_segments: &[f32] = &[6.0, 4.0];
        for g in self.state.guides.iter().filter(|g| g.enabled) {
            let stroke = Stroke {
                line_dash: canvas::LineDash {
                    segments: dash_segments,
                    offset: 0,
                },
                ..Stroke::default().with_width(1.0).with_color(guide_color)
            };
            match g.axis {
                GuideAxis::Vertical => {
                    let p = cstate.world_to_screen((g.position_mm, 0.0));
                    if p.x >= 0.0 && p.x <= bounds.width {
                        frame.stroke(
                            &Path::line(Point::new(p.x, 0.0), Point::new(p.x, bounds.height)),
                            stroke,
                        );
                    }
                }
                GuideAxis::Horizontal => {
                    let p = cstate.world_to_screen((0.0, g.position_mm));
                    if p.y >= 0.0 && p.y <= bounds.height {
                        frame.stroke(
                            &Path::line(Point::new(0.0, p.y), Point::new(bounds.width, p.y)),
                            stroke,
                        );
                    }
                }
            }
        }
    }

    /// Origin crosshair for the editor's current mode.
    pub(in crate::library::editor::footprint::canvas) fn draw_origin_crosshair(
        &self,
        frame: &mut canvas::Frame,
        cstate: &FootprintCanvasState,
    ) {
        // A board sketch marks the board's origin, as the PCB view draws it.
        if self.state.board_backdrop.is_some() {
            if let Some(at) = self.state.origin_marker_mm() {
                stroke_origin_marker(
                    frame,
                    cstate.world_to_screen(at),
                    layer_style::origin_marker_colour(),
                );
            }
            return;
        }
        let sketch = matches!(self.state.mode, EditorMode::Sketch);
        if let Some(g) = look_from_bg(self.bg_color).or_else(|| sketch.then(board_look)) {
            draw_origin_in(
                frame,
                cstate,
                Color {
                    a: 0.85,
                    ..g.origin
                },
            );
            return;
        }
        draw_origin(frame, cstate);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lattice's line 0 is laid at this pixel: the grid's own origin (a
    /// board's origin added), or the camera offset (model zero) at (0, 0).
    #[test]
    fn the_grid_is_laid_from_its_origin() {
        let cam = FootprintCanvasState::with_view(12.0, Point::new(40.0, 25.0));
        let origin = (5.3, 30.7);
        assert_eq!(
            grid_screen_origin(&cam, origin),
            cam.world_to_screen(origin)
        );
        assert_eq!(grid_screen_origin(&cam, (0.0, 0.0)), cam.offset);
    }

    /// #2801: with the grid hidden (View ▸ Toggle Grid, the status bar's
    /// Grid read-out) the footprint canvas paints no grid, so it agrees with
    /// the bar's "Grid OFF"; shown, it paints the snap options' grid.
    #[test]
    fn a_hidden_grid_paints_nothing() {
        let snap = SnapOptions::default();
        let look = |grid_shown| BackdropLook {
            bg: BACKDROP_BG,
            grid: Color::WHITE,
            sketch: false,
            snap: &snap,
            grids: &[],
            grid_origin: None,
            board_grids: &[],
            grid_shown,
        };
        assert!(shown_grid_paints(&look(false)).is_empty());
        assert_eq!(shown_grid_paints(&look(true)).len(), 1);
    }

    /// #2727: a board sketch paints the board's extra grids over its own,
    /// lowest priority first, each from its own origin in its saved colour;
    /// hiding the grid hides them too.
    #[test]
    fn a_board_sketch_paints_the_boards_grids_over_its_own() {
        use signex_types::pcb::Point as BoardPoint;
        use signex_types::pcb_options::MARK_COLORS;
        let board_grid = |step_mm, at: (f64, f64), color| BoardGrid {
            uuid: uuid::Uuid::nil(),
            name: "Board".into(),
            step_mm,
            origin: BoardPoint::new(at.0, at.1),
            color,
            components: false,
            non_components: true,
        };
        let board = [
            board_grid(0.5, (1.0, 2.0), MARK_COLORS[1]),
            board_grid(2.0, (0.0, 0.0), MARK_COLORS[2]),
        ];
        let snap = SnapOptions::default();
        let look = |grid_shown| BackdropLook {
            bg: BACKDROP_BG,
            grid: Color::WHITE,
            sketch: true,
            snap: &snap,
            grids: &[],
            grid_origin: Some((5.0, 5.0)),
            board_grids: &board,
            grid_shown,
        };
        let paints = shown_grid_paints(&look(true));
        let drawn: Vec<_> = paints.iter().map(|p| (p.step_mm, p.origin)).collect();
        assert_eq!(
            drawn,
            [(1.0, (5.0, 5.0)), (2.0, (0.0, 0.0)), (0.5, (1.0, 2.0))]
        );
        let own = |at: usize| Some(crate::render_config::to_iced(&MARK_COLORS[at]));
        assert_eq!(paints[2].color, own(1), "the top board grid on top");
        assert!(shown_grid_paints(&look(false)).is_empty());
    }
}

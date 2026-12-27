//! The symbol body through the schematic renderer
//! (`draw_symbol_with_renderer`), and the scene overlay: resize handles
//! for the currently-selected graphic(s), shown only in the Select tool.

use super::super::*;
use iced::Size;
use iced::widget::canvas;

impl SymbolCanvas<'_> {
    /// Corner + edge-midpoint resize handles for selected graphics.
    pub(in crate::library::editor::symbol::canvas) fn draw_resize_handles(
        &self,
        frame: &mut canvas::Frame,
    ) {
        let cam = self.camera;
        let scale = cam.scale;
        let ox = cam.offset.x;
        let oy = cam.offset.y;
        let w2s = |x: f64, y: f64| -> iced::Point {
            iced::Point::new(ox + (x as f32) * scale, oy - (y as f32) * scale)
        };
        // Resize handles for placed graphics — visible in the Select tool
        // only for the currently-selected graphic(s) so the canvas isn't
        // cluttered when nothing is selected.
        // Corner handles (squares, half=3 px) are visually larger than edge
        // midpoint handles (squares, half=2 px) so the user can tell them
        // apart at a glance.
        if self.tool == SymbolTool::Select {
            let graphic_count = self.symbol.graphics.len();
            let mask = state::SelectionMask::build(&self.selected, 0, graphic_count);
            for idx in 0..graphic_count {
                if !mask.graphic(idx) {
                    continue;
                }
                if !state::graphic_on_part(&self.symbol.graphics[idx], self.view) {
                    continue;
                }
                for (handle, pos) in state::graphic_handles(self.symbol, idx) {
                    let p = w2s(pos[0], pos[1]);
                    let is_corner = matches!(handle, state::GraphicHandle::RectCorner(_));
                    let half = if is_corner { 3.0_f32 } else { 2.0_f32 };
                    let top_left = iced::Point::new(p.x - half, p.y - half);
                    let size = Size::new(half * 2.0, half * 2.0);
                    let path = canvas::Path::rectangle(top_left, size);
                    frame.fill(&path, self.bg_color);
                    frame.stroke(
                        &path,
                        canvas::Stroke::default()
                            .with_color(self.selected_color)
                            .with_width(SYMBOL_HANDLE_LINE_PX),
                    );
                }
            }
        }
    }

    /// The symbol body, through the schematic renderer, with a line over
    /// each overbar of its texts (#4317) from `state`'s layouts, so a redraw
    /// lays no bar out again.
    pub(in crate::library::editor::symbol::canvas) fn draw_symbol_with_renderer(
        &self,
        frame: &mut canvas::Frame,
        state: &CanvasState,
        scale: f32,
    ) {
        let snapshot = self.build_symbol_renderer_snapshot(&self.selected, scale);

        let mut scene = Scene::default();
        SchematicRenderer::build_scene(
            &snapshot,
            &ResolvedTheme::from_canvas_colors(signex_types::theme::canvas_colors(
                signex_types::theme::ThemeId::GraphiteLight,
            )),
            DirtyFlags::LINES
                | DirtyFlags::CIRCLES
                | DirtyFlags::ARCS
                | DirtyFlags::POLYGONS
                | DirtyFlags::TEXT,
            &mut scene,
        );
        let scene = state
            .overbars
            .borrow_mut()
            .y_up_lines(scene, scale, SYMBOL_TEXT_SIZE);

        let ox = self.camera.offset.x;
        let oy = self.camera.offset.y;
        crate::renderer_scene_canvas::draw_scene_with_world_to_screen(
            frame,
            &scene,
            |point| iced::Point::new(ox + point[0] * scale, oy - point[1] * scale),
            self.draw_options(scale),
        );
    }
}

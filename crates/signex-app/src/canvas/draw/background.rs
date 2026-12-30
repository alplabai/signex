use iced::advanced::graphics::geometry::Renderer as GeometryRenderer;

use super::super::paper;
use super::super::*;

impl SchematicCanvas<'_> {
    /// Layer 1 — background fill, paper rectangle + border, grid dots, and the
    /// sheet frame + title block.
    pub(in crate::canvas) fn draw_background(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
    ) -> canvas::Geometry {
        // The background follows the camera, and a pure hover must not rebuild
        // it, so the cache is keyed on the camera as the content layer is.
        let key = {
            let cam = self.camera();
            (
                (cam.offset.x, cam.offset.y, cam.scale),
                self.paper_color().into_rgba8(),
            )
        };
        if self.bg_cache_camera.get() != Some(key) {
            self.bg_cache.clear();
            self.bg_cache_camera.set(Some(key));
        }
        self.bg_cache.draw(renderer, bounds.size(), |frame| {
            #[cfg(test)]
            self.bg_tessellations.set(self.bg_tessellations.get() + 1);
            self.paint_background(frame, bounds)
        })
    }

    /// The background's draw calls, in paint order: backdrop, paper, border,
    /// grid, sheet frame. Generic over the renderer so a test can replay it
    /// on a bare wgpu frame and read the mesh order back.
    pub(in crate::canvas) fn paint_background<R: GeometryRenderer>(
        &self,
        frame: &mut canvas::Frame<R>,
        bounds: Rectangle,
    ) {
        let cam = self.camera().clone();
        self.paint_background_at(frame, &cam, bounds);
    }

    /// [`Self::paint_background`] at an explicit camera: the retained layer
    /// paints into a frame whose origin is its clip rectangle's corner.
    pub(in crate::canvas) fn paint_background_at<R: GeometryRenderer>(
        &self,
        frame: &mut canvas::Frame<R>,
        cam: &Camera,
        bounds: Rectangle,
    ) {
        paper::paint_paper_and_grid(
            frame,
            cam,
            bounds,
            (self.paper_width_mm, self.paper_height_mm),
            &self.paper_look(),
        );

        let text_color = crate::render_config::to_iced(&self.prefs.canvas_colors.body);
        // Graphite draws the frame lines softer than the title-block text.
        let frame_color = self.prefs.graphite.line_strong;
        let _probe = crate::frame_probe::span("canvas.background.frame");
        self.draw_sheet_frame(frame, cam, bounds, frame_color, text_color);
    }

    /// How the paper and its grid look under the current preferences.
    pub(in crate::canvas) fn paper_look(&self) -> paper::PaperLook {
        let paper = self.paper_color();
        paper::PaperLook {
            backdrop: self.prefs.theme_bg,
            paper,
            grid: self.prefs.theme_grid,
            grid_visible: self.prefs.grid_visible,
            grid_mm: self.prefs.visible_grid_mm as f32,
            grid_style: self.prefs.grid_style,
            device_px_per_logical_px: self.prefs.device_px_per_logical_px,
            // Graphite: the sheet is the workspace, so it has no border.
            border: paper != self.prefs.theme_bg,
            fine_dots: true,
            over_canvas: false,
        }
    }

    /// The sheet's own paper colour (#2034), else the theme's. Paper is
    /// opaque: a stored alpha is ignored here as export ignores it.
    pub(in crate::canvas) fn paper_color(&self) -> Color {
        self.active_snapshot()
            .and_then(|sheet| sheet.page.color)
            .map_or(self.prefs.theme_paper, |color| {
                crate::render_config::to_iced(&signex_types::theme::Color { a: 0xff, ..color })
            })
    }

    /// A sheet-frame line of `width_mm` between screen points: the stroke
    /// law, then the hairline snap, both on this window's device-pixel grid
    /// (#1887). The painter applies it through [`paper::paint_sheet_frame`];
    /// this is the tests' probe of the same law with this window's scale.
    #[cfg(test)]
    pub(crate) fn sheet_frame_line(
        &self,
        from: iced::Point,
        to: iced::Point,
        width_mm: f64,
        scale: f32,
    ) -> (iced::Point, iced::Point, f32) {
        paper::sheet_frame_line(
            from,
            to,
            width_mm,
            scale,
            self.prefs.device_px_per_logical_px,
        )
    }

    /// A screen line of `width` logical px snapped to this window's device
    /// pixels: the one snap the frame, the placed-wire preview and the ghosts
    /// share with the scene replay (#1888).
    pub(crate) fn snap_screen_line(
        &self,
        from: iced::Point,
        to: iced::Point,
        width: f32,
    ) -> (iced::Point, iced::Point, f32) {
        crate::scene_line_snap::snap_hairline(from, to, width, self.prefs.device_px_per_logical_px)
    }

    /// Draw the lowered sheet frame: [`paper::paint_sheet_frame`].
    fn draw_sheet_frame<R: GeometryRenderer>(
        &self,
        frame: &mut canvas::Frame<R>,
        cam: &Camera,
        bounds: Rectangle,
        color: Color,
        text_color: Color,
    ) {
        paper::paint_sheet_frame(
            frame,
            cam,
            bounds,
            &self.sheet_frame,
            paper::FrameInk {
                line: color,
                text: text_color,
            },
            self.prefs.device_px_per_logical_px,
        );
    }
}

#[cfg(test)]
mod graphite_frame_tests {
    use iced::advanced::graphics::Mesh;
    use iced::advanced::graphics::color::pack;
    use iced::widget::canvas;
    use iced::{Color, Point, Rectangle, Size};
    use iced_wgpu::Geometry;
    use signex_output::template::{Frame, lower_sheet_frame, standard_title_block};

    use crate::canvas::grid_order_tests::MeshOnly;
    use crate::canvas::tests::test_prefs;
    use crate::canvas::{Camera, CanvasSlot, GraphiteCanvasInk, SchematicCanvas};

    /// Under Graphite the sheet frame and the title block are both emitted:
    /// the frame lines in the softer `line_strong` ink and the title-block
    /// strings as text.
    #[test]
    fn the_graphite_sheet_frame_and_title_block_are_emitted() {
        let (overrides, filters) = Default::default();
        let mut prefs = test_prefs(&overrides, &filters);
        let line_strong = Color::from_rgb(0.2, 0.4, 0.6);
        prefs.graphite = GraphiteCanvasInk {
            line_strong,
            accent: Color::from_rgb(0.8, 0.3, 0.1),
            accent_soft: Color::from_rgb(0.9, 0.8, 0.7),
            warn: Color::from_rgb(0.9, 0.6, 0.1),
            err: Color::from_rgb(0.8, 0.1, 0.1),
            info: Color::from_rgb(0.2, 0.4, 0.8),
            variant_value: Color::from_rgb(0.7, 0.3, 0.2),
        };

        let mut slot = CanvasSlot::new();
        *slot.camera_mut() = Camera {
            offset: Point::new(20.0, 20.0),
            scale: 2.0,
        };
        slot.sheet_frame = lower_sheet_frame(
            297.0,
            210.0,
            &Frame::default(),
            Some(&standard_title_block()),
            |text| text.to_string(),
        );
        assert!(
            !slot.sheet_frame.is_empty(),
            "an A4 frame with a title block lowers to primitives"
        );

        let canvas = SchematicCanvas::new(&slot, prefs);
        let bounds = Rectangle::with_size(Size::new(800.0, 600.0));
        let mut frame = canvas::Frame::<MeshOnly>::new(&MeshOnly, bounds.size());
        canvas.paint_background(&mut frame, bounds);
        let Geometry::Live { sections } = frame.into_geometry() else {
            panic!("a fresh frame is live geometry");
        };

        let ink = pack(line_strong).components();
        let frame_line_drawn = sections.iter().any(|s| {
            s.meshes.iter().any(|m| match m {
                Mesh::Solid { buffers, .. } => {
                    buffers.vertices.iter().any(|v| v.color.components() == ink)
                }
                Mesh::Gradient { .. } => false,
            })
        });
        assert!(frame_line_drawn, "the frame lines draw in line_strong");
        assert!(
            sections.iter().any(|s| !s.text.is_empty()),
            "the title block text is emitted"
        );
    }
}

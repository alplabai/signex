//! The CPU schematic canvas widget.
//!
//! Mirrors iced's `Canvas` widget (tag, state, size, layout, update and
//! mouse interaction are the same and defer to [`canvas::Program`]); only
//! `draw` differs. It clips to the canvas and draws the retained content layer
//! under an extra translation, so a pan moves that geometry instead of
//! tessellating it again (#2078). See `docs/RENDERING_RULES.md`, "sch-pan-reuse".

use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::Renderer as _;
use iced::advanced::widget::{self, Tree, tree};
use iced::advanced::{Shell, Widget, renderer};
use iced::widget::canvas::Program as _;
use iced::{Event, Length, Size, Vector, window};

use super::*;

/// The image layers (#1116): under the content and over it.
const BEHIND: signex_types::schematic::DrawingPlacement =
    signex_types::schematic::DrawingPlacement::Behind;
const ABOVE: signex_types::schematic::DrawingPlacement =
    signex_types::schematic::DrawingPlacement::Above;

/// The layers of one frame, bottom to top.
pub(super) struct SurfaceLayers {
    pub(super) layers: Vec<canvas::Geometry>,
    /// The retained content layer, when it is to be drawn translated:
    /// its index in `layers` and the translation.
    pub(super) content_shift: Option<(usize, Vector)>,
    /// The retained rotated-text layer above the content (#2128), the same way.
    pub(super) text_shift: Option<(usize, Vector)>,
    /// The one layer drawn scaled about the frame origin before its
    /// translation: the retained rotated-text layer after a zoom inside one
    /// tolerance bucket (#2128). Its index in `layers` and the scale.
    pub(super) scaled: Option<(usize, f32)>,
    /// The cached selection halos of a drag frame, drawn translated by the
    /// drag delta: their index in `layers` and the translation.
    pub(super) selection_shift: Option<(usize, Vector)>,
    /// The translation of the background layer (index 0), when it is drawn
    /// moved from the camera it was built at.
    pub(super) background_shift: Option<Vector>,
}

impl SchematicCanvas<'_> {
    /// The layers of a frame in z-order. `allow_shift` lets the content layer
    /// stand for an earlier camera offset, drawn translated by
    /// `content_shift`; a caller that draws the layers as they are passes
    /// `false`.
    pub(super) fn draw_surface(
        &self,
        state: &CanvasState,
        renderer: &Renderer,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        allow_shift: bool,
    ) -> SurfaceLayers {
        let _probe = crate::frame_probe::span("canvas");
        // A tool follows a pointer past the edge at the edge (#3496).
        let armed = self.has_armed_tool() || self.move_pick.is_some();
        let cursor = self.edge_pan.drawn_cursor(cursor, bounds, armed);
        let mut layers = Vec::with_capacity(5);
        let mut content_shift = None;
        let mut text_shift = None;
        let mut scaled = None;
        let mut selection_shift = None;
        let mut background_shift = None;

        // Layer 1: background (grid + paper). A GPU-mounted sheet has the
        // backdrop canvas for it beneath the shader.
        if self.mode == ContentMode::Cpu {
            let _probe = crate::frame_probe::span("canvas.background");
            // A plain canvas draws the layers as they are, so it takes the
            // background as it always was.
            if allow_shift {
                let background = self.retained_background(renderer, bounds);
                background_shift = (background.shift != Vector::ZERO).then_some(background.shift);
                layers.push(background.geometry);
            } else {
                layers.push(self.draw_background(renderer, bounds));
            }
            // Layer 1.5: images behind the circuit (#1116); a GPU-mounted
            // sheet draws them on its backdrop.
            layers.extend(self.draw_images(renderer, bounds, self.active_snapshot(), BEHIND));
            // Layer 1.75: the group marks' washes, under the circuit (#4189);
            // a GPU-mounted sheet draws them on its backdrop too.
            layers.extend(self.draw_mark_washes(renderer, bounds, self.active_snapshot()));
        }

        let drag_offset = self.drag_delta(state);

        // A move-drag draws the sheet in two layers (#1335): the items the
        // drag leaves alone in a retained geometry, and each frame only the
        // moving items, shifted. With "keep wires" the moving items include
        // the rubber-banded wires computed when the cursor moved
        // (`refresh_drag_ghost`); until then the plain shift stands in.
        //
        // A GPU-mounted sheet reads the frame `update` published, so the
        // shaders and this layer agree on what is moving.
        let drag_frame = match self.mode {
            ContentMode::Cpu => self.drag_frame(state, drag_offset),
            ContentMode::GpuOverlay => self.live_drag(),
        };
        let Some(drag_frame) = drag_frame else {
            if self.drag_layers.borrow().is_active() {
                self.drag_layers.borrow_mut().clear();
            }
            let snapshot = self.active_snapshot();

            // Layer 2: content (schematic elements). A GPU-mounted sheet has
            // its content on the shaders, and its rotated and oversize texts on a layer
            // of their own beneath the drag shader.
            if self.mode == ContentMode::Cpu {
                let _probe = crate::frame_probe::span("canvas.content");
                let content =
                    self.draw_content(renderer, bounds, snapshot, drag_offset, allow_shift);
                if content.shift != Vector::ZERO {
                    content_shift = Some((layers.len(), content.shift));
                }
                layers.push(content.geometry);
                // Layer 2b: its rotated and oversize texts, drawn after the
                // content's atlas texts as within one frame (#2166).
                if let Some(texts) = self.draw_outline_text_layer(
                    renderer,
                    bounds,
                    snapshot,
                    drag_offset,
                    allow_shift,
                ) {
                    if texts.is_moved() {
                        text_shift = Some((layers.len(), texts.shift));
                    }
                    if texts.scale != 1.0 {
                        scaled = Some((layers.len(), texts.scale));
                    }
                    layers.push(texts.geometry);
                }
            }
            // Images above the circuit (#1116), then timing diagrams (#3522).
            layers.extend(self.draw_images(renderer, bounds, snapshot, ABOVE));
            layers.extend(self.draw_timing_diagrams(renderer, bounds, snapshot));

            // Layer 2.5: AutoFocus dim
            if let Some(dim) = self.draw_autofocus_dim(renderer, bounds, snapshot) {
                layers.push(dim);
            }

            // Layer 2.75: extension marks, under the selection (#3068).
            layers.extend(
                self.draw_marks(renderer, bounds, snapshot)
                    .into_iter()
                    .flatten(),
            );
            // Layer 2.8: extension overlays, above the marks.
            if let Some(overlays) = self.draw_overlays(renderer, bounds, snapshot) {
                layers.push(overlays);
            }
            // Placed objects outside the sheet border (#3845).
            if let Some(cue) = self.draw_off_sheet_outlines(renderer, bounds) {
                layers.push(cue);
            }

            // Layer 3: selection overlay
            let selection_probe = crate::frame_probe::span("canvas.selection");
            if let Some(selection) = self.draw_selection(renderer, bounds, snapshot, drag_offset) {
                layers.push(selection);
            }
            drop(selection_probe);

            // Layer 4: overlay (cursor HUD, previews, drag guides)
            let overlay_probe = crate::frame_probe::span("canvas.overlay");
            layers.push(self.draw_overlay(state, snapshot, renderer, bounds, cursor));
            drop(overlay_probe);
            return SurfaceLayers {
                layers,
                content_shift,
                text_shift,
                scaled,
                selection_shift,
                background_shift,
            };
        };
        let moving = Some(&*drag_frame.moving);

        // Layer 2: content, static layer then moving items on top
        match self.mode {
            ContentMode::Cpu => {
                let _probe = crate::frame_probe::span("canvas.drag_content");
                layers.extend(self.draw_drag_content(renderer, bounds, &drag_frame))
            }
            // The static layer's rotated and oversize texts have their own layer below the
            // drag shader; only the moving ones belong above it.
            ContentMode::GpuOverlay => {
                layers.push(self.draw_moving_canvas_texts(renderer, bounds));
            }
        }
        layers.extend(self.draw_images(renderer, bounds, self.active_snapshot(), ABOVE));
        layers.extend(self.draw_timing_diagrams(renderer, bounds, self.active_snapshot()));

        // Layer 2.5: AutoFocus dim
        if let Some(dim) = self.draw_autofocus_dim(renderer, bounds, moving) {
            layers.push(dim);
        }

        // Layer 2.75: extension marks, at the objects' places before the drag.
        let marks = self.draw_marks(renderer, bounds, self.active_snapshot());
        layers.extend(marks.into_iter().flatten());
        if let Some(overlays) = self.draw_overlays(renderer, bounds, self.active_snapshot()) {
            layers.push(overlays);
        }
        if let Some(cue) = self.draw_off_sheet_outlines(renderer, bounds) {
            layers.push(cue);
        }

        // Layer 3: selection overlay
        let selection_probe = crate::frame_probe::span("canvas.drag_selection");
        if let Some(moving) = moving {
            for (layer, shift) in
                self.draw_drag_selection_layers(renderer, bounds, moving, drag_offset)
            {
                if let Some(shift) = shift {
                    selection_shift = Some((layers.len(), shift));
                }
                layers.push(layer);
            }
        }
        drop(selection_probe);

        // Layer 4: overlay (cursor HUD, previews, drag guides)
        let overlay_probe = crate::frame_probe::span("canvas.drag_overlay");
        layers.push(self.draw_overlay(state, moving, renderer, bounds, cursor));
        drop(overlay_probe);

        SurfaceLayers {
            layers,
            content_shift,
            text_shift,
            scaled,
            selection_shift,
            background_shift,
        }
    }
}

/// The CPU schematic canvas, as a widget.
pub struct SchematicSurface<'a> {
    program: SchematicCanvas<'a>,
    last_mouse_interaction: Option<mouse::Interaction>,
}

impl<'a> SchematicSurface<'a> {
    pub fn new(program: SchematicCanvas<'a>) -> Self {
        Self {
            program,
            last_mouse_interaction: None,
        }
    }
}

impl widget::Meta for SchematicSurface<'_> {}

impl Widget<Message, Theme, Renderer> for SchematicSurface<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<CanvasState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(CanvasState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) {
        tree.size = layout::atomic(limits, Length::Fill, Length::Fill);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<CanvasState>();
        let is_redraw_request = matches!(event, Event::Window(window::Event::RedrawRequested(_)));

        if let Some(action) = self.program.update(state, event, bounds, cursor) {
            let (message, redraw_request, event_status) = action.into_inner();

            shell.request_redraw_at(redraw_request);

            if let Some(message) = message {
                shell.publish(message);
            }

            if event_status == iced::event::Status::Captured {
                shell.capture_event();
            }
        }

        if shell.redraw_request() != window::RedrawRequest::NextFrame {
            let mouse_interaction =
                self.mouse_interaction(tree, layout, cursor, viewport, renderer);

            if is_redraw_request {
                self.last_mouse_interaction = Some(mouse_interaction);
            } else if self
                .last_mouse_interaction
                .is_some_and(|last| last != mouse_interaction)
            {
                shell.request_redraw();
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<CanvasState>();
        self.program
            .mouse_interaction(state, layout.bounds(), cursor)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if bounds.width < 1.0 || bounds.height < 1.0 {
            return;
        }
        let state = tree.state.downcast_ref::<CanvasState>();
        let frame = self
            .program
            .draw_surface(state, renderer, bounds, cursor, true);
        draw_layers(renderer, bounds, frame);
    }
}

/// Draw `frame` in one clipped layer: the content and rotated-text layers under
/// their translations (the rotated-text layer scaled first after a zoom), every
/// other layer as it is. One layer for all of them keeps their order against
/// each other (within a renderer layer, text draws above every mesh).
pub(super) fn draw_layers(renderer: &mut Renderer, bounds: Rectangle, frame: SurfaceLayers) {
    let SurfaceLayers {
        layers,
        content_shift,
        text_shift,
        scaled,
        selection_shift,
        background_shift,
    } = frame;
    renderer.with_layer(bounds, |renderer| {
        renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
            for (index, layer) in layers.into_iter().enumerate() {
                let moved = [content_shift, text_shift, selection_shift]
                    .into_iter()
                    .flatten()
                    .find_map(|(at, shift)| (at == index).then_some(shift));
                let shift = moved.or(background_shift.filter(|_| index == 0));
                let scale = scaled.and_then(|(at, scale)| (at == index).then_some(scale));
                match (shift, scale) {
                    (shift, Some(scale)) => {
                        let shift = shift.unwrap_or(Vector::ZERO);
                        let placed = iced::Transformation::translate(shift.x, shift.y)
                            * iced::Transformation::scale(scale);
                        renderer.with_transformation(placed, |renderer| {
                            renderer.draw_geometry(layer);
                        });
                    }
                    (Some(shift), None) => {
                        renderer.with_translation(shift, |renderer| renderer.draw_geometry(layer));
                    }
                    (None, None) => renderer.draw_geometry(layer),
                }
            }
        });
    });
}

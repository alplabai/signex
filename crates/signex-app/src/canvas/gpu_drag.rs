//! A move-drag on the GPU-mounted schematic (#199 S3): the static and moving
//! scenes, and the [`PublishedDrag`] mark `update` leaves for the shaders. The
//! design is in `docs/architecture/schematic-gpu-mount.md`.

use std::rc::Rc;
use std::sync::Arc;

use iced::widget::shader;
use signex_gfx::primitive::text::GlyphMeshDrawer;
use signex_gfx::scene::Scene;
use signex_types::schematic::SelectedItem;

use super::drag_layers::{DragFrame, StaticView, is_known};
use super::gpu_mount::empty_scene;
use super::*;
use crate::renderer_scene_canvas::rotated_text::draw_outline_texts;
use crate::scene_shader::{ScenePrimitive, SchematicDragSurface};
use crate::schematic_runtime::SceneInputs;

struct Mark {
    frame: DragFrame,
    /// The scene of `frame.moving` for one set of scene inputs; built once per
    /// frame, read by the drag shader and the overlay's rotated-text pass.
    moving_scene: Option<BuiltMoving>,
}

/// The moving scene of one frame, and the generation the GPU keys it by: a
/// rebuild takes a new one, so a frame with nothing moved uploads nothing.
struct BuiltMoving {
    inputs: SceneInputs,
    scene: Option<Arc<Scene>>,
    generation: u64,
}

/// The moving scene of a live drag as the drag shader needs it.
pub(super) struct MovingScene {
    /// `None` when the moving set draws nothing.
    pub scene: Option<Arc<Scene>>,
    pub generation: u64,
}

/// Everything a published frame was computed from. While it holds, a new event
/// leaves the frame (and the scene built from it) as it is.
#[derive(PartialEq)]
struct FrameKey {
    offset: Option<(u64, u64)>,
    epoch: u64,
    revision: u64,
    floating: bool,
    selected: Vec<SelectedItem>,
    /// The ready rubber-banded ghost, by identity: it can become ready at an
    /// unchanged delta.
    ghost: Option<usize>,
}

#[derive(Default)]
struct Published {
    mark: Option<Mark>,
    key: Option<FrameKey>,
}

/// The move gesture the overlay last saw, for the shaders to read.
#[derive(Default)]
pub(crate) struct PublishedDrag(std::cell::RefCell<Published>);

impl PublishedDrag {
    /// The frame of the drag the overlay is drawing, if one is live.
    pub(super) fn frame(&self) -> Option<DragFrame> {
        self.0.borrow().mark.as_ref().map(|mark| mark.frame.clone())
    }

    /// Whether a drag frame is published.
    fn is_live(&self) -> bool {
        self.0.borrow().mark.is_some()
    }

    /// Whether `key` is what the published frame was computed from.
    fn is_current(&self, key: &FrameKey) -> bool {
        self.0.borrow().key.as_ref() == Some(key)
    }

    fn publish(&self, key: FrameKey, frame: Option<DragFrame>) {
        let mut published = self.0.borrow_mut();
        published.key = Some(key);
        let Some(frame) = frame else {
            published.mark = None;
            return;
        };
        // The scene built from the old frame only fits that frame.
        let moving_scene = published
            .mark
            .take()
            .filter(|old| Rc::ptr_eq(&old.frame.moving, &frame.moving))
            .and_then(|old| old.moving_scene);
        published.mark = Some(Mark {
            frame,
            moving_scene,
        });
    }

    /// Forget the gesture: the document it belonged to was replaced.
    pub(super) fn clear(&self) {
        *self.0.borrow_mut() = Published::default();
    }

    fn moving_scene(
        &self,
        view: &StaticView<'_>,
        build: impl FnOnce(&DragFrame) -> Option<Scene>,
    ) -> Option<MovingScene> {
        let mut published = self.0.borrow_mut();
        let mark = published.mark.as_mut()?;
        if let Some(built) = &mark.moving_scene
            && built.inputs.fits_in_place(
                view.transform,
                view.colors,
                view.viewport,
                view.focus_set,
                view.overrides,
            )
        {
            return Some(MovingScene {
                scene: built.scene.clone(),
                generation: built.generation,
            });
        }
        let scene = build(&mark.frame).map(Arc::new);
        let generation = crate::scene_generation::next_scene_generation();
        let inputs = SceneInputs::capture(
            view.transform,
            view.colors,
            view.viewport,
            view.focus_set,
            view.overrides,
        );
        mark.moving_scene = Some(BuiltMoving {
            inputs,
            scene: scene.clone(),
            generation,
        });
        Some(MovingScene { scene, generation })
    }
}

impl SchematicCanvas<'_> {
    /// The live drag, if the overlay is drawing one.
    pub(super) fn live_drag(&self) -> Option<DragFrame> {
        self.published_drag.frame()
    }

    /// Leave the shaders the drag frame of this event, and make sure a redraw
    /// follows when that turned the drag on or off.
    ///
    /// An event that only captures (Esc) requests no redraw, and the layers
    /// changing hands would otherwise stay unseen until the mouse moves.
    pub(super) fn publish_drag(
        &self,
        state: &CanvasState,
        action: Option<canvas::Action<Message>>,
    ) -> Option<canvas::Action<Message>> {
        // Idle, and nothing published to retire: no snapped delta to compute
        // and no key to build (it clones the selection); this runs on every
        // event.
        if !self.is_moving(state) && !self.published_drag.is_live() {
            return action;
        }
        let offset = self.drag_delta(state);
        let was_live = self.published_drag.is_live();
        let revision = self.render_cache.as_ref().map_or(0, |c| c.revision());
        let key = FrameKey {
            offset: offset.map(|(dx, dy)| (dx.to_bits(), dy.to_bits())),
            epoch: self.move_epoch,
            revision,
            floating: state.is_floating(),
            selected: self.selected.clone(),
            ghost: self
                .ready_ghost_frame(state, offset, revision)
                .map(|ghost| Rc::as_ptr(&ghost.moving) as usize),
        };
        // An unknown revision never matches, as in the static layer's key.
        if is_known(revision) && self.published_drag.is_current(&key) {
            return action;
        }
        let frame = offset.and_then(|offset| self.drag_frame(state, Some(offset)));
        self.published_drag.publish(key, frame);
        if was_live == self.published_drag.is_live() {
            return action;
        }
        Some(with_redraw(action))
    }

    /// The rubber-banded frame already computed for this drag delta, if any
    /// (`refresh_drag_ghost` fills it from `update`).
    pub(super) fn ready_ghost_frame(
        &self,
        state: &CanvasState,
        drag_offset: Option<(f64, f64)>,
        revision: u64,
    ) -> Option<drag_layers::DragFrame> {
        let (dx, dy) = drag_offset?;
        let (gx, gy) = self.ghost_delta(dx, dy);
        // A grip drag always shows the engine's sheet, kept wires or not.
        if let Some(grip) = state.held_grip() {
            let held = (grip.wire, grip.start);
            return state
                .ghost
                .ready_grip_frame(revision, &self.selected, held, gx, gy);
        }
        // A move ghost built in another wiring mode is stale (#1669); a grip
        // drag above has no wiring mode.
        if !self.keeps_wires(state) || !state.ghost.is_built_for(self.prefs.drag_wiring) {
            return None;
        }
        state.ghost.ready_frame(revision, &self.selected, gx, gy)
    }

    /// The static layer of `frame` as a scene with its generation.
    pub(super) fn drag_static_scene(
        &self,
        snapshot: &crate::schematic_runtime::SchematicRenderSnapshot,
        frame: &DragFrame,
        transform: &crate::schematic_runtime::ScreenTransform,
        bounds: Rectangle,
    ) -> (Option<Arc<Scene>>, Option<u64>) {
        let focus_set = self.auto_focus_set();
        let revision = self.render_cache.as_ref().map_or(0, |c| c.revision());
        self.drag_layers.borrow_mut().static_scene(
            snapshot,
            revision,
            &frame.skip,
            &StaticView {
                transform,
                colors: &self.prefs.canvas_colors,
                viewport: bounds.size(),
                focus_set: focus_set.as_ref(),
                overrides: self.scene_overrides(),
            },
        )
    }

    /// The moving items of the live drag as a scene for the current inputs.
    pub(super) fn drag_moving_scene(
        &self,
        transform: &crate::schematic_runtime::ScreenTransform,
        bounds: Rectangle,
    ) -> Option<MovingScene> {
        let focus_set = self.auto_focus_set();
        let view = StaticView {
            transform,
            colors: &self.prefs.canvas_colors,
            viewport: bounds.size(),
            focus_set: focus_set.as_ref(),
            overrides: self.scene_overrides(),
        };
        self.published_drag.moving_scene(&view, |frame| {
            self.with_overbar_layouts(|overbars| {
                crate::schematic_runtime::build_schematic_scene_with(
                    &frame.moving,
                    transform,
                    &self.prefs.canvas_colors,
                    bounds,
                    focus_set.as_ref(),
                    self.scene_overrides(),
                    overbars,
                )
            })
        })
    }

    /// The rotated and oversize texts of the moving items, which the GPU glyph
    /// atlas cannot draw. Above the drag shader, as the moving items are above the rest.
    pub(in crate::canvas) fn draw_moving_canvas_texts(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
    ) -> canvas::Geometry {
        let transform = self.screen_transform();
        let bounds = crate::schematic_runtime::frame_local_bounds(bounds);
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        if let Some(scene) = self
            .drag_moving_scene(&transform, bounds)
            .and_then(|moving| moving.scene)
        {
            crate::schematic_runtime::draw_canvas_text_fallback(
                &mut frame,
                &scene,
                &transform,
                iced::Point::ORIGIN,
            );
        }
        frame.into_geometry()
    }

    /// The rotated and oversize texts of everything that is not moving: the whole sheet when
    /// idle, the static layer during a drag. Drawn between the content shader
    /// and the drag shader, so a moving item passes over them like over the
    /// rest of the static layer.
    pub(in crate::canvas) fn static_text_layer(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
    ) -> super::draw::RetainedLayer {
        let local = crate::schematic_runtime::frame_local_bounds(bounds);
        if self.glyph_meshes == GlyphMeshDrawer::Gpu
            && self.glyph_mount.borrow_mut().take_font_change()
        {
            // A font can move a text between the glyph meshes and this layer
            // in an unchanged scene, which is all the layer looks at.
            self.gpu_text_surface.borrow_mut().clear();
            self.drag_layers.borrow().static_cache.clear();
        }
        match self.live_drag() {
            Some(drag) => super::draw::RetainedLayer {
                geometry: self.draw_drag_static_texts(renderer, local, &drag),
                shift: iced::Vector::ZERO,
                scale: 1.0,
            },
            // Idle: the content scene's rotated and oversize texts, retained
            // across pans like the CPU content layer (#2128).
            None => {
                let transform = self.screen_transform();
                let focus_set = self.auto_focus_set();
                self.retained_content(
                    renderer,
                    local,
                    self.active_snapshot(),
                    focus_set.as_ref(),
                    &transform,
                    true,
                )
            }
        }
    }

    /// During a drag: the static layer's rotated and oversize texts, retained with it.
    fn draw_drag_static_texts(
        &self,
        renderer: &Renderer,
        local: Rectangle,
        drag: &DragFrame,
    ) -> canvas::Geometry {
        let transform = self.screen_transform();
        let focus_set = self.auto_focus_set();
        let revision = self.render_cache.as_ref().map_or(0, |c| c.revision());
        let (static_scene, generation) = self.active_snapshot().map_or((None, None), |snapshot| {
            self.drag_static_scene(snapshot, drag, &transform, local)
        });
        let mut layers = self.drag_layers.borrow_mut();
        layers.refresh_static_key(
            &StaticView {
                transform: &transform,
                colors: &self.prefs.canvas_colors,
                viewport: local.size(),
                focus_set: focus_set.as_ref(),
                overrides: self.scene_overrides(),
            },
            revision,
            &drag.skip,
        );
        layers.static_cache.draw(renderer, local.size(), |target| {
            if let Some(scene) = &static_scene {
                let split = self.text_split(scene, generation, &transform);
                let (options, to_screen) =
                    crate::schematic_runtime::scene_replay(&transform, iced::Point::ORIGIN);
                draw_outline_texts(target, scene, to_screen, options, split.as_deref());
            }
        })
    }
}

/// `action` with a redraw guaranteed, keeping its message and capture.
fn with_redraw(action: Option<canvas::Action<Message>>) -> canvas::Action<Message> {
    let Some(action) = action else {
        return canvas::Action::request_redraw();
    };
    let (message, _, status) = action.into_inner();
    let rebuilt = match message {
        Some(message) => canvas::Action::publish(message),
        None => canvas::Action::request_redraw(),
    };
    if status == iced::event::Status::Captured {
        rebuilt.and_capture()
    } else {
        rebuilt
    }
}

/// The generation an idle drag layer carries: constant, so the GPU uploads its
/// empty scene once and then skips.
pub(super) fn idle_generation() -> u64 {
    static IDLE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *IDLE.get_or_init(crate::scene_generation::next_scene_generation)
}

/// The moving items of a move-drag as one GPU primitive of the
/// [`SchematicDragSurface`] slot. Empty when no drag is live. No `update`.
pub(crate) struct SchematicDragShaderProgram<'a>(SchematicCanvas<'a>);

impl<'a> SchematicDragShaderProgram<'a> {
    pub(crate) fn new(slot: &'a CanvasSlot, prefs: CanvasViewPrefs<'a>) -> Self {
        Self(SchematicCanvas::new(slot, prefs).gpu_overlay())
    }
}

impl shader::Program<Message> for SchematicDragShaderProgram<'_> {
    type State = ();
    type Primitive = ScenePrimitive<SchematicDragSurface>;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        bounds: Rectangle,
    ) -> Self::Primitive {
        let cam = self.0.camera();
        let offset = [cam.offset.x, cam.offset.y];
        let primitive = |scene, generation| {
            let primitive = ScenePrimitive::new(scene, Some(generation), offset, cam.scale);
            self.0.with_antialiasing(primitive)
        };
        if self.0.live_drag().is_none() {
            return primitive(empty_scene(), idle_generation());
        }
        let transform = self.0.screen_transform();
        let local = crate::schematic_runtime::frame_local_bounds(bounds);
        // The scene's own generation: a cursor step rebuilds it and takes a new
        // one, a frame with nothing moved keeps it and uploads nothing.
        let (scene, generation) = match self.0.drag_moving_scene(&transform, local) {
            Some(MovingScene {
                scene: Some(scene),
                generation,
            }) => (scene, generation),
            _ => (empty_scene(), idle_generation()),
        };
        primitive(scene, generation)
    }
}

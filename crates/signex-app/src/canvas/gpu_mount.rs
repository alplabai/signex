//! The schematic on the GPU path (#199): a stack of layers, mounted only
//! when [`crate::feature_flags::SCHEMATIC_GPU_RENDER_ENABLED`] is on. Layer
//! order, the move-drag split and the reasons are in
//! `docs/architecture/schematic-gpu-mount.md`.

use std::sync::Arc;

use iced::widget::{Stack, shader};
use iced::{Element, Length, Widget as _};
use signex_gfx::primitive::text::GlyphMeshDrawer;
use signex_gfx::scene::Scene;

use super::gpu_drag::SchematicDragShaderProgram;
use super::gpu_text_layer::SchematicStaticTextLayer;
use super::*;
use crate::scene_glyph_shader::{GlyphPrimitive, GlyphProgram, TextSplit};
use crate::scene_shader::{ScenePrimitive, SceneSurface, SchematicSurface};

/// What a [`SchematicCanvas`] draws for the sheet content.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ContentMode {
    /// Everything, on the CPU, background included.
    #[default]
    Cpu,
    /// Only what the GPU shader beneath cannot draw; no background.
    GpuOverlay,
}

/// The GPU-mounted schematic of one window's `slot`, with the extension
/// `marks` and extension `overlays` on its overlay.
pub(crate) fn view<'a>(
    slot: &'a CanvasSlot,
    prefs: CanvasViewPrefs<'a>,
    marks: Option<crate::canvas_marks::MarkLayer>,
    overlays: Option<crate::canvas_overlays::OverlayLayer>,
) -> Element<'a, Message> {
    let glyph_meshes = if crate::feature_flags::SCHEMATIC_GPU_GLYPHS_ENABLED {
        GlyphMeshDrawer::Gpu
    } else {
        GlyphMeshDrawer::Canvas
    };
    view_over(slot, prefs, marks, overlays, glyph_meshes)
}

/// [`view`], with who draws the rotated texts of what is not moving, and
/// no extension overlay. Only the render tests choose the drawer.
#[cfg(test)]
pub(super) fn view_with<'a>(
    slot: &'a CanvasSlot,
    prefs: CanvasViewPrefs<'a>,
    marks: Option<crate::canvas_marks::MarkLayer>,
    glyph_meshes: GlyphMeshDrawer,
) -> Element<'a, Message> {
    view_over(slot, prefs, marks, None, glyph_meshes)
}

/// [`view_with`], with extension `overlays` on the overlay as well.
fn view_over<'a>(
    slot: &'a CanvasSlot,
    prefs: CanvasViewPrefs<'a>,
    marks: Option<crate::canvas_marks::MarkLayer>,
    overlays: Option<crate::canvas_overlays::OverlayLayer>,
    glyph_meshes: GlyphMeshDrawer,
) -> Element<'a, Message> {
    // The backdrop draws the group marks' washes under the content (#4189).
    let washes = marks.clone();
    let backdrop = canvas(SchematicBackdrop::new(slot, prefs).with_marks(washes))
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed();
    let content = shader(SchematicShaderProgram::new(slot, prefs))
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed();
    let texts = SchematicStaticTextLayer::new(slot, prefs);
    let drag = shader(SchematicDragShaderProgram::new(slot, prefs))
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed();
    let overlay = canvas(
        SchematicCanvas::new(slot, prefs)
            .gpu_overlay()
            .with_marks(marks)
            .with_overlays(overlays),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed();
    let layers: Vec<Element<'a, Message>> = match glyph_meshes {
        GlyphMeshDrawer::Canvas => vec![backdrop, content, texts.boxed(), drag, overlay],
        GlyphMeshDrawer::Gpu => {
            let meshes = glyph_layer(slot, prefs);
            let texts = texts.above_glyph_meshes().boxed();
            vec![backdrop, content, meshes, texts, drag, overlay]
        }
    };
    Stack::with_children(layers).boxed()
}

/// The rotated texts of what is not moving, from glyph meshes (#3590).
pub(super) fn glyph_layer<'a>(
    slot: &'a CanvasSlot,
    prefs: CanvasViewPrefs<'a>,
) -> Element<'a, Message> {
    let canvas = SchematicCanvas::new(slot, prefs);
    shader(GlyphProgram(move |bounds: Rectangle| {
        canvas.glyph_primitive(bounds)
    }))
    .width(Length::Fill)
    .height(Length::Fill)
    .boxed()
}

impl SchematicCanvas<'_> {
    /// A canvas that leaves the sheet content to the GPU shader beneath it.
    pub(crate) fn gpu_overlay(mut self) -> Self {
        self.mode = ContentMode::GpuOverlay;
        self
    }

    /// The live pan/zoom as the transform the scene is built and replayed with.
    pub(super) fn screen_transform(&self) -> crate::schematic_runtime::ScreenTransform {
        let cam = self.camera();
        crate::schematic_runtime::ScreenTransform {
            offset_x: cam.offset.x,
            offset_y: cam.offset.y,
            scale: cam.scale,
            device_px_per_logical_px: self.prefs.device_px_per_logical_px,
        }
    }

    /// The scene the shader draws, with its generation: the sheet content, or
    /// during a move-drag its static layer.
    ///
    /// Goes through the same [`ContentSceneCache`] the CPU replay uses, so the
    /// overlay's rotated-text pass reads the same scene.
    ///
    /// [`ContentSceneCache`]: crate::schematic_runtime::ContentSceneCache
    pub(super) fn gpu_scene(&self, bounds: Rectangle) -> (Arc<Scene>, Option<u64>) {
        let Some(snapshot) = self.active_snapshot() else {
            return (empty_scene(), None);
        };
        let transform = self.screen_transform();
        let bounds = crate::schematic_runtime::frame_local_bounds(bounds);
        if let Some(frame) = self.live_drag() {
            let (scene, generation) = self.drag_static_scene(snapshot, &frame, &transform, bounds);
            return (scene.unwrap_or_else(empty_scene), generation);
        }
        let focus_set = self.auto_focus_set();
        let mut cache = self.content_scene.borrow_mut();
        let scene = cache
            .scene_for(
                snapshot,
                &transform,
                &self.prefs.canvas_colors,
                bounds,
                focus_set.as_ref(),
                self.scene_overrides(),
            )
            .cloned();
        match scene {
            Some(scene) => (scene, cache.generation()),
            None => (empty_scene(), None),
        }
    }

    /// `primitive` as the mount draws it: antialiased if the preference says
    /// so, and telling the pipeline check if the device refuses it (#199).
    pub(super) fn with_antialiasing<S: SceneSurface>(
        &self,
        primitive: ScenePrimitive<S>,
    ) -> ScenePrimitive<S> {
        let primitive = primitive.checked_by(self.prefs.pipeline_check.cloned());
        if self.prefs.antialiasing {
            primitive.antialiased(self.glyph_mount.borrow().pipeline_key())
        } else {
            primitive
        }
    }

    /// The rotated texts of [`Self::gpu_scene`] as glyph meshes (#3590).
    pub(super) fn glyph_primitive(&self, bounds: Rectangle) -> GlyphPrimitive {
        let (scene, generation) = self.gpu_scene(bounds);
        self.glyph_mount
            .borrow_mut()
            .primitive(
                &scene,
                generation,
                &self.screen_transform(),
                self.prefs.antialiasing,
            )
            .checked_by(self.prefs.pipeline_check.cloned())
    }

    /// Which texts of `scene` this text layer leaves to the glyph meshes;
    /// `None` where none are mounted. The same decision as
    /// [`Self::glyph_primitive`]'s for the same scene and view.
    pub(super) fn text_split(
        &self,
        scene: &Scene,
        generation: Option<u64>,
        transform: &crate::schematic_runtime::ScreenTransform,
    ) -> Option<Arc<TextSplit>> {
        (self.glyph_meshes == GlyphMeshDrawer::Gpu).then(|| {
            let options = crate::schematic_runtime::schematic_draw_options(transform);
            self.glyph_mount
                .borrow_mut()
                .split(scene, generation, options)
        })
    }
}

/// A shared empty scene, so an idle layer allocates nothing per frame.
pub(super) fn empty_scene() -> Arc<Scene> {
    static EMPTY: std::sync::OnceLock<Arc<Scene>> = std::sync::OnceLock::new();
    Arc::clone(EMPTY.get_or_init(Default::default))
}

/// Paper, grid and sheet frame, the group marks' washes, and nothing that
/// reacts to input.
pub(crate) struct SchematicBackdrop<'a>(SchematicCanvas<'a>);

impl<'a> SchematicBackdrop<'a> {
    pub(crate) fn new(slot: &'a CanvasSlot, prefs: CanvasViewPrefs<'a>) -> Self {
        Self(SchematicCanvas::new(slot, prefs))
    }

    /// This backdrop, washing the group marks of `marks` (none when `None`).
    #[must_use]
    pub(crate) fn with_marks(self, marks: Option<crate::canvas_marks::MarkLayer>) -> Self {
        Self(self.0.with_marks(marks))
    }
}

impl canvas::Program<Message> for SchematicBackdrop<'_> {
    type State = ();

    // No `update`: the default returns `None`, so this layer never emits a
    // message and never captures an event.

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut layers = vec![self.0.draw_background(renderer, bounds)];
        // Images behind the circuit sit under the shader (#1116).
        layers.extend(self.0.draw_images(
            renderer,
            bounds,
            self.0.active_snapshot(),
            signex_types::schematic::DrawingPlacement::Behind,
        ));
        // Group marks' washes, under the shader's content (#4189).
        let snapshot = self.0.active_snapshot();
        layers.extend(self.0.draw_mark_washes(renderer, bounds, snapshot));
        layers
    }
}

/// The sheet content as one GPU primitive of the [`SchematicSurface`] slot.
pub(crate) struct SchematicShaderProgram<'a>(SchematicCanvas<'a>);

impl<'a> SchematicShaderProgram<'a> {
    pub(crate) fn new(slot: &'a CanvasSlot, prefs: CanvasViewPrefs<'a>) -> Self {
        Self(SchematicCanvas::new(slot, prefs))
    }
}

impl shader::Program<Message> for SchematicShaderProgram<'_> {
    type State = ();
    type Primitive = ScenePrimitive<SchematicSurface>;

    fn draw(
        &self,
        _state: &Self::State,
        _cursor: mouse::Cursor,
        bounds: Rectangle,
    ) -> Self::Primitive {
        let cam = self.0.camera();
        let (scene, generation) = self.0.gpu_scene(bounds);
        self.0.with_antialiasing(ScenePrimitive::new(
            scene,
            generation,
            [cam.offset.x, cam.offset.y],
            cam.scale,
        ))
    }
}

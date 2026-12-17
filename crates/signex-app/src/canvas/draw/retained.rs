//! The content layer and the background, retained across pans (#2078, #2102).
//!
//! The geometry is tessellated once, at the camera it was built at, over a
//! clip rectangle larger than the viewport. A pan then moves it by a
//! translation (see `canvas::surface`) instead of tessellating again; the
//! rotated-text layer also moves by a scale across a zoom inside one
//! tolerance bucket (`zoom_reuse`). Rules in `docs/RENDERING_RULES.md`,
//! "sch-pan-reuse"; the rotated-text layer in "sch-rotated-text".

use super::super::*;
use super::scene::{ContentPass, ContentView};
use super::zoom_reuse::{Placement, WorldRect, ZoomMarks, outline_text_marks, zoom_placement};
use crate::canvas::pan_reuse::{any_shift, clip_margin, clip_rect, whole_pixel_shift};
use crate::schematic_runtime::ScreenTransform;

/// What the retained geometry was built from.
#[derive(Clone, Copy)]
struct BuiltAt {
    offset: (f32, f32),
    scale: f32,
    device_px_per_logical_px: f32,
    viewport: iced::Size,
    /// Generation of the scene it replays; a new scene is new geometry.
    scene_generation: Option<u64>,
}

impl BuiltAt {
    fn camera(&self) -> ScreenTransform {
        ScreenTransform {
            offset_x: self.offset.0,
            offset_y: self.offset.1,
            scale: self.scale,
            device_px_per_logical_px: self.device_px_per_logical_px,
        }
    }
}

#[derive(Default)]
pub(in crate::canvas) struct RetainedContent {
    cache: canvas::Cache,
    built: Option<BuiltAt>,
    /// The texts an outline-text layer was built from, for a zoom reuse.
    zoom: ZoomMarks,
    /// Test-only: how often the geometry was tessellated.
    #[cfg(test)]
    rebuilds: std::cell::Cell<u32>,
    /// Test-only: texts laid out as outlines (rotated, oversize), over every
    /// build (#2128).
    #[cfg(test)]
    outline_texts: std::cell::Cell<u32>,
    /// Test-only: runs of one text kind (atlas, outline) in the last build;
    /// each run after the first is another renderer section.
    #[cfg(test)]
    text_runs: std::cell::Cell<u32>,
}

impl RetainedContent {
    /// Drop the geometry; the next draw tessellates.
    pub(in crate::canvas) fn clear(&mut self) {
        self.cache.clear();
        self.built = None;
        self.zoom.clear();
    }

    #[cfg(test)]
    pub(in crate::canvas) fn rebuilds(&self) -> u32 {
        self.rebuilds.get()
    }

    #[cfg(test)]
    pub(in crate::canvas) fn outline_texts(&self) -> u32 {
        self.outline_texts.get()
    }

    #[cfg(test)]
    pub(in crate::canvas) fn text_runs(&self) -> u32 {
        self.text_runs.get()
    }

    /// Count a build: what it laid out of the texts (tests only).
    #[cfg(test)]
    fn record_build(&self, texts: crate::renderer_scene_canvas::rotated_text::TextPassCounts) {
        self.rebuilds.set(self.rebuilds.get() + 1);
        self.outline_texts
            .set(self.outline_texts.get() + texts.outlines);
        self.text_runs.set(texts.runs);
    }

    /// The translation that carries the retained geometry to `live`, `None`
    /// when it cannot be reused: another zoom, display or viewport, a pan
    /// past the clip rectangle, or one that is not a whole number of device
    /// pixels (the hairline snap works on that grid and only commutes with
    /// whole-pixel shifts). With `any_fraction` (the outline-text layer: vector
    /// meshes only, #2128) the pan may be any length within the margin.
    fn shift_to(
        &self,
        live: &ScreenTransform,
        viewport: iced::Size,
        any_fraction: bool,
    ) -> Option<iced::Vector> {
        let built = self.built?;
        let dpr = live.device_px_per_logical_px;
        if (built.scale - live.scale).abs() >= 0.0001
            || built.device_px_per_logical_px != dpr
            || built.viewport != viewport
        {
            return None;
        }
        let (from, to, margin) = (
            built.offset,
            (live.offset_x, live.offset_y),
            clip_margin(viewport, dpr),
        );
        if any_fraction {
            any_shift(from, to, margin)
        } else {
            whole_pixel_shift(from, to, dpr, margin)
        }
    }
}

/// The retained layer and the transform to draw it under: scaled about the
/// frame origin by `scale`, then translated by `shift`. `scale` is 1 except
/// for an outline-text layer reused across a zoom (#2128).
pub(in crate::canvas) struct RetainedLayer {
    pub(in crate::canvas) geometry: canvas::Geometry,
    pub(in crate::canvas) shift: iced::Vector,
    pub(in crate::canvas) scale: f32,
}

impl RetainedLayer {
    /// Whether the layer is drawn other than where it was built.
    pub(in crate::canvas) fn is_moved(&self) -> bool {
        self.shift != iced::Vector::ZERO || self.scale != 1.0
    }
}

/// What a retained scene layer is drawn for.
struct LayerRequest<'a> {
    bounds: Rectangle,
    snapshot: Option<&'a crate::schematic_runtime::SchematicRenderSnapshot>,
    focus_set: Option<&'a crate::schematic_runtime::FocusSet>,
    transform: &'a ScreenTransform,
    allow_shift: bool,
}

impl SchematicCanvas<'_> {
    /// The content geometry for `transform`. With `allow_shift` it may be one
    /// built at an earlier offset, to be drawn translated by `shift`; without
    /// it, `shift` is always zero.
    pub(in crate::canvas) fn retained_content(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
        focus_set: Option<&crate::schematic_runtime::FocusSet>,
        transform: &ScreenTransform,
        allow_shift: bool,
    ) -> RetainedLayer {
        // A GPU-mounted sheet replays only its rotated and oversize texts here.
        let (surface, pass) = match self.mode {
            ContentMode::Cpu => (&self.content_surface, ContentPass::Body),
            ContentMode::GpuOverlay => (&self.gpu_text_surface, ContentPass::OutlineTexts),
        };
        let request = LayerRequest {
            bounds,
            snapshot,
            focus_set,
            transform,
            allow_shift,
        };
        self.retained_scene_layer(surface, pass, renderer, request)
    }

    /// The rotated and oversize texts of a CPU-drawn sheet, retained on a
    /// layer of their own above the content (#2128), by the rules of
    /// [`Self::retained_content`].
    pub(in crate::canvas) fn retained_outline_texts(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
        focus_set: Option<&crate::schematic_runtime::FocusSet>,
        transform: &ScreenTransform,
        allow_shift: bool,
    ) -> RetainedLayer {
        let request = LayerRequest {
            bounds,
            snapshot,
            focus_set,
            transform,
            allow_shift,
        };
        self.retained_scene_layer(
            &self.outline_text_surface,
            ContentPass::OutlineTexts,
            renderer,
            request,
        )
    }

    /// The `pass` part of the content scene, retained in `surface`.
    fn retained_scene_layer(
        &self,
        surface: &std::cell::RefCell<RetainedContent>,
        pass: ContentPass,
        renderer: &Renderer,
        request: LayerRequest<'_>,
    ) -> RetainedLayer {
        let LayerRequest {
            bounds,
            snapshot,
            focus_set,
            transform,
            allow_shift,
        } = request;
        let viewport = bounds.size();
        let mut retained = surface.borrow_mut();
        // Only the outline-text pass is vector meshes; every other layer
        // holds atlas text or hairlines and keeps the whole-pixel rule.
        let any_fraction = pass == ContentPass::OutlineTexts;
        let mut shift = retained
            .shift_to(transform, viewport, any_fraction)
            .filter(|s| allow_shift || (s.x == 0.0 && s.y == 0.0));
        // A moved camera needs the scene that covers it; if the scene cache
        // had to build another, the geometry is of the old one. The
        // outline-text layer checks at the build camera too (#3592): a scene
        // rebuilt without `clear_content_cache` goes to the text comparison
        // below, and an unchanged generation skips it.
        let moved = shift.is_some_and(|s| s.x != 0.0 || s.y != 0.0);
        if moved || (any_fraction && shift.is_some()) {
            let generation = snapshot.and_then(|snapshot| {
                self.content_scene.borrow_mut().generation_for(
                    snapshot,
                    transform,
                    &self.prefs.canvas_colors,
                    bounds,
                    focus_set,
                    self.scene_overrides(),
                )
            });
            if retained.built.map(|b| b.scene_generation) != Some(generation) {
                shift = None;
            }
        }
        let mut placement = shift.map(|shift| Placement { scale: 1.0, shift });
        if placement.is_none()
            && allow_shift
            && any_fraction
            && let Some(snapshot) = snapshot
        {
            let view = ContentView {
                snapshot,
                transform,
                bounds,
                focus_set,
            };
            placement = self.zoomed_outline_layer(&mut retained, view);
            // At the build camera the comparison covered the whole clip, so
            // the layer stands for the live scene: later frames skip it.
            let in_place = Placement {
                scale: 1.0,
                shift: iced::Vector::ZERO,
            };
            if placement == Some(in_place)
                && let Some(built) = retained.built.as_mut()
            {
                built.scene_generation = self.content_scene.borrow().generation();
            }
        }
        let rebuild = placement.is_none();
        if rebuild {
            retained.cache.clear();
        }
        let clip = clip_rect(viewport, transform.device_px_per_logical_px);
        let geometry = retained.cache.draw_with_bounds(renderer, clip, |frame| {
            let texts = snapshot
                .map(|snapshot| {
                    let view = ContentView {
                        snapshot,
                        transform,
                        bounds,
                        focus_set,
                    };
                    self.render_content_scene(frame, clip.position(), view, pass)
                })
                .unwrap_or_default();
            #[cfg(test)]
            retained.record_build(texts);
            // `texts` is read only by the test build's layer counter.
            #[cfg(not(test))]
            // ast-grep-ignore: no-binding-silencer
            let _ = texts;
        });
        if rebuild {
            retained.built = Some(BuiltAt {
                offset: (transform.offset_x, transform.offset_y),
                scale: transform.scale,
                device_px_per_logical_px: transform.device_px_per_logical_px,
                viewport,
                scene_generation: self.content_scene.borrow().generation(),
            });
            retained.zoom.drop_build();
            if any_fraction && let Some(snapshot) = snapshot {
                let view = ContentView {
                    snapshot,
                    transform,
                    bounds,
                    focus_set,
                };
                if self.refresh_live_marks(&mut retained.zoom, view).is_some() {
                    retained.zoom.keep_live_as_built();
                }
            }
        }
        let placement = placement.unwrap_or(Placement {
            scale: 1.0,
            shift: iced::Vector::ZERO,
        });
        RetainedLayer {
            geometry,
            shift: placement.shift,
            scale: placement.scale,
        }
    }

    /// Where the outline-text layer built at another zoom is drawn for
    /// `view`, if it can stand for a fresh build (#2128): the zoom stayed in
    /// its tolerance bucket, the moved layer covers the viewport, and the live
    /// scene holds the same texts where the layer is seen.
    fn zoomed_outline_layer(
        &self,
        retained: &mut RetainedContent,
        view: ContentView<'_>,
    ) -> Option<Placement> {
        let built = retained.built?;
        let viewport = view.bounds.size();
        if built.viewport != viewport {
            return None;
        }
        let clip = clip_rect(viewport, view.transform.device_px_per_logical_px);
        let from = built.camera();
        let placement = zoom_placement(&from, view.transform, clip, viewport)?;
        self.refresh_live_marks(&mut retained.zoom, view)?;
        let region =
            WorldRect::under(clip, &from).intersection(WorldRect::under(clip, view.transform));
        retained
            .zoom
            .built_matches_live(region)
            .then_some(placement)
    }

    /// Bring `zoom`'s marks of the live scene up to the scene for `view`:
    /// the texts this canvas's outline layer draws from it. `None` when the
    /// sheet draws nothing.
    fn refresh_live_marks(&self, zoom: &mut ZoomMarks, view: ContentView<'_>) -> Option<()> {
        let mut scenes = self.content_scene.borrow_mut();
        let scene = std::sync::Arc::clone(scenes.scene_for(
            view.snapshot,
            view.transform,
            &self.prefs.canvas_colors,
            view.bounds,
            view.focus_set,
            self.scene_overrides(),
        )?);
        let generation = scenes.generation()?;
        drop(scenes);
        let options = crate::schematic_runtime::schematic_draw_options(view.transform);
        zoom.refresh(generation, || {
            let drawn = self.mode == ContentMode::GpuOverlay
                || crate::renderer_scene_canvas::rotated_text::cpu_layer_draws_texts(
                    &scene, options,
                );
            let split = self.text_split(&scene, Some(generation), view.transform);
            outline_text_marks(&scene, options, drawn, split.as_deref())
        });
        Some(())
    }
}

/// What the background is drawn from besides the camera. A change rebuilds
/// the layer without any `clear` call.
#[derive(Clone, PartialEq)]
struct BackgroundInputs {
    look: super::super::paper::PaperLook,
    paper_mm: (f32, f32),
    frame_color: Color,
    sheet_frame: Vec<signex_output::template::FramePrimitive>,
}

/// The sheet background (backdrop, paper, grid, frame), retained like the
/// content: a grid of tens of thousands of dots costs milliseconds to
/// tessellate, and a pan only moves it.
#[derive(Default)]
pub(in crate::canvas) struct RetainedBackground {
    layer: RetainedContent,
    inputs: Option<BackgroundInputs>,
}

impl SchematicCanvas<'_> {
    /// The background for the live camera, as a layer and the translation to
    /// draw it under. It is painted into a frame whose origin is the corner
    /// of the clip rectangle, at the camera moved by that corner.
    pub(in crate::canvas) fn retained_background(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
    ) -> RetainedLayer {
        let viewport = bounds.size();
        let live = {
            let cam = self.camera();
            ScreenTransform {
                offset_x: cam.offset.x,
                offset_y: cam.offset.y,
                scale: cam.scale,
                device_px_per_logical_px: self.prefs.device_px_per_logical_px,
            }
        };
        let inputs = BackgroundInputs {
            look: self.paper_look(),
            paper_mm: (self.paper_width_mm, self.paper_height_mm),
            frame_color: crate::render_config::to_iced(&self.prefs.canvas_colors.body),
            sheet_frame: Vec::new(),
        };
        let mut retained = self.background_surface.borrow_mut();
        // The frame list is the one input worth comparing before cloning.
        let changed = retained.inputs.as_ref().is_none_or(|old| {
            old.look != inputs.look
                || old.paper_mm != inputs.paper_mm
                || old.frame_color != inputs.frame_color
                || old.sheet_frame != self.sheet_frame
        });
        if changed {
            retained.layer.clear();
            retained.inputs = Some(BackgroundInputs {
                sheet_frame: self.sheet_frame.clone(),
                ..inputs
            });
        }
        let shift = retained.layer.shift_to(&live, viewport, false);
        let rebuild = shift.is_none();
        if rebuild {
            retained.layer.cache.clear();
        }
        let clip = clip_rect(viewport, live.device_px_per_logical_px);
        let geometry = retained
            .layer
            .cache
            .draw_with_bounds(renderer, clip, |frame| {
                #[cfg(test)]
                self.bg_tessellations.set(self.bg_tessellations.get() + 1);
                let camera = Camera {
                    offset: iced::Point::new(live.offset_x - clip.x, live.offset_y - clip.y),
                    scale: live.scale,
                };
                frame.translate(iced::Vector::new(clip.x, clip.y));
                self.paint_background_at(frame, &camera, Rectangle::with_size(clip.size()));
            });
        if rebuild {
            retained.layer.built = Some(BuiltAt {
                offset: (live.offset_x, live.offset_y),
                scale: live.scale,
                device_px_per_logical_px: live.device_px_per_logical_px,
                viewport,
                scene_generation: None,
            });
        }
        RetainedLayer {
            geometry,
            shift: shift.unwrap_or(iced::Vector::ZERO),
            scale: 1.0,
        }
    }
}

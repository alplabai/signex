use super::super::*;
use crate::renderer_scene_canvas::draw_scene_pass;
use crate::renderer_scene_canvas::rotated_text::{self, TextPass, TextPassCounts};

/// What the content of one frame is drawn from.
#[derive(Clone, Copy)]
pub(in crate::canvas) struct ContentView<'a> {
    pub(in crate::canvas) snapshot: &'a crate::schematic_runtime::SchematicRenderSnapshot,
    pub(in crate::canvas) transform: &'a crate::schematic_runtime::ScreenTransform,
    pub(in crate::canvas) bounds: Rectangle,
    pub(in crate::canvas) focus_set: Option<&'a crate::schematic_runtime::FocusSet>,
}

/// Which part of the content scene a layer draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::canvas) enum ContentPass {
    /// Everything in one frame, as before #2128: the pixel tests' reference.
    #[cfg(test)]
    Full,
    /// Everything but the rotated and oversize texts, which have a layer of
    /// their own when nothing is drawn after them.
    Body,
    /// The rotated and oversize texts alone.
    OutlineTexts,
}

/// Width (px) of the line drawn over a clicked pin.
const FOCUSED_PIN_LINE_PX: f32 = 3.0;
/// Radius (px) of the dot on a clicked pin's connecting end.
const FOCUSED_PIN_TIP_PX: f32 = 3.5;

impl SchematicCanvas<'_> {
    /// Run `draw` with the canvas's overbar layouts (#4317), kept with its
    /// content scene, so a scene drawn every frame lays no bar out again. A
    /// fresh set stands in if the content scene is in use.
    pub(in crate::canvas) fn with_overbar_layouts<R>(
        &self,
        draw: impl FnOnce(&mut crate::text_overbar::OverbarLayouts) -> R,
    ) -> R {
        match self.content_scene.try_borrow_mut() {
            Ok(mut cache) => draw(cache.overbar_layouts()),
            Err(_) => draw(&mut Default::default()),
        }
    }

    /// Layer 2 — the schematic content. Retained across pans (see
    /// [`super::retained`]); a move-drag draws it uncached.
    pub(in crate::canvas) fn draw_content(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        effective_snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
        drag_offset: Option<(f64, f64)>,
        allow_shift: bool,
    ) -> super::retained::RetainedLayer {
        let cam = self.camera();
        let live_transform = crate::schematic_runtime::ScreenTransform {
            offset_x: cam.offset.x,
            offset_y: cam.offset.y,
            scale: cam.scale,
            device_px_per_logical_px: self.prefs.device_px_per_logical_px,
        };
        drop(cam);
        // The frame is local; cull against the widget size, not its
        // window-space origin.
        let bounds = crate::schematic_runtime::frame_local_bounds(bounds);
        let focus_set = self.auto_focus_set();
        let focus_ref = focus_set.as_ref();
        #[cfg(test)]
        if self.trunk_content.get() && drag_offset.is_none() {
            let geometry = self.content_cache.draw(renderer, bounds.size(), |frame| {
                if let Some(snapshot) = effective_snapshot {
                    let view = ContentView {
                        snapshot,
                        transform: &live_transform,
                        bounds,
                        focus_set: focus_ref,
                    };
                    self.render_content_scene(frame, iced::Point::ORIGIN, view, ContentPass::Full);
                }
            });
            return super::retained::RetainedLayer {
                geometry,
                shift: iced::Vector::ZERO,
                scale: 1.0,
            };
        }
        if drag_offset.is_none() {
            return self.retained_content(
                renderer,
                bounds,
                effective_snapshot,
                focus_ref,
                &live_transform,
                allow_shift,
            );
        }
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        if let Some(snapshot) = effective_snapshot {
            // The drag snapshot is rebuilt every frame, so its scene cannot be
            // cached; its bars are.
            self.with_overbar_layouts(|overbars| {
                crate::schematic_runtime::render_schematic_with(
                    &mut frame,
                    snapshot,
                    &live_transform,
                    &self.prefs.canvas_colors,
                    bounds,
                    focus_ref,
                    self.scene_overrides(),
                    overbars,
                );
            });
        }
        super::retained::RetainedLayer {
            geometry: frame.into_geometry(),
            shift: iced::Vector::ZERO,
            scale: 1.0,
        }
    }

    /// Layer 2 during a move-drag: the retained static layer, then the moving
    /// items on top (#1335). A moving item draws above every unmoved one.
    pub(in crate::canvas) fn draw_drag_content(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        frame: &super::super::drag_layers::DragFrame,
    ) -> [canvas::Geometry; 2] {
        let cam = self.camera();
        let transform = crate::schematic_runtime::ScreenTransform {
            offset_x: cam.offset.x,
            offset_y: cam.offset.y,
            scale: cam.scale,
            device_px_per_logical_px: self.prefs.device_px_per_logical_px,
        };
        let bounds = crate::schematic_runtime::frame_local_bounds(bounds);
        let focus_set = self.auto_focus_set();
        let focus_ref = focus_set.as_ref();
        let colors = &self.prefs.canvas_colors;
        let overrides = self.scene_overrides();
        let revision = self.render_cache.as_ref().map_or(0, |c| c.revision());

        let static_layer = {
            let mut layers = self.drag_layers.borrow_mut();
            layers.refresh_static_key(
                &super::super::drag_layers::StaticView {
                    transform: &transform,
                    colors,
                    viewport: bounds.size(),
                    focus_set: focus_ref,
                    overrides,
                },
                revision,
                &frame.skip,
            );
            layers.static_cache.draw(renderer, bounds.size(), |target| {
                if let Some(snap) = self.active_snapshot() {
                    let rest = super::super::drag_layers::sheet_without(snap, &frame.skip);
                    crate::schematic_runtime::render_schematic(
                        target, &rest, &transform, colors, bounds, focus_ref, overrides,
                    );
                }
            })
        };

        let mut moving = canvas::Frame::new(renderer, bounds.size());
        self.with_overbar_layouts(|overbars| {
            crate::schematic_runtime::render_schematic_with(
                &mut moving,
                &frame.moving,
                &transform,
                colors,
                bounds,
                focus_ref,
                overrides,
                overbars,
            );
        });
        [static_layer, moving.into_geometry()]
    }

    /// Layer 2b — the rotated and oversize texts of the content, retained on a
    /// layer of their own (#2128). `None` while the content layer draws them
    /// itself: live under a drag offset, or as the test reference.
    pub(in crate::canvas) fn draw_outline_text_layer(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
        drag_offset: Option<(f64, f64)>,
        allow_shift: bool,
    ) -> Option<super::retained::RetainedLayer> {
        if drag_offset.is_some() {
            return None;
        }
        #[cfg(test)]
        if self.trunk_content.get() {
            return None;
        }
        let transform = self.screen_transform();
        let focus_set = self.auto_focus_set();
        Some(self.retained_outline_texts(
            renderer,
            crate::schematic_runtime::frame_local_bounds(bounds),
            snapshot,
            focus_set.as_ref(),
            &transform,
            allow_shift,
        ))
    }

    /// Draw the `pass` part of the content through the camera-independent
    /// scene cache. `frame_origin` is where `frame` starts in screen space
    /// (the retained layer's frame starts a viewport up and left of the
    /// viewport). Returns what it laid out of the texts (counted in tests).
    pub(in crate::canvas) fn render_content_scene(
        &self,
        frame: &mut canvas::Frame,
        frame_origin: iced::Point,
        view: ContentView<'_>,
        pass: ContentPass,
    ) -> TextPassCounts {
        let mut cache = self.content_scene.borrow_mut();
        let Some(scene) = cache
            .scene_for(
                view.snapshot,
                view.transform,
                &self.prefs.canvas_colors,
                view.bounds,
                view.focus_set,
                self.scene_overrides(),
            )
            .cloned()
        else {
            return TextPassCounts::default();
        };
        let generation = cache.generation();
        drop(cache);
        let scene = &*scene;
        let (options, to_screen) =
            crate::schematic_runtime::scene_replay(view.transform, frame_origin);
        // The outline texts have their own layer only where nothing is drawn
        // after them; otherwise the content layer keeps them.
        let split = rotated_text::scene_ends_with_texts(scene);
        match (self.mode, pass) {
            // The GPU shaders beneath draw everything else.
            (ContentMode::GpuOverlay, _) => {
                let split = self.text_split(scene, generation, view.transform);
                rotated_text::draw_outline_texts(frame, scene, to_screen, options, split.as_deref())
            }
            #[cfg(test)]
            (ContentMode::Cpu, ContentPass::Full) => {
                draw_scene_pass(frame, scene, to_screen, options, TextPass::All)
            }
            (ContentMode::Cpu, ContentPass::Body) => {
                let texts = if split {
                    TextPass::AtlasOnly
                } else {
                    TextPass::All
                };
                draw_scene_pass(frame, scene, to_screen, options, texts)
            }
            (ContentMode::Cpu, ContentPass::OutlineTexts) => {
                if !rotated_text::cpu_layer_draws_texts(scene, options) {
                    return TextPassCounts::default();
                }
                rotated_text::start_above_atlas_texts(frame);
                rotated_text::draw_outline_texts(frame, scene, to_screen, options, None)
            }
        }
    }

    /// Layer 2.5 — AutoFocus (F9) dim frame around the selection bbox.
    pub(in crate::canvas) fn draw_autofocus_dim(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        effective_snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
    ) -> Option<canvas::Geometry> {
        let cam = self.camera();
        // Layer 2.5: AutoFocus dim — when F9 is on and a selection
        // exists, fade everything outside the selection bbox + margin
        // with a translucent dark overlay. Uses four rects forming a
        // frame around the bbox, so 2D paths can express the hole
        // without compositing modes.
        if self.prefs.auto_focus
            && !self.selected.is_empty()
            && let Some(snapshot) = effective_snapshot
        {
            use signex_types::schematic::SelectedKind;
            let mut xs: Vec<f32> = Vec::new();
            let mut ys: Vec<f32> = Vec::new();
            let mut push_pt = |x: f64, y: f64, r: f32| {
                xs.push(x as f32 - r);
                xs.push(x as f32 + r);
                ys.push(y as f32 - r);
                ys.push(y as f32 + r);
            };
            for item in &self.selected {
                match item.kind {
                    SelectedKind::Symbol
                    | SelectedKind::SymbolRefField
                    | SelectedKind::SymbolValField => {
                        if let Some(s) = snapshot.symbols.iter().find(|s| s.uuid == item.uuid) {
                            push_pt(s.position.x, s.position.y, 8.0);
                        }
                    }
                    SelectedKind::SymbolParamField => {
                        if let Some((s, _)) = snapshot.field_text_by_id(item.uuid) {
                            push_pt(s.position.x, s.position.y, 8.0);
                        }
                    }
                    SelectedKind::Wire => {
                        if let Some(w) = snapshot.wires.iter().find(|w| w.uuid == item.uuid) {
                            push_pt(w.start.x, w.start.y, 1.0);
                            push_pt(w.end.x, w.end.y, 1.0);
                        }
                    }
                    SelectedKind::Bus => {
                        if let Some(b) = snapshot.buses.iter().find(|b| b.uuid == item.uuid) {
                            push_pt(b.start.x, b.start.y, 1.0);
                            push_pt(b.end.x, b.end.y, 1.0);
                        }
                    }
                    SelectedKind::Label => {
                        if let Some(l) = snapshot.labels.iter().find(|l| l.uuid == item.uuid) {
                            push_pt(l.position.x, l.position.y, 4.0);
                        }
                    }
                    SelectedKind::Junction | SelectedKind::NoConnect => {
                        if let Some(j) = snapshot.junctions.iter().find(|j| j.uuid == item.uuid) {
                            push_pt(j.position.x, j.position.y, 1.0);
                        } else if let Some(nc) =
                            snapshot.no_connects.iter().find(|n| n.uuid == item.uuid)
                        {
                            push_pt(nc.position.x, nc.position.y, 1.0);
                        }
                    }
                    SelectedKind::NoErcDirective => {
                        if let Some(d) = snapshot
                            .no_erc_directives
                            .iter()
                            .find(|d| d.uuid == item.uuid)
                        {
                            push_pt(d.position.x, d.position.y, 1.0);
                        }
                    }
                    SelectedKind::TextNote => {
                        if let Some(tn) = snapshot.text_notes.iter().find(|t| t.uuid == item.uuid) {
                            push_pt(tn.position.x, tn.position.y, 6.0);
                        }
                    }
                    SelectedKind::ChildSheet => {
                        if let Some(cs) = snapshot.child_sheets.iter().find(|c| c.uuid == item.uuid)
                        {
                            push_pt(cs.position.x, cs.position.y, 0.0);
                            push_pt(cs.position.x + cs.size.0, cs.position.y + cs.size.1, 0.0);
                        }
                    }
                    SelectedKind::SheetPin => {
                        if let Some(pin) = snapshot
                            .child_sheets
                            .iter()
                            .find_map(|cs| cs.pins.iter().find(|pin| pin.uuid == item.uuid))
                        {
                            push_pt(pin.position.x, pin.position.y, 2.0);
                        }
                    }
                    SelectedKind::Drawing => {
                        use signex_types::schematic::SchDrawing;
                        if let Some(d) = snapshot.drawings.iter().find(|d| d.uuid() == item.uuid) {
                            match d {
                                SchDrawing::Line { start, end, .. } => {
                                    push_pt(start.x, start.y, 1.0);
                                    push_pt(end.x, end.y, 1.0);
                                }
                                SchDrawing::Rect { start, end, .. } => {
                                    push_pt(start.x, start.y, 1.0);
                                    push_pt(end.x, end.y, 1.0);
                                }
                                SchDrawing::Circle { center, radius, .. } => {
                                    push_pt(center.x, center.y, *radius as f32);
                                }
                                SchDrawing::Arc {
                                    start, mid, end, ..
                                } => {
                                    push_pt(start.x, start.y, 1.0);
                                    push_pt(mid.x, mid.y, 1.0);
                                    push_pt(end.x, end.y, 1.0);
                                }
                                SchDrawing::Polyline { points, .. } => {
                                    for p in points {
                                        push_pt(p.x, p.y, 1.0);
                                    }
                                }
                                SchDrawing::Bezier(_)
                                | SchDrawing::Dimension(_)
                                | SchDrawing::Table(_)
                                | SchDrawing::Image(_)
                                | SchDrawing::Curve(_)
                                | SchDrawing::TimingDiagram(_) => {
                                    let b = crate::schematic_runtime::annotation_aabb(d);
                                    push_pt(b.min_x, b.min_y, 1.0);
                                    push_pt(b.max_x, b.max_y, 1.0);
                                }
                            }
                        }
                    }
                    SelectedKind::Directive => {
                        if let Some(d) = snapshot.directives.iter().find(|d| d.uuid() == item.uuid)
                        {
                            match d.region() {
                                Some(r) => {
                                    push_pt(r.min_x, r.min_y, 1.0);
                                    push_pt(r.max_x, r.max_y, 1.0);
                                }
                                None => {
                                    let at = d.anchor();
                                    push_pt(at.x, at.y, 1.0);
                                }
                            }
                        }
                    }
                    SelectedKind::HarnessConnector => {
                        if let Some(c) = snapshot.harness.connector(item.uuid) {
                            let b = c.bounds();
                            push_pt(b.min_x, b.min_y, 1.0);
                            push_pt(b.max_x, b.max_y, 1.0);
                        }
                    }
                    SelectedKind::HarnessEntry | SelectedKind::HarnessWire => {
                        if let Some(at) = snapshot.harness.item_anchor(item) {
                            push_pt(at.x, at.y, 2.0);
                        }
                    }
                    _ => {}
                }
            }
            if !xs.is_empty() && !ys.is_empty() {
                let min_x = xs.iter().cloned().fold(f32::INFINITY, f32::min);
                let max_x = xs.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
                let min_y = ys.iter().cloned().fold(f32::INFINITY, f32::min);
                let max_y = ys.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
                let p_min = cam.world_to_screen(iced::Point::new(min_x, min_y), bounds);
                let p_max = cam.world_to_screen(iced::Point::new(max_x, max_y), bounds);
                let margin = 30.0_f32;
                let sx0 = p_min.x.min(p_max.x) - margin;
                let sy0 = p_min.y.min(p_max.y) - margin;
                let sx1 = p_min.x.max(p_max.x) + margin;
                let sy1 = p_min.y.max(p_max.y) + margin;
                let dim = self.prefs.canvas_ink.dim_wash;
                let dim_frame = {
                    let mut f = canvas::Frame::new(renderer, bounds.size());
                    let bw = bounds.width;
                    let bh = bounds.height;
                    // Top
                    f.fill_rectangle(
                        iced::Point::new(0.0, 0.0),
                        iced::Size::new(bw, sy0.max(0.0)),
                        dim,
                    );
                    // Bottom
                    f.fill_rectangle(
                        iced::Point::new(0.0, sy1.min(bh)),
                        iced::Size::new(bw, (bh - sy1).max(0.0)),
                        dim,
                    );
                    // Left
                    let mid_h = (sy1.min(bh) - sy0.max(0.0)).max(0.0);
                    f.fill_rectangle(
                        iced::Point::new(0.0, sy0.max(0.0)),
                        iced::Size::new(sx0.max(0.0), mid_h),
                        dim,
                    );
                    // Right
                    f.fill_rectangle(
                        iced::Point::new(sx1.min(bw), sy0.max(0.0)),
                        iced::Size::new((bw - sx1).max(0.0), mid_h),
                        dim,
                    );
                    f.into_geometry()
                };
                return Some(dim_frame);
            }
        }
        None
    }

    /// Whether layer 3 has anything to draw: a selection or an ERC marker.
    pub(in crate::canvas) fn selection_layer_needed(&self) -> bool {
        !self.selected.is_empty() || !self.erc_markers.is_empty()
    }

    /// Layer 3 — selection overlay + ERC markers (uncached while dragging).
    pub(in crate::canvas) fn draw_selection(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        effective_snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
        drag_offset: Option<(f64, f64)>,
    ) -> Option<canvas::Geometry> {
        let cam = self.camera();
        // Layer 3: selection overlay — always uses live cam (redrawn each frame)
        // During drag we use the shifted snapshot so the selection rectangle
        // travels with the dragged items instead of staying behind.
        // ERC markers live on this layer too, so it must draw whenever there
        // is a marker, not only while something is selected (#1333).
        // Locked objects carry a padlock, so they need the layer too (#1250, #1573),
        // and so do the Notebook badges (mockup row 197) and the net-tie
        // bridges (mockup row 215).
        if let Some(snapshot) = effective_snapshot
            && (self.selection_layer_needed()
                || crate::schematic_runtime::lock_indicator::has_locked_item(snapshot)
                || crate::schematic_runtime::net_tie_mark::has_net_tie(snapshot)
                || crate::schematic_runtime::unions::has_unions(snapshot)
                || self.prefs.notebook_badges.has_badges())
        {
            // During a drag we can't rely on overlay_cache — it must redraw
            // with the shifted positions every frame.
            let draw_overlay = |frame: &mut canvas::Frame| {
                #[cfg(test)]
                self.overlay_tessellations
                    .set(self.overlay_tessellations.get() + 1);
                let transform = crate::schematic_runtime::ScreenTransform {
                    offset_x: cam.offset.x,
                    offset_y: cam.offset.y,
                    scale: cam.scale,
                    device_px_per_logical_px: self.prefs.device_px_per_logical_px,
                };
                // One set of item boxes for every overlay of the frame (#3744).
                let items = crate::schematic_runtime::ItemBoxes::new(
                    snapshot,
                    &self.designators,
                    self.wire_widths(),
                );
                crate::schematic_runtime::selection::draw_selection_overlay(
                    frame,
                    &items,
                    &self.selected,
                    &transform,
                    &self.prefs.canvas_colors,
                    &self.prefs.graphite,
                );
                self.draw_selection_extras(frame, &items, bounds, &transform);
            };
            if drag_offset.is_some() {
                let mut frame = canvas::Frame::new(renderer, bounds.size());
                draw_overlay(&mut frame);
                return Some(frame.into_geometry());
            } else {
                // The layer is drawn in screen space, so a camera it was not
                // drawn at leaves it stale: the zoom pill and the menu zoom
                // clear only the background and content caches.
                let key = (cam.offset.x, cam.offset.y, cam.scale);
                if self.overlay_cache_camera.get() != Some(key) {
                    self.overlay_cache.clear();
                    self.overlay_cache_camera.set(Some(key));
                }
                let sel_overlay = self
                    .overlay_cache
                    .draw(renderer, bounds.size(), draw_overlay);
                return Some(sel_overlay);
            }
        }
        None
    }
    /// Layer 3 of a drag frame, bottom to top, each with the translation to
    /// draw it under. The halos of the items that only moved are cached and
    /// shifted; everything else is drawn this frame (see `canvas::halo_cache`).
    pub(in crate::canvas) fn draw_drag_selection_layers(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        moving: &crate::schematic_runtime::SchematicRenderSnapshot,
        drag_offset: Option<(f64, f64)>,
    ) -> Vec<(canvas::Geometry, Option<iced::Vector>)> {
        if let Some(drag) = self.draw_drag_selection(renderer, bounds, moving) {
            let mut layers = Vec::with_capacity(2);
            if let Some((halos, shift)) = drag.halos {
                layers.push((halos, Some(shift)));
            }
            layers.push((drag.live, None));
            return layers;
        }
        self.draw_selection(renderer, bounds, Some(moving), drag_offset)
            .map(|geometry| (geometry, None))
            .into_iter()
            .collect()
    }

    /// What the selection layer draws over the halos: the clicked pin, the end
    /// grips of selected wires, the padlocks of locked items, the net-tie
    /// bridges, the annotation flags and the ERC markers, boxed from `items`.
    pub(in crate::canvas) fn draw_selection_extras(
        &self,
        frame: &mut canvas::Frame,
        items: &crate::schematic_runtime::ItemBoxes<'_>,
        bounds: Rectangle,
        transform: &crate::schematic_runtime::ScreenTransform,
    ) {
        let snapshot = items.snapshot();
        // Unions first: a hidden union's veil lies under the grips and pads.
        crate::schematic_runtime::unions::draw_unions(
            frame,
            items,
            &self.selected,
            self.prefs.unions,
            transform,
        );
        self.draw_focused_pin(frame, snapshot, bounds);
        self.draw_wire_grips(frame, snapshot, bounds);
        crate::schematic_runtime::lock_indicator::draw_lock_indicators(
            frame,
            items,
            transform,
            &self.prefs.canvas_colors,
        );
        crate::schematic_runtime::net_tie_mark::draw_net_tie_marks(
            frame,
            items,
            transform,
            &self.prefs.canvas_colors,
            self.prefs.graphite.accent,
        );
        crate::schematic_runtime::notebook_badges::draw_notebook_badges(
            frame,
            snapshot,
            &self.prefs.notebook_badges,
            transform,
            &self.prefs.canvas_colors,
            &self.designators,
        );
        let erc_overlay: Vec<crate::schematic_runtime::overlay::ErcMarker> = self
            .erc_markers
            .iter()
            .map(|marker| crate::schematic_runtime::overlay::ErcMarker {
                x_mm: marker.x,
                y_mm: marker.y,
                net_level: marker.net_level,
                severity: match marker.severity {
                    ErcMarkerSeverity::Error => {
                        crate::schematic_runtime::overlay::ErcSeverity::Error
                    }
                    ErcMarkerSeverity::Warning => {
                        crate::schematic_runtime::overlay::ErcSeverity::Warning
                    }
                    ErcMarkerSeverity::Info => crate::schematic_runtime::overlay::ErcSeverity::Info,
                },
            })
            .collect();
        use crate::schematic_runtime::overlay::{BadgedSheetEntry, MismatchedEntry};
        let mismatched: Vec<MismatchedEntry> = self
            .erc_markers
            .iter()
            .zip(&erc_overlay)
            .filter_map(|(marker, drawn)| {
                MismatchedEntry::on(snapshot, marker.harness_entry?, drawn.severity)
            })
            .collect();
        crate::schematic_runtime::overlay::draw_mismatched_entries(
            frame,
            &mismatched,
            transform,
            &self.prefs.canvas_colors,
            &self.prefs.graphite,
        );
        let mut badges: Vec<BadgedSheetEntry> = Vec::new();
        for (marker, drawn) in self.erc_markers.iter().zip(&erc_overlay) {
            let Some(pin) = marker.sheet_entry else {
                continue;
            };
            // One badge per entry, in the ink of its first finding.
            if let Some(badge) = BadgedSheetEntry::on(snapshot, pin, drawn.severity)
                && !badges.iter().any(|b| b.at == badge.at)
            {
                badges.push(badge);
            }
        }
        crate::schematic_runtime::overlay::draw_sheet_entry_badges(
            frame,
            &badges,
            transform,
            &self.prefs.canvas_colors,
            &self.prefs.graphite,
        );
        crate::schematic_runtime::overlay::draw_erc_markers(
            frame,
            &erc_overlay,
            transform,
            &self.prefs.canvas_colors,
            &self.prefs.graphite,
        );
        let captions: Vec<crate::schematic_runtime::overlay::ErcCaption<'_>> = self
            .erc_markers
            .iter()
            .zip(&erc_overlay)
            .filter(|(_, drawn)| !drawn.net_level)
            .filter_map(|(marker, drawn)| {
                let text = marker.caption.as_deref()?;
                Some(crate::schematic_runtime::overlay::ErcCaption {
                    marker: *drawn,
                    text,
                })
            })
            .collect();
        crate::schematic_runtime::overlay::draw_erc_captions(
            frame,
            &captions,
            transform,
            &self.prefs.canvas_colors,
            &self.prefs.graphite,
        );
    }

    /// The clicked pin, drawn over its part in the selection colour: the pin
    /// line and a dot at its connecting end (#2086).
    fn draw_focused_pin(
        &self,
        frame: &mut canvas::Frame,
        snapshot: &crate::schematic_runtime::SchematicRenderSnapshot,
        bounds: Rectangle,
    ) {
        let Some((symbol, key)) = self.focused_pin.as_ref() else {
            return;
        };
        if !crate::canvas::pin_focus::is_sole_selected_symbol(&self.selected, *symbol) {
            return;
        }
        let Some(line) = signex_types::schematic::symbol_pin_line(snapshot, *symbol, key) else {
            return;
        };
        let cam = self.camera();
        let to_screen = |p: signex_types::schematic::Point| {
            cam.world_to_screen(iced::Point::new(p.x as f32, p.y as f32), bounds)
        };
        let (tip, inner) = (to_screen(line.tip), to_screen(line.inner));
        let colour = crate::render_config::to_iced(&self.prefs.canvas_colors.selection);
        frame.stroke(
            &canvas::Path::line(tip, inner),
            canvas::Stroke::default()
                .with_color(colour)
                .with_width(FOCUSED_PIN_LINE_PX)
                .with_line_cap(canvas::LineCap::Round),
        );
        frame.fill(&canvas::Path::circle(tip, FOCUSED_PIN_TIP_PX), colour);
    }
}

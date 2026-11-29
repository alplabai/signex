//! A loaded or replaced schematic engine, drawn into the canvas slots that
//! show it.

use signex_output::template::FramePrimitive;

use crate::app::Signex;
use crate::canvas::CanvasSlot;

impl Signex {
    pub(crate) fn active_render_snapshot(
        &self,
    ) -> Option<&crate::schematic_runtime::SchematicRenderSnapshot> {
        self.interaction_state.active_canvas().active_snapshot()
    }

    pub(crate) fn sync_canvas_from_visible_schematic(
        &mut self,
        invalidation: crate::schematic_runtime::RenderInvalidation,
    ) {
        // Active engine drives the render cache — if it's gone the
        // cache is cleared. There is no parked-schematic fallback with
        // HashMap storage: an open schematic tab always has its engine
        // resident in `document_state.engines`.
        if let Some(path) = self
            .document_state
            .active_path
            .clone()
            .filter(|p| self.document_state.engines.contains_key(p))
        {
            self.refresh_slots_from_engine(&path, true, invalidation, false);
            return;
        }

        self.interaction_state
            .active_canvas_mut()
            .set_render_cache(None);
    }

    /// The page the sheet at `path` is drawn on: its paper (width, height)
    /// in mm and its frame lowered for that paper. Every slot showing the
    /// sheet takes both from here, so a paper or frame change, its undo and
    /// an edit by path reach all of them (#2915).
    fn sheet_page_of(&self, path: &std::path::Path) -> ((f32, f32), Vec<FramePrimitive>) {
        let engine = self.document_state.engines.get(path);
        let stored = engine.map_or("", |engine| engine.document().paper_size.as_str());
        let paper = crate::panels::paper_dimensions(&super::effective_paper_size(stored));
        (paper, self.sheet_frame_for_path(path, paper.0, paper.1))
    }

    /// Redraw every canvas slot showing the engine at `path` from it: the
    /// undocked windows on that sheet (#171) and, with `include_main`, the
    /// main window's slot. `clear_selection` also drops each slot's
    /// selection, for an engine that was replaced wholesale: its UUIDs may
    /// not exist in the new document (#102).
    pub(crate) fn refresh_slots_from_engine(
        &mut self,
        path: &std::path::Path,
        include_main: bool,
        invalidation: crate::schematic_runtime::RenderInvalidation,
        clear_selection: bool,
    ) {
        // Before the slots are borrowed: the frame reads the whole app.
        let (paper, frame) = self.sheet_page_of(path);
        let Some(engine) = self.document_state.engines.get(path) else {
            return;
        };
        let sheet = engine.document();
        let (base, revision) = (engine.base_revision(), engine.revision());
        let windows = &self.ui_state.windows;
        let main = include_main.then_some(&mut self.interaction_state.canvas);
        // Every unfocused tile pane on that sheet draws it too (#2249, #3251).
        let pane = self.interaction_state.tile_panes.schematic.all_mut(path);
        let slots = self
            .interaction_state
            .canvases
            .iter_mut()
            .filter(|(id, _)| {
                matches!(
                    windows.get(id),
                    Some(crate::app::state::WindowKind::UndockedTab { path: shown, .. })
                        if shown == path
                )
            })
            .map(|(_, slot)| slot)
            .chain(main)
            .chain(pane);
        for slot in slots {
            if let Some(cache) = slot.render_cache.as_mut() {
                cache.update_from_sheet(sheet, invalidation, base, revision);
            } else {
                slot.set_render_cache(Some(
                    crate::schematic_runtime::SchematicRenderCache::from_sheet_at(sheet, revision),
                ));
            }
            if clear_selection {
                slot.selected.clear();
            }
            follow_page(slot, paper, &frame);
            // The retained layers rebuild on a clear, a zoom, a non-whole-pixel
            // pan or a new scene; a whole-pixel pan only moves them.
            slot.clear_content_cache();
        }
    }

    /// Refresh only the main window's canvas from the engine at `path` after
    /// an edit made through an undocked window's swapped-in slot. The other
    /// undocked slots were already refreshed by that edit's own sync.
    pub(crate) fn refresh_main_canvas_from_engine(&mut self, path: &std::path::Path) {
        let (paper, frame) = self.sheet_page_of(path);
        let Some(engine) = self.document_state.engines.get(path) else {
            return;
        };
        let slot = &mut self.interaction_state.canvas;
        let sheet = engine.document();
        let revision = engine.revision();
        match slot.render_cache.as_mut() {
            Some(cache) => cache.update_from_sheet(
                sheet,
                crate::schematic_runtime::RenderInvalidation::FULL,
                engine.base_revision(),
                revision,
            ),
            None => slot.set_render_cache(Some(
                crate::schematic_runtime::SchematicRenderCache::from_sheet_at(sheet, revision),
            )),
        }
        follow_page(slot, paper, &frame);
        slot.clear_content_cache();
    }
}

/// Put the sheet's paper and frame on `slot`; the paper and grid redraw only
/// when either changed.
fn follow_page(slot: &mut CanvasSlot, (w, h): (f32, f32), frame: &[FramePrimitive]) {
    let same_paper = slot.paper_width_mm == w && slot.paper_height_mm == h;
    if same_paper && slot.sheet_frame.as_slice() == frame {
        return;
    }
    slot.paper_width_mm = w;
    slot.paper_height_mm = h;
    slot.sheet_frame = frame.to_vec();
    slot.clear_bg_cache();
}
